//! Lightweight `mpv` JSON IPC helper (playback position resume & tracking).
//! Uses named pipe `\\.\pipe\asrx-mpv` on Windows and `/tmp/asrx-mpv.sock` on Unix.

#[cfg(target_os = "windows")]
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use serde::Serialize;
use serde_json::Value;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::backend::sidecars::find_binary_on_disk;

static VIDEO_IPC_SEQ: AtomicU64 = AtomicU64::new(1);

fn active_video_ipc_store() -> &'static Mutex<String> {
    static STORE: OnceLock<Mutex<String>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(default_ipc_path()))
}
fn last_ipc_error_store() -> &'static Mutex<Option<String>> {
    static STORE: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(None))
}
fn last_mpv_log_path_store() -> &'static Mutex<Option<String>> {
    static STORE: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(None))
}
fn set_last_ipc_error(msg: Option<String>) {
    if let Ok(mut g) = last_ipc_error_store().lock() { *g = msg; }
}
pub fn last_mpv_ipc_error() -> Option<String> {
    last_ipc_error_store().lock().ok().and_then(|g| g.clone())
}
fn is_mpv_teardown_noise(line: &str) -> bool {
    let low = line.to_ascii_lowercase();
    low.contains("destroying client handle")
        || low.contains("stopping remotecommandcenter")
        || low.contains("initialising input")
        || low.contains("uninit")
        || low.contains("exiting...")
}

fn is_mpv_error_line(line: &str) -> bool {
    let low = line.to_ascii_lowercase();
    low.contains("][e]")
        || low.contains("][f]")
        || low.contains("[error]")
        || low.contains("[fatal]")
        || low.contains("failed to open")
        || low.contains("connection refused")
        || low.contains("error loading")
        || low.contains("error parsing")
        || low.contains("unknown option")
        || low.contains("cannot ")
        || low.contains("could not")
        || low.contains("dyld")
        || low.contains("dlopen")
        || low.contains("abort")
        || low.contains("no video")
        || low.contains("vo/gpu") && low.contains("fail")
        || low.contains("libplacebo") && (low.contains("err") || low.contains("fail"))
        || low.contains("vulkan") && (low.contains("err") || low.contains("fail"))
        || low.contains("metal") && (low.contains("err") || low.contains("fail"))
}

pub fn last_mpv_log_tail() -> Option<String> {
    let mut paths: Vec<String> = Vec::new();
    if let Ok(g) = last_mpv_log_path_store().lock() {
        if let Some(p) = g.clone() {
            paths.push(p.replace("mpv-last.log", "mpv-stderr.log"));
            paths.push(p);
        }
    }
    let mut fallback: Option<String> = None;
    for path in paths {
        if let Ok(content) = std::fs::read_to_string(&path) {
            let lines: Vec<&str> = content
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            if lines.is_empty() {
                continue;
            }
            let errs: Vec<&str> = lines
                .iter()
                .copied()
                .filter(|l| is_mpv_error_line(l))
                .rev()
                .take(4)
                .collect();
            if !errs.is_empty() {
                return Some(
                    errs.into_iter()
                        .rev()
                        .collect::<Vec<_>>()
                        .join(" | ")
                        .chars()
                        .take(360)
                        .collect(),
                );
            }
            if fallback.is_none() {
                let useful: Vec<&str> = lines
                    .iter()
                    .copied()
                    .filter(|l| !is_mpv_teardown_noise(l))
                    .rev()
                    .take(4)
                    .collect();
                let chosen = if !useful.is_empty() {
                    useful
                } else {
                    lines.iter().copied().rev().take(4).collect()
                };
                fallback = Some(
                    chosen
                        .into_iter()
                        .rev()
                        .collect::<Vec<_>>()
                        .join(" | ")
                        .chars()
                        .take(320)
                        .collect(),
                );
            }
        }
    }
    fallback
}

#[derive(Debug, Clone, Serialize)]
pub struct MpvPlaybackStatus {
    pub connected: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub paused: bool,
}

pub fn default_ipc_path() -> String {
    if cfg!(target_os = "windows") {
        r"\\.\pipe\asrx-mpv".to_string()
    } else {
        "/tmp/asrx-mpv.sock".to_string()
    }
}

fn next_video_ipc_path() -> String {
    let seq = VIDEO_IPC_SEQ.fetch_add(1, Ordering::Relaxed);
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    if cfg!(target_os = "windows") {
        format!(r"\\.\pipe\asrx-mpv-{ms}-{seq}")
    } else {
        format!("/tmp/asrx-mpv-{ms}-{seq}.sock")
    }
}

pub fn active_ipc_path() -> String {
    active_video_ipc_store()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| default_ipc_path())
}

pub fn launch_mpv_with_ipc(
    userdata_dir: &Path,
    media_url: &str,
    title: &str,
    start_secs: Option<u64>,
) -> Result<u32, String> {
    let Some((bin_path, _)) = find_binary_on_disk(userdata_dir, &["mpv.exe", "mpv"]) else {
        return Err("Встроенный mpv не найден рядом с AsrX.exe или в UserData/Bin/".to_string());
    };
    launch_mpv_with_ipc_bin(userdata_dir, &bin_path, media_url, title, start_secs, &[])
}

fn spawn_mpv_once(
    userdata_dir: &Path,
    bin_path: &Path,
    ipc_path: &str,
    media_url: &str,
    title: &str,
    start_secs: Option<u64>,
    extra_args: &[String],
    macos_safe_vo: bool,
) -> Result<u32, String> {
    let logs_dir = userdata_dir.join("Logs");
    let _ = std::fs::create_dir_all(&logs_dir);
    let log_file = logs_dir.join("mpv-last.log");
    let _ = std::fs::write(&log_file, "");
    let err_file = logs_dir.join("mpv-stderr.log");
    let _ = std::fs::write(&err_file, "");
    if let Ok(mut g) = active_video_ipc_store().lock() {
        *g = ipc_path.to_string();
    }
    if let Ok(mut g) = last_mpv_log_path_store().lock() {
        *g = Some(log_file.to_string_lossy().to_string());
    }
    set_last_ipc_error(None);

    let mut cmd = Command::new(bin_path);
    cmd.arg(format!("--input-ipc-server={ipc_path}"))
        .arg(format!("--log-file={}", log_file.display()))
        .arg("--msg-level=ipc=v,cplayer=v,vo=v,stream=v,all=warn")
        .arg("--force-window=immediate")
        .arg(format!("--force-media-title={title}"))
        .arg("--keep-open=no");
    if macos_safe_vo {
        cmd.arg("--vo=gpu").arg("--gpu-context=cocoa").arg("--hwdec=no");
    } else if let Ok(raw) = std::fs::read_to_string(userdata_dir.join("player_settings.json")) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            let section = val.get("player").unwrap_or(&val);
            if let Some(rm) = section.get("render_mode").and_then(Value::as_str) {
                match rm {
                    "gpu" => {
                        cmd.arg("--vo=gpu");
                    }
                    "sw" => {
                        cmd.arg("--hwdec=no");
                    }
                    _ => {}
                }
            }
            if extra_args.is_empty() {
                if let Some(extra) = section
                    .get("extra_args")
                    .or_else(|| section.get("custom_args"))
                    .and_then(Value::as_str)
                {
                    for tok in extra.split_whitespace() {
                        cmd.arg(tok);
                    }
                }
            }
        }
    }
    for tok in extra_args {
        if !tok.is_empty() {
            cmd.arg(tok);
        }
    }
    if let Some(ss) = start_secs.filter(|&s| s >= 5) {
        cmd.arg(format!("--start={ss}"));
    }
    let err_stdio = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&err_file)
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());
    cmd.arg(media_url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(err_stdio);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить mpv ({}): {e}", bin_path.display()))?;
    std::thread::sleep(std::time::Duration::from_millis(280));
    if let Ok(Some(status)) = child.try_wait() {
        let tail = last_mpv_log_tail().unwrap_or_else(|| "stderr/log пуст".to_string());
        let tail_low = tail.to_ascii_lowercase();
        let reason = if tail_low.contains("connection refused") || tail_low.contains("failed to open") {
            " | reason=stream_unreachable"
        } else {
            ""
        };
        return Err(format!("mpv завершился сразу ({status}{reason}): {tail}"));
    }
    crate::platform::process_guard::assign_child(&child, true);
    let pid = child.id();
    crate::backend::process_mgr::ProcessManager::record_auxiliary_pid(userdata_dir, "mpv_ipc", pid);
    Ok(pid)
}

pub fn launch_mpv_with_ipc_bin(
    userdata_dir: &Path,
    bin_path: &Path,
    media_url: &str,
    title: &str,
    start_secs: Option<u64>,
    extra_args: &[String],
) -> Result<u32, String> {
    let _ = crate::backend::process_mgr::ProcessManager::stop_auxiliary_pid(
        userdata_dir,
        "mpv_ipc",
        bin_path,
    );
    let ipc_path = next_video_ipc_path();
    match spawn_mpv_once(userdata_dir, bin_path, &ipc_path, media_url, title, start_secs, extra_args, false) {
        Ok(pid) => Ok(pid),
        Err(first_err) => {
            #[cfg(target_os = "macos")]
            {
                let low = first_err.to_ascii_lowercase();
                let is_stream_err = low.contains("reason=stream_unreachable")
                    || low.contains("connection refused")
                    || low.contains("failed to open");
                let looks_vo_err = low.contains("vo/")
                    || low.contains("gpu")
                    || low.contains("metal")
                    || low.contains("vulkan")
                    || low.contains("libplacebo")
                    || low.contains("cocoa")
                    || low.contains("exit status: 2")
                    || low.contains("exit status: 1");
                if !is_stream_err && looks_vo_err {
                    let retry_ipc = next_video_ipc_path();
                    return spawn_mpv_once(
                        userdata_dir,
                        bin_path,
                        &retry_ipc,
                        media_url,
                        title,
                        start_secs,
                        extra_args,
                        true,
                    )
                    .map_err(|e2| format!("{first_err}; retry=safe_cocoa не помог: {e2}"));
                }
            }
            Err(first_err)
        }
    }
}

fn ipc_get_property(ipc_path: &str, prop: &str) -> Option<Value> {
    let payload = serde_json::json!({ "command": ["get_property", prop], "request_id": 1 });
    ipc_send_raw(ipc_path, &payload)
        .and_then(|v| v.get("data").cloned())
        .filter(|d| !d.is_null())
}

pub fn query_mpv_status() -> MpvPlaybackStatus {
    let ipc = active_ipc_path();
    let Some(pause_val) = ipc_get_property(&ipc, "pause") else {
        return MpvPlaybackStatus {
            connected: false,
            position_secs: 0.0,
            duration_secs: 0.0,
            paused: false,
        };
    };
    let pos = ipc_get_property(&ipc, "time-pos").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let dur = ipc_get_property(&ipc, "duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
    MpvPlaybackStatus {
        connected: true,
        position_secs: pos,
        duration_secs: dur,
        paused: pause_val.as_bool().unwrap_or(false),
    }
}

pub fn toggle_mpv_pause() -> Result<bool, String> {
    let ipc = active_ipc_path();
    let cur = ipc_get_property(&ipc, "pause")
        .and_then(|v| v.as_bool())
        .ok_or_else(|| {
            let err_note = last_mpv_ipc_error().unwrap_or_else(|| "нет ответа".to_string());
            let tail = last_mpv_log_tail()
                .map(|t| format!(" | log: {t}"))
                .unwrap_or_default();
            format!("mpv IPC не подключён ({ipc}: {err_note}){tail}")
        })?;
    let next = !cur;
    let payload = serde_json::json!({ "command": ["set_property", "pause", next], "request_id": 2 });
    ipc_send_raw(&ipc, &payload).ok_or_else(|| {
        let err_note = last_mpv_ipc_error().unwrap_or_else(|| "ошибка записи".to_string());
        format!("Не удалось переключить паузу mpv ({err_note})")
    })?;
    Ok(next)
}

#[derive(Debug, Clone, Serialize)]
pub struct HumMpvStatus {
    pub connected: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub paused: bool,
    pub eof_reached: bool,
    pub volume: f64,
    pub idle_active: bool,
    pub buffering: bool,
}

pub fn hum_ipc_path() -> String {
    if cfg!(target_os = "windows") {
        r"\\.\pipe\asrx-hum-mpv".to_string()
    } else {
        "/tmp/asrx-hum-mpv.sock".to_string()
    }
}

fn ipc_send_raw(ipc_path: &str, payload: &Value) -> Option<Value> {
    let line_str = format!("{}\n", serde_json::to_string(payload).ok()?);
    #[cfg(target_os = "windows")]
    {
        let mut last_err: Option<std::io::Error> = None;
        let mut file_opt = None;
        for attempt in 0..4 {
            match OpenOptions::new().read(true).write(true).open(ipc_path) {
                Ok(f) => {
                    file_opt = Some(f);
                    break;
                }
                Err(e) => {
                    let is_busy = e.raw_os_error() == Some(231);
                    last_err = Some(e);
                    if is_busy && attempt < 3 {
                        std::thread::sleep(std::time::Duration::from_millis(25));
                        continue;
                    }
                    break;
                }
            }
        }
        let Some(mut f) = file_opt else {
            if let Some(e) = last_err {
                set_last_ipc_error(Some(format!("open os={:?}: {e}", e.raw_os_error())));
            }
            return None;
        };
        if let Err(e) = f.write_all(line_str.as_bytes()) {
            set_last_ipc_error(Some(format!("write: {e}")));
            return None;
        }
        let _ = f.flush();
        let mut reader = BufReader::new(f);
        for _ in 0..8 {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                        if v.get("error").is_some() || v.get("data").is_some() {
                            set_last_ipc_error(None);
                            return Some(v);
                        }
                    }
                }
                Err(e) => {
                    set_last_ipc_error(Some(format!("read: {e}")));
                    return None;
                }
            }
        }
        set_last_ipc_error(Some("empty_reply".to_string()));
        None
    }
    #[cfg(not(target_os = "windows"))]
    {
        use std::os::unix::net::UnixStream;
        let mut s = match UnixStream::connect(ipc_path) {
            Ok(s) => s,
            Err(e) => {
                set_last_ipc_error(Some(format!("connect: {e}")));
                return None;
            }
        };
        let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(350)));
        if let Err(e) = s.write_all(line_str.as_bytes()) {
            set_last_ipc_error(Some(format!("write: {e}")));
            return None;
        }
        let _ = s.flush();
        let mut reader = BufReader::new(s);
        for _ in 0..8 {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                        if v.get("error").is_some() || v.get("data").is_some() {
                            set_last_ipc_error(None);
                            return Some(v);
                        }
                    }
                }
                Err(e) => {
                    set_last_ipc_error(Some(format!("read: {e}")));
                    return None;
                }
            }
        }
        set_last_ipc_error(Some("empty_reply".to_string()));
        None
    }
}

pub fn hum_mpv_play(
    userdata_dir: &Path,
    media_url: &str,
    title: &str,
    volume_pct: f64,
    replay_gain: bool,
) -> Result<u32, String> {
    let ipc_path = hum_ipc_path();
    let vol = volume_pct.clamp(0.0, 130.0);
    let rg_val = if replay_gain { "track" } else { "no" };

    // Reuse existing headless mpv audio instance if pipe responds cleanly.
    if ipc_send_raw(
        &ipc_path,
        &serde_json::json!({ "command": ["loadfile", media_url, "replace"], "request_id": 10 }),
    )
    .and_then(|v| v.get("error").and_then(Value::as_str).map(|s| s == "success"))
    .unwrap_or(false)
    {
        let _ = ipc_send_raw(
            &ipc_path,
            &serde_json::json!({ "command": ["set_property", "force-media-title", title] }),
        );
        let _ = ipc_send_raw(
            &ipc_path,
            &serde_json::json!({ "command": ["set_property", "volume", vol] }),
        );
        let _ = ipc_send_raw(
            &ipc_path,
            &serde_json::json!({ "command": ["set_property", "replaygain", rg_val] }),
        );
        let _ = ipc_send_raw(
            &ipc_path,
            &serde_json::json!({ "command": ["set_property", "pause", false] }),
        );
        return Ok(0);
    }

    let Some((bin_path, _)) = find_binary_on_disk(userdata_dir, &["mpv.exe", "mpv"]) else {
        return Err("Встроенный mpv не найден рядом с AsrX.exe или в UserData/Bin/".to_string());
    };
    let mut cmd = Command::new(&bin_path);
    cmd.arg("--no-video")
        .arg("--force-window=no")
        .arg("--no-terminal")
        .arg("--idle=yes")
        .arg("--keep-open=yes")
        .arg("--audio-display=no")
        .arg("--ytdl=no")
        .arg("--cache=yes")
        .arg("--demuxer-max-bytes=24M")
        .arg("--network-timeout=15")
        .arg("--force-seekable=yes")
        .arg(format!("--volume={vol:.0}"))
        .arg(format!("--replaygain={rg_val}"))
        .arg(format!("--force-media-title={title}"))
        .arg(format!("--input-ipc-server={ipc_path}"))
        .arg(media_url);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить mpv для Hum: {e}"))?;
    std::thread::sleep(std::time::Duration::from_millis(80));
    if let Ok(Some(status)) = child.try_wait() {
        return Err(format!("mpv для Hum завершился сразу (код: {status})"));
    }
    crate::platform::process_guard::assign_child(&child, true);
    let pid = child.id();
    crate::backend::process_mgr::ProcessManager::record_auxiliary_pid(userdata_dir, "hum_mpv", pid);

    // Wait briefly so the IPC named pipe / Unix socket exists before UI status polling starts.
    for _ in 0..16 {
        if ipc_get_property(&ipc_path, "idle-active").is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(55));
    }
    Ok(pid)
}

pub fn hum_mpv_command(args: Vec<Value>) -> Result<Value, String> {
    let ipc_path = hum_ipc_path();
    let payload = serde_json::json!({ "command": args, "request_id": 11 });
    ipc_send_raw(&ipc_path, &payload)
        .ok_or_else(|| "Hum mpv IPC не подключён".to_string())
}

pub fn hum_mpv_status() -> HumMpvStatus {
    let ipc_path = hum_ipc_path();
    let Some(idle_val) = ipc_get_property(&ipc_path, "idle-active") else {
        return HumMpvStatus {
            connected: false,
            position_secs: 0.0,
            duration_secs: 0.0,
            paused: false,
            eof_reached: false,
            volume: 85.0,
            idle_active: false,
            buffering: false,
        };
    };
    let idle_active = idle_val.as_bool().unwrap_or(false);
    if idle_active {
        let volume = ipc_get_property(&ipc_path, "volume")
            .and_then(|v| v.as_f64())
            .unwrap_or(85.0);
        return HumMpvStatus {
            connected: true,
            position_secs: 0.0,
            duration_secs: 0.0,
            paused: false,
            eof_reached: false,
            volume,
            idle_active: true,
            buffering: false,
        };
    }

    let pos_opt = ipc_get_property(&ipc_path, "time-pos").and_then(|v| v.as_f64());
    let dur = ipc_get_property(&ipc_path, "duration")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let paused = ipc_get_property(&ipc_path, "pause")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let eof_reached = ipc_get_property(&ipc_path, "eof-reached")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let paused_cache = ipc_get_property(&ipc_path, "paused-for-cache")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let volume = ipc_get_property(&ipc_path, "volume")
        .and_then(|v| v.as_f64())
        .unwrap_or(85.0);
    HumMpvStatus {
        connected: true,
        position_secs: pos_opt.unwrap_or(0.0),
        duration_secs: dur,
        paused,
        eof_reached,
        volume,
        idle_active: false,
        buffering: pos_opt.is_none() || paused_cache,
    }
}
