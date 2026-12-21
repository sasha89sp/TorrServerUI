use reqwest::Client;
use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;
use torrserver_core::{percent_encode_basic, MusicTrack};

fn web_music_http(proxy_url: Option<&str>) -> Client {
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

/// Keyless public MP3 search via Hitmotop (`rus.hitmotop.com/search?q=...`) with `data-musmeta` JSON.
pub async fn search_hitmotop_keyless(
    query: &str,
    limit: usize,
    proxy_url: Option<&str>,
) -> Result<Vec<MusicTrack>, String> {
    let clean = query.trim();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!(
        "https://rus.hitmotop.com/search?q={}",
        percent_encode_basic(clean)
    );
    let client = web_music_http(proxy_url);
    let resp = client
        .get(&url)
        .header("Referer", "https://rus.hitmotop.com/")
        .header("Accept-Language", "ru-RU,ru;q=0.9,en;q=0.8")
        .send()
        .await
        .map_err(|e| if e.is_timeout() { "таймаут".to_string() } else { "нет связи".to_string() })?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    let html = resp.text().await.map_err(|_| "ошибка ответа".to_string())?;
    Ok(parse_hitmotop_html(&html, limit))
}

fn parse_hitmotop_html(html: &str, limit: usize) -> Vec<MusicTrack> {
    let mut out = Vec::new();
    let mut rest = html;
    let marker = "data-musmeta='";
    while out.len() < limit {
        let Some(pos) = rest.find(marker) else {
            break;
        };
        let after = &rest[pos + marker.len()..];
        let Some(end) = after.find('\'') else {
            break;
        };
        let raw_json = decode_html_basic(&after[..end]);
        rest = &after[end + 1..];

        let Ok(val) = serde_json::from_str::<Value>(&raw_json) else {
            continue;
        };
        let stream_url = val
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if !stream_url.starts_with("http") {
            continue;
        }
        let artist = val
            .get("artist")
            .and_then(Value::as_str)
            .unwrap_or("Неизвестный исполнитель")
            .trim()
            .to_string();
        let title = val
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let id_raw = val
            .get("id")
            .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_u64().map(|n| n.to_string())))
            .unwrap_or_else(|| format!("{} - {}", artist, title));
        let cover_url = val
            .get("img")
            .and_then(Value::as_str)
            .filter(|u| u.starts_with("http"))
            .unwrap_or("")
            .to_string();

        out.push(MusicTrack {
            id: format!("hm:{id_raw}"),
            title: title.clone(),
            artist: artist.clone(),
            genre: "Поток".to_string(),
            file_name: format!("{artist} - {title}.mp3"),
            cover_url,
            duration_ms: 0,
            audio_format: "MP3".to_string(),
            bitrate_kbps: 320,
            sample_rate_hz: 44_100,
            reason_label: "Hitmotop MP3".to_string(),
            stream_url,
            source_provider: "Hitmotop".to_string(),
            ..Default::default()
        });
    }
    out
}

/// Keyless public MP3 search via Sefon (`sefon.pro`) HTML results.
pub async fn search_sefon_keyless(
    query: &str,
    limit: usize,
    proxy_url: Option<&str>,
) -> Result<Vec<MusicTrack>, String> {
    let clean = query.trim();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!("https://sefon.pro/search/{}/", percent_encode_basic(clean));
    let client = web_music_http(proxy_url);
    let resp = client
        .get(&url)
        .header("Referer", "https://sefon.pro/")
        .header("Accept-Language", "ru-RU,ru;q=0.9,en;q=0.8")
        .send()
        .await
        .map_err(|e| if e.is_timeout() { "таймаут".to_string() } else { "нет связи".to_string() })?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    let html = resp.text().await.map_err(|_| "ошибка ответа".to_string())?;
    Ok(parse_sefon_html(&html, limit))
}

fn parse_sefon_html(html: &str, limit: usize) -> Vec<MusicTrack> {
    let mut out = Vec::new();
    let mut rest = html;
    while out.len() < limit {
        let Some(pos) = rest.find("data-mp3=\"") else {
            break;
        };
        let mut block_start = pos.saturating_sub(240);
        while block_start > 0 && !rest.is_char_boundary(block_start) {
            block_start -= 1;
        }
        let mut block_end = (pos + 900).min(rest.len());
        while block_end < rest.len() && !rest.is_char_boundary(block_end) {
            block_end += 1;
        }
        let block = &rest[block_start..block_end];
        let after = &rest[pos + "data-mp3=\"".len()..];
        let Some(url_end) = after.find('"') else {
            break;
        };
        let mp3_raw = after[..url_end].trim();
        let stream_url = if mp3_raw.starts_with("http") {
            mp3_raw.to_string()
        } else if mp3_raw.starts_with('/') {
            format!("https://sefon.pro{mp3_raw}")
        } else {
            rest = &after[url_end + 1..];
            continue;
        };

        let artist = extract_between_class(block, "artist_name")
            .unwrap_or_else(|| "Неизвестный исполнитель".to_string());
        let title = extract_between_class(block, "song_name").unwrap_or_default();
        rest = &after[url_end + 1..];
        if title.is_empty() {
            continue;
        }
        let id_hash = format!("{:x}", crc_simple(stream_url.as_bytes()));
        out.push(MusicTrack {
            id: format!("sf:{id_hash}"),
            title: title.clone(),
            artist: artist.clone(),
            genre: "Поток".to_string(),
            file_name: format!("{artist} - {title}.mp3"),
            audio_format: "MP3".to_string(),
            bitrate_kbps: 320,
            sample_rate_hz: 44_100,
            reason_label: "Sefon MP3".to_string(),
            stream_url,
            source_provider: "Sefon".to_string(),
            ..Default::default()
        });
    }
    out
}

fn extract_between_class(html: &str, class_name: &str) -> Option<String> {
    let idx = html.find(class_name)?;
    let after = &html[idx + class_name.len()..];
    let gt = after.find('>')?;
    let body = &after[gt + 1..];
    let end = body.find("</")?;
    let cleaned = strip_html_tags(&decode_html_basic(&body[..end])).trim().to_string();
    if cleaned.is_empty() { None } else { Some(cleaned) }
}

fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for c in raw.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

fn decode_html_basic(raw: &str) -> String {
    raw.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn crc_simple(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}
