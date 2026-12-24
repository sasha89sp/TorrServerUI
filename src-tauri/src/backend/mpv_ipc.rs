//! Lightweight `mpv` JSON IPC helper (playback position resume & tracking).
//! Uses named pipe `\\.\pipe\asrx-mpv` on Windows and `/tmp/asrx-mpv.sock` on Unix.

#[cfg(target_os = "windows")]
use std::fs::OpenOptions;
use std::io::{Read, Write};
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
    let ipc_path = default_ipc_path();
    let mut cmd = Command::new(&bin_path);
    cmd.arg(format!("--input-ipc-server={ipc_path}"))
        .arg(format!("--force-media-title={title}"))
        .arg("--keep-open=no");
    if let Ok(raw) = std::fs::read_to_string(userdata_dir.join("player_settings.json")) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            if let Some(rm) = val.get("render_mode").and_then(Value::as_str) {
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
            if let Some(extra) = val.get("extra_args").and_then(Value::as_str) {
                for tok in extra.split_whitespace() {
                    cmd.arg(tok);
                }
            }
        }
    }
    if let Some(ss) = start_secs.filter(|&s| s > 0) {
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
    #[cfg(target_os = "windows")]
    {
        let mut f = OpenOptions::new().read(true).write(true).open(ipc_path).ok()?;
        let req = format!("{{\"command\":[\"get_property\",\"{prop}\"]}}\n");
        f.write_all(req.as_bytes()).ok()?;
        let mut buf = [0u8; 512];
        let n = f.read(&mut buf).ok()?;
        let resp: Value = serde_json::from_slice(&buf[..n]).ok()?;
        resp.get("data").cloned()
    }
    #[cfg(not(target_os = "windows"))]
    {
        use std::os::unix::net::UnixStream;
        let mut s = UnixStream::connect(ipc_path).ok()?;
        let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(300)));
        let req = format!("{{\"command\":[\"get_property\",\"{prop}\"]}}\n");
        s.write_all(req.as_bytes()).ok()?;
        let mut buf = [0u8; 512];
        let n = s.read(&mut buf).ok()?;
        let resp: Value = serde_json::from_slice(&buf[..n]).ok()?;
        resp.get("data").cloned()
    }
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
