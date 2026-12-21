use reqwest::Client;
use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::task::JoinSet;
use torrserver_core::{percent_encode_basic, MusicTrack};

pub(crate) fn yt_http(proxy_url: Option<&str>) -> Client {
    if let Some(p) = proxy_url.filter(|s| !s.trim().is_empty()) {
        if let Ok(pr) = reqwest::Proxy::all(p) {
            if let Ok(c) = Client::builder()
                .proxy(pr)
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(7))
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
                .timeout(Duration::from_secs(7))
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

fn extract_yt_vid_from_url(raw: &str) -> &str {
    raw.split("v=")
        .nth(1)
        .and_then(|s| s.split(['&', '#']).next())
        .unwrap_or("")
        .trim()
}

/// Races top Piped and Invidious public instances concurrently to avoid 32s sequential hangs.
pub(crate) async fn search_piped_and_invidious_music(
    client: &Client,
    query: &str,
    limit: usize,
) -> Vec<MusicTrack> {
    let q = percent_encode_basic(query);
    let mut set: JoinSet<Vec<MusicTrack>> = JoinSet::new();

    for &base in PIPED_INSTANCES {
        let cl = client.clone();
        let q_owned = q.clone();
        set.spawn(async move {
            let url = format!("{base}/search?q={q_owned}&filter=music_songs");
            let Ok(resp) = cl.get(&url).send().await else {
                return Vec::new();
            };
            if !resp.status().is_success() {
                return Vec::new();
            }
            let Ok(val) = resp.json::<Value>().await else {
                return Vec::new();
            };
            let Some(items) = val.get("items").and_then(Value::as_array) else {
                return Vec::new();
            };
            parse_piped_search_items(items, limit)
        });
    }

    for &base in INVIDIOUS_INSTANCES.iter().take(3) {
        let cl = client.clone();
        let q_owned = q.clone();
        set.spawn(async move {
            let url = format!("{base}/api/v1/search?q={q_owned}&type=video");
            let Ok(resp) = cl.get(&url).send().await else {
                return Vec::new();
            };
            if !resp.status().is_success() {
                return Vec::new();
            }
            let Ok(val) = resp.json::<Value>().await else {
                return Vec::new();
            };
            let Some(items) = val.as_array() else {
                return Vec::new();
            };
            parse_invidious_search_items(items, limit)
        });
    }

    let deadline = tokio::time::sleep(Duration::from_secs(6));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline => break,
            joined = set.join_next() => {
                match joined {
                    Some(Ok(list)) if !list.is_empty() => {
                        set.abort_all();
                        return list;
                    }
                    Some(_) => {}
                    None => break,
                }
            }
        }
    }
    set.abort_all();
    Vec::new()
}

fn parse_piped_search_items(items: &[Value], limit: usize) -> Vec<MusicTrack> {
    let mut out = Vec::new();
    for item in items.iter().take(limit) {
        let vid = item
            .get("url")
            .and_then(Value::as_str)
            .map(extract_yt_vid_from_url)
            .unwrap_or("");
        let title = item.get("title").and_then(Value::as_str).unwrap_or("").trim();
        if vid.is_empty() || title.is_empty() {
            continue;
        }
        let dur_secs = item.get("duration").and_then(Value::as_u64).unwrap_or(0);
        if dur_secs > 15 * 60 {
            continue;
        }
        let artist = item
            .get("uploaderName")
            .and_then(Value::as_str)
            .unwrap_or("YouTube Music")
            .trim()
            .to_string();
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
    out
}

fn parse_invidious_search_items(items: &[Value], limit: usize) -> Vec<MusicTrack> {
    let mut out = Vec::new();
    for item in items.iter().take(limit) {
        let vid = item.get("videoId").and_then(Value::as_str).unwrap_or("").trim();
        let title = item.get("title").and_then(Value::as_str).unwrap_or("").trim();
        if vid.is_empty() || title.is_empty() {
            continue;
        }
        let dur_secs = item.get("lengthSeconds").and_then(Value::as_u64).unwrap_or(0);
        if dur_secs == 0 || dur_secs > 15 * 60 {
            continue;
        }
        let artist = item
            .get("author")
            .and_then(Value::as_str)
            .unwrap_or("YouTube")
            .trim()
            .to_string();
        out.push(MusicTrack {
            id: format!("ytm:{vid}"),
            title: title.to_string(),
            artist,
            genre: "Поток".to_string(),
            file_name: format!("{vid}.m4a"),
            cover_url: format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg"),
            duration_ms: dur_secs * 1000,
            audio_format: "M4A".to_string(),
            bitrate_kbps: 128,
            sample_rate_hz: 44_100,
            reason_label: "YouTube / Invidious".to_string(),
            stream_url: format!("ytm://{vid}"),
            source_provider: "YouTube Music".to_string(),
            ..Default::default()
        });
    }
    out
}

/// Resolves direct audio stream URL via concurrent Piped & Invidious instances (supports MP4 + WebM/Opus).
pub(crate) async fn resolve_via_piped_and_invidious(
    client: &Client,
    vid: &str,
) -> Option<(String, String)> {
    let mut set: JoinSet<Option<(String, String)>> = JoinSet::new();
    for &base in PIPED_INSTANCES {
        let cl = client.clone();
        let v = vid.to_string();
        set.spawn(async move {
            let resp = cl.get(format!("{base}/streams/{v}")).send().await.ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let val: Value = resp.json().await.ok()?;
            let arr = val.get("audioStreams")?.as_array()?;
            pick_piped_audio(arr)
        });
    }
    for &base in INVIDIOUS_INSTANCES {
        let cl = client.clone();
        let v = vid.to_string();
        set.spawn(async move {
            let resp = cl.get(format!("{base}/api/v1/videos/{v}")).send().await.ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let val: Value = resp.json().await.ok()?;
            let arr = val.get("adaptiveFormats")?.as_array()?;
            pick_invidious_audio(arr)
        });
    }

    let deadline = tokio::time::sleep(Duration::from_secs(7));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline => break,
            joined = set.join_next() => {
                match joined {
                    Some(Ok(Some(res))) => {
                        set.abort_all();
                        return Some(res);
                    }
                    Some(_) => {}
                    None => break,
                }
            }
        }
    }
    set.abort_all();
    None
}

fn pick_piped_audio(arr: &[Value]) -> Option<(String, String)> {
    let mut best_m4a: Option<(u64, String)> = None;
    let mut best_opus: Option<(u64, String)> = None;
    for s in arr {
        let url = s.get("url").and_then(Value::as_str).unwrap_or("");
        let mime = s.get("mimeType").and_then(Value::as_str).unwrap_or("");
        let bitrate = s.get("bitrate").and_then(Value::as_u64).unwrap_or(0);
        if !url.starts_with("http") {
            continue;
        }
        if mime.contains("mp4") {
            if best_m4a.as_ref().map(|(b, _)| bitrate > *b).unwrap_or(true) {
                best_m4a = Some((bitrate, url.to_string()));
            }
        } else if mime.contains("webm") || mime.contains("opus") || mime.starts_with("audio/") {
            if best_opus.as_ref().map(|(b, _)| bitrate > *b).unwrap_or(true) {
                best_opus = Some((bitrate, url.to_string()));
            }
        }
    }
    best_m4a
        .map(|(_, u)| (u, "M4A".to_string()))
        .or_else(|| best_opus.map(|(_, u)| (u, "OGG".to_string())))
}

fn pick_invidious_audio(arr: &[Value]) -> Option<(String, String)> {
    let mut best_m4a: Option<(u64, String)> = None;
    let mut best_opus: Option<(u64, String)> = None;
    for f in arr {
        let mime = f.get("type").and_then(Value::as_str).unwrap_or("");
        let url = f.get("url").and_then(Value::as_str).unwrap_or("");
        let bitrate = f
            .get("bitrate")
            .and_then(|b| b.as_str().and_then(|s| s.parse::<u64>().ok()).or_else(|| b.as_u64()))
            .unwrap_or(0);
        if !url.starts_with("http") || !mime.starts_with("audio/") {
            continue;
        }
        if mime.contains("mp4") {
            if best_m4a.as_ref().map(|(b, _)| bitrate > *b).unwrap_or(true) {
                best_m4a = Some((bitrate, url.to_string()));
            }
        } else if mime.contains("webm") || mime.contains("opus") {
            if best_opus.as_ref().map(|(b, _)| bitrate > *b).unwrap_or(true) {
                best_opus = Some((bitrate, url.to_string()));
            }
        }
    }
    best_m4a
        .map(|(_, u)| (u, "M4A".to_string()))
        .or_else(|| best_opus.map(|(_, u)| (u, "OGG".to_string())))
}
