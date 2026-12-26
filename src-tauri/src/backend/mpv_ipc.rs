//! Lightweight `mpv` JSON IPC helper (playback position resume & tracking).
//! Uses named pipe `\\.\pipe\asrx-mpv` on Windows and `/tmp/asrx-mpv.sock` on Unix.

#[cfg(target_os = "windows")]
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use serde::Serialize;
use serde_json::Value;

use crate::backend::sidecars::find_binary_on_disk;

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

pub fn launch_mpv_with_ipc_bin(
    userdata_dir: &Path,
    bin_path: &Path,
    media_url: &str,
    title: &str,
    start_secs: Option<u64>,
    extra_args: &[String],
) -> Result<u32, String> {
    let ipc_path = default_ipc_path();
    let mut cmd = Command::new(bin_path);
    cmd.arg(format!("--input-ipc-server={ipc_path}"))
        .arg("--force-window=immediate")
        .arg(format!("--force-media-title={title}"))
        .arg("--keep-open=no");
    if let Ok(raw) = std::fs::read_to_string(userdata_dir.join("player_settings.json")) {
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
    cmd.arg(media_url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить mpv: {e}"))?;
    crate::platform::process_guard::assign_child(&child, true);
    let pid = child.id();
    crate::backend::process_mgr::ProcessManager::record_auxiliary_pid(userdata_dir, "mpv_ipc", pid);
    Ok(pid)
}

fn ipc_get_property(ipc_path: &str, prop: &str) -> Option<Value> {
    let payload = serde_json::json!({ "command": ["get_property", prop] });
    ipc_send_raw(ipc_path, &payload)
        .and_then(|v| v.get("data").cloned())
        .filter(|d| !d.is_null())
}

pub fn query_mpv_status() -> MpvPlaybackStatus {
    let ipc = default_ipc_path();
    let Some(pos_val) = ipc_get_property(&ipc, "time-pos") else {
        return MpvPlaybackStatus {
            connected: false,
            position_secs: 0.0,
            duration_secs: 0.0,
            paused: false,
        };
    };
    let dur = ipc_get_property(&ipc, "duration")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let paused = ipc_get_property(&ipc, "pause")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    MpvPlaybackStatus {
        connected: true,
        position_secs: pos_val.as_f64().unwrap_or(0.0),
        duration_secs: dur,
        paused,
    }
}

pub fn toggle_mpv_pause() -> Result<bool, String> {
    let ipc = default_ipc_path();
    let cur = ipc_get_property(&ipc, "pause")
        .and_then(|v| v.as_bool())
        .ok_or_else(|| "mpv IPC не подключён".to_string())?;
    let next = !cur;
    let payload = serde_json::json!({ "command": ["set_property", "pause", next] });
    ipc_send_raw(&ipc, &payload).ok_or_else(|| "Не удалось переключить паузу mpv".to_string())?;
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
        let mut f = OpenOptions::new().read(true).write(true).open(ipc_path).ok()?;
        f.write_all(line_str.as_bytes()).ok()?;
        let _ = f.flush();
        let mut reader = BufReader::new(f);
        for _ in 0..8 {
            let mut line = String::new();
            let n = reader.read_line(&mut line).ok()?;
            if n == 0 {
                break;
            }
            if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                if v.get("error").is_some() || v.get("data").is_some() {
                    return Some(v);
                }
            }
        }
        None
    }
    #[cfg(not(target_os = "windows"))]
    {
        use std::os::unix::net::UnixStream;
        let mut s = UnixStream::connect(ipc_path).ok()?;
        let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(350)));
        s.write_all(line_str.as_bytes()).ok()?;
        let _ = s.flush();
        let mut reader = BufReader::new(s);
        for _ in 0..8 {
            let mut line = String::new();
            let n = reader.read_line(&mut line).ok()?;
            if n == 0 {
                break;
            }
            if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                if v.get("error").is_some() || v.get("data").is_some() {
                    return Some(v);
                }
            }
        }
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

    let child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить mpv для Hum: {e}"))?;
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
