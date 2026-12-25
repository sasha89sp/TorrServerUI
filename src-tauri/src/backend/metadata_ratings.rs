//! Keyless Kinopoisk & IMDb rating enrichment for Tauri v2.
//! Chains: RuTor topic HTML -> Wikidata (P2603 / P345) -> rating.kinopoisk.ru/{kp_id}.xml
//! -> verified IMDb suggest -> verified Stremio Cinemeta (`imdbRating`) with a v2
//! `UserData/cache/ratings/` cache so old glued-title null entries are replaced automatically.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use torrserver_core::percent_encode_basic;

use crate::backend::metadata_cascade::ResolvedMetadata;
use crate::backend::metadata_match::{
    extract_clean_variants, fetch_rutor_topic_ratings, has_cyrillic, has_latin_word,
    is_bogus_poster_url, title_match_score, year_matches, BROWSER_UA, WIKIDATA_UA,
};

const RATINGS_HIT_TTL_SECS: i64 = 14 * 86_400;
const RATINGS_MISS_TTL_SECS: i64 = 20 * 60;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CachedRatings {
    pub kp_rating: Option<f64>,
    pub imdb_rating: Option<f64>,
    pub kp_id: Option<u64>,
    pub imdb_id: Option<String>,
    pub poster_url: Option<String>,
    pub fetched_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diag: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct WikidataHit {
    kp_id: Option<u64>,
    imdb_id: Option<String>,
    en_label: Option<String>,
}

fn cache_path(userdata_dir: &Path, key: &str) -> PathBuf {
    let mut h = Sha256::new();
    h.update(key.to_lowercase().trim().as_bytes());
    let hex = format!("{:x}", h.finalize());
    userdata_dir.join("cache").join("ratings").join(format!("{}.json", &hex[..24]))
}

fn read_cache(userdata_dir: &Path, key: &str) -> Option<CachedRatings> {
    let c: CachedRatings = serde_json::from_str(&fs::read_to_string(cache_path(userdata_dir, key)).ok()?).ok()?;
    let ttl = if c.kp_rating.is_some() || c.imdb_rating.is_some() { RATINGS_HIT_TTL_SECS } else { RATINGS_MISS_TTL_SECS };
    if Utc::now().timestamp() - c.fetched_at > ttl { return None; }
    Some(c)
}

fn write_cache(userdata_dir: &Path, key: &str, c: &CachedRatings) {
    let p = cache_path(userdata_dir, key);
    if let Some(parent) = p.parent() { let _ = fs::create_dir_all(parent); }
    if let Ok(bytes) = serde_json::to_vec(c) { let _ = fs::write(p, bytes); }
}

fn round_one(val: f64) -> f64 { (val * 10.0).round() / 10.0 }

fn extract_xml_tag_f64(xml: &str, tag: &str) -> Option<f64> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let rest = &xml[xml.find(&open)? + open.len()..];
    let body = &rest[rest.find('>')? + 1..];
    body[..body.find(&close)?].trim().parse::<f64>().ok().filter(|&v| v > 0.0 && v <= 10.0).map(round_one)
}

fn is_media_description(desc: &str) -> bool {
    let low = desc.to_lowercase();
    let ok_kw = [
        "фильм", "сериал", "мультфильм", "аниме", "кино", "картина", "мини-сериал",
        "film", "movie", "series", "television", "tv", "animated", "anime", "sitcom", "drama",
    ];
    let bad_kw = [
        "песня", "альбом", "сингл", "роман", "книга", "повесть", "город", "река", "группа",
        "song", "album", "novel", "book", "city", "river", "band", "video game", "компьютерная игра",
    ];
    if bad_kw.iter().any(|k| low.contains(k)) && !ok_kw.iter().any(|k| low.contains(k)) {
        return false;
    }
    ok_kw.iter().any(|k| low.contains(k))
}

fn extract_wikidata_year(entity: &Value) -> Option<u16> {
    for prop in ["P577", "P580"] {
        if let Some(arr) = entity.pointer(&format!("/claims/{prop}")).and_then(Value::as_array) {
            for claim in arr {
                if let Some(t) = claim.pointer("/mainsnak/datavalue/value/time").and_then(Value::as_str) {
                    if let Some(y) = t.trim_start_matches('+').get(0..4).and_then(|s| s.parse::<u16>().ok()) {
                        if (1900..=2100).contains(&y) {
                            return Some(y);
                        }
                    }
                }
            }
        }
    }
    None
}

async fn lookup_wikidata(
    http: &Client,
    term: &str,
    year_hint: Option<u16>,
    lang: &str,
) -> Option<WikidataHit> {
    let search_url = format!(
        "https://www.wikidata.org/w/api.php?action=wbsearchentities&search={}&language={lang}&uselang={lang}&limit=8&format=json",
        percent_encode_basic(term)
    );
    let resp = http.get(&search_url).header("User-Agent", WIKIDATA_UA).timeout(Duration::from_secs(6)).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let arr = val.get("search")?.as_array()?;
    let qids: Vec<(String, i32)> = arr
        .iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_str()?.to_string();
            let desc = item.get("description").and_then(Value::as_str).unwrap_or("");
            let label = item.get("label").and_then(Value::as_str).unwrap_or("");
            let sim = title_match_score(term, label);
            if sim < 40 {
                return None;
            }
            let score = sim + if is_media_description(desc) { 25 } else { 0 };
            Some((id, score))
        })
        .collect();
    if qids.is_empty() {
        return None;
    }

    let ids_param = qids.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>().join("|");
    let ent_url = format!(
        "https://www.wikidata.org/w/api.php?action=wbgetentities&ids={ids_param}&props=claims|labels&languages=en|ru&format=json"
    );
    let ent_resp = http.get(&ent_url).header("User-Agent", WIKIDATA_UA).timeout(Duration::from_secs(6)).send().await.ok()?;
    if !ent_resp.status().is_success() {
        return None;
    }
    let ent_val: Value = ent_resp.json().await.ok()?;
    let entities = ent_val.get("entities")?.as_object()?;

    let mut best: Option<(i32, WikidataHit)> = None;
    for (qid, base_score) in qids {
        let Some(ent) = entities.get(&qid) else { continue; };
        let kp_id = ent
            .pointer("/claims/P2603/0/mainsnak/datavalue/value")
            .and_then(Value::as_str)
            .and_then(|s| s.trim().parse::<u64>().ok());
        let imdb_id = ent
            .pointer("/claims/P345/0/mainsnak/datavalue/value")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| s.starts_with("tt"))
            .map(ToString::to_string);
        if kp_id.is_none() && imdb_id.is_none() {
            continue;
        }
        let ent_year = extract_wikidata_year(ent);
        if !year_matches(ent_year, year_hint, 2) {
            continue;
        }
        let mut score = base_score;
        if kp_id.is_some() { score += 30; }
        if imdb_id.is_some() { score += 20; }
        if let (Some(ey), Some(yh)) = (ent_year, year_hint) {
            score += if ey == yh { 25 } else if ey.abs_diff(yh) == 1 { 10 } else { 0 };
        }
        let en_label = ent
            .pointer("/labels/en/value")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let hit = WikidataHit { kp_id, imdb_id, en_label };
        if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
            best = Some((score, hit));
        }
    }
    best.map(|(_, h)| h)
}

async fn fetch_kp_xml_ratings(http: &Client, kp_id: u64) -> (Option<f64>, Option<f64>) {
    let url = format!("https://rating.kinopoisk.ru/{kp_id}.xml");
    let Ok(resp) = http.get(&url).header("User-Agent", BROWSER_UA).timeout(Duration::from_secs(6)).send().await else {
        return (None, None);
    };
    if !resp.status().is_success() {
        return (None, None);
    }
    let Ok(xml) = resp.text().await else { return (None, None); };
    (extract_xml_tag_f64(&xml, "kp_rating"), extract_xml_tag_f64(&xml, "imdb_rating"))
}

async fn lookup_imdb_id_suggest(http: &Client, term: &str, year_hint: Option<u16>) -> Option<String> {
    let clean: String = term
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || c.is_whitespace())
        .collect();
    let trimmed = clean.trim();
    if trimmed.chars().filter(|c| c.is_ascii_alphabetic()).count() < 2 {
        return None;
    }
    let first = trimmed.chars().next()?;
    let encoded = trimmed.replace(' ', "_");
    let url = format!("https://v3.sg.media-imdb.com/suggestion/{first}/{encoded}.json");
    let resp = http.get(&url).header("User-Agent", BROWSER_UA).timeout(Duration::from_secs(5)).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let mut best: Option<(i32, String)> = None;
    for cand in val.get("d")?.as_array()? {
        let id = cand.get("id").and_then(Value::as_str).unwrap_or("");
        let qid = cand.get("qid").and_then(Value::as_str).unwrap_or("");
        if !id.starts_with("tt") || id.len() < 6 {
            continue;
        }
        if !qid.is_empty() && !matches!(qid, "movie" | "tvSeries" | "tvMiniSeries" | "tvMovie" | "video" | "short") {
            continue;
        }
        let label = cand.get("l").and_then(Value::as_str).unwrap_or("");
        let cy = cand.get("y").and_then(Value::as_u64).map(|y| y as u16);
        let sim = title_match_score(term, label);
        if sim < 48 || !year_matches(cy, year_hint, 1) {
            continue;
        }
        let score = sim + if cy == year_hint && year_hint.is_some() { 20 } else { 0 };
        if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
            best = Some((score, id.to_string()));
        }
    }
    best.map(|(_, id)| id)
}

fn parse_cinemeta_rating(obj: &Value) -> Option<f64> {
    obj.get("imdbRating")
        .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok())))
        .filter(|&r| r > 0.0 && r <= 10.0)
        .map(round_one)
}

async fn fetch_cinemeta_by_id(http: &Client, imdb_id: &str, is_series: bool) -> (Option<f64>, Option<String>) {
    let kinds = if is_series { ["series", "movie"] } else { ["movie", "series"] };
    for kind in kinds {
        let url = format!("https://v3-cinemeta.strem.io/meta/{kind}/{imdb_id}.json");
        let Ok(resp) = http.get(&url).header("User-Agent", BROWSER_UA).timeout(Duration::from_secs(5)).send().await else { continue; };
        if !resp.status().is_success() { continue; }
        let Ok(val) = resp.json::<Value>().await else { continue; };
        let Some(obj) = val.get("meta") else { continue; };
        let rating = parse_cinemeta_rating(obj);
        let poster = obj
            .get("poster")
            .and_then(Value::as_str)
            .filter(|s| !is_bogus_poster_url(s))
            .map(ToString::to_string);
        if rating.is_some() || poster.is_some() {
            return (rating, poster);
        }
    }
    (None, None)
}

async fn search_cinemeta_rating(
    http: &Client,
    term: &str,
    year_hint: Option<u16>,
    is_series: bool,
) -> (Option<f64>, Option<String>, Option<String>) {
    let kinds = if is_series { ["series", "movie"] } else { ["movie", "series"] };
    let mut best: Option<(i32, Option<f64>, Option<String>, Option<String>)> = None;
    for kind in kinds {
        let url = format!(
            "https://v3-cinemeta.strem.io/catalog/{kind}/top/search={}.json",
            percent_encode_basic(term)
        );
        let Ok(resp) = http.get(&url).header("User-Agent", BROWSER_UA).timeout(Duration::from_secs(5)).send().await else { continue; };
        if !resp.status().is_success() { continue; }
        let Ok(val) = resp.json::<Value>().await else { continue; };
        let Some(arr) = val.get("metas").and_then(Value::as_array) else { continue; };
        for item in arr.iter().take(6) {
            let name = item.get("name").and_then(Value::as_str).unwrap_or("");
            let sim = title_match_score(term, name);
            let iy = item
                .get("releaseInfo")
                .or_else(|| item.get("year"))
                .and_then(|v| {
                    v.as_u64()
                        .map(|n| n as u16)
                        .or_else(|| v.as_str().and_then(|s| s.get(0..4)?.parse::<u16>().ok()))
                });
            if sim < 48 || !year_matches(iy, year_hint, 1) {
                continue;
            }
            let tt = item
                .get("imdb_id")
                .or_else(|| item.get("id"))
                .and_then(Value::as_str)
                .filter(|s| s.starts_with("tt"))
                .map(ToString::to_string);
            let rating = parse_cinemeta_rating(item);
            let poster = item
                .get("poster")
                .and_then(Value::as_str)
                .filter(|s| !is_bogus_poster_url(s))
                .map(ToString::to_string);
            if rating.is_none() && tt.is_none() {
                continue;
            }
            let score = sim + if rating.is_some() { 15 } else { 0 } + if iy == year_hint && year_hint.is_some() { 20 } else { 0 };
            if best.as_ref().map(|(s, _, _, _)| score > *s).unwrap_or(true) {
                best = Some((score, rating, tt, poster));
            }
        }
    }
    best.map(|(_, r, tt, p)| (r, tt, p)).unwrap_or((None, None, None))
}

/// Fetches missing Kinopoisk & IMDb ratings keylessly using split RU/EN variants + RuTor topic HTML.
pub async fn enrich_metadata_with_ratings(
    http: &Client,
    userdata_dir: &Path,
    raw_title: &str,
    year_hint: Option<u16>,
    is_series: bool,
    force_refresh: bool,
    topic_url: Option<&str>,
    existing: Option<ResolvedMetadata>,
) -> Option<ResolvedMetadata> {
    if let Some(ref m) = existing {
        if m.kp_rating.is_some() && m.imdb_rating.is_some() {
            return existing;
        }
    }
    let (variants, parsed_year) = extract_clean_variants(raw_title);
    let primary = variants.first().cloned().unwrap_or_else(|| raw_title.trim().to_string());
    if primary.len() < 2 {
        return existing;
    }
    let y_hint = year_hint.or(parsed_year);
    let key = format!("v3|{}|{}|{}", primary, y_hint.unwrap_or(0), if is_series { "tv" } else { "mv" });

    let ratings = if !force_refresh {
        if let Some(c) = read_cache(userdata_dir, &key) {
            c
        } else {
            fetch_ratings_fresh(http, userdata_dir, &key, &variants, y_hint, is_series, topic_url, existing.as_ref()).await
        }
    } else {
        fetch_ratings_fresh(http, userdata_dir, &key, &variants, y_hint, is_series, topic_url, existing.as_ref()).await
    };

    if let Some(mut meta) = existing {
        if meta.kp_rating.is_none() { meta.kp_rating = ratings.kp_rating; }
        if meta.imdb_rating.is_none() { meta.imdb_rating = ratings.imdb_rating; }
        if meta.poster_url.as_deref().map(is_bogus_poster_url).unwrap_or(true) {
            meta.poster_url = ratings.poster_url;
        }
        return Some(meta);
    }
    if ratings.kp_rating.is_some() || ratings.imdb_rating.is_some() || ratings.poster_url.is_some() {
        return Some(ResolvedMetadata {
            title: primary,
            year: y_hint,
            poster_url: ratings.poster_url,
            description: String::new(),
            kp_rating: ratings.kp_rating,
            imdb_rating: ratings.imdb_rating,
            source: if ratings.kp_rating.is_some() { "Kinopoisk".to_string() } else { "IMDb / Cinemeta".to_string() },
            cached: false,
            latency_ms: 0,
            fetched_at: Utc::now().timestamp(),
        });
    }
    None
}

#[allow(clippy::too_many_arguments)]
async fn fetch_ratings_fresh(
    http: &Client,
    userdata_dir: &Path,
    cache_key: &str,
    variants: &[String],
    y_hint: Option<u16>,
    is_series: bool,
    topic_url: Option<&str>,
    existing: Option<&ResolvedMetadata>,
) -> CachedRatings {
    let mut out = CachedRatings {
        kp_rating: existing.and_then(|m| m.kp_rating),
        imdb_rating: existing.and_then(|m| m.imdb_rating),
        fetched_at: Utc::now().timestamp(),
        ..Default::default()
    };

    let mut diag_parts: Vec<String> = Vec::new();
    // 0. Direct RuTor topic page yields exact kp_id / imdb_id / ratings even for 2026 releases.
    if let Some(url) = topic_url.filter(|u| u.starts_with("http")) {
        let rt = fetch_rutor_topic_ratings(http, url).await;
        if let Some(d) = rt.diag { diag_parts.push(d); }
        if out.kp_id.is_none() { out.kp_id = rt.kp_id; }
        if out.imdb_id.is_none() { out.imdb_id = rt.imdb_id; }
        if out.kp_rating.is_none() { out.kp_rating = rt.kp_rating; }
        if out.imdb_rating.is_none() { out.imdb_rating = rt.imdb_rating; }
        if out.poster_url.is_none() { out.poster_url = rt.poster_url; }
    }

    // 1. Wikidata across each clean variant (RU + EN).
    let mut en_query: Option<String> = None;
    if out.kp_id.is_none() || out.imdb_id.is_none() {
        for v in variants {
            let lang = if has_cyrillic(v) { "ru" } else { "en" };
            if let Some(hit) = lookup_wikidata(http, v, y_hint, lang).await {
                if out.kp_id.is_none() { out.kp_id = hit.kp_id; }
                if out.imdb_id.is_none() { out.imdb_id = hit.imdb_id; }
                if en_query.is_none() { en_query = hit.en_label; }
                if out.kp_id.is_some() && out.imdb_id.is_some() { break; }
            }
        }
    }

    // 2. Kinopoisk XML returns BOTH kp_rating and imdb_rating keylessly.
    if let Some(kp_id) = out.kp_id {
        if out.kp_rating.is_none() || out.imdb_rating.is_none() {
            let (kp_r, imdb_r) = fetch_kp_xml_ratings(http, kp_id).await;
            if out.kp_rating.is_none() { out.kp_rating = kp_r; }
            if out.imdb_rating.is_none() { out.imdb_rating = imdb_r; }
        }
        if out.poster_url.is_none() {
            out.poster_url = Some(format!("https://st.kp.yandex.net/images/film_big/{kp_id}.jpg"));
        }
    }

    let latin_candidates: Vec<String> = {
        let mut list = Vec::new();
        if let Some(en) = en_query { list.push(en); }
        for v in variants {
            if has_latin_word(v) && !list.iter().any(|x| x.eq_ignore_ascii_case(v)) {
                list.push(v.clone());
            }
        }
        list
    };

    // 3. Verified IMDb ID via suggestion API.
    if out.imdb_id.is_none() && out.imdb_rating.is_none() {
        for q in &latin_candidates {
            if let Some(tt) = lookup_imdb_id_suggest(http, q, y_hint).await {
                out.imdb_id = Some(tt);
                break;
            }
        }
    }

    // 4. Stremio Cinemeta direct lookup by IMDb ID.
    if out.imdb_rating.is_none() {
        if let Some(ref tt) = out.imdb_id {
            let (r, poster) = fetch_cinemeta_by_id(http, tt, is_series).await;
            out.imdb_rating = r;
            if out.poster_url.is_none() { out.poster_url = poster; }
        }
    }

    // 5. Verified Cinemeta search fallback.
    if out.imdb_rating.is_none() {
        for q in &latin_candidates {
            let (r, tt, poster) = search_cinemeta_rating(http, q, y_hint, is_series).await;
            if r.is_some() || tt.is_some() {
                if out.imdb_rating.is_none() { out.imdb_rating = r; }
                if out.imdb_id.is_none() { out.imdb_id = tt; }
                if out.poster_url.is_none() { out.poster_url = poster; }
                if out.imdb_rating.is_some() { break; }
            }
        }
    }

    if out.kp_rating.is_none() && out.imdb_rating.is_none() {
        diag_parts.push(format!("v={}", variants.join("/")));
        if let Some(k) = out.kp_id { diag_parts.push(format!("kp_id={k}:empty")); }
        if let Some(ref tt) = out.imdb_id { diag_parts.push(format!("imdb_id={tt}:empty")); }
        if !diag_parts.is_empty() { out.diag = Some(diag_parts.join("; ")); }
    }
    write_cache(userdata_dir, cache_key, &out);
    out
}
