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
use crate::backend::metadata_cache::CACHE_TTL_SECS;
use crate::backend::metadata_match::{
    extract_clean_variants, has_cyrillic, is_bogus_poster_url, title_match_score, year_matches,
    BROWSER_UA, WIKIDATA_UA,
};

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

async fn try_imdb_suggest(http: &Client, term: &str, year_hint: Option<u16>) -> Option<ResolvedMetadata> {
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
    let resp = http.get(&url_str).header("User-Agent", BROWSER_UA).timeout(Duration::from_secs(6)).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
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
        if sim < 48 || !year_matches(year, year_hint, 1) {
            continue;
        }
        let poster_url = cand
            .get("i")
            .and_then(|i| i.get("imageUrl"))
            .and_then(Value::as_str)
            .filter(|u| !is_bogus_poster_url(u))
            .map(|s| s.replace("_V1_.", "_V1_UX360_."));
        let score = sim
            + if poster_url.is_some() { 15 } else { 0 }
            + if year == year_hint && year_hint.is_some() { 20 } else { 0 };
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
                },
            ));
        }
    }
    best.map(|(_, m)| m)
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
        .header("User-Agent", WIKIDATA_UA)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let item: Value = resp.json().await.ok()?;
    let page_type = item.get("type").and_then(Value::as_str).unwrap_or("");
    if page_type == "disambiguation" {
        return None;
    }
    let title = item.get("title").and_then(Value::as_str)?.trim().to_string();
    let short_desc = item
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase();
    let full_extract = item.get("extract").and_then(Value::as_str).unwrap_or("");
    let extract_low = full_extract.to_lowercase();
    let hay = format!("{short_desc} {extract_low}");
    let media_keywords = [
        "фильм", "сериал", "телесериал", "мультфильм", "анимацион", "аниме",
        "кинолент", "кинофильм", "режиссёр", "режиссер", "комедий", "драматич",
        "триллер", "боевик", "мелодрам", "хоррор", "документальн",
        "мини-сериал", "телефильм", "мультсериал", "кинематограф",
    ];
    if !media_keywords.iter().any(|k| hay.contains(k)) {
        return None;
    }
    let description = full_extract.chars().take(360).collect::<String>();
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
    let (variants, parsed_year) = extract_clean_variants(raw_title);
    let primary = variants.first().cloned().unwrap_or_else(|| raw_title.trim().to_string());
    if primary.len() < 2 {
        return None;
    }
    let y_hint = year_hint.or(parsed_year);
    let cache_key = format!("v3|{}|{}|{}", primary, y_hint.unwrap_or(0), if is_series { "tv" } else { "mv" });
    if !force_refresh {
        if let Some(hit) = read_cached(userdata_dir, &cache_key) {
            return Some(hit);
        }
    }

    let t0 = Instant::now();
    let (kp_key, tmdb_key) = read_local_keys(userdata_dir);
    let ru_term = variants.iter().find(|v| has_cyrillic(v)).map(String::as_str);
    let en_term = variants.iter().find(|v| !has_cyrillic(v)).map(String::as_str);
    let best_ru = ru_term.unwrap_or(primary.as_str());
    let best_en = en_term.unwrap_or(primary.as_str());

    let mut result: Option<ResolvedMetadata> = None;

    if cfg.enable_kp_api && !kp_key.is_empty() { result = try_kinopoisk(http, &kp_key, best_ru).await; }
    if result.is_none() && cfg.enable_tmdb_api && !tmdb_key.is_empty() {
        result = try_tmdb(http, &tmdb_key, best_ru, is_series).await;
        if result.is_none() && best_en != best_ru { result = try_tmdb(http, &tmdb_key, best_en, is_series).await; }
    }
    if result.is_none() && ru_term.is_some() && cfg.prefer_ru_for_cyrillic && cfg.enable_itunes {
        result = try_itunes_ru(http, best_ru).await;
    }
    if result.is_none() && ru_term.is_some() && cfg.prefer_ru_for_cyrillic && cfg.enable_ruwiki {
        result = try_ruwiki(http, best_ru).await;
    }
    if result.is_none() && is_series && cfg.enable_tvmaze {
        result = try_tvmaze(http, best_en).await;
    }
    if result.is_none() && cfg.enable_imdb && en_term.is_some() {
        result = try_imdb_suggest(http, best_en, y_hint).await;
    }
    if result.is_none() && cfg.enable_itunes && !(ru_term.is_some() && cfg.prefer_ru_for_cyrillic) {
        result = try_itunes_ru(http, best_en).await;
    }
    if result.is_none() && cfg.enable_tvmaze && !is_series {
        result = try_tvmaze(http, best_en).await;
    }
    if result.is_none() && cfg.enable_ruwiki && !(ru_term.is_some() && cfg.prefer_ru_for_cyrillic) {
        result = try_ruwiki(http, best_ru).await;
    }

    if let Some(mut meta) = result {
        if meta.poster_url.as_deref().map(is_bogus_poster_url).unwrap_or(false) {
            meta.poster_url = None;
        }
        if meta.year.is_none() { meta.year = y_hint; }
        meta.latency_ms = t0.elapsed().as_millis() as u64;
        write_cached(userdata_dir, &cache_key, &meta);
        return Some(meta);
    }
    None
}
