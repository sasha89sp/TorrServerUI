//! Keyless Kinopoisk & IMDb rating enrichment for Tauri v2.
//! Chains Wikidata (P2603 / P345) -> rating.kinopoisk.ru/{kp_id}.xml
//! -> IMDb suggest -> Stremio Cinemeta (imdbRating) with a dedicated
//! `UserData/cache/ratings/` cache so stale poster-only JSON files
//! with null ratings never hide real scores.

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

const RATINGS_HIT_TTL_SECS: i64 = 14 * 86_400;
const RATINGS_MISS_TTL_SECS: i64 = 86_400;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CachedRatings {
    pub kp_rating: Option<f64>,
    pub imdb_rating: Option<f64>,
    pub kp_id: Option<u64>,
    pub imdb_id: Option<String>,
    pub poster_url: Option<String>,
    pub fetched_at: i64,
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
    userdata_dir
        .join("cache")
        .join("ratings")
        .join(format!("{}.json", &hex[..24]))
}

fn read_cache(userdata_dir: &Path, key: &str) -> Option<CachedRatings> {
    let raw = fs::read_to_string(cache_path(userdata_dir, key)).ok()?;
    let c: CachedRatings = serde_json::from_str(&raw).ok()?;
    let age = Utc::now().timestamp() - c.fetched_at;
    let ttl = if c.kp_rating.is_some() || c.imdb_rating.is_some() {
        RATINGS_HIT_TTL_SECS
    } else {
        RATINGS_MISS_TTL_SECS
    };
    if age > ttl {
        return None;
    }
    Some(c)
}

fn write_cache(userdata_dir: &Path, key: &str, c: &CachedRatings) {
    let p = cache_path(userdata_dir, key);
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec(c) {
        let _ = fs::write(p, bytes);
    }
}

fn round_one(val: f64) -> f64 {
    (val * 10.0).round() / 10.0
}

fn extract_xml_tag_f64(xml: &str, tag: &str) -> Option<f64> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let start = xml.find(&open)?;
    let rest = &xml[start + open.len()..];
    let gt = rest.find('>')? + 1;
    let body = &rest[gt..];
    let end = body.find(&close)?;
    body[..end]
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|&v| v > 0.0 && v <= 10.0)
        .map(round_one)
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
    // P577 = publication date, P580 = start time (for TV series)
    for prop in ["P577", "P580"] {
        if let Some(arr) = entity.pointer(&format!("/claims/{prop}")).and_then(Value::as_array) {
            for claim in arr {
                if let Some(t) = claim
                    .pointer("/mainsnak/datavalue/value/time")
                    .and_then(Value::as_str)
                {
                    let trimmed = t.trim_start_matches('+');
                    if let Some(y) = trimmed.get(0..4).and_then(|s| s.parse::<u16>().ok()) {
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
        "https://www.wikidata.org/w/api.php?action=wbsearchentities&search={}&language={lang}&uselang={lang}&limit=6&format=json",
        percent_encode_basic(term)
    );
    let resp = http
        .get(&search_url)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?;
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
            let score = if is_media_description(desc) { 20 } else { 0 };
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
    let ent_resp = http
        .get(&ent_url)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?;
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
        if let (Some(ey), Some(yh)) = (ent_year, year_hint) {
            if ey.abs_diff(yh) > 2 {
                continue;
            }
        }
        let mut score = base_score;
        if kp_id.is_some() {
            score += 30;
        }
        if imdb_id.is_some() {
            score += 20;
        }
        if let (Some(ey), Some(yh)) = (ent_year, year_hint) {
            if ey == yh {
                score += 25;
            } else if ey.abs_diff(yh) == 1 {
                score += 10;
            }
        }
        let en_label = ent
            .pointer("/labels/en/value")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let hit = WikidataHit {
            kp_id,
            imdb_id,
            en_label,
        };
        if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
            best = Some((score, hit));
        }
    }
    best.map(|(_, h)| h)
}

async fn fetch_kp_xml_ratings(http: &Client, kp_id: u64) -> (Option<f64>, Option<f64>) {
    let url = format!("https://rating.kinopoisk.ru/{kp_id}.xml");
    let Ok(resp) = http.get(&url).timeout(Duration::from_secs(6)).send().await else {
        return (None, None);
    };
    if !resp.status().is_success() {
        return (None, None);
    }
    let Ok(xml) = resp.text().await else {
        return (None, None);
    };
    (
        extract_xml_tag_f64(&xml, "kp_rating"),
        extract_xml_tag_f64(&xml, "imdb_rating"),
    )
}

async fn lookup_imdb_id_suggest(http: &Client, term: &str) -> Option<String> {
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
    let resp = http.get(&url).timeout(Duration::from_secs(5)).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    val.get("d")?
        .as_array()?
        .iter()
        .filter_map(|it| it.get("id").and_then(Value::as_str))
        .find(|id| id.starts_with("tt") && id.len() >= 6)
        .map(ToString::to_string)
}

fn parse_cinemeta_rating(obj: &Value) -> Option<f64> {
    obj.get("imdbRating")
        .and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
        })
        .filter(|&r| r > 0.0 && r <= 10.0)
        .map(round_one)
}

async fn fetch_cinemeta_by_id(
    http: &Client,
    imdb_id: &str,
    is_series: bool,
) -> (Option<f64>, Option<String>) {
    let kinds = if is_series { ["series", "movie"] } else { ["movie", "series"] };
    for kind in kinds {
        let url = format!("https://v3-cinemeta.strem.io/meta/{kind}/{imdb_id}.json");
        let Ok(resp) = http.get(&url).timeout(Duration::from_secs(5)).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(val) = resp.json::<Value>().await else { continue; };
        let Some(obj) = val.get("meta") else { continue; };
        let rating = parse_cinemeta_rating(obj);
        let poster = obj
            .get("poster")
            .and_then(Value::as_str)
            .filter(|s| s.starts_with("http"))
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
    for kind in kinds {
        let url = format!(
            "https://v3-cinemeta.strem.io/catalog/{kind}/top/search={}.json",
            percent_encode_basic(term)
        );
        let Ok(resp) = http.get(&url).timeout(Duration::from_secs(5)).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(val) = resp.json::<Value>().await else { continue; };
        let Some(arr) = val.get("metas").and_then(Value::as_array) else { continue; };
        for item in arr.iter().take(5) {
            if let Some(yh) = year_hint {
                let iy = item
                    .get("releaseInfo")
                    .or_else(|| item.get("year"))
                    .and_then(|v| {
                        v.as_u64()
                            .map(|n| n as u16)
                            .or_else(|| v.as_str().and_then(|s| s.get(0..4)?.parse::<u16>().ok()))
                    });
                if let Some(cy) = iy {
                    if cy.abs_diff(yh) > 2 {
                        continue;
                    }
                }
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
                .filter(|s| s.starts_with("http"))
                .map(ToString::to_string);
            if rating.is_some() || tt.is_some() {
                return (rating, tt, poster);
            }
        }
    }
    (None, None, None)
}

fn has_latin_word(s: &str) -> bool {
    s.split_whitespace()
        .any(|w| w.chars().filter(|c| c.is_ascii_alphabetic()).count() >= 3)
}

/// Fetches missing Kinopoisk & IMDb ratings keylessly and merges them into `ResolvedMetadata`.
pub async fn enrich_metadata_with_ratings(
    http: &Client,
    userdata_dir: &Path,
    raw_title: &str,
    year_hint: Option<u16>,
    is_series: bool,
    force_refresh: bool,
    existing: Option<ResolvedMetadata>,
) -> Option<ResolvedMetadata> {
    if let Some(ref m) = existing {
        if m.kp_rating.is_some() && m.imdb_rating.is_some() {
            return existing;
        }
    }

    let (clean, parsed_year) = torrserver_core::clean_media_title(raw_title.trim());
    let term = if clean.is_empty() { raw_title.trim().to_string() } else { clean };
    if term.len() < 2 {
        return existing;
    }
    let y_hint = year_hint.or(parsed_year);
    let key = format!("{}|{}|{}", term, y_hint.unwrap_or(0), if is_series { "tv" } else { "mv" });

    let cached = if force_refresh {
        None
    } else {
        read_cache(userdata_dir, &key)
    };

    let ratings = if let Some(c) = cached {
        c
    } else {
        let mut out = CachedRatings {
            kp_rating: existing.as_ref().and_then(|m| m.kp_rating),
            imdb_rating: existing.as_ref().and_then(|m| m.imdb_rating),
            fetched_at: Utc::now().timestamp(),
            ..Default::default()
        };

        let cyr = term.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
        let mut wd = lookup_wikidata(http, &term, y_hint, if cyr { "ru" } else { "en" }).await;
        if wd.is_none() && cyr {
            wd = lookup_wikidata(http, &term, y_hint, "en").await;
        }
        let en_query = wd.as_ref().and_then(|h| h.en_label.clone());
        if let Some(hit) = wd {
            out.kp_id = hit.kp_id;
            out.imdb_id = hit.imdb_id;
        }

        // 1. Kinopoisk XML returns BOTH kp_rating and imdb_rating without any API key.
        if let Some(kp_id) = out.kp_id {
            let (kp_r, imdb_r) = fetch_kp_xml_ratings(http, kp_id).await;
            if out.kp_rating.is_none() {
                out.kp_rating = kp_r;
            }
            if out.imdb_rating.is_none() {
                out.imdb_rating = imdb_r;
            }
            if out.poster_url.is_none() {
                out.poster_url = Some(format!("https://st.kp.yandex.net/images/film_big/{kp_id}.jpg"));
            }
        }

        // 2. Fallback IMDb ID via suggestion API if Wikidata had none.
        if out.imdb_id.is_none() && out.imdb_rating.is_none() {
            if let Some(q) = en_query.as_deref().or_else(|| if has_latin_word(&term) { Some(term.as_str()) } else { None }) {
                out.imdb_id = lookup_imdb_id_suggest(http, q).await;
            }
        }

        // 3. Stremio Cinemeta direct lookup by IMDb ID for real imdbRating.
        if out.imdb_rating.is_none() {
            if let Some(ref tt) = out.imdb_id {
                let (r, poster) = fetch_cinemeta_by_id(http, tt, is_series).await;
                out.imdb_rating = r;
                if out.poster_url.is_none() {
                    out.poster_url = poster;
                }
            }
        }

        // 4. Cinemeta catalog search fallback (Latin or Wikidata EN label).
        if out.imdb_rating.is_none() {
            if let Some(q) = en_query.as_deref().or_else(|| if has_latin_word(&term) { Some(term.as_str()) } else { None }) {
                let (r, tt, poster) = search_cinemeta_rating(http, q, y_hint, is_series).await;
                out.imdb_rating = r;
                if out.imdb_id.is_none() {
                    out.imdb_id = tt;
                }
                if out.poster_url.is_none() {
                    out.poster_url = poster;
                }
            }
        }

        write_cache(userdata_dir, &key, &out);
        out
    };

    if let Some(mut meta) = existing {
        if meta.kp_rating.is_none() {
            meta.kp_rating = ratings.kp_rating;
        }
        if meta.imdb_rating.is_none() {
            meta.imdb_rating = ratings.imdb_rating;
        }
        if meta.poster_url.is_none() {
            meta.poster_url = ratings.poster_url;
        }
        return Some(meta);
    }

    if ratings.kp_rating.is_some() || ratings.imdb_rating.is_some() || ratings.poster_url.is_some() {
        return Some(ResolvedMetadata {
            title: term,
            year: y_hint,
            poster_url: ratings.poster_url,
            description: String::new(),
            kp_rating: ratings.kp_rating,
            imdb_rating: ratings.imdb_rating,
            source: if ratings.kp_rating.is_some() {
                "Kinopoisk".to_string()
            } else {
                "IMDb / Cinemeta".to_string()
            },
            cached: false,
            latency_ms: 0,
            fetched_at: Utc::now().timestamp(),
        });
    }

    None
}
