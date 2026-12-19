//! JSON property parsers for `libmpv` tracks, chapters, audio devices, cache state, and stats.

use serde_json::Value;
use torrserver_core::{
    PlayerAudioDevice, PlayerCacheRange, PlayerChapterInfo, PlayerStatsSnapshot, PlayerTrackInfo,
    PlayerTrackKind,
};

pub fn parse_track_list(json: &str) -> Vec<PlayerTrackInfo> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let kind = match item.get("type").and_then(Value::as_str).unwrap_or("") {
            "video" => PlayerTrackKind::Video,
            "audio" => PlayerTrackKind::Audio,
            "sub" => PlayerTrackKind::Sub,
            _ => continue,
        };
        let id = item.get("id").and_then(Value::as_i64).unwrap_or(0);
        if id <= 0 {
            continue;
        }
        let title = item
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let lang = item
            .get("lang")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let codec = item
            .get("codec")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let ch_count = item.get("demux-channel-count").and_then(Value::as_i64);
        let channels = item
            .get("demux-channels")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .or_else(|| ch_count.map(|c| format!("{c}ch")))
            .unwrap_or_default();
        let selected = item
            .get("selected")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let external = item
            .get("external")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        out.push(PlayerTrackInfo {
            id,
            kind,
            title,
            lang,
            codec,
            channels,
            selected,
            external,
        });
    }
    out
}

pub fn parse_chapter_list(json: &str) -> Vec<PlayerChapterInfo> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    items
        .into_iter()
        .enumerate()
        .map(|(idx, item)| {
            let title = item
                .get("title")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("Глава {}", idx + 1));
            let time_secs = item
                .get("time")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                .max(0.0);
            PlayerChapterInfo {
                index: idx as i32,
                title,
                time_secs,
            }
        })
        .collect()
}

pub fn parse_audio_devices(json: &str) -> Vec<PlayerAudioDevice> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|item| {
            let name = item.get("name").and_then(Value::as_str)?.to_string();
            let description = item
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or(&name)
                .to_string();
            Some(PlayerAudioDevice { name, description })
        })
        .collect()
}

pub fn apply_demuxer_cache_json(stats: &mut PlayerStatsSnapshot, json: &str) {
    let Ok(val) = serde_json::from_str::<Value>(json) else {
        return;
    };
    stats.cache_used_bytes = val
        .get("fw-bytes")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    stats.cache_forward_secs = val
        .get("cache-duration")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
        .max(0.0);
    stats.raw_input_rate_bps = val
        .get("raw-input-rate")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    stats.seekable_ranges.clear();
    if let Some(arr) = val.get("seekable-ranges").and_then(Value::as_array) {
        for r in arr.iter().take(16) {
            if let (Some(s), Some(e)) = (
                r.get("start").and_then(Value::as_f64),
                r.get("end").and_then(Value::as_f64),
            ) {
                if e > s {
                    stats.seekable_ranges.push(PlayerCacheRange {
                        start_secs: s.max(0.0),
                        end_secs: e.max(0.0),
                    });
                }
            }
        }
    }
}
