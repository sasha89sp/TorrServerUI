use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use torrserver_core::{TorrentDetailsData, TorrentMetadata};
use torrserver_infra::{
    cached_metadata_missing_ratings, ensure_card_thumbnail, find_cached_card_thumb_path,
    find_cached_poster_path, load_cached_ratings_map, resolve_metadata_with_options,
    MetadataResolveOptions, TorrServerClient,
};
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::engine_bridge::re_render_torrents_from_cache;
use crate::ui_sync::invalidate_torrents_ui_fingerprint;
use crate::viewmodel::AppController;
use crate::vpn_bridge::resolve_active_vpn_socks5h;

const MAX_CARD_THUMB_CACHE: usize = 256;

thread_local! {
    static CARD_POSTER_CACHE: RefCell<HashMap<String, (PathBuf, slint::Image)>> =
        RefCell::new(HashMap::new());
}

/// Evicts a single torrent hash from the UI-thread card thumbnail cache (e.g. after manual refresh).
pub fn evict_card_poster_cache(hash: &str) {
    let key = hash.trim().to_ascii_lowercase();
    CARD_POSTER_CACHE.with(|cell| {
        cell.borrow_mut().remove(&key);
    });
    invalidate_torrents_ui_fingerprint();
}

/// Clears all decoded card thumbnails from UI RAM (e.g. after clearing poster cache in Settings).
pub fn clear_card_poster_cache() {
    CARD_POSTER_CACHE.with(|cell| {
        cell.borrow_mut().clear();
    });
    invalidate_torrents_ui_fingerprint();
}

/// Loads ONLY the compact `84x116` JPEG thumbnail (`<hash>_thumb.jpg`) for a torrent card on the UI thread.
/// Never decodes multi-megapixel full-res posters into Slint RGBA RAM (~39 KB per card instead of ~14 MB).
pub fn load_card_poster_cached(posters_dir: &Path, hash: &str) -> (bool, slint::Image) {
    let key = hash.trim().to_ascii_lowercase();
    let Some(path) = find_cached_card_thumb_path(posters_dir, &key) else {
        return (false, slint::Image::default());
    };
    CARD_POSTER_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some((cached_path, img)) = cache.get(&key) {
            if *cached_path == path {
                return (true, img.clone());
            }
        }
        if let Ok(img) = slint::Image::load_from_path(&path) {
            if cache.len() >= MAX_CARD_THUMB_CACHE {
                cache.clear();
            }
            cache.insert(key, (path, img.clone()));
            (true, img)
        } else {
            (false, slint::Image::default())
        }
    })
}

/// Pushes a resolved HTTP(S) poster (and optional Lampa JSON `data`) back to TorrServer MatriX
/// so LAN clients like Lampa immediately display posters discovered by TorrServerUI.
pub async fn sync_resolved_poster_to_matrix(
    ctrl: &Arc<AppController>,
    client: &TorrServerClient,
    hash: &str,
    raw_title: &str,
    meta: &TorrentMetadata,
    existing_data_hint: &str,
) {
    let Some(ref poster_url) = meta.poster_url else {
        return;
    };
    let lower = poster_url.trim().to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return;
    }

    // Update local backup store with resolved HTTP poster URL
    if let Ok(mut backup) = ctrl.engine.backup.lock() {
        if backup.update_poster(hash, poster_url) {
            let _ = backup.persist(&ctrl.storage.paths.torrserver_dir, ctrl.storage.read_only);
        }
    }

    // Only enrich MatriX if this torrent is actually published to MatriX/Lampa
    let pl_cfg = ctrl
        .settings
        .lock()
        .map(|s| s.playlists.clone())
        .unwrap_or_default();
    if !ctrl.playlists.is_hash_published(hash, &pl_cfg) {
        return;
    }

    // Keep existing Lampa JSON intact; only supply compact Lampa-compatible JSON when empty or numeric ID
    let data_to_send = if existing_data_hint.trim().starts_with('{') {
        None
    } else if !meta.synopsis.is_empty() || meta.rating_kp.is_some() || meta.rating_imdb.is_some() {
        Some(
            serde_json::json!({
                "lampa": {
                    "title": meta.title,
                    "original_title": meta.original_title,
                    "overview": meta.synopsis,
                    "img": poster_url,
                    "kp_rating": meta.rating_kp,
                    "imdb_rating": meta.rating_imdb
                }
            })
            .to_string(),
        )
    } else {
        None
    };

    let _ = client
        .set_torrent_metadata(
            hash,
            Some(raw_title),
            Some(poster_url.as_str()),
            data_to_send.as_deref(),
        )
        .await;
}

/// Gently generates missing `84x116` thumbnails for already-cached posters (fast local pass)
/// and resolves missing posters for library torrents in the background (max 2 per cycle),
/// syncing discovered HTTP posters to MatriX for Lampa LAN.
pub fn start_background_poster_fetcher(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        // Phase 0 (startup): preload cached KP/IMDb ratings from posters/*.json off the UI thread
        {
            let dir = c.storage.paths.posters_dir.clone();
            let ratings = tokio::task::spawn_blocking(move || load_cached_ratings_map(&dir))
                .await
                .unwrap_or_default();
            if c.details.load_card_ratings_batch(ratings) > 0 {
                let c_ui = Arc::clone(&c);
                let w_ui = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    invalidate_torrents_ui_fingerprint();
                    if let Some(win) = w_ui.upgrade() {
                        re_render_torrents_from_cache(&c_ui, &win);
                    }
                });
            }
        }

        let mut attempted: HashSet<String> = HashSet::new();
        let mut last_rescan_gen = c.details.poster_rescan_generation();
        let mut manual_rescan_active = false;
        tokio::time::sleep(Duration::from_secs(2)).await;

        loop {
            let cur_gen = c.details.poster_rescan_generation();
            if cur_gen != last_rescan_gen {
                last_rescan_gen = cur_gen;
                attempted.clear();
                manual_rescan_active = true;
            }

            if !c.os_ctx.is_visible() {
                tokio::time::sleep(Duration::from_secs(8)).await;
                continue;
            }

            // Phase 1 (local disk only): convert any legacy full-res cached posters into tiny 84x116 thumbs
            if !c.storage.read_only {
                let need_thumbs: Vec<String> = {
                    let live = c
                        .engine
                        .live_torrents
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default();
                    live.into_iter()
                        .map(|t| t.hash.to_ascii_lowercase())
                        .filter(|key| {
                            find_cached_card_thumb_path(&c.storage.paths.posters_dir, key).is_none()
                                && find_cached_poster_path(&c.storage.paths.posters_dir, key).is_some()
                        })
                        .take(24)
                        .collect()
                };
                if !need_thumbs.is_empty() {
                    let dir = c.storage.paths.posters_dir.clone();
                    let made_any = tokio::task::spawn_blocking(move || {
                        let mut created = false;
                        for key in need_thumbs {
                            if ensure_card_thumbnail(&dir, &key).is_some() {
                                created = true;
                            }
                        }
                        created
                    })
                    .await
                    .unwrap_or(false);

                    if made_any {
                        let c_ui = Arc::clone(&c);
                        let w_ui = weak.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            invalidate_torrents_ui_fingerprint();
                            if let Some(win) = w_ui.upgrade() {
                                re_render_torrents_from_cache(&c_ui, &win);
                            }
                        });
                    }
                    tokio::time::sleep(Duration::from_millis(350)).await;
                    continue;
                }
            }

            let meta_cfg = c
                .settings
                .lock()
                .map(|s| s.metadata.clone())
                .unwrap_or_default();
            if !meta_cfg.auto_fetch && !manual_rescan_active {
                tokio::time::sleep(Duration::from_secs(6)).await;
                continue;
            }

            // Phase 2 (network): resolve missing posters OR upgrade legacy cached posters missing ratings (2 per cycle)
            let candidates: Vec<(String, String, Option<String>, Option<String>, bool)> = {
                let live = c
                    .engine
                    .live_torrents
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();
                let backup_hints: HashMap<String, (Option<String>, Option<String>)> = c
                    .engine
                    .backup
                    .lock()
                    .map(|b| {
                        b.records
                            .iter()
                            .map(|(h, r)| (h.clone(), (r.poster.clone(), r.topic_url.clone())))
                            .collect()
                    })
                    .unwrap_or_default();
                live.into_iter()
                    .filter_map(|t| {
                        let key = t.hash.to_ascii_lowercase();
                        if attempted.contains(&key) {
                            return None;
                        }
                        let missing_poster =
                            find_cached_poster_path(&c.storage.paths.posters_dir, &key).is_none();
                        let missing_ratings = !missing_poster
                            && cached_metadata_missing_ratings(&c.storage.paths.posters_dir, &key);
                        if !missing_poster && !missing_ratings {
                            return None;
                        }
                        let (poster_h, topic_h) = backup_hints
                            .get(&key)
                            .cloned()
                            .unwrap_or((None, None));
                        Some((key, t.title, poster_h, topic_h, missing_ratings))
                    })
                    .take(2)
                    .collect()
            };

            if candidates.is_empty() {
                manual_rescan_active = false;
                tokio::time::sleep(Duration::from_secs(12)).await;
                continue;
            }

            let kp_key = c
                .details
                .kinopoisk_api_key
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            let tmdb_key = c
                .details
                .tmdb_api_key
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            let vpn_proxy = resolve_active_vpn_socks5h(&c);
            let eng = c.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
            let client = c.engine.build_client(&eng);

            let mut any_update = false;
            for (hash, title, poster_hint, topic_hint, upgrade_ratings) in candidates {
                attempted.insert(hash.clone());
                let details = TorrentDetailsData {
                    hash: hash.clone(),
                    title: title.clone(),
                    poster_hint: poster_hint.unwrap_or_default(),
                    tracker_url_hint: topic_hint.unwrap_or_default(),
                    ..Default::default()
                };
                let meta = resolve_metadata_with_options(
                    &hash,
                    &title,
                    &details,
                    &c.storage.paths.posters_dir,
                    MetadataResolveOptions {
                        kinopoisk_api_key: &kp_key,
                        tmdb_api_key: &tmdb_key,
                        settings: &meta_cfg,
                        read_only: c.storage.read_only,
                        force_refresh: upgrade_ratings,
                        vpn_socks5h_proxy: vpn_proxy.as_deref(),
                    },
                )
                .await;

                if meta.poster_local_path.is_some() {
                    any_update = true;
                }
                if c.details
                    .set_card_rating(&hash, meta.rating_kp, meta.rating_imdb)
                {
                    any_update = true;
                }
                if meta_cfg.sync_posters_to_matrix {
                    sync_resolved_poster_to_matrix(&c, &client, &hash, &title, &meta, "").await;
                }
            }

            if any_update {
                let c_ui = Arc::clone(&c);
                let w_ui = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    invalidate_torrents_ui_fingerprint();
                    if let Some(win) = w_ui.upgrade() {
                        re_render_torrents_from_cache(&c_ui, &win);
                    }
                });
            }

            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    });
}
