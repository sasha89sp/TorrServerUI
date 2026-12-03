pub mod cache;
pub mod external;
pub mod hybrid;
pub mod matcher;
pub mod providers;
pub mod thumbs;
pub mod tmdb_kp;

use chrono::Utc;
use reqwest::Client;
use std::fs;
use std::path::Path;
use std::time::Duration;
use torrserver_core::{
    detect_is_series, split_media_title_variants, MetadataSettings, TorrentDetailsData,
    TorrentMetadata,
};

pub use cache::{
    cached_metadata_missing_ratings, clone_cached_metadata_to_hash, detect_image_extension,
    find_cached_poster_path, load_cached_ratings_map, save_title_cache_mirror,
    try_reuse_cached_by_title, METADATA_CACHE_TTL_SECS, METADATA_NEGATIVE_CACHE_TTL_SECS,
};
use cache::{
    download_cached_image, load_cached_metadata, make_meta_portable, sanitize_hash_key,
    save_cached_metadata,
};
use external::{apply_level4_imdb, apply_level5_wikidata_ruwiki};
use hybrid::{apply_level_itunes, apply_level_tvmaze, save_base64_data_image};
use matcher::is_cyrillic_only_variants;
use providers::{apply_level1_lampa, apply_level2_tracker_html, apply_level3_kinopoisk};
pub use thumbs::{
    ensure_card_thumbnail, find_cached_card_thumb_path, generate_card_thumbnail,
    load_downscaled_rgba,
};
use tmdb_kp::{apply_kp_xml_ratings, apply_level_tmdb};

/// Options controlling the hybrid metadata resolution pipeline.
#[derive(Debug, Clone)]
pub struct MetadataResolveOptions<'a> {
    pub kinopoisk_api_key: &'a str,
    pub tmdb_api_key: &'a str,
    pub settings: &'a MetadataSettings,
    pub read_only: bool,
    pub force_refresh: bool,
    pub vpn_socks5h_proxy: Option<&'a str>,
}

/// Backwards-compatible metadata cascade entry point using default `MetadataSettings`.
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
    let defaults = MetadataSettings::default();
    resolve_metadata_with_options(
        hash,
        raw_title,
        details,
        posters_dir,
        MetadataResolveOptions {
            kinopoisk_api_key,
            tmdb_api_key: "",
            settings: &defaults,
            read_only,
            force_refresh,
            vpn_socks5h_proxy,
        },
    )
    .await
}

/// Resolves torrent metadata through a 7-day portable local cache in `UserData/torrserver/posters/`
/// and the configurable hybrid cascade (Lampa -> Tracker HTML -> Kinopoisk API -> TMDB API ->
/// RuWiki/Wikidata + Apple/iTunes RU + IMDb + TVMaze + keyless KP XML ratings).
pub async fn resolve_metadata_with_options(
    hash: &str,
    raw_title: &str,
    details: &TorrentDetailsData,
    posters_dir: &Path,
    opts: MetadataResolveOptions<'_>,
) -> TorrentMetadata {
    let safe_hash = sanitize_hash_key(hash);
    let now = Utc::now().timestamp();
    let cfg = opts.settings;

    let prev_cached = load_cached_metadata(posters_dir, &safe_hash, now);
    if !opts.force_refresh {
        if let Some(cached) = prev_cached {
            return cached;
        }
        if !opts.read_only {
            if let Some(mut cloned) = try_reuse_cached_by_title(posters_dir, raw_title, &safe_hash) {
                if cloned.tracker_url.is_none()
                    && crate::metadata::providers::is_http_url(&details.tracker_url_hint)
                {
                    cloned.tracker_url = Some(details.tracker_url_hint.clone());
                }
                return cloned;
            }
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
    let cyrillic_only = cfg.prefer_ru_for_cyrillic && is_cyrillic_only_variants(&variants);

    // Level 1: TorrServer / Lampa embedded metadata (always local/fast)
    apply_level1_lampa(&mut meta, details);

    let client = crate::vpn_proxy::build_search_http_client(opts.vpn_socks5h_proxy, 4, 6)
        .unwrap_or_else(|_| {
            Client::builder()
                .connect_timeout(Duration::from_secs(4))
                .timeout(Duration::from_secs(6))
                .user_agent("TorrServerUI/1.1 (+https://github.com/YouROK/TorrServer)")
                .build()
                .unwrap_or_else(|_| Client::new())
        });

    // Level 2: RuTracker / RuTor HTML parsing (when topic URL is known)
    if cfg.enable_tracker_html && (!meta.is_rich() || meta.kp_id.is_none()) {
        let _ = apply_level2_tracker_html(&client, &mut meta).await;
    }

    // Level 3: Kinopoisk Unofficial API v2.1 / v2.2 (when optional API key is provided)
    if cfg.enable_kp_api
        && (!meta.is_rich() || meta.rating_kp.is_none())
        && !opts.kinopoisk_api_key.trim().is_empty()
    {
        for q in [&ru_query, &primary_query] {
            if !q.is_empty()
                && apply_level3_kinopoisk(
                    &client,
                    &mut meta,
                    q,
                    year_hint,
                    opts.kinopoisk_api_key,
                )
                .await
            {
                break;
            }
        }
    }

    let mut imdb_id: Option<String> = None;

    // Level 3.5: TMDB v3/v4 API (Russian synopsis, HD poster, countries, trailer, IMDb ID)
    if cfg.enable_tmdb_api
        && (!meta.is_rich() || meta.trailer_url.is_none() || meta.poster_url.is_none())
        && !opts.tmdb_api_key.trim().is_empty()
    {
        if let Some(tt) = apply_level_tmdb(
            &client,
            &mut meta,
            &ru_query,
            &primary_query,
            year_hint,
            is_series,
            opts.tmdb_api_key,
        )
        .await
        {
            imdb_id = Some(tt);
        }
    }

    if cyrillic_only {
        // Russian-first cascade: RuWikipedia Smart Media Search -> Apple/iTunes RU -> strict IMDb/TVMaze
        if cfg.enable_ruwiki
            && (meta.poster_url.is_none() || meta.synopsis.is_empty() || meta.kp_id.is_none())
        {
            let _ = apply_level5_wikidata_ruwiki(
                &client,
                &mut meta,
                &ru_query,
                year_hint,
                is_series,
                imdb_id.as_deref(),
            )
            .await;
        }
        if cfg.enable_itunes && (meta.poster_url.is_none() || meta.synopsis.is_empty()) {
            let _ = apply_level_itunes(&client, &mut meta, &variants, year_hint, is_series).await;
        }
        if cfg.enable_imdb
            && (!meta.is_rich() || meta.poster_url.is_none() || meta.rating_imdb.is_none())
        {
            for q in &variants {
                if let Some(tt) =
                    apply_level4_imdb(&client, &mut meta, q, year_hint, is_series).await
                {
                    if imdb_id.is_none() {
                        imdb_id = Some(tt);
                    }
                    break;
                }
            }
            if cfg.enable_kp_xml_rating
                && cfg.enable_ruwiki
                && meta.kp_id.is_none()
                && meta.rating_kp.is_none()
            {
                if let Some(ref tt) = imdb_id {
                    let _ = apply_level5_wikidata_ruwiki(
                        &client,
                        &mut meta,
                        &ru_query,
                        year_hint,
                        is_series,
                        Some(tt.as_str()),
                    )
                    .await;
                }
            }
        }
        if cfg.enable_tvmaze && is_series && meta.poster_url.is_none() {
            let _ = apply_level_tvmaze(&client, &mut meta, &variants, year_hint).await;
        }
    } else {
        // International / dual-language cascade
        if cfg.enable_tvmaze && is_series && (!meta.is_rich() || meta.poster_url.is_none()) {
            let _ = apply_level_tvmaze(&client, &mut meta, &variants, year_hint).await;
        }
        if cfg.enable_imdb
            && (!meta.is_rich() || meta.frames.is_empty() || meta.rating_imdb.is_none())
        {
            for q in &variants {
                if let Some(tt) =
                    apply_level4_imdb(&client, &mut meta, q, year_hint, is_series).await
                {
                    if imdb_id.is_none() {
                        imdb_id = Some(tt);
                    }
                    break;
                }
            }
        }
        if cfg.enable_itunes && (meta.poster_url.is_none() || meta.synopsis.is_empty()) {
            let _ = apply_level_itunes(&client, &mut meta, &variants, year_hint, is_series).await;
        }
        if cfg.enable_ruwiki
            && (meta.synopsis.is_empty()
                || meta.poster_url.is_none()
                || (cfg.enable_kp_xml_rating && meta.rating_kp.is_none() && meta.kp_id.is_none()))
        {
            let _ = apply_level5_wikidata_ruwiki(
                &client,
                &mut meta,
                &ru_query,
                year_hint,
                is_series,
                imdb_id.as_deref(),
            )
            .await;
        }
    }

    // Relaxed multi-word fallback pass (ignores release year mismatch when strict pass found no poster)
    if meta.poster_url.is_none() && year_hint.is_some() {
        let multi_word: Vec<String> = variants
            .iter()
            .filter(|v| v.split_whitespace().count() >= 2)
            .cloned()
            .collect();
        if !multi_word.is_empty() {
            if cfg.enable_tmdb_api && !opts.tmdb_api_key.trim().is_empty() {
                if let Some(tt) = apply_level_tmdb(
                    &client,
                    &mut meta,
                    &ru_query,
                    &primary_query,
                    None,
                    is_series,
                    opts.tmdb_api_key,
                )
                .await
                {
                    if imdb_id.is_none() {
                        imdb_id = Some(tt);
                    }
                }
            }
            if meta.poster_url.is_none() && cfg.enable_itunes {
                let _ = apply_level_itunes(&client, &mut meta, &multi_word, None, is_series).await;
            }
            if meta.poster_url.is_none() && cfg.enable_imdb {
                for q in &multi_word {
                    if let Some(tt) = apply_level4_imdb(&client, &mut meta, q, None, is_series).await
                    {
                        if imdb_id.is_none() {
                            imdb_id = Some(tt);
                        }
                        break;
                    }
                }
            }
        }
    }

    // Keyless Kinopoisk XML ratings (`rating.kinopoisk.ru/<kp_id>.xml`) whenever `kp_id` was discovered
    if cfg.enable_kp_xml_rating && (meta.rating_kp.is_none() || meta.rating_imdb.is_none()) {
        if let Some(kp_id) = meta.kp_id {
            let _ = apply_kp_xml_ratings(&client, &mut meta, kp_id).await;
        }
    }

    // Preserve previously cached ratings / kp_id / trailer on transient network hiccups during force_refresh
    if let Some(prev) = prev_cached {
        let same_title = prev.title.eq_ignore_ascii_case(&meta.title) || meta.title.trim().is_empty();
        if same_title {
            if meta.rating_kp.is_none() {
                meta.rating_kp = prev.rating_kp;
            }
            if meta.rating_imdb.is_none() {
                meta.rating_imdb = prev.rating_imdb;
            }
            if meta.kp_id.is_none() {
                meta.kp_id = prev.kp_id;
            }
            if meta.trailer_url.is_none() {
                meta.trailer_url = prev.trailer_url;
            }
        }
    }

    // Cache poster, compact 84x116 card thumbnail, and up to 4 frames locally on disk
    if !opts.read_only {
        if opts.force_refresh && meta.poster_url.is_none() {
            // Clear stale wrong poster/thumb files on manual refresh when no valid match exists
            for ext in ["jpg", "png", "webp"] {
                let _ = fs::remove_file(posters_dir.join(format!("{safe_hash}_poster.{ext}")));
            }
            let _ = fs::remove_file(posters_dir.join(format!("{safe_hash}_thumb.jpg")));
        }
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
                let thumb_src = saved.clone();
                let thumb_dir = posters_dir.to_path_buf();
                let thumb_hash = safe_hash.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    generate_card_thumbnail(&thumb_src, &thumb_dir, &thumb_hash)
                })
                .await;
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
        if meta.poster_url.is_some() && meta.poster_local_path.is_some() {
            save_title_cache_mirror(posters_dir, raw_title, &safe_hash);
        }
    }

    meta
}

#[cfg(test)]
mod tests {
    use super::*;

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
