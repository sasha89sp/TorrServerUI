//! On-demand FFmpeg HLS (`.m3u8` + `.ts`) remux manager with HW→CPU fallback,
//! strict session/segment validation, idle GC, and exit cleanup.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{header, StatusCode};
use axum::response::Response;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::oneshot;
use tokio_util::io::ReaderStream;

use crate::backend::lan_axum_helpers::{attach_cors_headers, simple_response};
pub use crate::backend::tv_remux_video::resolve_ffmpeg_binary;

const HLS_IDLE_TIMEOUT_SECS: u64 = 180;
const HLS_READY_TIMEOUT_MS: u64 = 8500;
const HLS_READY_SEEK_TIMEOUT_MS: u64 = 17_000;
const HLS_MAX_SESSIONS: usize = 3;

static HLS_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct HlsRemuxParams {
    pub media_url: String,
    #[serde(default)]
    pub seek_secs: u64,
    #[serde(default)]
    pub audio_idx: usize,
    #[serde(default)]
    pub audio_codec: String,
    #[serde(default)]
    pub aspect_mode: String,
    #[serde(default)]
    pub force_h264_1080p: bool,
    #[serde(default)]
    pub tonemap_hdr: bool,
    #[serde(default = "default_auto")]
    pub audio_mode: String,
    #[serde(default = "default_auto")]
    pub encoder_mode: String,
    #[serde(default)]
    pub is_samsung: bool,
    #[serde(default)]
    pub owner_key: String,
}

fn default_auto() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone, Serialize)]
pub struct HlsSessionInfo {
    pub session_id: String,
    pub playlist_url: String,
    pub encoder: String,
    pub audio_plan: String,
    pub start_secs: u64,
}

struct HlsSessionEntry {
    dir: PathBuf,
    owner_key: String,
    last_access: Instant,
    exited: bool,
    stop_tx: Option<oneshot::Sender<()>>,
}

fn hls_registry() -> &'static Mutex<HashMap<String, HlsSessionEntry>> {
    static REG: OnceLock<Mutex<HashMap<String, HlsSessionEntry>>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn hls_root_dir(userdata_dir: &Path) -> PathBuf {
    userdata_dir.join("cache").join("hls")
}

pub fn is_valid_sid(sid: &str) -> bool {
    (8..=32).contains(&sid.len()) && sid.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn is_valid_seg_name(seg: &str) -> bool {
    let Some(mid) = seg.strip_prefix("seg_").and_then(|s| s.strip_suffix(".ts")) else {
        return false;
    };
    (1..=6).contains(&mid.len()) && mid.bytes().all(|b| b.is_ascii_digit())
}

fn next_session_id(media_url: &str, seek_secs: u64) -> String {
    let seq = HLS_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut h = Sha256::new();
    h.update(format!("{media_url}|{seek_secs}|{seq}|{nanos}").as_bytes());
    let hex = format!("{:x}", h.finalize());
    hex[..16].to_string()
}



pub fn build_hls_remux_args(
    params: &HlsRemuxParams,
    out_dir: &Path,
    encoder: &str,
    use_tonemap: bool,
) -> Vec<String> {
    let mut args = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "warning".to_string(),
    ];
    if params.media_url.starts_with("http://") || params.media_url.starts_with("https://") {
        args.extend([
            "-reconnect".to_string(),
            "1".to_string(),
            "-reconnect_streamed".to_string(),
            "1".to_string(),
            "-reconnect_delay_max".to_string(),
            "3".to_string(),
        ]);
    }
    if params.seek_secs > 0 {
        args.push("-ss".to_string());
        args.push(params.seek_secs.to_string());
    }
    args.extend([
        "-fflags".to_string(),
        "+genpts".to_string(),
        "-i".to_string(),
        params.media_url.clone(),
        "-map".to_string(),
        "0:v:0".to_string(),
        "-map".to_string(),
        format!("0:a:{}?", params.audio_idx),
        "-sn".to_string(),
    ]);

    let aspect = params.aspect_mode.trim().to_ascii_lowercase();
    let mut vf_parts: Vec<String> = Vec::new();
    match aspect.as_str() {
        "16:9" => vf_parts.push("scale=1280:720:force_original_aspect_ratio=decrease,pad=1280:720:(ow-iw)/2:(oh-ih)/2,setdar=16/9".to_string()),
        "4:3" => vf_parts.push("scale=960:720:force_original_aspect_ratio=decrease,pad=960:720:(ow-iw)/2:(oh-ih)/2,setdar=4/3".to_string()),
        "crop_16_9" | "fill" => vf_parts.push("scale=1280:720:force_original_aspect_ratio=increase,crop=1280:720,setdar=16/9".to_string()),
        _ if params.force_h264_1080p => vf_parts.push(crate::backend::tv_remux_video::scale_cap_1080p_filter().to_string()),
        _ => {}
    }

    let transcode_video = !vf_parts.is_empty();
    if transcode_video && use_tonemap {
        vf_parts.push(crate::backend::tv_remux_video::hdr_tonemap_filter().to_string());
    }
    if transcode_video {
        args.extend(["-vf".to_string(), vf_parts.join(",")]);
        args.extend(crate::backend::tv_remux_video::video_encoder_args(encoder));
        args.extend([
            "-g".to_string(),
            "96".to_string(),
            "-keyint_min".to_string(),
            "48".to_string(),
            "-sc_threshold".to_string(),
            "0".to_string(),
            "-force_key_frames".to_string(),
            "expr:gte(t,n_forced*4)".to_string(),
        ]);
    } else {
        args.extend(["-c:v".to_string(), "copy".to_string()]);
    }

    match crate::backend::tv_remux_video::decide_audio_plan(
        params.audio_codec.trim(),
        &params.audio_mode,
        params.is_samsung,
    ) {
        "copy" => args.extend(["-c:a".to_string(), "copy".to_string()]),
        "ac3" => args.extend(["-c:a".to_string(), "ac3".to_string(), "-ac".to_string(), "6".to_string(), "-b:a".to_string(), "448k".to_string()]),
        _ => args.extend(["-c:a".to_string(), "aac".to_string(), "-ac".to_string(), "2".to_string(), "-b:a".to_string(), "192k".to_string()]),
    }

    let seg_pattern = out_dir.join("seg_%04d.ts").to_string_lossy().to_string();
    let playlist_path = out_dir.join("index.m3u8").to_string_lossy().to_string();
    args.extend([
        "-f".to_string(),
        "hls".to_string(),
        "-hls_time".to_string(),
        "4".to_string(),
        "-hls_list_size".to_string(),
        "0".to_string(),
        "-hls_playlist_type".to_string(),
        "event".to_string(),
        "-hls_flags".to_string(),
        "independent_segments+temp_file".to_string(),
        "-hls_segment_filename".to_string(),
        seg_pattern,
        playlist_path,
    ]);
    args
}

pub fn purge_stale_hls_cache(userdata_dir: &Path) {
    let root = hls_root_dir(userdata_dir);
    if root.exists() {
        let _ = std::fs::remove_dir_all(&root);
    }
}

pub fn stop_hls_session(sid: &str) {
    let entry = hls_registry().lock().ok().and_then(|mut g| g.remove(sid));
    if let Some(mut e) = entry {
        if let Some(tx) = e.stop_tx.take() {
            let _ = tx.send(());
        }
        let dir = e.dir;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(250));
            let _ = std::fs::remove_dir_all(dir);
        });
    }
}

pub fn stop_hls_sessions_for_owner(owner_key: &str) {
    if owner_key.trim().is_empty() {
        return;
    }
    let to_stop: Vec<String> = hls_registry()
        .lock()
        .ok()
        .map(|g| {
            g.iter()
                .filter(|(_, e)| e.owner_key == owner_key)
                .map(|(k, _)| k.clone())
                .collect()
        })
        .unwrap_or_default();
    for sid in to_stop {
        stop_hls_session(&sid);
    }
}

pub fn active_hls_count() -> usize {
    hls_registry()
        .lock()
        .ok()
        .map(|g| g.values().filter(|e| !e.exited).count())
        .unwrap_or(0)
}

pub fn stop_all_hls_sessions(userdata_dir: &Path) {
    let entries: Vec<HlsSessionEntry> = hls_registry()
        .lock()
        .ok()
        .map(|mut g| g.drain().map(|(_, v)| v).collect())
        .unwrap_or_default();
    for mut e in entries {
        if let Some(tx) = e.stop_tx.take() {
            let _ = tx.send(());
        }
        let _ = std::fs::remove_dir_all(e.dir);
    }
    purge_stale_hls_cache(userdata_dir);
}

pub fn spawn_hls_gc_loop(userdata_dir: PathBuf, mut shutdown_rx: oneshot::Receiver<()>) {
    purge_stale_hls_cache(&userdata_dir);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(30));
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => break,
                _ = tick.tick() => {
                    let expired: Vec<String> = hls_registry()
                        .lock()
                        .ok()
                        .map(|g| {
                            g.iter()
                                .filter(|(_, e)| {
                                    let idle = e.last_access.elapsed().as_secs();
                                    idle > HLS_IDLE_TIMEOUT_SECS || (e.exited && idle > 60)
                                })
                                .map(|(k, _)| k.clone())
                                .collect()
                        })
                        .unwrap_or_default();
                    for sid in expired {
                        stop_hls_session(&sid);
                    }
                }
            }
        }
        stop_all_hls_sessions(&userdata_dir);
    });
}

fn evict_oldest_if_full() {
    let drop_sid = hls_registry().lock().ok().and_then(|g| {
        if g.len() < HLS_MAX_SESSIONS {
            return None;
        }
        g.iter()
            .min_by_key(|(_, e)| e.last_access)
            .map(|(k, _)| k.clone())
    });
    if let Some(sid) = drop_sid {
        stop_hls_session(&sid);
    }
}

pub async fn start_hls_session(
    userdata_dir: &Path,
    lan_base: &str,
    params: HlsRemuxParams,
) -> Result<HlsSessionInfo, String> {
    if !crate::backend::lan_security::is_allowed_remux_url(&params.media_url) {
        return Err("HLS разрешён только для локальных/LAN URL".to_string());
    }
    let Some(bin_path) = resolve_ffmpeg_binary(userdata_dir) else {
        return Err("ffmpeg не найден для HLS-сегментации".to_string());
    };
    if !params.owner_key.trim().is_empty() {
        stop_hls_sessions_for_owner(&params.owner_key);
    }
    evict_oldest_if_full();

    let transcodes_video = params.force_h264_1080p || (!params.aspect_mode.is_empty() && params.aspect_mode != "fit" && params.aspect_mode != "auto");
    let (primary_enc, can_tonemap) = if transcodes_video {
        let bin_c = bin_path.clone();
        let enc_m = params.encoder_mode.clone();
        let want_tm = params.tonemap_hdr;
        tokio::task::spawn_blocking(move || {
            let enc = crate::backend::tv_remux_video::select_h264_encoder(&bin_c, &enc_m);
            let tm = want_tm && crate::backend::tv_remux_video::supports_hdr_tonemap(&bin_c);
            (enc, tm)
        })
        .await
        .unwrap_or(("libx264", false))
    } else {
        ("copy", false)
    };

    let mut plan: Vec<(&'static str, bool)> = Vec::new();
    if transcodes_video && can_tonemap {
        plan.push((primary_enc, true));
        if primary_enc != "libx264" {
            plan.push(("libx264", true));
        }
        plan.push(("libx264", false));
    } else if transcodes_video && primary_enc != "libx264" {
        plan.push((primary_enc, false));
        plan.push(("libx264", false));
    } else {
        plan.push((primary_enc, false));
    }

    let audio_plan = crate::backend::tv_remux_video::decide_audio_plan(
        params.audio_codec.trim(),
        &params.audio_mode,
        params.is_samsung,
    )
    .to_string();

    for (attempt, (enc, use_tm)) in plan.iter().enumerate() {
        let sid = next_session_id(&params.media_url, params.seek_secs);
        let dir = hls_root_dir(userdata_dir).join(&sid);
        std::fs::create_dir_all(&dir).map_err(|e| format!("Не удалось создать папку HLS: {e}"))?;
        let args = build_hls_remux_args(&params, &dir, if *enc == "copy" { "libx264" } else { *enc }, *use_tm);

        let mut cmd = Command::new(&bin_path);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                if attempt + 1 < plan.len() {
                    continue;
                }
                return Err(format!("ffmpeg HLS spawn failed: {e}"));
            }
        };
        if let Some(pid) = child.id() {
            crate::platform::process_guard::assign_pid(pid, true);
        }
        let stderr_tail = Arc::new(Mutex::new(Vec::<u8>::new()));
        if let Some(mut stderr) = child.stderr.take() {
            let tail_ref = stderr_tail.clone();
            tokio::spawn(async move {
                let mut sbuf = [0u8; 1024];
                while let Ok(n) = stderr.read(&mut sbuf).await {
                    if n == 0 { break; }
                    if let Ok(mut g) = tail_ref.lock() {
                        g.extend_from_slice(&sbuf[..n]);
                        if g.len() > 2048 {
                            let drop_n = g.len() - 2048;
                            g.drain(..drop_n);
                        }
                    }
                }
            });
        }

        let playlist_path = dir.join("index.m3u8");
        let t0 = Instant::now();
        let ready_timeout_ms = if params.seek_secs > 0 {
            HLS_READY_SEEK_TIMEOUT_MS
        } else {
            HLS_READY_TIMEOUT_MS
        };
        let mut ready = false;
        let mut exited_early = false;
        while t0.elapsed() < Duration::from_millis(ready_timeout_ms) {
            if let Ok(Some(_)) = child.try_wait() {
                exited_early = true;
                break;
            }
            if let Ok(txt) = std::fs::read_to_string(&playlist_path) {
                if txt.contains(".ts") {
                    ready = true;
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }

        if !ready {
            let _ = child.kill().await;
            let _ = child.wait().await;
            let tail = stderr_tail
                .lock()
                .ok()
                .map(|g| String::from_utf8_lossy(&g).trim().to_string())
                .unwrap_or_default();
            let _ = std::fs::remove_dir_all(&dir);
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "warn",
                "HLS ffmpeg не успел создать первый сегмент",
                &format!("ss={}s · enc={enc} · tm={use_tm} · early={exited_early} · {}ms", params.seek_secs, t0.elapsed().as_millis()),
                if tail.is_empty() { None } else { Some(tail) },
            );
            if attempt + 1 < plan.len() {
                continue;
            }
            return Err("Не удалось подготовить HLS-поток (ffmpeg не создал сегменты)".to_string());
        }

        let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
        let sid_watch = sid.clone();
        let dir_watch = dir.clone();
        tokio::spawn(async move {
            tokio::select! {
                _ = &mut stop_rx => {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                }
                _ = child.wait() => {}
            }
            if let Ok(mut g) = hls_registry().lock() {
                if let Some(e) = g.get_mut(&sid_watch) {
                    e.exited = true;
                }
            }
            let _ = dir_watch;
        });

        if let Ok(mut g) = hls_registry().lock() {
            g.insert(
                sid.clone(),
                HlsSessionEntry {
                    dir,
                    owner_key: params.owner_key.clone(),
                    last_access: Instant::now(),
                    exited: false,
                    stop_tx: Some(stop_tx),
                },
            );
        }

        let playlist_url = format!("{}/api/hls/{sid}/index.m3u8", lan_base.trim_end_matches('/'));
        crate::backend::hum_audio_proxy::log_module_event(
            "Smart TV",
            "ok",
            "HLS-сессия готова",
            &format!("sid={sid} · video={enc} · audio={audio_plan} · ss={}s · ready={}ms", params.seek_secs, t0.elapsed().as_millis()),
            None,
        );
        return Ok(HlsSessionInfo {
            session_id: sid,
            playlist_url,
            encoder: (*enc).to_string(),
            audio_plan,
            start_secs: params.seek_secs,
        });
    }
    Err("HLS-сессия не запущена".to_string())
}

fn touch_and_get_dir(sid: &str) -> Option<PathBuf> {
    if !is_valid_sid(sid) {
        return None;
    }
    let mut g = hls_registry().lock().ok()?;
    let entry = g.get_mut(sid)?;
    entry.last_access = Instant::now();
    Some(entry.dir.clone())
}

pub async fn serve_hls_playlist(sid: &str, head_only: bool) -> Response {
    let Some(dir) = touch_and_get_dir(sid) else {
        return simple_response(StatusCode::NOT_FOUND, "text/plain", b"HLS session not found".to_vec(), head_only);
    };
    let path = dir.join("index.m3u8");
    let Ok(bytes) = tokio::fs::read(&path).await else {
        return simple_response(StatusCode::NOT_FOUND, "text/plain", b"Playlist not ready".to_vec(), head_only);
    };
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/vnd.apple.mpegurl; charset=utf-8")
        .header(header::CONTENT_LENGTH, bytes.len().to_string())
        .header(header::CACHE_CONTROL, "no-cache, no-store");
    if let Some(h) = builder.headers_mut() {
        attach_cors_headers(h);
    }
    builder
        .body(if head_only { Body::empty() } else { Body::from(bytes) })
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

pub async fn serve_hls_segment(sid: &str, seg: &str, head_only: bool) -> Response {
    if !is_valid_seg_name(seg) {
        return simple_response(StatusCode::BAD_REQUEST, "text/plain", b"Invalid segment name".to_vec(), head_only);
    }
    let Some(dir) = touch_and_get_dir(sid) else {
        return simple_response(StatusCode::NOT_FOUND, "text/plain", b"HLS session not found".to_vec(), head_only);
    };
    let path = dir.join(seg);
    let Ok(meta) = tokio::fs::metadata(&path).await else {
        return simple_response(StatusCode::NOT_FOUND, "text/plain", b"Segment not found".to_vec(), head_only);
    };
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "video/mp2t")
        .header(header::CONTENT_LENGTH, meta.len().to_string())
        .header(header::CACHE_CONTROL, "max-age=60");
    if let Some(h) = builder.headers_mut() {
        attach_cors_headers(h);
    }
    if head_only {
        return builder.body(Body::empty()).unwrap_or_else(|_| Response::new(Body::empty()));
    }
    let Ok(file) = tokio::fs::File::open(&path).await else {
        return simple_response(StatusCode::NOT_FOUND, "text/plain", b"Segment open error".to_vec(), false);
    };
    let stream = ReaderStream::with_capacity(file, 64 * 1024);
    builder
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| Response::new(Body::empty()))
}
