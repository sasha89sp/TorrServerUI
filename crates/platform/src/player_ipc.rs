use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::player::launch_video_player_with_title;

static IPC_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub struct PlayerLaunchRequest<'a> {
    pub player_exe: Option<&'a Path>,
    pub custom_args: &'a str,
    pub target: &'a str,
    pub media_title: Option<&'a str>,
    pub start_secs: Option<u64>,
}

/// Active IPC control handle for a launched video player (MPV, VLC, or built-in Android ExoPlayer).
pub enum PlayerIpcHandle {
    Mpv {
        child: Child,
        ipc_endpoint: String,
    },
    Vlc {
        child: Child,
        port: u16,
        password: String,
    },
    AndroidBuiltin {
        target_url: String,
    },
}

impl PlayerIpcHandle {
    pub fn is_alive(&mut self) -> bool {
        match self {
            Self::Mpv { child, .. } | Self::Vlc { child, .. } => {
                matches!(child.try_wait(), Ok(None))
            }
            Self::AndroidBuiltin { target_url } => {
                crate::android_video::poll_builtin_video_status(target_url)
                    .map(|(active, _)| active)
                    .unwrap_or(false)
            }
        }
    }

    pub fn vlc_http_endpoint(&self) -> Option<(u16, String)> {
        match self {
            Self::Vlc { port, password, .. } => Some((*port, password.clone())),
            Self::Mpv { .. } | Self::AndroidBuiltin { .. } => None,
        }
    }

    /// Synchronously polls `(position_secs, duration_secs)` from MPV IPC socket/pipe.
    pub fn poll_mpv_position(&self) -> Option<(u64, u64)> {
        let Self::Mpv { ipc_endpoint, .. } = self else {
            return None;
        };
        query_mpv_ipc_position(ipc_endpoint)
    }

    /// Polls `(active, Option<(position_secs, duration_secs)>)` from built-in Android ExoPlayer.
    pub fn poll_builtin_position(&self) -> Option<(bool, Option<(u64, u64)>)> {
        let Self::AndroidBuiltin { target_url } = self else {
            return None;
        };
        Some(
            crate::android_video::poll_builtin_video_status(target_url)
                .unwrap_or((false, None)),
        )
    }
}

impl Drop for PlayerIpcHandle {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Self::Mpv { ipc_endpoint, .. } = self {
            let _ = std::fs::remove_file(ipc_endpoint);
        }
    }
}

/// Launches the configured video player with resume offset (`--start` / `--start-time` / `/start`)
/// and attaches an IPC handle for MPV/IINA (pipe/Unix socket) or VLC (ephemeral loopback HTTP)
/// so playback position in seconds can be persisted and synced across devices.
pub fn launch_video_player_with_ipc(
    req: PlayerLaunchRequest<'_>,
) -> Result<Option<PlayerIpcHandle>, String> {
    let Some(exe) = req.player_exe.filter(|p| p.is_file()) else {
        #[cfg(target_os = "android")]
        if crate::android_video::prefer_builtin_android_player() {
            let tracked = crate::android_video::open_builtin_video_player_tracked(
                req.target,
                req.media_title.unwrap_or(""),
                req.start_secs.unwrap_or(0),
            )?;
            return Ok(if tracked {
                Some(PlayerIpcHandle::AndroidBuiltin {
                    target_url: req.target.to_string(),
                })
            } else {
                None
            });
        }
        launch_video_player_with_title(
            req.player_exe,
            req.custom_args,
            req.target,
            req.media_title,
        )?;
        return Ok(None);
    };

    let exe_lower = exe.to_string_lossy().to_ascii_lowercase();
    let is_mpv = exe_lower.contains("mpv") || exe_lower.contains("iina");
    let is_vlc = exe_lower.contains("vlc");
    let is_mpc = exe_lower.contains("mpc-hc") || exe_lower.contains("mpc-be");
    let resume_secs = req.start_secs.filter(|&s| s >= 10);

    if !is_mpv && !is_vlc && (!is_mpc || resume_secs.is_none()) {
        launch_video_player_with_title(Some(exe), req.custom_args, req.target, req.media_title)?;
        return Ok(None);
    }

    let mut cmd = Command::new(exe);
    if let Some(parent) = exe.parent().filter(|p| p.is_dir()) {
        cmd.current_dir(parent);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());

    let parsed_custom = split_cli_args_ipc(req.custom_args);
    let mut handle_spec: Option<IpcKind> = None;

    if is_mpv {
        if let Some(title) = req.media_title.map(str::trim).filter(|t| !t.is_empty()) {
            cmd.arg(format!("--force-media-title={title}"));
        }
        if let Some(secs) = resume_secs {
            cmd.arg(format!("--start={secs}"));
        }
        let has_custom_ipc = parsed_custom
            .iter()
            .any(|a| a.starts_with("--input-ipc-server"));
        if !has_custom_ipc {
            let endpoint = build_mpv_ipc_endpoint();
            cmd.arg(format!("--input-ipc-server={endpoint}"));
            handle_spec = Some(IpcKind::Mpv(endpoint));
        }
    } else if is_vlc {
        if let Some(secs) = resume_secs {
            cmd.arg(format!("--start-time={secs}"));
        }
        let has_net_cache = parsed_custom
            .iter()
            .any(|a| a.contains("network-caching"));
        if !has_net_cache {
            cmd.arg("--network-caching=3000");
        }
        let has_custom_http = parsed_custom.iter().any(|a| a.contains("http-port"));
        if !has_custom_http {
            if let Some(port) = pick_ephemeral_loopback_port() {
                let password = generate_ephemeral_token();
                cmd.arg("--extraintf=http");
                cmd.arg("--http-host=127.0.0.1");
                cmd.arg(format!("--http-port={port}"));
                cmd.arg(format!("--http-password={password}"));
                handle_spec = Some(IpcKind::Vlc { port, password });
            }
        }
    } else if is_mpc {
        if let Some(secs) = resume_secs {
            cmd.arg("/start");
            cmd.arg((secs.saturating_mul(1000)).to_string());
        }
    }

    for arg in parsed_custom {
        cmd.arg(arg);
    }
    cmd.arg(req.target);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to launch {}: {e}", exe.display()))?;
    crate::process_guard::register_sidecar_child("player", &child, false);
    std::thread::sleep(std::time::Duration::from_millis(160));
    if let Ok(Some(status)) = child.try_wait() {
        if !status.success() {
            return Err(format!(
                "{} exited immediately (code {:?})",
                exe.display(),
                status.code()
            ));
        }
    }

    let handle = match handle_spec {
        Some(IpcKind::Mpv(ipc_endpoint)) => Some(PlayerIpcHandle::Mpv {
            child,
            ipc_endpoint,
        }),
        Some(IpcKind::Vlc { port, password }) => Some(PlayerIpcHandle::Vlc {
            child,
            port,
            password,
        }),
        None => None,
    };
    Ok(handle)
}

enum IpcKind {
    Mpv(String),
    Vlc { port: u16, password: String },
}

fn build_mpv_ipc_endpoint() -> String {
    let seq = IPC_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    #[cfg(target_os = "windows")]
    {
        format!(r"\\.\pipe\torrserverui-mpv-{pid}-{seq}")
    }
    #[cfg(not(target_os = "windows"))]
    {
        let dir = std::env::temp_dir();
        dir.join(format!("torrserverui-mpv-{pid}-{seq}.sock"))
            .display()
            .to_string()
    }
}

fn pick_ephemeral_loopback_port() -> Option<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    drop(listener);
    Some(port)
}

fn generate_ephemeral_token() -> String {
    let seq = IPC_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mix = nanos
        .wrapping_mul(6364136223846793005)
        .wrapping_add(seq.wrapping_mul(1442695040888963407));
    format!("ts{mix:012x}")
}

fn query_mpv_ipc_position(endpoint: &str) -> Option<(u64, u64)> {
    #[cfg(target_os = "windows")]
    {
        let mut pipe = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(endpoint)
            .ok()?;
        let pos = send_mpv_get_number(&mut pipe, "time-pos")?;
        let dur = send_mpv_get_number(&mut pipe, "duration").unwrap_or(0.0);
        Some((pos.max(0.0) as u64, dur.max(0.0) as u64))
    }
    #[cfg(unix)]
    {
        use std::os::unix::net::UnixStream;
        let mut sock = UnixStream::connect(endpoint).ok()?;
        let _ = sock.set_read_timeout(Some(std::time::Duration::from_millis(600)));
        let _ = sock.set_write_timeout(Some(std::time::Duration::from_millis(600)));
        let pos = send_mpv_get_number(&mut sock, "time-pos")?;
        let dur = send_mpv_get_number(&mut sock, "duration").unwrap_or(0.0);
        Some((pos.max(0.0) as u64, dur.max(0.0) as u64))
    }
}

fn send_mpv_get_number<S: std::io::Read + Write>(stream: &mut S, prop: &str) -> Option<f64> {
    let cmd = format!("{{\"command\":[\"get_property\",\"{prop}\"]}}\n");
    stream.write_all(cmd.as_bytes()).ok()?;
    stream.flush().ok()?;
    let mut reader = BufReader::new(stream);
    for _ in 0..4 {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        if line.contains("\"error\":\"success\"") {
            return extract_json_number_field(&line, "\"data\":");
        }
        if line.contains("\"error\":") {
            return None;
        }
    }
    None
}

fn extract_json_number_field(line: &str, needle: &str) -> Option<f64> {
    let idx = line.find(needle)? + needle.len();
    let rest = line[idx..].trim_start();
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-')
        .unwrap_or(rest.len());
    rest[..end].parse::<f64>().ok()
}

fn split_cli_args_ipc(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in raw.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_mpv_ipc_numeric_data() {
        let line = r#"{"data":1452.73,"request_id":0,"error":"success"}"#;
        let val = extract_json_number_field(line, "\"data\":").expect("number");
        assert!((val - 1452.73).abs() < 0.01);
    }
}
