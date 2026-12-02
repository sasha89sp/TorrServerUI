use reqwest::{Client, RequestBuilder};
use serde_json::Value;
use torrserver_core::{percent_encode_basic, MetadataSource, TorrentMetadata};

use crate::metadata::matcher::{title_matches_candidate, year_matches_hint};
use crate::metadata::providers::{is_http_url, push_unique_frame};

/// TMDB v3 API lookup supporting both standard v3 API keys (`?api_key=...`) and
/// v4 Read Access Tokens (`Authorization: Bearer eyJ...`).
/// Fetches Russian title, original title, synopsis, poster, backdrop, countries,
/// genres, runtime, IMDb external ID, and direct YouTube trailer URL.
#[allow(clippy::too_many_arguments)]
pub async fn apply_level_tmdb(
    client: &Client,
    meta: &mut TorrentMetadata,
    ru_query: &str,
    primary_query: &str,
    year_hint: Option<u16>,
    is_series: bool,
    api_key: &str,
) -> Option<String> {
    let key = api_key.trim();
    if key.is_empty() {
        return None;
    }

    let media_kind = if is_series { "tv" } else { "movie" };
    let mut queries: Vec<&str> = Vec::new();
    for q in [ru_query.trim(), primary_query.trim()] {
        if q.len() >= 2 && !queries.iter().any(|x| x.eq_ignore_ascii_case(q)) {
            queries.push(q);
        }
    }

    let mut matched: Option<(String, u64)> = None;
    for q in &queries {
        if let Some(hit) = search_tmdb_endpoint(client, key, media_kind, q, year_hint).await {
            matched = Some((media_kind.to_string(), hit));
            break;
        }
    }
    if matched.is_none() {
        let alt_kind = if is_series { "movie" } else { "tv" };
        for q in &queries {
            if let Some(hit) = search_tmdb_endpoint(client, key, alt_kind, q, year_hint).await {
                matched = Some((alt_kind.to_string(), hit));
                break;
            }
        }
    }

    let (kind, tmdb_id) = matched?;
    let detail_url = format!(
        "https://api.themoviedb.org/3/{kind}/{tmdb_id}?language=ru-RU&append_to_response=videos,external_ids"
    );
    let resp = attach_tmdb_auth(client.get(&detail_url), key).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;

    if let Some(t) = val
        .get("title")
        .or_else(|| val.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        meta.title = t.to_string();
    }
    if let Some(ot) = val
        .get("original_title")
        .or_else(|| val.get("original_name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if meta.original_title.is_empty() {
            meta.original_title = ot.to_string();
        }
    }
    if meta.year.is_none() {
        if let Some(date) = val
            .get("release_date")
            .or_else(|| val.get("first_air_date"))
            .and_then(Value::as_str)
        {
            meta.year = date.get(0..4).and_then(|s| s.parse::<u16>().ok());
        }
    }
    if meta.synopsis.is_empty() {
        if let Some(ov) = val.get("overview").and_then(Value::as_str) {
            if ov.trim().len() >= 12 {
                meta.synopsis = ov.trim().to_string();
            }
        }
    }
    if meta.poster_url.is_none() {
        if let Some(p) = val.get("poster_path").and_then(Value::as_str) {
            if p.starts_with('/') {
                meta.poster_url = Some(format!("https://image.tmdb.org/t/p/w500{p}"));
            }
        }
    }
    if let Some(bp) = val.get("backdrop_path").and_then(Value::as_str) {
        if bp.starts_with('/') {
            push_unique_frame(
                &mut meta.frames,
                format!("https://image.tmdb.org/t/p/w780{bp}"),
                "TMDB Backdrop",
            );
        }
    }
    if meta.rating_imdb.is_none() {
        if let Some(v) = val
            .get("vote_average")
            .and_then(Value::as_f64)
            .filter(|&n| n > 0.0)
        {
            meta.rating_imdb = Some(v as f32);
        }
    }
    if meta.runtime_min.is_none() {
        let rt = val
            .get("runtime")
            .and_then(Value::as_u64)
            .or_else(|| {
                val.get("episode_run_time")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(Value::as_u64)
            })
            .filter(|&n| n > 0 && n < 1000);
        if let Some(m) = rt {
            meta.runtime_min = Some(m as u16);
        }
    }
    if meta.genres.is_empty() {
        if let Some(arr) = val.get("genres").and_then(Value::as_array) {
            meta.genres = arr
                .iter()
                .filter_map(|g| g.get("name").and_then(Value::as_str).map(String::from))
                .collect();
        }
    }
    if meta.countries.is_empty() {
        let mut countries = Vec::new();
        if let Some(arr) = val.get("production_countries").and_then(Value::as_array) {
            for c in arr {
                if let Some(iso) = c.get("iso_3166_1").and_then(Value::as_str) {
                    let ru = iso_country_to_ru(iso).unwrap_or_else(|| {
                        c.get("name").and_then(Value::as_str).unwrap_or(iso)
                    });
                    if !countries.iter().any(|x: &String| x == ru) {
                        countries.push(ru.to_string());
                    }
                }
            }
        }
        if countries.is_empty() {
            if let Some(arr) = val.get("origin_country").and_then(Value::as_array) {
                for iso in arr.iter().filter_map(Value::as_str) {
                    let ru = iso_country_to_ru(iso).unwrap_or(iso);
                    if !countries.iter().any(|x| x == ru) {
                        countries.push(ru.to_string());
                    }
                }
            }
        }
        meta.countries = countries.into_iter().take(3).collect();
    }

    // Direct YouTube trailer (ru-RU first, then fallback to en-US videos endpoint)
    if meta.trailer_url.is_none() {
        if let Some(yt) = extract_tmdb_youtube_trailer(&val) {
            meta.trailer_url = Some(yt);
        } else {
            let en_vid_url =
                format!("https://api.themoviedb.org/3/{kind}/{tmdb_id}/videos?language=en-US");
            if let Ok(vr) = attach_tmdb_auth(client.get(&en_vid_url), key).send().await {
                if vr.status().is_success() {
                    if let Ok(vv) = vr.json::<Value>().await {
                        if let Some(yt) = extract_tmdb_youtube_from_results(vv.get("results")) {
                            meta.trailer_url = Some(yt);
                        }
                    }
                }
            }
        }
    }

    if meta.source == MetadataSource::FallbackTitle {
        meta.source = MetadataSource::TmdbApi;
    }

    val.get("external_ids")
        .and_then(|e| e.get("imdb_id"))
        .and_then(Value::as_str)
        .filter(|s| s.starts_with("tt"))
        .map(String::from)
}

async fn search_tmdb_endpoint(
    client: &Client,
    key: &str,
    kind: &str,
    query: &str,
    year_hint: Option<u16>,
) -> Option<u64> {
    let url = format!(
        "https://api.themoviedb.org/3/search/{kind}?query={}&language=ru-RU&include_adult=false",
        percent_encode_basic(query)
    );
    let resp = attach_tmdb_auth(client.get(&url), key).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let results = val.get("results")?.as_array()?;
    let chosen = results.iter().find(|r| {
        let t1 = r
            .get("title")
            .or_else(|| r.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let t2 = r
            .get("original_title")
            .or_else(|| r.get("original_name"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let title_ok = (!t1.is_empty() && title_matches_candidate(query, t1))
            || (!t2.is_empty() && title_matches_candidate(query, t2));
        if !title_ok {
            return false;
        }
        let cand_year = r
            .get("release_date")
            .or_else(|| r.get("first_air_date"))
            .and_then(Value::as_str)
            .and_then(|d| d.get(0..4))
            .and_then(|s| s.parse::<u16>().ok());
        year_matches_hint(cand_year, year_hint)
    })?;
    chosen.get("id").and_then(Value::as_u64)
}

fn attach_tmdb_auth(req: RequestBuilder, key: &str) -> RequestBuilder {
    if key.len() > 60 && key.contains('.') {
        req.bearer_auth(key)
    } else {
        req.query(&[("api_key", key)])
    }
}

fn extract_tmdb_youtube_trailer(root: &Value) -> Option<String> {
    extract_tmdb_youtube_from_results(root.get("videos").and_then(|v| v.get("results")))
}

fn extract_tmdb_youtube_from_results(results: Option<&Value>) -> Option<String> {
    let arr = results?.as_array()?;
    let best = arr
        .iter()
        .find(|v| {
            v.get("site").and_then(Value::as_str) == Some("YouTube")
                && v.get("type").and_then(Value::as_str) == Some("Trailer")
        })
        .or_else(|| {
            arr.iter()
                .find(|v| v.get("site").and_then(Value::as_str) == Some("YouTube"))
        })?;
    let key = best.get("key").and_then(Value::as_str)?.trim();
    if key.is_empty() {
        return None;
    }
    Some(format!("https://www.youtube.com/watch?v={key}"))
}

/// Keyless fast rating fetch from `https://rating.kinopoisk.ru/{kp_id}.xml`.
/// Returns both Kinopoisk and IMDb ratings without requiring an API key.
pub async fn apply_kp_xml_ratings(
    client: &Client,
    meta: &mut TorrentMetadata,
    kp_id: u64,
) -> bool {
    let url = format!("https://rating.kinopoisk.ru/{kp_id}.xml");
    let Ok(resp) = client.get(&url).send().await else {
        return false;
    };
    if !resp.status().is_success() {
        return false;
    }
    let Ok(xml) = resp.text().await else {
        return false;
    };

    let mut updated = false;
    if meta.rating_kp.is_none() {
        if let Some(kp) = extract_xml_tag_f32(&xml, "kp_rating") {
            if kp > 0.0 {
                meta.rating_kp = Some(kp);
                updated = true;
            }
        }
    }
    if meta.rating_imdb.is_none() {
        if let Some(imdb) = extract_xml_tag_f32(&xml, "imdb_rating") {
            if imdb > 0.0 {
                meta.rating_imdb = Some(imdb);
                updated = true;
            }
        }
    }
    updated
}

/// Extracts numeric Kinopoisk ID from tracker HTML links (`kinopoisk.ru/film/12345/` or `/series/12345/`).
pub fn extract_kp_id_from_html(html: &str) -> Option<u64> {
    for marker in ["kinopoisk.ru/film/", "kinopoisk.ru/series/"] {
        if let Some(pos) = html.find(marker) {
            let rest = &html[pos + marker.len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() >= 3 {
                if let Ok(id) = digits.parse::<u64>() {
                    return Some(id);
                }
            }
        }
    }
    None
}

/// Resolves Kinopoisk film ID (Wikidata property `P2603`) given a Wikidata Q-item ID (e.g. `Q12345`).
pub async fn lookup_kp_id_via_wikidata_qid(client: &Client, qid: &str) -> Option<u64> {
    let q = qid.trim();
    if !q.starts_with('Q') {
        return None;
    }
    let url = format!(
        "https://www.wikidata.org/w/api.php?action=wbgetentities&ids={}&props=claims&format=json",
        percent_encode_basic(q)
    );
    let ent: Value = client.get(&url).send().await.ok()?.json().await.ok()?;
    extract_p2603_from_entity(ent.get("entities")?.get(q)?)
}

/// Extracts Kinopoisk film ID (`P2603`) from a Wikidata entity JSON object.
pub fn extract_p2603_from_entity(entity: &Value) -> Option<u64> {
    let s = entity
        .get("claims")?
        .get("P2603")?
        .as_array()?
        .first()?
        .get("mainsnak")?
        .get("datavalue")?
        .get("value")?
        .as_str()?;
    s.trim().parse::<u64>().ok()
}

/// Extracts a valid HTTP(S) trailer URL from Kinopoisk API `/videos` items (YouTube preferred).
pub fn pick_kp_trailer_url(items: &[Value]) -> Option<String> {
    let best = items
        .iter()
        .find(|v| {
            let site = v.get("site").and_then(Value::as_str).unwrap_or("");
            let url = v.get("url").and_then(Value::as_str).unwrap_or("");
            site.eq_ignore_ascii_case("YOUTUBE") && is_http_url(url)
        })
        .or_else(|| {
            items.iter().find(|v| {
                v.get("url")
                    .and_then(Value::as_str)
                    .map(is_http_url)
                    .unwrap_or(false)
            })
        })?;
    best.get("url").and_then(Value::as_str).map(String::from)
}

fn extract_xml_tag_f32(xml: &str, tag: &str) -> Option<f32> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let start = xml.find(&open)?;
    let rest = &xml[start + open.len()..];
    let gt = rest.find('>')? + 1;
    let body = &rest[gt..];
    let end = body.find(&close)?;
    body[..end].trim().parse::<f32>().ok()
}

fn iso_country_to_ru(code: &str) -> Option<&'static str> {
    match code.to_ascii_uppercase().as_str() {
        "US" => Some("США"),
        "GB" | "UK" => Some("Великобритания"),
        "RU" => Some("Россия"),
        "JP" => Some("Япония"),
        "KR" => Some("Южная Корея"),
        "FR" => Some("Франция"),
        "DE" => Some("Германия"),
        "CA" => Some("Канада"),
        "IT" => Some("Италия"),
        "ES" => Some("Испания"),
        "CN" => Some("Китай"),
        "AU" => Some("Австралия"),
        "SE" => Some("Швеция"),
        "DK" => Some("Дания"),
        "NO" => Some("Норвегия"),
        "PL" => Some("Польша"),
        "TR" => Some("Турция"),
        "IN" => Some("Индия"),
        "MX" => Some("Мексика"),
        "BR" => Some("Бразилия"),
        "BY" => Some("Беларусь"),
        "KZ" => Some("Казахстан"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kp_xml_and_html_id() {
        let xml = r#"<rating><kp_rating num_vote="125000">8.234</kp_rating><imdb_rating num_vote="410000">8.7</imdb_rating></rating>"#;
        assert!((extract_xml_tag_f32(xml, "kp_rating").unwrap() - 8.234).abs() < 0.01);
        assert!((extract_xml_tag_f32(xml, "imdb_rating").unwrap() - 8.7).abs() < 0.01);
        assert_eq!(
            extract_kp_id_from_html(r#"<a href="https://www.kinopoisk.ru/series/505898/">KP</a>"#),
            Some(505898)
        );
    }
}
