use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use torrserver_core::{MusicChartItem, MusicTopPeriod};

use crate::vpn_proxy::build_search_http_client;

const CHART_CACHE_TTL: Duration = Duration::from_secs(45 * 60);

struct CachedChartEntry {
    fetched_at: Instant,
    items: Vec<MusicChartItem>,
}

static CHART_CACHE: OnceLock<Mutex<HashMap<u8, CachedChartEntry>>> = OnceLock::new();

fn period_key(period: MusicTopPeriod) -> u8 {
    match period {
        MusicTopPeriod::Day => 0,
        MusicTopPeriod::Week => 1,
        MusicTopPeriod::Month => 2,
    }
}

pub fn cached_music_chart(period: MusicTopPeriod) -> Option<Vec<MusicChartItem>> {
    let map = CHART_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let guard = map.lock().ok()?;
    let entry = guard.get(&period_key(period))?;
    if entry.fetched_at.elapsed() <= CHART_CACHE_TTL && !entry.items.is_empty() {
        Some(entry.items.clone())
    } else {
        None
    }
}

pub fn store_music_chart_cache(period: MusicTopPeriod, items: &[MusicChartItem]) {
    if items.is_empty() {
        return;
    }
    let map = CHART_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = map.lock() {
        guard.insert(
            period_key(period),
            CachedChartEntry {
                fetched_at: Instant::now(),
                items: items.to_vec(),
            },
        );
    }
}

/// Fetches Yandex Music chart without API keys:
/// 1. Direct `https://music.yandex.ru/handlers/main.jsx?what=chart` (AJAX endpoint)
/// 2. Direct `https://music.yandex.ru/chart` HTML (`__NEXT_DATA__` / embedded JSON)
/// 3. Direct `https://api.music.yandex.net/landing3/chart`
/// 4. Optional proxy retry only if direct failed.
pub async fn fetch_yandex_chart_keyless(
    period: MusicTopPeriod,
    vpn_socks5h_proxy: Option<&str>,
) -> Result<Vec<MusicChartItem>, String> {
    let limit = match period {
        MusicTopPeriod::Day => 35,
        MusicTopPeriod::Week => 45,
        MusicTopPeriod::Month => 60,
    };

    if let Ok(direct_client) = build_search_http_client(None, 4, 8) {
        if let Ok(items) = try_yandex_endpoints(&direct_client, limit).await {
            if !items.is_empty() {
                return Ok(items);
            }
        }
    }

    if let Some(proxy) = vpn_socks5h_proxy.filter(|p| !p.trim().is_empty()) {
        if let Ok(proxy_client) = build_search_http_client(Some(proxy), 5, 10) {
            if let Ok(items) = try_yandex_endpoints(&proxy_client, limit).await {
                if !items.is_empty() {
                    return Ok(items);
                }
            }
        }
    }

    Err("Яндекс Музыка временно не отдала чарт".to_string())
}

async fn try_yandex_endpoints(
    client: &reqwest::Client,
    limit: usize,
) -> Result<Vec<MusicChartItem>, String> {
    if let Ok(items) = fetch_yandex_main_handler(client, limit).await {
        if !items.is_empty() {
            return Ok(items);
        }
    }
    if let Ok(items) = fetch_yandex_chart_html(client, limit).await {
        if !items.is_empty() {
            return Ok(items);
        }
    }
    fetch_yandex_landing3(client, limit).await
}

async fn fetch_yandex_main_handler(
    client: &reqwest::Client,
    limit: usize,
) -> Result<Vec<MusicChartItem>, String> {
    let resp = client
        .get("https://music.yandex.ru/handlers/main.jsx?what=chart")
        .header("Referer", "https://music.yandex.ru/chart")
        .header("X-Requested-With", "XMLHttpRequest")
        .header("Accept", "application/json, text/javascript, */*; q=0.01")
        .header("Accept-Language", "ru-RU,ru;q=0.9,en;q=0.5")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Yandex main.jsx HTTP {}", resp.status()));
    }
    let body = resp.text().await.map_err(|e| e.to_string())?;
    let json: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    parse_yandex_chart_json(&json, limit)
}

async fn fetch_yandex_chart_html(
    client: &reqwest::Client,
    limit: usize,
) -> Result<Vec<MusicChartItem>, String> {
    let resp = client
        .get("https://music.yandex.ru/chart")
        .header("Accept", "text/html,application/xhtml+xml")
        .header("Accept-Language", "ru-RU,ru;q=0.9")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Yandex /chart HTTP {}", resp.status()));
    }
    let html = resp.text().await.map_err(|e| e.to_string())?;
    if let Some(json) = extract_next_data_json(&html) {
        if let Ok(items) = parse_yandex_chart_json(&json, limit) {
            if !items.is_empty() {
                return Ok(items);
            }
        }
    }
    Err("Yandex /chart HTML chart payload missing".to_string())
}

async fn fetch_yandex_landing3(
    client: &reqwest::Client,
    limit: usize,
) -> Result<Vec<MusicChartItem>, String> {
    let resp = client
        .get("https://api.music.yandex.net/landing3/chart")
        .header("Referer", "https://music.yandex.ru/")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Yandex landing3 HTTP {}", resp.status()));
    }
    let json = resp.json::<Value>().await.map_err(|e| e.to_string())?;
    parse_yandex_chart_json(&json, limit)
}

fn extract_next_data_json(html: &str) -> Option<Value> {
    let marker = "id=\"__NEXT_DATA__\"";
    let pos = html.find(marker)?;
    let after_tag = html[pos..].find('>')?;
    let json_start = pos + after_tag + 1;
    let json_end = html[json_start..].find("</script>")?;
    let raw = html[json_start..json_start + json_end].trim();
    serde_json::from_str(raw).ok()
}

fn parse_yandex_chart_json(root: &Value, limit: usize) -> Result<Vec<MusicChartItem>, String> {
    let arr = locate_track_array(root).ok_or_else(|| "Yandex chart tracks array not found".to_string())?;
    let mut out = Vec::with_capacity(arr.len().min(limit));
    for item in arr.iter().take(limit) {
        let tr = item.get("track").unwrap_or(item);
        let title = tr
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let artist = tr
            .get("artists")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|x| x.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() || artist.is_empty() {
            continue;
        }
        let dur = tr.get("durationMs").and_then(|v| v.as_u64()).unwrap_or(0);
        let album = tr
            .get("albums")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|x| x.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let cover_raw = tr
            .get("coverUri")
            .and_then(|v| v.as_str())
            .or_else(|| {
                tr.get("albums")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|x| x.get("coverUri"))
                    .and_then(|v| v.as_str())
            })
            .unwrap_or("");
        let cover_url = if cover_raw.is_empty() {
            String::new()
        } else {
            let normalized = cover_raw.strip_prefix("https://").unwrap_or(cover_raw);
            format!("https://{}", normalized.replace("%%", "200x200"))
        };
        out.push(MusicChartItem {
            rank: (out.len() + 1) as u32,
            title,
            artist,
            album,
            duration_ms: dur,
            cover_url,
            source: "Яндекс Музыка".to_string(),
        });
    }
    Ok(out)
}

fn locate_track_array(val: &Value) -> Option<&Vec<Value>> {
    if let Some(arr) = val.get("chartPositions").and_then(|v| v.as_array()) {
        if !arr.is_empty() {
            return Some(arr);
        }
    }
    for key in ["chart", "tracks", "playlist", "result", "props", "pageProps"] {
        if let Some(sub) = val.get(key) {
            if let Some(arr) = sub.as_array() {
                let looks_like_tracks = arr.iter().take(3).any(|x| {
                    let t = x.get("track").unwrap_or(x);
                    t.get("title").is_some() && t.get("artists").is_some()
                });
                if looks_like_tracks {
                    return Some(arr);
                }
            }
            if let Some(found) = locate_track_array(sub) {
                return Some(found);
            }
        }
    }
    None
}
