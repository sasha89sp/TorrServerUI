pub mod cache;
pub mod cinemeta;
pub mod external;
pub mod hybrid;
pub mod keyless;
pub mod keyless_fallback;
pub mod matcher;
pub mod providers;
pub mod thumbs;
pub mod tmdb_kp;
pub mod tracker_html;

use chrono::Utc;
use reqwest::Client;
use std::path::Path;
use std::time::Duration;
use torrserver_core::{
    detect_is_series, split_media_title_variants, MetadataSettings, TorrentDetailsData,
    TorrentMetadata,
};

pub use cache::{
    cached_metadata_missing_ratings, clone_cached_metadata_to_hash, compact_posters_cache,
    detect_image_extension, find_cached_poster_path, load_cached_genres_map,
    load_cached_ratings_map, save_title_cache_mirror, try_reuse_cached_by_title,
    METADATA_CACHE_TTL_SECS, METADATA_NEGATIVE_CACHE_TTL_SECS,
};
use cache::{load_cached_metadata, sanitize_hash_key};
use cinemeta::{apply_level_cinemeta_by_id, apply_level_cinemeta_search};
use external::{apply_level4_imdb, apply_level5_wikidata_ruwiki};
use hybrid::{apply_level_itunes, apply_level_tvmaze};
use keyless::{apply_kp_direct_poster, lookup_wikidata_ru_bridge};
use keyless_fallback::{persist_resolved_metadata, run_relaxed_and_jacred_pass};
use matcher::is_cyrillic_only_variants;
use providers::{apply_level1_lampa, apply_level2_tracker_html, apply_level3_kinopoisk};
pub use thumbs::{
    compress_poster_to_compact_jpeg, ensure_card_thumbnail, find_cached_card_thumb_path,
    generate_card_thumbnail, load_downscaled_rgba,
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
    pub force_load_frames: bool,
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
            force_load_frames: false,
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
    let (mut variants, year_hint) = split_media_title_variants(raw_title);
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
                .user_agent("AsrX/1.4 (+https://github.com/YouROK/TorrServer)")
                .build()
                .unwrap_or_else(|_| Client::new())
        });

    // Level 2: RuTracker / RuTor HTML parsing (when topic URL is known)
    let html_hit = if cfg.enable_tracker_html
        && (!meta.is_rich()
            || meta.kp_id.is_none()
            || meta.rating_kp.is_none()
            || meta.rating_imdb.is_none())
    {
        apply_level2_tracker_html(&client, &mut meta).await
    } else {
        Default::default()
    };

    // P1 (Early): Keyless direct Russian HD poster from Kinopoisk when kp_id is already known
    if meta.poster_url.is_none() && meta.kp_id.is_some() {
        let _ = apply_kp_direct_poster(&client, &mut meta).await;
    }

    let want_frames = !cfg.skip_frames || opts.force_load_frames;

    // Level 3: Kinopoisk Unofficial API v2.1 / v2.2 (when optional API key is provided)
    if cfg.enable_kp_api
        && (!meta.is_rich() || meta.rating_kp.is_none() || (want_frames && meta.frames.is_empty()))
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
                    want_frames,
                )
                .await
            {
                break;
            }
        }
    }

    let mut imdb_id: Option<String> = html_hit.imdb_id;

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

    // P2: Keyless Wikidata RU -> (kp_id, imdb_id, original EN title) bridge for Cyrillic titles
    let has_cyr_query = ru_query
        .chars()
        .any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    if cfg.enable_ruwiki
        && has_cyr_query
        && (meta.poster_url.is_none() || meta.kp_id.is_none() || imdb_id.is_none())
    {
        if let Some(hit) = lookup_wikidata_ru_bridge(&client, &ru_query, year_hint, 1).await {
            if meta.kp_id.is_none() {
                meta.kp_id = hit.kp_id;
            }
            if imdb_id.is_none() {
                imdb_id = hit.imdb_id;
            }
            if let Some(en) = hit.en_title {
                if meta.original_title.is_empty() {
                    meta.original_title = en.clone();
                }
                if !variants.iter().any(|v| v.eq_ignore_ascii_case(&en)) {
                    variants.push(en);
                }
            }
            if meta.poster_url.is_none() && meta.kp_id.is_some() {
                let _ = apply_kp_direct_poster(&client, &mut meta).await;
            }
        }
    }

    // P3 (Direct by IMDb ID): Fast keyless Stremio Cinemeta CDN lookup
    if let Some(ref tt) = imdb_id {
        if !meta.is_rich() || meta.poster_url.is_none() || meta.rating_imdb.is_none() {
            let _ = apply_level_cinemeta_by_id(&client, &mut meta, tt, is_series).await;
        }
    }

    if cyrillic_only {
        // Russian-first cascade: RuWikipedia -> iTunes RU -> Cinemeta -> IMDb -> TVMaze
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
        if meta.poster_url.is_none() || meta.rating_imdb.is_none() {
            if let Some(tt) =
                apply_level_cinemeta_search(&client, &mut meta, &variants, year_hint, 1, is_series)
                    .await
            {
                if imdb_id.is_none() {
                    imdb_id = Some(tt);
                }
            }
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
        // International / dual-language cascade: Cinemeta -> TVMaze -> IMDb -> iTunes -> RuWiki
        if !meta.is_rich() || meta.poster_url.is_none() || meta.rating_imdb.is_none() {
            if let Some(tt) =
                apply_level_cinemeta_search(&client, &mut meta, &variants, year_hint, 1, is_series)
                    .await
            {
                if imdb_id.is_none() {
                    imdb_id = Some(tt);
                }
            }
        }
        if cfg.enable_tvmaze && is_series && (!meta.is_rich() || meta.poster_url.is_none()) {
            let _ = apply_level_tvmaze(&client, &mut meta, &variants, year_hint).await;
        }
        if cfg.enable_imdb
            && (!meta.is_rich()
                || (want_frames && meta.frames.is_empty())
                || meta.rating_imdb.is_none())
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

    // P1 (Late): Direct Kinopoisk poster if kp_id was discovered via IMDb/Cinemeta -> Wikidata
    if meta.poster_url.is_none() && meta.kp_id.is_some() {
        let _ = apply_kp_direct_poster(&client, &mut meta).await;
    }

    // P4 + P5: ±2 year tolerance, subtitle-trimmed retry, and JacRed infohash/title fallback
    if meta.poster_url.is_none() {
        run_relaxed_and_jacred_pass(
            &client,
            &mut meta,
            &safe_hash,
            &mut variants,
            &ru_query,
            &primary_query,
            year_hint,
            is_series,
            cfg,
            opts.tmdb_api_key,
            &mut imdb_id,
        )
        .await;
    }

    // Keyless Kinopoisk XML ratings (`rating.kinopoisk.ru/<kp_id>.xml`) whenever `kp_id` was discovered
    if cfg.enable_kp_xml_rating && (meta.rating_kp.is_none() || meta.rating_imdb.is_none()) {
        if let Some(kp_id) = meta.kp_id {
            let _ = apply_kp_xml_ratings(&client, &mut meta, kp_id).await;
        }
    }
    // Fallback to plain-text ratings parsed from the tracker topic HTML if still missing
    if meta.rating_kp.is_none() {
        meta.rating_kp = html_hit.text_rating_kp;
    }
    if meta.rating_imdb.is_none() {
        meta.rating_imdb = html_hit.text_rating_imdb;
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

    // Cache compact poster, 84x116 card thumbnail, and optional frames on disk
    if !opts.read_only {
        persist_resolved_metadata(
            &client,
            &mut meta,
            &safe_hash,
            raw_title,
            posters_dir,
            opts.force_refresh,
            cfg.compact_posters_only,
            want_frames,
            &variants,
            year_hint,
            is_series,
            imdb_id.as_deref(),
        )
        .await;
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
