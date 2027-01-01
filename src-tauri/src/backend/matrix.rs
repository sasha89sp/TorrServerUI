//! Real TorrServer MatriX HTTP client & live host telemetry sampler.

use std::time::{Duration, Instant};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub use crate::backend::telemetry::{
    sample_telemetry, sample_telemetry_bundle, spawn_telemetry_loop, LiveTelemetryPayload,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatrixProbeResult {
    pub online: bool,
    pub url: String,
    pub version: String,
    pub ping_ms: u64,
    pub active_torrents: usize,
    pub error: Option<String>,
}

fn fast_local_url(base_url: &str) -> (String, bool) {
    let trimmed = base_url.trim().trim_end_matches('/');
    let norm = if let Some(rest) = trimmed.strip_prefix("http://localhost:") {
        format!("http://127.0.0.1:{rest}")
    } else if trimmed == "http://localhost" {
        "http://127.0.0.1".to_string()
    } else {
        trimmed.to_string()
    };
    let is_loopback = norm.starts_with("http://127.0.0.1") || norm.starts_with("http://[::1]");
    (norm, is_loopback)
}

pub async fn probe_matrix_with_totals(
    http: &Client,
    base_url: &str,
) -> (MatrixProbeResult, u64, u64, u64) {
    let (url, is_loopback) = fast_local_url(base_url);
    let t0 = Instant::now();
    let echo_url = format!("{url}/echo");
    let timeout_ms = if is_loopback { 900 } else { 1600 };
    match http.get(&echo_url).timeout(Duration::from_millis(timeout_ms)).send().await {
        Ok(resp) if resp.status().is_success() => {
            let ping_ms = t0.elapsed().as_millis() as u64;
            let version = resp.text().await.unwrap_or_default().trim().to_string();
            let (count, dl, ul, cache) = fetch_matrix_list_stats(http, &url).await;
            let probe = MatrixProbeResult {
                online: true,
                url,
                version: if version.is_empty() { "MatriX".to_string() } else { version },
                ping_ms,
                active_torrents: count,
                error: None,
            };
            (probe, dl, ul, cache)
        }
        Ok(resp) => (
            MatrixProbeResult {
                online: false,
                url,
                version: String::new(),
                ping_ms: t0.elapsed().as_millis() as u64,
                active_torrents: 0,
                error: Some(format!("HTTP {}", resp.status())),
            },
            0,
            0,
            0,
        ),
        Err(err) => (
            MatrixProbeResult {
                online: false,
                url,
                version: String::new(),
                ping_ms: 0,
                active_torrents: 0,
                error: Some(err.to_string()),
            },
            0,
            0,
            0,
        ),
    }
}

pub async fn probe_matrix(http: &Client, base_url: &str) -> MatrixProbeResult {
    probe_matrix_with_totals(http, base_url).await.0
}

pub async fn list_torrents(http: &Client, base_url: &str) -> Result<Vec<Value>, String> {
    let (norm, is_loopback) = fast_local_url(base_url);
    let endpoint = format!("{norm}/torrents");
    let timeout_ms = if is_loopback { 1800 } else { 5000 };
    let resp = http
        .post(&endpoint)
        .json(&json!({ "action": "list" }))
        .timeout(Duration::from_millis(timeout_ms))
        .send()
        .await
        .map_err(|e| format!("MatriX request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("MatriX /torrents returned HTTP {}", resp.status()));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid MatriX JSON: {e}"))?;
    let arr = val.as_array().cloned().unwrap_or_default();
    Ok(arr.into_iter().map(matrix_item_to_media_row).collect())
}

/// Returns `true` only when MatriX responds cleanly and has no active transfer speeds or peers.
pub async fn is_matrix_idle(http: &Client, base_url: &str) -> bool {
    let endpoint = format!("{}/torrents", base_url.trim_end_matches('/'));
    let Ok(resp) = http
        .post(&endpoint)
        .json(&json!({ "action": "list" }))
        .timeout(Duration::from_secs(2))
        .send()
        .await
    else {
        return false;
    };
    if !resp.status().is_success() {
        return false;
    }
    let Ok(val) = resp.json::<Value>().await else {
        return false;
    };
    let Some(arr) = val.as_array() else {
        return false;
    };
    !arr.iter().any(|item| {
        let dl = item.get("download_speed").and_then(Value::as_f64).unwrap_or(0.0);
        let ul = item.get("upload_speed").and_then(Value::as_f64).unwrap_or(0.0);
        let peers = item.get("active_peers").and_then(Value::as_u64).unwrap_or(0);
        let stat = item.get("stat_string").and_then(Value::as_str).unwrap_or("");
        dl > 1024.0
            || ul > 1024.0
            || peers > 0
            || matches!(stat, "Torrent working" | "Torrent getting info" | "Torrent preload")
    })
}

pub async fn add_torrent(
    http: &Client,
    base_url: &str,
    link: &str,
    title: &str,
    poster: &str,
    category: &str,
) -> Result<Value, String> {
    let endpoint = format!("{}/torrents", base_url.trim_end_matches('/'));
    let payload = json!({
        "action": "add",
        "link": link.trim(),
        "title": title.trim(),
        "poster": poster.trim(),
        "category": category.trim(),
        "save_to_db": true
    });
    let resp = http
        .post(&endpoint)
        .json(&payload)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("MatriX add failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("MatriX returned HTTP {}", resp.status()));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid MatriX add JSON: {e}"))?;
    Ok(matrix_item_to_media_row(val))
}

pub async fn remove_torrent(http: &Client, base_url: &str, hash: &str) -> Result<(), String> {
    let endpoint = format!("{}/torrents", base_url.trim_end_matches('/'));
    let resp = http
        .post(&endpoint)
        .json(&json!({ "action": "rem", "hash": hash.trim() }))
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .map_err(|e| format!("MatriX remove failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("MatriX returned HTTP {}", resp.status()));
    }
    Ok(())
}

pub fn build_stream_url(base_url: &str, hash: &str, file_index: usize) -> String {
    let clean = base_url.trim_end_matches('/');
    format!("{clean}/stream?link={}&index={}&play", hash.trim(), file_index.max(1))
}

pub fn matrix_item_to_media_row(item: Value) -> Value {
    let hash = item
        .get("hash")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_lowercase();
    let raw_title = item
        .get("title")
        .or_else(|| item.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("Без названия");
    let (clean, year_opt) = torrserver_core::clean_media_title(raw_title);
    let size_bytes = item.get("torrent_size").and_then(|v| v.as_u64()).unwrap_or(0);
    let size_gb = (size_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
    let seeds = item
        .get("connected_seeders")
        .or_else(|| item.get("seeders"))
        .or_else(|| item.get("seeds"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let peers = item
        .get("active_peers")
        .or_else(|| item.get("total_peers"))
        .or_else(|| item.get("peers"))
        .and_then(|v| v.as_u64())
        .unwrap_or(seeds);
    let poster_url = item
        .get("poster")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
        .map(|s| s.to_string());
    let raw_ts = item.get("timestamp").and_then(|v| v.as_i64()).unwrap_or(0);
    let date_ts_ms = if raw_ts <= 0 {
        0
    } else if raw_ts > 10_000_000_000 {
        raw_ts
    } else {
        raw_ts.saturating_mul(1000)
    };
    let dl_bps = item.get("download_speed").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let ul_bps = item.get("upload_speed").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let loaded = item.get("loaded_size").and_then(|v| v.as_u64()).unwrap_or(0);
    let progress = if size_bytes > 0 {
        (((loaded as f64 / size_bytes as f64) * 1000.0).round() / 10.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let lower = raw_title.to_lowercase();
    let quality = if lower.contains("2160p") || lower.contains("4k") {
        "2160p"
    } else if lower.contains("1080p") {
        "1080p"
    } else if lower.contains("720p") {
        "720p"
    } else {
        "HD"
    };
    let hdr = if lower.contains("dv") || lower.contains("dolby vision") {
        "DV"
    } else if lower.contains("hdr") {
        "HDR10"
    } else {
        "SDR"
    };
    let all_files: Vec<String> = item
        .get("file_stats")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|f| f.get("path").and_then(|p| p.as_str()).map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let has_video_file = all_files.iter().any(|p| {
        let pl = p.to_ascii_lowercase();
        [
            ".mkv", ".mp4", ".avi", ".mov", ".m2ts", ".ts", ".wmv", ".webm", ".flv", ".iso",
            ".vob", ".mpg", ".mpeg", ".m4v",
        ]
        .iter()
        .any(|ext| pl.ends_with(ext))
    });
    let has_audio_file = all_files.iter().any(|p| {
        let pl = p.to_ascii_lowercase();
        [
            ".mp3", ".flac", ".wav", ".m4a", ".ogg", ".ape", ".wv", ".alac", ".cue", ".aac",
            ".opus", ".wma",
        ]
        .iter()
        .any(|ext| pl.ends_with(ext))
    });
    let has_va_prefix = lower.starts_with("va ") || lower.contains(" va ");
    let is_music_title = torrserver_core::genres::is_likely_non_video_release(raw_title)
        || has_va_prefix
        || [
            "[flac]", "flac", "[mp3]", "mp3", "lossless", "discography", "дискография",
            "va -", "va-", "100 hits", "hits (", "хитов ", "classic rock",
            "russian rock", "the best", "best of", "greatest hits", "pt.", "vol.",
            "авторадио", "avtoradio", "autoradio", "disco90", "radio90", "русский хит", "music 100", "new rap", "альбом", "сборник",
            "soundtrack", "320 kbps", "kbps", "vinyl", "дискотека авария", "музыка ",
        ]
        .iter()
        .any(|k| lower.contains(k));
    let row_type = if !has_video_file && has_audio_file {
        if all_files.len() > 1 { "Альбом" } else { "Трек" }
    } else if all_files.is_empty() && is_music_title {
        if lower.contains("альбом")
            || lower.contains("discography")
            || lower.contains("дискография")
            || lower.contains("hits")
            || lower.contains("the best")
            || lower.contains("best of")
            || lower.contains("сборник")
            || has_va_prefix
            || lower.contains("va -")
            || lower.contains("pt.")
            || lower.contains("russian rock")
            || lower.contains("classic rock")
        {
            "Альбом"
        } else {
            "Трек"
        }
    } else if lower.contains("s0") || lower.contains("сезон") {
        "Сериал"
    } else {
        "Фильм"
    };
    let files: Vec<String> = all_files.into_iter().take(24).collect();
    let poster_code: String = clean
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();

    json!({
        "id": format!("mtx-{hash}"),
        "title": if clean.is_empty() { raw_title } else { clean.as_str() },
        "year": year_opt.unwrap_or(0),
        "type": row_type,
        "raw_name": raw_title,
        "studio": "MatriX",
        "tracker": "TorrServer",
        "playlist": item.get("category").and_then(|v| v.as_str()).unwrap_or("Мой"),
        "quality": quality,
        "hdr": hdr,
        "kp": Value::Null,
        "imdb": Value::Null,
        "seeds": seeds,
        "leechers": peers.saturating_sub(seeds),
        "peers": peers,
        "size_gb": (size_gb * 100.0).round() / 100.0,
        "downloaded_gb": ((loaded as f64 / (1024.0 * 1024.0 * 1024.0)) * 100.0).round() / 100.0,
        "speed_dl_mb": ((dl_bps / (1024.0 * 1024.0)) * 10.0).round() / 10.0,
        "speed_ul_mb": ((ul_bps / (1024.0 * 1024.0)) * 10.0).round() / 10.0,
        "progress": progress,
        "ratio": 1.0,
        "eta": if progress >= 100.0 { "Готово" } else { "Поток" },
        "status": if loaded == 0 && dl_bps <= 1024.0 {
            "В сети"
        } else if dl_bps > 1024.0 {
            "Загрузка"
        } else if progress >= 99.9 {
            if seeds > 0 || ul_bps > 1024.0 { "Раздача (Кэш)" } else { "Кэш (Готово)" }
        } else {
            "Кэш"
        },
        "date_ts": date_ts_ms,
        "in_lib": false,
        "watched": false,
        "resume": "",
        "opens": 0,
        "poster_tint": "56, 189, 248",
        "poster_code": if poster_code.is_empty() { "AX".to_string() } else { poster_code },
        "poster_url": poster_url,
        "infohash": hash,
        "note": "",
        "files": files,
        "description": format!("Загружено напрямую из TorrServer MatriX ({hash})."),
    })
}

pub async fn get_torrent_info(http: &Client, base_url: &str, hash: &str) -> Result<Value, String> {
    let endpoint = format!("{}/torrents", base_url.trim_end_matches('/'));
    let resp = http
        .post(&endpoint)
        .json(&json!({ "action": "get", "hash": hash.trim() }))
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .map_err(|e| format!("MatriX get info failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("MatriX returned HTTP {}", resp.status()));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid MatriX JSON: {e}"))?;
    Ok(matrix_item_to_media_row(val))
}

pub async fn upload_torrent_file(
    http: &Client,
    base_url: &str,
    file_path: &std::path::Path,
    title: &str,
    category: &str,
) -> Result<Value, String> {
    let file_bytes = std::fs::read(file_path)
        .map_err(|e| format!("Не удалось прочитать .torrent файл: {e}"))?;
    let file_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("upload.torrent");
    upload_torrent_bytes(http, base_url, &file_bytes, file_name, title, category).await
}

pub async fn upload_torrent_bytes(
    http: &Client,
    base_url: &str,
    file_bytes: &[u8],
    file_name: &str,
    title: &str,
    category: &str,
) -> Result<Value, String> {
    let boundary = format!("----AsrXBoundary{}", chrono::Utc::now().timestamp_millis());
    let mut body: Vec<u8> = Vec::with_capacity(file_bytes.len() + 1024);
    let append_field = |buf: &mut Vec<u8>, name: &str, value: &str| {
        buf.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        buf.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes(),
        );
    };
    append_field(&mut body, "save", "true");
    if !title.trim().is_empty() {
        append_field(&mut body, "title", title.trim());
    }
    if !category.trim().is_empty() {
        append_field(&mut body, "category", category.trim());
    }
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\nContent-Type: application/x-bittorrent\r\n\r\n",
            file_name.replace('"', "_")
        )
        .as_bytes(),
    );
    body.extend_from_slice(file_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let endpoint = format!("{}/torrent/upload", base_url.trim_end_matches('/'));
    let resp = http
        .post(&endpoint)
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("MatriX upload failed: {e}"))?;
    if !resp.status().is_success() {
        let code = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("MatriX upload HTTP {code}: {}", text.trim()));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid MatriX upload JSON: {e}"))?;
    Ok(matrix_item_to_media_row(val))
}

async fn fetch_matrix_list_stats(http: &Client, base_url: &str) -> (usize, u64, u64, u64) {
    let endpoint = format!("{}/torrents", base_url.trim_end_matches('/'));
    let Ok(resp) = http
        .post(&endpoint)
        .json(&json!({ "action": "list" }))
        .timeout(Duration::from_secs(3))
        .send()
        .await
    else {
        return (0, 0, 0, 0);
    };
    if !resp.status().is_success() {
        return (0, 0, 0, 0);
    }
    let Ok(val) = resp.json::<Value>().await else {
        return (0, 0, 0, 0);
    };
    let Some(arr) = val.as_array() else {
        return (0, 0, 0, 0);
    };
    let mut dl: u64 = 0;
    let mut ul: u64 = 0;
    let mut cache: u64 = 0;
    for item in arr {
        let d = item.get("download_speed").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let u = item.get("upload_speed").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let c = item
            .get("loaded_size")
            .or_else(|| item.get("preload_size"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        dl = dl.saturating_add(d.max(0.0) as u64);
        ul = ul.saturating_add(u.max(0.0) as u64);
        cache = cache.saturating_add(c);
    }
    (arr.len(), dl, ul, cache)
}
