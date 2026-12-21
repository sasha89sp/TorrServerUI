use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use torrserver_core::{EngineHealth, EngineMode, EngineSettings, TorrentItem};
use torrserver_platform::{resolve_portable_path, set_process_priority_by_pid};

use crate::torrserver::client::{EngineProbe, TorrServerClient};

#[derive(Debug, Clone)]
pub struct WatchdogSnapshot {
    pub probe: EngineProbe,
    pub torrents: Vec<TorrentItem>,
    pub list_ok: bool,
    pub list_error: Option<String>,
    pub restarted_engine: bool,
    pub total_down_bps: u64,
    pub total_up_bps: u64,
    pub total_cache_bytes: u64,
}

#[derive(Clone)]
pub struct LocalEngineManager {
    child: Arc<Mutex<Option<Child>>>,
    torrserver_dir: PathBuf,
    keep_alive_on_exit: Arc<AtomicBool>,
    high_priority: Arc<AtomicBool>,
    manually_stopped: Arc<AtomicBool>,
    adopted_orphan_checked: Arc<AtomicBool>,
    consecutive_failures: Arc<Mutex<u32>>,
}

impl LocalEngineManager {
    pub fn new(torrserver_dir: PathBuf, keep_alive_on_exit: bool, high_priority: bool) -> Self {
        Self {
            child: Arc::new(Mutex::new(None)),
            torrserver_dir,
            keep_alive_on_exit: Arc::new(AtomicBool::new(keep_alive_on_exit)),
            high_priority: Arc::new(AtomicBool::new(high_priority)),
            manually_stopped: Arc::new(AtomicBool::new(false)),
            adopted_orphan_checked: Arc::new(AtomicBool::new(false)),
            consecutive_failures: Arc::new(Mutex::new(0)),
        }
    }

    pub fn set_manually_stopped(&self, stopped: bool) {
        self.manually_stopped.store(stopped, Ordering::Relaxed);
        if stopped {
            if let Ok(mut fails) = self.consecutive_failures.lock() {
                *fails = 0;
            }
        }
    }

    pub fn is_manually_stopped(&self) -> bool {
        self.manually_stopped.load(Ordering::Relaxed)
    }

    pub fn default_binary_path(&self) -> PathBuf {
        self.torrserver_dir.join(platform_binary_filename())
    }

    pub fn resolve_binary_path(&self, custom_binary: &str) -> PathBuf {
        #[cfg(target_os = "android")]
        if let Some(bundled) = bundled_android_binary_path() {
            return bundled;
        }
        let trimmed = custom_binary.trim();
        if !trimmed.is_empty() {
            let app_root = self
                .torrserver_dir
                .parent()
                .and_then(Path::parent)
                .unwrap_or(self.torrserver_dir.as_path());
            let p = resolve_portable_path(app_root, trimmed);
            if p.is_file() {
                return p;
            }
        }
        self.default_binary_path()
    }

    pub fn set_keep_alive_on_exit(&self, keep_alive: bool) {
        self.keep_alive_on_exit.store(keep_alive, Ordering::Relaxed);
    }

    pub fn set_high_priority(&self, high: bool) {
        self.high_priority.store(high, Ordering::Relaxed);
        if let Ok(guard) = self.child.lock() {
            if let Some(ref child) = *guard {
                let _ = set_process_priority_by_pid(child.id(), high);
            }
        }
    }

    /// Returns PID of the currently running managed local TorrServer process, if alive.
    pub fn managed_pid(&self) -> Option<u32> {
        let mut guard = self.child.lock().ok()?;
        let child = guard.as_mut()?;
        match child.try_wait() {
            Ok(None) => Some(child.id()),
            _ => None,
        }
    }

    /// Reconnects to an already-running local TorrServer via `/echo` or spawns a hidden process.
    pub async fn ensure_local_running(
        &self,
        settings: &EngineSettings,
        client: &TorrServerClient,
    ) -> Result<bool, String> {
        if settings.mode != EngineMode::Local || self.manually_stopped.load(Ordering::Relaxed) {
            return Ok(false);
        }

        let probe = client.probe_echo().await;
        if probe.health == EngineHealth::Online {
            let keep_alive = self.keep_alive_on_exit.load(Ordering::Relaxed);
            if !keep_alive
                && self.managed_pid().is_none()
                && !self.adopted_orphan_checked.swap(true, Ordering::Relaxed)
            {
                let bin = self.resolve_binary_path(&settings.custom_binary_path);
                if bin == self.default_binary_path()
                    && bin.is_file()
                    && torrserver_platform::terminate_orphaned_process_by_exe(&bin)
                {
                    self.spawn_process(&bin, settings)?;
                    return Ok(true);
                }
            }
            return Ok(false);
        }

        let bin = self.resolve_binary_path(&settings.custom_binary_path);
        if !bin.is_file() {
            return Err(format!(
                "TorrServer binary not found at {}",
                bin.display()
            ));
        }

        self.spawn_process(&bin, settings)?;
        Ok(true)
    }

    pub fn restart_local(&self, settings: &EngineSettings) -> Result<(), String> {
        if settings.mode != EngineMode::Local {
            return Err("Restart is only available in Local mode".to_string());
        }
        self.manually_stopped.store(false, Ordering::Relaxed);
        self.stop_managed_process();
        let bin = self.resolve_binary_path(&settings.custom_binary_path);
        if !bin.is_file() {
            return Err(format!("TorrServer binary not found at {}", bin.display()));
        }
        self.spawn_process(&bin, settings)
    }

    fn spawn_process(&self, binary: &Path, settings: &EngineSettings) -> Result<(), String> {
        self.manually_stopped.store(false, Ordering::Relaxed);
        let mut guard = self
            .child
            .lock()
            .map_err(|_| "Engine process mutex poisoned".to_string())?;

        // Check if existing child is still alive.
        if let Some(ref mut existing) = *guard {
            if let Ok(None) = existing.try_wait() {
                return Ok(());
            }
        }

        #[cfg(unix)]
        let _ = torrserver_platform::set_executable_permission(binary);

        let mut cmd = Command::new(binary);
        cmd.args([
            "--port",
            &settings.port.to_string(),
            "--path",
            &self.torrserver_dir.to_string_lossy(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

        if settings.low_memory_mode {
            let limit_mb = settings.go_memory_limit_mb();
            cmd.env("GOGC", "50")
                .env("GOMEMLIMIT", format!("{limit_mb}MiB"))
                .env("GODEBUG", "madvdontneed=1");
        }

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let spawned = cmd.spawn().map_err(|e| {
            #[cfg(target_os = "android")]
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                return format!(
                    "Android W^X блокирует запуск бинарника ({}): {e}. Установите свежий APK со встроенным MatriX или выберите «Удалённый сервер».",
                    binary.display()
                );
            }
            format!("Failed to start TorrServer ({}): {e}", binary.display())
        })?;

        let high = self.high_priority.load(Ordering::Relaxed);
        let attach_job = !self.keep_alive_on_exit.load(Ordering::Relaxed);
        torrserver_platform::register_sidecar_child("matrix", &spawned, attach_job);
        let _ = set_process_priority_by_pid(spawned.id(), high);
        *guard = Some(spawned);
        Ok(())
    }

    pub fn stop_managed_process(&self) {
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        torrserver_platform::unregister_sidecar_pid("matrix");
    }

    /// Stops managed TorrServer on application exit only if `keep_alive_on_exit` is false.
    pub fn shutdown_on_exit(&self) {
        if !self.keep_alive_on_exit.load(Ordering::Relaxed) {
            self.stop_managed_process();
        }
    }

    /// Single Watchdog tick: polls `/echo` and torrents, restarting local engine after 3 consecutive failures.
    pub async fn poll_watchdog(
        &self,
        settings: &EngineSettings,
        client: &TorrServerClient,
    ) -> WatchdogSnapshot {
        let probe = client.probe_echo().await;
        let mut restarted_engine = false;

        if probe.health == EngineHealth::Online {
            if let Ok(mut fails) = self.consecutive_failures.lock() {
                *fails = 0;
            }
            let (torrents, list_ok, list_error) = match client.list_torrents().await {
                Ok(list) => (list, true, None),
                Err(err) => (Vec::new(), false, Some(err.to_string())),
            };
            let total_down_bps: u64 = torrents.iter().map(|t| t.down_speed_bps).sum();
            let total_up_bps: u64 = torrents.iter().map(|t| t.up_speed_bps).sum();
            let total_cache_bytes: u64 = torrents.iter().map(|t| t.cache_bytes).sum();

            return WatchdogSnapshot {
                probe,
                torrents,
                list_ok,
                list_error,
                restarted_engine,
                total_down_bps,
                total_up_bps,
                total_cache_bytes,
            };
        }

        if settings.mode == EngineMode::Local
            && probe.health == EngineHealth::Offline
            && !self.manually_stopped.load(Ordering::Relaxed)
        {
            let count = {
                let mut fails = self
                    .consecutive_failures
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                *fails = fails.saturating_add(1);
                *fails
            };
            if count >= 3 {
                if let Ok(mut fails) = self.consecutive_failures.lock() {
                    *fails = 0;
                }
                let bin = self.resolve_binary_path(&settings.custom_binary_path);
                if bin.is_file() && self.restart_local(settings).is_ok() {
                    restarted_engine = true;
                }
            }
        }

        WatchdogSnapshot {
            probe,
            torrents: Vec::new(),
            list_ok: false,
            list_error: None,
            restarted_engine,
            total_down_bps: 0,
            total_up_bps: 0,
            total_cache_bytes: 0,
        }
    }
}

/// Returns the bundled Android `libtorrserver_matrix.so` inside `nativeLibraryDir`,
/// which is executable on Android 10-16 without hitting W^X `Permission denied (os error 13)`.
pub fn bundled_android_binary_path() -> Option<PathBuf> {
    torrserver_platform::android_native_library_dir()
        .map(|dir| dir.join("libtorrserver_matrix.so"))
        .filter(|path| path.is_file())
}

fn platform_binary_filename() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "TorrServer-windows-amd64.exe"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "TorrServer-darwin-arm64"
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        "TorrServer-darwin-amd64"
    }
    #[cfg(target_os = "android")]
    {
        "TorrServer-android-arm64"
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos"), not(target_os = "android")))]
    {
        "TorrServer-linux-amd64"
    }
}
