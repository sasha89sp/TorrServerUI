//! LRCLIB synced & plain lyrics client with local disk caching for Hum.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use torrserver_core::percent_encode_basic;

use crate::backend::hum_ytm::resolve_hum_clients;
use crate::backend::process_mgr::ProcessManager;

const LRCLIB_TTL_SECS: u64 = 30 * 24 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumLyricLine {
    pub time_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumLyricsPayload {
    pub track_id: String,
    pub track_name: String,
    pub artist_name: String,
    pub synced: bool,
    pub lines: Vec<HumLyricLine>,
    pub plain_lyrics: String,
    pub source: String,
}

fn lyrics_cache_path(userdata_dir: &Path, artist: &str, title: &str) -> PathBuf {
    let mut hasher = Sha256::new();
    hasher.update(artist.trim().to_lowercase().as_bytes());
    hasher.update(b"::");
    hasher.update(title.trim().to_lowercase().as_bytes());
    let hex = format!("{:x}", hasher.finalize());
    let dir = userdata_dir.join("cache").join("hum_lyrics");
    let _ = fs::create_dir_all(&dir);
    dir.join(format!("{}.json", &hex[..24]))
}

pub fn parse_lrc(lrc: &str) -> Vec<HumLyricLine> {
    let mut out = Vec::new();
    for raw_line in lrc.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let mut timestamps: Vec<u64> = Vec::new();
        let mut rest = line;
        while rest.starts_with('[') {
            let Some(end) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..end];
            if let Some(ms) = parse_lrc_tag(tag) {
                timestamps.push(ms);
                rest = rest[end + 1..].trim_start();
            } else {
                // Metadata tag like [ar:...] or [ti:...]
                timestamps.clear();
                break;
            }
        }
        if timestamps.is_empty() {
            continue;
        }
        let text = rest.trim().to_string();
        for ts in timestamps {
            out.push(HumLyricLine {
                time_ms: ts,
                text: text.clone(),
            });
        }
    }
    out.sort_by_key(|l| l.time_ms);
    out
}

fn parse_lrc_tag(tag: &str) -> Option<u64> {
    let (mins_str, sec_part) = tag.trim().split_once(':')?;
    let mins: u64 = mins_str.trim().parse().ok()?;
    let (secs_str, frac_str) = match sec_part.split_once('.') {
        Some((s, f)) => (s, f),
        None => (sec_part, "0"),
    };
    let secs: u64 = secs_str.trim().parse().ok()?;
    let frac_clean: String = frac_str.chars().take_while(|c| c.is_ascii_digit()).collect();
    let ms: u64 = match frac_clean.len() {
        0 => 0,
        1 => frac_clean.parse::<u64>().unwrap_or(0) * 100,
        2 => frac_clean.parse::<u64>().unwrap_or(0) * 10,
        _ => frac_clean[..3].parse::<u64>().unwrap_or(0),
    };
    Some((mins * 60 + secs) * 1000 + ms)
}

fn build_payload_from_lrc_item(track_id: &str, item: &Value, source: &str) -> Option<HumLyricsPayload> {
    let synced_raw = item.get("syncedLyrics").and_then(Value::as_str).unwrap_or("").trim();
    let plain_raw = item.get("plainLyrics").and_then(Value::as_str).unwrap_or("").trim();
    if synced_raw.is_empty() && plain_raw.is_empty() {
        return None;
    }
    let lines = if !synced_raw.is_empty() {
        parse_lrc(synced_raw)
    } else {
        Vec::new()
    };
    let synced = !lines.is_empty();
    let track_name = item
        .get("trackName")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let artist_name = item
        .get("artistName")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Some(HumLyricsPayload {
        track_id: track_id.to_string(),
        track_name,
        artist_name,
        synced,
        lines,
        plain_lyrics: if plain_raw.is_empty() {
            synced_raw.to_string()
        } else {
            plain_raw.to_string()
        },
        source: source.to_string(),
    })
}

enum LrclibFetch {
    Found(Value),
    NotFound,
    TransientError,
}

async fn get_lrclib_json(clients: &[(String, Client, Option<String>)], url: &str) -> LrclibFetch {
    let has_non_tor = clients.iter().any(|(lbl, _, _)| !lbl.eq_ignore_ascii_case("Tor"));
    let mut had_net_err = false;
    for (lbl, client, _) in clients {
        if has_non_tor && lbl.eq_ignore_ascii_case("Tor") {
            continue;
        }
        let Ok(resp) = client
            .get(url)
            .header("User-Agent", "AsrX-Hum/1.5.93 (https://github.com)")
            .timeout(Duration::from_secs(4))
            .send()
            .await
        else {
            had_net_err = true;
            continue;
        };
        if resp.status().as_u16() == 404 {
            return LrclibFetch::NotFound;
        }
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<Value>().await {
                return LrclibFetch::Found(val);
            }
        } else {
            had_net_err = true;
        }
    }
    if had_net_err {
        LrclibFetch::TransientError
    } else {
        LrclibFetch::NotFound
    }
}

pub async fn fetch_hum_lyrics(
    userdata_dir: &Path,
    process_mgr: &ProcessManager,
    fallback_http: &Client,
    track_id: &str,
    artist: &str,
    title: &str,
    album: &str,
    duration_sec: u64,
    force_refresh: bool,
) -> Result<HumLyricsPayload, String> {
    let cache_path = lyrics_cache_path(userdata_dir, artist, title);
    if !force_refresh {
        if let Ok(meta) = fs::metadata(&cache_path) {
            let fresh = meta
                .modified()
                .ok()
                .and_then(|t| SystemTime::now().duration_since(t).ok())
                .map(|d| d.as_secs() < LRCLIB_TTL_SECS)
                .unwrap_or(false);
            if fresh {
                if let Ok(raw) = fs::read_to_string(&cache_path) {
                    if let Ok(mut cached) = serde_json::from_str::<HumLyricsPayload>(&raw) {
                        cached.track_id = track_id.to_string();
                        return Ok(cached);
                    }
                }
            }
        }
    }

    let (clients, _) = resolve_hum_clients(userdata_dir, process_mgr, fallback_http);
    let clean_title = title.split(" (").next().unwrap_or(title).trim();
    let clean_artist = artist.split(',').next().unwrap_or(artist).trim();

    let mut get_url = format!(
        "https://lrclib.net/api/get?artist_name={}&track_name={}",
        percent_encode_basic(clean_artist),
        percent_encode_basic(clean_title)
    );
    if !album.trim().is_empty() {
        get_url.push_str("&album_name=");
        get_url.push_str(&percent_encode_basic(album.trim()));
    }
    if duration_sec > 10 {
        get_url.push_str(&format!("&duration={duration_sec}"));
    }

    let mut had_transient = false;
    match get_lrclib_json(&clients, &get_url).await {
        LrclibFetch::Found(val) => {
            if let Some(payload) = build_payload_from_lrc_item(track_id, &val, "LRCLIB") {
                if let Ok(ser) = serde_json::to_string(&payload) {
                    let _ = fs::write(&cache_path, ser);
                }
                return Ok(payload);
            }
        }
        LrclibFetch::TransientError => had_transient = true,
        LrclibFetch::NotFound => {}
    }

    let search_q = format!("{clean_artist} {clean_title}");
    let search_url = format!(
        "https://lrclib.net/api/search?q={}",
        percent_encode_basic(search_q.trim())
    );
    match get_lrclib_json(&clients, &search_url).await {
        LrclibFetch::Found(Value::Array(items)) => {
            for item in &items {
                if item
                    .get("syncedLyrics")
                    .and_then(Value::as_str)
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
                {
                    if let Some(payload) = build_payload_from_lrc_item(track_id, item, "LRCLIB Search") {
                        if let Ok(ser) = serde_json::to_string(&payload) {
                            let _ = fs::write(&cache_path, ser);
                        }
                        return Ok(payload);
                    }
                }
            }
            for item in &items {
                if let Some(payload) = build_payload_from_lrc_item(track_id, item, "LRCLIB Search") {
                    if let Ok(ser) = serde_json::to_string(&payload) {
                        let _ = fs::write(&cache_path, ser);
                    }
                    return Ok(payload);
                }
            }
        }
        LrclibFetch::TransientError => had_transient = true,
        _ => {}
    }

    let not_found = HumLyricsPayload {
        track_id: track_id.to_string(),
        track_name: title.to_string(),
        artist_name: artist.to_string(),
        synced: false,
        lines: Vec::new(),
        plain_lyrics: String::new(),
        source: if had_transient { "Ошибка сети".to_string() } else { "Не найдено".to_string() },
    };
    // Do NOT poison the 30-day cache on transient network failures.
    if !had_transient {
        if let Ok(ser) = serde_json::to_string(&not_found) {
            let _ = fs::write(&cache_path, ser);
        }
    }
    Ok(not_found)
}
