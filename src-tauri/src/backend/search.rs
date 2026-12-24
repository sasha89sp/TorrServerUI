//! Real aggregated torrent search & Top24 feed via direct RuTor + 12 JacRed mirrors + MatriX fallback.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use reqwest::Client;
use serde_json::{json, Value};
use tokio::task::JoinSet;
use torrserver_core::{clean_media_title, extract_infohash_from_magnet, percent_encode_basic};

use crate::backend::search_rutor::{
    extract_release_group, fetch_rutor_top24, search_rutor_direct,
};
use crate::backend::search_rutracker::search_rutracker_direct;
use crate::backend::search_smart::{build_http_client, build_smart_subqueries, filter_rows_fuzzy};

/// Curated list of 12 public JacRed mirrors with their built-in API keys (ported from Slint infra).
const PUBLIC_JACRED_MIRRORS: &[(&str, &str)] = &[
    ("https://jac.red", ""),
    ("https://ru.jac.black", ""),
    ("https://jac.black", ""),
    ("https://ru.jacred.stream", "pp"),
    ("https://jacred.stream", "pp"),
    ("https://jac-red.ru", ""),
    ("https://jacred.su", ""),
    ("http://jacblack.ru:9117", ""),
    ("https://jr.maxvol.pro", ""),
    ("https://jacred.viewbox.dev", "viewbox"),
    ("https://jac.stull.xyz", ""),
    ("https://nmjc.duckdns.org", ""),
];

const TOP_CACHE_TTL_SECS: u64 = 20 * 60;
static TOP_CACHE: OnceLock<Mutex<HashMap<String, (Instant, (Vec<Value>, String))>>> =
    OnceLock::new();

#[derive(Debug, Clone)]
struct JacRedEndpoint {
    url: String,
    api_key: String,
    host_label: String,
}

#[derive(Debug, Clone)]
pub struct SearchRunConfig {
    pub rutor_url: String,
    pub rutracker_url: String,
    pub rutracker_cookie: String,
    pub jacred_url: String,
    pub enable_rutor: bool,
    pub enable_rutracker: bool,
    pub enable_jacred: bool,
    pub api_key: String,
    pub matrix_url: String,
    pub vpn_proxy: Option<String>,
    pub tor_proxy: Option<String>,
}

fn extract_host_label(url: &str) -> String {
    url.trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or(url)
        .to_string()
}

fn default_key_for_url(url: &str) -> &'static str {
    let lower = url.to_ascii_lowercase();
    if lower.contains("jacred.stream") {
        "pp"
    } else if lower.contains("viewbox.dev") {
        "viewbox"
    } else {
        ""
    }
}

fn build_jacred_endpoints(raw_input: Option<&str>, user_api_key: &str) -> Vec<JacRedEndpoint> {
    let trimmed = raw_input.unwrap_or("").trim();
    let lower_all = trimmed.to_ascii_lowercase();
    let user_key = user_api_key.trim();

    let use_public_pool = trimmed.is_empty()
        || lower_all == "auto"
        || lower_all == "all"
        || lower_all == "https://jacred.xyz"
        || lower_all == "http://jacred.xyz"
        || lower_all == "jacred.xyz";

    if use_public_pool {
        return PUBLIC_JACRED_MIRRORS
            .iter()
            .map(|(u, builtin_key)| JacRedEndpoint {
                url: (*u).to_string(),
                api_key: if !builtin_key.is_empty() {
                    (*builtin_key).to_string()
                } else {
                    user_key.to_string()
                },
                host_label: extract_host_label(u),
            })
            .collect();
    }

    let mut out = Vec::new();
    for part in trimmed.split([',', ';', '\n']) {
        let m_clean = part.trim().trim_end_matches('/');
        if m_clean.is_empty() {
            continue;
        }
        let url = if m_clean.starts_with("http://") || m_clean.starts_with("https://") {
            m_clean.to_string()
        } else if m_clean.contains(":9117")
            || m_clean.starts_with("127.0.0.1")
            || m_clean.starts_with("localhost")
        {
            format!("http://{m_clean}")
        } else {
            format!("https://{m_clean}")
        };
        if out.iter().any(|e: &JacRedEndpoint| e.url.eq_ignore_ascii_case(&url)) {
            continue;
        }
        out.push(JacRedEndpoint {
            host_label: extract_host_label(&url),
            api_key: if !user_key.is_empty() {
                user_key.to_string()
            } else {
                default_key_for_url(&url).to_string()
            },
            url,
        });
    }
    out
}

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

fn rutor_matrix_item_to_row(item: &Value, idx: usize) -> Value {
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

fn parse_jacred_payload(val: &Value) -> Vec<Value> {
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

async fn search_jacred_parallel(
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

async fn fetch_jacred_top24_parallel(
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

fn deduplicate_and_sort_rows(items: Vec<Value>) -> Vec<Value> {
    let mut by_hash: HashMap<String, Value> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for item in items {
        let hash = item
            .get("infohash")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_lowercase();
        let key = if hash.len() >= 32 {
            hash
        } else {
            item.get("raw_name")
                .or_else(|| item.get("title"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase()
        };
        if key.is_empty() {
            continue;
        }
        let seeds = item.get("seeds").and_then(|v| v.as_u64()).unwrap_or(0);
        if let Some(existing) = by_hash.get_mut(&key) {
            let ex_seeds = existing.get("seeds").and_then(|v| v.as_u64()).unwrap_or(0);
            if seeds > ex_seeds {
                *existing = item;
            }
        } else {
            order.push(key.clone());
            by_hash.insert(key, item);
        }
    }

    let mut out: Vec<Value> = order.into_iter().filter_map(|k| by_hash.remove(&k)).collect();
    out.sort_by(|a, b| {
        let sa = a.get("seeds").and_then(|v| v.as_u64()).unwrap_or(0);
        let sb = b.get("seeds").and_then(|v| v.as_u64()).unwrap_or(0);
        sb.cmp(&sa)
    });
    out
}

pub async fn run_search_full(
    default_http: &Client,
    query: &str,
    cfg: &SearchRunConfig,
) -> Result<(Vec<Value>, String), String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok((Vec::new(), "empty".to_string()));
    }

    let client = match cfg.vpn_proxy.as_deref() {
        Some(px) => build_http_client(Some(px), 10).unwrap_or_else(|_| default_http.clone()),
        None => default_http.clone(),
    };

    let rutor_fut = async {
        if cfg.enable_rutor {
            Some(search_rutor_direct(&client, &cfg.rutor_url, trimmed, cfg.tor_proxy.as_deref()).await)
        } else {
            None
        }
    };
    let jacred_fut = async {
        if cfg.enable_jacred {
            Some(search_jacred_parallel(&client, Some(&cfg.jacred_url), &cfg.api_key, trimmed).await)
        } else {
            None
        }
    };
    let rutracker_fut = async {
        if cfg.enable_rutracker {
            Some(
                search_rutracker_direct(
                    trimmed,
                    &cfg.rutracker_url,
                    &cfg.rutracker_cookie,
                    cfg.vpn_proxy.as_deref(),
                    cfg.tor_proxy.as_deref(),
                )
                .await,
            )
        } else {
            None
        }
    };

    let (rutor_res, jacred_res, rutracker_res) = tokio::join!(rutor_fut, jacred_fut, rutracker_fut);
    let mut combined = Vec::new();
    let mut sources = Vec::new();
    let mut errors = Vec::new();

    if let Some(res) = rutor_res {
        match res {
            Ok((mut items, mirror)) => {
                if !items.is_empty() {
                    sources.push(format!("RuTor ({})", extract_host_label(&mirror)));
                    combined.append(&mut items);
                }
            }
            Err(err) => errors.push(err),
        }
    }
    if let Some(res) = jacred_res {
        match res {
            Ok((mut items, ok, total)) => {
                if !items.is_empty() {
                    sources.push(format!("JacRed ({ok}/{total})"));
                    combined.append(&mut items);
                }
            }
            Err(err) => errors.push(err),
        }
    }
    if let Some(Ok(mut items)) = rutracker_res {
        if !items.is_empty() {
            sources.push(format!("RuTracker ({})", items.len()));
            combined.append(&mut items);
        }
    }

    // Level 2: smart subqueries with fuzzy filter if primary returned < 3 hits
    if combined.len() < 3 && cfg.enable_jacred {
        let subqueries = build_smart_subqueries(trimmed);
        if !subqueries.is_empty() {
            let mut broad = Vec::new();
            for sq in subqueries {
                if let Ok((mut items, _, _)) =
                    search_jacred_parallel(&client, Some(&cfg.jacred_url), &cfg.api_key, &sq).await
                {
                    broad.append(&mut items);
                }
            }
            let mut filtered = filter_rows_fuzzy(trimmed, broad);
            if !filtered.is_empty() {
                if sources.is_empty() {
                    sources.push("JacRed (smart)".to_string());
                }
                combined.append(&mut filtered);
            }
        }
    }

    // Supplemental fallback: MatriX /search?query= if few items found
    let mtx = cfg.matrix_url.trim().trim_end_matches('/');
    if combined.len() < 15 && !mtx.is_empty() {
        if let Ok(mut endpoint) = url::Url::parse(&format!("{mtx}/search")) {
            endpoint.query_pairs_mut().append_pair("query", trimmed);
            if let Ok(resp) = default_http.get(endpoint).timeout(Duration::from_secs(5)).send().await {
                if resp.status().is_success() {
                    if let Ok(val) = resp.json::<Value>().await {
                        if let Some(arr) = val.as_array() {
                            let mut added = 0usize;
                            for (i, it) in arr.iter().take(60).enumerate() {
                                combined.push(rutor_matrix_item_to_row(it, i));
                                added += 1;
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

    let rows = deduplicate_and_sort_rows(combined);
    if !rows.is_empty() || !sources.is_empty() {
        return Ok((rows, sources.join(" + ")));
    }
    if errors.is_empty() {
        Ok((Vec::new(), "RuTor + JacRed".to_string()))
    } else {
        Err(errors.join(" · "))
    }
}

pub async fn fetch_top24_full(
    default_http: &Client,
    period: &str,
    cfg: &SearchRunConfig,
) -> Result<(Vec<Value>, String), String> {
    let norm_period = if period.trim().is_empty() { "24h" } else { period.trim() };
    let cache = TOP_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some((cached_at, cached)) = guard.get(norm_period) {
            if cached_at.elapsed() < Duration::from_secs(TOP_CACHE_TTL_SECS) && !cached.0.is_empty() {
                return Ok(cached.clone());
            }
        }
    }

    let client = match cfg.vpn_proxy.as_deref() {
        Some(px) => build_http_client(Some(px), 10).unwrap_or_else(|_| default_http.clone()),
        None => default_http.clone(),
    };

    let rutor_fut = async {
        if cfg.enable_rutor {
            Some(fetch_rutor_top24(&client, &cfg.rutor_url, cfg.tor_proxy.as_deref()).await)
        } else {
            None
        }
    };
    let jacred_fut = async {
        if cfg.enable_jacred {
            Some(fetch_jacred_top24_parallel(&client, Some(&cfg.jacred_url), &cfg.api_key).await)
        } else {
            None
        }
    };

    let (rutor_res, jacred_res) = tokio::join!(rutor_fut, jacred_fut);
    let mut combined = Vec::new();
    let mut sources = Vec::new();
    let mut errors = Vec::new();

    if let Some(res) = rutor_res {
        match res {
            Ok((mut items, mirror)) => {
                if !items.is_empty() {
                    sources.push(format!("RuTor Top24 ({})", extract_host_label(&mirror)));
                    combined.append(&mut items);
                }
            }
            Err(err) => errors.push(err),
        }
    }
    if let Some(res) = jacred_res {
        match res {
            Ok((mut items, ok, total)) => {
                if !items.is_empty() {
                    sources.push(format!("JacRed Top ({ok}/{total})"));
                    combined.append(&mut items);
                }
            }
            Err(err) => errors.push(err),
        }
    }

    let mut rows = deduplicate_and_sort_rows(combined);
    rows.truncate(150);

    if !rows.is_empty() {
        let result = (rows, sources.join(" + "));
        if let Ok(mut guard) = cache.lock() {
            guard.insert(norm_period.to_string(), (Instant::now(), result.clone()));
        }
        return Ok(result);
    }

    Err(if errors.is_empty() {
        "Топ-24 сейчас недоступен (проверьте сеть или включите AWG / Tor)".to_string()
    } else {
        errors.join(" · ")
    })
}

pub async fn run_search(
    http: &Client,
    query: &str,
    custom_mirror: Option<&str>,
    api_key: Option<&str>,
    matrix_url: Option<&str>,
) -> Result<(Vec<Value>, String), String> {
    let cfg = SearchRunConfig {
        rutor_url: "auto".to_string(),
        rutracker_url: "https://rutracker.org".to_string(),
        rutracker_cookie: String::new(),
        jacred_url: custom_mirror.unwrap_or("auto").to_string(),
        enable_rutor: true,
        enable_rutracker: true,
        enable_jacred: true,
        api_key: api_key.unwrap_or("").to_string(),
        matrix_url: matrix_url.unwrap_or("").to_string(),
        vpn_proxy: None,
        tor_proxy: None,
    };
    run_search_full(http, query, &cfg).await
}

pub fn merge_unique_hashes_count(rows: &[Value]) -> usize {
    let set: HashSet<String> = rows
        .iter()
        .filter_map(|r| r.get("infohash").and_then(|v| v.as_str()).map(|s| s.to_lowercase()))
        .collect();
    set.len()
}
