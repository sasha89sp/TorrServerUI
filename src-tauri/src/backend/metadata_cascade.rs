//! Open keyless metadata & poster cascade for Tauri v2 (no API keys).
//! Sources: Apple iTunes RU, RuWikipedia, TVMaze, and IMDb Suggest.
//! Results are cached in `UserData/cache/posters/` (14-day TTL).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use torrserver_core::metadata_settings::MetadataSettings;

use crate::backend::metadata::load_metadata_settings;
use crate::backend::metadata_cache::{effective_cache_ttl_secs, effective_meta_ttl_days};
use crate::backend::metadata_match::{
    extract_clean_variants, has_cyrillic, is_bogus_poster_url, title_match_score, year_matches,
    BROWSER_UA,
};
use crate::backend::metadata_parse::{
    build_disambig_key, detect_origin_hint, is_recent_release_year, max_year_diff_for_query,
};
use crate::backend::metadata_ratings::build_proxy_client_list;
use crate::backend::process_mgr::ProcessManager;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedMetadata {
    pub title: String,
    pub year: Option<u16>,
    pub poster_url: Option<String>,
    pub description: String,
    pub kp_rating: Option<f64>,
    pub imdb_rating: Option<f64>,
    pub source: String,
    pub cached: bool,
    pub latency_ms: u64,
    pub fetched_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imdb_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kp_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diag: Option<String>,
}

fn cache_file_path(userdata_dir: &Path, key: &str) -> PathBuf {
    let mut hasher = Sha256::new();
    hasher.update(key.to_lowercase().trim().as_bytes());
    let hex = format!("{:x}", hasher.finalize());
    userdata_dir
        .join("cache")
        .join("posters")
        .join(format!("{}.json", &hex[..24]))
}

fn read_cached(userdata_dir: &Path, key: &str) -> Option<ResolvedMetadata> {
    let ttl_secs = effective_cache_ttl_secs(userdata_dir);
    if ttl_secs <= 0 {
        return None;
    }
    let path = cache_file_path(userdata_dir, key);
    let raw = fs::read_to_string(path).ok()?;
    let mut meta: ResolvedMetadata = serde_json::from_str(&raw).ok()?;
    let now = Utc::now().timestamp();
    let max_age = if meta.poster_url.is_none()
        || meta.description.trim().is_empty()
        || (is_recent_release_year(meta.year)
            && meta.kp_rating.is_none()
            && meta.imdb_rating.is_none())
    {
        ttl_secs.min(12 * 3600)
    } else {
        ttl_secs
    };
    if now - meta.fetched_at > max_age {
        return None;
    }
    meta.cached = true;
    meta.latency_ms = 0;
    Some(meta)
}

fn write_cached(userdata_dir: &Path, key: &str, meta: &ResolvedMetadata) {
    if effective_meta_ttl_days(userdata_dir) == 0 {
        return;
    }
    let path = cache_file_path(userdata_dir, key);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec(meta) {
        let _ = fs::write(path, bytes);
    }
}

fn strip_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn round_one(val: f64) -> f64 {
    (val * 10.0).round() / 10.0
}

async fn try_itunes_ru(clients: &[(String, Client)], term: &str, year_hint: Option<u16>, strict_year: bool) -> Option<ResolvedMetadata> {
    let mut u = url::Url::parse("https://itunes.apple.com/search").ok()?;
    u.query_pairs_mut().append_pair("term", term).append_pair("country", "ru").append_pair("media", "movie").append_pair("limit", "4");
    for (_, http) in clients {
        let Ok(resp) = http.get(u.clone()).timeout(Duration::from_secs(6)).send().await else { continue; };
        if !resp.status().is_success() { continue; }
        let Ok(val) = resp.json::<Value>().await else { continue; };
        let Some(arr) = val.get("results").and_then(Value::as_array) else { return None; };
        let mut best: Option<(i32, ResolvedMetadata)> = None;
        for item in arr {
            let Some(title) = item.get("trackName").and_then(Value::as_str).map(|s| s.trim().to_string()) else { continue; };
            let year = item.get("releaseDate").and_then(Value::as_str).and_then(|s| s.get(0..4)).and_then(|y| y.parse::<u16>().ok());
            let sim = title_match_score(term, &title);
            let max_y_diff = max_year_diff_for_query(term);
            let y_ok = year_matches(year, year_hint, max_y_diff);
            if sim < 48 || (strict_year && (year.is_none() || !y_ok)) { continue; }
            let poster_url = item.get("artworkUrl100").and_then(Value::as_str).map(|s| s.replace("100x100bb", "400x600bb"));
            let description = item.get("longDescription").or_else(|| item.get("shortDescription")).and_then(Value::as_str).map(strip_html).unwrap_or_default().chars().take(360).collect::<String>();
            let score = sim + if year == year_hint && year_hint.is_some() { 30 } else if y_ok { 0 } else { -20 };
            if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                best = Some((score, ResolvedMetadata {
                    title, year, poster_url, description, kp_rating: None, imdb_rating: None,
                    source: "Apple iTunes RU".to_string(), cached: false, latency_ms: 0,
                    fetched_at: Utc::now().timestamp(), imdb_id: None, kp_id: None, topic_url: None,
                    diag: Some(format!("itunes_ru:ok(y={})", year.map(|v| v.to_string()).unwrap_or_else(|| "-".into()))),
                }));
            }
        }
        if let Some((_, m)) = best {
            return Some(m);
        }
    }
    None
}

async fn try_imdb_suggest(
    clients: &[(String, Client)],
    term: &str,
    year_hint: Option<u16>,
    strict_year: bool,
) -> Option<ResolvedMetadata> {
    let clean_q: String = term
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect();
    let trimmed = clean_q.trim();
    if trimmed.is_empty() {
        return None;
    }
    let latin_query: String = trimmed
        .split_whitespace()
        .filter(|w| w.chars().all(|c| c.is_ascii_alphanumeric()))
        .collect::<Vec<_>>()
        .join(" ");
    if latin_query.chars().filter(|c| c.is_ascii_alphabetic()).count() < 3 {
        return None;
    }
    let q_first = latin_query.chars().next()?;
    let encoded = latin_query.replace(' ', "_");
    let url_str = format!("https://v3.sg.media-imdb.com/suggestion/{q_first}/{encoded}.json");
    for (_, http) in clients {
        let Ok(resp) = http.get(&url_str).header("User-Agent", BROWSER_UA).timeout(Duration::from_secs(6)).send().await else { continue; };
        if !resp.status().is_success() { continue; }
        let Ok(val) = resp.json::<Value>().await else { continue; };
        let mut best: Option<(i32, ResolvedMetadata)> = None;
        for cand in val.get("d")?.as_array()? {
            let id = cand.get("id").and_then(Value::as_str).unwrap_or("");
            let qid = cand.get("qid").and_then(Value::as_str).unwrap_or("");
            if !id.starts_with("tt")
                || (!qid.is_empty()
                    && !matches!(qid, "movie" | "tvSeries" | "tvMiniSeries" | "tvMovie" | "video" | "short"))
            {
                continue;
            }
            let title = cand.get("l").and_then(Value::as_str).unwrap_or("").trim().to_string();
            let year = cand.get("y").and_then(Value::as_u64).map(|y| y as u16);
            let sim = title_match_score(&latin_query, &title);
            let max_y_diff = max_year_diff_for_query(&latin_query);
            let y_ok = year_matches(year, year_hint, max_y_diff);
            if sim < 48 || (strict_year && (year.is_none() || !y_ok)) || (!strict_year && !y_ok && sim < 68) {
                continue;
            }
            let poster_url = cand
                .get("i")
                .and_then(|i| i.get("imageUrl"))
                .and_then(Value::as_str)
                .filter(|u| !is_bogus_poster_url(u))
                .map(|s| s.replace("_V1_.", "_V1_UX360_."));
            let mut score = sim
                + if poster_url.is_some() { 15 } else { 0 }
                + if year == year_hint && year_hint.is_some() { 30 } else { 0 };
            if !y_ok { score -= 20; }
            if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                best = Some((
                    score,
                    ResolvedMetadata {
                        title,
                        year,
                        poster_url,
                        description: String::new(),
                        kp_rating: None,
                        imdb_rating: None,
                        source: "IMDb".to_string(),
                        cached: false,
                        latency_ms: 0,
                        fetched_at: Utc::now().timestamp(),
                        imdb_id: Some(id.to_string()),
                        kp_id: None,
                        topic_url: None,
                        diag: None,
                    },
                ));
            }
        }
        if let Some((_, m)) = best {
            return Some(m);
        }
    }
    None
}

async fn try_tvmaze(clients: &[(String, Client)], term: &str, year_hint: Option<u16>, strict_year: bool) -> Option<ResolvedMetadata> {
    let mut u = url::Url::parse("https://api.tvmaze.com/singlesearch/shows").ok()?;
    u.query_pairs_mut().append_pair("q", term);
    for (_, http) in clients {
        let Ok(resp) = http.get(u.clone()).timeout(Duration::from_secs(6)).send().await else { continue; };
        if !resp.status().is_success() { continue; }
        let Ok(item) = resp.json::<Value>().await else { continue; };
        let title = item.get("name").and_then(Value::as_str)?.trim().to_string();
        let poster_url = item
            .get("image")
            .and_then(|i| i.get("medium").or_else(|| i.get("original")))
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let year = item
            .get("premiered")
            .and_then(Value::as_str)
            .and_then(|s| s.get(0..4))
            .and_then(|y| y.parse::<u16>().ok());
        let sim = title_match_score(term, &title);
        let max_y_diff = max_year_diff_for_query(term);
        let y_ok = year_matches(year, year_hint, max_y_diff);
        if sim < 50 || (strict_year && (year.is_none() || !y_ok)) {
            return None;
        }
        let imdb_rating = item
            .get("rating")
            .and_then(|r| r.get("average"))
            .and_then(Value::as_f64)
            .filter(|&r| r > 0.0)
            .map(round_one);
        let imdb_id = item
            .pointer("/externals/imdb")
            .and_then(Value::as_str)
            .filter(|s| s.starts_with("tt"))
            .map(ToString::to_string);
        let description = item
            .get("summary")
            .and_then(Value::as_str)
            .map(strip_html)
            .unwrap_or_default()
            .chars()
            .take(360)
            .collect::<String>();
        return Some(ResolvedMetadata {
            title,
            year,
            poster_url,
            description,
            kp_rating: None,
            imdb_rating,
            source: "TVMaze".to_string(),
            cached: false,
            latency_ms: 0,
            fetched_at: Utc::now().timestamp(),
            imdb_id,
            kp_id: None,
            topic_url: None,
            diag: None,
        });
    }
    None
}

async fn try_ruwiki(clients: &[(String, Client)], term: &str, year_hint: Option<u16>) -> Option<ResolvedMetadata> {
    let rw = crate::backend::metadata_ruwiki::lookup_ruwiki_meta(clients, term, year_hint).await?;
    if rw.poster_url.is_none() && rw.description.is_none() {
        return None;
    }
    Some(ResolvedMetadata {
        title: rw.page_title,
        year: rw.year,
        poster_url: rw.poster_url,
        description: rw.description.unwrap_or_default(),
        kp_rating: None,
        imdb_rating: None,
        source: "RuWikipedia".to_string(),
        cached: false,
        latency_ms: 0,
        fetched_at: Utc::now().timestamp(),
        imdb_id: None,
        kp_id: None,
        topic_url: None,
        diag: Some(rw.diag),
    })
}

fn merge_cascade_meta(acc: &mut Option<ResolvedMetadata>, cand: Option<ResolvedMetadata>) {
    let Some(c) = cand else { return; };
    match acc {
        None => *acc = Some(c),
        Some(cur) => {
            // Prevent Frankenstein merges across different films when both years are known.
            if let (Some(y0), Some(y1)) = (cur.year, c.year) {
                if y0 > 1900 && y1 > 1900 && y0.abs_diff(y1) > 1 {
                    return;
                }
            }
            if cur.poster_url.is_none() && c.poster_url.is_some() {
                cur.poster_url = c.poster_url;
            }
            if cur.year.is_none() && c.year.is_some() {
                cur.year = c.year;
            }
            if cur.imdb_id.is_none() && c.imdb_id.is_some() {
                cur.imdb_id = c.imdb_id;
            }
            if cur.kp_id.is_none() && c.kp_id.is_some() {
                cur.kp_id = c.kp_id;
            }
            if cur.topic_url.is_none() && c.topic_url.is_some() {
                cur.topic_url = c.topic_url;
            }
            if cur.imdb_rating.is_none() && c.imdb_rating.is_some() {
                cur.imdb_rating = c.imdb_rating;
            }
            if cur.description.trim().is_empty() && !c.description.trim().is_empty() {
                cur.description = c.description;
                if cur.source == "IMDb" && !c.source.is_empty() {
                    cur.source = format!("{} + {}", cur.source, c.source);
                }
            }
            if let Some(cd) = c.diag {
                cur.diag = Some(match cur.diag.take() {
                    Some(d) if !d.is_empty() => format!("{d} | {cd}"),
                    _ => cd,
                });
            }
        }
    }
}

fn cascade_complete(acc: &Option<ResolvedMetadata>) -> bool {
    matches!(acc, Some(m) if m.poster_url.is_some() && !m.description.trim().is_empty())
}

pub async fn resolve_media_metadata(
    http: &Client,
    userdata_dir: &Path,
    process_mgr: Option<&ProcessManager>,
    raw_title: &str,
    year_hint: Option<u16>,
    is_series: bool,
    force_refresh: bool,
) -> Option<ResolvedMetadata> {
    let cfg: MetadataSettings = load_metadata_settings(userdata_dir);
    if !force_refresh && !cfg.auto_fetch {
        return None;
    }
    let (variants, parsed_year) = extract_clean_variants(raw_title);
    let primary = variants.first().cloned().unwrap_or_else(|| raw_title.trim().to_string());
    if primary.len() < 2 {
        return None;
    }
    let y_hint = parsed_year.or(year_hint);
    let strict_year = y_hint.is_some();
    let disambig = build_disambig_key(&variants);
    let origin = detect_origin_hint(raw_title, &variants);
    let cache_key = format!(
        "v11|{}|{}|{}|{}",
        primary,
        disambig,
        y_hint.unwrap_or(0),
        if is_series { "tv" } else { "mv" }
    );
    if !force_refresh {
        if let Some(hit) = read_cached(userdata_dir, &cache_key) {
            return Some(hit);
        }
    }

    let clients = build_proxy_client_list(http, userdata_dir, process_mgr);
    let t0 = Instant::now();
    let ru_term = variants.iter().find(|v| has_cyrillic(v)).map(String::as_str);
    let en_term = variants.iter().find(|v| !has_cyrillic(v)).map(String::as_str);
    let best_ru = ru_term.unwrap_or(primary.as_str());
    let best_en = en_term.unwrap_or(primary.as_str());

    let mut result: Option<ResolvedMetadata> = None;
    let ru_prio = ru_term.is_some() && cfg.prefer_ru_for_cyrillic;
    let it_term = if ru_prio { best_ru } else { best_en };

    let (it_res, rw_res, tvm_res, imdb_res) = tokio::join!(
        async {
            if cfg.enable_itunes { try_itunes_ru(&clients, it_term, y_hint, strict_year).await } else { None }
        },
        async {
            if cfg.enable_ruwiki { try_ruwiki(&clients, best_ru, y_hint).await } else { None }
        },
        async {
            if cfg.enable_tvmaze && is_series { try_tvmaze(&clients, best_en, y_hint, strict_year).await } else { None }
        },
        async {
            if cfg.enable_imdb && en_term.is_some() {
                try_imdb_suggest(&clients, best_en, y_hint, strict_year).await
            } else {
                None
            }
        }
    );

    if ru_prio {
        merge_cascade_meta(&mut result, it_res);
        if !cascade_complete(&result) { merge_cascade_meta(&mut result, rw_res); }
        if !cascade_complete(&result) && is_series { merge_cascade_meta(&mut result, tvm_res); }
        if !cascade_complete(&result) { merge_cascade_meta(&mut result, imdb_res); }
    } else {
        if is_series { merge_cascade_meta(&mut result, tvm_res); }
        if !cascade_complete(&result) { merge_cascade_meta(&mut result, imdb_res); }
        if !cascade_complete(&result) { merge_cascade_meta(&mut result, it_res); }
        if !cascade_complete(&result) { merge_cascade_meta(&mut result, rw_res); }
    }

    if !cascade_complete(&result) && ru_term.is_none() {
        if let Some(tr_ru) = crate::backend::metadata_translit::translit_latin_to_ru(best_en) {
            let (tr_it, tr_rw) = tokio::join!(
                async { if cfg.enable_itunes { try_itunes_ru(&clients, &tr_ru, y_hint, strict_year).await } else { None } },
                async { if cfg.enable_ruwiki { try_ruwiki(&clients, &tr_ru, y_hint).await } else { None } }
            );
            merge_cascade_meta(&mut result, tr_it);
            if !cascade_complete(&result) { merge_cascade_meta(&mut result, tr_rw); }
        }
    }

    if let Some(mut meta) = result {
        if meta.poster_url.as_deref().map(is_bogus_poster_url).unwrap_or(false) {
            meta.poster_url = None;
        }
        if meta.year.is_none() { meta.year = parsed_year.or(year_hint); }
        let orig_tag = format!("orig={}", origin.as_str());
        meta.diag = Some(match meta.diag.take() {
            Some(d) if !d.is_empty() => format!("{orig_tag} | {d}"),
            _ => orig_tag,
        });
        meta.latency_ms = t0.elapsed().as_millis() as u64;
        write_cached(userdata_dir, &cache_key, &meta);
        return Some(meta);
    }
    None
}
