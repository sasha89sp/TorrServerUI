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

const HITMOTOP_MIRRORS: &[&str] = &[
    "https://rus.hitmotop.com",
    "https://eu.hitmotop.com",
    "https://hitmo.top",
];

/// Keyless public MP3 search via Hitmotop mirrors (`data-musmeta` JSON).
pub async fn search_hitmotop_keyless(
    query: &str,
    limit: usize,
    proxy_url: Option<&str>,
) -> Result<Vec<MusicTrack>, String> {
    let clean = query.trim();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let client = web_music_http(proxy_url);
    let q_enc = percent_encode_basic(clean);
    let mut last_err = String::new();
    for base in HITMOTOP_MIRRORS {
        let url = format!("{base}/search?q={q_enc}");
        let resp = match client
            .get(&url)
            .header("Referer", format!("{base}/"))
            .header("Accept-Language", "ru-RU,ru;q=0.9,en;q=0.8")
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                last_err = if e.is_timeout() { "таймаут".to_string() } else { "нет связи".to_string() };
                continue;
            }
        };
        if !resp.status().is_success() {
            last_err = format!("HTTP {}", resp.status().as_u16());
            continue;
        }
        let html = match resp.text().await {
            Ok(h) => h,
            Err(_) => {
                last_err = "ошибка ответа".to_string();
                continue;
            }
        };
        let tracks = parse_hitmotop_html(&html, limit);
        if !tracks.is_empty() {
            return Ok(tracks);
        }
    }
    if last_err.is_empty() {
        Ok(Vec::new())
    } else {
        Err(last_err)
    }
}

fn find_attr_value<'a>(haystack: &'a str, attr: &str) -> Option<(usize, &'a str, usize)> {
    let single = format!("{attr}='");
    let double = format!("{attr}=\"");
    let pos_s = haystack.find(&single);
    let pos_d = haystack.find(&double);
    let (pos, q_char, prefix_len) = match (pos_s, pos_d) {
        (Some(s), Some(d)) if s <= d => (s, '\'', single.len()),
        (Some(_), Some(d)) => (d, '"', double.len()),
        (Some(s), None) => (s, '\'', single.len()),
        (None, Some(d)) => (d, '"', double.len()),
        (None, None) => return None,
    };
    let after = &haystack[pos + prefix_len..];
    let end = after.find(q_char)?;
    Some((pos, &after[..end], pos + prefix_len + end + 1))
}

fn parse_hitmotop_html(html: &str, limit: usize) -> Vec<MusicTrack> {
    let mut out = Vec::new();
    let mut rest = html;
    while out.len() < limit {
        let Some((_pos, raw_attr, advance)) = find_attr_value(rest, "data-musmeta") else {
            break;
        };
        let raw_json = decode_html_basic(raw_attr);
        rest = &rest[advance..];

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

const SEFON_MIRRORS: &[&str] = &["https://sefon.pro", "https://sefon.me"];

/// Keyless public MP3 search via Sefon mirrors (`sefon.pro`, `sefon.me`) HTML results.
pub async fn search_sefon_keyless(
    query: &str,
    limit: usize,
    proxy_url: Option<&str>,
) -> Result<Vec<MusicTrack>, String> {
    let clean = query.trim();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let client = web_music_http(proxy_url);
    let q_enc = percent_encode_basic(clean);
    let mut last_err = String::new();
    for base in SEFON_MIRRORS {
        let url = format!("{base}/search/{q_enc}/");
        let resp = match client
            .get(&url)
            .header("Referer", format!("{base}/"))
            .header("Accept-Language", "ru-RU,ru;q=0.9,en;q=0.8")
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                last_err = if e.is_timeout() { "таймаут".to_string() } else { "нет связи".to_string() };
                continue;
            }
        };
        if !resp.status().is_success() {
            last_err = format!("HTTP {}", resp.status().as_u16());
            continue;
        }
        let html = match resp.text().await {
            Ok(h) => h,
            Err(_) => {
                last_err = "ошибка ответа".to_string();
                continue;
            }
        };
        let tracks = parse_sefon_html(&html, base, limit);
        if !tracks.is_empty() {
            return Ok(tracks);
        }
    }
    if last_err.is_empty() {
        Ok(Vec::new())
    } else {
        Err(last_err)
    }
}

fn parse_sefon_html(html: &str, base: &str, limit: usize) -> Vec<MusicTrack> {
    let mut out = Vec::new();
    let mut rest = html;
    while out.len() < limit {
        let Some((pos, raw_attr, advance)) = find_attr_value(rest, "data-mp3") else {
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
        let mp3_raw = raw_attr.trim();
        let stream_url = if mp3_raw.starts_with("http") {
            mp3_raw.to_string()
        } else if mp3_raw.starts_with('/') {
            format!("{base}{mp3_raw}")
        } else {
            rest = &rest[advance..];
            continue;
        };

        let artist = extract_between_class(block, "artist_name")
            .unwrap_or_else(|| "Неизвестный исполнитель".to_string());
        let title = extract_between_class(block, "song_name").unwrap_or_default();
        rest = &rest[advance..];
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
