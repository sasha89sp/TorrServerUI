//! Unified video player launcher & playback position tracker for `mpv` (IPC pipe/socket)
//! and external `VLC` (localhost-only HTTP status interface with ephemeral password).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;

use crate::backend::mpv_ipc::{launch_mpv_with_ipc_bin, query_mpv_status};
use crate::backend::sidecars::{find_binary_on_disk, launch_external_player, launch_external_player_opts};

#[derive(Debug, Clone)]
enum ActiveTrackedBackend {
    None,
    Mpv,
    Vlc { port: u16, password: String },
    #[allow(dead_code)]
    ExoPlayer,
}

fn active_backend() -> &'static Mutex<ActiveTrackedBackend> {
    static ACTIVE: OnceLock<Mutex<ActiveTrackedBackend>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(ActiveTrackedBackend::None))
}

#[derive(Debug, Clone, Serialize)]
pub struct TrackedPlayerLaunch {
    /// One of `"mpv_ipc"`, `"vlc_http"`, or `"external"`.
    pub mode: String,
    pub tracked: bool,
    pub pid: u32,
    pub start_secs: u64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrackedPlayerStatus {
    pub connected: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub paused: bool,
    /// One of `"mpv"`, `"vlc"`, or `"none"`.
    pub backend: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_hint: Option<String>,
}

fn read_player_settings_json(userdata_dir: &Path) -> Value {
    let Ok(raw) = std::fs::read_to_string(userdata_dir.join("player_settings.json")) else {
        return Value::Object(serde_json::Map::new());
    };
    serde_json::from_str::<Value>(&raw).unwrap_or_else(|_| Value::Object(serde_json::Map::new()))
}

pub fn load_auto_resume_enabled(userdata_dir: &Path) -> bool {
    let val = read_player_settings_json(userdata_dir);
    val.get("auto_resume")
        .or_else(|| val.get("player").and_then(|p| p.get("auto_resume")))
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

pub fn save_auto_resume_enabled(userdata_dir: &Path, enabled: bool) -> Result<(), String> {
    let path = userdata_dir.join("player_settings.json");
    let mut val = read_player_settings_json(userdata_dir);
    if !val.is_object() {
        val = Value::Object(serde_json::Map::new());
    }
    if let Some(obj) = val.as_object_mut() {
        obj.insert("auto_resume".to_string(), Value::Bool(enabled));
    }
    let _ = std::fs::create_dir_all(userdata_dir);
    let body = serde_json::to_string_pretty(&val)
        .map_err(|e| format!("serialize player_settings.json failed: {e}"))?;
    std::fs::write(&path, body).map_err(|e| format!("write player_settings.json failed: {e}"))
}

fn load_player_remember_position(userdata_dir: &Path) -> bool {
    let val = read_player_settings_json(userdata_dir);
    let section = val.get("player").unwrap_or(&val);
    section.get("remember_position").and_then(Value::as_bool).unwrap_or(true)
}

pub fn load_use_embedded_player(userdata_dir: &Path) -> bool {
    let val = read_player_settings_json(userdata_dir);
    let section = val.get("player").unwrap_or(&val);
    section.get("use_embedded_player").and_then(Value::as_bool).unwrap_or(true)
}

fn load_player_custom_args(userdata_dir: &Path) -> Vec<String> {
    let val = read_player_settings_json(userdata_dir);
    let section = val.get("player").unwrap_or(&val);
    let mut out = Vec::new();
    for key in ["extra_args", "custom_args"] {
        if let Some(s) = section.get(key).and_then(Value::as_str) {
            for tok in s.split_whitespace() {
                if !tok.is_empty() {
                    out.push(tok.to_string());
                }
            }
        }
    }
    out
}

fn exe_file_name_lower(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn is_mpv_exe(path: &Path) -> bool {
    let n = exe_file_name_lower(path);
    n == "mpv.exe" || n == "mpv"
}

fn is_vlc_exe(path: &Path) -> bool {
    let n = exe_file_name_lower(path);
    if n == "vlc.exe" || n == "vlc" {
        return true;
    }
    #[cfg(target_os = "macos")]
    {
        if path.extension().and_then(|e| e.to_str()) == Some("app") {
            let stem = path.file_stem().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            return stem == "vlc";
        }
    }
    false
}

pub fn resolve_player_binary(p: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        if (p.is_dir() || !p.exists()) && p.extension().and_then(|e| e.to_str()) == Some("app") {
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let macos_dir = p.join("Contents").join("MacOS");
            let direct = macos_dir.join(stem);
            if direct.is_file() {
                return direct;
            }
            for alt in ["VLC", "vlc", "iina-cli", "IINA", "mpv"] {
                let cand = macos_dir.join(alt);
                if cand.is_file() {
                    return cand;
                }
            }
            if let Ok(entries) = std::fs::read_dir(&macos_dir) {
                for entry in entries.flatten() {
                    let ep = entry.path();
                    if ep.is_file() {
                        return ep;
                    }
                }
            }
        }
    }
    p.to_path_buf()
}

pub fn find_vlc_binary_on_system(userdata_dir: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let mut candidates = vec![
            PathBuf::from("/Applications/VLC.app/Contents/MacOS/VLC"),
            PathBuf::from("/Applications/VLC.app/Contents/MacOS/vlc"),
        ];
        if let Ok(home) = std::env::var("HOME") {
            let hp = PathBuf::from(home);
            candidates.push(hp.join("Applications/VLC.app/Contents/MacOS/VLC"));
            candidates.push(hp.join("Applications/VLC.app/Contents/MacOS/vlc"));
        }
        candidates.push(PathBuf::from("/opt/homebrew/bin/vlc"));
        candidates.push(PathBuf::from("/usr/local/bin/vlc"));
        candidates.push(PathBuf::from("/usr/bin/vlc"));
        for c in candidates {
            if c.is_file() {
                return Some(c);
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
        let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".to_string());
        for base in [&pf, &pf86] {
            let p = Path::new(base).join(r"VideoLAN\VLC\vlc.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for p in ["/usr/bin/vlc", "/usr/local/bin/vlc", "/usr/bin/vlc-wrapper"] {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                return Some(pb);
            }
        }
    }
    let vlc_names = if cfg!(target_os = "windows") { &["vlc.exe"][..] } else { &["vlc"][..] };
    find_binary_on_disk(userdata_dir, vlc_names).map(|(pb, _)| pb)
}

fn pick_ephemeral_port() -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Не удалось выделить локальный порт для VLC: {e}"))?;
    listener
        .local_addr()
        .map(|a| a.port())
        .map_err(|e| format!("Не удалось определить порт VLC: {e}"))
}

fn generate_ephemeral_password() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    let mixed = nanos ^ (pid.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    format!("{mixed:016x}")
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((bytes.len() + 2) / 3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 0x3f) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 0x3f) as usize] as char } else { '=' });
    }
    out
}

fn set_active_backend(next: ActiveTrackedBackend) {
    if let Ok(mut g) = active_backend().lock() {
        *g = next;
    }
}

fn vlc_last_log_path(userdata_dir: &Path) -> PathBuf {
    userdata_dir.join("Logs").join("vlc-last.log")
}

fn read_vlc_log_tail(userdata_dir: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(vlc_last_log_path(userdata_dir)).ok()?;
    let trimmed = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .rev()
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(" | ");
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.chars().take(220).collect())
    }
}

fn launch_vlc_with_http(
    userdata_dir: &Path,
    vlc_path: &Path,
    media_url: &str,
    title: &str,
    start_secs: u64,
    extra_args: &[String],
) -> Result<(u32, u16, String, Option<u32>), String> {
    let closed_prev = crate::backend::process_mgr::ProcessManager::stop_auxiliary_pid(
        userdata_dir,
        "vlc_player",
        vlc_path,
    );
    let port = pick_ephemeral_port()?;
    let password = generate_ephemeral_password();
    let log_path = vlc_last_log_path(userdata_dir);
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let stderr_cfg = std::fs::File::create(&log_path)
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());
    let mut cmd = Command::new(vlc_path);
    cmd.arg("--extraintf=http")
        .arg("--http-host=127.0.0.1")
        .arg(format!("--http-port={port}"))
        .arg(format!("--http-password={password}"))
        .arg(format!("--meta-title={title}"));
    if start_secs >= 5 {
        cmd.arg(format!("--start-time={start_secs}"));
    }
    for tok in extra_args {
        cmd.arg(tok);
    }
    cmd.arg(media_url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr_cfg);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить VLC {}: {e}", vlc_path.display()))?;
    std::thread::sleep(Duration::from_millis(180));
    if let Ok(Some(status)) = child.try_wait() {
        let tail = read_vlc_log_tail(userdata_dir)
            .map(|t| format!(": {t}"))
            .unwrap_or_default();
        return Err(format!("VLC завершился сразу ({status}){tail}"));
    }
    crate::platform::process_guard::assign_child(&child, true);
    let pid = child.id();
    crate::backend::process_mgr::ProcessManager::record_auxiliary_pid(userdata_dir, "vlc_player", pid);
    Ok((pid, port, password, closed_prev))
}

pub fn launch_tracked_player(
    userdata_dir: &Path,
    media_url: &str,
    title: &str,
    requested_start_secs: Option<u64>,
    custom_player_path: Option<&str>,
    player_mode: Option<&str>,
) -> Result<TrackedPlayerLaunch, String> {
    let target = media_url.trim();
    if target.is_empty() {
        return Err("Пустой URL или путь файла".to_string());
    }
    let auto_resume = load_auto_resume_enabled(userdata_dir);
    let remember = load_player_remember_position(userdata_dir);
    let effective_start = if auto_resume && remember {
        requested_start_secs.filter(|&s| s >= 5).unwrap_or(0)
    } else {
        0
    };
    let start_opt = (effective_start >= 5).then_some(effective_start);
    let extra_args = load_player_custom_args(userdata_dir);

    let mode_norm = player_mode
        .map(|m| m.trim().to_ascii_lowercase())
        .unwrap_or_default();

    // 0. Explicit system_default mode: skip bundled mpv & custom paths and open OS default directly.
    if mode_norm == "system_default" {
        let msg = launch_external_player_opts(userdata_dir, target, None, true)?;
        set_active_backend(ActiveTrackedBackend::None);
        return Ok(TrackedPlayerLaunch {
            mode: "external".to_string(),
            tracked: false,
            pid: 0,
            start_secs: 0,
            message: format!("Системный плеер ОС: {msg} (позиция не отслеживается)"),
        });
    }

    if cfg!(target_os = "android") {
        let use_ext = mode_norm == "external_exe"
            || (!load_use_embedded_player(userdata_dir) && mode_norm != "embedded_mpv");
        let start = if use_ext { 0 } else { effective_start };
        crate::platform::android_bridge::launch_exoplayer(target, title, start, use_ext)?;
        if use_ext {
            set_active_backend(ActiveTrackedBackend::None);
            return Ok(TrackedPlayerLaunch {
                mode: "external".to_string(),
                tracked: false,
                pid: 0,
                start_secs: 0,
                message: "Открыто во внешнем плеере Android (позиция не отслеживается)".to_string(),
            });
        }
        set_active_backend(ActiveTrackedBackend::ExoPlayer);
        return Ok(TrackedPlayerLaunch {
            mode: "exoplayer".to_string(),
            tracked: true,
            pid: 0,
            start_secs: effective_start,
            message: if effective_start >= 5 {
                format!("Встроенный ExoPlayer (Media3, с {effective_start}с)")
            } else {
                "Встроенный ExoPlayer (Media3)".to_string()
            },
        });
    }

    let allow_custom = mode_norm != "embedded_mpv";

    // 1. Custom player explicitly chosen by user (only when not in embedded_mpv mode).
    let mut missing_custom_note: Option<String> = None;
    if allow_custom {
        if let Some(custom) = custom_player_path.map(str::trim).filter(|s| !s.is_empty()) {
            let p = Path::new(custom);
            let resolved = resolve_player_binary(p);
            if resolved.is_file() {
                if is_mpv_exe(&resolved) {
                    let pid = launch_mpv_with_ipc_bin(userdata_dir, &resolved, target, title, start_opt, &extra_args)?;
                    if let Some(vlc_p) = find_vlc_binary_on_system(userdata_dir) {
                        let _ = crate::backend::process_mgr::ProcessManager::stop_auxiliary_pid(userdata_dir, "vlc_player", &vlc_p);
                    }
                    set_active_backend(ActiveTrackedBackend::Mpv);
                    return Ok(TrackedPlayerLaunch {
                        mode: "mpv_ipc".to_string(),
                        tracked: true,
                        pid,
                        start_secs: effective_start,
                        message: format!("Запущен пользовательский mpv (IPC): {}", resolved.display()),
                    });
                }
                if is_vlc_exe(&resolved) || is_vlc_exe(p) {
                    let (pid, port, password, closed_prev) =
                        launch_vlc_with_http(userdata_dir, &resolved, target, title, effective_start, &extra_args)?;
                    set_active_backend(ActiveTrackedBackend::Vlc { port, password });
                    let closed_note = closed_prev
                        .map(|cp| format!(" · закрыт прошлый VLC pid={cp}"))
                        .unwrap_or_default();
                    return Ok(TrackedPlayerLaunch {
                        mode: "vlc_http".to_string(),
                        tracked: true,
                        pid,
                        start_secs: effective_start,
                        message: format!("Запущен VLC (локальный HTTP :{port}){closed_note}"),
                    });
                }
            }
            let is_mac_app = cfg!(target_os = "macos") && p.is_dir() && p.extension().and_then(|e| e.to_str()) == Some("app");
            if is_mac_app {
                let msg = launch_external_player_opts(userdata_dir, target, Some(custom), true)?;
                set_active_backend(ActiveTrackedBackend::None);
                return Ok(TrackedPlayerLaunch {
                    mode: "external".to_string(),
                    tracked: false,
                    pid: 0,
                    start_secs: 0,
                    message: format!("{msg} (позиция не отслеживается)"),
                });
            }
            if p.is_file() {
                let msg = launch_external_player(userdata_dir, target, Some(custom))?;
                set_active_backend(ActiveTrackedBackend::None);
                return Ok(TrackedPlayerLaunch {
                    mode: "external".to_string(),
                    tracked: false,
                    pid: 0,
                    start_secs: 0,
                    message: format!("{msg} (позиция не отслеживается)"),
                });
            } else {
                missing_custom_note = Some(format!("Внешний плеер не найден ({custom}), откат на "));
            }
        }
    }

    // 2. Built-in mpv next to AsrX.exe / in app bundle (when embedded_mpv is active).
    let use_embedded = if mode_norm == "embedded_mpv" {
        true
    } else if mode_norm == "external_exe" {
        false
    } else {
        load_use_embedded_player(userdata_dir)
    };
    let mut mpv_err_note: Option<String> = None;
    if use_embedded {
        let mpv_names = if cfg!(target_os = "windows") { &["mpv.exe"][..] } else { &["mpv"][..] };
        #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
        let mut chosen_mpv: Option<(PathBuf, &'static str)> = find_binary_on_disk(userdata_dir, mpv_names);
        #[cfg(target_os = "macos")]
        if let Some((ref cand, src)) = chosen_mpv {
            if let Some(reason) = crate::backend::sidecars::macos_mpv_incompatible_reason(cand) {
                mpv_err_note = Some(format!(
                    "встроенный mpv [{src}] пропущен ({reason}): {}",
                    cand.display()
                ));
                chosen_mpv = None;
                for sys_p in ["/opt/homebrew/bin/mpv", "/usr/local/bin/mpv", "/usr/bin/mpv"] {
                    let sp = PathBuf::from(sys_p);
                    if sp.is_file()
                        && crate::backend::sidecars::macos_mpv_incompatible_reason(&sp).is_none()
                    {
                        chosen_mpv = Some((sp, "System/Brew"));
                        break;
                    }
                }
            }
        }
        if let Some((mpv_path, mpv_source)) = chosen_mpv {
            match launch_mpv_with_ipc_bin(userdata_dir, &mpv_path, target, title, start_opt, &extra_args) {
                Ok(pid) => {
                    if let Some(vlc_p) = find_vlc_binary_on_system(userdata_dir) {
                        let _ = crate::backend::process_mgr::ProcessManager::stop_auxiliary_pid(userdata_dir, "vlc_player", &vlc_p);
                    }
                    set_active_backend(ActiveTrackedBackend::Mpv);
                    let prefix = missing_custom_note.unwrap_or_default();
                    return Ok(TrackedPlayerLaunch {
                        mode: "mpv_ipc".to_string(),
                        tracked: true,
                        pid,
                        start_secs: effective_start,
                        message: if effective_start >= 5 {
                            format!("{prefix}встроенный mpv [{mpv_source}] (IPC, с {effective_start}с, pid={pid}): {}", mpv_path.display())
                        } else {
                            format!("{prefix}встроенный mpv [{mpv_source}] (IPC, pid={pid}): {}", mpv_path.display())
                        },
                    });
                }
                Err(err) => {
                    mpv_err_note = Some(format!("встроенный mpv [{mpv_source}] ({}) упал ({err})", mpv_path.display()));
                }
            }
        } else if mpv_err_note.is_none() {
            mpv_err_note = Some("встроенный mpv не найден на диске".to_string());
        }
    }

    // 2.5. Auto-fallback to VLC with full HTTP tracking if embedded player is disabled OR crashed!
    if !use_embedded || mpv_err_note.is_some() {
        if let Some(vlc_path) = find_vlc_binary_on_system(userdata_dir) {
            match launch_vlc_with_http(userdata_dir, &vlc_path, target, title, effective_start, &extra_args) {
                Ok((pid, port, password, closed_prev)) => {
                    set_active_backend(ActiveTrackedBackend::Vlc { port, password });
                    let prefix = mpv_err_note.map(|e| format!("{e}; авто-откат на ")).unwrap_or_default();
                    let closed_note = closed_prev
                        .map(|cp| format!(" · закрыт прошлый VLC pid={cp}"))
                        .unwrap_or_default();
                    return Ok(TrackedPlayerLaunch {
                        mode: "vlc_http".to_string(),
                        tracked: true,
                        pid,
                        start_secs: effective_start,
                        message: format!("{prefix}Запущен VLC (локальный HTTP :{port}){closed_note}"),
                    });
                }
                Err(err) => {
                    mpv_err_note = Some(format!("{}VLC не запустился ({err})", mpv_err_note.map(|m| format!("{m}; ")).unwrap_or_default()));
                }
            }
        }
    }

    // 3. Fallback to OS / browser launcher (skip broken bundled mpv).
    let msg = launch_external_player_opts(userdata_dir, target, None, true)?;
    set_active_backend(ActiveTrackedBackend::None);
    let reason = mpv_err_note.or_else(|| (!use_embedded).then(|| "встроенный mpv отключён".to_string())).or(missing_custom_note);
    let full_msg = match reason {
        Some(r) => format!("{r}; {msg} (позиция не отслеживается)"),
        None => format!("{msg} (позиция не отслеживается)"),
    };
    Ok(TrackedPlayerLaunch {
        mode: "external".to_string(),
        tracked: false,
        pid: 0,
        start_secs: 0,
        message: full_msg,
    })
}

fn query_vlc_http_status(port: u16, password: &str) -> TrackedPlayerStatus {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(280)) else {
        return TrackedPlayerStatus {
            connected: false,
            position_secs: 0.0,
            duration_secs: 0.0,
            paused: false,
            backend: "vlc".to_string(),
            error_hint: None,
        };
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));
    let auth = base64_encode(format!(":{password}").as_bytes());
    let req = format!(
        "GET /requests/status.json HTTP/1.1\r\n\
         Host: 127.0.0.1:{port}\r\n\
         Authorization: Basic {auth}\r\n\
         Connection: close\r\n\r\n"
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return TrackedPlayerStatus {
            connected: false,
            position_secs: 0.0,
            duration_secs: 0.0,
            paused: false,
            backend: "vlc".to_string(),
            error_hint: Some("vlc_http:write_failed".to_string()),
        };
    }
    let mut raw = Vec::with_capacity(4096);
    if stream.read_to_end(&mut raw).is_err() || raw.is_empty() {
        return TrackedPlayerStatus {
            connected: false,
            position_secs: 0.0,
            duration_secs: 0.0,
            paused: false,
            backend: "vlc".to_string(),
            error_hint: Some("vlc_http:empty_response".to_string()),
        };
    }
    let text = String::from_utf8_lossy(&raw);
    let Some((_, body)) = text.split_once("\r\n\r\n") else {
        return TrackedPlayerStatus {
            connected: false,
            position_secs: 0.0,
            duration_secs: 0.0,
            paused: false,
            backend: "vlc".to_string(),
            error_hint: Some("vlc_http:bad_http".to_string()),
        };
    };
    let Ok(val) = serde_json::from_str::<Value>(body.trim()) else {
        return TrackedPlayerStatus {
            connected: false,
            position_secs: 0.0,
            duration_secs: 0.0,
            paused: false,
            backend: "vlc".to_string(),
            error_hint: Some("vlc_http:bad_json".to_string()),
        };
    };
    let state = val
        .get("state")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let length = val.get("length").and_then(Value::as_f64).unwrap_or(0.0).max(0.0);
    let time = val
        .get("time")
        .and_then(Value::as_f64)
        .filter(|&t| t >= 0.0)
        .unwrap_or_else(|| {
            val.get("position")
                .and_then(Value::as_f64)
                .map(|p| (p.clamp(0.0, 1.0)) * length)
                .unwrap_or(0.0)
        });
    let error_hint = if state == "stopped" || state == "error" {
        Some(format!("vlc_state={state}"))
    } else {
        None
    };
    TrackedPlayerStatus {
        connected: true,
        position_secs: time,
        duration_secs: length,
        paused: state == "paused",
        backend: "vlc".to_string(),
        error_hint,
    }
}

pub fn query_tracked_player_status() -> TrackedPlayerStatus {
    let snapshot = active_backend()
        .lock()
        .map(|g| g.clone())
        .unwrap_or(ActiveTrackedBackend::None);
    match snapshot {
        ActiveTrackedBackend::Vlc { port, password } => query_vlc_http_status(port, &password),
        ActiveTrackedBackend::ExoPlayer => {
            if let Some((connected, pos, dur, paused)) =
                crate::platform::android_bridge::query_exoplayer_status()
            {
                TrackedPlayerStatus {
                    connected,
                    position_secs: pos,
                    duration_secs: dur,
                    paused,
                    backend: "exoplayer".to_string(),
                    error_hint: None,
                }
            } else {
                TrackedPlayerStatus {
                    connected: false,
                    position_secs: 0.0,
                    duration_secs: 0.0,
                    paused: false,
                    backend: "none".to_string(),
                    error_hint: Some("exoplayer:not_connected".to_string()),
                }
            }
        }
        ActiveTrackedBackend::Mpv | ActiveTrackedBackend::None => {
            let st = query_mpv_status();
            let error_hint = if st.connected {
                None
            } else {
                let err = crate::backend::mpv_ipc::last_mpv_ipc_error();
                let tail = crate::backend::mpv_ipc::last_mpv_log_tail();
                match (err, tail) {
                    (Some(e), Some(t)) => Some(format!("{e} | {t}")),
                    (Some(e), None) => Some(e),
                    (None, Some(t)) => Some(t),
                    (None, None) => None,
                }
            };
            TrackedPlayerStatus {
                connected: st.connected,
                position_secs: st.position_secs,
                duration_secs: st.duration_secs,
                paused: st.paused,
                backend: if st.connected { "mpv".to_string() } else { "none".to_string() },
                error_hint,
            }
        }
    }
}

fn toggle_vlc_http_pause(port: u16, password: &str) -> Result<bool, String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(320))
        .map_err(|_| "VLC HTTP не подключён".to_string())?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(450)));
    let auth = base64_encode(format!(":{password}").as_bytes());
    let req = format!(
        "GET /requests/status.json?command=pl_pause HTTP/1.1\r\n\
         Host: 127.0.0.1:{port}\r\n\
         Authorization: Basic {auth}\r\n\
         Connection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("VLC pause write: {e}"))?;
    let mut raw = Vec::with_capacity(4096);
    let _ = stream.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw);
    let body = text.split_once("\r\n\r\n").map(|(_, b)| b.trim()).unwrap_or("");
    let val: Value = serde_json::from_str(body)
        .map_err(|_| "Не удалось прочитать ответ VLC".to_string())?;
    let st = val
        .get("state")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    Ok(st == "paused")
}

pub fn toggle_tracked_player_pause() -> Result<bool, String> {
    let snapshot = active_backend()
        .lock()
        .map(|g| g.clone())
        .unwrap_or(ActiveTrackedBackend::None);
    match snapshot {
        ActiveTrackedBackend::Vlc { port, password } => toggle_vlc_http_pause(port, &password),
        ActiveTrackedBackend::ExoPlayer => {
            crate::platform::android_bridge::toggle_exoplayer_pause()
        }
        ActiveTrackedBackend::Mpv | ActiveTrackedBackend::None => {
            let res = crate::backend::mpv_ipc::toggle_mpv_pause();
            if let Err(ref err) = res {
                let low = err.to_ascii_lowercase();
                if low.contains("os error 2") || low.contains("не подключ") || low.contains("pipe") {
                    if let Ok(mut g) = active_backend().lock() {
                        *g = ActiveTrackedBackend::None;
                    }
                }
            }
            res
        }
    }
}
