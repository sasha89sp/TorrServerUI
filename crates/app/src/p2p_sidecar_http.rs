//! Loopback HTTP/1.1 transport, token generator, and DTO helpers for `p2p_sidecar`.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use torrserver_core::{
    build_magnet_with_trackers, parse_quality_tags, SearchProvider, SearchResult,
};

const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const HTTP_TIMEOUT: Duration = Duration::from_secs(2);

pub(crate) fn generate_ephemeral_token() -> String {
    let mut out = String::with_capacity(64);
    for i in 0..4u64 {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(i);
        hasher.write_u32(std::process::id());
        out.push_str(&format!("{:016x}", hasher.finish()));
    }
    out
}

pub(crate) fn parse_ready_port(line: &str) -> Option<u16> {
    let json_part = line.trim().strip_prefix("ASRX_P2P_READY ")?;
    let val: Value = serde_json::from_str(json_part).ok()?;
    val.get("port")
        .and_then(Value::as_u64)
        .and_then(|p| u16::try_from(p).ok())
}

pub(crate) fn http_request_loopback(
    port: u16,
    token: &str,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> Result<(u16, String), String> {
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let mut stream = TcpStream::connect_timeout(&addr, HTTP_TIMEOUT)
        .map_err(|e| format!("loopback connect failed: {e}"))?;
    let _ = stream.set_read_timeout(Some(HTTP_TIMEOUT));
    let _ = stream.set_write_timeout(Some(HTTP_TIMEOUT));

    let body_bytes = body.unwrap_or("").as_bytes();
    let req = format!(
        "{method} {path} HTTP/1.1\r\n\
         Host: 127.0.0.1:{port}\r\n\
         Authorization: Bearer {token}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n",
        body_bytes.len()
    );
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    if !body_bytes.is_empty() {
        stream.write_all(body_bytes).map_err(|e| e.to_string())?;
    }
    stream.flush().map_err(|e| e.to_string())?;

    let mut raw = Vec::with_capacity(4096);
    stream
        .take(MAX_RESPONSE_BYTES as u64)
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;

    let Some(split) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Err("invalid HTTP response from asrx-p2p".to_string());
    };
    let head = String::from_utf8_lossy(&raw[..split]);
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(500);
    let resp_body = String::from_utf8_lossy(&raw[split + 4..]).into_owned();
    Ok((status, resp_body))
}

pub(crate) fn percent_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub(crate) fn disk_storage_sizes(root: &Path) -> (u64, u64, u64, u64, u64) {
    let idx = file_family_size(&root.join("torrents_index.db"));
    let chat = file_family_size(&root.join("chat.db"));
    let (blobs, count) = dir_bytes_and_count(&root.join("blobs"));
    (0, idx, chat, blobs, count)
}

fn file_family_size(base: &Path) -> u64 {
    let mut total = std::fs::metadata(base).map(|m| m.len()).unwrap_or(0);
    for suffix in ["-wal", "-shm"] {
        let p = PathBuf::from(format!("{}{}", base.display(), suffix));
        total = total.saturating_add(std::fs::metadata(p).map(|m| m.len()).unwrap_or(0));
    }
    total
}

fn dir_bytes_and_count(dir: &Path) -> (u64, u64) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    let mut bytes = 0u64;
    let mut count = 0u64;
    for entry in rd.flatten() {
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                bytes = bytes.saturating_add(meta.len());
                count = count.saturating_add(1);
            }
        }
    }
    (bytes, count)
}

pub(crate) fn value_to_search_result(v: &Value) -> Option<SearchResult> {
    let infohash = v.get("infohash")?.as_str()?.to_string();
    let title_raw = v.get("title")?.as_str()?.to_string();
    let tracker = v.get("tracker").and_then(Value::as_str).unwrap_or("rutor");
    let size_bytes = v.get("size").and_then(Value::as_u64).unwrap_or(0);
    let added_at = v.get("added_at").and_then(Value::as_i64).unwrap_or(0);
    let is_verified = v.get("is_verified").and_then(Value::as_bool).unwrap_or(true);
    let magnet_raw = v.get("magnet_uri").and_then(Value::as_str).unwrap_or("");

    let provider = match tracker.to_ascii_lowercase().as_str() {
        t if t.contains("rutracker") => SearchProvider::RuTracker,
        t if t.contains("jacred") => SearchProvider::JacRed,
        _ => SearchProvider::RuTor,
    };
    let magnet = if magnet_raw.trim().starts_with("magnet:?") {
        magnet_raw.to_string()
    } else {
        build_magnet_with_trackers(&infohash, &title_raw)
    };
    let title = if is_verified {
        title_raw
    } else {
        format!("{title_raw} [Непроверено]")
    };
    let published_label = if is_verified {
        format!("Офлайн-индекс • {tracker}")
    } else {
        format!("Офлайн-индекс • Непроверено ({tracker})")
    };
    let quality_tags = parse_quality_tags(&title);
    Some(SearchResult {
        id: format!("offline:{infohash}"),
        infohash,
        title,
        magnet,
        topic_url: String::new(),
        provider,
        size_bytes,
        seeds: u32::from(is_verified),
        leeches: 0,
        published_at: added_at,
        published_label,
        quality_tags,
        poster_url: String::new(),
        kp_id: None,
        imdb_id: String::new(),
        rating_kp: None,
        rating_imdb: None,
    })
}
