use base64::Engine as _;
use reqwest::Client;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use torrserver_core::{percent_encode_basic, MetadataSource, TorrentMetadata};

use crate::metadata::detect_image_extension;
use crate::metadata::matcher::{title_matches_candidate, year_matches_hint};
use crate::metadata::providers::{is_http_url, push_unique_frame};

const MAX_DATA_IMAGE_BYTES: usize = 2 * 1024 * 1024;

/// Decodes a `data:image/...;base64,...` URI (such as TorrServe Q embedded posters) directly into `posters_dir`.
pub fn save_base64_data_image(data_uri: &str, posters_dir: &Path, stem: &str) -> Option<PathBuf> {
    let trimmed = data_uri.trim();
    let comma = trimmed.find(";base64,")?;
    let header = trimmed[..comma].to_ascii_lowercase();
    if !header.starts_with("data:image/") {
        return None;
    }
    let b64 = trimmed[comma + 8..].trim();
    if b64.is_empty() {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    if bytes.is_empty() || bytes.len() > MAX_DATA_IMAGE_BYTES {
        return None;
    }
    let ext = detect_image_extension(&bytes)?;
    fs::create_dir_all(posters_dir).ok()?;
    let dest = posters_dir.join(format!("{stem}.{ext}"));
    fs::write(&dest, &bytes).ok()?;
    Some(dest)
}

/// Free keyless TVMaze lookup — excels at series posters, descriptions, ratings, and genres.
/// Verifies title similarity and year hint to avoid grabbing unrelated foreign shows.
pub async fn apply_level_tvmaze(
    client: &Client,
    meta: &mut TorrentMetadata,
    queries: &[String],
    year_hint: Option<u16>,
) -> bool {
    for q in queries {
        let trimmed = q.trim();
        if trimmed.len() < 2 {
            continue;
        }
        let url = format!(
            "https://api.tvmaze.com/search/shows?q={}",
            percent_encode_basic(trimmed)
        );
        let Ok(resp) = client.get(&url).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(Value::Array(items)) = resp.json::<Value>().await else {
            continue;
        };
        if items.is_empty() {
            continue;
        }
        let chosen = items.iter().filter_map(|it| it.get("show")).find(|show| {
            let name = show.get("name").and_then(Value::as_str).unwrap_or("");
            if !title_matches_candidate(trimmed, name) {
                return false;
            }
            let cand_year = show
                .get("premiered")
                .and_then(Value::as_str)
                .and_then(|d| d.get(0..4))
                .and_then(|s| s.parse::<u16>().ok());
            year_matches_hint(cand_year, year_hint)
        });

        let Some(show) = chosen else {
            continue;
        };

        let mut updated = false;
        if meta.poster_url.is_none() {
            if let Some(img) = show
                .get("image")
                .and_then(|im| im.get("original").or_else(|| im.get("medium")))
                .and_then(Value::as_str)
            {
                if is_http_url(img) {
                    meta.poster_url = Some(img.to_string());
                    push_unique_frame(&mut meta.frames, img.to_string(), "TVMaze Poster");
                    updated = true;
                }
            }
        }
        if meta.synopsis.is_empty() {
            if let Some(raw_sum) = show.get("summary").and_then(Value::as_str) {
                let clean = strip_html_tags(raw_sum);
                if clean.len() >= 16 {
                    meta.synopsis = clean;
                    updated = true;
                }
            }
        }
        if meta.rating_imdb.is_none() {
            if let Some(avg) = show
                .get("rating")
                .and_then(|r| r.get("average"))
                .and_then(Value::as_f64)
                .filter(|&v| v > 0.0)
            {
                meta.rating_imdb = Some(avg as f32);
                updated = true;
            }
        }
        if meta.genres.is_empty() {
            if let Some(arr) = show.get("genres").and_then(Value::as_array) {
                meta.genres = arr
                    .iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect();
            }
        }
        if meta.original_title.is_empty() {
            if let Some(name) = show.get("name").and_then(Value::as_str) {
                if !name.trim().is_empty() {
                    meta.original_title = name.trim().to_string();
                }
            }
        }
        if updated {
            if meta.source == MetadataSource::FallbackTitle {
                meta.source = MetadataSource::TvMazeApi;
            }
            return true;
        }
    }
    false
}

/// Free keyless Apple / iTunes Media Search lookup (supports RU and EN movies & TV shows).
/// Strictly verifies candidate title & year before accepting a poster.
pub async fn apply_level_itunes(
    client: &Client,
    meta: &mut TorrentMetadata,
    queries: &[String],
    year_hint: Option<u16>,
    is_series: bool,
) -> bool {
    let media = if is_series { "tvShow" } else { "movie" };
    for q in queries {
        let trimmed = q.trim();
        if trimmed.len() < 2 {
            continue;
        }
        let has_cyr = trimmed
            .chars()
            .any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
        let country = if has_cyr { "ru" } else { "us" };
        let url = format!(
            "https://itunes.apple.com/search?term={}&media={media}&limit=8&country={country}",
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
        let Some(results) = val.get("results").and_then(Value::as_array) else {
            continue;
        };
        if results.is_empty() {
            continue;
        }
        let chosen = results.iter().find(|r| {
            let track = r.get("trackName").and_then(Value::as_str).unwrap_or("");
            let coll = r.get("collectionName").and_then(Value::as_str).unwrap_or("");
            let artist = r.get("artistName").and_then(Value::as_str).unwrap_or("");
            let matched_title = (!track.is_empty() && title_matches_candidate(trimmed, track))
                || (!coll.is_empty() && title_matches_candidate(trimmed, coll))
                || (is_series && !artist.is_empty() && title_matches_candidate(trimmed, artist));
            if !matched_title {
                return false;
            }
            let cand_year = r
                .get("releaseDate")
                .and_then(Value::as_str)
                .and_then(|d| d.get(0..4))
                .and_then(|s| s.parse::<u16>().ok());
            year_matches_hint(cand_year, year_hint)
        });

        let Some(item) = chosen else {
            continue;
        };

        let mut updated = false;
        if meta.poster_url.is_none() {
            if let Some(art) = item
                .get("artworkUrl100")
                .or_else(|| item.get("artworkUrl60"))
                .and_then(Value::as_str)
            {
                let hi_res = art
                    .replace("100x100bb", "600x600bb")
                    .replace("60x60bb", "600x600bb");
                if is_http_url(&hi_res) {
                    meta.poster_url = Some(hi_res.clone());
                    push_unique_frame(&mut meta.frames, hi_res, "Apple Poster");
                    updated = true;
                }
            }
        }
        if meta.synopsis.is_empty() {
            if let Some(desc) = item
                .get("longDescription")
                .or_else(|| item.get("shortDescription"))
                .and_then(Value::as_str)
            {
                if desc.trim().len() >= 16 {
                    meta.synopsis = desc.trim().to_string();
                    updated = true;
                }
            }
        }
        if meta.genres.is_empty() {
            if let Some(g) = item.get("primaryGenreName").and_then(Value::as_str) {
                if !g.trim().is_empty() {
                    meta.genres.push(g.trim().to_string());
                }
            }
        }
        if updated {
            if meta.source == MetadataSource::FallbackTitle {
                meta.source = MetadataSource::ItunesApi;
            }
            return true;
        }
    }
    false
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut inside = false;
    for ch in input.chars() {
        match ch {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(ch),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
