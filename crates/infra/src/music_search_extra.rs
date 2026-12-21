//! Additional keyless full-track music sources (Audius API, Internet Archive, Drivemusic)
//! plus user-defined custom URL template parser (`{query}` -> JSON array or HTML `.mp3` links).

use reqwest::Client;
use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;
use torrserver_core::{percent_encode_basic, MusicTrack};

fn extra_music_http(proxy_url: Option<&str>) -> Client {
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

/// Keyless public search via Audius (`api.audius.co/v1/tracks/search`), returning full-track streams.
pub async fn search_audius_keyless(
    query: &str,
    limit: usize,
    proxy_url: Option<&str>,
) -> Result<Vec<MusicTrack>, String> {
    let clean = query.trim();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!(
        "https://api.audius.co/v1/tracks/search?query={}&app_name=AsrX",
        percent_encode_basic(clean)
    );
    let resp = extra_music_http(proxy_url)
        .get(&url)
        .send()
        .await
        .map_err(|e| if e.is_timeout() { "таймаут".to_string() } else { "нет связи".to_string() })?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await.map_err(|_| "ошибка ответа JSON".to_string())?;
    let mut out = Vec::new();
    if let Some(arr) = val.get("data").and_then(Value::as_array) {
        for item in arr.iter().take(limit) {
            let Some(id) = item.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
                continue;
            };
            let title = item.get("title").and_then(Value::as_str).unwrap_or("").trim();
            if title.is_empty() {
                continue;
            }
            let artist = item
                .get("user")
                .and_then(|u| u.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("Audius Artist")
                .trim();
            let dur_secs = item.get("duration").and_then(Value::as_u64).unwrap_or(0);
            let cover_url = item
                .get("artwork")
                .and_then(|a| a.get("480x480").or_else(|| a.get("150x150")))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let stream_url = format!("https://api.audius.co/v1/tracks/{id}/stream?app_name=AsrX");
            out.push(MusicTrack {
                id: format!("aud:{id}"),
                title: title.to_string(),
                artist: artist.to_string(),
                genre: item.get("genre").and_then(Value::as_str).unwrap_or("Поток").to_string(),
                file_name: format!("{artist} - {title}.mp3"),
                cover_url,
                duration_ms: dur_secs.saturating_mul(1000),
                audio_format: "MP3".to_string(),
                bitrate_kbps: 320,
                sample_rate_hz: 44_100,
                reason_label: "Audius API".to_string(),
                stream_url,
                source_provider: "Audius".to_string(),
                ..Default::default()
            });
        }
    }
    Ok(out)
}

/// Keyless public search via Internet Archive (`archive.org/advancedsearch.php`) using lazy `archive-resolve://`.
pub async fn search_archive_keyless(
    query: &str,
    limit: usize,
    proxy_url: Option<&str>,
) -> Result<Vec<MusicTrack>, String> {
    let clean = query.trim();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let q_expr = format!("mediatype:(audio) AND ({clean})");
    let url = format!(
        "https://archive.org/advancedsearch.php?q={}&fl[]=identifier,title,creator&rows={}&output=json",
        percent_encode_basic(&q_expr),
        limit.clamp(1, 10)
    );
    let resp = extra_music_http(proxy_url)
        .get(&url)
        .send()
        .await
        .map_err(|e| if e.is_timeout() { "таймаут".to_string() } else { "нет связи".to_string() })?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await.map_err(|_| "ошибка ответа JSON".to_string())?;
    let mut out = Vec::new();
    if let Some(docs) = val
        .get("response")
        .and_then(|r| r.get("docs"))
        .and_then(Value::as_array)
    {
        for doc in docs.iter().take(limit) {
            let Some(ident) = doc.get("identifier").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
                continue;
            };
            let title = doc.get("title").and_then(Value::as_str).unwrap_or(ident).trim();
            let artist = match doc.get("creator") {
                Some(Value::String(s)) => s.trim().to_string(),
                Some(Value::Array(a)) => a.first().and_then(Value::as_str).unwrap_or("Internet Archive").trim().to_string(),
                _ => "Internet Archive".to_string(),
            };
            out.push(MusicTrack {
                id: format!("ia:{ident}"),
                title: title.to_string(),
                artist,
                genre: "Архив".to_string(),
                file_name: format!("{title}.mp3"),
                audio_format: "MP3".to_string(),
                bitrate_kbps: 192,
                reason_label: "Internet Archive".to_string(),
                stream_url: format!("archive-resolve://{ident}"),
                source_provider: "Archive".to_string(),
                ..Default::default()
            });
        }
    }
    Ok(out)
}

/// Resolves `archive-resolve://{identifier}` to the first direct `.mp3`/`.ogg`/`.flac` file URL.
pub async fn resolve_archive_stream_url(
    raw: &str,
    proxy_url: Option<&str>,
) -> Result<(String, String), String> {
    let ident = raw.trim().strip_prefix("archive-resolve://").unwrap_or("").trim();
    if ident.is_empty() {
        return Err("Archive: пустой идентификатор".to_string());
    }
    let meta_url = format!("https://archive.org/metadata/{}", percent_encode_basic(ident));
    let resp = extra_music_http(proxy_url)
        .get(&meta_url)
        .send()
        .await
        .map_err(|e| format!("Archive metadata: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Archive metadata HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await.map_err(|e| format!("Archive metadata JSON: {e}"))?;
    let files = val
        .get("files")
        .and_then(Value::as_array)
        .ok_or_else(|| "Archive: список файлов отсутствует".to_string())?;
    for ext in ["mp3", "m4a", "ogg", "flac"] {
        for f in files {
            let Some(name) = f.get("name").and_then(Value::as_str) else { continue; };
            if name.to_ascii_lowercase().ends_with(&format!(".{ext}")) {
                let encoded = name.split('/').map(percent_encode_basic).collect::<Vec<_>>().join("/");
                return Ok((
                    format!("https://archive.org/download/{}/{encoded}", percent_encode_basic(ident)),
                    ext.to_string(),
                ));
            }
        }
    }
    Err("Archive: аудиофайлы MP3/M4A/OGG не найдены".to_string())
}

/// Keyless mirror parser for `drivemusic.club` HTML results.
pub async fn search_drivemusic_keyless(
    query: &str,
    limit: usize,
    proxy_url: Option<&str>,
) -> Result<Vec<MusicTrack>, String> {
    let clean = query.trim();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!(
        "https://drivemusic.club/?do=search&subaction=search&story={}",
        percent_encode_basic(clean)
    );
    let resp = extra_music_http(proxy_url)
        .get(&url)
        .header("Referer", "https://drivemusic.club/")
        .send()
        .await
        .map_err(|e| if e.is_timeout() { "таймаут".to_string() } else { "нет связи".to_string() })?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let html = resp.text().await.map_err(|_| "ошибка ответа".to_string())?;
    Ok(parse_generic_mp3_html(&html, "https://drivemusic.club", "Drivemusic", "dm", limit))
}

/// Fetches a user-configured URL template (`{query}` replaced with percent-encoded query).
/// Supports either a JSON response (array or `{data/tracks/items/results}`) or HTML containing `.mp3` URLs.
pub async fn search_custom_music_source(
    name: &str,
    template: &str,
    query: &str,
    limit: usize,
    proxy_url: Option<&str>,
) -> Result<Vec<MusicTrack>, String> {
    let tpl = template.trim();
    if !tpl.contains("{query}") || !(tpl.starts_with("http://") || tpl.starts_with("https://")) {
        return Err("Свой источник: некорректный URL-шаблон (нужен https://... и {query})".to_string());
    }
    let prov = if name.trim().is_empty() { "Свой источник" } else { name.trim() };
    let url = tpl.replace("{query}", &percent_encode_basic(query.trim()));
    let resp = extra_music_http(proxy_url)
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("{prov} сеть: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("{prov} HTTP {}", resp.status()));
    }
    let body = resp.text().await.map_err(|e| format!("{prov} body: {e}"))?;
    let trimmed = body.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            return Ok(parse_custom_json(&val, prov, limit));
        }
    }
    let origin = extract_origin(&url);
    Ok(parse_generic_mp3_html(&body, &origin, prov, "cu", limit))
}

fn parse_custom_json(val: &Value, prov: &str, limit: usize) -> Vec<MusicTrack> {
    let arr_opt = val.as_array().or_else(|| {
        ["data", "tracks", "items", "results"]
            .iter()
            .find_map(|k| val.get(*k).and_then(Value::as_array))
    });
    let Some(arr) = arr_opt else { return Vec::new(); };
    let mut out = Vec::new();
    for (idx, item) in arr.iter().take(limit).enumerate() {
        let stream_url = ["url", "stream_url", "audio", "mp3", "download_url"]
            .iter()
            .find_map(|k| item.get(*k).and_then(Value::as_str))
            .unwrap_or("")
            .trim()
            .to_string();
        if !(stream_url.starts_with("http://") || stream_url.starts_with("https://")) {
            continue;
        }
        let title = ["title", "name", "track"]
            .iter()
            .find_map(|k| item.get(*k).and_then(Value::as_str))
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() { continue; }
        let artist = ["artist", "author", "performer"]
            .iter()
            .find_map(|k| item.get(*k).and_then(Value::as_str))
            .unwrap_or(prov)
            .trim()
            .to_string();
        let cover_url = ["cover", "img", "artwork", "image"]
            .iter()
            .find_map(|k| item.get(*k).and_then(Value::as_str))
            .unwrap_or("")
            .to_string();
        out.push(MusicTrack {
            id: format!("cu:{idx}:{:x}", fnv1a(stream_url.as_bytes())),
            title: title.clone(),
            artist: artist.clone(),
            genre: "Поток".to_string(),
            file_name: format!("{artist} - {title}.mp3"),
            cover_url,
            audio_format: "MP3".to_string(),
            reason_label: prov.to_string(),
            stream_url,
            source_provider: prov.to_string(),
            ..Default::default()
        });
    }
    out
}

fn parse_generic_mp3_html(html: &str, origin: &str, prov: &str, prefix: &str, limit: usize) -> Vec<MusicTrack> {
    let mut out = Vec::new();
    let mut rest = html;
    for marker in ["data-url=\"", "data-mp3=\"", "href=\""] {
        rest = html;
        while out.len() < limit {
            let Some(pos) = rest.find(marker) else { break; };
            let after = &rest[pos + marker.len()..];
            let Some(end) = after.find('"') else { break; };
            let raw = after[..end].trim();
            let low = raw.to_ascii_lowercase();
            let is_audio = low.contains(".mp3") || low.contains(".m4a") || low.contains(".ogg");
            let next_rest = &after[end + 1..];
            if is_audio {
                let stream_url = if raw.starts_with("http") {
                    raw.to_string()
                } else if raw.starts_with('/') && !origin.is_empty() {
                    format!("{origin}{raw}")
                } else {
                    rest = next_rest;
                    continue;
                };
                if !out.iter().any(|t: &MusicTrack| t.stream_url == stream_url) {
                    let fallback = raw.rsplit('/').next().unwrap_or("track.mp3")
                        .split('?').next().unwrap_or("track.mp3")
                        .replace(['_', '-'], " ")
                        .replace(".mp3", "");
                    let (artist, title) = match fallback.split_once("  ") {
                        Some((a, t)) => (a.trim().to_string(), t.trim().to_string()),
                        None => (prov.to_string(), fallback.trim().to_string()),
                    };
                    if !title.is_empty() {
                        out.push(MusicTrack {
                            id: format!("{prefix}:{:x}", fnv1a(stream_url.as_bytes())),
                            title: title.clone(),
                            artist: artist.clone(),
                            genre: "Поток".to_string(),
                            file_name: format!("{artist} - {title}.mp3"),
                            audio_format: "MP3".to_string(),
                            bitrate_kbps: 256,
                            reason_label: prov.to_string(),
                            stream_url,
                            source_provider: prov.to_string(),
                            ..Default::default()
                        });
                    }
                }
            }
            rest = next_rest;
        }
        if !out.is_empty() { break; }
    }
    let _ = rest;
    out
}

fn extract_origin(url: &str) -> String {
    let Some(scheme_end) = url.find("://") else { return String::new(); };
    let after = &url[scheme_end + 3..];
    let host_end = after.find('/').unwrap_or(after.len());
    url[..scheme_end + 3 + host_end].to_string()
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}
