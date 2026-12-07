use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt, SeekFrom};
use tokio::net::TcpStream;
use torrserver_core::percent_encode_basic;

use super::lan_bridge::{LanBridgeState, LanOfflineEntry};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanViewedEvent {
    pub hash: String,
    pub file_id: i32,
    pub viewed: bool,
}

pub struct ParsedHttpRequest {
    pub method: String,
    pub target: String,
    pub path: String,
    pub query: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

pub async fn read_http_request(stream: &mut TcpStream) -> Option<ParsedHttpRequest> {
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 2048];
    let header_end = loop {
        if buf.len() > 65_536 {
            return None;
        }
        let n = tokio::time::timeout(std::time::Duration::from_secs(12), stream.read(&mut tmp))
            .await
            .ok()?
            .ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
    };

    let head_str = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head_str.split("\r\n");
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_ascii_uppercase();
    let target = parts.next()?.to_string();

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
        let n = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            stream.read(&mut tmp[..need]),
        )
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

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

pub fn query_param(query: &str, name: &str) -> Option<String> {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k.eq_ignore_ascii_case(name) {
            return Some(percent_decode_basic(v));
        }
    }
    None
}

pub fn has_query_flag(query: &str, name: &str) -> bool {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k.trim().eq_ignore_ascii_case(name) {
            let val = v.trim();
            return !val.eq_ignore_ascii_case("false") && val != "0";
        }
    }
    false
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
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn guess_mime_type(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mkv" => "video/x-matroska",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "ts" | "m2ts" => "video/mp2t",
        "mov" => "video/quicktime",
        "wmv" => "video/x-ms-wmv",
        "flv" => "video/x-flv",
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "srt" => "application/x-subrip",
        _ => "application/octet-stream",
    }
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
        let start = total.saturating_sub(suffix);
        return Some((start, total - 1));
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
    if end < start {
        None
    } else {
        Some((start, end))
    }
}

pub async fn write_simple_response(
    stream: &mut TcpStream,
    status_line: &str,
    content_type: &str,
    body: &[u8],
    head_only: bool,
) {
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
    let _ = stream.write_all(header.as_bytes()).await;
    if !head_only && !body.is_empty() {
        let _ = stream.write_all(body).await;
    }
    let _ = stream.flush().await;
}

/// Streams a local file with full HTTP/1.1 `206 Partial Content` Range support (~64 KB RAM).
pub async fn stream_local_file(
    stream: &mut TcpStream,
    file_path: &Path,
    range_header: Option<&str>,
    head_only: bool,
) {
    let Ok(meta) = tokio::fs::metadata(file_path).await else {
        write_simple_response(stream, "404 Not Found", "text/plain; charset=utf-8", b"File not found", head_only).await;
        return;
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
                let _ = stream.write_all(hdr.as_bytes()).await;
                return;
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
         contentFeatures.dlna.org: DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Connection: close\r\n"
    );
    if partial {
        hdr.push_str(&format!("Content-Range: bytes {start}-{end}/{total}\r\n"));
    }
    hdr.push_str("\r\n");

    if stream.write_all(hdr.as_bytes()).await.is_err() || head_only || len == 0 {
        let _ = stream.flush().await;
        return;
    }

    let Ok(mut file) = File::open(file_path).await else {
        return;
    };
    if start > 0 && file.seek(SeekFrom::Start(start)).await.is_err() {
        return;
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
    let _ = stream.flush().await;
}

pub fn build_offline_m3u(base_url: &str, entries: &[LanOfflineEntry]) -> String {
    let base = base_url.trim_end_matches('/');
    let mut out = String::from("#EXTM3U\n");
    for e in entries {
        if !Path::new(&e.save_path).is_file() {
            continue;
        }
        let display_name = if e.file_name.trim().is_empty() {
            e.torrent_title.replace(['\r', '\n'], " ")
        } else {
            format!(
                "{} — {}",
                e.torrent_title.replace(['\r', '\n'], " "),
                e.file_name.replace(['\r', '\n'], " ")
            )
        };
        let logo = if e.poster_url.starts_with("http://") || e.poster_url.starts_with("https://") {
            format!(" tvg-logo=\"{}\"", e.poster_url.replace('"', ""))
        } else {
            String::new()
        };
        let enc_id = percent_encode_basic(&e.id);
        let enc_file = percent_encode_basic(
            Path::new(&e.save_path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("video.mkv"),
        );
        out.push_str(&format!("#EXTINF:-1{logo},{display_name}\n"));
        out.push_str(&format!("{base}/offline/{enc_id}/{enc_file}\n"));
    }
    out
}

/// Builds a TorrServer MatriX-compatible JSON object for an offline-only torrent group so Lampa
/// can browse and stream downloaded files from disk even if removed from TorrServer.
pub fn build_virtual_torrent_json(hash: &str, group: &[&LanOfflineEntry]) -> Value {
    let first = group[0];
    let total_size: u64 = group.iter().map(|e| e.size_bytes).sum();
    let files: Vec<Value> = group
        .iter()
        .map(|e| {
            let path = if e.file_name.trim().is_empty() {
                Path::new(&e.save_path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("video.mkv")
                    .to_string()
            } else {
                e.file_name.clone()
            };
            json!({
                "id": e.file_id.max(1),
                "path": path,
                "length": e.size_bytes
            })
        })
        .collect();
    let data_str = json!({ "TorrServer": { "Files": files } }).to_string();
    let title = format!("[На диске] {}", first.torrent_title);
    json!({
        "title": title,
        "name": title,
        "hash": hash,
        "poster": first.poster_url,
        "torrent_size": total_size,
        "stat": 3,
        "stat_string": "Offline on disk",
        "timestamp": first.updated_at,
        "file_stats": files,
        "data": data_str
    })
}

pub fn build_offline_stat_json(entry: &LanOfflineEntry) -> Value {
    json!({
        "title": entry.torrent_title,
        "name": entry.torrent_title,
        "hash": entry.torrent_hash,
        "poster": entry.poster_url,
        "stat": 3,
        "stat_string": "Offline on disk",
        "loaded_size": entry.size_bytes,
        "torrent_size": entry.size_bytes,
        "preloaded_bytes": entry.size_bytes,
        "timestamp": entry.updated_at,
        "file_stats": [{
            "id": entry.file_id.max(1),
            "path": entry.file_name,
            "length": entry.size_bytes
        }]
    })
}

pub fn should_mark_stream_viewed(req: &ParsedHttpRequest) -> bool {
    if req.method != "GET" {
        return false;
    }
    // Skip tiny bounded probe requests (e.g. `Range: bytes=0-1` or `bytes=0-1023`) from thumbnailers/sniffers
    if let Some(rh) = req.headers.get("range") {
        if let Some(spec) = rh.trim().strip_prefix("bytes=") {
            if let Some((s, e)) = spec.split(',').next().and_then(|p| p.trim().split_once('-')) {
                if let (Ok(start), Ok(end)) = (s.trim().parse::<u64>(), e.trim().parse::<u64>()) {
                    if start == 0 && end < 4096 {
                        return false;
                    }
                }
            }
        }
    }
    if req.path.starts_with("/play/") {
        return true;
    }
    if !req.path.starts_with("/stream") {
        return false;
    }
    // Exclude TorrServer preload/stat/m3u/save probe queries so only real playback triggers viewed state
    !(has_query_flag(&req.query, "preload")
        || has_query_flag(&req.query, "stat")
        || has_query_flag(&req.query, "m3u")
        || has_query_flag(&req.query, "m3u8")
        || has_query_flag(&req.query, "save"))
}

pub fn record_and_spawn_lan_viewed(
    http: &Client,
    upstream_url: &str,
    auth_header: Option<String>,
    hash: &str,
    file_index: i32,
    dedup: &std::sync::Mutex<HashMap<(String, i32), Instant>>,
    pending: &std::sync::Mutex<Vec<LanViewedEvent>>,
    state_arc: &std::sync::Mutex<LanBridgeState>,
) {
    let key_hash = hash.trim().to_ascii_lowercase();
    if key_hash.is_empty() {
        return;
    }
    let idx = file_index.max(1);
    let now = Instant::now();
    {
        let Ok(mut map) = dedup.lock() else { return; };
        map.retain(|_, ts| now.saturating_duration_since(*ts) < Duration::from_secs(120));
        let key = (key_hash.clone(), idx);
        if let Some(prev) = map.get(&key) {
            if now.saturating_duration_since(*prev) < Duration::from_secs(30) {
                return;
            }
        }
        map.insert(key, now);
    }
    if let Ok(mut st) = state_arc.lock() {
        let list = st.viewed_by_hash.entry(key_hash.clone()).or_default();
        if !list.contains(&idx) {
            list.push(idx);
        }
    }
    if let Ok(mut queue) = pending.lock() {
        if queue.len() < 256 {
            queue.push(LanViewedEvent {
                hash: key_hash.clone(),
                file_id: idx,
                viewed: true,
            });
        }
    }
    let url = format!("{}/viewed", upstream_url.trim_end_matches('/'));
    let http_cl = http.clone();
    tokio::spawn(async move {
        let mut builder = http_cl
            .post(&url)
            .timeout(Duration::from_secs(4))
            .json(&json!({ "action": "set", "hash": key_hash, "file_index": idx }));
        if let Some(ref auth) = auth_header {
            builder = builder.header("authorization", auth);
        }
        let _ = builder.send().await;
    });
}

