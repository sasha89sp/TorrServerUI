//! Hum YouTube Music JSON & metadata parser + shared DTO models.
//! Extracted from `hum_ytm.rs` to keep every Rust source file strictly <= 500 lines.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::backend::music_resolve::format_dur_mmss;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumTrack {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub album: String,
    pub album_id: Option<String>,
    pub duration: String,
    pub duration_sec: u64,
    pub cover_url: String,
    pub source: String,
    pub playlist_id: Option<String>,
    pub liked: bool,
}

impl HumTrack {
    #[allow(clippy::too_many_arguments)]
    pub fn minimal(
        video_id: String,
        title: String,
        artist: String,
        album: String,
        duration_sec: u64,
        cover_url: String,
        source: String,
        liked: bool,
    ) -> Self {
        Self {
            video_id,
            title,
            artist,
            artist_id: None,
            album,
            album_id: None,
            duration: if duration_sec > 0 { format_dur_mmss(duration_sec) } else { "—".to_string() },
            duration_sec,
            cover_url,
            source,
            playlist_id: None,
            liked,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumAlbum {
    pub browse_id: String,
    pub title: String,
    pub artist: String,
    pub year: String,
    pub cover_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumArtist {
    pub browse_id: String,
    pub name: String,
    pub subscribers: String,
    pub cover_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumPlaylist {
    pub browse_id: String,
    pub title: String,
    pub author: String,
    pub item_count: String,
    pub cover_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumSearchResult {
    pub query: String,
    pub filter: String,
    pub proxy_used: String,
    pub tracks: Vec<HumTrack>,
    pub albums: Vec<HumAlbum>,
    pub artists: Vec<HumArtist>,
    pub playlists: Vec<HumPlaylist>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumBrowseResult {
    pub browse_id: String,
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub cover_url: String,
    pub tracks: Vec<HumTrack>,
    pub albums: Vec<HumAlbum>,
    pub playlists: Vec<HumPlaylist>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumStreamResult {
    pub video_id: String,
    pub url: String,
    pub mime_type: String,
    pub bitrate: u32,
    pub client_used: String,
    pub proxy_used: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumProxyInfo {
    pub mode: String,
    pub label: String,
    pub proxy_url: Option<String>,
}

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
    let arr = v
        .get("thumbnail")
        .and_then(|t| t.get("musicThumbnailRenderer"))
        .and_then(|m| m.get("thumbnail"))
        .and_then(|t| t.get("thumbnails"))
        .or_else(|| v.get("thumbnail").and_then(|t| t.get("thumbnails")))
        .and_then(Value::as_array);
    if let Some(items) = arr {
        if let Some(raw) = items.last().and_then(|x| x.get("url")).and_then(Value::as_str) {
            return upgrade_thumb_url(raw);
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

    let mut artist = String::new();
    let mut artist_id: Option<String> = None;
    let mut album = String::new();
    let mut album_id: Option<String> = None;
    let mut duration_sec = 0u64;

    if let Some(col1) = flex_col_runs(item, 1) {
        if let Some(runs) = col1.get("runs").and_then(Value::as_array) {
            for r in runs {
                let txt = r.get("text").and_then(Value::as_str).unwrap_or("").trim();
                if txt.is_empty() || txt == "•" || txt == "·" || txt == "," || txt == "&" {
                    continue;
                }
                let (bid, _) = extract_nav_endpoint(r);
                if let Some(b) = bid {
                    if b.starts_with("UC") && artist.is_empty() {
                        artist = txt.to_string();
                        artist_id = Some(b);
                        continue;
                    }
                    if b.starts_with("MPREb") || b.starts_with("OLAK") {
                        album = txt.to_string();
                        album_id = Some(b);
                        continue;
                    }
                }
                if txt.contains(':') && parse_duration_sec(txt) > 0 {
                    duration_sec = parse_duration_sec(txt);
                } else if artist.is_empty()
                    && !matches!(txt, "Песня" | "Song" | "Видео" | "Video" | "Трек")
                {
                    artist = txt.to_string();
                } else if album.is_empty() && !txt.ends_with("прослушиваний") && !txt.ends_with("plays") {
                    album = txt.to_string();
                }
            }
        }
    }
    if duration_sec == 0 {
        if let Some(fixed) = item.get("fixedColumns").and_then(Value::as_array).and_then(|a| a.first()) {
            let txt = fixed
                .get("musicResponsiveListItemFixedColumnRenderer")
                .and_then(|f| f.get("text"))
                .map(runs_text)
                .unwrap_or_default();
            duration_sec = parse_duration_sec(&txt);
        }
    }
    if artist.is_empty() {
        artist = "Исполнитель".to_string();
    }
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
