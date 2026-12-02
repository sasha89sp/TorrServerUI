use chrono::Utc;
use serde_json::Value;
use std::collections::HashSet;
use torrserver_core::{build_magnet_with_trackers, normalize_magnet_or_hash};

use crate::torrents_backup::SavedTorrentRecord;

/// Parses JSON torrent exports in array, wrapped object (`torrents`/`items`/`records`/`links`),
/// single object, or `{ hash: magnet }` map formats into deduplicated `SavedTorrentRecord`s.
pub fn parse_import_json_str(raw: &str) -> Result<Vec<SavedTorrentRecord>, String> {
    let cleaned = raw.trim_start_matches('\u{feff}').trim();
    let root: Value =
        serde_json::from_str(cleaned).map_err(|e| format!("Invalid JSON syntax: {e}"))?;

    let now = Utc::now().timestamp();
    let mut parsed = Vec::new();

    match &root {
        Value::Array(arr) => {
            for (idx, item) in arr.iter().enumerate() {
                if let Some(rec) = parse_value_record(item, None, now - (idx as i64)) {
                    parsed.push(rec);
                }
            }
        }
        Value::Object(map) => {
            let mut found_wrapper = false;
            for wrapper_key in ["torrents", "items", "records", "links"] {
                if let Some(Value::Array(arr)) = map.get(wrapper_key) {
                    found_wrapper = true;
                    for (idx, item) in arr.iter().enumerate() {
                        if let Some(rec) = parse_value_record(item, None, now - (idx as i64)) {
                            parsed.push(rec);
                        }
                    }
                    break;
                }
            }
            if !found_wrapper {
                if let Some(single) = parse_value_record(&root, None, now) {
                    parsed.push(single);
                } else {
                    for (idx, (k, v)) in map.iter().enumerate() {
                        if let Some(rec) = parse_value_record(v, Some(k.as_str()), now - (idx as i64))
                        {
                            parsed.push(rec);
                        }
                    }
                }
            }
        }
        _ => return Err("Unsupported JSON export format".to_string()),
    }

    let mut seen = HashSet::new();
    let mut unique = Vec::with_capacity(parsed.len());
    for rec in parsed {
        if seen.insert(rec.hash.clone()) {
            unique.push(rec);
        }
    }

    if unique.is_empty() {
        return Err("No valid torrents found in JSON file".to_string());
    }
    Ok(unique)
}

fn parse_value_record(val: &Value, key_hint: Option<&str>, now: i64) -> Option<SavedTorrentRecord> {
    if let Some(s) = val.as_str() {
        let magnet = normalize_magnet_or_hash(s)?;
        let hash = extract_btih_hash(&magnet).or_else(|| key_hint.and_then(clean_hash))?;
        return Some(SavedTorrentRecord {
            title: hash.clone(),
            hash,
            magnet,
            tracker: "Import".to_string(),
            added_at: now,
            torrent_file: None,
            poster: None,
            size_bytes: 0,
            seeds: 0,
            peers: 0,
            topic_url: None,
        });
    }

    let obj = val.as_object()?;
    let raw_magnet = obj
        .get("magnet")
        .or_else(|| obj.get("link"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let raw_hash = obj
        .get("hash")
        .and_then(Value::as_str)
        .and_then(clean_hash)
        .or_else(|| raw_magnet.and_then(extract_btih_hash))
        .or_else(|| key_hint.and_then(clean_hash))?;

    let title = obj
        .get("title")
        .or_else(|| obj.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| raw_hash.clone());

    let magnet = raw_magnet
        .and_then(|m| normalize_magnet_or_hash(m).or_else(|| Some(m.to_string())))
        .unwrap_or_else(|| build_magnet_with_trackers(&raw_hash, &title));

    let data_str = obj.get("data").and_then(Value::as_str).unwrap_or("");
    let tracker = obj
        .get("tracker")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| {
            if !data_str.is_empty() && data_str.chars().all(|c| c.is_ascii_digit()) {
                "RuTor".to_string()
            } else {
                "Import".to_string()
            }
        });

    let added_at = obj
        .get("added_at")
        .or_else(|| obj.get("timestamp"))
        .and_then(Value::as_i64)
        .filter(|&v| v > 0)
        .unwrap_or(now);

    let torrent_file = obj
        .get("torrent_file")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let poster = obj
        .get("poster")
        .and_then(Value::as_str)
        .and_then(normalize_poster_url);

    let size_bytes = obj
        .get("size_bytes")
        .or_else(|| obj.get("torrent_size"))
        .and_then(Value::as_u64)
        .unwrap_or_else(|| extract_size_from_data(data_str));

    let seeds = obj
        .get("seeds")
        .or_else(|| obj.get("connected_seeders"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;

    let peers = obj
        .get("peers")
        .or_else(|| obj.get("total_peers"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;

    let topic_url = obj
        .get("topic_url")
        .or_else(|| obj.get("tracker_url"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
        .map(String::from)
        .or_else(|| {
            if !data_str.is_empty() && data_str.chars().all(|c| c.is_ascii_digit()) {
                Some(format!("https://rutor.info/torrent/{data_str}"))
            } else {
                None
            }
        });

    Some(SavedTorrentRecord {
        hash: raw_hash,
        title,
        magnet,
        tracker,
        added_at,
        torrent_file,
        poster,
        size_bytes,
        seeds,
        peers,
        topic_url,
    })
}

fn clean_hash(raw: &str) -> Option<String> {
    let t = raw.trim().to_ascii_lowercase();
    let valid_hex = t.len() == 40 && t.chars().all(|c| c.is_ascii_hexdigit());
    let valid_b32 = t.len() == 32 && t.chars().all(|c| c.is_ascii_alphanumeric());
    if valid_hex || valid_b32 { Some(t) } else { None }
}

fn extract_btih_hash(magnet: &str) -> Option<String> {
    let lower = magnet.to_ascii_lowercase();
    let idx = lower.find("urn:btih:")?;
    let token = lower[idx + 9..].split('&').next().unwrap_or("").trim();
    clean_hash(token)
}

fn normalize_poster_url(raw: &str) -> Option<String> {
    let t = raw.trim();
    if !torrserver_core::is_valid_poster_url(t) {
        return None;
    }
    if t.starts_with("http://") || t.starts_with("https://") {
        if t.len() > 2048 {
            return None;
        }
    }
    Some(t.to_string())
}

fn extract_size_from_data(data_str: &str) -> u64 {
    let trimmed = data_str.trim();
    if !trimmed.starts_with('{') {
        return 0;
    }
    serde_json::from_str::<Value>(trimmed)
        .ok()
        .and_then(|v| v.get("TorrServer")?.get("Files")?.as_array().cloned())
        .map(|files| files.iter().filter_map(|f| f.get("length").and_then(Value::as_u64)).sum())
        .unwrap_or(0)
}
