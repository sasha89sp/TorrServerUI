use serde_json::{json, Value};
use torrserver_core::{detect_file_codec, PeerInfo, TorrentDetailsData, TorrentFile};

use crate::torrserver::client::{TorrServerClient, TorrServerError};

/// Fetches detailed torrent stats (`file_stats`, `poster`, `data`, and peers/swarm info)
/// via `POST /torrents` with `{ "action": "get", "hash": hash }`.
pub async fn fetch_torrent_details(
    client: &TorrServerClient,
    hash: &str,
) -> Result<TorrentDetailsData, TorrServerError> {
    let val = client
        .post_torrents_raw(json!({ "action": "get", "hash": hash }))
        .await?;

    let title = first_non_empty(&[
        val.get("title").and_then(Value::as_str),
        val.get("name").and_then(Value::as_str),
    ])
    .unwrap_or_else(|| hash.to_string());

    let poster_hint = val
        .get("poster")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();

    let data_json_hint = val
        .get("data")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();

    let tracker_url_hint = extract_tracker_url(&data_json_hint, &val);

    let files = parse_file_stats(&val);
    let down_speed_bps = val
        .get("download_speed")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
        .max(0.0) as u64;
    let up_speed_bps = val
        .get("upload_speed")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
        .max(0.0) as u64;
    let connected_seeders = val
        .get("connected_seeders")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let active_peers = val
        .get("active_peers")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let total_peers = val
        .get("total_peers")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let half_open = val
        .get("half_open_peers")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let pending = val
        .get("pending_peers")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;

    let mut peers = parse_explicit_peers(&val);
    if peers.is_empty() && (total_peers > 0 || active_peers > 0 || connected_seeders > 0) {
        peers.push(PeerInfo {
            address: format!("Swarm: {connected_seeders} seeders"),
            client: "BitTorrent / TorrServer".to_string(),
            progress_pct: 100,
            speed_bps: down_speed_bps,
        });
        peers.push(PeerInfo {
            address: format!("Active peers: {active_peers} / {total_peers}"),
            client: format!("Half-open: {half_open} • Pending: {pending}"),
            progress_pct: 0,
            speed_bps: up_speed_bps,
        });
    }

    Ok(TorrentDetailsData {
        hash: hash.to_ascii_lowercase(),
        title,
        files,
        peers,
        poster_hint,
        data_json_hint,
        tracker_url_hint,
        down_speed_bps,
        up_speed_bps,
        connected_seeders,
        active_peers,
        total_peers,
    })
}

fn parse_file_stats(val: &Value) -> Vec<TorrentFile> {
    let Some(arr) = val.get("file_stats").and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .enumerate()
        .map(|(idx, item)| {
            let id = item
                .get("id")
                .and_then(Value::as_i64)
                .unwrap_or((idx + 1) as i64) as i32;
            let path = item
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let size_bytes = item.get("length").and_then(Value::as_u64).unwrap_or(0);
            let is_video = is_video_file(&path);
            let codec = detect_file_codec(&path);
            TorrentFile {
                id,
                path,
                size_bytes,
                is_video,
                watched: false,
                codec,
            }
        })
        .collect()
}

fn parse_explicit_peers(val: &Value) -> Vec<PeerInfo> {
    let Some(arr) = val.get("peers").and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|p| {
            let addr = first_non_empty(&[
                p.get("addr").and_then(Value::as_str),
                p.get("address").and_then(Value::as_str),
                p.get("ip").and_then(Value::as_str),
            ])?;
            let client = p
                .get("client")
                .and_then(Value::as_str)
                .unwrap_or("Peer")
                .to_string();
            let progress_pct = p
                .get("progress")
                .and_then(Value::as_f64)
                .map(|v| (v * 100.0).clamp(0.0, 100.0) as u8)
                .unwrap_or(0);
            let speed_bps = p
                .get("download_speed")
                .or_else(|| p.get("speed"))
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                .max(0.0) as u64;
            Some(PeerInfo {
                address: addr,
                client,
                progress_pct,
                speed_bps,
            })
        })
        .collect()
}

fn extract_tracker_url(data_json: &str, root: &Value) -> String {
    if let Ok(parsed) = serde_json::from_str::<Value>(data_json) {
        for key in ["tracker_url", "topic_url", "url", "link"] {
            if let Some(u) = parsed.get(key).and_then(Value::as_str) {
                if u.starts_with("http://") || u.starts_with("https://") {
                    return u.to_string();
                }
            }
        }
    }
    if let Some(u) = root.get("category").and_then(Value::as_str) {
        if u.starts_with("http://") || u.starts_with("https://") {
            return u.to_string();
        }
    }
    String::new()
}

fn first_non_empty(opts: &[Option<&str>]) -> Option<String> {
    opts.iter()
        .flatten()
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .map(String::from)
}

fn is_video_file(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [
        ".mkv", ".mp4", ".avi", ".mov", ".wmv", ".ts", ".m2ts", ".flv", ".webm", ".m4v", ".mpg",
        ".mpeg",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}
