//! Real keyless Music backend for Tauri v2:
//! - Global/RU charts (Deezer API -> Apple Music RSS fallback)
//! - Direct track search (Deezer + Apple iTunes RU) with real cover art & preview stream URLs
//! - Wave builder respecting genre/language/vibe filters
//! - Offline track saving into `UserData/Downloads/Music/`

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use serde_json::{json, Value};

fn format_dur_mmss(secs: u64) -> String {
    let m = secs / 60;
    let s = secs % 60;
    format!("{m}:{s:02}")
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    let t = cleaned.trim();
    if t.is_empty() {
        "track".to_string()
    } else {
        t.chars().take(120).collect()
    }
}

fn deezer_track_to_row(item: &Value, idx: usize, source_label: &str) -> Option<Value> {
    let id_num = item.get("id")?.as_u64()?;
    let title = item.get("title")?.as_str()?.trim();
    if title.is_empty() {
        return None;
    }
    let artist = item
        .get("artist")
        .and_then(|a| a.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("Неизвестный")
        .trim();
    let album = item
        .get("album")
        .and_then(|a| a.get("title"))
        .and_then(Value::as_str)
        .unwrap_or("Сингл")
        .trim();
    let cover = item
        .get("album")
        .and_then(|a| a.get("cover_medium").or_else(|| a.get("cover")))
        .and_then(Value::as_str)
        .unwrap_or("");
    let preview = item
        .get("preview")
        .and_then(Value::as_str)
        .unwrap_or("");
    let duration_secs = item.get("duration").and_then(Value::as_u64).unwrap_or(180);
    let rank = item.get("rank").and_then(Value::as_u64).unwrap_or(0);
    let poster_code: String = artist
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();

    Some(json!({
        "id": format!("dz-{id_num}"),
        "title": title,
        "year": 2025,
        "type": "Трек",
        "raw_name": format!("{artist} - {title}"),
        "studio": source_label,
        "tracker": source_label,
        "playlist": "Музыка",
        "quality": "MP3",
        "hdr": "—",
        "kp": Value::Null,
        "imdb": Value::Null,
        "seeds": (rank / 1000).min(9999),
        "leechers": 0,
        "peers": (rank / 1000).min(9999),
        "size_gb": 0.01,
        "downloaded_gb": 0.0,
        "speed_dl_mb": 0.0,
        "speed_ul_mb": 0.0,
        "progress": 0,
        "ratio": 0.0,
        "eta": "—",
        "status": if preview.is_empty() { "Найден" } else { "Готов" },
        "date_ts": Utc::now().timestamp_millis() - (idx as i64) * 1000,
        "in_lib": false,
        "watched": false,
        "resume": "—",
        "opens": 0,
        "artist": artist,
        "album": album,
        "format": "MP3",
        "bitrate": 128,
        "duration": format_dur_mmss(duration_secs),
        "source": source_label,
        "stream_url": preview,
        "rgain": "—",
        "liked": false,
        "offline_state": "online",
        "poster_tint": "76, 194, 255",
        "poster_code": if poster_code.is_empty() { "MU".to_string() } else { poster_code },
        "poster_url": if cover.is_empty() { Value::Null } else { json!(cover) },
        "infohash": format!("dz-{id_num}"),
        "note": "",
        "files": [],
        "description": format!("{artist} — {title} · Альбом: {album} ({source_label})"),
    }))
}

fn itunes_track_to_row(item: &Value, idx: usize, source_label: &str) -> Option<Value> {
    let track_id = item.get("trackId")?.as_u64()?;
    let title = item.get("trackName")?.as_str()?.trim();
    if title.is_empty() {
        return None;
    }
    let artist = item
        .get("artistName")
        .and_then(Value::as_str)
        .unwrap_or("Неизвестный")
        .trim();
    let album = item
        .get("collectionName")
        .and_then(Value::as_str)
        .unwrap_or("Сингл")
        .trim();
    let cover = item
        .get("artworkUrl100")
        .and_then(Value::as_str)
        .map(|s| s.replace("100x100bb", "300x300bb"))
        .unwrap_or_default();
    let preview = item
        .get("previewUrl")
        .and_then(Value::as_str)
        .unwrap_or("");
    let dur_ms = item.get("trackTimeMillis").and_then(Value::as_u64).unwrap_or(180_000);
    let year = item
        .get("releaseDate")
        .and_then(Value::as_str)
        .and_then(|s| s.get(0..4))
        .and_then(|y| y.parse::<u16>().ok())
        .unwrap_or(2025);
    let poster_code: String = artist
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();

    Some(json!({
        "id": format!("it-{track_id}"),
        "title": title,
        "year": year,
        "type": "Трек",
        "raw_name": format!("{artist} - {title}"),
        "studio": source_label,
        "tracker": source_label,
        "playlist": "Музыка",
        "quality": "AAC",
        "hdr": "—",
        "kp": Value::Null,
        "imdb": Value::Null,
        "seeds": 100,
        "leechers": 0,
        "peers": 100,
        "size_gb": 0.01,
        "downloaded_gb": 0.0,
        "speed_dl_mb": 0.0,
        "speed_ul_mb": 0.0,
        "progress": 0,
        "ratio": 0.0,
        "eta": "—",
        "status": if preview.is_empty() { "Найден" } else { "Готов" },
        "date_ts": Utc::now().timestamp_millis() - (idx as i64) * 1000,
        "in_lib": false,
        "watched": false,
        "resume": "—",
        "opens": 0,
        "artist": artist,
        "album": album,
        "format": "AAC",
        "bitrate": 256,
        "duration": format_dur_mmss(dur_ms / 1000),
        "source": source_label,
        "stream_url": preview,
        "rgain": "—",
        "liked": false,
        "offline_state": "online",
        "poster_tint": "167, 139, 250",
        "poster_code": if poster_code.is_empty() { "IT".to_string() } else { poster_code },
        "poster_url": if cover.is_empty() { Value::Null } else { json!(cover) },
        "infohash": format!("it-{track_id}"),
        "note": "",
        "files": [],
        "description": format!("{artist} — {title} · Альбом: {album} ({source_label})"),
    }))
}

pub async fn fetch_music_charts(http: &Client, limit: usize) -> Result<Vec<Value>, String> {
    let lim = limit.clamp(10, 60);
    // 1. Deezer Global Top Chart (keyless)
    let dz_url = format!("https://api.deezer.com/chart/0/tracks?limit={lim}");
    if let Ok(resp) = http.get(&dz_url).timeout(Duration::from_secs(8)).send().await {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<Value>().await {
                if let Some(arr) = val.get("data").and_then(Value::as_array) {
                    let rows: Vec<Value> = arr
                        .iter()
                        .enumerate()
                        .filter_map(|(i, it)| deezer_track_to_row(it, i, "Deezer Chart"))
                        .collect();
                    if !rows.is_empty() {
                        return Ok(rows);
                    }
                }
            }
        }
    }

    // 2. Apple Music RU RSS fallback (keyless)
    let apple_url = format!("https://rss.applemarketingtools.com/api/v2/ru/music/most-played/{lim}/songs.json");
    if let Ok(resp) = http.get(&apple_url).timeout(Duration::from_secs(8)).send().await {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<Value>().await {
                if let Some(arr) = val
                    .get("feed")
                    .and_then(|f| f.get("results"))
                    .and_then(Value::as_array)
                {
                    let rows: Vec<Value> = arr
                        .iter()
                        .enumerate()
                        .filter_map(|(i, it)| {
                            let id = it.get("id")?.as_str()?;
                            let name = it.get("name")?.as_str()?;
                            let artist = it.get("artistName").and_then(Value::as_str).unwrap_or("—");
                            let cover = it.get("artworkUrl100").and_then(Value::as_str).unwrap_or("");
                            Some(json!({
                                "id": format!("ap-{id}"),
                                "title": name,
                                "year": 2025,
                                "type": "Трек",
                                "raw_name": format!("{artist} - {name}"),
                                "studio": "Apple RSS",
                                "tracker": "Apple RSS",
                                "playlist": "Музыка",
                                "quality": "AAC",
                                "hdr": "—",
                                "kp": Value::Null,
                                "imdb": Value::Null,
                                "seeds": 50,
                                "leechers": 0,
                                "peers": 50,
                                "size_gb": 0.01,
                                "downloaded_gb": 0.0,
                                "speed_dl_mb": 0.0,
                                "speed_ul_mb": 0.0,
                                "progress": 0,
                                "ratio": 0.0,
                                "eta": "—",
                                "status": "Чарт",
                                "date_ts": Utc::now().timestamp_millis() - (i as i64) * 1000,
                                "in_lib": false,
                                "watched": false,
                                "resume": "—",
                                "opens": 0,
                                "artist": artist,
                                "album": "Apple Music Top RU",
                                "format": "AAC",
                                "bitrate": 256,
                                "duration": "3:15",
                                "source": "Apple RSS",
                                "rgain": "—",
                                "liked": false,
                                "offline_state": "online",
                                "poster_tint": "244, 114, 182",
                                "poster_code": "AP",
                                "poster_url": if cover.is_empty() { Value::Null } else { json!(cover) },
                                "infohash": format!("ap-{id}"),
                                "note": "",
                                "files": [],
                                "description": format!("{artist} — {name} (Apple Music Top RU)"),
                            }))
                        })
                        .collect();
                    if !rows.is_empty() {
                        return Ok(rows);
                    }
                }
            }
        }
    }

    Err("Не удалось загрузить музыкальные чарты (проверьте интернет или прокси)".to_string())
}

pub async fn search_music_tracks(http: &Client, query: &str, limit: usize) -> Result<Vec<Value>, String> {
    let q = query.trim();
    if q.is_empty() {
        return fetch_music_charts(http, limit).await;
    }
    let lim = limit.clamp(5, 50);
    let mut rows = Vec::new();

    if let Ok(mut u) = url::Url::parse("https://api.deezer.com/search") {
        u.query_pairs_mut().append_pair("q", q).append_pair("limit", &lim.to_string());
        if let Ok(resp) = http.get(u).timeout(Duration::from_secs(8)).send().await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    if let Some(arr) = val.get("data").and_then(Value::as_array) {
                        for (i, it) in arr.iter().enumerate() {
                            if let Some(r) = deezer_track_to_row(it, i, "Deezer") {
                                rows.push(r);
                            }
                        }
                    }
                }
            }
        }
    }

    if rows.is_empty() {
        if let Ok(mut u) = url::Url::parse("https://itunes.apple.com/search") {
            u.query_pairs_mut()
                .append_pair("term", q)
                .append_pair("country", "ru")
                .append_pair("media", "music")
                .append_pair("entity", "song")
                .append_pair("limit", &lim.to_string());
            if let Ok(resp) = http.get(u).timeout(Duration::from_secs(8)).send().await {
                if resp.status().is_success() {
                    if let Ok(val) = resp.json::<Value>().await {
                        if let Some(arr) = val.get("results").and_then(Value::as_array) {
                            for (i, it) in arr.iter().enumerate() {
                                if let Some(r) = itunes_track_to_row(it, i, "iTunes RU") {
                                    rows.push(r);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(rows)
}

pub async fn build_wave_tracks(
    http: &Client,
    genre: &str,
    language: &str,
    vibe: &str,
    subgenre: &str,
) -> Result<Vec<Value>, String> {
    let mut parts: Vec<&str> = Vec::new();
    let g = genre.trim();
    if !g.is_empty() && g != "Все" {
        parts.push(g);
    }
    let sg = subgenre.trim();
    if !sg.is_empty() && sg != "Любой" {
        parts.push(sg);
    }
    let l = language.trim();
    if l.eq_ignore_ascii_case("Русский") {
        parts.push("русская музыка");
    } else if l.eq_ignore_ascii_case("Иностранный") {
        parts.push("hits");
    }
    let v = vibe.trim();
    if !v.is_empty() && v != "Любое" {
        parts.push(v);
    }
    let query = parts.join(" ");
    if query.is_empty() {
        fetch_music_charts(http, 35).await
    } else {
        search_music_tracks(http, &query, 35).await
    }
}

fn resolve_music_save_dir(userdata_dir: &Path) -> PathBuf {
    if let Ok(raw) = fs::read_to_string(userdata_dir.join("music_settings.json")) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            if let Some(custom) = val
                .get("music_dir")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let p = PathBuf::from(custom);
                if fs::create_dir_all(&p).is_ok() {
                    return p;
                }
            }
        }
    }
    userdata_dir.join("Downloads").join("Music")
}

pub async fn save_music_track_offline(
    http: &Client,
    userdata_dir: &Path,
    stream_url: &str,
    artist: &str,
    title: &str,
) -> Result<String, String> {
    let url = stream_url.trim();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("У трека нет прямой ссылки на аудиопоток".to_string());
    }
    let dir = resolve_music_save_dir(userdata_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("Не удалось создать папку Music: {e}"))?;
    let mut resp = http
        .get(url)
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(|e| format!("Ошибка скачивания трека: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Сервер вернул HTTP {}", resp.status()));
    }
    const MAX_AUDIO_BYTES: usize = 200 * 1024 * 1024;
    if let Some(cl) = resp.content_length() {
        if cl > MAX_AUDIO_BYTES as u64 {
            return Err(format!("Аудиофайл слишком большой ({} МБ > 200 МБ)", cl / (1024 * 1024)));
        }
    }
    let ct = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let url_low = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    let ext = if ct.contains("flac") || url_low.ends_with(".flac") {
        "flac"
    } else if ct.contains("mp4") || ct.contains("aac") || url_low.ends_with(".m4a") {
        "m4a"
    } else if ct.contains("opus") || url_low.ends_with(".opus") {
        "opus"
    } else if ct.contains("ogg") || url_low.ends_with(".ogg") {
        "ogg"
    } else if ct.contains("wav") || url_low.ends_with(".wav") {
        "wav"
    } else {
        "mp3"
    };
    let fname = format!("{} - {}.{ext}", sanitize_filename(artist), sanitize_filename(title));
    let target = dir.join(fname);
    let mut bytes = Vec::with_capacity(
        resp.content_length().unwrap_or(1024 * 1024).min(MAX_AUDIO_BYTES as u64) as usize,
    );
    while let Some(chunk) = resp.chunk().await.map_err(|e| format!("Ошибка чтения потока: {e}"))? {
        if bytes.len().saturating_add(chunk.len()) > MAX_AUDIO_BYTES {
            return Err("Превышен лимит размера аудиофайла (200 МБ)".to_string());
        }
        bytes.extend_from_slice(&chunk);
    }
    fs::write(&target, &bytes).map_err(|e| format!("Ошибка записи файла: {e}"))?;
    Ok(target.to_string_lossy().to_string())
}
