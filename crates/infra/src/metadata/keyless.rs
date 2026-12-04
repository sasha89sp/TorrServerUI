use reqwest::Client;
use serde_json::Value;
use torrserver_core::{percent_encode_basic, MetadataSource, TorrentMetadata};

use crate::metadata::matcher::{
    is_wikidata_media_description, title_matches_candidate, year_matches_with_tolerance,
};
use crate::metadata::providers::push_unique_frame;
use crate::metadata::tmdb_kp::extract_p2603_from_entity;

/// Result of resolving a Russian/Cyrillic title through Wikidata's `wbsearchentities` bridge.
#[derive(Debug, Clone, Default)]
pub struct WikidataBridgeHit {
    pub kp_id: Option<u64>,
    pub imdb_id: Option<String>,
    pub en_title: Option<String>,
    pub ru_title: Option<String>,
    pub ruwiki_title: Option<String>,
    pub year: Option<u16>,
}

/// P1: Keyless direct Russian HD poster from Kinopoisk using `kp_id`.
/// Probes public CDN poster URLs and verifies HTTP 200 + `image/*` content-type + real size
/// (rejects `no-poster` redirects and tiny placeholder GIFs).
pub async fn apply_kp_direct_poster(client: &Client, meta: &mut TorrentMetadata) -> bool {
    if meta.poster_url.is_some() {
        return false;
    }
    let Some(kp_id) = meta.kp_id.filter(|&id| id >= 100) else {
        return false;
    };

    let candidates = [
        format!("https://st.kp.yandex.net/images/film_big/{kp_id}.jpg"),
        format!("https://kinopoiskapiunofficial.tech/images/posters/kp/{kp_id}.jpg"),
    ];

    for url in candidates {
        if let Some(verified_url) = probe_kp_poster_url(client, &url).await {
            meta.poster_url = Some(verified_url.clone());
            push_unique_frame(&mut meta.frames, verified_url, "Kinopoisk Poster");
            if meta.source == MetadataSource::FallbackTitle {
                meta.source = MetadataSource::KinopoiskDirect;
            }
            return true;
        }
    }
    false
}

async fn probe_kp_poster_url(client: &Client, url: &str) -> Option<String> {
    let mut resp = client.head(url).send().await.ok()?;
    if resp.status() == reqwest::StatusCode::METHOD_NOT_ALLOWED {
        resp = client
            .get(url)
            .header(reqwest::header::RANGE, "bytes=0-127")
            .send()
            .await
            .ok()?;
    }
    if !resp.status().is_success() {
        return None;
    }
    let final_url = resp.url().as_str().to_string();
    if is_kp_placeholder_url(&final_url) {
        return None;
    }
    let ctype = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !ctype.starts_with("image/") || ctype.contains("gif") || ctype.contains("svg") {
        return None;
    }
    if resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        if let Some(len) = resp.content_length() {
            if len < 2048 {
                return None;
            }
        }
    }
    Some(final_url)
}

fn is_kp_placeholder_url(url: &str) -> bool {
    let low = url.to_ascii_lowercase();
    low.contains("no-poster") || low.contains("noposter") || low.ends_with(".gif")
}

/// P2: Keyless `RU -> ID + EN` bridge via Wikidata `wbsearchentities` + batched `wbgetentities`.
/// Maps a Russian film/series title + year to `kp_id` (`P2603`), `imdb_id` (`P345`),
/// original English title, and Russian Wikipedia article title in 2 lightweight JSON calls.
pub async fn lookup_wikidata_ru_bridge(
    client: &Client,
    query: &str,
    year_hint: Option<u16>,
    max_year_diff: u16,
) -> Option<WikidataBridgeHit> {
    let trimmed = query.trim();
    if trimmed.chars().count() < 2 {
        return None;
    }
    let search_url = format!(
        "https://www.wikidata.org/w/api.php?action=wbsearchentities&search={}&language=ru&uselang=ru&limit=6&format=json",
        percent_encode_basic(trimmed)
    );
    let resp = client.get(&search_url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let arr = val.get("search")?.as_array()?;

    let mut qids: Vec<(String, i32)> = Vec::new();
    for item in arr {
        let Some(qid) = item.get("id").and_then(Value::as_str) else {
            continue;
        };
        let label = item.get("label").and_then(Value::as_str).unwrap_or("");
        let desc = item.get("description").and_then(Value::as_str).unwrap_or("");
        let matched_label = !label.is_empty() && title_matches_candidate(trimmed, label);
        let media_desc = is_wikidata_media_description(desc);
        if !matched_label && !media_desc {
            continue;
        }
        let mut prior = 0i32;
        if matched_label {
            prior += 40;
        }
        if media_desc {
            prior += 35;
        }
        qids.push((qid.to_string(), prior));
        if qids.len() >= 4 {
            break;
        }
    }
    if qids.is_empty() {
        return None;
    }

    let joined_ids = qids
        .iter()
        .map(|(q, _)| q.as_str())
        .collect::<Vec<_>>()
        .join("|");
    let ent_url = format!(
        "https://www.wikidata.org/w/api.php?action=wbgetentities&ids={}&props=labels|claims|sitelinks&languages=en|ru&sitefilter=ruwiki|enwiki&format=json",
        percent_encode_basic(&joined_ids)
    );
    let ent_resp = client.get(&ent_url).send().await.ok()?;
    if !ent_resp.status().is_success() {
        return None;
    }
    let ent_val: Value = ent_resp.json().await.ok()?;
    let entities = ent_val.get("entities")?.as_object()?;

    let mut best: Option<(i32, WikidataBridgeHit)> = None;
    for (qid, prior) in qids {
        let Some(entity) = entities.get(&qid) else {
            continue;
        };
        if let Some((score, hit)) =
            score_wikidata_entity(entity, trimmed, year_hint, max_year_diff, prior)
        {
            if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                best = Some((score, hit));
            }
        }
    }
    best.map(|(_, hit)| hit)
}

fn score_wikidata_entity(
    entity: &Value,
    query: &str,
    year_hint: Option<u16>,
    max_year_diff: u16,
    prior: i32,
) -> Option<(i32, WikidataBridgeHit)> {
    let kp_id = extract_p2603_from_entity(entity);
    let imdb_id = extract_p345_imdb_from_entity(entity);
    if kp_id.is_none() && imdb_id.is_none() {
        return None;
    }

    let ru_title = entity
        .get("labels")
        .and_then(|l| l.get("ru"))
        .and_then(|r| r.get("value"))
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let en_title = entity
        .get("labels")
        .and_then(|l| l.get("en"))
        .and_then(|e| e.get("value"))
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let title_ok = ru_title
        .as_deref()
        .map(|t| title_matches_candidate(query, t))
        .unwrap_or(false)
        || en_title
            .as_deref()
            .map(|t| title_matches_candidate(query, t))
            .unwrap_or(false);
    if !title_ok {
        return None;
    }

    let year = extract_wikidata_release_year(entity);
    if !year_matches_with_tolerance(year, year_hint, max_year_diff) {
        return None;
    }

    let ruwiki_title = entity
        .get("sitelinks")
        .and_then(|s| s.get("ruwiki"))
        .and_then(|r| r.get("title"))
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut score = prior;
    if kp_id.is_some() {
        score += 45;
    }
    if imdb_id.is_some() {
        score += 45;
    }
    if let (Some(cy), Some(yh)) = (year, year_hint) {
        if cy == yh {
            score += 40;
        } else if cy.abs_diff(yh) == 1 {
            score += 20;
        }
    }

    Some((
        score,
        WikidataBridgeHit {
            kp_id,
            imdb_id,
            en_title,
            ru_title,
            ruwiki_title,
            year,
        },
    ))
}

fn extract_p345_imdb_from_entity(entity: &Value) -> Option<String> {
    let raw = entity
        .get("claims")?
        .get("P345")?
        .as_array()?
        .first()?
        .get("mainsnak")?
        .get("datavalue")?
        .get("value")?
        .as_str()?
        .trim();
    if raw.starts_with("tt") && raw.len() >= 6 {
        Some(raw.to_string())
    } else {
        None
    }
}

fn extract_wikidata_release_year(entity: &Value) -> Option<u16> {
    let claims = entity.get("claims")?;
    for prop in ["P577", "P580"] {
        let Some(arr) = claims.get(prop).and_then(Value::as_array) else {
            continue;
        };
        for st in arr {
            if let Some(time) = st
                .get("mainsnak")
                .and_then(|m| m.get("datavalue"))
                .and_then(|d| d.get("value"))
                .and_then(|v| v.get("time"))
                .and_then(Value::as_str)
            {
                let digits = time.trim_start_matches(['+', '-']);
                if let Some(y) = digits.get(0..4).and_then(|s| s.parse::<u16>().ok()) {
                    if (1900..=2100).contains(&y) {
                        return Some(y);
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn scores_wikidata_ru_entity_with_kp_and_imdb_ids() {
        let entity = json!({
            "labels": {
                "ru": { "value": "Побег из Шоушенка" },
                "en": { "value": "The Shawshank Redemption" }
            },
            "claims": {
                "P345": [{ "mainsnak": { "datavalue": { "value": "tt0111161" } } }],
                "P2603": [{ "mainsnak": { "datavalue": { "value": "326" } } }],
                "P577": [{ "mainsnak": { "datavalue": { "value": { "time": "+1994-09-23T00:00:00Z" } } } }]
            },
            "sitelinks": {
                "ruwiki": { "title": "Побег из Шоушенка" }
            }
        });
        let (_, hit) = score_wikidata_entity(&entity, "Побег из Шоушенка", Some(1994), 1, 75)
            .expect("entity should match");
        assert_eq!(hit.kp_id, Some(326));
        assert_eq!(hit.imdb_id.as_deref(), Some("tt0111161"));
        assert_eq!(hit.en_title.as_deref(), Some("The Shawshank Redemption"));
        assert_eq!(hit.year, Some(1994));
    }

    #[test]
    fn detects_kp_placeholder_urls() {
        assert!(is_kp_placeholder_url("https://st.kp.yandex.net/images/no-poster.gif"));
        assert!(!is_kp_placeholder_url("https://st.kp.yandex.net/images/film_big/326.jpg"));
    }
}
