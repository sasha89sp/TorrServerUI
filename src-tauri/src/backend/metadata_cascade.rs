//! Real metadata & poster cascade for Tauri v2 (honors all `MetadataSettings` toggles).
//! Results are cached as JSON in `UserData/cache/posters/` (14-day TTL) so repeat views are instant.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use torrserver_core::metadata_settings::MetadataSettings;

use crate::backend::metadata::{load_metadata_settings, read_local_keys};

const CACHE_TTL_SECS: i64 = 14 * 86_400;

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
    let path = cache_file_path(userdata_dir, key);
    let raw = fs::read_to_string(path).ok()?;
    let mut meta: ResolvedMetadata = serde_json::from_str(&raw).ok()?;
    let now = Utc::now().timestamp();
    if now - meta.fetched_at > CACHE_TTL_SECS {
        return None;
    }
    meta.cached = true;
    meta.latency_ms = 0;
    Some(meta)
}

fn write_cached(userdata_dir: &Path, key: &str, meta: &ResolvedMetadata) {
    let path = cache_file_path(userdata_dir, key);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec(meta) {
        let _ = fs::write(path, bytes);
    }
}

fn has_cyrillic(s: &str) -> bool {
    s.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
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

async fn try_kinopoisk(http: &Client, api_key: &str, term: &str) -> Option<ResolvedMetadata> {
    let mut u = url::Url::parse("https://kinopoiskapiunofficial.tech/api/v2.1/films/search-by-keyword").ok()?;
    u.query_pairs_mut().append_pair("keyword", term);
    let resp = http
        .get(u)
        .header("X-API-KEY", api_key)
        .timeout(Duration::from_secs(7))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let film = val.get("films")?.as_array()?.first()?;
    let title = film
        .get("nameRu")
        .or_else(|| film.get("nameEn"))
        .and_then(Value::as_str)?
        .trim()
        .to_string();
    let year = film
        .get("year")
        .and_then(Value::as_str)
        .and_then(|s| s.get(0..4))
        .and_then(|y| y.parse::<u16>().ok());
    let poster_url = film
        .get("posterUrlPreview")
        .or_else(|| film.get("posterUrl"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| s.starts_with("http"))
        .map(ToString::to_string);
    let description = film
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(360)
        .collect::<String>();
    let kp_rating = film
        .get("rating")
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|&r| r > 0.0)
        .map(round_one);
    Some(ResolvedMetadata {
        title,
        year,
        poster_url,
        description,
        kp_rating,
        imdb_rating: None,
        source: "Kinopoisk API".to_string(),
        cached: false,
        latency_ms: 0,
        fetched_at: Utc::now().timestamp(),
    })
}

async fn try_tmdb(http: &Client, api_key: &str, term: &str, is_series: bool) -> Option<ResolvedMetadata> {
    let ep = if is_series { "tv" } else { "multi" };
    let mut u = url::Url::parse(&format!("https://api.themoviedb.org/3/search/{ep}")).ok()?;
    u.query_pairs_mut()
        .append_pair("api_key", api_key)
        .append_pair("language", "ru-RU")
        .append_pair("query", term);
    let resp = http.get(u).timeout(Duration::from_secs(7)).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let item = val.get("results")?.as_array()?.first()?;
    let title = item
        .get("title")
        .or_else(|| item.get("name"))
        .and_then(Value::as_str)?
        .trim()
        .to_string();
    let poster_url = item
        .get("poster_path")
        .and_then(Value::as_str)
        .map(|p| format!("https://image.tmdb.org/t/p/w342{p}"));
    let year = item
        .get("release_date")
        .or_else(|| item.get("first_air_date"))
        .and_then(Value::as_str)
        .and_then(|s| s.get(0..4))
        .and_then(|y| y.parse::<u16>().ok());
    let description = item
        .get("overview")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(360)
        .collect::<String>();
    let imdb_rating = item
        .get("vote_average")
        .and_then(Value::as_f64)
        .filter(|&r| r > 0.0)
        .map(round_one);
    Some(ResolvedMetadata {
        title,
        year,
        poster_url,
        description,
        kp_rating: None,
        imdb_rating,
        source: "TMDB API".to_string(),
        cached: false,
        latency_ms: 0,
        fetched_at: Utc::now().timestamp(),
    })
}

async fn try_itunes_ru(http: &Client, term: &str) -> Option<ResolvedMetadata> {
    let mut u = url::Url::parse("https://itunes.apple.com/search").ok()?;
    u.query_pairs_mut()
        .append_pair("term", term)
        .append_pair("country", "ru")
        .append_pair("media", "movie")
        .append_pair("limit", "1");
    let resp = http.get(u).timeout(Duration::from_secs(6)).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let item = val.get("results")?.as_array()?.first()?;
    let title = item.get("trackName").and_then(Value::as_str)?.trim().to_string();
    let poster_url = item
        .get("artworkUrl100")
        .and_then(Value::as_str)
        .map(|s| s.replace("100x100bb", "400x600bb"));
    let year = item
        .get("releaseDate")
        .and_then(Value::as_str)
        .and_then(|s| s.get(0..4))
        .and_then(|y| y.parse::<u16>().ok());
    let description = item
        .get("longDescription")
        .or_else(|| item.get("shortDescription"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(360)
        .collect::<String>();
    Some(ResolvedMetadata {
        title,
        year,
        poster_url,
        description,
        kp_rating: None,
        imdb_rating: None,
        source: "Apple iTunes RU".to_string(),
        cached: false,
        latency_ms: 0,
        fetched_at: Utc::now().timestamp(),
    })
}

async fn try_imdb_suggest(http: &Client, term: &str) -> Option<ResolvedMetadata> {
    let clean_q: String = term
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect();
    let trimmed = clean_q.trim();
    if trimmed.is_empty() {
        return None;
    }
    let first_ch = trimmed.chars().next()?;
    let mut encoded = String::new();
    for b in trimmed.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.') {
            encoded.push(*b as char);
        } else if *b == b' ' {
            encoded.push('_');
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    let url_str = if first_ch.is_ascii_alphanumeric() {
        format!("https://v3.sg.media-imdb.com/suggestion/{first_ch}/{encoded}.json")
    } else {
        format!("https://v3.sg.media-imdb.com/suggestion/x/{encoded}.json")
    };
    let resp = http.get(&url_str).timeout(Duration::from_secs(6)).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let item = val.get("d")?.as_array()?.first()?;
    let title = item.get("l").and_then(Value::as_str)?.trim().to_string();
    let year = item.get("y").and_then(Value::as_u64).map(|y| y as u16);
    let poster_url = item
        .get("i")
        .and_then(|i| i.get("imageUrl"))
        .and_then(Value::as_str)
        .map(|s| s.replace("_V1_.", "_V1_UX360_."));
    Some(ResolvedMetadata {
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
    })
}

async fn try_tvmaze(http: &Client, term: &str) -> Option<ResolvedMetadata> {
    let mut u = url::Url::parse("https://api.tvmaze.com/singlesearch/shows").ok()?;
    u.query_pairs_mut().append_pair("q", term);
    let resp = http.get(u).timeout(Duration::from_secs(6)).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let item: Value = resp.json().await.ok()?;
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
    let imdb_rating = item
        .get("rating")
        .and_then(|r| r.get("average"))
        .and_then(Value::as_f64)
        .filter(|&r| r > 0.0)
        .map(round_one);
    let description = item
        .get("summary")
        .and_then(Value::as_str)
        .map(strip_html)
        .unwrap_or_default()
        .chars()
        .take(360)
        .collect::<String>();
    Some(ResolvedMetadata {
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
    })
}

async fn try_ruwiki(http: &Client, term: &str) -> Option<ResolvedMetadata> {
    let encoded = torrserver_core::percent_encode_basic(term);
    let url_str = format!("https://ru.wikipedia.org/api/rest_v1/page/summary/{encoded}");
    let resp = http
        .get(&url_str)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let item: Value = resp.json().await.ok()?;
    let title = item.get("title").and_then(Value::as_str)?.trim().to_string();
    let description = item
        .get("extract")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(360)
        .collect::<String>();
    let poster_url = item
        .get("thumbnail")
        .and_then(|t| t.get("source"))
        .and_then(Value::as_str)
        .map(ToString::to_string);
    if poster_url.is_none() && description.is_empty() {
        return None;
    }
    Some(ResolvedMetadata {
        title,
        year: None,
        poster_url,
        description,
        kp_rating: None,
        imdb_rating: None,
        source: "RuWikipedia".to_string(),
        cached: false,
        latency_ms: 0,
        fetched_at: Utc::now().timestamp(),
    })
}

pub async fn resolve_media_metadata(
    http: &Client,
    userdata_dir: &Path,
    raw_title: &str,
    year_hint: Option<u16>,
    is_series: bool,
    force_refresh: bool,
) -> Option<ResolvedMetadata> {
    let cfg: MetadataSettings = load_metadata_settings(userdata_dir);
    if !force_refresh && !cfg.auto_fetch {
        return None;
    }
    let (clean, parsed_year) = torrserver_core::clean_media_title(raw_title.trim());
    let term = if clean.is_empty() {
        raw_title.trim().to_string()
    } else {
        clean
    };
    if term.is_empty() || term.len() < 2 {
        return None;
    }
    let cache_key = format!("{}|{}|{}", term, year_hint.or(parsed_year).unwrap_or(0), if is_series { "tv" } else { "mv" });
    if !force_refresh {
        if let Some(hit) = read_cached(userdata_dir, &cache_key) {
            return Some(hit);
        }
    }

    let t0 = Instant::now();
    let (kp_key, tmdb_key) = read_local_keys(userdata_dir);
    let cyr = has_cyrillic(&term);

    let mut result: Option<ResolvedMetadata> = None;

    if cfg.enable_kp_api && !kp_key.is_empty() {
        result = try_kinopoisk(http, &kp_key, &term).await;
    }
    if result.is_none() && cfg.enable_tmdb_api && !tmdb_key.is_empty() {
        result = try_tmdb(http, &tmdb_key, &term, is_series).await;
    }
    if result.is_none() && cyr && cfg.prefer_ru_for_cyrillic && cfg.enable_itunes {
        result = try_itunes_ru(http, &term).await;
    }
    if result.is_none() && is_series && cfg.enable_tvmaze {
        result = try_tvmaze(http, &term).await;
    }
    if result.is_none() && cfg.enable_imdb {
        result = try_imdb_suggest(http, &term).await;
    }
    if result.is_none() && cfg.enable_itunes && !(cyr && cfg.prefer_ru_for_cyrillic) {
        result = try_itunes_ru(http, &term).await;
    }
    if result.is_none() && cfg.enable_tvmaze && !is_series {
        result = try_tvmaze(http, &term).await;
    }
    if result.is_none() && cfg.enable_ruwiki {
        result = try_ruwiki(http, &term).await;
    }

    if let Some(mut meta) = result {
        if meta.year.is_none() {
            meta.year = year_hint.or(parsed_year);
        }
        meta.latency_ms = t0.elapsed().as_millis() as u64;
        write_cached(userdata_dir, &cache_key, &meta);
        return Some(meta);
    }
    None
}

/// Best-effort push of a resolved poster URL back into TorrServer MatriX so Lampa/Smart TV see it.
pub async fn sync_poster_to_matrix(
    http: &Client,
    matrix_url: &str,
    infohash: &str,
    poster_url: &str,
    title: &str,
) {
    let hash = infohash.trim();
    let poster = poster_url.trim();
    if hash.len() < 32 || !poster.starts_with("http") {
        return;
    }
    let endpoint = format!("{}/torrents", matrix_url.trim_end_matches('/'));
    let _ = http
        .post(&endpoint)
        .json(&serde_json::json!({
            "action": "set",
            "hash": hash,
            "title": title.trim(),
            "poster": poster,
        }))
        .timeout(Duration::from_secs(4))
        .send()
        .await;
}

/// Removes expired cache entries and any standalone frame/image dumps inside `UserData/cache/posters`.
pub fn prune_cache_frames(userdata_dir: &Path) -> Result<(usize, u64), String> {
    let dir = userdata_dir.join("cache").join("posters");
    if !dir.exists() {
        return Ok((0, 0));
    }
    let now = Utc::now().timestamp();
    let mut removed = 0usize;
    let mut freed = 0u64;
    let rd = fs::read_dir(&dir).map_err(|e| format!("Read cache dir failed: {e}"))?;
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let should_remove = if ext == "json" {
            fs::read_to_string(&p)
                .ok()
                .and_then(|s| serde_json::from_str::<ResolvedMetadata>(&s).ok())
                .map(|m| now - m.fetched_at > CACHE_TTL_SECS)
                .unwrap_or(true)
        } else {
            matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "tmp")
        };
        if should_remove {
            let sz = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if fs::remove_file(&p).is_ok() {
                removed += 1;
                freed = freed.saturating_add(sz);
            }
        }
    }
    Ok((removed, freed))
}
