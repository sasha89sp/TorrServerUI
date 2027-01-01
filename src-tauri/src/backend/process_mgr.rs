//! Managed child process orchestrator for external AsrX sidecars (Stage 4).
//! Writes PID markers into `UserData/pids/` and terminates all managed children cleanly on exit.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::backend::sidecars::{find_binary_on_disk, sidecar_specs};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunningSidecarInfo {
    pub id: String,
    pub pid: u32,
    pub path: String,
}

struct ManagedChild {
    child: Child,
    path: PathBuf,
}

pub struct ProcessManager {
    children: Mutex<HashMap<String, ManagedChild>>,
}

impl Default for ProcessManager {
    fn default() -> Self {
        Self {
            children: Mutex::new(HashMap::new()),
        }
    }
}

/// Resolves the active downloads folder from `downloads_settings.json`,
/// falling back to `settings.json` (`device_local.downloads_dir`), and finally `UserData/Downloads`.
pub fn resolve_downloads_dir(userdata_dir: &Path) -> PathBuf {
    if let Ok(raw) = fs::read_to_string(userdata_dir.join("downloads_settings.json")) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(dir) = val
                .get("custom_downloads_dir")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let p = PathBuf::from(dir);
                if fs::create_dir_all(&p).is_ok() {
                    return p;
                }
            }
        }
    }
    if let Ok(raw) = fs::read_to_string(userdata_dir.join("settings.json")) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(dir) = val
                .get("device_local")
                .and_then(|d| d.get("downloads_dir"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let p = PathBuf::from(dir);
                if fs::create_dir_all(&p).is_ok() {
                    return p;
                }
            }
        }
    }
    let default_dir = userdata_dir.join("Downloads");
    let _ = fs::create_dir_all(&default_dir);
    default_dir
}

fn read_matrix_port(userdata_dir: &Path) -> u16 {
    if let Ok(raw) = fs::read_to_string(userdata_dir.join("engine_settings.json")) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(port) = val.get("port").and_then(|v| v.as_u64()) {
                if (1..=65535).contains(&port) {
                    return port as u16;
                }
            }
        }
    }
    if let Ok(raw) = fs::read_to_string(userdata_dir.join("settings.json")) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            let url_str = val
                .get("device_local")
                .and_then(|d| d.get("torrserver_url"))
                .and_then(|v| v.as_str())
                .or_else(|| val.get("torrserver_url").and_then(|v| v.as_str()));
            if let Some(raw_url) = url_str {
                if let Ok(parsed) = url::Url::parse(raw_url.trim()) {
                    if let Some(p) = parsed.port() {
                        return p;
                    }
                }
            }
        }
    }
    8090
}

fn read_download_ports(userdata_dir: &Path) -> (u16, bool) {
    let mut rqbit_bt_port = 51513u16;
    let mut rqbit_upnp = true;
    if let Ok(raw) = fs::read_to_string(userdata_dir.join("downloads_settings.json")) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(p) = val.get("rqbit_bt_port").and_then(|v| v.as_u64()) {
                if (1024..=65535).contains(&p) {
                    rqbit_bt_port = p as u16;
                }
            }
            if let Some(b) = val.get("rqbit_upnp_enabled").and_then(|v| v.as_bool()) {
                rqbit_upnp = b;
            }
        }
    }
    (rqbit_bt_port, rqbit_upnp)
}

impl ProcessManager {
    fn pid_dir(userdata_dir: &Path) -> PathBuf {
        userdata_dir.join("pids")
    }

    fn write_pid_marker(userdata_dir: &Path, id: &str, pid: u32) {
        let dir = Self::pid_dir(userdata_dir);
        if fs::create_dir_all(&dir).is_ok() {
            let _ = fs::write(dir.join(format!("{id}.pid")), pid.to_string());
        }
    }

    pub fn record_auxiliary_pid(userdata_dir: &Path, id: &str, pid: u32) {
        if pid > 0 {
            Self::write_pid_marker(userdata_dir, id, pid);
        }
    }

    /// Terminates a previously recorded auxiliary PID (e.g. `vlc_player` or `mpv_ipc`)
    /// only if the OS process still matches `expected_bin` to prevent killing reused PIDs.
    pub fn stop_auxiliary_pid(userdata_dir: &Path, id: &str, expected_bin: &Path) -> Option<u32> {
        let p = Self::pid_dir(userdata_dir).join(format!("{id}.pid"));
        let raw = fs::read_to_string(&p).ok()?;
        let pid = raw.trim().parse::<u32>().ok().filter(|&v| v > 0)?;
        let matches_bin = crate::platform::process_guard::find_existing_by_exe(expected_bin)
            .iter()
            .any(|(found_pid, _)| *found_pid == pid);
        let _ = fs::remove_file(&p);
        if matches_bin {
            Self::kill_pid_tree(pid);
            Some(pid)
        } else {
            None
        }
    }

    /// Checks running processes matching this sidecar binary.
    /// When `restart_orphan` is true and only non-descendant orphan PIDs exist (so Windows Task
    /// Manager cannot group them under `> AsrX`), terminates them and respawns as a direct child.
    pub fn reparent_or_adopt(&self, userdata_dir: &Path, id: &str, restart_orphan: bool) -> bool {
        let Some((_, _, names)) = sidecar_specs().into_iter().find(|(sid, _, _)| *sid == id) else {
            return false;
        };
        let Some((bin_path, _)) = find_binary_on_disk(userdata_dir, names) else {
            return false;
        };
        let found = crate::platform::process_guard::find_existing_by_exe(&bin_path);
        if found.is_empty() {
            return false;
        }
        let has_descendant = found.iter().any(|(_, is_child)| *is_child);
        if has_descendant || !restart_orphan {
            let adopted = crate::platform::process_guard::adopt_existing_by_exe(&bin_path, true);
            if let Some(&pid) = adopted.first() {
                Self::write_pid_marker(userdata_dir, id, pid);
            }
            return true;
        }
        for (pid, _) in &found {
            Self::kill_pid_tree(*pid);
        }
        Self::remove_pid_marker(userdata_dir, id);
        for _ in 0..12 {
            if crate::platform::process_guard::find_existing_by_exe(&bin_path).is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        self.start(userdata_dir, id).is_ok()
    }

    pub fn adopt_existing(&self, userdata_dir: &Path, id: &str) {
        let _ = self.reparent_or_adopt(userdata_dir, id, false);
    }

    fn remove_pid_marker(userdata_dir: &Path, id: &str) {
        let _ = fs::remove_file(Self::pid_dir(userdata_dir).join(format!("{id}.pid")));
    }

    fn build_default_args(id: &str, userdata_dir: &Path) -> Vec<String> {
        match id {
            "matrix" => {
                let db_dir = userdata_dir.join("torrserver");
                let _ = fs::create_dir_all(&db_dir);
                let port = read_matrix_port(userdata_dir);
                vec![
                    "--path".to_string(),
                    db_dir.to_string_lossy().to_string(),
                    "--port".to_string(),
                    port.to_string(),
                ]
            }
            "rqbit" => {
                let dl_dir = resolve_downloads_dir(userdata_dir);
                vec![
                    "--http-api-listen-addr".to_string(),
                    "127.0.0.1:3030".to_string(),
                    "server".to_string(),
                    "start".to_string(),
                    dl_dir.to_string_lossy().to_string(),
                ]
            }
            "tor" => Vec::new(),
            "asrx_p2p" => {
                let p2p_dir = userdata_dir.join("p2p");
                let _ = fs::create_dir_all(&p2p_dir);
                let ro = fs::read_to_string(userdata_dir.join("p2p_settings.json")).ok()
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                    .and_then(|v| v.get("relay_only").and_then(|b| b.as_bool())).unwrap_or(false);
                vec!["--data-dir".into(), p2p_dir.to_string_lossy().into(), "--bind".into(), "127.0.0.1:17890".into(), "--enabled".into(), "true".into(), "--relay-only".into(), if ro { "true".into() } else { "false".into() }]
            }
            "amnezia_box" => {
                let conf = userdata_dir.join("vpn").join("amnezia-box.json");
                if conf.is_file() {
                    vec!["run".into(), "-c".into(), conf.to_string_lossy().into()]
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        }
    }

    pub fn is_running(&self, id: &str) -> bool {
        let Ok(mut map) = self.children.lock() else {
            return false;
        };
        if let Some(entry) = map.get_mut(id) {
            matches!(entry.child.try_wait(), Ok(None))
        } else {
            false
        }
    }

    pub fn list_running(&self, userdata_dir: &Path) -> Vec<RunningSidecarInfo> {
        let Ok(mut map) = self.children.lock() else {
            return Vec::new();
        };
        let mut dead = Vec::new();
        let mut active = Vec::new();
        for (id, entry) in map.iter_mut() {
            match entry.child.try_wait() {
                Ok(None) => active.push(RunningSidecarInfo {
                    id: id.clone(),
                    pid: entry.child.id(),
                    path: entry.path.to_string_lossy().to_string(),
                }),
                Ok(Some(st)) => dead.push((id.clone(), entry.child.id(), st.code())),
                Err(_) => dead.push((id.clone(), entry.child.id(), None)),
            }
        }
        for (id, pid, code) in dead {
            map.remove(&id);
            Self::remove_pid_marker(userdata_dir, &id);
            crate::backend::diagnostics_watch::note_unexpected_child_exit(&id, pid, code);
        }
        active
    }

    pub fn start_amnezia_entry(
        &self,
        userdata_dir: &Path,
        entry: Option<&torrserver_core::vpn::AmneziaConfigEntry>,
        cfg_override: Option<&torrserver_core::vpn::AmneziaSettings>,
    ) -> Result<RunningSidecarInfo, String> {
        let _ = self.stop(userdata_dir, "amnezia_box");
        let Some((_, label, names)) = sidecar_specs().into_iter().find(|(sid, _, _)| *sid == "amnezia_box") else {
            return Err("Неизвестный сайдкар: amnezia_box".to_string());
        };
        let Some((bin_path, _)) = find_binary_on_disk(userdata_dir, names) else {
            let where_hint = if cfg!(target_os = "windows") { "рядом с AsrX.exe" } else { "рядом с приложением" };
            return Err(format!("Бинарник {label} не найден {where_hint} или в UserData/Bin/"));
        };
        let (conf_path, socks_port, _, route_mode) = match (entry, cfg_override) {
            (Some(e), Some(cfg)) => {
                crate::backend::amnezia_box_config::prepare_amnezia_box_conf_for_entry(userdata_dir, &bin_path, cfg, e)?
            }
            _ => crate::backend::amnezia_box_config::prepare_amnezia_box_conf(userdata_dir, &bin_path)?,
        };
        crate::backend::sidecar_logs::ensure_macos_tun_allowed(route_mode)?;
        let args = vec!["run".into(), "-c".into(), conf_path.to_string_lossy().into()];
        self.spawn_configured_child(userdata_dir, "amnezia_box", label, bin_path, args, Some((socks_port, route_mode)), None)
    }

    pub fn start(&self, userdata_dir: &Path, id: &str) -> Result<RunningSidecarInfo, String> {
        let existing = self.list_running(userdata_dir);
        if let Some(found) = existing.into_iter().find(|r| r.id == id) {
            return Ok(found);
        }

        let Some((_, label, names)) = sidecar_specs().into_iter().find(|(sid, _, _)| *sid == id) else {
            return Err(format!("Неизвестный сайдкар: {id}"));
        };
        let Some((bin_path, _)) = find_binary_on_disk(userdata_dir, names) else {
            let where_hint = if cfg!(target_os = "windows") { "рядом с AsrX.exe" } else { "рядом с приложением" };
            return Err(format!("Бинарник {label} не найден {where_hint} или в UserData/Bin/"));
        };

        let mut vpn_verify: Option<(u16, torrserver_core::vpn_types::VpnRouteMode)> = None;
        let mut tor_verify_port: Option<u16> = None;
        let args = if id == "amnezia_box" {
            let (conf_path, socks_port, _, route_mode) =
                crate::backend::amnezia_box_config::prepare_amnezia_box_conf(userdata_dir, &bin_path)?;
            crate::backend::sidecar_logs::ensure_macos_tun_allowed(route_mode)?;
            vpn_verify = Some((socks_port, route_mode));
            vec!["run".into(), "-c".into(), conf_path.to_string_lossy().into()]
        } else if id == "tor" {
            let (_torrc_path, tor_port) = crate::backend::tor_config::prepare_torrc(userdata_dir)?;
            tor_verify_port = Some(tor_port);
            vec!["-f".into(), "torrc".into()]
        } else {
            Self::build_default_args(id, userdata_dir)
        };
        self.spawn_configured_child(userdata_dir, id, label, bin_path, args, vpn_verify, tor_verify_port)
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_configured_child(
        &self,
        userdata_dir: &Path,
        id: &str,
        label: &str,
        bin_path: PathBuf,
        args: Vec<String>,
        vpn_verify: Option<(u16, torrserver_core::vpn_types::VpnRouteMode)>,
        tor_verify_port: Option<u16>,
    ) -> Result<RunningSidecarInfo, String> {
        let (out_stdio, err_stdio) = if id == "amnezia_box" {
            crate::backend::awg_config::open_awg_log_stdio(userdata_dir)
        } else if id == "tor" {
            crate::backend::tor_config::open_tor_log_stdio(userdata_dir)
        } else {
            crate::backend::sidecar_logs::open_sidecar_log_stdio(userdata_dir, id)
        };

        let mut cmd = Command::new(&bin_path);
        cmd.args(args).stdin(Stdio::null()).stdout(out_stdio).stderr(err_stdio);
        if id == "tor" {
            cmd.current_dir(crate::backend::tor_config::tor_dir(userdata_dir));
        }
        if id == "matrix" {
            let eng_json = fs::read_to_string(userdata_dir.join("engine_settings.json"))
                .ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
            let low_mem = eng_json.as_ref().and_then(|v| v.get("low_memory_mode").and_then(|b| b.as_bool())).unwrap_or(true);
            let cache_mb = eng_json.as_ref().and_then(|v| v.get("cache_size_mb").and_then(|n| n.as_u64())).unwrap_or(64);
            if low_mem {
                let limit_mb = cache_mb.saturating_mul(2).clamp(160, 1024);
                cmd.env("GOGC", "50").env("GOMEMLIMIT", format!("{limit_mb}MiB"));
            }
        }
        if id == "rqbit" {
            let (rqbit_bt_port, rqbit_upnp) = read_download_ports(userdata_dir);
            cmd.env("RQBIT_LISTEN_PORT", rqbit_bt_port.to_string())
                .env("RQBIT_UPNP", if rqbit_upnp { "1" } else { "0" });
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().map_err(|e| format!("Не удалось запустить {label}: {e}"))?;
        crate::platform::process_guard::assign_child(&child, true);
        if let Some((socks_port, route_mode)) = vpn_verify {
            crate::backend::awg_config::verify_awg_child(&mut child, userdata_dir, socks_port)?;
            if route_mode == torrserver_core::vpn_types::VpnRouteMode::SystemProxy {
                let hp = format!("127.0.0.1:{socks_port}");
                if let Err(err) = crate::backend::os_utils::set_system_proxy_tracked(userdata_dir, true, &hp) {
                    let proxy_label = crate::backend::os_utils::system_proxy_label();
                    crate::backend::hum_audio_proxy::log_module_event(
                        "VPN",
                        "warn",
                        &format!("Не удалось включить {proxy_label}"),
                        &format!("{hp}: {err} (локальный прокси AsrX продолжает работать)"),
                        None,
                    );
                }
            } else if cfg!(target_os = "android") && route_mode == torrserver_core::vpn_types::VpnRouteMode::Tun {
                if let Err(err) = crate::platform::android_bridge::start_vpn_tun(socks_port, "1.1.1.1") {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(err);
                }
            }
        } else if let Some(tor_port) = tor_verify_port {
            crate::backend::tor_config::verify_tor_child(&mut child, userdata_dir, &bin_path, tor_port)?;
        } else {
            crate::backend::sidecar_logs::verify_fast_exit(&mut child, userdata_dir, id, label)?;
        }

        let pid = child.id();
        Self::write_pid_marker(userdata_dir, id, pid);

        let info = RunningSidecarInfo {
            id: id.to_string(),
            pid,
            path: bin_path.to_string_lossy().to_string(),
        };
        if let Ok(mut map) = self.children.lock() {
            map.insert(id.to_string(), ManagedChild { child, path: bin_path });
        }
        Ok(info)
    }

    fn kill_pid_tree(pid: u32) {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let _ = Command::new("taskkill")
                .args(["/F", "/T", "/PID", &pid.to_string()])
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        #[cfg(not(target_os = "windows"))]
        { crate::backend::sidecar_logs::kill_unix_tree(pid); }
    }

    pub fn stop(&self, userdata_dir: &Path, id: &str) -> Result<bool, String> {
        if id == "amnezia_box" {
            crate::backend::os_utils::clear_owned_system_proxy(userdata_dir);
            crate::platform::android_bridge::stop_vpn_tun();
        }
        let entry = self
            .children
            .lock()
            .map_err(|_| "ProcessManager mutex poisoned".to_string())?
            .remove(id);
        let marker_path = Self::pid_dir(userdata_dir).join(format!("{id}.pid"));
        let marker_pid = fs::read_to_string(&marker_path)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok());
        Self::remove_pid_marker(userdata_dir, id);
        if let Some(mut managed) = entry {
            let pid = managed.child.id();
            Self::kill_pid_tree(pid);
            crate::backend::sidecar_logs::wait_or_kill_child(&mut managed.child);
            Ok(true)
        } else if let Some(pid) = marker_pid {
            // Verify PID still belongs to the expected sidecar binary before terminating (guards against PID reuse).
            let owns_pid = sidecar_specs()
                .into_iter()
                .find(|(sid, _, _)| *sid == id)
                .and_then(|(_, _, names)| find_binary_on_disk(userdata_dir, names))
                .map(|(bin_path, _)| {
                    crate::platform::process_guard::find_existing_by_exe(&bin_path)
                        .iter()
                        .any(|(found_pid, _)| *found_pid == pid)
                })
                .unwrap_or(false);
            if owns_pid {
                Self::kill_pid_tree(pid);
                Ok(true)
            } else {
                Ok(false)
            }
        } else {
            Ok(false)
        }
    }

    pub fn stop_all(&self, userdata_dir: &Path) {
        crate::backend::os_utils::clear_owned_system_proxy(userdata_dir);
        crate::platform::android_bridge::stop_vpn_tun();
        let drained: Vec<(String, ManagedChild)> = match self.children.lock() {
            Ok(mut map) => map.drain().collect(),
            Err(_) => Vec::new(),
        };
        let mut killed_pids = Vec::new();
        for (id, mut managed) in drained {
            let pid = managed.child.id();
            killed_pids.push(pid);
            Self::kill_pid_tree(pid);
            let _ = managed.child.kill();
            let _ = managed.child.wait();
            Self::remove_pid_marker(userdata_dir, &id);
        }
        // Clean up any remaining PID markers ONLY when the PID still matches the sidecar executable.
        let pdir = Self::pid_dir(userdata_dir);
        if let Ok(entries) = fs::read_dir(&pdir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("pid") {
                    let id_opt = p.file_stem().and_then(|s| s.to_str()).map(str::to_string);
                    if let (Some(id), Ok(raw)) = (id_opt, fs::read_to_string(&p)) {
                        if let Ok(pid) = raw.trim().parse::<u32>() {
                            if !killed_pids.contains(&pid) {
                                let owns_pid = sidecar_specs()
                                    .into_iter()
                                    .find(|(sid, _, _)| *sid == id)
                                    .and_then(|(_, _, names)| find_binary_on_disk(userdata_dir, names))
                                    .map(|(bin_path, _)| {
                                        crate::platform::process_guard::find_existing_by_exe(&bin_path)
                                            .iter()
                                            .any(|(found_pid, _)| *found_pid == pid)
                                    })
                                    .unwrap_or(false);
                                if owns_pid {
                                    Self::kill_pid_tree(pid);
                                }
                            }
                        }
                    }
                    let _ = fs::remove_file(&p);
                }
            }
        }
    }
}
