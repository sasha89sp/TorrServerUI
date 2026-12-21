//! Live MPEG-TS remux & AAC transcode streamer for Smart TV DLNA playback (`/tv-remux/<id>/<gen>/stream.ts`).
//! Enables instant server-side seeking (`-ss`), audio-track switching, and legacy ~10-year-old TV compatibility.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::process::{Child, Command};

use super::lan_bridge_http::{write_simple_response, ParsedHttpRequest};
use super::lan_bridge_telemetry::LanBridgeTelemetry;

const DLNA_REMUX_FEATURES: &str =
    "DLNA.ORG_OP=00;DLNA.ORG_CI=1;DLNA.ORG_FLAGS=01700000000000000000000000000000";

#[derive(Debug, Clone)]
pub struct TvRemuxSpec {
    pub session_id: String,
    pub generation: u64,
    pub ffmpeg_exe: PathBuf,
    pub source_input: String,
    pub auth_header: Option<String>,
    pub start_secs: u64,
    pub audio_index: Option<usize>,
    pub transcode_aac: bool,
}

#[derive(Default)]
pub struct TvRemuxRegistry {
    active_spec: Mutex<Option<TvRemuxSpec>>,
    active_child: tokio::sync::Mutex<Option<(u64, Child)>>,
    run_seq: AtomicU64,
}

impl TvRemuxRegistry {
    pub fn set_session(&self, spec: TvRemuxSpec) {
        if let Ok(mut guard) = self.active_spec.lock() {
            *guard = Some(spec);
        }
    }

    pub fn clear_session_sync(&self) {
        if let Ok(mut guard) = self.active_spec.lock() {
            *guard = None;
        }
        if let Ok(mut cg) = self.active_child.try_lock() {
            if let Some((_, mut child)) = cg.take() {
                let _ = child.start_kill();
            }
        }
    }

    pub async fn stop_active_child(&self) {
        let taken = {
            let mut cg = self.active_child.lock().await;
            cg.take()
        };
        if let Some((_, mut child)) = taken {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
    }

    pub async fn stop_all(&self) {
        if let Ok(mut guard) = self.active_spec.lock() {
            *guard = None;
        }
        self.stop_active_child().await;
    }

    fn get_matching_spec(&self, session_id: &str) -> Option<TvRemuxSpec> {
        self.active_spec
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .filter(|s| s.session_id == session_id)
    }
}

pub(super) async fn handle_tv_remux_request(
    stream: &mut TcpStream,
    req: &ParsedHttpRequest,
    registry: &Arc<TvRemuxRegistry>,
    telemetry: &Arc<LanBridgeTelemetry>,
    head_only: bool,
) -> bool {
    let Some(rest) = req.path.strip_prefix("/tv-remux/") else {
        return false;
    };
    let mut parts = rest.split('/');
    let session_id = parts.next().unwrap_or("");
    let gen_opt = parts.next().and_then(|g| g.parse::<u64>().ok());
    let Some(spec) = registry
        .get_matching_spec(session_id)
        .filter(|s| gen_opt.map(|g| g == s.generation).unwrap_or(true))
    else {
        write_simple_response(
            stream,
            "404 Not Found",
            "text/plain",
            b"TV remux session inactive",
            head_only,
        )
        .await;
        return true;
    };

    if head_only {
        let hdr = concat_remux_headers();
        let _ = stream.write_all(hdr.as_bytes()).await;
        let _ = stream.flush().await;
        return true;
    }

    registry.stop_active_child().await;

    let mut cmd = Command::new(&spec.ffmpeg_exe);
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
    let is_http =
        spec.source_input.starts_with("http://") || spec.source_input.starts_with("https://");
    if is_http {
        cmd.args([
            "-reconnect",
            "1",
            "-reconnect_streamed",
            "1",
            "-reconnect_delay_max",
            "2",
        ]);
        if let Some(ref auth) = spec.auth_header {
            let trimmed = auth.trim();
            if !trimmed.is_empty() {
                cmd.args(["-headers", &format!("Authorization: {trimmed}\r\n")]);
            }
        }
    }
    if spec.start_secs > 0 {
        cmd.args(["-ss", &spec.start_secs.to_string()]);
    }
    cmd.args(["-i", &spec.source_input]);
    cmd.args(["-map", "0:v:0?"]);
    let audio_map = match spec.audio_index {
        Some(idx) => format!("0:a:{idx}?"),
        None => "0:a:0?".to_string(),
    };
    cmd.args(["-map", &audio_map, "-sn", "-c:v", "copy"]);
    if spec.transcode_aac {
        cmd.args(["-c:a", "aac", "-b:a", "192k", "-ac", "2", "-ar", "48000"]);
    } else {
        cmd.args(["-c:a", "copy"]);
    }
    cmd.args(["-f", "mpegts", "-muxdelay", "0", "pipe:1"]);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(0x0800_0000);
    }

    let Ok(mut child) = cmd.spawn() else {
        write_simple_response(
            stream,
            "500 Internal Server Error",
            "text/plain",
            b"Failed to start ffmpeg remux",
            false,
        )
        .await;
        return true;
    };

    if let Some(pid) = child.id() {
        torrserver_platform::register_sidecar_pid("ffmpeg", pid, true);
    }

    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill().await;
        return true;
    };

    let run_id = registry.run_seq.fetch_add(1, Ordering::Relaxed) + 1;
    {
        let mut cg = registry.active_child.lock().await;
        *cg = Some((run_id, child));
    }

    let _stream_guard = telemetry.begin_stream();
    let hdr = concat_remux_headers();
    if stream.write_all(hdr.as_bytes()).await.is_err() {
        cleanup_run_child(registry, run_id).await;
        return true;
    }

    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match stdout.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => {
                if stream.write_all(&buf[..n]).await.is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let _ = stream.flush().await;
    cleanup_run_child(registry, run_id).await;
    true
}

async fn cleanup_run_child(registry: &Arc<TvRemuxRegistry>, run_id: u64) {
    let taken = {
        let mut cg = registry.active_child.lock().await;
        if cg.as_ref().map(|(id, _)| *id) == Some(run_id) {
            cg.take()
        } else {
            None
        }
    };
    if let Some((_, mut child)) = taken {
        let _ = child.kill().await;
        let _ = child.wait().await;
    }
}

fn concat_remux_headers() -> String {
    format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: video/mp2t\r\n\
         Accept-Ranges: none\r\n\
         Access-Control-Allow-Origin: *\r\n\
         transferMode.dlna.org: Streaming\r\n\
         contentFeatures.dlna.org: {DLNA_REMUX_FEATURES}\r\n\
         Cache-Control: no-store\r\n\
         Connection: close\r\n\r\n"
    )
}
