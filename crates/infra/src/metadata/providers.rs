use reqwest::Client;
use serde_json::Value;
use torrserver_core::{
    percent_encode_basic, FrameItem, MetadataSource, TorrentDetailsData, TorrentMetadata,
};

use crate::metadata::tmdb_kp::pick_kp_trailer_url;
use crate::metadata::tracker_html::{
    extract_imdb_id_from_html, extract_kp_id_from_html, extract_text_ratings_from_html,
};

#[derive(Debug, Clone, Default)]
pub struct TrackerHtmlHit {
    pub updated: bool,
    pub imdb_id: Option<String>,
    pub text_rating_kp: Option<f32>,
    pub text_rating_imdb: Option<f32>,
}

/// Level 1: TorrServer / Lampa embedded poster and JSON `data` fields.
pub fn apply_level1_lampa(meta: &mut TorrentMetadata, details: &TorrentDetailsData) -> bool {
    let mut updated = false;
    if meta.poster_url.is_none() && torrserver_core::is_valid_poster_url(&details.poster_hint) {
        meta.poster_url = Some(details.poster_hint.trim().to_string());
        updated = true;
    }
    if meta.tracker_url.is_none() && is_http_url(&details.tracker_url_hint) {
        meta.tracker_url = Some(details.tracker_url_hint.clone());
    }

    let Ok(val) = serde_json::from_str::<Value>(&details.data_json_hint) else {
        if updated {
            meta.source = MetadataSource::TorrServerLampa;
        }
        return updated;
    };

    let root = val.get("lampa").or_else(|| val.get("movie")).unwrap_or(&val);

    if let Some(t) = root.get("title").or_else(|| root.get("name")).and_then(Value::as_str) {
        if !t.trim().is_empty() {
            meta.title = t.trim().to_string();
            updated = true;
        }
    }
    if let Some(ot) = root
        .get("original_title")
        .or_else(|| root.get("original_name"))
        .and_then(Value::as_str)
    {
        if !ot.trim().is_empty() {
            meta.original_title = ot.trim().to_string();
        }
    }
    if let Some(ov) = root
        .get("overview")
        .or_else(|| root.get("description"))
        .and_then(Value::as_str)
    {
        if !ov.trim().is_empty() {
            meta.synopsis = ov.trim().to_string();
            updated = true;
        }
    }
    if meta.rating_imdb.is_none() {
        if let Some(v) = root
            .get("imdb_rating")
            .or_else(|| root.get("vote_average"))
            .and_then(Value::as_f64)
            .filter(|&n| n > 0.0)
        {
            meta.rating_imdb = Some(v as f32);
            updated = true;
        }
    }
    if meta.rating_kp.is_none() {
        if let Some(v) = root
            .get("kp_rating")
            .and_then(Value::as_f64)
            .filter(|&n| n > 0.0)
        {
            meta.rating_kp = Some(v as f32);
            updated = true;
        }
    }
    if meta.kp_id.is_none() {
        if let Some(kp) = root.get("kp_id").and_then(Value::as_u64).filter(|&n| n > 0) {
            meta.kp_id = Some(kp);
            updated = true;
        }
    }
    if meta.year.is_none() {
        if let Some(rd) = root
            .get("release_date")
            .or_else(|| root.get("first_air_date"))
            .and_then(Value::as_str)
        {
            if let Some(y) = rd.get(0..4).and_then(|s| s.parse::<u16>().ok()) {
                meta.year = Some(y);
            }
        }
    }
    if meta.poster_url.is_none() {
        if let Some(p) = root.get("poster_path").or_else(|| root.get("img")).and_then(Value::as_str) {
            if is_http_url(p) {
                meta.poster_url = Some(p.to_string());
                updated = true;
            } else if p.starts_with('/') {
                meta.poster_url = Some(format!("https://image.tmdb.org/t/p/w500{p}"));
                updated = true;
            }
        }
    }
    if let Some(bp) = root.get("backdrop_path").and_then(Value::as_str) {
        let url = if is_http_url(bp) {
            Some(bp.to_string())
        } else if bp.starts_with('/') {
            Some(format!("https://image.tmdb.org/t/p/w780{bp}"))
        } else {
            None
        };
        if let Some(u) = url {
            push_unique_frame(&mut meta.frames, u, "Backdrop");
        }
    }
    if updated {
        meta.source = MetadataSource::TorrServerLampa;
    }
    updated
}

/// Level 2: Lightweight HTML parsing of RuTracker / RuTor topic pages (`og:image`, `postImg`,
/// Kinopoisk badge/link ID, IMDb link ID, and fallback text ratings).
pub async fn apply_level2_tracker_html(client: &Client, meta: &mut TorrentMetadata) -> TrackerHtmlHit {
    let mut hit = TrackerHtmlHit::default();
    let Some(ref url) = meta.tracker_url else {
        return hit;
    };
    if !is_http_url(url) {
        return hit;
    }
    let Ok(resp) = client.get(url).send().await else {
        return hit;
    };
    if !resp.status().is_success() {
        return hit;
    }
    let Ok(html) = resp.text().await else {
        return hit;
    };

    if meta.poster_url.is_none() {
        if let Some(cover) = extract_tracker_poster_url(&html) {
            meta.poster_url = Some(cover);
            hit.updated = true;
        }
    }
    if meta.synopsis.is_empty() {
        if let Some(desc) = extract_meta_content(&html, "og:description") {
            if desc.len() >= 24 {
                meta.synopsis = desc;
                hit.updated = true;
            }
        }
    }
    if meta.kp_id.is_none() {
        if let Some(id) = extract_kp_id_from_html(&html) {
            meta.kp_id = Some(id);
            hit.updated = true;
        }
    }
    hit.imdb_id = extract_imdb_id_from_html(&html);
    let (text_kp, text_imdb) = extract_text_ratings_from_html(&html);
    hit.text_rating_kp = text_kp;
    hit.text_rating_imdb = text_imdb;
    if hit.updated {
        meta.source = MetadataSource::TrackerHtml;
    }
    hit
}

/// Level 3: Kinopoisk Unofficial API v2.1 search + v2.2 film details & stills.
pub async fn apply_level3_kinopoisk(
    client: &Client,
    meta: &mut TorrentMetadata,
    query: &str,
    year_hint: Option<u16>,
    api_key: &str,
    fetch_frames: bool,
) -> bool {
    if api_key.trim().is_empty() || query.trim().is_empty() {
        return false;
    }
    let search_url = format!(
        "https://kinopoiskapiunofficial.tech/api/v2.1/films/search-by-keyword?keyword={}",
        percent_encode_basic(query)
    );
    let Ok(resp) = client
        .get(&search_url)
        .header("X-API-KEY", api_key.trim())
        .send()
        .await
    else {
        return false;
    };
    if !resp.status().is_success() {
        return false;
    }
    let Ok(val) = resp.json::<Value>().await else {
        return false;
    };
    let Some(films) = val.get("films").and_then(Value::as_array) else {
        return false;
    };
    let chosen = films
        .iter()
        .find(|f| {
            year_hint
                .map(|yh| {
                    f.get("year")
                        .and_then(Value::as_str)
                        .and_then(|s| s.parse::<u16>().ok())
                        == Some(yh)
                })
                .unwrap_or(false)
        })
        .or_else(|| films.first());

    let Some(film_id) = chosen.and_then(|f| f.get("filmId").and_then(Value::as_u64)) else {
        return false;
    };

    let detail_url = format!("https://kinopoiskapiunofficial.tech/api/v2.2/films/{film_id}");
    if let Ok(d_resp) = client
        .get(&detail_url)
        .header("X-API-KEY", api_key.trim())
        .send()
        .await
    {
        if d_resp.status().is_success() {
            if let Ok(d) = d_resp.json::<Value>().await {
                if let Some(n) = d.get("nameRu").or_else(|| d.get("nameOriginal")).and_then(Value::as_str) {
                    if !n.trim().is_empty() {
                        meta.title = n.trim().to_string();
                    }
                }
                if let Some(orig) = d.get("nameOriginal").and_then(Value::as_str) {
                    meta.original_title = orig.trim().to_string();
                }
                if let Some(y) = d.get("year").and_then(Value::as_u64) {
                    meta.year = Some(y as u16);
                }
                if let Some(r) = d.get("ratingKinopoisk").and_then(Value::as_f64) {
                    meta.rating_kp = Some(r as f32);
                }
                if let Some(r) = d.get("ratingImdb").and_then(Value::as_f64) {
                    meta.rating_imdb = Some(r as f32);
                }
                if let Some(desc) = d.get("description").and_then(Value::as_str) {
                    if !desc.trim().is_empty() {
                        meta.synopsis = desc.trim().to_string();
                    }
                }
                if let Some(p) = d.get("posterUrlPreview").or_else(|| d.get("posterUrl")).and_then(Value::as_str) {
                    if is_http_url(p) {
                        meta.poster_url = Some(p.to_string());
                    }
                }
                if let Some(len) = d.get("filmLength").and_then(Value::as_u64) {
                    meta.runtime_min = Some(len as u16);
                }
                meta.kp_id = Some(film_id);
                if let Some(arr) = d.get("genres").and_then(Value::as_array) {
                    meta.genres = arr
                        .iter()
                        .filter_map(|g| g.get("genre").and_then(Value::as_str).map(String::from))
                        .collect();
                }
                if meta.countries.is_empty() {
                    if let Some(arr) = d.get("countries").and_then(Value::as_array) {
                        meta.countries = arr
                            .iter()
                            .filter_map(|c| c.get("country").and_then(Value::as_str).map(String::from))
                            .take(3)
                            .collect();
                    }
                }
                meta.source = MetadataSource::KinopoiskApi;
            }
        }
    }

    if meta.trailer_url.is_none() {
        let vid_url = format!("https://kinopoiskapiunofficial.tech/api/v2.2/films/{film_id}/videos");
        if let Ok(v_resp) = client
            .get(&vid_url)
            .header("X-API-KEY", api_key.trim())
            .send()
            .await
        {
            if v_resp.status().is_success() {
                if let Ok(vv) = v_resp.json::<Value>().await {
                    if let Some(items) = vv.get("items").and_then(Value::as_array) {
                        if let Some(url) = pick_kp_trailer_url(items) {
                            meta.trailer_url = Some(url);
                        }
                    }
                }
            }
        }
    }

    if fetch_frames {
        let img_url = format!(
            "https://kinopoiskapiunofficial.tech/api/v2.2/films/{film_id}/images?type=STILL&page=1"
        );
        if let Ok(i_resp) = client
            .get(&img_url)
            .header("X-API-KEY", api_key.trim())
            .send()
            .await
        {
            if i_resp.status().is_success() {
                if let Ok(iv) = i_resp.json::<Value>().await {
                    if let Some(items) = iv.get("items").and_then(Value::as_array) {
                        for (idx, it) in items.iter().take(4).enumerate() {
                            if let Some(u) = it
                                .get("previewUrl")
                                .or_else(|| it.get("imageUrl"))
                                .and_then(Value::as_str)
                            {
                                if is_http_url(u) {
                                    push_unique_frame(
                                        &mut meta.frames,
                                        u.to_string(),
                                        &format!("Frame {}", idx + 1),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    meta.source == MetadataSource::KinopoiskApi
}

fn extract_tracker_poster_url(html: &str) -> Option<String> {
    if let Some(og) = extract_meta_content(html, "og:image") {
        let clean = decode_basic_html_url(&og);
        if is_good_tracker_poster_url(&clean) {
            return Some(clean);
        }
    }
    for marker in ["class=\"postImg", "class='postImg", "postImg"] {
        let mut cursor = 0usize;
        while let Some(rel) = html[cursor..].find(marker) {
            let start = cursor + rel;
            let snippet = &html[start..html.len().min(start + 450)];
            for attr in ["title=", "src=", "data-src="] {
                if let Some(raw) = extract_attr_any_quote(snippet, attr) {
                    let clean = decode_basic_html_url(&raw);
                    if is_good_tracker_poster_url(&clean) {
                        return Some(clean);
                    }
                }
            }
            cursor = start + marker.len();
            if cursor >= html.len() {
                break;
            }
        }
    }
    let body_slice = html
        .find("id=\"details\"")
        .or_else(|| html.find("class=\"post_body\""))
        .map(|pos| &html[pos..html.len().min(pos + 24_000)])
        .unwrap_or(html);
    let mut cursor = 0usize;
    while let Some(rel) = body_slice[cursor..].find("<img") {
        let start = cursor + rel;
        let snippet = &body_slice[start..body_slice.len().min(start + 450)];
        for attr in ["src=", "data-src="] {
            if let Some(raw) = extract_attr_any_quote(snippet, attr) {
                let clean = decode_basic_html_url(&raw);
                if is_good_tracker_poster_url(&clean) {
                    return Some(clean);
                }
            }
        }
        cursor = start + 4;
        if cursor >= body_slice.len() {
            break;
        }
    }
    None
}

fn decode_basic_html_url(raw: &str) -> String {
    raw.trim()
        .replace("&amp;", "&")
        .replace("&#38;", "&")
}

fn is_good_tracker_poster_url(url: &str) -> bool {
    if !is_http_url(url) || !torrserver_core::is_valid_poster_url(url) {
        return false;
    }
    let low = url.to_ascii_lowercase();
    let bad = [
        "avatar", "smile", "smilies", "icon", "button", "logo", "banner", "advert", "counter",
        "stat", "rank", "star", "favicon", ".gif", ".svg", ".ico", "rutracker.org/forum/images",
        "rutor.info/s/", "rutor.is/s/", "tracker.gif", "magnet", "download",
    ];
    !bad.iter().any(|pat| low.contains(pat))
}

fn extract_meta_content(html: &str, property: &str) -> Option<String> {
    let pos = html.find(property)?;
    let snippet = &html[pos..html.len().min(pos + 400)];
    extract_attr_any_quote(snippet, "content=")
}

fn extract_attr_any_quote(text: &str, marker: &str) -> Option<String> {
    let pos = text.find(marker)?;
    let rest = text[pos + marker.len()..].trim_start();
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let val_rest = &rest[1..];
    let q_end = val_rest.find(quote)?;
    Some(val_rest[..q_end].trim().to_string())
}

pub(crate) fn push_unique_frame(frames: &mut Vec<FrameItem>, url: String, caption: &str) {
    if frames.len() >= 4 || frames.iter().any(|f| f.url == url) {
        return;
    }
    frames.push(FrameItem {
        url,
        local_path: None,
        caption: caption.to_string(),
    });
}

pub(crate) fn is_http_url(u: &str) -> bool {
    let t = u.trim();
    t.starts_with("https://") || t.starts_with("http://")
}
