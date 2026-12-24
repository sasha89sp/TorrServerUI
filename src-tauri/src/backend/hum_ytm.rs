//! Hum YouTube Music InnerTube engine (Search / Browse / Radio / Proxy-aware Stream Resolver).
//! Inspired by `melihgurlek/hum` (GPL-3.0-or-later) and ported natively into AsrX.

use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use reqwest::Client;
use serde_json::{json, Value};

pub use crate::backend::hum_stream::hum_resolve_stream;
pub use crate::backend::hum_ytm_parse::*;
use crate::backend::process_mgr::ProcessManager;
use crate::backend::search_smart::{build_http_client, resolve_active_proxies};

const YTM_BASE: &str = "https://music.youtube.com/youtubei/v1";

pub fn resolve_hum_clients(
    userdata_dir: &Path,
    process_mgr: &ProcessManager,
    fallback_http: &Client,
) -> (Vec<(String, Client, Option<String>)>, HumProxyInfo) {
    let mut mode = "auto".to_string();
    if let Ok(raw) = std::fs::read_to_string(userdata_dir.join("settings.json")) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            if let Some(m) = val
                .get("network")
                .and_then(|n| n.get("proxy_mode"))
                .and_then(Value::as_str)
                .or_else(|| val.get("proxy_mode").and_then(Value::as_str))
            {
                mode = m.trim().to_ascii_lowercase();
            }
        }
    }
    let (awg_opt, tor_opt) = resolve_active_proxies(userdata_dir, process_mgr, "");
    let mut out: Vec<(String, Client, Option<String>)> = Vec::new();
    let mut primary_info = HumProxyInfo {
        mode: mode.clone(),
        label: "Прямое".to_string(),
        proxy_url: None,
    };

    if mode != "never" && mode != "off" {
        if let Some(awg) = awg_opt {
            if let Ok(c) = build_http_client(Some(&awg), 14) {
                primary_info = HumProxyInfo {
                    mode: mode.clone(),
                    label: "AWG".to_string(),
                    proxy_url: Some(awg.clone()),
                };
                out.push(("AWG".to_string(), c, Some(awg)));
            }
        }
        if let Some(tor) = tor_opt {
            if let Ok(c) = build_http_client(Some(&tor), 16) {
                if primary_info.proxy_url.is_none() {
                    primary_info = HumProxyInfo {
                        mode: mode.clone(),
                        label: "Tor".to_string(),
                        proxy_url: Some(tor.clone()),
                    };
                }
                out.push(("Tor".to_string(), c, Some(tor)));
            }
        }
    }
    if mode != "always" || out.is_empty() {
        out.push(("Прямое".to_string(), fallback_http.clone(), None));
    }
    (out, primary_info)
}

async fn post_ytm_json(
    clients: &[(String, Client, Option<String>)],
    endpoint: &str,
    body: Value,
) -> Result<(Value, String), String> {
    let url = format!("{YTM_BASE}/{endpoint}?prettyPrint=false");
    let mut last_err = String::new();
    for (label, client, _) in clients {
        let res = client
            .post(&url)
            .header("Origin", "https://music.youtube.com")
            .header("Referer", "https://music.youtube.com/")
            .header("X-YouTube-Client-Name", "67")
            .header("X-YouTube-Client-Version", "1.20250317.01.00")
            .header("Accept-Language", "ru-RU,ru;q=0.9,en-US;q=0.8,en;q=0.7")
            .json(&body)
            .timeout(Duration::from_secs(12))
            .send()
            .await;
        match res {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(v) = resp.json::<Value>().await {
                    return Ok((v, label.clone()));
                }
                last_err = format!("{label}: некорректный JSON ответа YouTube Music");
            }
            Ok(resp) => {
                last_err = format!("{label}: HTTP {}", resp.status());
            }
            Err(e) => {
                last_err = format!("{label}: {e}");
            }
        }
    }
    Err(if last_err.is_empty() {
        "Нет ответа от YouTube Music (включите AWG или Tor)".to_string()
    } else {
        format!("YouTube Music недоступен: {last_err}")
    })
}

pub async fn hum_search(
    userdata_dir: &Path,
    process_mgr: &ProcessManager,
    fallback_http: &Client,
    query: &str,
    filter: &str,
    liked_ids: &HashSet<String>,
) -> Result<HumSearchResult, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("Введите запрос для поиска в Hum".to_string());
    }
    let (clients, _) = resolve_hum_clients(userdata_dir, process_mgr, fallback_http);
    let params_str = match filter {
        "songs" => Some("EgWKAQIIAWoMEAMQBBAJEAoQBRAV"),
        "albums" => Some("EgWKAQIYAWoMEAMQBBAJEAoQBRAV"),
        "artists" => Some("EgWKAQIgAWoMEAMQBBAJEAoQBRAV"),
        "playlists" => Some("EgWKAQIoAWoMEAMQBBAJEAoQBRAV"),
        _ => None,
    };
    let mut body = json!({
        "context": remix_context(),
        "query": q,
    });
    if let Some(p) = params_str {
        if let Some(obj) = body.as_object_mut() {
            obj.insert("params".to_string(), json!(p));
        }
    }
    let (val, proxy_used) = post_ytm_json(&clients, "search", body).await?;
    Ok(parse_search_payload(&val, q, filter, proxy_used, liked_ids))
}

pub async fn hum_home_picks(
    userdata_dir: &Path,
    process_mgr: &ProcessManager,
    fallback_http: &Client,
    liked_ids: &HashSet<String>,
) -> Result<HumSearchResult, String> {
    let (clients, _) = resolve_hum_clients(userdata_dir, process_mgr, fallback_http);
    let body = json!({
        "context": remix_context(),
        "browseId": "FEmusic_explore",
    });
    if let Ok((val, proxy_used)) = post_ytm_json(&clients, "browse", body).await {
        let mut parsed = parse_search_payload(&val, "Подборка дня", "explore", proxy_used.clone(), liked_ids);
        if !parsed.tracks.is_empty() || !parsed.albums.is_empty() || !parsed.playlists.is_empty() {
            if parsed.tracks.is_empty() {
                if let Ok(extra) = hum_search(userdata_dir, process_mgr, fallback_http, "top hits 2025", "songs", liked_ids).await {
                    parsed.tracks = extra.tracks;
                }
            }
            return Ok(parsed);
        }
    }
    hum_search(userdata_dir, process_mgr, fallback_http, "top music hits", "songs", liked_ids).await
}

pub async fn hum_browse(
    userdata_dir: &Path,
    process_mgr: &ProcessManager,
    fallback_http: &Client,
    browse_id: &str,
    liked_ids: &HashSet<String>,
) -> Result<HumBrowseResult, String> {
    let bid = browse_id.trim();
    if bid.is_empty() {
        return Err("Пустой browse_id".to_string());
    }
    let (clients, _) = resolve_hum_clients(userdata_dir, process_mgr, fallback_http);
    let body = json!({ "context": remix_context(), "browseId": bid });
    let (val, proxy_used) = post_ytm_json(&clients, "browse", body).await?;
    let parsed = parse_search_payload(&val, bid, "browse", proxy_used, liked_ids);

    let header = val.get("header").unwrap_or(&Value::Null);
    let hdr_detail = header
        .get("musicDetailHeaderRenderer")
        .or_else(|| header.get("musicImmersiveHeaderRenderer"))
        .or_else(|| header.get("musicResponsiveHeaderRenderer"))
        .unwrap_or(header);
    let title = hdr_detail.get("title").map(runs_text).filter(|s| !s.is_empty()).unwrap_or_else(|| bid.to_string());
    let subtitle = hdr_detail
        .get("subtitle")
        .or_else(|| hdr_detail.get("secondSubtitle"))
        .map(runs_text)
        .unwrap_or_default();
    let mut cover_url = best_thumb(hdr_detail);
    if cover_url.is_empty() {
        cover_url = parsed.tracks.first().map(|t| t.cover_url.clone()).unwrap_or_default();
    }
    let kind = if bid.starts_with("UC") {
        "artist"
    } else if bid.starts_with("VL") || bid.starts_with("PL") {
        "playlist"
    } else {
        "album"
    }
    .to_string();

    Ok(HumBrowseResult {
        browse_id: bid.to_string(),
        kind,
        title,
        subtitle,
        cover_url,
        tracks: parsed.tracks,
        albums: parsed.albums,
        playlists: parsed.playlists,
    })
}

pub async fn hum_get_radio(
    userdata_dir: &Path,
    process_mgr: &ProcessManager,
    fallback_http: &Client,
    video_id: &str,
    playlist_id: Option<&str>,
    liked_ids: &HashSet<String>,
) -> Result<Vec<HumTrack>, String> {
    let vid = video_id.trim();
    if vid.is_empty() {
        return Err("Пустой video_id для радио".to_string());
    }
    let (clients, _) = resolve_hum_clients(userdata_dir, process_mgr, fallback_http);
    let pl_id = playlist_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("RDAMVM{vid}"));
    let body = json!({
        "context": remix_context(),
        "videoId": vid,
        "playlistId": pl_id,
        "isAudioOnly": true,
        "enablePersistentPlaylistPanel": true,
    });
    let (val, _) = post_ytm_json(&clients, "next", body).await?;
    let mut panels = Vec::new();
    collect_renderers(&val, "playlistPanelVideoRenderer", &mut panels);

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for p in panels {
        let Some(p_vid) = p.get("videoId").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
            continue;
        };
        if p_vid == vid || !seen.insert(p_vid.to_string()) {
            continue;
        }
        let title = p.get("title").map(runs_text).unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let artist = p
            .get("longBylineText")
            .or_else(|| p.get("shortBylineText"))
            .map(runs_text)
            .unwrap_or_else(|| "YouTube Music".to_string());
        let dur_txt = p.get("lengthText").map(runs_text).unwrap_or_default();
        let dur_sec = parse_duration_sec(&dur_txt);
        let cover = {
            let c = best_thumb(p);
            if c.is_empty() { format!("https://i.ytimg.com/vi/{p_vid}/hqdefault.jpg") } else { c }
        };
        let liked = liked_ids.contains(p_vid);
        out.push(HumTrack::minimal(
            p_vid.to_string(),
            title,
            artist,
            String::new(),
            dur_sec,
            cover,
            "Hum Radio".to_string(),
            liked,
        ));
    }
    Ok(out)
}
