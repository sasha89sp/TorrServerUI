//! Axum routes for Smart TV subtitles (`/tv-sub/*`), live FFmpeg MPEG-TS remux (`/tv-remux/stream.ts`),
//! and on-demand HLS streaming (`/api/hls/*`).

use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{Path as AxumPath, State};
use axum::http::{header, Method, StatusCode, Uri};
use axum::response::Response;
use axum::Json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::Mutex;
use tokio_util::io::ReaderStream;
use torrserver_core::percent_encode_basic;

use crate::backend::lan_axum_helpers::{
    attach_cors_headers, cors_json_response, simple_response,
};
use crate::backend::lan_bridge::LanBridgeShared;
use crate::backend::tv_remux::{
    build_legacy_tv_remux_args_v4, extract_srt_subtitle, is_text_subtitle_codec,
};
use crate::backend::tv_remux_hls::{
    resolve_ffmpeg_binary, serve_hls_playlist, serve_hls_segment, start_hls_session,
    stop_hls_session, HlsRemuxParams,
};

pub async fn tv_sub_handler(
    State(state): State<LanBridgeShared>,
    method: Method,
    uri: Uri,
) -> Response {
    let head_only = method == Method::HEAD;
    let query_str = uri.query().unwrap_or("");
    let t0 = Instant::now();
    let mut media_url = String::new();
    let mut sub_idx: Option<usize> = None;
    let mut seek_secs = 0u64;
    if let Ok(parsed) = url::Url::parse(&format!("http://localhost/?{query_str}")) {
        for (k, v) in parsed.query_pairs() {
            match k.as_ref() {
                "url" => media_url = v.into_owned(),
                "sub" => sub_idx = v.parse::<usize>().ok(),
                "ss" => seek_secs = v.parse::<u64>().unwrap_or(0),
                _ => {}
            }
        }
    }
    if !crate::backend::lan_security::is_allowed_remux_url(&media_url) {
        return simple_response(
            StatusCode::FORBIDDEN,
            "text/plain; charset=utf-8",
            b"Subtitle allowed only for local/LAN stream URLs".to_vec(),
            head_only,
        );
    }
    let Some(s_idx) = sub_idx else {
        return simple_response(
            StatusCode::BAD_REQUEST,
            "text/plain; charset=utf-8",
            b"Missing numeric sub index".to_vec(),
            head_only,
        );
    };
    if head_only {
        let mut builder = Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/x-subrip; charset=utf-8")
            .header("transferMode.dlna.org", "Interactive")
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::CACHE_CONTROL, "no-cache");
        if let Some(h) = builder.headers_mut() {
            attach_cors_headers(h);
        }
        return builder.body(Body::empty()).unwrap_or_else(|_| Response::new(Body::empty()));
    }
    match extract_srt_subtitle(&state.userdata_dir, &media_url, s_idx, seek_secs).await {
        Ok(bytes) => {
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "ok",
                "Субтитры SRT отданы ТВ",
                &format!("sub={s_idx} · ss={seek_secs}s · {} байт · {} мс", bytes.len(), t0.elapsed().as_millis()),
                None,
            );
            let mut builder = Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "application/x-subrip; charset=utf-8")
                .header(header::CONTENT_LENGTH, bytes.len().to_string())
                .header("transferMode.dlna.org", "Interactive")
                .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
                .header(header::CACHE_CONTROL, "no-cache");
            if let Some(h) = builder.headers_mut() {
                attach_cors_headers(h);
            }
            builder.body(Body::from(bytes)).unwrap_or_else(|_| Response::new(Body::empty()))
        }
        Err(err) => {
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "warn",
                "Ошибка извлечения субтитров SRT",
                &format!("sub={s_idx} · ss={seek_secs}s · {err}"),
                None,
            );
            simple_response(
                StatusCode::UNPROCESSABLE_ENTITY,
                "text/plain; charset=utf-8",
                err.into_bytes(),
                false,
            )
        }
    }
}

pub async fn tv_remux_handler(
    State(state): State<LanBridgeShared>,
    method: Method,
    uri: Uri,
) -> Response {
    let head_only = method == Method::HEAD;
    let query_str = uri.query().unwrap_or("");
    let base_url = state.base_url();

    let mut media_url = String::new();
    let mut seek_secs = 0u64;
    let mut audio_idx = 0usize;
    let mut audio_codec = String::new();
    let mut sub_idx: Option<usize> = None;
    let mut sub_codec = String::new();
    let mut aspect_mode = "fit".to_string();
    let mut force_h264_1080p = false;
    let mut tonemap_hdr = false;
    let mut audio_mode = "auto".to_string();
    let mut encoder_mode = "auto".to_string();
    let mut is_samsung = false;

    if let Ok(parsed) = url::Url::parse(&format!("http://localhost/?{query_str}")) {
        for (k, v) in parsed.query_pairs() {
            match k.as_ref() {
                "url" => media_url = v.into_owned(),
                "ss" => seek_secs = v.parse::<u64>().unwrap_or(0),
                "audio" => audio_idx = v.parse::<usize>().unwrap_or(0),
                "acodec" => audio_codec = v.into_owned(),
                "sub" => sub_idx = v.parse::<usize>().ok(),
                "scodec" => sub_codec = v.into_owned(),
                "aspect" => {
                    let a = v.trim().to_ascii_lowercase();
                    aspect_mode = match a.as_str() {
                        "16:9" | "4:3" | "crop_16_9" | "fill" => a,
                        _ => "fit".to_string(),
                    };
                }
                "vh264" => force_h264_1080p = matches!(v.as_ref(), "1" | "true"),
                "tm" => tonemap_hdr = matches!(v.as_ref(), "1" | "true"),
                "amode" => audio_mode = crate::backend::tv_remux_video::parse_audio_mode(&v).to_string(),
                "enc" => encoder_mode = crate::backend::tv_remux_video::parse_encoder_mode(&v).to_string(),
                "samsung" => is_samsung = matches!(v.as_ref(), "1" | "true"),
                _ => {}
            }
        }
    }

    if !crate::backend::lan_security::is_allowed_remux_url(&media_url) {
        return simple_response(
            StatusCode::FORBIDDEN,
            "text/plain; charset=utf-8",
            b"Remux allowed only for local/LAN stream URLs".to_vec(),
            head_only,
        );
    }
    let is_matrix_media = media_url.contains("/stream") || media_url.contains("/play/");
    if !head_only && is_matrix_media {
        let _ = crate::backend::matrix_ensure::ensure_matrix_for_lan_request(&state.userdata_dir, "tv_remux").await;
    }
    let Some(bin_path) = resolve_ffmpeg_binary(&state.userdata_dir) else {
        return simple_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "text/plain; charset=utf-8",
            b"ffmpeg not found".to_vec(),
            head_only,
        );
    };

    let ts_cf = crate::backend::dlna_protocol::build_dlna_content_features("video/mp2t", false, true, Some(&audio_mode));
    let build_hdr = || {
        let mut builder = Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "video/mp2t")
            .header("transferMode.dlna.org", "Streaming")
            .header("contentFeatures.dlna.org", ts_cf.as_str())
            .header("realTimeInfo.dlna.org", "DLNA.ORG_TLAG=*")
            .header(header::CACHE_CONTROL, "no-cache");
        if let Some(s_idx) = sub_idx {
            if is_samsung && (sub_codec.is_empty() || is_text_subtitle_codec(&sub_codec)) {
                let sub_url = format!(
                    "{}/tv-sub/sub.srt?url={}&sub={s_idx}&ss={seek_secs}",
                    base_url.trim_end_matches('/'),
                    percent_encode_basic(&media_url)
                );
                builder = builder.header("CaptionInfo.sec", sub_url);
            }
        }
        if let Some(h) = builder.headers_mut() {
            attach_cors_headers(h);
        }
        builder
    };

    if head_only {
        return build_hdr().body(Body::empty()).unwrap_or_else(|_| Response::new(Body::empty()));
    }

    let Ok(Ok(remux_permit)) = tokio::time::timeout(
        Duration::from_millis(2500),
        crate::backend::lan_security::remux_semaphore().acquire(),
    )
    .await
    else {
        return simple_response(
            StatusCode::TOO_MANY_REQUESTS,
            "text/plain; charset=utf-8",
            b"Too many concurrent ffmpeg remux streams".to_vec(),
            false,
        );
    };

    let transcodes_video = force_h264_1080p || aspect_mode != "fit";
    let (primary_enc, can_tonemap) = if transcodes_video {
        let bin_c = bin_path.clone();
        let enc_m = encoder_mode.clone();
        let want_tm = tonemap_hdr;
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

    let mut encoder_plan: Vec<(&'static str, bool)> = Vec::new();
    if transcodes_video && can_tonemap {
        encoder_plan.push((primary_enc, true));
        if primary_enc != "libx264" {
            encoder_plan.push(("libx264", true));
        }
        encoder_plan.push(("libx264", false));
    } else if transcodes_video && primary_enc != "libx264" {
        encoder_plan.push((primary_enc, false));
        encoder_plan.push(("libx264", false));
    } else {
        encoder_plan.push((primary_enc, false));
    }

    for (attempt, (encoder, use_tm)) in encoder_plan.iter().enumerate() {
        let enc_str: &str = if *encoder == "copy" { "libx264" } else { *encoder };
        let args = build_legacy_tv_remux_args_v4(
            &media_url,
            seek_secs,
            audio_idx,
            if audio_codec.is_empty() { None } else { Some(audio_codec.as_str()) },
            sub_idx,
            if sub_codec.is_empty() { None } else { Some(sub_codec.as_str()) },
            &aspect_mode,
            force_h264_1080p,
            &audio_mode,
            is_samsung,
            enc_str,
            *use_tm,
        );
        let mut cmd = Command::new(&bin_path);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let Ok(mut child) = cmd.spawn() else {
            if attempt + 1 < encoder_plan.len() { continue; }
            return simple_response(StatusCode::INTERNAL_SERVER_ERROR, "text/plain; charset=utf-8", b"ffmpeg spawn failed".to_vec(), false);
        };
        if let Some(pid) = child.id() {
            crate::platform::process_guard::assign_pid(pid, true);
        }
        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill().await;
            return simple_response(StatusCode::INTERNAL_SERVER_ERROR, "text/plain; charset=utf-8", b"ffmpeg stdout failed".to_vec(), false);
        };

        let stderr_tail = Arc::new(Mutex::new(Vec::<u8>::new()));
        let stderr_task = child.stderr.take().map(|mut stderr| {
            let tail_ref = stderr_tail.clone();
            tokio::spawn(async move {
                let mut sbuf = [0u8; 1024];
                while let Ok(n) = stderr.read(&mut sbuf).await {
                    if n == 0 { break; }
                    let mut g = tail_ref.lock().await;
                    g.extend_from_slice(&sbuf[..n]);
                    if g.len() > 2048 {
                        let drop_n = g.len() - 2048;
                        g.drain(..drop_n);
                    }
                }
            })
        });

        let t0 = Instant::now();
        let mut first_buf = vec![0u8; 32 * 1024];
        let first_n = stdout.read(&mut first_buf).await.unwrap_or(0);
        if first_n == 0 {
            let _ = child.kill().await;
            let _ = child.wait().await;
            if let Some(t) = stderr_task {
                let _ = tokio::time::timeout(Duration::from_millis(300), t).await;
            }
            let tail_str = {
                let g = stderr_tail.lock().await;
                String::from_utf8_lossy(&g).trim().to_string()
            };
            if attempt + 1 < encoder_plan.len() {
                crate::backend::hum_audio_proxy::log_module_event(
                    "Smart TV",
                    "warn",
                    "Откат кодировщика / фильтра ffmpeg remux",
                    &format!("enc={encoder} · tm={use_tm} · ss={seek_secs}s · {}ms", t0.elapsed().as_millis()),
                    if tail_str.is_empty() { None } else { Some(tail_str) },
                );
                continue;
            }
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "warn",
                "ffmpeg remux вернул 0 байт",
                &format!("ss={seek_secs}s · video={encoder} · {}ms", t0.elapsed().as_millis()),
                if tail_str.is_empty() { None } else { Some(tail_str) },
            );
            return simple_response(StatusCode::BAD_GATEWAY, "text/plain; charset=utf-8", b"ffmpeg remux failed\n".to_vec(), false);
        }

        let enc_label = *encoder;
        let tm_flag = *use_tm;
        let ac_log = audio_codec.clone();
        let sc_log = sub_codec.clone();
        let am_log = audio_mode.clone();
        let asp_log = aspect_mode.clone();
        let stream_guard = crate::backend::matrix_lifecycle::LanStreamActiveGuard::enter();
        let (mut writer, reader) = tokio::io::duplex(64 * 1024);
        tokio::spawn(async move {
            let _stream_guard = stream_guard;
            let _permit = remux_permit;
            let mut bytes_sent = first_n as u64;
            let mut client_closed = writer.write_all(&first_buf[..first_n]).await.is_err();
            if !client_closed {
                let mut buf = [0u8; 32 * 1024];
                loop {
                    match stdout.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if writer.write_all(&buf[..n]).await.is_err() {
                                client_closed = true;
                                break;
                            }
                            bytes_sent += n as u64;
                        }
                    }
                }
            }
            let _ = writer.shutdown().await;
            let _ = child.kill().await;
            let exit_status = child.wait().await.ok();
            if let Some(t) = stderr_task {
                let _ = tokio::time::timeout(Duration::from_millis(300), t).await;
            }
            let tail_str = {
                let g = stderr_tail.lock().await;
                String::from_utf8_lossy(&g).trim().to_string()
            };
            let elapsed_ms = t0.elapsed().as_millis() as u64;
            let non_zero = !client_closed && exit_status.map(|s| !s.success()).unwrap_or(false);
            if non_zero || transcodes_video || (!tail_str.is_empty() && elapsed_ms < 4000) {
                let audio_plan = crate::backend::tv_remux_video::decide_audio_plan(&ac_log, &am_log, is_samsung);
                crate::backend::hum_audio_proxy::log_module_event(
                    "Smart TV",
                    if non_zero { "warn" } else { "info" },
                    "ffmpeg remux завершён",
                    &format!(
                        "ss={seek_secs}s · video={enc_label} · tm={tm_flag} · audio={audio_idx}({}→{audio_plan}) · sub={sub_idx:?}({}) · samsung={is_samsung} · aspect={asp_log} · bytes={bytes_sent} · {elapsed_ms}ms · closed={client_closed}",
                        if ac_log.is_empty() { "-" } else { &ac_log },
                        if sc_log.is_empty() { "-" } else { &sc_log },
                    ),
                    if tail_str.is_empty() { None } else { Some(tail_str) },
                );
            }
        });

        let stream = ReaderStream::with_capacity(reader, 32 * 1024);
        return build_hdr()
            .body(Body::from_stream(stream))
            .unwrap_or_else(|_| Response::new(Body::empty()));
    }

    simple_response(StatusCode::BAD_GATEWAY, "text/plain; charset=utf-8", b"ffmpeg remux failed\n".to_vec(), false)
}

pub async fn hls_start_handler(
    State(state): State<LanBridgeShared>,
    Json(params): Json<HlsRemuxParams>,
) -> Response {
    let base = state.base_url();
    if params.media_url.contains("/stream") || params.media_url.contains("/play/") {
        let _ = crate::backend::matrix_ensure::ensure_matrix_for_lan_request(&state.userdata_dir, "tv_hls").await;
    }
    match start_hls_session(&state.userdata_dir, &base, params).await {
        Ok(info) => {
            let body = serde_json::to_vec(&info).unwrap_or_else(|_| b"{}".to_vec());
            cors_json_response(StatusCode::OK, body, false)
        }
        Err(err) => {
            let body = serde_json::json!({ "error": err }).to_string();
            cors_json_response(StatusCode::BAD_GATEWAY, body.into_bytes(), false)
        }
    }
}

pub async fn hls_stop_handler(AxumPath(sid): AxumPath<String>) -> Response {
    stop_hls_session(&sid);
    cors_json_response(StatusCode::OK, br#"{"ok":true}"#.to_vec(), false)
}

pub async fn hls_playlist_handler(AxumPath(sid): AxumPath<String>, method: Method) -> Response {
    serve_hls_playlist(&sid, method == Method::HEAD).await
}

pub async fn hls_segment_handler(
    AxumPath((sid, seg)): AxumPath<(String, String)>,
    method: Method,
) -> Response {
    serve_hls_segment(&sid, &seg, method == Method::HEAD).await
}
