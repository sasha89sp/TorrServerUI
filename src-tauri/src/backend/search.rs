//! Real torrent search via configurable JacRed API / TorrServer mirrors with clean metadata.

use std::time::Duration;

use reqwest::Client;
use serde_json::{json, Value};

const DEFAULT_JACRED_MIRRORS: &[&str] = &[
    "https://jacred.xyz",
    "https://jr.maxvol.pro",
];

fn extract_infohash(raw: &str) -> String {
    let lower = raw.to_lowercase();
    if let Some(pos) = lower.find("btih:") {
        let slice = &lower[pos + 5..];
        let hash: String = slice.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        if hash.len() >= 32 {
            return hash;
        }
    }
    String::new()
}

fn jacred_item_to_media_row(item: &Value, idx: usize) -> Value {
    let raw_title = item.get("title").and_then(|v| v.as_str()).unwrap_or("Без названия");
    let (clean, year_opt) = torrserver_core::clean_media_title(raw_title);
    let magnet = item.get("magnet").and_then(|v| v.as_str()).unwrap_or("");
    let infohash = item
        .get("hash")
        .and_then(|v| v.as_str())
        .map(|s| s.to_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let h = extract_infohash(magnet);
            if h.is_empty() { format!("jr-{idx}") } else { h }
        });

    let size_bytes = item.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
    let size_gb = (size_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
    let seeds = item.get("sid").and_then(|v| v.as_u64()).unwrap_or(0);
    let peers = item.get("pir").and_then(|v| v.as_u64()).unwrap_or(0);
    let quality_num = item.get("quality").and_then(|v| v.as_u64()).unwrap_or(0);
    let lower = raw_title.to_lowercase();
    let quality = if quality_num >= 2160 || lower.contains("2160p") || lower.contains("4k") {
        "2160p"
    } else if quality_num >= 1080 || lower.contains("1080p") {
        "1080p"
    } else if quality_num >= 720 || lower.contains("720p") {
        "720p"
    } else {
        "HD"
    };
    let hdr = if lower.contains("dolby vision") || lower.contains(" dv ") {
        "DV"
    } else if lower.contains("hdr") {
        "HDR10"
    } else {
        "SDR"
    };
    let tracker = item
        .get("tracker")
        .and_then(|v| v.as_str())
        .unwrap_or("JacRed");
    let year = item
        .get("relased")
        .or_else(|| item.get("year"))
        .and_then(|v| v.as_u64())
        .map(|y| y as u16)
        .or(year_opt)
        .unwrap_or(2025);
    let media_type = if lower.contains("s0") || lower.contains("сезон") || lower.contains("серии") {
        "Сериал"
    } else {
        "Фильм"
    };
    let poster_code: String = clean
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();

    json!({
        "id": format!("srch-{infohash}"),
        "title": if clean.is_empty() { raw_title } else { clean.as_str() },
        "year": year,
        "type": media_type,
        "raw_name": raw_title,
        "studio": tracker,
        "tracker": tracker,
        "playlist": "Поиск",
        "quality": quality,
        "hdr": hdr,
        "kp": Value::Null,
        "imdb": Value::Null,
        "seeds": seeds,
        "leechers": peers,
        "peers": seeds + peers,
        "size_gb": (size_gb * 100.0).round() / 100.0,
        "downloaded_gb": 0.0,
        "speed_dl_mb": 0.0,
        "speed_ul_mb": 0.0,
        "progress": 0,
        "ratio": 0.0,
        "eta": "—",
        "status": if seeds > 0 { "Найдено" } else { "Нет сидов" },
        "date_ts": chrono::Utc::now().timestamp_millis(),
        "in_lib": false,
        "watched": false,
        "resume": "—",
        "opens": 0,
        "poster_tint": if seeds > 50 { "76, 194, 255" } else { "100, 116, 139" },
        "poster_code": if poster_code.is_empty() { "TR".to_string() } else { poster_code },
        "infohash": infohash,
        "note": "",
        "files": [],
        "description": format!("Источник: {tracker} · {raw_title}"),
    })
}

pub async fn run_search(
    http: &Client,
    query: &str,
    custom_mirror: Option<&str>,
) -> Result<(Vec<Value>, String), String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok((Vec::new(), "empty".to_string()));
    }

    let mut mirrors: Vec<String> = Vec::new();
    if let Some(m) = custom_mirror {
        let m_clean = m.trim().trim_end_matches('/');
        if m_clean.starts_with("http://") || m_clean.starts_with("https://") {
            mirrors.push(m_clean.to_string());
        }
    }
    for d in DEFAULT_JACRED_MIRRORS {
        if !mirrors.iter().any(|x| x == *d) {
            mirrors.push((*d).to_string());
        }
    }

    let mut last_err = String::new();
    for mirror in mirrors {
        let mut endpoint = url::Url::parse(&format!("{mirror}/api/v2.0/indexers/all/results"))
            .map_err(|e| e.to_string())?;
        endpoint.query_pairs_mut().append_pair("query", trimmed);

        match http.get(endpoint).timeout(Duration::from_secs(10)).send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(json_val) = resp.json::<Value>().await {
                    let arr = json_val
                        .get("Results")
                        .and_then(|v| v.as_array())
                        .or_else(|| json_val.as_array())
                        .cloned()
                        .unwrap_or_default();
                    let rows: Vec<Value> = arr
                        .iter()
                        .take(120)
                        .enumerate()
                        .map(|(i, it)| jacred_item_to_media_row(it, i))
                        .collect();
                    return Ok((rows, mirror));
                }
            }
            Ok(resp) => {
                last_err = format!("{mirror}: HTTP {}", resp.status());
            }
            Err(err) => {
                last_err = format!("{mirror}: {err}");
            }
        }
    }
    Err(if last_err.is_empty() {
        "Зеркала поиска недоступны".to_string()
    } else {
        last_err
    })
}
