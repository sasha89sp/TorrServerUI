//! Multi-provider keyless music search orchestrator honoring `music_settings.json`
//! (toggles, drag-and-drop priority order, custom URL template, and bundled `yt-dlp`).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use reqwest::Client;
use serde_json::Value;
use tokio::task::JoinSet;
use torrserver_core::{
    music_query_track_relevance, percent_encode_basic, track_dedup_key, MusicProviderId,
    MusicProviderSettings,
};

use crate::backend::music_resolve::{
    find_ytdlp_exe, make_music_row, search_soundcloud, search_youtube_music, ytdlp_search,
};

const HITMOTOP_MIRRORS: &[&str] = &[
    "https://rus.hitmotop.com",
    "https://eu.hitmotop.com",
    "https://hitmo.top",
];
const SEFON_MIRRORS: &[&str] = &["https://sefon.pro", "https://sefon.me"];
const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn find_attr_value<'a>(haystack: &'a str, attr: &str) -> Option<(usize, &'a str, usize)> {
    let single = format!("{attr}='");
    let double = format!("{attr}=\"");
    let (pos, q_char, prefix_len) = match (haystack.find(&single), haystack.find(&double)) {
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

fn decode_basic(raw: &str) -> String {
    raw.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn strip_tags(raw: &str) -> String {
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

fn extract_class_text(html: &str, class_name: &str) -> Option<String> {
    let idx = html.find(class_name)?;
    let after = &html[idx + class_name.len()..];
    let gt = after.find('>')?;
    let body = &after[gt + 1..];
    let end = body.find("</")?;
    let cleaned = strip_tags(&decode_basic(&body[..end])).trim().to_string();
    if cleaned.is_empty() { None } else { Some(cleaned) }
}

fn is_seo_music_spam(artist: &str, title: &str) -> bool {
    let t = title.trim();
    let a = artist.trim();
    if t.chars().count() > 68 {
        return true;
    }
    let hay = format!("{} {}", a.to_lowercase(), t.to_lowercase());
    const SPAM_KEYWORDS: &[&str] = &[
        "хитовый чел",
        "домашние хиты",
        "ровный фон",
        "русские хиты 2026",
        "трек для вечеринки",
        "русские танцевальные новинки",
        "ночные хиты",
        "дип хаус для",
        "в спортзал",
        "для пробежки",
        "фоновая музыка",
        "музыка в машину",
        "музыкальные новинки",
        "сборник лучших",
    ];
    SPAM_KEYWORDS.iter().any(|kw| hay.contains(kw))
}

async fn search_hitmotop(http: &Client, query: &str, limit: usize) -> Result<Vec<Value>, String> {
    let q = percent_encode_basic(query);
    let mut last_err = String::new();
    for base in HITMOTOP_MIRRORS {
        let resp = match http
            .get(format!("{base}/search?q={q}"))
            .header("User-Agent", BROWSER_UA)
            .header("Referer", format!("{base}/"))
            .timeout(Duration::from_secs(5))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => { last_err = format!("HTTP {}", r.status()); continue; }
            Err(e) => { last_err = e.to_string(); continue; }
        };
        let html = resp.text().await.unwrap_or_default();
        let mut out = Vec::new();
        let mut rest = html.as_str();
        while out.len() < limit {
            let Some((_, raw_attr, adv)) = find_attr_value(rest, "data-musmeta") else { break; };
            rest = &rest[adv..];
            let Ok(v) = serde_json::from_str::<Value>(&decode_basic(raw_attr)) else { continue; };
            let url = v.get("url").and_then(Value::as_str).unwrap_or("").trim();
            let title = v.get("title").and_then(Value::as_str).unwrap_or("").trim();
            let artist = v.get("artist").and_then(Value::as_str).unwrap_or("Hitmotop").trim();
            if !url.starts_with("http") || title.is_empty() || is_seo_music_spam(artist, title) { continue; }
            let cover = v.get("img").and_then(Value::as_str).filter(|u| u.starts_with("http")).unwrap_or("");
            let id = format!("hm-{:x}", fnv1a(url.as_bytes()));
            out.push(make_music_row(id, title, artist, "Hitmotop", "MP3", 320, 0, "Hitmotop", url, cover, "56, 189, 248", out.len()));
        }
        if !out.is_empty() { return Ok(out); }
    }
    if last_err.is_empty() { Ok(Vec::new()) } else { Err(last_err) }
}

async fn search_sefon(http: &Client, query: &str, limit: usize) -> Result<Vec<Value>, String> {
    let q = percent_encode_basic(query);
    let mut last_err = String::new();
    for base in SEFON_MIRRORS {
        let resp = match http
            .get(format!("{base}/search/{q}/"))
            .header("User-Agent", BROWSER_UA)
            .header("Referer", format!("{base}/"))
            .timeout(Duration::from_secs(7))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => { last_err = format!("HTTP {}", r.status()); continue; }
            Err(e) => { last_err = e.to_string(); continue; }
        };
        let html = resp.text().await.unwrap_or_default();
        let mut out = Vec::new();
        let mut rest = html.as_str();
        while out.len() < limit {
            let Some((pos, raw_attr, adv)) = find_attr_value(rest, "data-mp3") else { break; };
            let mut b0 = pos.saturating_sub(240);
            while b0 > 0 && !rest.is_char_boundary(b0) { b0 -= 1; }
            let mut b1 = (pos + 900).min(rest.len());
            while b1 < rest.len() && !rest.is_char_boundary(b1) { b1 += 1; }
            let block = &rest[b0..b1];
            rest = &rest[adv..];
            let raw_u = raw_attr.trim();
            let stream_url = if raw_u.starts_with("http") {
                raw_u.to_string()
            } else if raw_u.starts_with('/') {
                format!("{base}{raw_u}")
            } else {
                continue;
            };
            let Some(title) = extract_class_text(block, "song_name") else { continue; };
            let artist = extract_class_text(block, "artist_name").unwrap_or_else(|| "Sefon".to_string());
            if is_seo_music_spam(&artist, &title) { continue; }
            let id = format!("sf-{:x}", fnv1a(stream_url.as_bytes()));
            out.push(make_music_row(id, &title, &artist, "Sefon", "MP3", 320, 0, "Sefon", &stream_url, "", "96, 165, 250", out.len()));
        }
        if !out.is_empty() { return Ok(out); }
    }
    if last_err.is_empty() { Ok(Vec::new()) } else { Err(last_err) }
}

async fn search_audius(http: &Client, query: &str, limit: usize) -> Result<Vec<Value>, String> {
    let q_enc = percent_encode_basic(query);
    let mut last_err = String::new();
    for host in ["https://api.audius.co", "https://discoveryprovider.audius.co"] {
        let url = format!("{host}/v1/tracks/search?query={q_enc}&app_name=AsrX");
        let resp = match http.get(&url).timeout(Duration::from_secs(4)).send().await {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                last_err = format!("Audius HTTP {}", r.status());
                continue;
            }
            Err(e) => {
                last_err = e.to_string();
                continue;
            }
        };
        let Ok(val) = resp.json::<Value>().await else {
            last_err = "Audius JSON".to_string();
            continue;
        };
        let mut out = Vec::new();
        if let Some(arr) = val.get("data").and_then(Value::as_array) {
            for item in arr.iter().take(limit) {
                let Some(id) = item.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) else { continue; };
                let title = item.get("title").and_then(Value::as_str).unwrap_or("").trim();
                if title.is_empty() { continue; }
                let artist = item.pointer("/user/name").and_then(Value::as_str).unwrap_or("Audius").trim();
                let dur = item.get("duration").and_then(Value::as_u64).unwrap_or(0);
                let cover = item.pointer("/artwork/480x480").or_else(|| item.pointer("/artwork/150x150")).and_then(Value::as_str).unwrap_or("");
                let stream_url = format!("{host}/v1/tracks/{id}/stream?app_name=AsrX");
                out.push(make_music_row(format!("aud-{id}"), title, artist, "Audius", "MP3", 320, dur, "Audius", &stream_url, cover, "192, 132, 252", out.len()));
            }
        }
        return Ok(out);
    }
    Err(if last_err.is_empty() { "Audius unavailable".to_string() } else { last_err })
}

async fn search_archive(http: &Client, query: &str, limit: usize) -> Result<Vec<Value>, String> {
    let q_expr = format!("mediatype:(audio) AND ({query})");
    let url = format!(
        "https://archive.org/advancedsearch.php?q={}&fl[]=identifier,title,creator&rows={}&output=json",
        percent_encode_basic(&q_expr),
        limit.clamp(1, 10)
    );
    let resp = http.get(&url).timeout(Duration::from_secs(7)).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() { return Err(format!("Archive HTTP {}", resp.status())); }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    if let Some(docs) = val.pointer("/response/docs").and_then(Value::as_array) {
        for doc in docs.iter().take(limit) {
            let Some(ident) = doc.get("identifier").and_then(Value::as_str).filter(|s| !s.is_empty()) else { continue; };
            let title = doc.get("title").and_then(Value::as_str).unwrap_or(ident).trim();
            let artist = doc.get("creator").and_then(Value::as_str).unwrap_or("Internet Archive").trim();
            out.push(make_music_row(
                format!("ia-{ident}"),
                title,
                artist,
                "Internet Archive",
                "MP3",
                192,
                0,
                "Archive",
                &format!("archive-resolve://{ident}"),
                "",
                "148, 163, 184",
                out.len(),
            ));
        }
    }
    Ok(out)
}

fn parse_generic_mp3(html: &str, origin: &str, prov: &str, prefix: &str, limit: usize) -> Vec<Value> {
    let mut out = Vec::new();
    for marker in ["data-url=\"", "data-mp3=\"", "href=\""] {
        let mut rest = html;
        while out.len() < limit {
            let Some(pos) = rest.find(marker) else { break; };
            let after = &rest[pos + marker.len()..];
            let Some(end) = after.find('"') else { break; };
            let raw = after[..end].trim();
            rest = &after[end + 1..];
            let low = raw.to_ascii_lowercase();
            if !(low.contains(".mp3") || low.contains(".m4a") || low.contains(".ogg")) { continue; }
            let stream_url = if raw.starts_with("http") {
                raw.to_string()
            } else if raw.starts_with('/') && !origin.is_empty() {
                format!("{origin}{raw}")
            } else {
                continue;
            };
            let fallback = raw
                .rsplit('/')
                .next()
                .unwrap_or("track")
                .split('?')
                .next()
                .unwrap_or("track")
                .replace(['_', '-'], " ")
                .replace(".mp3", "")
                .replace(".m4a", "")
                .replace(".ogg", "");
            let decoded = decode_basic(&fallback);
            let title_clean = decoded
                .split_whitespace()
                .map(|w| if w.eq_ignore_ascii_case("amp") { "&" } else { w })
                .collect::<Vec<_>>()
                .join(" ");
            let title = title_clean.trim();
            if title.is_empty() || out.iter().any(|r: &Value| r.get("stream_url").and_then(Value::as_str) == Some(stream_url.as_str())) {
                continue;
            }
            let id = format!("{prefix}-{:x}", fnv1a(stream_url.as_bytes()));
            out.push(make_music_row(id, title, prov, prov, "MP3", 256, 0, prov, &stream_url, "", "52, 211, 153", out.len()));
        }
        if !out.is_empty() { break; }
    }
    out
}

async fn search_drivemusic(http: &Client, query: &str, limit: usize) -> Result<Vec<Value>, String> {
    let url = format!("https://drivemusic.club/?do=search&subaction=search&story={}", percent_encode_basic(query));
    let resp = http
        .get(&url)
        .header("User-Agent", BROWSER_UA)
        .header("Referer", "https://drivemusic.club/")
        .timeout(Duration::from_secs(7))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() { return Err(format!("Drivemusic HTTP {}", resp.status())); }
    let html = resp.text().await.unwrap_or_default();
    Ok(parse_generic_mp3(&html, "https://drivemusic.club", "Drivemusic", "dm", limit))
}

async fn search_custom(http: &Client, name: &str, template: &str, query: &str, limit: usize) -> Result<Vec<Value>, String> {
    let tpl = template.trim();
    if !tpl.contains("{query}") || !(tpl.starts_with("http://") || tpl.starts_with("https://")) {
        return Err("Свой источник: нужен URL с {query}".to_string());
    }
    let prov = if name.trim().is_empty() { "Свой источник" } else { name.trim() };
    let url = tpl.replace("{query}", &percent_encode_basic(query));
    let resp = http.get(&url).timeout(Duration::from_secs(8)).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() { return Err(format!("{prov} HTTP {}", resp.status())); }
    let body = resp.text().await.unwrap_or_default();
    let trimmed = body.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            let arr = val.as_array().or_else(|| {
                ["data", "tracks", "items", "results"].iter().find_map(|k| val.get(*k).and_then(Value::as_array))
            });
            if let Some(items) = arr {
                let mut out = Vec::new();
                for (i, it) in items.iter().take(limit).enumerate() {
                    let s_url = ["url", "stream_url", "audio", "mp3"].iter().find_map(|k| it.get(*k).and_then(Value::as_str)).unwrap_or("");
                    let title = ["title", "name", "track"].iter().find_map(|k| it.get(*k).and_then(Value::as_str)).unwrap_or("");
                    if !s_url.starts_with("http") || title.trim().is_empty() { continue; }
                    let artist = ["artist", "author", "performer"].iter().find_map(|k| it.get(*k).and_then(Value::as_str)).unwrap_or(prov);
                    let cover = ["cover", "img", "artwork", "image"].iter().find_map(|k| it.get(*k).and_then(Value::as_str)).unwrap_or("");
                    out.push(make_music_row(format!("cu-{i}-{:x}", fnv1a(s_url.as_bytes())), title.trim(), artist.trim(), prov, "MP3", 256, 0, prov, s_url, cover, "76, 194, 255", i));
                }
                return Ok(out);
            }
        }
    }
    let origin = url.find("://").map(|i| {
        let rest = &url[i + 3..];
        let end = rest.find('/').unwrap_or(rest.len());
        &url[..i + 3 + end]
    }).unwrap_or("");
    Ok(parse_generic_mp3(&body, origin, prov, "cu", limit))
}

#[derive(Debug, Clone)]
pub struct ProviderDiag {
    pub provider: String,
    pub count: usize,
    pub error: Option<String>,
    pub ms: u64,
}

impl ProviderDiag {
    pub fn format_short(&self) -> String {
        match &self.error {
            Some(err) => {
                let short_e: String = err.chars().take(36).collect();
                format!("{}=err({short_e},{}ms)", self.provider, self.ms)
            }
            None => format!("{}={}({}ms)", self.provider, self.count, self.ms),
        }
    }
}

const DEAD_PROVIDER_COOLDOWN_SECS: i64 = 30 * 60;

fn cooldown_file_path(userdata_dir: &Path) -> std::path::PathBuf {
    userdata_dir.join("cache").join("music_provider_cooldowns.json")
}

fn provider_cooldowns(userdata_dir: &Path) -> &'static Mutex<HashMap<String, i64>> {
    static MAP: OnceLock<Mutex<HashMap<String, i64>>> = OnceLock::new();
    MAP.get_or_init(|| {
        let now = chrono::Utc::now().timestamp();
        let mut loaded: HashMap<String, i64> = std::fs::read_to_string(cooldown_file_path(userdata_dir))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        loaded.retain(|_, until| *until > now);
        Mutex::new(loaded)
    })
}

fn save_cooldowns(userdata_dir: &Path, map: &HashMap<String, i64>) {
    let p = cooldown_file_path(userdata_dir);
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec(map) {
        let _ = std::fs::write(p, bytes);
    }
}

fn is_provider_in_cooldown(userdata_dir: &Path, name: &str) -> bool {
    let now = chrono::Utc::now().timestamp();
    let Ok(mut guard) = provider_cooldowns(userdata_dir).lock() else {
        return false;
    };
    if let Some(&until) = guard.get(name) {
        if now < until {
            return true;
        }
        guard.remove(name);
        save_cooldowns(userdata_dir, &guard);
    }
    false
}

fn record_provider_outcome(userdata_dir: &Path, name: &str, err: Option<&str>) {
    let now = chrono::Utc::now().timestamp();
    let Ok(mut guard) = provider_cooldowns(userdata_dir).lock() else {
        return;
    };
    match err {
        None => {
            if guard.remove(name).is_some() {
                save_cooldowns(userdata_dir, &guard);
            }
        }
        Some(msg) => {
            let low = msg.to_ascii_lowercase();
            let hard_fail = low.contains("403")
                || low.contains("error sending request")
                || low.contains("dns");
            if hard_fail {
                guard.insert(name.to_string(), now + DEAD_PROVIDER_COOLDOWN_SECS);
                save_cooldowns(userdata_dir, &guard);
            }
        }
    }
}

pub async fn search_configured_providers_with_diag(
    http: &Client,
    userdata_dir: &Path,
    query: &str,
    limit: usize,
    ytdlp_enabled: bool,
    providers: &MusicProviderSettings,
) -> (Vec<Value>, Vec<ProviderDiag>) {
    let clean = query.trim();
    if clean.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let enabled = providers.ordered_enabled();
    if enabled.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let ytdlp_bin = if ytdlp_enabled { find_ytdlp_exe(userdata_dir) } else { None };
    let mut diags: Vec<ProviderDiag> = Vec::new();
    let mut set: JoinSet<(String, Result<Vec<Value>, String>, u64)> = JoinSet::new();

    for id in enabled {
        let cl = http.clone();
        let q = clean.to_string();
        let t0 = std::time::Instant::now();
        let check_cd = |lbl: &str, ds: &mut Vec<ProviderDiag>| -> bool {
            if is_provider_in_cooldown(userdata_dir, lbl) {
                ds.push(ProviderDiag {
                    provider: lbl.to_string(),
                    count: 0,
                    error: Some("cooldown_15m".to_string()),
                    ms: 0,
                });
                true
            } else {
                false
            }
        };
        match id {
            MusicProviderId::Hitmotop => {
                if !check_cd("Hitmotop", &mut diags) {
                    set.spawn(async move { ("Hitmotop".into(), search_hitmotop(&cl, &q, 10).await, t0.elapsed().as_millis() as u64) });
                }
            }
            MusicProviderId::Sefon => {
                if !check_cd("Sefon", &mut diags) {
                    set.spawn(async move { ("Sefon".into(), search_sefon(&cl, &q, 8).await, t0.elapsed().as_millis() as u64) });
                }
            }
            MusicProviderId::Audius => {
                if !check_cd("Audius", &mut diags) {
                    set.spawn(async move { ("Audius".into(), search_audius(&cl, &q, 10).await, t0.elapsed().as_millis() as u64) });
                }
            }
            MusicProviderId::SoundCloud => {
                if !check_cd("SoundCloud", &mut diags) {
                    set.spawn(async move { ("SoundCloud".into(), search_soundcloud(&cl, &q, 8).await, t0.elapsed().as_millis() as u64) });
                }
            }
            MusicProviderId::YouTubeMusic => {
                if !check_cd("YTM", &mut diags) {
                    set.spawn(async move { ("YTM".into(), search_youtube_music(&cl, &q, 8).await, t0.elapsed().as_millis() as u64) });
                }
            }
            MusicProviderId::Drivemusic => {
                if !check_cd("Drivemusic", &mut diags) {
                    set.spawn(async move { ("Drivemusic".into(), search_drivemusic(&cl, &q, 8).await, t0.elapsed().as_millis() as u64) });
                }
            }
            MusicProviderId::InternetArchive => {
                if !check_cd("Archive", &mut diags) {
                    set.spawn(async move { ("Archive".into(), search_archive(&cl, &q, 6).await, t0.elapsed().as_millis() as u64) });
                }
            }
            MusicProviderId::Custom => {
                let cname = providers.custom_name.clone();
                let ctpl = providers.custom_url_template.clone();
                let lbl = if cname.trim().is_empty() { "Custom".to_string() } else { cname.trim().to_string() };
                if !check_cd(&lbl, &mut diags) {
                    set.spawn(async move { (lbl, search_custom(&cl, &cname, &ctpl, &q, 10).await, t0.elapsed().as_millis() as u64) });
                }
            }
            MusicProviderId::YtDlp => {
                if let Some(ref bin) = ytdlp_bin {
                    let b = bin.clone();
                    set.spawn(async move { ("yt-dlp".into(), Ok(ytdlp_search(&b, &q, 6).await), t0.elapsed().as_millis() as u64) });
                }
            }
        }
    }

    let mut scored: Vec<(i32, Value)> = Vec::new();
    let mut alive_sources = HashSet::new();
    let started_at = std::time::Instant::now();
    let deadline = tokio::time::sleep(Duration::from_secs(6));
    let early_cutoff = tokio::time::sleep(Duration::from_millis(2400));
    tokio::pin!(deadline);
    tokio::pin!(early_cutoff);
    loop {
        if alive_sources.len() >= 2 && scored.len() >= 12 && started_at.elapsed() >= Duration::from_millis(2400) {
            break;
        }
        tokio::select! {
            _ = &mut deadline => break,
            _ = &mut early_cutoff, if alive_sources.len() >= 2 && scored.len() >= 12 => break,
            joined = set.join_next() => match joined {
                Some(Ok((prov, Ok(list), ms))) => {
                    record_provider_outcome(userdata_dir, &prov, None);
                    let raw_len = list.len();
                    if raw_len > 0 { alive_sources.insert(prov.clone()); }
                    diags.push(ProviderDiag { provider: prov, count: raw_len, error: None, ms });
                    for row in list {
                        let title = row.get("title").and_then(Value::as_str).unwrap_or("");
                        let artist = row.get("artist").and_then(Value::as_str).unwrap_or("");
                        if is_seo_music_spam(artist, title) { continue; }
                        let src = row.get("source").and_then(Value::as_str).unwrap_or("");
                        let rel = music_query_track_relevance(title, artist, "", clean);
                        let bonus = providers.priority_bonus(src);
                        scored.push((rel + bonus, row));
                    }
                }
                Some(Ok((prov, Err(err), ms))) => {
                    record_provider_outcome(userdata_dir, &prov, Some(&err));
                    diags.push(ProviderDiag { provider: prov, count: 0, error: Some(err), ms });
                }
                Some(Err(_)) => {}
                None => break,
            }
        }
    }
    set.abort_all();

    scored.sort_by(|a, b| b.0.cmp(&a.0));
    let cap_per_src = if alive_sources.len() >= 3 { (limit / 2).max(4) } else { limit };
    let mut src_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut seen = HashSet::new();
    let mut deferred = Vec::new();
    let mut out = Vec::new();
    for (_, row) in scored {
        let artist = row.get("artist").and_then(Value::as_str).unwrap_or("");
        let title = row.get("title").and_then(Value::as_str).unwrap_or("");
        let key = track_dedup_key(artist, title);
        if !key.is_empty() && !seen.insert(key) { continue; }
        let src = row.get("source").and_then(Value::as_str).unwrap_or("").to_string();
        let used = *src_counts.get(&src).unwrap_or(&0);
        if used < cap_per_src {
            src_counts.insert(src, used + 1);
            out.push(row);
            if out.len() >= limit { break; }
        } else {
            deferred.push(row);
        }
    }
    for row in deferred {
        if out.len() >= limit { break; }
        out.push(row);
    }
    (out, diags)
}

pub async fn search_configured_providers(
    http: &Client,
    userdata_dir: &Path,
    query: &str,
    limit: usize,
    ytdlp_enabled: bool,
    providers: &MusicProviderSettings,
) -> Vec<Value> {
    search_configured_providers_with_diag(http, userdata_dir, query, limit, ytdlp_enabled, providers)
        .await
        .0
}
