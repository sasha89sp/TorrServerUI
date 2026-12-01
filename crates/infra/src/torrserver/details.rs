use serde_json::{json, Value};
use torrserver_core::{
    detect_file_codec, detect_is_series, parse_quality_tags, PeerInfo, TorrentDetailsData,
    TorrentFile, TorrentItem, TorrentStatus,
};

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

    let returned_hash = val
        .get("hash")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if returned_hash.is_empty() {
        return Err(TorrServerError::Status(
            404,
            format!("Torrent {hash} not found in TorrServer"),
        ));
    }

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

/// Parses TorrServer `/torrents` (`action: "list"`) JSON resiliently (handles `file_stats: null`,
/// `title: null`, negative/float numbers, and `stat: 5` from MatriX.152+).
pub(crate) fn parse_torrents_list_value(val: &Value) -> Vec<TorrentItem> {
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    arr.iter().filter_map(parse_single_torrent).collect()
}

fn parse_single_torrent(v: &Value) -> Option<TorrentItem> {
    let obj = v.as_object()?;
    let hash = obj
        .get("hash")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if hash.is_empty() {
        return None;
    }

    let raw_title = obj.get("title").and_then(Value::as_str).unwrap_or("").trim();
    let raw_name = obj.get("name").and_then(Value::as_str).unwrap_or("").trim();
    let title = if !raw_title.is_empty() {
        raw_title.to_string()
    } else if !raw_name.is_empty() {
        raw_name.to_string()
    } else {
        hash.clone()
    };

    let torrent_size = json_u64(obj.get("torrent_size"));
    let down_speed_bps = json_f64(obj.get("download_speed")).max(0.0) as u64;
    let up_speed_bps = json_f64(obj.get("upload_speed")).max(0.0) as u64;
    let seeds = json_u64(obj.get("connected_seeders")).min(u32::MAX as u64) as u32;
    let active_peers = json_u64(obj.get("active_peers")).min(u32::MAX as u64) as u32;
    let total_peers = json_u64(obj.get("total_peers")).min(u32::MAX as u64) as u32;
    let loaded_size = json_u64(obj.get("loaded_size"));
    let preload_size = json_u64(obj.get("preload_size"));
    let preloaded_bytes = json_u64(obj.get("preloaded_bytes"));
    let stat = obj.get("stat").and_then(Value::as_i64).unwrap_or(0) as i32;
    let added_at = obj.get("timestamp").and_then(Value::as_i64).unwrap_or(0);

    let video_count = obj
        .get("file_stats")
        .and_then(Value::as_array)
        .map(|files| {
            files
                .iter()
                .filter(|f| {
                    f.get("path")
                        .and_then(Value::as_str)
                        .map(is_video_file)
                        .unwrap_or(false)
                })
                .count()
        })
        .unwrap_or(0);

    let status = match stat {
        2 | 3 => TorrentStatus::Active,
        1 => TorrentStatus::Buffering,
        4 => TorrentStatus::Done,
        _ => TorrentStatus::Paused,
    };

    let preload_pct = if preload_size > 0 {
        ((preloaded_bytes.saturating_mul(100)) / preload_size).min(100) as u8
    } else if torrent_size > 0 {
        ((loaded_size.saturating_mul(100)) / torrent_size).min(100) as u8
    } else {
        0
    };

    let tags = parse_quality_tags(&title);
    let is_series = detect_is_series(&title, video_count);

    Some(TorrentItem {
        hash,
        title,
        tracker: "TorrServer".to_string(),
        is_series,
        size_bytes: torrent_size,
        down_speed_bps,
        up_speed_bps,
        seeds,
        peers: active_peers.max(total_peers),
        cache_bytes: loaded_size.max(preloaded_bytes),
        preload_pct,
        status,
        added_at,
        tags,
    })
}

fn json_u64(v: Option<&Value>) -> u64 {
    match v {
        Some(Value::Number(n)) => n
            .as_u64()
            .or_else(|| n.as_i64().map(|i| i.max(0) as u64))
            .or_else(|| n.as_f64().map(|f| f.max(0.0) as u64))
            .unwrap_or(0),
        _ => 0,
    }
}

fn json_f64(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_matrix_152_payload_with_null_file_stats() {
        let raw = r#"[
            {"hash":"abcdef1234567890abcdef1234567890abcdef12","title":"Spider-Man 2160p","stat":5,"torrent_size":0,"file_stats":null},
            {"hash":"1234567890abcdef1234567890abcdef12345678","name":"Fallback Name","title":null,"stat":3,"download_speed":1024.5,"file_stats":[{"path":"ep1.mkv"},{"path":"ep2.mkv"},{"path":"ep3.mkv"}]}
        ]"#;
        let val: Value = serde_json::from_str(raw).unwrap();
        let list = parse_torrents_list_value(&val);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].title, "Spider-Man 2160p");
        assert_eq!(list[1].title, "Fallback Name");
        assert!(list[1].is_series);
    }
}
