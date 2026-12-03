use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use reqwest::Client;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use torrserver_core::DownloadSettings;
use torrserver_platform::set_executable_permission;

pub const ARIA2_IDLE_SHUTDOWN_SECS: u64 = 45;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aria2RuntimeState {
    NotInstalled,
    Sleeping,
    Active,
    PausedStream,
}

#[derive(Debug, Clone)]
pub struct Aria2TaskStatus {
    pub gid: String,
    pub status: String,
    pub total_length: u64,
    pub completed_length: u64,
    pub upload_length: u64,
    pub download_speed: u64,
    pub upload_speed: u64,
    pub is_seeding: bool,
    pub primary_file_path: String,
    pub error_message: String,
}

/// On-Demand `aria2c` daemon manager with loopback-only JSON-RPC (`127.0.0.1`),
/// random per-session secret token, dedicated torrent/DHT ports, `seed-time=0`,
/// `DHT+PEX` persisting `dht.dat` in `modules/aria2/`, and automatic idle shutdown.
#[derive(Clone)]
pub struct Aria2Manager {
    inner: Arc<Mutex<Aria2Inner>>,
    http: Client,
}

struct Aria2Inner {
    aria2_dir: PathBuf,
    rpc_port: u16,
    bt_port: u16,
    rpc_secret: String,
    child: Option<Child>,
    last_active_at: Instant,
    paused_for_stream: bool,
}

impl Aria2Manager {
    pub fn new(aria2_dir: PathBuf, rpc_port: u16, bt_port: u16) -> Self {
        let http = Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(8))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            inner: Arc::new(Mutex::new(Aria2Inner {
                aria2_dir,
                rpc_port: if rpc_port < 1024 { 16800 } else { rpc_port },
                bt_port: if bt_port < 1024 { 51413 } else { bt_port },
                rpc_secret: generate_random_token(),
                child: None,
                last_active_at: Instant::now(),
                paused_for_stream: false,
            })),
            http,
        }
    }

    /// Discovers `aria2c` in custom path, `UserData/modules/aria2/`, or macOS Homebrew paths.
    pub fn locate_binary(&self, custom_path: &str) -> Option<PathBuf> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let app_root = guard
            .aria2_dir
            .parent()
            .and_then(|m| m.parent())
            .and_then(|u| u.parent())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| guard.aria2_dir.clone());
        let trimmed = custom_path.trim();
        if !trimmed.is_empty() {
            let p = torrserver_platform::resolve_portable_path(&app_root, trimmed);
            if p.is_file() {
                return Some(p);
            }
        }
        #[cfg(target_os = "windows")]
        let local_candidates = [guard.aria2_dir.join("aria2c.exe")];
        #[cfg(not(target_os = "windows"))]
        let local_candidates = [guard.aria2_dir.join("aria2c")];

        for cand in local_candidates {
            if cand.is_file() {
                return Some(cand);
            }
        }

        #[cfg(target_os = "macos")]
        {
            for brew in ["/opt/homebrew/bin/aria2c", "/usr/local/bin/aria2c"] {
                let p = PathBuf::from(brew);
                if p.is_file() {
                    return Some(p);
                }
            }
        }

        #[cfg(target_os = "linux")]
        {
            for sys in ["/usr/bin/aria2c", "/usr/local/bin/aria2c"] {
                let p = PathBuf::from(sys);
                if p.is_file() {
                    return Some(p);
                }
            }
        }

        None
    }

    pub fn runtime_state(&self, custom_path: &str) -> Aria2RuntimeState {
        if self.locate_binary(custom_path).is_none() {
            return Aria2RuntimeState::NotInstalled;
        }
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if Self::is_running_locked(&mut guard) {
            if guard.paused_for_stream {
                Aria2RuntimeState::PausedStream
            } else {
                Aria2RuntimeState::Active
            }
        } else {
            Aria2RuntimeState::Sleeping
        }
    }

    /// Starts `aria2c` on demand strictly on `127.0.0.1` with random per-session token.
    pub async fn ensure_started(&self, cfg: &DownloadSettings) -> Result<(), String> {
        let Some(bin) = self.locate_binary(&cfg.aria2_custom_path) else {
            return Err(
                "Модуль aria2c не установлен. Скачайте его в Настройках или переключитесь на MatriX."
                    .to_string(),
            );
        };

        let (rpc_port, bt_port, secret, dht_file) = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if Self::is_running_locked(&mut guard) {
                guard.last_active_at = Instant::now();
                return Ok(());
            }
            guard.rpc_port = if cfg.aria2_rpc_port < 1024 {
                16800
            } else {
                cfg.aria2_rpc_port
            };
            guard.bt_port = if cfg.aria2_bt_port < 1024 {
                51413
            } else {
                cfg.aria2_bt_port
            };
            guard.rpc_secret = generate_random_token();
            let _ = fs::create_dir_all(&guard.aria2_dir);
            let dht = guard.aria2_dir.join("dht.dat");
            (guard.rpc_port, guard.bt_port, guard.rpc_secret.clone(), dht)
        };

        let _ = set_executable_permission(&bin);
        let file_alloc = if cfg.aria2_file_alloc_trunc {
            "trunc"
        } else {
            "none"
        };
        let parallel = cfg.aria2_parallel.clamp(1, 3);
        let limit_str = if cfg.speed_limit_mbps == 0 { "0".to_string() } else { format!("{}M", cfg.speed_limit_mbps) };
        let up_limit_str = if cfg.aria2_upload_limit_mbps == 0 { "0".to_string() } else { format!("{}M", cfg.aria2_upload_limit_mbps) };

        let mut cmd = Command::new(&bin);
        cmd.args([
            "--enable-rpc=true",
            "--rpc-listen-all=false",
            &format!("--rpc-listen-port={rpc_port}"),
            &format!("--rpc-secret={secret}"),
            "--continue=true",
            "--bt-save-metadata=true",
            &format!("--file-allocation={file_alloc}"),
            &format!("--max-concurrent-downloads={parallel}"),
            &format!("--max-overall-download-limit={limit_str}"),
            &format!("--max-overall-upload-limit={up_limit_str}"),
            &format!("--listen-port={bt_port}"),
            &format!("--dht-listen-port={bt_port}"),
            &format!("--dht-file-path={}", dht_file.display()),
            &format!("--enable-dht={}", cfg.aria2_dht_pex),
            &format!("--enable-peer-exchange={}", cfg.aria2_dht_pex),
            "--bt-remove-unselected-file=true",
            "--summary-interval=0",
        ]);
        match cfg.aria2_seeding_mode.aria2_seed_ratio() {
            Some(ratio) => { cmd.arg(format!("--seed-ratio={ratio}")); }
            None => { cmd.arg("--seed-time=0"); }
        }
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let child = cmd
            .spawn()
            .map_err(|e| format!("Не удалось запустить aria2c ({}): {e}", bin.display()))?;

        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.child = Some(child);
            guard.last_active_at = Instant::now();
            guard.paused_for_stream = false;
        }

        // Wait briefly for loopback JSON-RPC readiness.
        for _ in 0..15 {
            if self.rpc_call("aria2.getVersion", vec![]).await.is_ok() {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
        Err("aria2c запущен, но локальный JSON-RPC (127.0.0.1) не ответил вовремя.".to_string())
    }

    /// Adds a selective BitTorrent download via cached `.torrent` bytes or magnet URI.
    pub async fn add_download(
        &self,
        cfg: &DownloadSettings,
        target_dir: &Path,
        cached_torrent_path: Option<&Path>,
        magnet_uri: &str,
        select_file_index: Option<i32>,
    ) -> Result<String, String> {
        self.add_bt_task(cfg, target_dir, cached_torrent_path, magnet_uri, select_file_index, false).await
    }

    /// Re-attaches a completed `aria2c` file for BitTorrent seeding without re-downloading.
    pub async fn add_seeding_task(
        &self,
        cfg: &DownloadSettings,
        target_dir: &Path,
        cached_torrent_path: Option<&Path>,
        magnet_uri: &str,
        select_file_index: Option<i32>,
    ) -> Result<String, String> {
        self.add_bt_task(cfg, target_dir, cached_torrent_path, magnet_uri, select_file_index, true).await
    }

    async fn add_bt_task(
        &self,
        cfg: &DownloadSettings,
        target_dir: &Path,
        cached_torrent_path: Option<&Path>,
        magnet_uri: &str,
        select_file_index: Option<i32>,
        seed_existing: bool,
    ) -> Result<String, String> {
        self.ensure_started(cfg).await?;
        let _ = fs::create_dir_all(target_dir);
        let mut opts = serde_json::Map::new();
        opts.insert("dir".to_string(), Value::String(target_dir.to_string_lossy().to_string()));
        if let Some(idx) = select_file_index {
            if idx > 0 {
                opts.insert("select-file".to_string(), Value::String(idx.to_string()));
            }
        }
        if seed_existing {
            opts.insert("bt-seed-unverified".to_string(), Value::String("true".to_string()));
            opts.insert("seed-ratio".to_string(), Value::String(cfg.aria2_seeding_mode.aria2_seed_ratio().unwrap_or("1.0").to_string()));
        } else {
            match cfg.aria2_seeding_mode.aria2_seed_ratio() {
                Some(ratio) => { opts.insert("seed-ratio".to_string(), Value::String(ratio.to_string())); }
                None => { opts.insert("seed-time".to_string(), Value::String("0".to_string())); }
            }
        }

        if let Some(tp) = cached_torrent_path.filter(|p| p.is_file()) {
            if let Ok(bytes) = fs::read(tp) {
                let res = self.rpc_call("aria2.addTorrent", vec![Value::String(BASE64.encode(bytes)), json!([]), Value::Object(opts)]).await?;
                return res.as_str().map(ToOwned::to_owned).ok_or_else(|| "aria2.addTorrent returned invalid GID".to_string());
            }
        }
        let res = self.rpc_call("aria2.addUri", vec![json!([magnet_uri]), Value::Object(opts)]).await?;
        res.as_str().map(ToOwned::to_owned).ok_or_else(|| "aria2.addUri returned invalid GID".to_string())
    }

    pub async fn tell_status(&self, gid: &str) -> Result<Aria2TaskStatus, String> {
        let res = self
            .rpc_call("aria2.tellStatus", vec![Value::String(gid.to_string())])
            .await?;
        let parse_u64 = |key: &str| -> u64 {
            res.get(key)
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse().ok())
                .unwrap_or(0)
        };
        let primary_file_path = res
            .get("files")
            .and_then(|f| f.as_array())
            .and_then(|arr| {
                arr.iter()
                    .find(|item| item.get("selected").and_then(|s| s.as_str()) == Some("true"))
                    .or_else(|| arr.first())
            })
            .and_then(|f| f.get("path"))
            .and_then(|p| p.as_str())
            .unwrap_or("")
            .to_string();

        let total_length = parse_u64("totalLength");
        let completed_length = parse_u64("completedLength");
        let status = res.get("status").and_then(|v| v.as_str()).unwrap_or("waiting").to_string();
        let seeder_flag = res.get("seeder").and_then(|v| v.as_str()) == Some("true");
        let is_seeding = seeder_flag || (status == "active" && total_length > 0 && completed_length >= total_length);

        Ok(Aria2TaskStatus {
            gid: gid.to_string(),
            status,
            total_length,
            completed_length,
            upload_length: parse_u64("uploadLength"),
            download_speed: parse_u64("downloadSpeed"),
            upload_speed: parse_u64("uploadSpeed"),
            is_seeding,
            primary_file_path,
            error_message: res.get("errorMessage").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        })
    }

    pub async fn apply_live_options(
        &self,
        speed_limit_mbps: u32,
        upload_limit_mbps: u32,
        parallel: u8,
    ) -> Result<(), String> {
        let dl_lim = if speed_limit_mbps == 0 { "0".to_string() } else { format!("{speed_limit_mbps}M") };
        let ul_lim = if upload_limit_mbps == 0 { "0".to_string() } else { format!("{upload_limit_mbps}M") };
        let _ = self.rpc_call("aria2.changeGlobalOption", vec![json!({
            "max-overall-download-limit": dl_lim,
            "max-overall-upload-limit": ul_lim,
            "max-concurrent-downloads": parallel.clamp(1, 3).to_string()
        })]).await?;
        Ok(())
    }

    pub async fn pause_for_playback(&self, active_playback: bool) {
        let running = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.paused_for_stream = active_playback;
            Self::is_running_locked(&mut guard)
        };
        if !running {
            return;
        }
        let method = if active_playback { "aria2.pauseAll" } else { "aria2.unpauseAll" };
        let _ = self.rpc_call(method, vec![]).await;
    }

    /// Stops an active seeding task in `aria2c` while preserving the completed file on disk.
    pub async fn stop_seeding_task(&self, gid: &str) {
        let _ = self.rpc_call("aria2.forceRemove", vec![Value::String(gid.to_string())]).await;
        let _ = self.rpc_call("aria2.removeDownloadResult", vec![Value::String(gid.to_string())]).await;
    }

    pub async fn cancel_and_cleanup(&self, gid: &str, partial_file: &Path) {
        self.stop_seeding_task(gid).await;
        if partial_file.is_file() {
            let _ = fs::remove_file(partial_file);
        }
        let control_file = PathBuf::from(format!("{}.aria2", partial_file.display()));
        if control_file.is_file() {
            let _ = fs::remove_file(control_file);
        }
    }

    pub async fn maybe_shutdown_if_idle(&self, has_active_tasks: bool) {
        if has_active_tasks {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.last_active_at = Instant::now();
            return;
        }
        let should_stop = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            Self::is_running_locked(&mut guard)
                && guard.last_active_at.elapsed() >= Duration::from_secs(ARIA2_IDLE_SHUTDOWN_SECS)
        };
        if should_stop {
            self.shutdown_now().await;
        }
    }

    /// Graceful RPC shutdown followed by guaranteed process termination on app exit.
    pub async fn shutdown_now(&self) {
        let _ = self.rpc_call("aria2.shutdown", vec![]).await;
        tokio::time::sleep(Duration::from_millis(180)).await;
        self.force_kill_sync();
    }

    pub fn force_kill_sync(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut child) = guard.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        guard.paused_for_stream = false;
    }

    async fn rpc_call(&self, method: &str, mut params: Vec<Value>) -> Result<Value, String> {
        let (rpc_port, secret) = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (guard.rpc_port, guard.rpc_secret.clone())
        };
        params.insert(0, Value::String(format!("token:{secret}")));
        let body = json!({
            "jsonrpc": "2.0",
            "id": "tsui",
            "method": method,
            "params": params
        });
        let url = format!("http://127.0.0.1:{rpc_port}/jsonrpc");
        let resp = self
            .http
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("aria2 RPC error: {e}"))?;
        let payload: Value = resp
            .json()
            .await
            .map_err(|e| format!("aria2 RPC parse error: {e}"))?;
        if let Some(err) = payload.get("error") {
            return Err(format!("aria2 RPC rejected: {err}"));
        }
        Ok(payload.get("result").cloned().unwrap_or(Value::Null))
    }

    fn is_running_locked(inner: &mut Aria2Inner) -> bool {
        if let Some(ref mut child) = inner.child {
            match child.try_wait() {
                Ok(None) => return true,
                _ => {
                    inner.child = None;
                    return false;
                }
            }
        }
        false
    }
}

fn generate_random_token() -> String {
    let mut buf = [0u8; 16];
    let _ = getrandom::getrandom(&mut buf);
    let mut out = String::with_capacity(32);
    for b in buf {
        out.push_str(&format!("{b:02x}"));
    }
    out
}
