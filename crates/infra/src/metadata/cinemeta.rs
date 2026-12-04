use reqwest::Client;
use serde_json::Value;
use torrserver_core::{percent_encode_basic, MetadataSource, TorrentMetadata};

use crate::metadata::matcher::{title_matches_candidate, year_matches_with_tolerance};
use crate::metadata::providers::{is_http_url, push_unique_frame};

/// P3: Keyless Stremio Cinemeta direct lookup by IMDb ID (`tt...`).
/// Provides HD poster, backdrop frame, IMDb rating, synopsis, genres, and runtime without API keys.
pub async fn apply_level_cinemeta_by_id(
    client: &Client,
    meta: &mut TorrentMetadata,
    imdb_id: &str,
    is_series: bool,
) -> bool {
    let tt = imdb_id.trim();
    if !tt.starts_with("tt") || tt.len() < 6 {
        return false;
    }
    let kinds = if is_series {
        ["series", "movie"]
    } else {
        ["movie", "series"]
    };
    for kind in kinds {
        let url = format!("https://v3-cinemeta.strem.io/meta/{kind}/{tt}.json");
        let Ok(resp) = client.get(&url).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(val) = resp.json::<Value>().await else {
            continue;
        };
        let Some(obj) = val.get("meta").filter(|v| v.is_object()) else {
            continue;
        };
        if apply_cinemeta_object(meta, obj) {
            return true;
        }
    }
    false
}

/// P3: Keyless Stremio Cinemeta search lookup by title + year tolerance.
/// Returns matched `imdb_id` (`tt...`) so downstream Wikidata/Kinopoisk lookups can chain off it.
pub async fn apply_level_cinemeta_search(
    client: &Client,
    meta: &mut TorrentMetadata,
    queries: &[String],
    year_hint: Option<u16>,
    max_year_diff: u16,
    is_series: bool,
) -> Option<String> {
    let kinds = if is_series {
        ["series", "movie"]
    } else {
        ["movie", "series"]
    };
    for q in queries {
        let trimmed = q.trim();
        if trimmed.chars().count() < 2 {
            continue;
        }
        for kind in kinds {
            let url = format!(
                "https://v3-cinemeta.strem.io/catalog/{kind}/top/search={}.json",
                percent_encode_basic(trimmed)
            );
            let Ok(resp) = client.get(&url).send().await else {
                continue;
            };
            if !resp.status().is_success() {
                continue;
            }
            let Ok(val) = resp.json::<Value>().await else {
                continue;
            };
            let Some(arr) = val.get("metas").and_then(Value::as_array) else {
                continue;
            };
            let best = arr
                .iter()
                .filter_map(|item| {
                    score_cinemeta_candidate(item, trimmed, year_hint, max_year_diff)
                        .map(|sc| (sc, item))
                })
                .max_by_key(|(sc, _)| *sc)
                .map(|(_, item)| item);

            if let Some(hit) = best {
                apply_cinemeta_object(meta, hit);
                if let Some(tt) = hit
                    .get("imdb_id")
                    .or_else(|| hit.get("id"))
                    .and_then(Value::as_str)
                    .filter(|s| s.starts_with("tt"))
                {
                    return Some(tt.to_string());
                }
                if meta.poster_url.is_some() {
                    return None;
                }
            }
        }
    }
    None
}

fn score_cinemeta_candidate(
    item: &Value,
    query: &str,
    year_hint: Option<u16>,
    max_year_diff: u16,
) -> Option<i32> {
    let name = item.get("name").and_then(Value::as_str)?;
    if !title_matches_candidate(query, name) {
        return None;
    }
    let cand_year = extract_cinemeta_year(item);
    if !year_matches_with_tolerance(cand_year, year_hint, max_year_diff) {
        return None;
    }
    let mut score = 100i32;
    if let (Some(cy), Some(yh)) = (cand_year, year_hint) {
        if cy == yh {
            score += 40;
        } else if cy.abs_diff(yh) == 1 {
            score += 20;
        }
    }
    if item
        .get("poster")
        .and_then(Value::as_str)
        .map(is_http_url)
        .unwrap_or(false)
    {
        score += 25;
    }
    if item
        .get("imdb_id")
        .or_else(|| item.get("id"))
        .and_then(Value::as_str)
        .map(|s| s.starts_with("tt"))
        .unwrap_or(false)
    {
        score += 15;
    }
    Some(score)
}

fn extract_cinemeta_year(item: &Value) -> Option<u16> {
    for key in ["releaseInfo", "year"] {
        if let Some(v) = item.get(key) {
            if let Some(n) = v.as_u64() {
                if (1900..=2100).contains(&n) {
                    return Some(n as u16);
                }
            }
            if let Some(s) = v.as_str() {
                if let Some(y) = s.trim().get(0..4).and_then(|p| p.parse::<u16>().ok()) {
                    if (1900..=2100).contains(&y) {
                        return Some(y);
                    }
                }
            }
        }
    }
    None
}

fn apply_cinemeta_object(meta: &mut TorrentMetadata, obj: &Value) -> bool {
    let mut updated = false;
    if meta.poster_url.is_none() {
        if let Some(p) = obj.get("poster").and_then(Value::as_str) {
            if is_http_url(p) && torrserver_core::is_valid_poster_url(p) {
                meta.poster_url = Some(p.to_string());
                push_unique_frame(&mut meta.frames, p.to_string(), "Cinemeta Poster");
                updated = true;
            }
        }
    }
    if let Some(bg) = obj.get("background").and_then(Value::as_str) {
        if is_http_url(bg) {
            push_unique_frame(&mut meta.frames, bg.to_string(), "Cinemeta Backdrop");
        }
    }
    if meta.original_title.is_empty() {
        if let Some(name) = obj.get("name").and_then(Value::as_str) {
            if !name.trim().is_empty() {
                meta.original_title = name.trim().to_string();
                if meta.title.trim().is_empty() {
                    meta.title = name.trim().to_string();
                }
            }
        }
    }
    if meta.year.is_none() {
        meta.year = extract_cinemeta_year(obj);
    }
    if meta.rating_imdb.is_none() {
        let rating = obj.get("imdbRating").and_then(|v| {
            v.as_f64()
                .map(|f| f as f32)
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f32>().ok()))
        });
        if let Some(r) = rating.filter(|&v| v > 0.0 && v <= 10.0) {
            meta.rating_imdb = Some(r);
            updated = true;
        }
    }
    if meta.synopsis.is_empty() {
        if let Some(desc) = obj.get("description").and_then(Value::as_str) {
            if desc.trim().len() >= 16 {
                meta.synopsis = desc.trim().to_string();
                updated = true;
            }
        }
    }
    if meta.genres.is_empty() {
        if let Some(arr) = obj.get("genres").and_then(Value::as_array) {
            meta.genres = arr
                .iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .take(4)
                .collect();
        }
    }
    if meta.countries.is_empty() {
        if let Some(c) = obj.get("country").and_then(Value::as_str) {
            let list: Vec<String> = c
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .take(3)
                .collect();
            if !list.is_empty() {
                meta.countries = list;
            }
        }
    }
    if meta.runtime_min.is_none() {
        if let Some(rt) = obj.get("runtime").and_then(Value::as_str) {
            let digits: String = rt.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(m) = digits.parse::<u16>() {
                if m > 0 && m < 1000 {
                    meta.runtime_min = Some(m);
                }
            }
        }
    }
    if updated && meta.source == MetadataSource::FallbackTitle {
        meta.source = MetadataSource::CinemetaApi;
    }
    updated
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn applies_cinemeta_meta_object() {
        let obj = json!({
            "id": "tt0133093",
            "name": "The Matrix",
            "releaseInfo": "1999",
            "imdbRating": "8.7",
            "poster": "https://images.metahub.space/poster/medium/tt0133093/img",
            "background": "https://images.metahub.space/background/medium/tt0133093/img",
            "description": "A computer hacker learns about the true nature of his reality.",
            "genres": ["Action", "Sci-Fi"],
            "runtime": "136 min"
        });
        let mut meta = TorrentMetadata::fallback("abc", "Матрица", 1000);
        assert!(apply_cinemeta_object(&mut meta, &obj));
        assert_eq!(meta.source, MetadataSource::CinemetaApi);
        assert_eq!(meta.runtime_min, Some(136));
        assert!(meta.rating_imdb.unwrap() > 8.6);
        assert!(meta.poster_url.is_some());
    }
}
