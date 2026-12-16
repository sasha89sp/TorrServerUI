use serde_json::Value;
use std::collections::HashSet;
use torrserver_core::{percent_encode_basic, MusicChartItem, MusicTopPeriod};

use crate::vpn_proxy::build_search_http_client;

/// Fetches similar artists for a list of liked artists via keyless public APIs:
/// Deezer Related Artists -> Apple iTunes Search -> MusicBrainz fallback.
pub async fn fetch_similar_artists(
    liked_artists: &[String],
    vpn_socks5h_proxy: Option<&str>,
) -> Vec<String> {
    if liked_artists.is_empty() {
        return Vec::new();
    }
    let Ok(client) = build_search_http_client(vpn_socks5h_proxy, 4, 8) else {
        return Vec::new();
    };
    let mut seen: HashSet<String> = liked_artists
        .iter()
        .map(|a| a.trim().to_lowercase())
        .collect();
    let mut out = Vec::new();

    for artist in liked_artists.iter().take(3) {
        let clean = artist.trim();
        if clean.len() < 2 {
            continue;
        }
        let mut found = fetch_deezer_related(&client, clean).await;
        if found.is_empty() {
            found = fetch_itunes_related(&client, clean).await;
        }
        for rel in found {
            let trimmed = rel.trim();
            if trimmed.len() < 2 {
                continue;
            }
            if seen.insert(trimmed.to_lowercase()) {
                out.push(trimmed.to_string());
                if out.len() >= 24 {
                    return out;
                }
            }
        }
    }
    out
}

async fn fetch_deezer_related(client: &reqwest::Client, artist: &str) -> Vec<String> {
    let search_url = format!(
        "https://api.deezer.com/search/artist?q={}&limit=1",
        percent_encode_basic(artist)
    );
    let Ok(resp) = client.get(&search_url).send().await else {
        return Vec::new();
    };
    let Ok(json) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let Some(id) = json
        .get("data")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|item| item.get("id"))
        .and_then(|v| v.as_u64())
    else {
        return Vec::new();
    };
    let rel_url = format!("https://api.deezer.com/artist/{id}/related?limit=15");
    let Ok(rel_resp) = client.get(&rel_url).send().await else {
        return Vec::new();
    };
    let Ok(rel_json) = rel_resp.json::<Value>().await else {
        return Vec::new();
    };
    rel_json
        .get("data")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.get("name").and_then(|n| n.as_str()).map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

async fn fetch_itunes_related(client: &reqwest::Client, artist: &str) -> Vec<String> {
    let url = format!(
        "https://itunes.apple.com/search?media=music&entity=song&limit=15&term={}",
        percent_encode_basic(artist)
    );
    let Ok(resp) = client.get(&url).send().await else {
        return Vec::new();
    };
    let Ok(json) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let mut genre_name = String::new();
    let mut related = Vec::new();
    if let Some(arr) = json.get("results").and_then(|v| v.as_array()) {
        for item in arr {
            if genre_name.is_empty() {
                if let Some(g) = item.get("primaryGenreName").and_then(|v| v.as_str()) {
                    genre_name = g.to_string();
                }
            }
            if let Some(name) = item.get("artistName").and_then(|v| v.as_str()) {
                if !name.eq_ignore_ascii_case(artist) {
                    related.push(name.to_string());
                }
            }
        }
    }
    if related.is_empty() && !genre_name.is_empty() {
        let g_url = format!(
            "https://itunes.apple.com/search?media=music&entity=musicArtist&limit=10&term={}",
            percent_encode_basic(&genre_name)
        );
        if let Ok(r2) = client.get(&g_url).send().await {
            if let Ok(j2) = r2.json::<Value>().await {
                if let Some(arr) = j2.get("results").and_then(|v| v.as_array()) {
                    for item in arr {
                        if let Some(name) = item.get("artistName").and_then(|v| v.as_str()) {
                            related.push(name.to_string());
                        }
                    }
                }
            }
        }
    }
    related
}

/// Fetches popular music charts via keyless APIs:
/// Yandex Music Chart -> Apple Music RSS -> Deezer fallback.
pub async fn fetch_music_chart(
    period: MusicTopPeriod,
    vpn_socks5h_proxy: Option<&str>,
) -> Result<Vec<MusicChartItem>, String> {
    let client = build_search_http_client(vpn_socks5h_proxy, 4, 9)
        .map_err(|e| format!("HTTP ошибка чарта: {e}"))?;

    if let Ok(items) = fetch_yandex_chart(&client).await {
        if !items.is_empty() {
            return Ok(items);
        }
    }

    let apple_urls: &[&str] = match period {
        MusicTopPeriod::Day => &[
            "https://rss.applemarketingtools.com/api/v2/ru/music/most-played/35/songs.json",
            "https://rss.applemarketingtools.com/api/v2/us/music/most-played/35/songs.json",
        ],
        MusicTopPeriod::Week => &[
            "https://rss.applemarketingtools.com/api/v2/us/music/most-played/40/songs.json",
            "https://rss.applemarketingtools.com/api/v2/ru/music/most-played/40/songs.json",
        ],
        MusicTopPeriod::Month => &[
            "https://rss.applemarketingtools.com/api/v2/ru/music/most-played/50/songs.json",
            "https://rss.applemarketingtools.com/api/v2/us/music/most-played/50/songs.json",
        ],
    };

    for &url in apple_urls {
        if let Ok(items) = fetch_apple_rss_chart(&client, url).await {
            if !items.is_empty() {
                return Ok(items);
            }
        }
    }

    let deezer_urls: &[&str] = match period {
        MusicTopPeriod::Day => &[
            "https://api.deezer.com/playlist/3155776842/tracks?limit=35",
            "https://api.deezer.com/chart/0/tracks?limit=35",
        ],
        MusicTopPeriod::Week => &[
            "https://api.deezer.com/chart/0/tracks?limit=40",
        ],
        MusicTopPeriod::Month => &[
            "https://api.deezer.com/playlist/1111142221/tracks?limit=40",
            "https://api.deezer.com/chart/0/tracks?limit=40",
        ],
    };

    for &url in deezer_urls {
        if let Ok(items) = fetch_deezer_chart_url(&client, url).await {
            if !items.is_empty() {
                return Ok(items);
            }
        }
    }

    Err("Не удалось загрузить музыкальный чарт (Yandex / Apple / Deezer недоступны)".to_string())
}

async fn fetch_yandex_chart(client: &reqwest::Client) -> Result<Vec<MusicChartItem>, String> {
    let resp = client.get("https://api.music.yandex.net/landing3/chart")
        .header("Referer", "https://music.yandex.ru/")
        .send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Yandex HTTP {}", resp.status()));
    }
    let json = resp.json::<Value>().await.map_err(|e| e.to_string())?;
    let arr = json.get("result")
        .and_then(|r| r.get("chart").or_else(|| r.get("tracks")))
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Yandex chart structure missing".to_string())?;
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let tr = item.get("track").unwrap_or(item);
        let title = tr.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let artist = tr.get("artists").and_then(|v| v.as_array()).and_then(|a| a.first())
            .and_then(|x| x.get("name")).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if title.is_empty() || artist.is_empty() { continue; }
        let dur = tr.get("durationMs").and_then(|v| v.as_u64()).unwrap_or(0);
        let album = tr.get("albums").and_then(|v| v.as_array()).and_then(|a| a.first())
            .and_then(|x| x.get("title")).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let cover_raw = tr.get("coverUri").and_then(|v| v.as_str()).unwrap_or("");
        let cover_url = if cover_raw.is_empty() { String::new() } else { format!("https://{}", cover_raw.replace("%%", "200x200")) };
        out.push(MusicChartItem { rank: (idx + 1) as u32, title, artist, album, duration_ms: dur, cover_url, source: "Yandex Music".to_string() });
    }
    Ok(out)
}

async fn fetch_deezer_chart_url(
    client: &reqwest::Client,
    url: &str,
) -> Result<Vec<MusicChartItem>, String> {
    let resp = client.get(url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Deezer HTTP {}", resp.status()));
    }
    let json = resp.json::<Value>().await.map_err(|e| e.to_string())?;
    let Some(arr) = json.get("data").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let title = item
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let artist = item
            .get("artist")
            .and_then(|a| a.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() || artist.is_empty() {
            continue;
        }
        let dur_sec = item.get("duration").and_then(|v| v.as_u64()).unwrap_or(0);
        let album = item
            .get("album")
            .and_then(|a| a.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let cover = item
            .get("album")
            .and_then(|a| a.get("cover_medium").or_else(|| a.get("cover")))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        out.push(MusicChartItem {
            rank: (idx + 1) as u32,
            title,
            artist,
            album,
            duration_ms: dur_sec.saturating_mul(1000),
            cover_url: cover,
            source: "Deezer".to_string(),
        });
    }
    Ok(out)
}

async fn fetch_apple_rss_chart(
    client: &reqwest::Client,
    url: &str,
) -> Result<Vec<MusicChartItem>, String> {
    let resp = client.get(url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Apple RSS HTTP {}", resp.status()));
    }
    let json = resp.json::<Value>().await.map_err(|e| e.to_string())?;
    let Some(arr) = json
        .get("feed")
        .and_then(|f| f.get("results"))
        .and_then(|v| v.as_array())
    else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let title = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let artist = item
            .get("artistName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() || artist.is_empty() {
            continue;
        }
        let album = item
            .get("collectionName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let cover = item
            .get("artworkUrl100")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        out.push(MusicChartItem {
            rank: (idx + 1) as u32,
            title,
            artist,
            album,
            duration_ms: 0,
            cover_url: cover,
            source: "Apple Music".to_string(),
        });
    }
    Ok(out)
}

#[derive(Debug, Clone, Default)]
pub struct MusicTrackContext {
    pub artist: String,
    pub title: String,
    pub album: String,
}

/// Resolves a free-text song query (e.g. "максим знаешь ли ты") into canonical
/// `(artist, title, album)` using keyless iTunes Search and Deezer Public API
/// so tracker searches can locate album/discography torrents.
pub async fn lookup_music_track_context(
    query: &str,
    vpn_socks5h_proxy: Option<&str>,
) -> Option<MusicTrackContext> {
    let q = query.trim();
    if q.chars().count() < 3 {
        return None;
    }
    let client = build_search_http_client(vpn_socks5h_proxy, 3, 6).ok()?;
    if let Some(ctx) = lookup_itunes_track_context(&client, q).await {
        return Some(ctx);
    }
    lookup_deezer_track_context(&client, q).await
}

async fn lookup_itunes_track_context(
    client: &reqwest::Client,
    query: &str,
) -> Option<MusicTrackContext> {
    let has_cyr = query.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    let country = if has_cyr { "ru" } else { "us" };
    let url = format!(
        "https://itunes.apple.com/search?media=music&entity=song&limit=5&country={country}&term={}",
        percent_encode_basic(query)
    );
    let resp = client.get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json = resp.json::<Value>().await.ok()?;
    let item = json.get("results")?.as_array()?.first()?;
    let artist = item.get("artistName").and_then(|v| v.as_str())?.trim().to_string();
    let title = item
        .get("trackName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let raw_album = item
        .get("collectionName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let album = strip_album_noise(raw_album);
    if artist.is_empty() {
        return None;
    }
    Some(MusicTrackContext {
        artist,
        title,
        album,
    })
}

async fn lookup_deezer_track_context(
    client: &reqwest::Client,
    query: &str,
) -> Option<MusicTrackContext> {
    let url = format!(
        "https://api.deezer.com/search?q={}&limit=5",
        percent_encode_basic(query)
    );
    let resp = client.get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json = resp.json::<Value>().await.ok()?;
    let item = json.get("data")?.as_array()?.first()?;
    let artist = item
        .get("artist")
        .and_then(|a| a.get("name"))
        .and_then(|v| v.as_str())?
        .trim()
        .to_string();
    let title = item
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let raw_album = item
        .get("album")
        .and_then(|a| a.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let album = strip_album_noise(raw_album);
    if artist.is_empty() {
        return None;
    }
    Some(MusicTrackContext {
        artist,
        title,
        album,
    })
}

fn strip_album_noise(raw: &str) -> String {
    raw.split(&['(', '['][..])
        .next()
        .unwrap_or(raw)
        .trim()
        .to_string()
}
