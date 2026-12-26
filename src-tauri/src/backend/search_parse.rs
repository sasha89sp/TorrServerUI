//! JacRed and RuTor JSON payload parsing helpers (split from search.rs).

use std::collections::HashMap;
use std::time::Duration;

use chrono::{DateTime, Utc};
use reqwest::Client;
use serde_json::{json, Value};
use tokio::task::JoinSet;
use torrserver_core::{clean_media_title, extract_infohash_from_magnet, percent_encode_basic};

use crate::backend::search_rutor::extract_release_group;
use crate::backend::search::{build_jacred_endpoints, extract_host_label, JacRedEndpoint};

fn first_str<'a>(item: &'a Value, keys: &[&str]) -> &'a str {
    for k in keys {
        if let Some(s) = item.get(*k).and_then(Value::as_str) {
            let t = s.trim();
            if !t.is_empty() {
                return t;
            }
        }
    }
    ""
}

fn first_u64(item: &Value, keys: &[&str]) -> u64 {
    for k in keys {
        if let Some(v) = item.get(*k) {
            if let Some(n) = v.as_u64() {
                return n;
            }
            if let Some(n) = v.as_i64() {
                if n > 0 {
                    return n as u64;
                }
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<u64>() {
                    return n;
                }
            }
        }
    }
    0
}

fn first_f64(item: &Value, keys: &[&str]) -> Option<f64> {
    for k in keys {
        if let Some(v) = item.get(*k) {
            if let Some(n) = v.as_f64() {
                if n > 0.0 && n <= 10.0 {
                    return Some((n * 10.0).round() / 10.0);
                }
            } else if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().replace(',', ".").parse::<f64>() {
                    if n > 0.0 && n <= 10.0 {
                        return Some((n * 10.0).round() / 10.0);
                    }
                }
            }
        }
    }
    None
}

fn jacred_item_to_media_row(item: &Value, idx: usize) -> Value {
    let raw_title = first_str(item, &["title", "Title", "name"]);
    let title_src = if raw_title.is_empty() { "Без названия" } else { raw_title };
    let (clean, year_opt) = clean_media_title(title_src);
    let magnet = first_str(item, &["magnet", "MagnetUri", "magnetUri", "link"]);
    let raw_hash = first_str(item, &["hash", "infoHash", "InfoHash"]);
    let infohash = extract_infohash_from_magnet(magnet)
        .or_else(|| {
            if raw_hash.len() >= 32 && raw_hash.chars().all(|c| c.is_ascii_alphanumeric()) {
                Some(raw_hash.to_lowercase())
            } else {
                None
            }
        })
        .unwrap_or_else(|| format!("jr-{idx}"));

    let size_bytes = first_u64(item, &["size", "Size"]);
    let size_gb = (size_bytes as f64) / 1_073_741_824.0;
    let seeds = first_u64(item, &["sid", "Seeders", "seeders"]);
    let peers = first_u64(item, &["pir", "Peers", "peers", "Leechers"]);
    let quality_num = first_u64(item, &["quality"]);
    let lower = title_src.to_lowercase();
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
    let tracker_raw = first_str(item, &["tracker", "Tracker"]);
    let tracker = if tracker_raw.is_empty() { "JacRed" } else { tracker_raw };
    let year = first_u64(item, &["relased", "year"]) as u16;
    let year_final = if (1920..=2035).contains(&year) {
        year
    } else {
        year_opt.unwrap_or(2025)
    };
    let media_type = if lower.contains("s0") || lower.contains("сезон") || lower.contains("серии") {
        "Сериал"
    } else {
        "Фильм"
    };
    let create_time = first_str(item, &["createTime", "PublishDate", "publishDate"]);
    let date_ts_ms = DateTime::parse_from_rfc3339(create_time)
        .map(|dt| dt.timestamp_millis())
        .unwrap_or_else(|_| Utc::now().timestamp_millis() - (idx as i64) * 60_000);

    let info_obj = item.get("info").unwrap_or(&Value::Null);
    let kp_rating = first_f64(item, &["kp_rating", "rating_kp", "kpRating"])
        .or_else(|| first_f64(info_obj, &["kp_rating", "rating_kp", "kpRating"]));
    let imdb_rating = first_f64(item, &["imdb_rating", "rating_imdb", "imdbRating", "rating"])
        .or_else(|| first_f64(info_obj, &["imdb_rating", "rating_imdb", "imdbRating", "rating"]));

    let poster_code: String = clean
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();

    json!({
        "id": format!("srch-{infohash}"),
        "title": if clean.is_empty() { title_src } else { clean.as_str() },
        "year": year_final,
        "type": media_type,
        "raw_name": title_src,
        "studio": extract_release_group(title_src),
        "tracker": tracker,
        "playlist": "Поиск",
        "quality": quality,
        "hdr": hdr,
        "kp": kp_rating,
        "imdb": imdb_rating,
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
        "date_ts": date_ts_ms,
        "in_lib": false,
        "watched": false,
        "resume": "—",
        "opens": 0,
        "poster_tint": if seeds > 50 { "76, 194, 255" } else { "100, 116, 139" },
        "poster_code": if poster_code.is_empty() { "TR".to_string() } else { poster_code },
        "infohash": infohash,
        "magnet": magnet,
        "note": "",
        "files": [],
        "description": format!("Источник: {tracker} · {title_src}"),
    })
}

pub(crate) fn rutor_matrix_item_to_row(item: &Value, idx: usize) -> Value {
    let raw_title = first_str(item, &["Title", "title", "Name"]);
    let title_src = if raw_title.is_empty() { "Без названия" } else { raw_title };
    let (clean, year_opt) = clean_media_title(title_src);
    let magnet = first_str(item, &["Magnet", "magnet"]);
    let raw_hash = first_str(item, &["Hash", "hash"]);
    let infohash = if !raw_hash.is_empty() {
        raw_hash.to_lowercase()
    } else {
        extract_infohash_from_magnet(magnet).unwrap_or_else(|| format!("rtm-{idx}"))
    };
    let seeds = first_u64(item, &["Seed", "seed", "Peers"]);
    let peers = first_u64(item, &["Peer", "peer"]);
    let size_bytes = first_u64(item, &["SizeBytes"]);
    let size_gb = if size_bytes > 0 {
        size_bytes as f64 / 1_073_741_824.0
    } else {
        torrserver_core::parse_human_size(first_str(item, &["Size", "size"])) as f64 / 1_073_741_824.0
    };
    let lower = title_src.to_lowercase();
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
        "title": if clean.is_empty() { title_src } else { clean.as_str() },
        "year": year_opt.unwrap_or(2025),
        "type": if lower.contains("s0") || lower.contains("сезон") { "Сериал" } else { "Фильм" },
        "raw_name": title_src,
        "studio": extract_release_group(title_src),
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
        "date_ts": Utc::now().timestamp_millis(),
        "in_lib": false,
        "watched": false,
        "resume": "—",
        "opens": 0,
        "poster_tint": if seeds > 40 { "52, 211, 153" } else { "100, 116, 139" },
        "poster_code": if poster_code.is_empty() { "RT".to_string() } else { poster_code },
        "infohash": infohash,
        "magnet": magnet,
        "note": "",
        "files": [],
        "description": format!("Источник: RuTor (MatriX) · {title_src}"),
    })
}

pub(crate) fn parse_jacred_payload(val: &Value) -> Vec<Value> {
    let arr = val
        .as_array()
        .or_else(|| val.get("Results").and_then(Value::as_array))
        .or_else(|| val.get("results").and_then(Value::as_array))
        .or_else(|| val.get("torrents").and_then(Value::as_array))
        .or_else(|| val.get("data").and_then(Value::as_array))
        .or_else(|| val.get("items").and_then(Value::as_array));
    let Some(items) = arr else {
        return Vec::new();
    };
    items
        .iter()
        .take(120)
        .enumerate()
        .map(|(i, it)| jacred_item_to_media_row(it, i))
        .collect()
}

async fn fetch_jacred_url(client: &Client, url: &str) -> Result<Vec<Value>, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("JacRed сеть: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    let body = resp.text().await.map_err(|e| format!("Чтение ответа: {e}"))?;
    let trimmed = body.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(Vec::new());
    }
    let val: Value = serde_json::from_str(trimmed).map_err(|e| format!("JSON: {e}"))?;
    Ok(parse_jacred_payload(&val))
}

async fn search_jacred_single(client: &Client, ep: &JacRedEndpoint, query: &str) -> Result<Vec<Value>, String> {
    let key_q = if ep.api_key.is_empty() {
        String::new()
    } else {
        format!("&apikey={}", percent_encode_basic(&ep.api_key))
    };
    let v1_url = format!(
        "{}/api/v1.0/torrents?search={}{}",
        ep.url,
        percent_encode_basic(query),
        key_q
    );
    match fetch_jacred_url(client, &v1_url).await {
        Err(ref e) if e.contains("HTTP 404") || e.contains("JSON:") => {
            let v2_url = if ep.api_key.is_empty() {
                format!("{}/api/v2.0/indexers/all/results?Query={}", ep.url, percent_encode_basic(query))
            } else {
                format!(
                    "{}/api/v2.0/indexers/all/results?apikey={}&Query={}",
                    ep.url,
                    percent_encode_basic(&ep.api_key),
                    percent_encode_basic(query)
                )
            };
            fetch_jacred_url(client, &v2_url).await
        }
        other => other,
    }
}

pub(crate) async fn search_jacred_parallel(
    client: &Client,
    mirror_cfg: Option<&str>,
    api_key: &str,
    query: &str,
) -> Result<(Vec<Value>, usize, usize), String> {
    let endpoints = build_jacred_endpoints(mirror_cfg, api_key);
    if endpoints.is_empty() {
        return Err("Список зеркал JacRed пуст".to_string());
    }
    let total = endpoints.len();
    let started = Instant::now();
    let mut set = JoinSet::new();

    for ep in endpoints {
        let cl = client.clone();
        let q = query.to_string();
        set.spawn(async move {
            let res = tokio::time::timeout(
                Duration::from_secs(5),
                search_jacred_single(&cl, &ep, &q),
            )
            .await
            .unwrap_or_else(|_| Err(format!("таймаут ({})", ep.host_label)));
            (ep.host_label, res)
        });
    }

    let mut combined = Vec::new();
    let mut responded = 0usize;
    let mut last_err = String::new();
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok((_host, Ok(mut items))) => {
                responded += 1;
                combined.append(&mut items);
                let enough = responded >= 5
                    || (responded >= 3 && combined.len() >= 24 && started.elapsed() >= Duration::from_millis(1300));
                if enough {
                    set.abort_all();
                    break;
                }
            }
            Ok((host, Err(err))) => last_err = format!("{host}: {err}"),
            Err(err) => last_err = format!("JacRed задача: {err}"),
        }
    }
    if responded == 0 {
        return Err(if last_err.is_empty() {
            "Ни одно зеркало JacRed не ответило".to_string()
        } else {
            last_err
        });
    }
    Ok((combined, responded, total))
}

pub(crate) async fn fetch_jacred_top24_parallel(
    client: &Client,
    mirror_cfg: Option<&str>,
    api_key: &str,
) -> Result<(Vec<Value>, usize, usize), String> {
    let endpoints = build_jacred_endpoints(mirror_cfg, api_key);
    let total = endpoints.len();
    let mut set = JoinSet::new();

    for ep in endpoints {
        let cl = client.clone();
        set.spawn(async move {
            let key_q = if ep.api_key.is_empty() {
                String::new()
            } else {
                format!("&apikey={}", percent_encode_basic(&ep.api_key))
            };
            let url = format!("{}/api/v1.0/torrents?search=&sort=sid{}", ep.url, key_q);
            tokio::time::timeout(Duration::from_secs(6), fetch_jacred_url(&cl, &url))
                .await
                .unwrap_or_else(|_| Err(format!("JacRed Top24 таймаут ({})", ep.host_label)))
        });
    }

    let mut combined = Vec::new();
    let mut responded = 0usize;
    let mut last_err = String::new();
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok(Ok(mut items)) => {
                responded += 1;
                combined.append(&mut items);
                if responded >= 4 && combined.len() >= 40 {
                    set.abort_all();
                    break;
                }
            }
            Ok(Err(err)) => last_err = err,
            Err(err) => last_err = format!("JacRed Top24: {err}"),
        }
    }
    if responded == 0 {
        return Err(if last_err.is_empty() {
            "Ни одно зеркало JacRed не ответило".to_string()
        } else {
            last_err
        });
    }
    Ok((combined, responded, total))
}

