use reqwest::Client;
use std::path::{Path, PathBuf};
use torrserver_core::{
    clean_media_title, MetadataSettings, MetadataSource, SearchResult, TorrentMetadata,
};

use crate::metadata::cache::download_cached_image;
use crate::metadata::cinemeta::{apply_level_cinemeta_by_id, apply_level_cinemeta_search};
use crate::metadata::external::apply_level4_imdb;
use crate::metadata::hybrid::{apply_level_itunes, apply_level_tvmaze};
use crate::metadata::keyless::{apply_kp_direct_poster, lookup_wikidata_ru_bridge};
use crate::metadata::matcher::{
    expand_subtitle_trimmed_variants, title_matches_candidate, year_matches_with_tolerance,
};
use crate::metadata::providers::{is_http_url, push_unique_frame};
use crate::metadata::tmdb_kp::apply_level_tmdb;
use crate::search::jacred::lookup_jacred_fast_sample;

/// P4: Keyless metadata enrichment via the built-in JacRed mirror pool.
/// Matches by exact `infohash` first (ideal for bare `magnet:` additions without `tracker_url`),
/// then by validated title + year, returning any discovered `imdb_id`.
pub async fn apply_level_jacred_fallback(
    client: &Client,
    meta: &mut TorrentMetadata,
    safe_hash: &str,
    queries: &[String],
    year_hint: Option<u16>,
    max_year_diff: u16,
) -> Option<String> {
    let query = queries
        .iter()
        .find(|q| q.trim().chars().count() >= 2)
        .map(String::as_str)?;

    let results = lookup_jacred_fast_sample(client, query, safe_hash).await;
    if results.is_empty() {
        return None;
    }

    let chosen = pick_best_jacred_hit(&results, safe_hash, query, year_hint, max_year_diff)?;
    let mut updated = false;

    if meta.poster_url.is_none()
        && is_http_url(&chosen.poster_url)
        && torrserver_core::is_valid_poster_url(&chosen.poster_url)
    {
        meta.poster_url = Some(chosen.poster_url.clone());
        push_unique_frame(&mut meta.frames, chosen.poster_url.clone(), "JacRed Poster");
        updated = true;
    }
    if meta.kp_id.is_none() && chosen.kp_id.is_some() {
        meta.kp_id = chosen.kp_id;
        updated = true;
    }
    if meta.rating_kp.is_none() && chosen.rating_kp.is_some() {
        meta.rating_kp = chosen.rating_kp;
        updated = true;
    }
    if meta.rating_imdb.is_none() && chosen.rating_imdb.is_some() {
        meta.rating_imdb = chosen.rating_imdb;
        updated = true;
    }
    if meta.tracker_url.is_none() && is_http_url(&chosen.topic_url) {
        meta.tracker_url = Some(chosen.topic_url.clone());
    }
    if updated && meta.source == MetadataSource::FallbackTitle {
        meta.source = MetadataSource::JacRedMeta;
    }

    if chosen.imdb_id.starts_with("tt") {
        Some(chosen.imdb_id.clone())
    } else {
        None
    }
}

fn pick_best_jacred_hit<'a>(
    results: &'a [SearchResult],
    safe_hash: &str,
    query: &str,
    year_hint: Option<u16>,
    max_year_diff: u16,
) -> Option<&'a SearchResult> {
    if !safe_hash.is_empty() && safe_hash != "unknown" {
        if let Some(exact) = results.iter().find(|r| {
            !r.infohash.is_empty()
                && r.infohash.eq_ignore_ascii_case(safe_hash)
                && (!r.poster_url.is_empty() || r.kp_id.is_some() || !r.imdb_id.is_empty())
        }) {
            return Some(exact);
        }
    }

    results
        .iter()
        .filter_map(|r| {
            if r.poster_url.is_empty() && r.kp_id.is_none() && r.imdb_id.is_empty() {
                return None;
            }
            let (cand_title, cand_year) = clean_media_title(&r.title);
            if !title_matches_candidate(query, &cand_title) {
                return None;
            }
            if !year_matches_with_tolerance(cand_year, year_hint, max_year_diff) {
                return None;
            }
            let mut score = 50i32;
            if !r.poster_url.is_empty() {
                score += 40;
            }
            if r.kp_id.is_some() {
                score += 25;
            }
            if !r.imdb_id.is_empty() {
                score += 20;
            }
            if let (Some(cy), Some(yh)) = (cand_year, year_hint) {
                if cy == yh {
                    score += 30;
                }
            }
            Some((score, r))
        })
        .max_by_key(|(sc, _)| *sc)
        .map(|(_, r)| r)
}

/// P5: Smart tolerance (`±2` years) + subtitle-trimmed retry pass + JacRed fallback
/// executed only when the strict primary pass did not obtain a poster.
#[allow(clippy::too_many_arguments)]
pub async fn run_relaxed_and_jacred_pass(
    client: &Client,
    meta: &mut TorrentMetadata,
    safe_hash: &str,
    variants: &mut Vec<String>,
    ru_query: &str,
    primary_query: &str,
    year_hint: Option<u16>,
    is_series: bool,
    cfg: &MetadataSettings,
    tmdb_api_key: &str,
    imdb_id: &mut Option<String>,
) {
    // 1. Expand with subtitle-trimmed queries (e.g. "Title: Subtitle" -> "Title")
    let trimmed_extra = expand_subtitle_trimmed_variants(variants);
    let mut retry_queries = variants.clone();
    for t in trimmed_extra {
        if !retry_queries.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
            retry_queries.push(t);
        }
    }

    // 2. Wikidata RU bridge with relaxed ±2 year tolerance (catches festival vs release year shifts)
    if meta.poster_url.is_none() && cfg.enable_ruwiki {
        for q in &retry_queries {
            if let Some(hit) = lookup_wikidata_ru_bridge(client, q, year_hint, 2).await {
                if meta.kp_id.is_none() {
                    meta.kp_id = hit.kp_id;
                }
                if imdb_id.is_none() {
                    *imdb_id = hit.imdb_id;
                }
                if let Some(en) = hit.en_title {
                    if !retry_queries.iter().any(|v| v.eq_ignore_ascii_case(&en)) {
                        retry_queries.push(en.clone());
                    }
                    if !variants.iter().any(|v| v.eq_ignore_ascii_case(&en)) {
                        variants.push(en);
                    }
                }
                break;
            }
        }
        if meta.poster_url.is_none() && meta.kp_id.is_some() {
            let _ = apply_kp_direct_poster(client, meta).await;
        }
        if meta.poster_url.is_none() {
            if let Some(tt) = imdb_id.as_deref() {
                let _ = apply_level_cinemeta_by_id(client, meta, tt, is_series).await;
            }
        }
    }

    // 3. Cinemeta search with ±2 year tolerance across all variants + subtitle-trimmed titles
    if meta.poster_url.is_none() {
        if let Some(tt) =
            apply_level_cinemeta_search(client, meta, &retry_queries, year_hint, 2, is_series).await
        {
            if imdb_id.is_none() {
                *imdb_id = Some(tt);
            }
        }
    }

    // 4. Multi-word year-agnostic retry (TMDB if key set -> iTunes -> IMDb -> TVMaze)
    let multi_word: Vec<String> = retry_queries
        .iter()
        .filter(|v| v.split_whitespace().count() >= 2)
        .cloned()
        .collect();
    if meta.poster_url.is_none() && !multi_word.is_empty() {
        if cfg.enable_tmdb_api && !tmdb_api_key.trim().is_empty() {
            if let Some(tt) = apply_level_tmdb(
                client,
                meta,
                ru_query,
                primary_query,
                None,
                is_series,
                tmdb_api_key,
            )
            .await
            {
                if imdb_id.is_none() {
                    *imdb_id = Some(tt);
                }
            }
        }
        if meta.poster_url.is_none() && cfg.enable_itunes {
            let _ = apply_level_itunes(client, meta, &multi_word, None, is_series).await;
        }
        if meta.poster_url.is_none() && cfg.enable_imdb {
            for q in &multi_word {
                if let Some(tt) = apply_level4_imdb(client, meta, q, None, is_series).await {
                    if imdb_id.is_none() {
                        *imdb_id = Some(tt);
                    }
                    break;
                }
            }
        }
        if meta.poster_url.is_none() && cfg.enable_tvmaze && is_series {
            let _ = apply_level_tvmaze(client, meta, &multi_word, None).await;
        }
    }

    // 5. JacRed fast mirror fallback (especially valuable for bare magnet links without tracker_url)
    if meta.poster_url.is_none() {
        if let Some(tt) =
            apply_level_jacred_fallback(client, meta, safe_hash, &retry_queries, year_hint, 2).await
        {
            if imdb_id.is_none() {
                *imdb_id = Some(tt);
            }
        }
        if meta.poster_url.is_none() && meta.kp_id.is_some() {
            let _ = apply_kp_direct_poster(client, meta).await;
        }
        if meta.poster_url.is_none() {
            if let Some(tt) = imdb_id.as_deref() {
                let _ = apply_level_cinemeta_by_id(client, meta, tt, is_series).await;
            }
        }
    }
}

/// If the chosen `poster_url` fails to download (e.g., dead tracker image host like fastpic/radikal),
/// clears the broken URL and automatically recovers a working poster from keyless sources.
#[allow(clippy::too_many_arguments)]
pub async fn recover_poster_after_download_failure(
    client: &Client,
    meta: &mut TorrentMetadata,
    safe_hash: &str,
    posters_dir: &Path,
    variants: &[String],
    year_hint: Option<u16>,
    is_series: bool,
    imdb_id: Option<&str>,
) -> Option<PathBuf> {
    let failed_url = meta.poster_url.take()?;
    let stem = format!("{safe_hash}_poster");

    // 1. Try direct Kinopoisk poster if kp_id is known
    if meta.kp_id.is_some() && apply_kp_direct_poster(client, meta).await {
        if let Some(ref u) = meta.poster_url {
            if u != &failed_url {
                if let Some(path) = download_cached_image(client, u, posters_dir, &stem).await {
                    return Some(path);
                }
            }
        }
        meta.poster_url = None;
    }

    // 2. Try Stremio Cinemeta by IMDb ID or search
    if let Some(tt) = imdb_id {
        if apply_level_cinemeta_by_id(client, meta, tt, is_series).await {
            if let Some(ref u) = meta.poster_url {
                if u != &failed_url {
                    if let Some(path) = download_cached_image(client, u, posters_dir, &stem).await {
                        return Some(path);
                    }
                }
            }
            meta.poster_url = None;
        }
    }
    let _ = apply_level_cinemeta_search(client, meta, variants, year_hint, 2, is_series).await;
    if let Some(ref u) = meta.poster_url {
        if u != &failed_url {
            if let Some(path) = download_cached_image(client, u, posters_dir, &stem).await {
                return Some(path);
            }
        }
        meta.poster_url = None;
    }

    // 3. Try Apple / iTunes or JacRed fallback
    let _ = apply_level_itunes(client, meta, variants, year_hint, is_series).await;
    if let Some(ref u) = meta.poster_url {
        if u != &failed_url {
            if let Some(path) = download_cached_image(client, u, posters_dir, &stem).await {
                return Some(path);
            }
        }
        meta.poster_url = None;
    }

    let _ = apply_level_jacred_fallback(client, meta, safe_hash, variants, year_hint, 2).await;
    if let Some(ref u) = meta.poster_url {
        if u != &failed_url {
            if let Some(path) = download_cached_image(client, u, posters_dir, &stem).await {
                return Some(path);
            }
        }
        meta.poster_url = None;
    }

    None
}

/// Downloads and persists resolved poster, card thumbnail, frames, portable `<hash>.json`,
/// and normalized title mirror on disk (with automatic dead-host poster recovery).
#[allow(clippy::too_many_arguments)]
pub async fn persist_resolved_metadata(
    client: &Client,
    meta: &mut TorrentMetadata,
    safe_hash: &str,
    raw_title: &str,
    posters_dir: &Path,
    force_refresh: bool,
    compact_posters_only: bool,
    download_frames: bool,
    variants: &[String],
    year_hint: Option<u16>,
    is_series: bool,
    imdb_id: Option<&str>,
) {
    if force_refresh && meta.poster_url.is_none() {
        for ext in ["jpg", "png", "webp"] {
            let _ = std::fs::remove_file(posters_dir.join(format!("{safe_hash}_poster.{ext}")));
        }
        let _ = std::fs::remove_file(posters_dir.join(format!("{safe_hash}_thumb.jpg")));
    }

    let mut saved_opt = if let Some(ref poster_url) = meta.poster_url {
        if poster_url
            .trim()
            .to_ascii_lowercase()
            .starts_with("data:image/")
        {
            let uri = poster_url.clone();
            let dir = posters_dir.to_path_buf();
            let stem = format!("{safe_hash}_poster");
            tokio::task::spawn_blocking(move || {
                crate::metadata::hybrid::save_base64_data_image(&uri, &dir, &stem)
            })
            .await
            .ok()
            .flatten()
        } else {
            download_cached_image(client, poster_url, posters_dir, &format!("{safe_hash}_poster"))
                .await
        }
    } else {
        None
    };

    if saved_opt.is_none() && meta.poster_url.is_some() {
        saved_opt = recover_poster_after_download_failure(
            client,
            meta,
            safe_hash,
            posters_dir,
            variants,
            year_hint,
            is_series,
            imdb_id,
        )
        .await;
    }

    if let Some(saved) = saved_opt {
        let thumb_dir = posters_dir.to_path_buf();
        let thumb_hash = safe_hash.to_string();
        let final_path = tokio::task::spawn_blocking(move || {
            let poster_path = if compact_posters_only {
                crate::metadata::thumbs::compress_poster_to_compact_jpeg(
                    &saved,
                    &thumb_dir,
                    &thumb_hash,
                )
                .unwrap_or(saved)
            } else {
                saved
            };
            let _ = crate::metadata::thumbs::generate_card_thumbnail(
                &poster_path,
                &thumb_dir,
                &thumb_hash,
            );
            poster_path
        })
        .await
        .ok();
        if let Some(p) = final_path {
            meta.poster_local_path = Some(p.display().to_string());
        }
    }

    if download_frames {
        for (idx, frame) in meta.frames.iter_mut().take(4).enumerate() {
            if let Some(saved) = download_cached_image(
                client,
                &frame.url,
                posters_dir,
                &format!("{safe_hash}_frame_{idx}"),
            )
            .await
            {
                frame.local_path = Some(saved.display().to_string());
            }
        }
    } else {
        meta.frames.clear();
    }

    let portable_meta = crate::metadata::cache::make_meta_portable(meta);
    let _ = crate::metadata::cache::save_cached_metadata(posters_dir, safe_hash, &portable_meta);
    if meta.poster_url.is_some() && meta.poster_local_path.is_some() {
        crate::metadata::cache::save_title_cache_mirror(posters_dir, raw_title, safe_hash);
    }
}
