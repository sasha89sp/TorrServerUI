//! Real torrent search via configurable JacRed API / TorrServer mirrors with clean metadata.

use std::time::Duration;

use reqwest::Client;
use serde_json::{json, Value};

const DEFAULT_JACRED_MIRRORS: &[&str] = &[
    "https://jac.red",
    "https://ru.jac.black",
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

fn rutor_matrix_item_to_row(item: &Value, idx: usize) -> Value {
    let raw_title = item
        .get("Title")
        .or_else(|| item.get("title"))
        .or_else(|| item.get("Name"))
        .and_then(|v| v.as_str())
        .unwrap_or("Без названия");
    let (clean, year_opt) = torrserver_core::clean_media_title(raw_title);
    let magnet = item
        .get("Magnet")
        .or_else(|| item.get("magnet"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let infohash = item
        .get("Hash")
        .or_else(|| item.get("hash"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let h = extract_infohash(magnet);
            if h.is_empty() { format!("rt-{idx}") } else { h }
        });
    let seeds = item
        .get("Seed")
        .or_else(|| item.get("seed"))
        .or_else(|| item.get("Peers"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let peers = item
        .get("Peer")
        .or_else(|| item.get("peer"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let size_str = item
        .get("Size")
        .or_else(|| item.get("size"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let size_gb = item
        .get("SizeBytes")
        .and_then(|v| v.as_u64())
        .map(|b| b as f64 / 1_073_741_824.0)
        .unwrap_or_else(|| {
            let lower = size_str.to_lowercase().replace(',', ".");
            let num: f64 = lower
                .split_whitespace()
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0);
            if lower.contains("gb") || lower.contains("гб") {
                num
            } else if lower.contains("mb") || lower.contains("мб") {
                num / 1024.0
            } else {
                0.0
            }
        });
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
    let poster_code: String = clean
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();

    json!({
        "id": format!("srch-{infohash}"),
        "title": if clean.is_empty() { raw_title } else { clean.as_str() },
        "year": year_opt.unwrap_or(2025),
        "type": if lower.contains("s0") || lower.contains("сезон") { "Сериал" } else { "Фильм" },
        "raw_name": raw_title,
        "studio": "RuTor",
        "tracker": "RuTor (MatriX)",
        "playlist": "Поиск",
        "quality": quality,
        "hdr": if lower.contains("dv") { "DV" } else if lower.contains("hdr") { "HDR10" } else { "SDR" },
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
        "poster_tint": if seeds > 40 { "52, 211, 153" } else { "100, 116, 139" },
        "poster_code": if poster_code.is_empty() { "RT".to_string() } else { poster_code },
        "infohash": infohash,
        "note": "",
        "files": [],
        "description": format!("Источник: RuTor (MatriX) · {raw_title}"),
    })
}

pub async fn run_search(
    http: &Client,
    query: &str,
    custom_mirror: Option<&str>,
    api_key: Option<&str>,
    matrix_url: Option<&str>,
) -> Result<(Vec<Value>, String), String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok((Vec::new(), "empty".to_string()));
    }

    let mut mirrors: Vec<String> = Vec::new();
    if let Some(m) = custom_mirror {
        for part in m.split(',') {
            let m_clean = part.trim().trim_end_matches('/');
            if (m_clean.starts_with("http://") || m_clean.starts_with("https://"))
                && !mirrors.iter().any(|x| x == m_clean)
            {
                mirrors.push(m_clean.to_string());
            }
        }
    }
    for d in DEFAULT_JACRED_MIRRORS {
        if !mirrors.iter().any(|x| x == *d) {
            mirrors.push((*d).to_string());
        }
    }

    let mut seen_hashes = std::collections::HashSet::<String>::new();
    let mut rows: Vec<Value> = Vec::new();
    let mut sources: Vec<String> = Vec::new();
    let mut last_err = String::new();

    for mirror in mirrors {
        let Ok(mut endpoint) = url::Url::parse(&format!("{mirror}/api/v2.0/indexers/all/results")) else {
            continue;
        };
        endpoint.query_pairs_mut().append_pair("query", trimmed);
        if let Some(key) = api_key.map(str::trim).filter(|s| !s.is_empty()) {
            endpoint.query_pairs_mut().append_pair("apikey", key);
        }

        match http.get(endpoint).timeout(Duration::from_secs(7)).send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(json_val) = resp.json::<Value>().await {
                    let arr = json_val
                        .get("Results")
                        .and_then(|v| v.as_array())
                        .or_else(|| json_val.as_array())
                        .cloned()
                        .unwrap_or_default();
                    let mut added = 0usize;
                    for (i, it) in arr.iter().take(120).enumerate() {
                        let row = jacred_item_to_media_row(it, i);
                        let hash = row
                            .get("infohash")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_lowercase();
                        if !hash.is_empty() && seen_hashes.insert(hash) {
                            rows.push(row);
                            added += 1;
                        }
                    }
                    if added > 0 {
                        sources.push(mirror);
                        break;
                    }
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

    // Fallback or supplement with built-in MatriX RuTor search (/search?query=...)
    if let Some(mtx) = matrix_url.map(|s| s.trim().trim_end_matches('/')).filter(|s| !s.is_empty()) {
        if rows.len() < 15 {
            if let Ok(mut endpoint) = url::Url::parse(&format!("{mtx}/search")) {
                endpoint.query_pairs_mut().append_pair("query", trimmed);
                if let Ok(resp) = http.get(endpoint).timeout(Duration::from_secs(6)).send().await {
                    if resp.status().is_success() {
                        if let Ok(val) = resp.json::<Value>().await {
                            if let Some(arr) = val.as_array() {
                                let mut added = 0usize;
                                for (i, it) in arr.iter().take(60).enumerate() {
                                    let row = rutor_matrix_item_to_row(it, i);
                                    let hash = row
                                        .get("infohash")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("")
                                        .to_lowercase();
                                    if !hash.is_empty() && seen_hashes.insert(hash) {
                                        rows.push(row);
                                        added += 1;
                                    }
                                }
                                if added > 0 {
                                    sources.push("RuTor (MatriX)".to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if !rows.is_empty() || !sources.is_empty() {
        rows.sort_by(|a, b| {
            let sa = a.get("seeds").and_then(|v| v.as_u64()).unwrap_or(0);
            let sb = b.get("seeds").and_then(|v| v.as_u64()).unwrap_or(0);
            sb.cmp(&sa)
        });
        return Ok((rows, sources.join(" + ")));
    }

    Err(if last_err.is_empty() {
        "Зеркала поиска и RuTor (MatriX) недоступны".to_string()
    } else {
        last_err
    })
}
