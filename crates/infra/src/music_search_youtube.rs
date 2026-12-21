use reqwest::Client;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;
use torrserver_core::{parse_track_metadata, percent_encode_basic, MusicTrack};

use crate::music_ytdlp::ytdlp_resolve_audio_url;

fn yt_http(proxy_url: Option<&str>) -> Client {
    if let Some(p) = proxy_url.filter(|s| !s.trim().is_empty()) {
        if let Ok(pr) = reqwest::Proxy::all(p) {
            if let Ok(c) = Client::builder()
                .proxy(pr)
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(8))
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36")
                .build()
            {
                return c;
            }
        }
    }
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(8))
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36")
                .build()
                .unwrap_or_else(|_| Client::new())
        })
        .clone()
}

const PIPED_INSTANCES: &[&str] = &[
    "https://api.piped.private.coffee",
    "https://pipedapi.adminforge.de",
    "https://pipedapi.kavin.rocks",
    "https://pipedapi.ducks.party",
];

const INVIDIOUS_INSTANCES: &[&str] = &[
    "https://inv.nadeko.net",
    "https://yewtu.be",
    "https://invidious.fdn.fr",
    "https://invidious.nerdvpn.de",
];

/// Keyless YouTube Music search via InnerTube `WEB_REMIX` (zero API key, zero login) + Piped fallback.
pub async fn search_youtube_music_keyless(
    query: &str,
    limit: usize,
    proxy_url: Option<&str>,
) -> Result<Vec<MusicTrack>, String> {
    let clean = query.trim();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let client = yt_http(proxy_url);
    let ytm_err = match search_innertube_web_remix(&client, clean, limit).await {
        Ok(list) if !list.is_empty() => return Ok(list),
        Ok(_) => None,
        Err(e) => Some(e),
    };
    let piped = search_piped_music(&client, clean, limit).await;
    if !piped.is_empty() {
        return Ok(piped);
    }
    match ytm_err {
        Some(e) => Err(e),
        None => Ok(Vec::new()),
    }
}

async fn search_innertube_web_remix(
    client: &Client,
    query: &str,
    limit: usize,
) -> Result<Vec<MusicTrack>, String> {
    let body = json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20250317.01.00",
                "hl": "ru",
                "gl": "RU"
            }
        },
        "query": query,
        "params": "EgWKAQIIAWoMEAMQBBAJEAoQBRAV"
    });
    let resp = client
        .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header("Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .header("X-YouTube-Client-Name", "67")
        .header("X-YouTube-Client-Version", "1.20250317.01.00")
        .json(&body)
        .send()
        .await
        .map_err(|e| if e.is_timeout() { "таймаут".to_string() } else { "нет связи".to_string() })?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    let val = resp.json::<Value>().await.map_err(|_| "ошибка ответа JSON".to_string())?;
    let mut out = Vec::new();
    collect_ytm_items(&val, &mut out, limit);
    Ok(out)
}

fn collect_ytm_items(node: &Value, out: &mut Vec<MusicTrack>, limit: usize) {
    if out.len() >= limit {
        return;
    }
    match node {
        Value::Object(map) => {
            if let Some(renderer) = map.get("musicResponsiveListItemRenderer") {
                if let Some(track) = parse_ytm_renderer(renderer) {
                    if !out.iter().any(|t| t.id == track.id) {
                        out.push(track);
                    }
                }
            }
            for v in map.values() {
                if out.len() >= limit {
                    break;
                }
                collect_ytm_items(v, out, limit);
            }
        }
        Value::Array(arr) => {
            for v in arr {
                if out.len() >= limit {
                    break;
                }
                collect_ytm_items(v, out, limit);
            }
        }
        _ => {}
    }
}

fn parse_ytm_renderer(r: &Value) -> Option<MusicTrack> {
    let video_id = r
        .pointer("/playlistItemData/videoId")
        .or_else(|| r.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId"))
        .and_then(Value::as_str)?
        .trim();
    if video_id.is_empty() {
        return None;
    }
    let cols = r.get("flexColumns")?.as_array()?;
    let title = extract_runs_text(
        cols.first()?
            .pointer("/musicResponsiveListItemFlexColumnRenderer/text")?,
    )?;
    let meta_text = cols
        .get(1)
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
        .and_then(extract_runs_text)
        .unwrap_or_default();
    let mut artist = String::new();
    let mut album = String::new();
    let mut duration_ms = 0u64;
    for part in meta_text.split('•').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if let Some(ms) = parse_mmss_ms(part) {
            duration_ms = ms;
        } else if artist.is_empty() && !matches!(part.to_ascii_lowercase().as_str(), "song" | "песня" | "трек") {
            artist = part.to_string();
        } else if album.is_empty() && !artist.is_empty() && !part.ends_with("plays") && !part.ends_with("прослушиваний") {
            album = part.to_string();
        }
    }
    if artist.is_empty() {
        let (pa, pt, _) = parse_track_metadata(&title, "");
        if pa != "Неизвестный исполнитель" && !pt.is_empty() {
            artist = pa;
        } else {
            artist = "YouTube Music".to_string();
        }
    }
    let thumb = r
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(Value::as_array)
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .filter(|u| u.starts_with("http"))
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg"));

    Some(MusicTrack {
        id: format!("ytm:{video_id}"),
        title,
        artist,
        album,
        genre: "Поток".to_string(),
        file_name: format!("{video_id}.m4a"),
        cover_url: thumb,
        duration_ms,
        audio_format: "M4A".to_string(),
        bitrate_kbps: 128,
        sample_rate_hz: 44_100,
        reason_label: "YouTube Music".to_string(),
        stream_url: format!("ytm://{video_id}"),
        source_provider: "YouTube Music".to_string(),
        ..Default::default()
    })
}

fn extract_runs_text(val: &Value) -> Option<String> {
    let runs = val.get("runs")?.as_array()?;
    let joined: String = runs
        .iter()
        .filter_map(|r| r.get("text").and_then(Value::as_str))
        .collect();
    let trimmed = joined.trim().to_string();
    if trimmed.is_empty() { None } else { Some(trimmed) }
}

fn parse_mmss_ms(raw: &str) -> Option<u64> {
    let mut parts = raw.trim().split(':');
    let a = parts.next()?.parse::<u64>().ok()?;
    let b = parts.next()?.parse::<u64>().ok()?;
    if let Some(c) = parts.next() {
        let s = c.parse::<u64>().ok()?;
        Some((a * 3600 + b * 60 + s) * 1000)
    } else {
        Some((a * 60 + b) * 1000)
    }
}

async fn search_piped_music(client: &Client, query: &str, limit: usize) -> Vec<MusicTrack> {
    let q = percent_encode_basic(query);
    for base in PIPED_INSTANCES {
        let url = format!("{base}/search?q={q}&filter=music_songs");
        let Ok(resp) = client.get(&url).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(val) = resp.json::<Value>().await else {
            continue;
        };
        let Some(items) = val.get("items").and_then(Value::as_array) else {
            continue;
        };
        let mut out = Vec::new();
        for item in items.iter().take(limit) {
            let vid = item
                .get("url")
                .and_then(Value::as_str)
                .and_then(|u| u.split("v=").nth(1))
                .unwrap_or("")
                .trim();
            let title = item.get("title").and_then(Value::as_str).unwrap_or("").trim();
            if vid.is_empty() || title.is_empty() {
                continue;
            }
            let artist = item
                .get("uploaderName")
                .and_then(Value::as_str)
                .unwrap_or("YouTube Music")
                .trim()
                .to_string();
            let dur_secs = item.get("duration").and_then(Value::as_u64).unwrap_or(0);
            if dur_secs > 15 * 60 {
                continue;
            }
            let thumb = item
                .get("thumbnail")
                .and_then(Value::as_str)
                .filter(|u| u.starts_with("http"))
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg"));
            out.push(MusicTrack {
                id: format!("ytm:{vid}"),
                title: title.to_string(),
                artist,
                genre: "Поток".to_string(),
                file_name: format!("{vid}.m4a"),
                cover_url: thumb,
                duration_ms: dur_secs * 1000,
                audio_format: "M4A".to_string(),
                bitrate_kbps: 128,
                sample_rate_hz: 44_100,
                reason_label: "YouTube Music".to_string(),
                stream_url: format!("ytm://{vid}"),
                source_provider: "YouTube Music".to_string(),
                ..Default::default()
            });
        }
        if !out.is_empty() {
            return out;
        }
    }
    Vec::new()
}

/// Resolves a YouTube/YouTube Music `video_id` into a direct playable HTTPS audio stream URL + extension (`M4A`/`OPUS`).
pub async fn resolve_youtube_audio_stream(
    video_id: &str,
    ytdlp_path: Option<&Path>,
    proxy_url: Option<&str>,
) -> Option<(String, String)> {
    let vid = video_id.trim().trim_start_matches("ytm://").trim_start_matches("ytm:");
    if vid.is_empty() {
        return None;
    }
    if let Some(bin) = ytdlp_path {
        let page = format!("https://music.youtube.com/watch?v={vid}");
        if let Some(res) = ytdlp_resolve_audio_url(bin, &page, proxy_url).await {
            return Some(res);
        }
    }

    let client = yt_http(proxy_url);
    // Try keyless InnerTube clients ordered by current reliability for direct unencrypted audio URLs.
    let clients = [
        (
            "ANDROID_VR",
            "1.61.48",
            "28",
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            "com.google.android.apps.youtube.vr.oculus/1.61.48 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
        ),
        (
            "ANDROID_MUSIC",
            "8.10.52",
            "21",
            "https://music.youtube.com/youtubei/v1/player?prettyPrint=false",
            "com.google.android.apps.youtube.music/8.10.52 (Linux; U; Android 14) gzip",
        ),
        (
            "IOS",
            "20.10.4",
            "5",
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
        ),
        (
            "VISIONOS",
            "0.1",
            "101",
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
        ),
    ];
    for (name, ver, cid, endpoint, ua) in clients {
        let body = json!({
            "context": {
                "client": {
                    "clientName": name,
                    "clientVersion": ver,
                    "hl": "ru",
                    "gl": "RU",
                    "androidSdkVersion": 34
                }
            },
            "videoId": vid,
            "contentCheckOk": true,
            "racyCheckOk": true
        });
        if let Ok(resp) = client
            .post(endpoint)
            .header("User-Agent", ua)
            .header("X-YouTube-Client-Name", cid)
            .header("X-YouTube-Client-Version", ver)
            .header("Origin", "https://www.youtube.com")
            .header("Referer", "https://www.youtube.com/")
            .json(&body)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    if let Some(found) = pick_innertube_audio_format(&val) {
                        return Some(found);
                    }
                }
            }
        }
    }

    // Fallback to public Piped & Invidious stream endpoints
    for base in PIPED_INSTANCES {
        if let Ok(resp) = client.get(format!("{base}/streams/{vid}")).send().await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    if let Some(arr) = val.get("audioStreams").and_then(Value::as_array) {
                        if let Some(best) = pick_piped_audio(arr) {
                            return Some(best);
                        }
                    }
                }
            }
        }
    }
    for base in INVIDIOUS_INSTANCES {
        if let Ok(resp) = client.get(format!("{base}/api/v1/videos/{vid}")).send().await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    if let Some(arr) = val.get("adaptiveFormats").and_then(Value::as_array) {
                        if let Some(best) = pick_invidious_audio(arr) {
                            return Some(best);
                        }
                    }
                }
            }
        }
    }
    None
}

fn pick_innertube_audio_format(val: &Value) -> Option<(String, String)> {
    let arr = val.pointer("/streamingData/adaptiveFormats")?.as_array()?;
    let mut best_m4a: Option<(u64, String)> = None;
    let mut best_other: Option<(u64, String, String)> = None;
    for f in arr {
        let mime = f.get("mimeType").and_then(Value::as_str).unwrap_or("");
        if !mime.starts_with("audio/") {
            continue;
        }
        let Some(url) = f.get("url").and_then(Value::as_str) else {
            continue;
        };
        if !url.starts_with("http") {
            continue;
        }
        let bitrate = f.get("bitrate").and_then(Value::as_u64).unwrap_or(0);
        if mime.contains("mp4") {
            if best_m4a.as_ref().map(|(b, _)| bitrate > *b).unwrap_or(true) {
                best_m4a = Some((bitrate, url.to_string()));
            }
        } else {
            let ext = if mime.contains("webm") || mime.contains("opus") { "OGG" } else { "M4A" };
            if best_other.as_ref().map(|(b, _, _)| bitrate > *b).unwrap_or(true) {
                best_other = Some((bitrate, url.to_string(), ext.to_string()));
            }
        }
    }
    if let Some((_, u)) = best_m4a {
        Some((u, "M4A".to_string()))
    } else {
        best_other.map(|(_, u, ext)| (u, ext))
    }
}

fn pick_piped_audio(arr: &[Value]) -> Option<(String, String)> {
    let mut best_m4a: Option<(u64, String)> = None;
    for s in arr {
        let url = s.get("url").and_then(Value::as_str).unwrap_or("");
        let mime = s.get("mimeType").and_then(Value::as_str).unwrap_or("");
        let bitrate = s.get("bitrate").and_then(Value::as_u64).unwrap_or(0);
        if url.starts_with("http") && mime.contains("mp4") {
            if best_m4a.as_ref().map(|(b, _)| bitrate > *b).unwrap_or(true) {
                best_m4a = Some((bitrate, url.to_string()));
            }
        }
    }
    best_m4a.map(|(_, u)| (u, "M4A".to_string()))
}

fn pick_invidious_audio(arr: &[Value]) -> Option<(String, String)> {
    let mut best_m4a: Option<(u64, String)> = None;
    for f in arr {
        let mime = f.get("type").and_then(Value::as_str).unwrap_or("");
        let url = f.get("url").and_then(Value::as_str).unwrap_or("");
        let bitrate = f
            .get("bitrate")
            .and_then(|b| b.as_str().and_then(|s| s.parse::<u64>().ok()).or_else(|| b.as_u64()))
            .unwrap_or(0);
        if url.starts_with("http") && mime.starts_with("audio/mp4") {
            if best_m4a.as_ref().map(|(b, _)| bitrate > *b).unwrap_or(true) {
                best_m4a = Some((bitrate, url.to_string()));
            }
        }
    }
    best_m4a.map(|(_, u)| (u, "M4A".to_string()))
}
