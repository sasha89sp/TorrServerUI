//! Axum HTTP response, CORS middleware, Range 206 streaming, and MatriX proxy helpers for LAN Bridge (`:8091`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::Request;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::middleware::Next;
use axum::response::Response;
use reqwest::Client;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt, SeekFrom};
use tokio_util::io::ReaderStream;

use crate::backend::dlna_protocol::build_dlna_content_features;
use crate::backend::lan_bridge_http::{
    guess_mime_from_url, guess_mime_type, parse_byte_range, ParsedHttpRequest,
};

fn axum_proxy_http_client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(4))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

pub fn attach_cors_headers(headers: &mut HeaderMap) {
    headers
        .entry(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        .or_insert_with(|| HeaderValue::from_static("*"));
    headers
        .entry("access-control-allow-private-network")
        .or_insert_with(|| HeaderValue::from_static("true"));
    headers
        .entry(header::ACCESS_CONTROL_ALLOW_METHODS)
        .or_insert_with(|| HeaderValue::from_static("GET, POST, HEAD, OPTIONS"));
    headers
        .entry(header::ACCESS_CONTROL_ALLOW_HEADERS)
        .or_insert_with(|| HeaderValue::from_static("*"));
}

pub fn simple_response(
    status: StatusCode,
    content_type: &str,
    body: Vec<u8>,
    head_only: bool,
) -> Response {
    let len = body.len();
    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CONTENT_LENGTH, len.to_string())
        .header(header::CONNECTION, "close");
    if let Some(h) = builder.headers_mut() {
        attach_cors_headers(h);
    }
    let out_body = if head_only || body.is_empty() {
        Body::empty()
    } else {
        Body::from(body)
    };
    builder
        .body(out_body)
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

pub fn attach_no_cache_headers(headers: &mut HeaderMap) {
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store, no-cache, must-revalidate, max-age=0"),
    );
    headers.insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
    headers.insert(header::EXPIRES, HeaderValue::from_static("0"));
}

pub fn simple_no_cache_response(
    status: StatusCode,
    content_type: &str,
    body: Vec<u8>,
    head_only: bool,
) -> Response {
    let mut resp = simple_response(status, content_type, body, head_only);
    attach_no_cache_headers(resp.headers_mut());
    resp
}

pub fn cors_json_response(status: StatusCode, body: Vec<u8>, head_only: bool) -> Response {
    simple_no_cache_response(status, "application/json; charset=utf-8", body, head_only)
}

#[derive(Debug, Clone)]
pub struct StreamProgressContext {
    pub userdata_dir: PathBuf,
    pub peer_ip: String,
    pub client_label: String,
    pub hash: String,
    pub ep_idx: i64,
    pub file_hint: String,
}

pub fn parsed_req_from_axum(
    method: &Method,
    uri: &Uri,
    headers: &HeaderMap,
    body: Vec<u8>,
) -> ParsedHttpRequest {
    let path = uri.path().to_string();
    let query = uri.query().unwrap_or("").to_string();
    let target = match uri.query() {
        Some(q) if !q.is_empty() => format!("{path}?{q}"),
        _ => path.clone(),
    };
    let mut map = HashMap::with_capacity(headers.len());
    for (k, v) in headers.iter() {
        if let Ok(val) = v.to_str() {
            map.insert(k.as_str().to_ascii_lowercase(), val.to_string());
        }
    }
    ParsedHttpRequest {
        method: method.as_str().to_ascii_uppercase(),
        target,
        path,
        query,
        headers: map,
        body,
    }
}

pub async fn cors_and_log_middleware(req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    if method == Method::OPTIONS {
        return simple_response(StatusCode::NO_CONTENT, "text/plain", Vec::new(), true);
    }
    let t0 = Instant::now();
    let mut resp = next.run(req).await;
    attach_cors_headers(resp.headers_mut());

    let code = resp.status().as_u16();
    let elapsed_ms = t0.elapsed().as_millis() as u64;
    let is_media_stream = path.starts_with("/stream")
        || path.starts_with("/play/")
        || path.starts_with("/offline/")
        || path.starts_with("/tv-remux/")
        || path.starts_with("/api/hls/");
    if code >= 500 || (!is_media_stream && elapsed_ms >= 2500) {
        crate::backend::hum_audio_proxy::log_module_event(
            "LAN-мост",
            if code >= 500 { "error" } else { "warn" },
            if code >= 500 {
                "HTTP ошибка LAN-моста"
            } else {
                "Медленный ответ LAN-моста"
            },
            &format!("{} {} → HTTP {} ({elapsed_ms} мс)", method.as_str(), path, code),
            None,
        );
    }
    resp
}

/// Streams a local file via `ReaderStream` with HTTP `206 Partial Content` Range support and DLNA headers.
pub async fn stream_local_file_response(
    file_path: &Path,
    range_header: Option<&str>,
    head_only: bool,
) -> Response {
    let Ok(meta) = tokio::fs::metadata(file_path).await else {
        return simple_response(
            StatusCode::NOT_FOUND,
            "text/plain; charset=utf-8",
            b"File not found".to_vec(),
            head_only,
        );
    };
    let total = meta.len();
    let mime = guess_mime_type(file_path);

    let (status, start, end, partial) = if let Some(rh) = range_header {
        match parse_byte_range(rh, total) {
            Some((s, e)) => (StatusCode::PARTIAL_CONTENT, s, e, true),
            None => {
                let mut builder = Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::CONTENT_RANGE, format!("bytes */{total}"))
                    .header(header::CONTENT_LENGTH, "0");
                if let Some(h) = builder.headers_mut() {
                    attach_cors_headers(h);
                }
                return builder
                    .body(Body::empty())
                    .unwrap_or_else(|_| Response::new(Body::empty()));
            }
        }
    } else if total == 0 {
        (StatusCode::OK, 0, 0, false)
    } else {
        (StatusCode::OK, 0, total - 1, false)
    };

    let len = if total == 0 { 0 } else { end - start + 1 };
    let dlna_cf = build_dlna_content_features(mime, true, false, None);
    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, len.to_string())
        .header("transferMode.dlna.org", "Streaming")
        .header("contentFeatures.dlna.org", dlna_cf);
    if partial {
        builder = builder.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{total}"));
    }
    if let Some(h) = builder.headers_mut() {
        attach_cors_headers(h);
    }
    if head_only || len == 0 {
        return builder
            .body(Body::empty())
            .unwrap_or_else(|_| Response::new(Body::empty()));
    }

    let Ok(mut file) = File::open(file_path).await else {
        return simple_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "text/plain; charset=utf-8",
            b"File open error".to_vec(),
            false,
        );
    };
    if start > 0 && file.seek(SeekFrom::Start(start)).await.is_err() {
        return simple_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "text/plain; charset=utf-8",
            b"File seek error".to_vec(),
            false,
        );
    }

    let stream = ReaderStream::with_capacity(file.take(len), 64 * 1024);
    builder
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

/// Directly reverse-proxies MatriX `/stream*` or `/play/*` over `:8091` with Range `206` & DLNA headers,
/// avoiding `HTTP 302` redirects and `127.0.0.1` URLs that older Samsung & Philips TVs reject.
pub async fn proxy_matrix_stream_response(
    matrix_url: &str,
    req: &ParsedHttpRequest,
    head_only: bool,
    progress_ctx: Option<StreamProgressContext>,
) -> Response {
    if crate::backend::lan_security::has_path_traversal(&req.path, &req.target) {
        return simple_response(
            StatusCode::BAD_REQUEST,
            "text/plain; charset=utf-8",
            b"Invalid stream path".to_vec(),
            head_only,
        );
    }
    let upstream_url = format!("{}{}", matrix_url.trim_end_matches('/'), req.target);
    let method = if head_only {
        reqwest::Method::HEAD
    } else {
        reqwest::Method::GET
    };
    let mut builder = axum_proxy_http_client().request(method, &upstream_url);
    if let Some(range) = req.headers.get("range") {
        builder = builder.header("Range", range);
    }

    let mut resp = match builder.send().await {
        Ok(r) => r,
        Err(err) => {
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "error",
                "Lampa/TV: сбой прокси потока → MatriX (502)",
                &format!("{} {} · {}", req.method, req.path, err),
                Some(format!("upstream={}", matrix_url.trim_end_matches('/'))),
            );
            return simple_response(
                StatusCode::BAD_GATEWAY,
                "text/plain; charset=utf-8",
                b"MatriX offline".to_vec(),
                head_only,
            );
        }
    };

    let code = resp.status();
    if code.as_u16() >= 400 {
        let path_low = req.path.to_ascii_lowercase();
        let is_sub_probe = [
            ".srt", ".smi", ".sami", ".ssa", ".ass", ".srr", ".idx", ".sub", ".mpl", ".txt", ".vtt",
            ".sup",
        ]
        .iter()
        .any(|ext| path_low.ends_with(ext));
        if is_sub_probe {
            return simple_response(
                StatusCode::NOT_FOUND,
                "text/plain; charset=utf-8",
                Vec::new(),
                head_only,
            );
        }
        crate::backend::hum_audio_proxy::log_module_event(
            "Smart TV",
            "warn",
            "Lampa/TV: MatriX вернул ошибку потока",
            &format!("HTTP {} · {} {}", code.as_u16(), req.method, req.path),
            Some(format!("upstream={}", matrix_url.trim_end_matches('/'))),
        );
    }
    let resp_mime = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty() && !s.contains("octet-stream"))
        .map(str::to_string)
        .unwrap_or_else(|| guess_mime_from_url(&req.path).to_string());

    let upstream_accept_ranges = resp
        .headers()
        .get("accept-ranges")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.eq_ignore_ascii_case("bytes"))
        .unwrap_or(false);
    let upstream_cl = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let is_seekable = code.as_u16() == 206 || upstream_accept_ranges || upstream_cl.is_some();
    let dlna_flags = build_dlna_content_features(&resp_mime, is_seekable, false, None);

    let ax_status = StatusCode::from_u16(code.as_u16()).unwrap_or(StatusCode::OK);
    let mut out = Response::builder()
        .status(ax_status)
        .header(header::CONTENT_TYPE, resp_mime)
        .header("transferMode.dlna.org", "Streaming")
        .header("contentFeatures.dlna.org", dlna_flags);
    if is_seekable {
        out = out.header(header::ACCEPT_RANGES, "bytes");
    }
    let upstream_cl_u64 = upstream_cl
        .as_deref()
        .and_then(|s| s.trim().parse::<u64>().ok());
    let cr_owned = resp
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    if let Some(cl) = upstream_cl {
        out = out.header(header::CONTENT_LENGTH, cl);
    }
    if let Some(ref cr) = cr_owned {
        out = out.header(header::CONTENT_RANGE, cr);
    }
    if let Some(disp) = resp.headers().get("content-disposition").and_then(|v| v.to_str().ok()) {
        out = out.header(header::CONTENT_DISPOSITION, disp);
    }
    if let Some(h) = out.headers_mut() {
        attach_cors_headers(h);
    }
    if head_only {
        return out
            .body(Body::empty())
            .unwrap_or_else(|_| Response::new(Body::empty()));
    }

    let (start_byte, total_bytes) = if ax_status == StatusCode::PARTIAL_CONTENT {
        cr_owned
            .as_deref()
            .and_then(crate::backend::lan_bridge_playback::parse_content_range_progress)
            .map(|(s, _, t)| (s, t))
            .unwrap_or((0, 0))
    } else if ax_status == StatusCode::OK {
        (0, upstream_cl_u64.unwrap_or(0))
    } else {
        (0, 0)
    };

    let stream_guard = crate::backend::matrix_lifecycle::LanStreamActiveGuard::enter();
    let (mut writer, reader) = tokio::io::duplex(64 * 1024);
    tokio::spawn(async move {
        let _stream_guard = stream_guard;
        let mut bytes_sent: u64 = 0;
        let started = Instant::now();
        let mut last_saved_at = started;
        let mut last_saved_pct: i64 = -1;
        let mut saved_any = false;
        let mut saw_eof = false;
        loop {
            match resp.chunk().await {
                Ok(Some(chunk)) => {
                    if writer.write_all(&chunk).await.is_err() {
                        break;
                    }
                    bytes_sent = bytes_sent.saturating_add(chunk.len() as u64);
                    if let Some(ref ctx) = progress_ctx {
                        if total_bytes >= 8 * 1024 * 1024 {
                            let elapsed_s = started.elapsed().as_secs();
                            if elapsed_s >= 15
                                && bytes_sent >= 6 * 1024 * 1024
                                && last_saved_at.elapsed().as_secs() >= 20
                            {
                                let pos_bytes = start_byte.saturating_add(bytes_sent);
                                let pct = ((pos_bytes.saturating_mul(100)) / total_bytes)
                                    .clamp(0, 100) as i64;
                                if (3..=95).contains(&pct) && pct != last_saved_pct {
                                    last_saved_pct = pct;
                                    last_saved_at = Instant::now();
                                    saved_any = true;
                                    crate::backend::lan_bridge_playback::record_stream_byte_progress(
                                        ctx,
                                        pct,
                                        bytes_sent,
                                        elapsed_s,
                                        false,
                                    );
                                }
                            }
                        }
                    }
                }
                Ok(None) => {
                    saw_eof = true;
                    break;
                }
                Err(_) => break,
            }
        }
        if let Some(ref ctx) = progress_ctx {
            let elapsed_s = started.elapsed().as_secs();
            let agg = crate::backend::lan_bridge_playback::coalesce_stream_session(
                ctx,
                start_byte,
                bytes_sent,
                total_bytes,
                elapsed_s,
                saved_any,
            );
            if total_bytes >= 8 * 1024 * 1024
                && agg.total_elapsed_s >= 15
                && agg.total_bytes >= 6 * 1024 * 1024
            {
                let bytes_pct =
                    ((agg.total_bytes.saturating_mul(100)) / total_bytes).clamp(0, 100) as i64;
                let pos_bytes = if agg.max_end_byte > 0 {
                    agg.max_end_byte
                } else {
                    0
                };
                let range_pct =
                    ((pos_bytes.saturating_mul(100)) / total_bytes).clamp(0, 100) as i64;
                let raw_pct = if range_pct >= 85 && bytes_pct < 75 && agg.total_elapsed_s < 180 {
                    bytes_pct
                } else if range_pct > 0 {
                    range_pct.max(bytes_pct)
                } else {
                    bytes_pct
                };
                let pct = if saw_eof && raw_pct > 95 && bytes_pct >= 75 && agg.total_elapsed_s >= 45
                {
                    95
                } else {
                    raw_pct.min(if bytes_pct >= 75 { 95 } else { 89 })
                };
                if (3..=95).contains(&pct)
                    && pct != last_saved_pct
                    && crate::backend::lan_bridge_playback::should_save_coalesced_close(ctx, pct)
                {
                    crate::backend::lan_bridge_playback::record_stream_byte_progress(
                        ctx,
                        pct,
                        agg.total_bytes,
                        agg.total_elapsed_s,
                        true,
                    );
                }
            } else if !agg.saved_any && elapsed_s >= 3 && bytes_sent >= 512 * 1024 {
                crate::backend::lan_bridge_playback::record_stream_short_close(
                    ctx,
                    agg.total_bytes,
                    agg.total_elapsed_s,
                    total_bytes,
                );
            }
        }
        let _ = writer.shutdown().await;
    });
    let stream = ReaderStream::with_capacity(reader, 64 * 1024);
    out.body(Body::from_stream(stream))
        .unwrap_or_else(|_| Response::new(Body::empty()))
}
