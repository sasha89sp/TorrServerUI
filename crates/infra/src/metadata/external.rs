use reqwest::Client;
use serde_json::Value;
use torrserver_core::{percent_encode_basic, MetadataSource, TorrentMetadata};

use crate::metadata::matcher::{
    is_media_wiki_summary, title_matches_candidate, transliterate_ru_to_lat, year_matches_hint,
};
use crate::metadata::providers::{is_http_url, push_unique_frame};
use crate::metadata::tmdb_kp::{extract_p2603_from_entity, lookup_kp_id_via_wikidata_qid};

/// Level 4: IMDb Suggestion JSON + IMDb title page JSON-LD (`application/ld+json`).
/// Strictly validates title similarity (direct or RU->Latin transliteration), year (±1),
/// and media type (`tvSeries`/`tvMiniSeries` vs `movie`) so Russian titles never grab
/// unrelated foreign movies.
pub async fn apply_level4_imdb(
    client: &Client,
    meta: &mut TorrentMetadata,
    query: &str,
    year_hint: Option<u16>,
    is_series: bool,
) -> Option<String> {
    let trimmed = query.trim();
    if trimmed.len() < 2 {
        return None;
    }

    let mut queries_to_try = vec![trimmed.to_string()];
    let has_cyr = trimmed
        .chars()
        .any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    if has_cyr {
        let translit = transliterate_ru_to_lat(trimmed);
        if translit.len() >= 2 && !translit.eq_ignore_ascii_case(trimmed) {
            queries_to_try.push(translit);
        }
    }

    let mut chosen_item: Option<Value> = None;
    for q in &queries_to_try {
        let sugg_url = format!(
            "https://v3.sg.media-imdb.com/suggestion/x/{}.json",
            percent_encode_basic(q)
        );
        let Ok(resp) = client.get(&sugg_url).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(val) = resp.json::<Value>().await else {
            continue;
        };
        let Some(arr) = val.get("d").and_then(Value::as_array) else {
            continue;
        };

        let best = arr
            .iter()
            .filter_map(|e| score_imdb_candidate(e, trimmed, year_hint, is_series).map(|sc| (sc, e)))
            .max_by_key(|(sc, _)| *sc)
            .map(|(_, e)| e.clone());

        if best.is_some() {
            chosen_item = best;
            break;
        }
    }

    let item = chosen_item?;
    let imdb_id = item.get("id")?.as_str()?.to_string();
    if meta.original_title.is_empty() {
        if let Some(l) = item.get("l").and_then(Value::as_str) {
            meta.original_title = l.to_string();
            if meta.title.is_empty() {
                meta.title = l.to_string();
            }
        }
    }
    if meta.year.is_none() {
        if let Some(y) = item.get("y").and_then(Value::as_u64) {
            meta.year = Some(y as u16);
        }
    }
    if let Some(img) = item
        .get("i")
        .and_then(|i| i.get("imageUrl"))
        .and_then(Value::as_str)
    {
        if is_http_url(img) {
            if meta.poster_url.is_none() {
                meta.poster_url = Some(img.to_string());
            }
            push_unique_frame(&mut meta.frames, img.to_string(), "IMDb Poster");
        }
    }

    // Fetch IMDb JSON-LD for rating, genres, synopsis, and trailer frame
    let title_url = format!("https://www.imdb.com/title/{imdb_id}/");
    if let Ok(page_resp) = client
        .get(&title_url)
        .header("Accept-Language", "en-US,en;q=0.8")
        .send()
        .await
    {
        if page_resp.status().is_success() {
            if let Ok(html) = page_resp.text().await {
                if let Some(ld) = extract_json_ld(&html) {
                    if meta.rating_imdb.is_none() {
                        if let Some(rv) = ld
                            .get("aggregateRating")
                            .and_then(|a| a.get("ratingValue"))
                            .and_then(Value::as_f64)
                        {
                            meta.rating_imdb = Some(rv as f32);
                        }
                    }
                    if meta.synopsis.is_empty() {
                        if let Some(desc) = ld.get("description").and_then(Value::as_str) {
                            meta.synopsis = desc.trim().to_string();
                        }
                    }
                    if meta.genres.is_empty() {
                        if let Some(arr) = ld.get("genre").and_then(Value::as_array) {
                            meta.genres = arr
                                .iter()
                                .filter_map(Value::as_str)
                                .map(String::from)
                                .collect();
                        }
                    }
                    if let Some(trailer) = ld.get("trailer") {
                        if let Some(thumb) = trailer.get("thumbnailUrl").and_then(Value::as_str) {
                            if is_http_url(thumb) {
                                push_unique_frame(&mut meta.frames, thumb.to_string(), "Trailer Still");
                            }
                        }
                        if meta.trailer_url.is_none() {
                            if let Some(raw_u) = trailer
                                .get("url")
                                .or_else(|| trailer.get("embedUrl"))
                                .and_then(Value::as_str)
                                .map(str::trim)
                            {
                                if is_http_url(raw_u) {
                                    meta.trailer_url = Some(raw_u.to_string());
                                } else if raw_u.starts_with('/') {
                                    meta.trailer_url = Some(format!("https://www.imdb.com{raw_u}"));
                                }
                            }
                        }
                    }
                    if meta.countries.is_empty() {
                        if let Some(co) = ld.get("countryOfOrigin") {
                            let list: Vec<String> = match co {
                                Value::Array(arr) => arr
                                    .iter()
                                    .filter_map(|c| c.get("name").and_then(Value::as_str).map(String::from))
                                    .take(3)
                                    .collect(),
                                Value::Object(obj) => obj
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .map(|s| vec![s.to_string()])
                                    .unwrap_or_default(),
                                _ => Vec::new(),
                            };
                            if !list.is_empty() {
                                meta.countries = list;
                            }
                        }
                    }
                }
            }
        }
    }

    if meta.source == MetadataSource::FallbackTitle {
        meta.source = MetadataSource::ImdbJsonLd;
    }
    Some(imdb_id)
}

fn score_imdb_candidate(
    e: &Value,
    query: &str,
    year_hint: Option<u16>,
    is_series: bool,
) -> Option<i32> {
    let id = e.get("id").and_then(Value::as_str)?;
    if !id.starts_with("tt") {
        return None;
    }
    let label = e.get("l").and_then(Value::as_str)?;
    if !title_matches_candidate(query, label) {
        return None;
    }
    let cand_year = e.get("y").and_then(Value::as_u64).map(|y| y as u16);
    if !year_matches_hint(cand_year, year_hint) {
        return None;
    }

    let qid = e
        .get("qid")
        .or_else(|| e.get("q"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    if qid.contains("game") || qid.contains("podcast") || qid.contains("musicvideo") {
        return None;
    }

    let cand_is_series = qid.contains("series") || qid.contains("miniseries");
    let cand_is_movie = qid.contains("movie") || qid == "feature";
    let mut score = 100i32;
    if is_series {
        if cand_is_series {
            score += 40;
        } else if cand_is_movie {
            score -= 40;
        }
    } else if cand_is_movie {
        score += 30;
    } else if cand_is_series {
        score -= 20;
    }

    if let (Some(cy), Some(yh)) = (cand_year, year_hint) {
        if cy == yh {
            score += 35;
        } else {
            score += 15;
        }
    }
    if e.get("i")
        .and_then(|i| i.get("imageUrl"))
        .and_then(Value::as_str)
        .map(is_http_url)
        .unwrap_or(false)
    {
        score += 20;
    }

    if score >= 80 {
        Some(score)
    } else {
        None
    }
}

/// Level 5 (and primary Russian-first lookup for Cyrillic-only titles):
/// Resolves via Wikidata `P345` (when `imdb_id` known) OR RuWikipedia Smart Media Search
/// (`"<title> телесериал"` / `"<title> фильм"`), strictly checking `title_matches_candidate`
/// and `is_media_wiki_summary` so dictionary articles are never matched.
pub async fn apply_level5_wikidata_ruwiki(
    client: &Client,
    meta: &mut TorrentMetadata,
    query: &str,
    year_hint: Option<u16>,
    is_series: bool,
    imdb_id: Option<&str>,
) -> bool {
    let mut candidate_titles: Vec<String> = Vec::new();
    if let Some(tt) = imdb_id {
        if let Some((t_opt, kp_opt)) = lookup_ruwiki_and_kp_via_wikidata_p345(client, tt).await {
            if meta.kp_id.is_none() {
                meta.kp_id = kp_opt;
            }
            if let Some(t) = t_opt {
                candidate_titles.push(t);
            }
        }
    }

    let trimmed = query.trim();
    if candidate_titles.is_empty() && trimmed.len() >= 2 {
        let media_kw = if is_series { "телесериал" } else { "фильм" };
        let search_q = match year_hint {
            Some(y) => format!("{trimmed} {media_kw} {y}"),
            None => format!("{trimmed} {media_kw}"),
        };
        candidate_titles = search_ruwiki_media_titles(client, &search_q, trimmed).await;
        if candidate_titles.is_empty() && year_hint.is_some() {
            let fallback_q = format!("{trimmed} {media_kw}");
            candidate_titles = search_ruwiki_media_titles(client, &fallback_q, trimmed).await;
        }
        if candidate_titles.is_empty() {
            candidate_titles.push(trimmed.to_string());
        }
    }

    for title in candidate_titles.into_iter().take(3) {
        let summary_url = format!(
            "https://ru.wikipedia.org/api/rest_v1/page/summary/{}",
            percent_encode_basic(&title.replace(' ', "_"))
        );
        let Ok(resp) = client.get(&summary_url).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(val) = resp.json::<Value>().await else {
            continue;
        };
        if imdb_id.is_none() && !is_media_wiki_summary(&val, is_series) {
            continue;
        }

        let mut updated = false;
        if let Some(ext) = val.get("extract").and_then(Value::as_str) {
            if ext.trim().len() >= 16 && meta.synopsis.is_empty() {
                meta.synopsis = ext.trim().to_string();
                updated = true;
            }
        }
        if meta.poster_url.is_none() {
            let img_opt = val
                .get("originalimage")
                .and_then(|o| o.get("source"))
                .and_then(Value::as_str)
                .or_else(|| {
                    val.get("thumbnail")
                        .and_then(|t| t.get("source"))
                        .and_then(Value::as_str)
                });
            if let Some(thumb) = img_opt {
                if is_http_url(thumb) {
                    meta.poster_url = Some(thumb.to_string());
                    push_unique_frame(&mut meta.frames, thumb.to_string(), "RuWiki Poster");
                    updated = true;
                }
            }
        }
        if meta.kp_id.is_none() {
            if let Some(qid) = val.get("wikibase_item").and_then(Value::as_str) {
                if let Some(kp) = lookup_kp_id_via_wikidata_qid(client, qid).await {
                    meta.kp_id = Some(kp);
                }
            }
        }
        if updated {
            if meta.source == MetadataSource::FallbackTitle {
                meta.source = MetadataSource::WikidataRuWiki;
            }
            return true;
        }
    }
    false
}

async fn search_ruwiki_media_titles(
    client: &Client,
    search_query: &str,
    base_title: &str,
) -> Vec<String> {
    let url = format!(
        "https://ru.wikipedia.org/w/api.php?action=query&list=search&srsearch={}&srlimit=5&format=json",
        percent_encode_basic(search_query)
    );
    let Ok(resp) = client.get(&url).send().await else {
        return Vec::new();
    };
    let Ok(val) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let Some(arr) = val
        .get("query")
        .and_then(|q| q.get("search"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|it| it.get("title").and_then(Value::as_str))
        .filter(|t| title_matches_candidate(base_title, t))
        .map(String::from)
        .collect()
}

async fn lookup_ruwiki_and_kp_via_wikidata_p345(
    client: &Client,
    imdb_id: &str,
) -> Option<(Option<String>, Option<u64>)> {
    let search_url = format!(
        "https://www.wikidata.org/w/api.php?action=query&list=search&srsearch=haswbstatement:P345={}&format=json",
        percent_encode_basic(imdb_id)
    );
    let val: Value = client.get(&search_url).send().await.ok()?.json().await.ok()?;
    let qid = val
        .get("query")?
        .get("search")?
        .as_array()?
        .first()?
        .get("title")?
        .as_str()?;

    let ent_url = format!(
        "https://www.wikidata.org/w/api.php?action=wbgetentities&ids={}&props=sitelinks|claims&sitefilter=ruwiki&format=json",
        percent_encode_basic(qid)
    );
    let ent: Value = client.get(&ent_url).send().await.ok()?.json().await.ok()?;
    let entity = ent.get("entities")?.get(qid)?;
    let ru_title = entity
        .get("sitelinks")
        .and_then(|s| s.get("ruwiki"))
        .and_then(|r| r.get("title"))
        .and_then(Value::as_str)
        .map(String::from);
    let kp_id = extract_p2603_from_entity(entity);
    Some((ru_title, kp_id))
}

fn extract_json_ld(html: &str) -> Option<Value> {
    let marker = "application/ld+json";
    let start = html.find(marker)?;
    let rest = &html[start..];
    let gt = rest.find('>')? + 1;
    let body = &rest[gt..];
    let end = body.find("</script>")?;
    serde_json::from_str::<Value>(body[..end].trim()).ok()
}
