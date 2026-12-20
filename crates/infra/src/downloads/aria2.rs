use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use reqwest::Client;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use torrserver_core::{extract_infohash_from_magnet, DownloadSettings};
use torrserver_platform::set_executable_permission;

use super::aria2_rpc::{
    build_aria2_spawn_args, generate_random_token, locate_aria2_binary, merge_magnet_trackers,
    parse_tell_status_value, read_last_nonempty_line, Aria2TaskStatus,
};

pub const ARIA2_IDLE_SHUTDOWN_SECS: u64 = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aria2RuntimeState {
    NotInstalled,
    Sleeping,
    Active,
    PausedStream,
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

    /// Discovers `aria2c` in custom path, `UserData/modules/aria2/`, or system paths.
    pub fn locate_binary(&self, custom_path: &str) -> Option<PathBuf> {
        let dir = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .aria2_dir
            .clone();
        locate_aria2_binary(&dir, custom_path)
    }

    pub fn runtime_state(&self, custom_path: &str) -> Aria2RuntimeState {
        if self.locate_binary(custom_path).is_none() { return Aria2RuntimeState::NotInstalled; }
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !Self::is_running_locked(&mut guard) { return Aria2RuntimeState::Sleeping; }
        if guard.paused_for_stream { Aria2RuntimeState::PausedStream } else { Aria2RuntimeState::Active }
    }

    pub fn active_rpc_port(&self) -> Option<u16> {
        let mut guard = self.inner.lock().ok()?;
        Self::is_running_locked(&mut guard).then_some(guard.rpc_port)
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

        let log_path = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.aria2_dir.join("aria2c.log")
        };
        let stderr_cfg = fs::File::create(&log_path)
            .map(Stdio::from)
            .unwrap_or_else(|_| Stdio::null());

        let _ = set_executable_permission(&bin);
        let args = build_aria2_spawn_args(cfg, rpc_port, bt_port, &secret, &dht_file);
        let mut cmd = Command::new(&bin);
        cmd.args(&args);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr_cfg);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let child = cmd
            .spawn()
            .map_err(|e| format!("Не удалось запустить aria2c ({}): {e}", bin.display()))?;
        torrserver_platform::register_sidecar_child("aria2c", &child, true);

        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.child = Some(child);
            guard.last_active_at = Instant::now();
            guard.paused_for_stream = false;
        }

        for _ in 0..24 {
            if self.rpc_call("aria2.getVersion", vec![]).await.is_ok() {
                return Ok(());
            }
            let exited = {
                let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                match guard.child.as_mut().and_then(|c| c.try_wait().ok().flatten()) {
                    Some(st) => {
                        guard.child = None;
                        Some(st)
                    }
                    None => None,
                }
            };
            if let Some(status) = exited {
                let tail = read_last_nonempty_line(&log_path);
                return Err(format!("aria2c завершился сразу ({status}): {tail}"));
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
        self.add_bt_task(
            cfg,
            target_dir,
            cached_torrent_path,
            magnet_uri,
            select_file_index,
            false,
        )
        .await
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
        self.add_bt_task(
            cfg,
            target_dir,
            cached_torrent_path,
            magnet_uri,
            select_file_index,
            true,
        )
        .await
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
        opts.insert(
            "dir".to_string(),
            Value::String(target_dir.to_string_lossy().to_string()),
        );
        opts.insert("pause".to_string(), Value::String("false".to_string()));
        if seed_existing {
            opts.insert("bt-seed-unverified".to_string(), Value::String("true".to_string()));
            if cfg.aria2_seeding_mode == torrserver_core::SeedingMode::TimedHours {
                opts.insert(
                    "seed-time".to_string(),
                    Value::String(cfg.seeding_time_limit_mins.max(5).to_string()),
                );
            } else {
                opts.insert(
                    "seed-ratio".to_string(),
                    Value::String(
                        cfg.aria2_seeding_mode
                            .aria2_seed_ratio()
                            .unwrap_or("1.0")
                            .to_string(),
                    ),
                );
            }
        } else if !cfg.seeding_enabled {
            opts.insert("seed-time".to_string(), Value::String("0".to_string()));
        } else if cfg.aria2_seeding_mode == torrserver_core::SeedingMode::TimedHours {
            opts.insert(
                "seed-time".to_string(),
                Value::String(cfg.seeding_time_limit_mins.max(5).to_string()),
            );
        } else {
            match cfg.aria2_seeding_mode.aria2_seed_ratio() {
                Some(ratio) => {
                    opts.insert("seed-ratio".to_string(), Value::String(ratio.to_string()));
                }
                None => {
                    opts.insert("seed-time".to_string(), Value::String("0".to_string()));
                }
            }
        }

        if let Some(tp) = cached_torrent_path.filter(|p| p.is_file()) {
            if let Ok(bytes) = fs::read(tp) {
                if let Some(idx) = select_file_index.filter(|&i| i > 0) {
                    opts.insert("select-file".to_string(), Value::String(idx.to_string()));
                }
                let res = self
                    .rpc_call(
                        "aria2.addTorrent",
                        vec![Value::String(BASE64.encode(bytes)), json!([]), Value::Object(opts)],
                    )
                    .await?;
                return res
                    .as_str()
                    .map(ToOwned::to_owned)
                    .ok_or_else(|| "aria2.addTorrent returned invalid GID".to_string());
            }
        }

        let hash_hint = extract_infohash_from_magnet(magnet_uri).unwrap_or_default();
        let effective_magnet = merge_magnet_trackers(magnet_uri, &hash_hint, "");
        if seed_existing {
            if let Some(idx) = select_file_index.filter(|&i| i > 0) {
                opts.insert("select-file".to_string(), Value::String(idx.to_string()));
            }
        }
        let res = self
            .rpc_call("aria2.addUri", vec![json!([effective_magnet]), Value::Object(opts)])
            .await?;
        res.as_str()
            .map(ToOwned::to_owned)
            .ok_or_else(|| "aria2.addUri returned invalid GID".to_string())
    }

    pub async fn tell_status(&self, gid: &str) -> Result<Aria2TaskStatus, String> {
        let res = self
            .rpc_call("aria2.tellStatus", vec![Value::String(gid.to_string())])
            .await?;
        Ok(parse_tell_status_value(gid, &res))
    }

    pub async fn change_select_file(&self, gid: &str, file_index: i32) -> Result<(), String> {
        self.change_select_files_csv(gid, &file_index.max(1).to_string()).await
    }

    pub async fn change_select_files_csv(&self, gid: &str, csv: &str) -> Result<(), String> {
        if csv.trim().is_empty() {
            return Ok(());
        }
        let _ = self
            .rpc_call("aria2.changeOption", vec![Value::String(gid.to_string()), json!({ "select-file": csv })])
            .await?;
        Ok(())
    }

    pub async fn change_task_sequential(&self, gid: &str, sequential: bool) -> Result<(), String> {
        let val = if sequential { "head=32M,tail=16M" } else { "head" };
        let _ = self
            .rpc_call("aria2.changeOption", vec![Value::String(gid.to_string()), json!({ "bt-prioritize-piece": val })])
            .await?;
        Ok(())
    }

    pub async fn apply_live_options(
        &self,
        speed_limit_mbps: u32,
        upload_limit_mbps: u32,
        parallel: u8,
    ) -> Result<(), String> {
        let dl_lim = if speed_limit_mbps == 0 {
            "0".to_string()
        } else {
            format!("{speed_limit_mbps}M")
        };
        let ul_lim = if upload_limit_mbps == 0 {
            "0".to_string()
        } else {
            format!("{upload_limit_mbps}M")
        };
        let _ = self
            .rpc_call(
                "aria2.changeGlobalOption",
                vec![json!({
                    "max-overall-download-limit": dl_lim,
                    "max-overall-upload-limit": ul_lim,
                    "max-concurrent-downloads": parallel.clamp(1, 3).to_string()
                })],
            )
            .await?;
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
        let method = if active_playback {
            "aria2.pauseAll"
        } else {
            "aria2.unpauseAll"
        };
        let _ = self.rpc_call(method, vec![]).await;
    }

    pub async fn pause_task(&self, gid: &str) -> Result<(), String> {
        let _ = self
            .rpc_call("aria2.forcePause", vec![Value::String(gid.to_string())])
            .await?;
        Ok(())
    }

    pub async fn unpause_task(&self, gid: &str) -> Result<(), String> {
        let _ = self
            .rpc_call("aria2.unpause", vec![Value::String(gid.to_string())])
            .await?;
        Ok(())
    }

    /// Stops an active seeding task in `aria2c` while preserving the completed file on disk.
    pub async fn stop_seeding_task(&self, gid: &str) {
        let _ = self
            .rpc_call("aria2.forceRemove", vec![Value::String(gid.to_string())])
            .await;
        let _ = self
            .rpc_call("aria2.removeDownloadResult", vec![Value::String(gid.to_string())])
            .await;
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
        torrserver_platform::unregister_sidecar_pid("aria2c");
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
