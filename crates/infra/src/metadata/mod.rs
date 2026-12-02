pub mod external;
pub mod hybrid;
pub mod providers;

use chrono::Utc;
use reqwest::Client;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use torrserver_core::{
    detect_is_series, split_media_title_variants, TorrentDetailsData, TorrentMetadata,
};

use external::{apply_level4_imdb, apply_level5_wikidata_ruwiki};
use hybrid::{apply_level_itunes, apply_level_tvmaze, save_base64_data_image};
use providers::{apply_level1_lampa, apply_level2_tracker_html, apply_level3_kinopoisk, is_http_url};

pub const METADATA_CACHE_TTL_SECS: i64 = 7 * 24 * 3600;
const MAX_IMAGE_BYTES: usize = 6 * 1024 * 1024;

/// Fast O(1) disk lookup for an already cached poster file (`<hash>_poster.{jpg,png,webp}`).
pub fn find_cached_poster_path(posters_dir: &Path, hash: &str) -> Option<PathBuf> {
    let safe = sanitize_hash_key(hash);
    for ext in ["jpg", "png", "webp"] {
        let p = posters_dir.join(format!("{safe}_poster.{ext}"));
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Resolves torrent metadata through a 7-day portable local cache in `UserData/torrserver/posters/`
/// and the hybrid cascade:
/// 1. TorrServer / Lampa fields (filtering out `no-poster.jpg` placeholders; decoding `data:image` base64)
/// 2. RuTracker / RuTor HTML parsing
/// 3. Kinopoisk Unofficial API v2.1/v2.2 (when key configured)
/// 4. TVMaze (keyless, series) + Apple/iTunes Search (keyless, RU & EN) + IMDb Suggestion & JSON-LD
/// 5. Wikidata (`P345`) + RuWikipedia REST Summary
#[allow(clippy::too_many_arguments)]
pub async fn resolve_metadata_cascade(
    hash: &str,
    raw_title: &str,
    details: &TorrentDetailsData,
    posters_dir: &Path,
    kinopoisk_api_key: &str,
    read_only: bool,
    force_refresh: bool,
) -> TorrentMetadata {
    resolve_metadata_cascade_with_proxy(
        hash,
        raw_title,
        details,
        posters_dir,
        kinopoisk_api_key,
        read_only,
        force_refresh,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn resolve_metadata_cascade_with_proxy(
    hash: &str,
    raw_title: &str,
    details: &TorrentDetailsData,
    posters_dir: &Path,
    kinopoisk_api_key: &str,
    read_only: bool,
    force_refresh: bool,
    vpn_socks5h_proxy: Option<&str>,
) -> TorrentMetadata {
    let safe_hash = sanitize_hash_key(hash);
    let now = Utc::now().timestamp();

    if !force_refresh {
        if let Some(cached) = load_cached_metadata(posters_dir, &safe_hash, now) {
            return cached;
        }
    }

    let mut meta = TorrentMetadata::fallback(&safe_hash, raw_title, now);
    let (variants, year_hint) = split_media_title_variants(raw_title);
    let primary_query = variants.first().cloned().unwrap_or_default();
    let ru_query = variants
        .iter()
        .find(|v| v.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)))
        .cloned()
        .unwrap_or_else(|| primary_query.clone());
    let is_series = detect_is_series(raw_title, details.files.len());

    // Level 1: TorrServer / Lampa embedded metadata
    apply_level1_lampa(&mut meta, details);

    let client = crate::vpn_proxy::build_search_http_client(vpn_socks5h_proxy, 4, 6)
        .unwrap_or_else(|_| {
            Client::builder()
                .connect_timeout(Duration::from_secs(4))
                .timeout(Duration::from_secs(6))
                .user_agent("TorrServerUI/1.1 (+https://github.com/YouROK/TorrServer)")
                .build()
                .unwrap_or_else(|_| Client::new())
        });

    // Level 2: RuTracker / RuTor HTML parsing (when topic URL is known)
    if !meta.is_rich() {
        let _ = apply_level2_tracker_html(&client, &mut meta).await;
    }

    // Level 3: Kinopoisk Unofficial API v2.1 / v2.2 (when optional API key is provided)
    if !meta.is_rich() && !kinopoisk_api_key.trim().is_empty() {
        let mut kp_ok = false;
        for q in [&ru_query, &primary_query] {
            if !q.is_empty()
                && apply_level3_kinopoisk(&client, &mut meta, q, year_hint, kinopoisk_api_key).await
            {
                kp_ok = true;
                break;
            }
        }
        let _ = kp_ok;
    }

    // Level 4a: TVMaze (keyless, strong for TV series)
    if is_series && (!meta.is_rich() || meta.poster_url.is_none()) {
        let _ = apply_level_tvmaze(&client, &mut meta, &variants, year_hint).await;
    }

    // Level 4b: IMDb Suggestion + JSON-LD (try English/Latin variant first, then RU)
    let mut imdb_id = None;
    if !meta.is_rich() || meta.frames.is_empty() {
        for q in &variants {
            if let Some(tt) = apply_level4_imdb(&client, &mut meta, q).await {
                imdb_id = Some(tt);
                break;
            }
        }
    }

    // Level 4c: Apple / iTunes Search (keyless, fast RU & EN posters + descriptions)
    if meta.poster_url.is_none() || meta.synopsis.is_empty() {
        let _ = apply_level_itunes(&client, &mut meta, &variants, year_hint, is_series).await;
    }

    // Level 5: Wikidata (P345) + RuWikipedia REST summary (great for Russian movies/series)
    if meta.synopsis.is_empty() || meta.poster_url.is_none() {
        let _ = apply_level5_wikidata_ruwiki(&client, &mut meta, &ru_query, imdb_id.as_deref()).await;
    }

    // Cache poster and up to 4 frames locally on disk for instant Slint image loading
    if !read_only {
        if let Some(ref poster_url) = meta.poster_url {
            let saved_opt = if poster_url.trim().to_ascii_lowercase().starts_with("data:image/") {
                let uri = poster_url.clone();
                let dir = posters_dir.to_path_buf();
                let stem = format!("{safe_hash}_poster");
                tokio::task::spawn_blocking(move || save_base64_data_image(&uri, &dir, &stem))
                    .await
                    .ok()
                    .flatten()
            } else {
                download_cached_image(&client, poster_url, posters_dir, &format!("{safe_hash}_poster"))
                    .await
            };
            if let Some(saved) = saved_opt {
                meta.poster_local_path = Some(saved.display().to_string());
            }
        }
        for (idx, frame) in meta.frames.iter_mut().take(4).enumerate() {
            if let Some(saved) = download_cached_image(
                &client,
                &frame.url,
                posters_dir,
                &format!("{safe_hash}_frame_{idx}"),
            )
            .await
            {
                frame.local_path = Some(saved.display().to_string());
            }
        }
        // Persist strictly portable relative filenames inside `<hash>.json` so moving the app folder never breaks cache!
        let portable_meta = make_meta_portable(&meta);
        let _ = save_cached_metadata(posters_dir, &safe_hash, &portable_meta);
    }

    meta
}

fn make_meta_portable(meta: &TorrentMetadata) -> TorrentMetadata {
    let mut out = meta.clone();
    out.poster_local_path = out.poster_local_path.as_deref().map(path_to_portable_name);
    for frame in &mut out.frames {
        frame.local_path = frame.local_path.as_deref().map(path_to_portable_name);
    }
    out
}

fn path_to_portable_name(raw: &str) -> String {
    Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .map(String::from)
        .unwrap_or_else(|| raw.to_string())
}

fn resolve_portable_poster_file(posters_dir: &Path, stored: &str) -> Option<String> {
    let p = Path::new(stored);
    if p.is_file() {
        return Some(p.display().to_string());
    }
    let fname = p.file_name()?.to_str()?;
    let rebased = posters_dir.join(fname);
    if rebased.is_file() {
        Some(rebased.display().to_string())
    } else {
        None
    }
}

fn load_cached_metadata(posters_dir: &Path, safe_hash: &str, now: i64) -> Option<TorrentMetadata> {
    let path = posters_dir.join(format!("{safe_hash}.json"));
    let raw = fs::read_to_string(path).ok()?;
    let mut meta: TorrentMetadata = serde_json::from_str(&raw).ok()?;
    if now.saturating_sub(meta.fetched_at) > METADATA_CACHE_TTL_SECS {
        return None;
    }
    if let Some(ref stored) = meta.poster_local_path {
        meta.poster_local_path = resolve_portable_poster_file(posters_dir, stored);
    }
    for frame in &mut meta.frames {
        if let Some(ref stored) = frame.local_path {
            frame.local_path = resolve_portable_poster_file(posters_dir, stored);
        }
    }
    Some(meta)
}

fn save_cached_metadata(
    posters_dir: &Path,
    safe_hash: &str,
    meta: &TorrentMetadata,
) -> Result<(), String> {
    fs::create_dir_all(posters_dir).map_err(|e| format!("Create posters dir failed: {e}"))?;
    let target = posters_dir.join(format!("{safe_hash}.json"));
    let tmp = posters_dir.join(format!("{safe_hash}.json.tmp"));
    let body = serde_json::to_string_pretty(meta).map_err(|e| format!("Serialize meta: {e}"))?;
    fs::write(&tmp, body.as_bytes()).map_err(|e| format!("Write meta tmp: {e}"))?;
    if fs::rename(&tmp, &target).is_err() {
        let _ = fs::remove_file(&target);
        fs::rename(&tmp, &target).map_err(|e| format!("Rename meta: {e}"))?;
    }
    Ok(())
}

async fn download_cached_image(
    client: &Client,
    url: &str,
    posters_dir: &Path,
    stem: &str,
) -> Option<PathBuf> {
    if !is_http_url(url) {
        return None;
    }
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
        return None;
    }
    let ext = detect_image_extension(&bytes)?;
    let dest = posters_dir.join(format!("{stem}.{ext}"));
    let dest_write = dest.clone();
    let payload = bytes.to_vec();
    tokio::task::spawn_blocking(move || {
        if let Some(p) = dest_write.parent() {
            let _ = fs::create_dir_all(p);
        }
        fs::write(dest_write, payload)
    })
    .await
    .ok()?
    .ok()?;
    Some(dest)
}

pub fn detect_image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some("jpg");
    }
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return Some("png");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    None
}

fn sanitize_hash_key(hash: &str) -> String {
    let clean: String = hash
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .take(64)
        .collect();
    if clean.is_empty() {
        "unknown".to_string()
    } else {
        clean
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_image_magic_bytes() {
        assert_eq!(detect_image_extension(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(
            detect_image_extension(b"\x89PNG\r\n\x1a\nxxxx"),
            Some("png")
        );
        assert_eq!(detect_image_extension(b"<html>404</html>"), None);
    }

    #[test]
    fn extracts_level1_lampa_metadata() {
        let details = TorrentDetailsData {
            poster_hint: "https://example.com/poster.jpg".to_string(),
            data_json_hint: r#"{"movie":{"title":"Interstellar","overview":"Space journey","vote_average":8.7,"release_date":"2014-11-05"}}"#.to_string(),
            ..Default::default()
        };
        let mut meta = TorrentMetadata::fallback("abc123", "Interstellar.2014.2160p", 1000);
        assert!(apply_level1_lampa(&mut meta, &details));
        assert_eq!(meta.title, "Interstellar");
        assert_eq!(meta.year, Some(2014));
        assert!(meta.rating_imdb.unwrap() > 8.5);
    }
}
