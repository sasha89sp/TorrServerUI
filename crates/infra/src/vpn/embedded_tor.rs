//! Tor backend delegating to the external Tor Expert Bundle sidecar (`external_tor.rs`).
//! Keeps `EmbeddedTorBackend`, `TorInner`, and `TorRuntimeStatus` API compatible after removing `arti-client`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use torrserver_core::TorSettings;

use super::tor_diag::format_tor_status_note;
pub use super::tor_diag::TorRuntimeStatus;
use super::tor_pt_installer::is_lyrebird_installed;
use super::traffic::VpnTrafficCounter;

pub(crate) const BG_FAIL_COOLDOWN_SECS: u64 = 90;

pub struct EmbeddedTorBackend {
    tor_dir: PathBuf,
    #[allow(dead_code)]
    traffic: Arc<VpnTrafficCounter>,
    state: Arc<Mutex<TorInner>>,
    generation: Arc<AtomicU64>,
    boot_lock: Arc<tokio::sync::Mutex<()>>,
    cancel_notify: Arc<tokio::sync::Notify>,
}

pub(crate) struct TorInner {
    pub(crate) running: bool,
    pub(crate) bootstrapping: bool,
    pub(crate) bootstrap_pct: u8,
    pub(crate) bootstrap_stage: String,
    pub(crate) socks_port: u16,
    #[allow(dead_code)]
    pub(crate) bridges_fingerprint: String,
    pub(crate) last_error: String,
    pub(crate) cooldown_until: Option<Instant>,
    pub(crate) last_activity: Option<Instant>,
    pub(crate) circuit_epoch: u64,
    pub(crate) ext_proc: Option<super::external_tor::ExternalTorProcess>,
}

impl EmbeddedTorBackend {
    pub fn new(tor_dir: PathBuf, default_port: u16, traffic: Arc<VpnTrafficCounter>) -> Self {
        let port = if default_port < 1024 {
            10809
        } else {
            default_port
        };
        Self {
            tor_dir,
            traffic,
            state: Arc::new(Mutex::new(TorInner {
                running: false,
                bootstrapping: false,
                bootstrap_pct: 0,
                bootstrap_stage: String::new(),
                socks_port: port,
                bridges_fingerprint: String::new(),
                last_error: String::new(),
                cooldown_until: None,
                last_activity: None,
                circuit_epoch: 0,
                ext_proc: None,
            })),
            generation: Arc::new(AtomicU64::new(0)),
            boot_lock: Arc::new(tokio::sync::Mutex::new(())),
            cancel_notify: Arc::new(tokio::sync::Notify::new()),
        }
    }

    pub fn is_compiled_in() -> bool {
        super::external_tor::find_tor_binary(std::path::Path::new("")).is_some()
    }

    pub fn tor_dir(&self) -> PathBuf {
        self.tor_dir.clone()
    }

    /// Marks Tor as recently active to postpone idle auto-sleep.
    pub fn touch_activity(&self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.last_activity = Some(Instant::now());
        }
    }

    /// Shuts down Tor gracefully if idle longer than `idle_minutes` (returns `true` if put to sleep).
    pub fn sleep_if_idle(&self, idle_minutes: u32) -> bool {
        if idle_minutes == 0 {
            return false;
        }
        let should_sleep = self
            .state
            .lock()
            .ok()
            .map(|g| {
                g.running
                    && !g.bootstrapping
                    && g.last_activity
                        .map(|t| t.elapsed() >= Duration::from_secs(idle_minutes as u64 * 60))
                        .unwrap_or(false)
            })
            .unwrap_or(false);
        if should_sleep {
            self.shutdown();
            if let Ok(mut g) = self.state.lock() {
                g.bootstrap_stage = format!("Уснул по простою ({idle_minutes} мин)");
                g.bootstrap_pct = 0;
            }
            return true;
        }
        false
    }

    pub fn status(&self, cfg: &TorSettings) -> TorRuntimeStatus {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let bridges_count = cfg.bridge_lines().len();
        let pt_installed = is_lyrebird_installed(&self.tor_dir);
        let socks5h_url = format!("socks5h://127.0.0.1:{}", cfg.effective_port());
        let idle_secs = guard
            .last_activity
            .map(|t| t.elapsed().as_secs())
            .unwrap_or(0);
        let available = super::external_tor::find_tor_binary(&self.tor_dir).is_some();

        let status_note = format_tor_status_note(
            available,
            cfg,
            guard.bootstrapping,
            guard.bootstrap_pct,
            &guard.bootstrap_stage,
            &guard.last_error,
            guard.running,
            guard.socks_port,
            guard.circuit_epoch,
            bridges_count,
        );

        TorRuntimeStatus {
            compiled_in: available,
            enabled: cfg.enabled,
            running: guard.running,
            bootstrapping: guard.bootstrapping,
            bootstrap_pct: if guard.running { 100 } else { guard.bootstrap_pct },
            bootstrap_stage: guard.bootstrap_stage.clone(),
            pt_installed,
            circuit_epoch: guard.circuit_epoch,
            idle_secs,
            socks5h_url,
            bridges_count,
            status_note,
        }
    }

    pub fn cancel_bootstrap(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if guard.bootstrapping {
                guard.bootstrapping = false;
                guard.bootstrap_pct = 0;
                guard.bootstrap_stage.clear();
                guard.last_error = "Подключение к Tor отменено.".to_string();
            }
        }
        self.cancel_notify.notify_waiters();
    }

    pub fn clear_cooldown(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.cooldown_until = None;
        if !guard.bootstrapping {
            guard.last_error.clear();
        }
    }

    /// Background On-Demand startup used by automatic search/Wave failover (honors 90s cooldown).
    pub async fn ensure_started(&self, cfg: &TorSettings) -> Result<String, String> {
        self.ensure_started_inner(cfg, true, false).await
    }

    /// Interactive startup triggered explicitly by the user or Built-in Browser.
    pub async fn ensure_started_interactive(&self, cfg: &TorSettings) -> Result<String, String> {
        self.clear_cooldown();
        if self.state.lock().map(|g| g.bootstrapping).unwrap_or(false) {
            self.cancel_bootstrap();
        }
        self.ensure_started_inner(cfg, false, false).await
    }

    /// Forces a brand-new Tor circuit and fresh exit IP by rebuilding the Tor client session.
    pub async fn rotate_circuit(&self, cfg: &TorSettings) -> Result<String, String> {
        self.clear_cooldown();
        if self.state.lock().map(|g| g.bootstrapping).unwrap_or(false) {
            self.cancel_bootstrap();
        }
        self.ensure_started_inner(cfg, false, true).await
    }

    async fn ensure_started_inner(
        &self,
        cfg: &TorSettings,
        honor_cooldown: bool,
        force_rebuild: bool,
    ) -> Result<String, String> {
        if !cfg.enabled {
            return Err("Встроенный Tor отключён в настройках.".to_string());
        }
        super::external_tor::ensure_external_tor_started(
            &self.tor_dir,
            cfg,
            &self.state,
            &self.generation,
            &self.boot_lock,
            &self.cancel_notify,
            honor_cooldown,
            force_rebuild,
        )
        .await
    }

    pub fn shutdown(&self) {
        self.cancel_bootstrap();
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut proc_h) = guard.ext_proc.take() {
            proc_h.stop();
        }
        guard.running = false;
        guard.bootstrapping = false;
        guard.bootstrap_pct = 0;
        guard.bootstrap_stage.clear();
        guard.last_activity = None;
    }
}
