//! Hum YouTube Music JSON & metadata parser + shared DTO models.
//! Extracted from `hum_ytm.rs` to keep every Rust source file strictly <= 500 lines.

use std::collections::HashSet;

use serde_json::{json, Value};

pub use crate::backend::hum_types::*;
use crate::backend::music_resolve::format_dur_mmss;

pub(crate) fn remix_context() -> Value {
    json!({
        "client": {
            "clientName": "WEB_REMIX",
            "clientVersion": "1.20250317.01.00",
            "hl": "ru",
            "gl": "RU"
        }
    })
}

pub(crate) fn parse_duration_sec(text: &str) -> u64 {
    let parts: Vec<u64> = text
        .trim()
        .split(':')
        .filter_map(|p| p.trim().parse::<u64>().ok())
        .collect();
    match parts.as_slice() {
        [m, s] => m * 60 + s,
        [h, m, s] => h * 3600 + m * 60 + s,
        _ => 0,
    }
}

pub(crate) fn best_thumb(v: &Value) -> String {
    let candidates = [
        v.get("thumbnail")
            .and_then(|t| t.get("musicThumbnailRenderer"))
            .and_then(|m| m.get("thumbnail"))
            .and_then(|t| t.get("thumbnails")),
        v.get("thumbnailRenderer")
            .and_then(|t| t.get("musicThumbnailRenderer"))
            .and_then(|m| m.get("thumbnail"))
            .and_then(|t| t.get("thumbnails")),
        v.get("thumbnailRenderer")
            .and_then(|t| t.get("croppedSquareThumbnailRenderer"))
            .and_then(|m| m.get("thumbnail"))
            .and_then(|t| t.get("thumbnails")),
        v.get("thumbnail").and_then(|t| t.get("thumbnails")),
    ];
    for arr_opt in candidates {
        if let Some(items) = arr_opt.and_then(Value::as_array) {
            if let Some(raw) = items
                .iter()
                .max_by_key(|x| x.get("width").and_then(Value::as_u64).unwrap_or(0))
                .or_else(|| items.last())
                .and_then(|x| x.get("url"))
                .and_then(Value::as_str)
            {
                return upgrade_thumb_url(raw);
            }
        }
    }
    String::new()
}

fn upgrade_thumb_url(url: &str) -> String {
    if let Some(idx) = url.find("=w") {
        if url.contains("lh3.googleusercontent.com") {
            return format!("{}=w544-h544-l90-rj", &url[..idx]);
        }
    }
    url.to_string()
}

pub(crate) fn runs_text(v: &Value) -> String {
    v.get("runs")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|r| r.get("text").and_then(Value::as_str))
                .collect::<String>()
        })
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn flex_col_runs(item: &Value, idx: usize) -> Option<&Value> {
    item.get("flexColumns")?
        .as_array()?
        .get(idx)?
        .get("musicResponsiveListItemFlexColumnRenderer")?
        .get("text")
}

fn extract_nav_endpoint(run: &Value) -> (Option<String>, Option<String>) {
    let nav = run.get("navigationEndpoint");
    let browse = nav
        .and_then(|n| n.get("browseEndpoint"))
        .and_then(|b| b.get("browseId"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let video = nav
        .and_then(|n| n.get("watchEndpoint"))
        .and_then(|w| w.get("videoId"))
        .and_then(Value::as_str)
        .map(str::to_string);
    (browse, video)
}

fn is_noise_separator(txt: &str) -> bool {
    matches!(
        txt.to_lowercase().as_str(),
        "•" | "·" | "," | "&" | "и" | "/" | "+" | "-" | "—" | "|" | "x" | "×" | "feat." | "feat" | "ft." | "ft" | "with"
    )
}

fn is_type_label(txt: &str) -> bool {
    matches!(
        txt.to_lowercase().as_str(),
        "песня" | "song" | "видео" | "video" | "трек" | "track" | "сингл" | "single" | "альбом" | "album" | "ep" | "плейлист" | "playlist"
    )
}

fn is_views_or_plays(txt: &str) -> bool {
    let low = txt.to_lowercase();
    low.contains("просмотр")
        || low.contains("прослушив")
        || low.contains("подписчик")
        || low.contains("слушател")
        || low.ends_with("views")
        || low.ends_with("view")
        || low.ends_with("plays")
        || low.ends_with("subscribers")
        || low.starts_with("выпущ")
}

fn parse_responsive_track(item: &Value, liked_ids: &HashSet<String>) -> Option<HumTrack> {
    let mut video_id = item
        .get("playlistItemData")
        .and_then(|p| p.get("videoId"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let col0 = flex_col_runs(item, 0)?;
    let title = runs_text(col0);
    if title.is_empty() {
        return None;
    }
    if video_id.is_none() {
        if let Some(first_run) = col0.get("runs").and_then(Value::as_array).and_then(|a| a.first()) {
            let (_, vid) = extract_nav_endpoint(first_run);
            video_id = vid;
        }
    }
    if video_id.is_none() {
        video_id = item
            .get("overlay")
            .and_then(|o| o.get("musicItemThumbnailOverlayRenderer"))
            .and_then(|r| r.get("content"))
            .and_then(|c| c.get("musicPlayButtonRenderer"))
            .and_then(|p| p.get("playNavigationEndpoint"))
            .and_then(|n| n.get("watchEndpoint"))
            .and_then(|w| w.get("videoId"))
            .and_then(Value::as_str)
            .map(str::to_string);
    }
    let vid = video_id.filter(|v| !v.is_empty())?;

    let mut artists_parts: Vec<String> = Vec::new();
    let mut artist_id: Option<String> = None;
    let mut album = String::new();
    let mut album_id: Option<String> = None;
    let mut duration_sec = 0u64;

    if let Some(col1) = flex_col_runs(item, 1) {
        if let Some(runs) = col1.get("runs").and_then(Value::as_array) {
            let mut after_artist_bullet = false;
            for r in runs {
                let txt = r.get("text").and_then(Value::as_str).unwrap_or("").trim();
                if txt.is_empty() {
                    continue;
                }
                if txt == "•" || txt == "·" {
                    if !artists_parts.is_empty() {
                        after_artist_bullet = true;
                    }
                    continue;
                }
                if is_noise_separator(txt) || is_type_label(txt) {
                    continue;
                }
                let (bid, _) = extract_nav_endpoint(r);
                if let Some(b) = bid {
                    if b.starts_with("UC") {
                        if !artists_parts.iter().any(|a| a == txt) {
                            artists_parts.push(txt.to_string());
                        }
                        if artist_id.is_none() {
                            artist_id = Some(b);
                        }
                        continue;
                    }
                    if b.starts_with("MPREb") || b.starts_with("OLAK") {
                        album = txt.to_string();
                        album_id = Some(b);
                        after_artist_bullet = true;
                        continue;
                    }
                }
                if txt.contains(':') && parse_duration_sec(txt) > 0 {
                    duration_sec = parse_duration_sec(txt);
                } else if is_views_or_plays(txt) {
                    after_artist_bullet = true;
                } else if !after_artist_bullet {
                    if !artists_parts.iter().any(|a| a == txt) {
                        artists_parts.push(txt.to_string());
                    }
                } else if album.is_empty() {
                    album = txt.to_string();
                }
            }
        }
    }

    if duration_sec == 0 {
        for col_idx in 2..=3 {
            if let Some(col_txt) = flex_col_runs(item, col_idx).map(runs_text) {
                let d = parse_duration_sec(&col_txt);
                if d > 0 {
                    duration_sec = d;
                    break;
                }
            }
        }
    }
    if duration_sec == 0 {
        if let Some(fixed_arr) = item.get("fixedColumns").and_then(Value::as_array) {
            for fixed in fixed_arr {
                let txt = fixed
                    .get("musicResponsiveListItemFixedColumnRenderer")
                    .and_then(|f| f.get("text"))
                    .map(runs_text)
                    .unwrap_or_default();
                let d = parse_duration_sec(&txt);
                if d > 0 {
                    duration_sec = d;
                    break;
                }
            }
        }
    }

    let artist = if artists_parts.is_empty() {
        "Исполнитель".to_string()
    } else {
        artists_parts.join(", ")
    };
    let cover_url = {
        let c = best_thumb(item);
        if c.is_empty() {
            format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg")
        } else {
            c
        }
    };
    let liked = liked_ids.contains(&vid);
    Some(HumTrack {
        video_id: vid,
        title,
        artist,
        artist_id,
        album,
        album_id,
        duration: if duration_sec > 0 { format_dur_mmss(duration_sec) } else { "—".to_string() },
        duration_sec,
        cover_url,
        source: "YouTube Music".to_string(),
        playlist_id: None,
        liked,
    })
}

pub(crate) fn collect_renderers<'a>(val: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match val {
        Value::Object(map) => {
            if let Some(v) = map.get(key) {
                out.push(v);
            }
            for child in map.values() {
                collect_renderers(child, key, out);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                collect_renderers(child, key, out);
            }
        }
        _ => {}
    }
}

pub(crate) fn parse_search_payload(
    val: &Value,
    query: &str,
    filter: &str,
    proxy_used: String,
    liked_ids: &HashSet<String>,
) -> HumSearchResult {
    let mut tracks = Vec::new();
    let mut albums = Vec::new();
    let mut artists = Vec::new();
    let mut playlists = Vec::new();
    let mut seen_vids = HashSet::new();
    let mut seen_bids = HashSet::new();

    let mut items = Vec::new();
    collect_renderers(val, "musicResponsiveListItemRenderer", &mut items);

    for item in items {
        let browse_id = item
            .get("navigationEndpoint")
            .and_then(|n| n.get("browseEndpoint"))
            .and_then(|b| b.get("browseId"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let col0 = flex_col_runs(item, 0).map(runs_text).unwrap_or_default();
        let col1 = flex_col_runs(item, 1).map(runs_text).unwrap_or_default();
        let cover = best_thumb(item);

        if filter == "albums" || browse_id.starts_with("MPREb") || browse_id.starts_with("OLAK") {
            if !browse_id.is_empty() && !col0.is_empty() && seen_bids.insert(browse_id.clone()) {
                albums.push(HumAlbum {
                    browse_id,
                    title: col0,
                    artist: col1,
                    year: String::new(),
                    cover_url: cover,
                });
                continue;
            }
        }
        if filter == "artists" || (browse_id.starts_with("UC") && !col0.is_empty()) {
            if !browse_id.is_empty() && seen_bids.insert(browse_id.clone()) {
                artists.push(HumArtist {
                    browse_id,
                    name: col0,
                    subscribers: col1,
                    cover_url: cover,
                });
                continue;
            }
        }
        if filter == "playlists" || browse_id.starts_with("VL") {
            if !browse_id.is_empty() && !col0.is_empty() && seen_bids.insert(browse_id.clone()) {
                playlists.push(HumPlaylist {
                    browse_id,
                    title: col0,
                    author: col1,
                    item_count: String::new(),
                    cover_url: cover,
                });
                continue;
            }
        }
        if let Some(t) = parse_responsive_track(item, liked_ids) {
            if seen_vids.insert(t.video_id.clone()) {
                tracks.push(t);
            }
        }
    }

    let mut two_row = Vec::new();
    collect_renderers(val, "musicTwoRowItemRenderer", &mut two_row);
    for card in two_row {
        let bid = card
            .get("navigationEndpoint")
            .and_then(|n| n.get("browseEndpoint"))
            .and_then(|b| b.get("browseId"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let vid = card
            .get("navigationEndpoint")
            .and_then(|n| n.get("watchEndpoint"))
            .and_then(|w| w.get("videoId"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let title = card.get("title").map(runs_text).unwrap_or_default();
        let sub = card.get("subtitle").map(runs_text).unwrap_or_default();
        let cover = best_thumb(card);
        if !vid.is_empty() && !title.is_empty() && seen_vids.insert(vid.clone()) {
            let liked = liked_ids.contains(&vid);
            tracks.push(HumTrack::minimal(
                vid.clone(),
                title,
                sub,
                String::new(),
                0,
                if cover.is_empty() { format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg") } else { cover },
                "YouTube Music".to_string(),
                liked,
            ));
        } else if (bid.starts_with("MPREb") || bid.starts_with("OLAK")) && seen_bids.insert(bid.clone()) {
            albums.push(HumAlbum {
                browse_id: bid,
                title,
                artist: sub,
                year: String::new(),
                cover_url: cover,
            });
        } else if (bid.starts_with("VL") || bid.starts_with("PL")) && seen_bids.insert(bid.clone()) {
            playlists.push(HumPlaylist {
                browse_id: if bid.starts_with("PL") { format!("VL{bid}") } else { bid },
                title,
                author: sub,
                item_count: String::new(),
                cover_url: cover,
            });
        }
    }

    HumSearchResult {
        query: query.to_string(),
        filter: filter.to_string(),
        proxy_used,
        tracks,
        albums,
        artists,
        playlists,
    }
}
