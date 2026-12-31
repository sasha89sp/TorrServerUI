//! HTTP/1.1 parsing, local Range 206 streaming, offline media indexing,
//! and direct MatriX reverse-streaming proxy for Smart TVs (Samsung / Philips).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use reqwest::Client;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt, SeekFrom};
use tokio::net::TcpStream;
use torrserver_core::percent_encode_basic;

use crate::backend::process_mgr::resolve_downloads_dir;

pub const DLNA_FLAGS_SEEKABLE: &str =
    "DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000";

pub struct ParsedHttpRequest {
    pub method: String,
    pub target: String,
    pub path: String,
    pub query: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct OfflineMediaItem {
    pub id: String,
    pub title: String,
    pub file_name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub mime: &'static str,
}

fn lan_proxy_http_client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(4))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

pub async fn read_http_request(stream: &mut TcpStream) -> Option<ParsedHttpRequest> {
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 2048];
    let header_end = loop {
        if buf.len() > 65_536 {
            return None;
        }
        let n = tokio::time::timeout(Duration::from_secs(12), stream.read(&mut tmp))
            .await
            .ok()?
            .ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
    };

    let head_str = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head_str.split("\r\n");
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_ascii_uppercase();
    let raw_target = parts.next()?.to_string();
    // Normalize absolute-form HTTP targets (e.g. `GET http://192.168.1.10:8091/stream/...`) sent by older TVs.
    let target = if raw_target.starts_with("http://") || raw_target.starts_with("https://") {
        if let Ok(u) = url::Url::parse(&raw_target) {
            match u.query() {
                Some(q) if !q.is_empty() => format!("{}?{q}", u.path()),
                _ => u.path().to_string(),
            }
        } else {
            raw_target
        }
    } else {
        raw_target
    };

    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target.clone(), String::new()),
    };

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0)
        .min(2 * 1024 * 1024);

    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < content_len {
        let need = (content_len - body.len()).min(tmp.len());
        let n = tokio::time::timeout(Duration::from_secs(10), stream.read(&mut tmp[..need]))
            .await
            .ok()?
            .ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(content_len);

    Some(ParsedHttpRequest {
        method,
        target,
        path,
        query,
        headers,
        body,
    })
}

pub fn percent_decode_basic(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn query_param(query: &str, name: &str) -> Option<String> {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k.trim().eq_ignore_ascii_case(name) {
            return Some(percent_decode_basic(v));
        }
    }
    None
}

pub fn guess_mime_type(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    mime_from_ext(&ext)
}

pub fn mime_from_ext(ext: &str) -> &'static str {
    match ext {
        "mkv" => "video/x-matroska",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "ts" | "m2ts" | "mts" => "video/mp2t",
        "mpg" | "mpeg" | "vob" => "video/mpeg",
        "mov" => "video/quicktime",
        "wmv" => "video/x-ms-wmv",
        "flv" => "video/x-flv",
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "m4a" | "aac" => "audio/mp4",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "srt" => "application/x-subrip",
        _ => "application/octet-stream",
    }
}

pub fn guess_mime_from_url(raw_url: &str) -> &'static str {
    let clean = raw_url.split('?').next().unwrap_or(raw_url);
    let mime = guess_mime_type(Path::new(clean));
    if mime != "application/octet-stream" {
        return mime;
    }
    let low = raw_url.to_ascii_lowercase();
    if low.contains(".mp3") || low.contains("audius.co") || low.contains("dzcdn.net") {
        return "audio/mpeg";
    }
    if low.contains(".m4a") || low.contains("mzstatic.com") {
        return "audio/mp4";
    }
    if low.contains(".flac") {
        return "audio/flac";
    }
    if low.contains("stream.ts") {
        return "video/mp2t";
    }
    if low.contains("/stream") || low.contains("/play/") {
        return "video/x-matroska";
    }
    "video/mp4"
}

pub fn is_media_filename(name: &str) -> bool {
    let ext = Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "mkv" | "mp4" | "m4v" | "avi" | "ts" | "m2ts" | "mov" | "wmv" | "flv" | "webm" | "mpg"
            | "mpeg" | "vob" | "mp3" | "flac" | "m4a" | "aac" | "ogg" | "opus" | "wav"
    )
}

pub fn parse_byte_range(header: &str, total: u64) -> Option<(u64, u64)> {
    if total == 0 {
        return None;
    }
    let spec = header.trim().strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (s, e) = first.split_once('-')?;
    if s.is_empty() {
        let suffix: u64 = e.trim().parse().ok()?;
        if suffix == 0 {
            return None;
        }
        return Some((total.saturating_sub(suffix), total - 1));
    }
    let start: u64 = s.trim().parse().ok()?;
    if start >= total {
        return None;
    }
    let end = if e.trim().is_empty() {
        total - 1
    } else {
        e.trim().parse::<u64>().ok()?.min(total - 1)
    };
    if end < start { None } else { Some((start, end)) }
}

pub async fn write_simple_response(
    stream: &mut TcpStream,
    status_line: &str,
    content_type: &str,
    body: &[u8],
    head_only: bool,
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status_line}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Private-Network: true\r\n\
         Access-Control-Allow-Methods: GET, POST, HEAD, OPTIONS\r\n\
         Access-Control-Allow-Headers: *\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes()).await?;
    if !head_only && !body.is_empty() {
        stream.write_all(body).await?;
    }
    stream.flush().await
}

/// Streams a local file with HTTP/1.1 `206 Partial Content` Range support and Samsung/Philips DLNA headers.
pub async fn stream_local_file(
    stream: &mut TcpStream,
    file_path: &Path,
    range_header: Option<&str>,
    head_only: bool,
) -> std::io::Result<()> {
    let Ok(meta) = tokio::fs::metadata(file_path).await else {
        return write_simple_response(stream, "404 Not Found", "text/plain; charset=utf-8", b"File not found", head_only).await;
    };
    let total = meta.len();
    let mime = guess_mime_type(file_path);

    let (status_line, start, end, partial) = if let Some(rh) = range_header {
        match parse_byte_range(rh, total) {
            Some((s, e)) => ("206 Partial Content", s, e, true),
            None => {
                let hdr = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\n\
                     Access-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                stream.write_all(hdr.as_bytes()).await?;
                return stream.flush().await;
            }
        }
    } else if total == 0 {
        ("200 OK", 0, 0, false)
    } else {
        ("200 OK", 0, total - 1, false)
    };

    let len = if total == 0 { 0 } else { end - start + 1 };
    let mut hdr = format!(
        "HTTP/1.1 {status_line}\r\n\
         Content-Type: {mime}\r\n\
         Accept-Ranges: bytes\r\n\
         Content-Length: {len}\r\n\
         transferMode.dlna.org: Streaming\r\n\
         contentFeatures.dlna.org: {DLNA_FLAGS_SEEKABLE}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Connection: close\r\n"
    );
    if partial {
        hdr.push_str(&format!("Content-Range: bytes {start}-{end}/{total}\r\n"));
    }
    hdr.push_str("\r\n");

    stream.write_all(hdr.as_bytes()).await?;
    if head_only || len == 0 {
        return stream.flush().await;
    }

    let Ok(mut file) = File::open(file_path).await else {
        return Ok(());
    };
    if start > 0 && file.seek(SeekFrom::Start(start)).await.is_err() {
        return Ok(());
    }

    let mut remaining = len;
    let mut chunk = vec![0u8; 64 * 1024];
    while remaining > 0 {
        let to_read = (remaining as usize).min(chunk.len());
        match file.read(&mut chunk[..to_read]).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if stream.write_all(&chunk[..n]).await.is_err() {
                    break;
                }
                remaining -= n as u64;
            }
        }
    }
    stream.flush().await
}

/// Directly reverse-proxies MatriX `/stream*` or `/play/*` over `:8091` with Range `206` & DLNA headers,
/// avoiding `HTTP 302` redirects and `127.0.0.1` URLs that 10-year-old Samsung & Philips TVs reject.
pub async fn proxy_matrix_stream(
    stream: &mut TcpStream,
    matrix_url: &str,
    req: &ParsedHttpRequest,
    head_only: bool,
) -> std::io::Result<()> {
    // Block path traversal (e.g. `/stream/../settings`) so `:8091` only proxies `/stream*` or `/play/*`.
    if crate::backend::lan_security::has_path_traversal(&req.path, &req.target) {
        return write_simple_response(
            stream,
            "400 Bad Request",
            "text/plain; charset=utf-8",
            b"Invalid stream path",
            head_only,
        )
        .await;
    }
    let upstream_url = format!("{}{}", matrix_url.trim_end_matches('/'), req.target);
    let client = lan_proxy_http_client();
    let method = if head_only { reqwest::Method::HEAD } else { reqwest::Method::GET };
    let mut builder = client.request(method, &upstream_url);
    if let Some(range) = req.headers.get("range") {
        builder = builder.header("Range", range);
    }

    let resp = match builder.send().await {
        Ok(r) => r,
        Err(err) => {
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "error",
                "Lampa/TV: сбой прокси потока → MatriX (502)",
                &format!("{} {} · {}", req.method, req.path, err),
                Some(format!("upstream={}", matrix_url.trim_end_matches('/'))),
            );
            return write_simple_response(
                stream,
                "502 Bad Gateway",
                "text/plain; charset=utf-8",
                b"MatriX offline",
                head_only,
            )
            .await;
        }
    };
    let mut resp = resp;

    let code = resp.status();
    if code.as_u16() >= 400 {
        crate::backend::hum_audio_proxy::log_module_event(
            "Smart TV",
            "warn",
            "Lampa/TV: MatriX вернул ошибку потока",
            &format!("HTTP {} · {} {}", code.as_u16(), req.method, req.path),
            Some(format!("upstream={}", matrix_url.trim_end_matches('/'))),
        );
    }
    let status_line = format!(
        "{} {}",
        code.as_u16(),
        code.canonical_reason().unwrap_or("OK")
    );
    let resp_mime = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty() && !s.contains("octet-stream"))
        .unwrap_or_else(|| guess_mime_from_url(&req.path));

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
    let dlna_flags = if is_seekable {
        DLNA_FLAGS_SEEKABLE
    } else {
        "DLNA.ORG_OP=00;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000"
    };

    let mut hdr = format!(
        "HTTP/1.1 {status_line}\r\n\
         Content-Type: {resp_mime}\r\n\
         {}transferMode.dlna.org: Streaming\r\n\
         contentFeatures.dlna.org: {dlna_flags}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Private-Network: true\r\n\
         Connection: close\r\n",
        if is_seekable { "Accept-Ranges: bytes\r\n" } else { "" }
    );
    if let Some(cl) = upstream_cl {
        hdr.push_str(&format!("Content-Length: {cl}\r\n"));
    }
    if let Some(cr) = resp.headers().get("content-range").and_then(|v| v.to_str().ok()) {
        hdr.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    if let Some(disp) = resp.headers().get("content-disposition").and_then(|v| v.to_str().ok()) {
        hdr.push_str(&format!("Content-Disposition: {disp}\r\n"));
    }
    hdr.push_str("\r\n");

    stream.write_all(hdr.as_bytes()).await?;
    if head_only {
        return stream.flush().await;
    }

    while let Ok(Some(chunk)) = resp.chunk().await {
        if stream.write_all(&chunk).await.is_err() {
            break;
        }
    }
    stream.flush().await
}

fn deterministic_offline_id(path: &Path) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in path.to_string_lossy().as_bytes() {
        h = (h ^ (*b as u64)).wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn collect_dir_recursive(dir: &Path, depth: u8, out: &mut Vec<OfflineMediaItem>) {
    if depth == 0 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_dir_recursive(&p, depth - 1, out);
            continue;
        }
        if !p.is_file() {
            continue;
        }
        let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        if fname.is_empty() || !is_media_filename(&fname) {
            continue;
        }
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        if size_bytes < 4096 {
            continue;
        }
        let parent_name = p.parent().and_then(|par| par.file_name()).and_then(|n| n.to_str()).unwrap_or("");
        let title = if !parent_name.is_empty() && !parent_name.eq_ignore_ascii_case("Downloads") {
            format!("{parent_name} — {fname}")
        } else {
            fname.clone()
        };
        out.push(OfflineMediaItem {
            id: deterministic_offline_id(&p),
            title,
            file_name: fname,
            mime: guess_mime_type(&p),
            path: p,
            size_bytes,
        });
    }
}

pub fn collect_offline_media(userdata_dir: &Path) -> Vec<OfflineMediaItem> {
    let mut items = Vec::new();
    let dl_dir = resolve_downloads_dir(userdata_dir);
    collect_dir_recursive(&dl_dir, 4, &mut items);

    let lg_cfg = crate::backend::libreget_types::load_libreget_config(userdata_dir);
    if lg_cfg.expose_to_lampa_dlna {
        let lg_dir = crate::backend::libreget_types::resolve_libreget_save_dir(userdata_dir, &lg_cfg);
        if !lg_dir.starts_with(&dl_dir) {
            collect_dir_recursive(&lg_dir, 4, &mut items);
        }
    }

    let mut seen = std::collections::HashSet::new();
    items.retain(|it| seen.insert(it.id.clone()));
    items.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    items
}

pub fn build_offline_url(base: &str, item: &OfflineMediaItem) -> String {
    let enc_file = percent_encode_basic(&item.file_name);
    format!("{}/offline/{}/{}", base.trim_end_matches('/'), item.id, enc_file)
}
