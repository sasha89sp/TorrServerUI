use reqwest::Client;
use serde_json::Value;
use torrserver_core::{percent_encode_basic, MetadataSource, TorrentMetadata};

use crate::metadata::providers::{is_http_url, push_unique_frame};

/// Level 4: IMDb Suggestion JSON + IMDb title page JSON-LD (`application/ld+json`).
/// Returns the discovered IMDb `tt...` identifier for Level 5 Wikidata `P345` lookup.
pub async fn apply_level4_imdb(
    client: &Client,
    meta: &mut TorrentMetadata,
    query: &str,
) -> Option<String> {
    if query.trim().is_empty() {
        return None;
    }
    let sugg_url = format!(
        "https://v3.sg.media-imdb.com/suggestion/x/{}.json",
        percent_encode_basic(query)
    );
    let resp = client.get(&sugg_url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val = resp.json::<Value>().await.ok()?;
    let item = val
        .get("d")
        .and_then(Value::as_array)?
        .iter()
        .find(|e| {
            e.get("id")
                .and_then(Value::as_str)
                .map(|id| id.starts_with("tt"))
                .unwrap_or(false)
        })?;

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
                    if let Some(thumb) = ld
                        .get("trailer")
                        .and_then(|t| t.get("thumbnailUrl"))
                        .and_then(Value::as_str)
                    {
                        if is_http_url(thumb) {
                            push_unique_frame(&mut meta.frames, thumb.to_string(), "Trailer Still");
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

/// Level 5: Wikidata (`P345` IMDb ID) → RuWikipedia REST summary fallback.
pub async fn apply_level5_wikidata_ruwiki(
    client: &Client,
    meta: &mut TorrentMetadata,
    query: &str,
    imdb_id: Option<&str>,
) -> bool {
    let ru_title = match imdb_id {
        Some(tt) => lookup_ruwiki_title_via_wikidata_p345(client, tt).await,
        None => None,
    }
    .or_else(|| {
        if query.trim().is_empty() {
            None
        } else {
            Some(query.trim().to_string())
        }
    });

    let Some(title) = ru_title else {
        return false;
    };
    let summary_url = format!(
        "https://ru.wikipedia.org/api/rest_v1/page/summary/{}",
        percent_encode_basic(&title.replace(' ', "_"))
    );
    let Ok(resp) = client.get(&summary_url).send().await else {
        return false;
    };
    if !resp.status().is_success() {
        return false;
    }
    let Ok(val) = resp.json::<Value>().await else {
        return false;
    };

    let mut updated = false;
    if let Some(ext) = val.get("extract").and_then(Value::as_str) {
        if !ext.trim().is_empty() && meta.synopsis.is_empty() {
            meta.synopsis = ext.trim().to_string();
            updated = true;
        }
    }
    if meta.poster_url.is_none() {
        if let Some(thumb) = val
            .get("thumbnail")
            .and_then(|t| t.get("source"))
            .and_then(Value::as_str)
        {
            if is_http_url(thumb) {
                meta.poster_url = Some(thumb.to_string());
                updated = true;
            }
        }
    }
    if updated && meta.source == MetadataSource::FallbackTitle {
        meta.source = MetadataSource::WikidataRuWiki;
    }
    updated
}

async fn lookup_ruwiki_title_via_wikidata_p345(client: &Client, imdb_id: &str) -> Option<String> {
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
        "https://www.wikidata.org/w/api.php?action=wbgetentities&ids={}&props=sitelinks&sitefilter=ruwiki&format=json",
        percent_encode_basic(qid)
    );
    let ent: Value = client.get(&ent_url).send().await.ok()?.json().await.ok()?;
    ent.get("entities")?
        .get(qid)?
        .get("sitelinks")?
        .get("ruwiki")?
        .get("title")?
        .as_str()
        .map(String::from)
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
