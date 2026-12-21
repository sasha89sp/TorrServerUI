use reqwest::Client;
use serde_json::Value;
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant};
use torrserver_core::{parse_track_metadata, percent_encode_basic, MusicTrack};

fn sc_http(proxy_url: Option<&str>) -> Client {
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

fn client_id_cache() -> &'static RwLock<Option<(String, Instant)>> {
    static CACHE: OnceLock<RwLock<Option<(String, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(None))
}

fn cached_client_id() -> Option<String> {
    let guard = client_id_cache().read().ok()?;
    let (id, ts) = guard.as_ref()?;
    if ts.elapsed() < Duration::from_secs(3600) {
        Some(id.clone())
    } else {
        None
    }
}

fn store_client_id(id: String) {
    if let Ok(mut guard) = client_id_cache().write() {
        *guard = Some((id, Instant::now()));
    }
}

fn invalidate_client_id() {
    if let Ok(mut guard) = client_id_cache().write() {
        *guard = None;
    }
}

/// Automatically extracts SoundCloud's public web `client_id` from homepage JS bundles (zero API key, zero login).
async fn resolve_soundcloud_client_id(client: &Client) -> Option<String> {
    if let Some(id) = cached_client_id() {
        return Some(id);
    }
    let html = client
        .get("https://soundcloud.com/discover")
        .send()
        .await
        .ok()?
        .text()
        .await
        .ok()?;
    let mut script_urls: Vec<String> = Vec::new();
    let mut rest = html.as_str();
    while let Some(pos) = rest.find("https://a-v2.sndcdn.com/assets/") {
        let sub = &rest[pos..];
        let end = sub.find('"').or_else(|| sub.find('\'')).unwrap_or(sub.len().min(200));
        let candidate = &sub[..end];
        if candidate.ends_with(".js") {
            script_urls.push(candidate.to_string());
        }
        rest = &sub[end.max(1)..];
    }
    for js_url in script_urls.into_iter().rev().take(4) {
        let Ok(resp) = client.get(&js_url).send().await else {
            continue;
        };
        let Ok(js) = resp.text().await else {
            continue;
        };
        if let Some(id) = extract_client_id_from_js(&js) {
            store_client_id(id.clone());
            return Some(id);
        }
    }
    None
}

fn extract_client_id_from_js(js: &str) -> Option<String> {
    for needle in ["client_id:\"", "client_id=\"", "client_id:'"] {
        if let Some(idx) = js.find(needle) {
            let after = &js[idx + needle.len()..];
            let quote = needle.chars().last().unwrap_or('"');
            if let Some(end) = after.find(quote) {
                let candidate = after[..end].trim();
                if (20..=48).contains(&candidate.len())
                    && candidate.chars().all(|c| c.is_ascii_alphanumeric())
                {
                    return Some(candidate.to_string());
                }
            }
        }
    }
    None
}

/// Searches SoundCloud tracks completely keylessly and without any login.
pub async fn search_soundcloud_keyless(
    query: &str,
    limit: usize,
    proxy_url: Option<&str>,
) -> Result<Vec<MusicTrack>, String> {
    let clean = query.trim();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let client = sc_http(proxy_url);
    let mut resp = None;
    for attempt in 0..2 {
        let Some(client_id) = resolve_soundcloud_client_id(&client).await else {
            return Err("client_id не найден / нет связи".to_string());
        };
        let url = format!(
            "https://api-v2.soundcloud.com/search/tracks?q={}&client_id={}&limit={}&offset=0",
            percent_encode_basic(clean),
            client_id,
            limit.clamp(1, 20)
        );
        let r = client
            .get(&url)
            .send()
            .await
            .map_err(|e| if e.is_timeout() { "таймаут".to_string() } else { "нет связи".to_string() })?;
        if (r.status().as_u16() == 401 || r.status().as_u16() == 403) && attempt == 0 {
            invalidate_client_id();
            continue;
        }
        resp = Some(r);
        break;
    }
    let resp = resp.ok_or_else(|| "SoundCloud: ошибка авторизации".to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    let val = resp.json::<Value>().await.map_err(|_| "ошибка ответа JSON".to_string())?;
    let Some(coll) = val.get("collection").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut tracks = Vec::new();
    for item in coll {
        let sc_id = item.get("id").and_then(Value::as_u64).unwrap_or(0);
        let raw_title = item.get("title").and_then(Value::as_str).unwrap_or("").trim();
        if sc_id == 0 || raw_title.is_empty() {
            continue;
        }
        let duration_ms = item.get("duration").and_then(Value::as_u64).unwrap_or(0);
        if duration_ms > 15 * 60 * 1000 || duration_ms < 15_000 {
            continue;
        }
        // Skip 30s Go+ previews by checking full_duration vs duration or policy.
        let policy = item.get("policy").and_then(Value::as_str).unwrap_or("");
        if policy.eq_ignore_ascii_case("SNIP") {
            continue;
        }
        let Some((trans_url, is_hls)) = pick_best_transcoding(item) else {
            continue;
        };
        let uploader = item
            .pointer("/user/username")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let (parsed_artist, parsed_title, _) = parse_track_metadata(raw_title, uploader);
        let artist = if parsed_artist == "Неизвестный исполнитель" && !uploader.is_empty() {
            uploader.to_string()
        } else {
            parsed_artist
        };
        let title = if parsed_title.is_empty() {
            raw_title.to_string()
        } else {
            parsed_title
        };
        let cover_url = item
            .get("artwork_url")
            .and_then(Value::as_str)
            .map(|u| u.replace("-large.", "-t500x500."))
            .unwrap_or_default();
        let genre = item
            .get("genre")
            .and_then(Value::as_str)
            .filter(|g| !g.trim().is_empty())
            .unwrap_or("SoundCloud")
            .to_string();

        tracks.push(MusicTrack {
            id: format!("sc:{sc_id}"),
            title,
            artist,
            genre,
            file_name: if is_hls { format!("sc_{sc_id}.m3u8") } else { format!("sc_{sc_id}.mp3") },
            cover_url,
            duration_ms,
            audio_format: if is_hls { "M3U8".to_string() } else { "MP3".to_string() },
            bitrate_kbps: 128,
            sample_rate_hz: 44_100,
            reason_label: "SoundCloud".to_string(),
            stream_url: if is_hls { format!("sc-resolve-hls://{trans_url}") } else { format!("sc-resolve://{trans_url}") },
            source_provider: "SoundCloud".to_string(),
            ..Default::default()
        });
    }
    Ok(tracks)
}

fn pick_best_transcoding(item: &Value) -> Option<(String, bool)> {
    let transcodings = item.pointer("/media/transcodings")?.as_array()?;
    let mut hls_fallback: Option<String> = None;
    for t in transcodings {
        let proto = t.pointer("/format/protocol").and_then(Value::as_str).unwrap_or("");
        let mime = t.pointer("/format/mime_type").and_then(Value::as_str).unwrap_or("");
        let Some(u) = t.get("url").and_then(Value::as_str).filter(|u| u.starts_with("https://")) else {
            continue;
        };
        if proto == "progressive" && (mime.contains("mpeg") || mime.starts_with("audio/")) {
            return Some((u.to_string(), false));
        }
        if proto == "hls" && hls_fallback.is_none() && (mime.contains("mpeg") || mime.contains("ogg") || mime.contains("mp4")) {
            hls_fallback = Some(u.to_string());
        }
    }
    hls_fallback.map(|u| (u, true))
}

/// Resolves a `sc-resolve://` or `sc-resolve-hls://` link into a direct CDN MP3/M3U8 URL.
pub async fn resolve_soundcloud_stream_url(
    raw_stream_url: &str,
    proxy_url: Option<&str>,
) -> Option<String> {
    let trimmed = raw_stream_url.trim();
    let media_url = trimmed
        .strip_prefix("sc-resolve-hls://")
        .or_else(|| trimmed.strip_prefix("sc-resolve://"))?;
    let client = sc_http(proxy_url);
    let sep = if media_url.contains('?') { '&' } else { '?' };
    for attempt in 0..2 {
        let client_id = resolve_soundcloud_client_id(&client).await?;
        let req_url = format!("{media_url}{sep}client_id={client_id}");
        let Ok(resp) = client.get(&req_url).send().await else {
            return None;
        };
        if (resp.status().as_u16() == 401 || resp.status().as_u16() == 403) && attempt == 0 {
            invalidate_client_id();
            continue;
        }
        if !resp.status().is_success() {
            return None;
        }
        let val: Value = resp.json().await.ok()?;
        let direct = val.get("url").and_then(Value::as_str)?.trim();
        if direct.starts_with("http://") || direct.starts_with("https://") {
            return Some(direct.to_string());
        }
        return None;
    }
    None
}
