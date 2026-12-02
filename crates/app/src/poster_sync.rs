use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use torrserver_core::{TorrentDetailsData, TorrentMetadata};
use torrserver_infra::{
    find_cached_poster_path, resolve_metadata_cascade_with_proxy, TorrServerClient,
};
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::engine_bridge::re_render_torrents_from_cache;
use crate::viewmodel::AppController;
use crate::vpn_bridge::resolve_active_vpn_socks5h;

thread_local! {
    static CARD_POSTER_CACHE: RefCell<HashMap<String, (PathBuf, slint::Image)>> =
        RefCell::new(HashMap::new());
}

/// Loads a cached poster image for a torrent card on the UI thread, memoizing decoded images
/// in a thread-local map so 1.6s telemetry refreshes never re-decode JPEGs/PNGs from disk.
pub fn load_card_poster_cached(posters_dir: &Path, hash: &str) -> (bool, slint::Image) {
    let key = hash.trim().to_ascii_lowercase();
    let Some(path) = find_cached_poster_path(posters_dir, &key) else {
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
            if cache.len() > 300 {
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

/// Gently resolves missing posters for library torrents in the background (max 2 per cycle),
/// caches them on disk so torrent cards display real posters, and syncs them to MatriX for Lampa LAN.
pub fn start_background_poster_fetcher(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let mut attempted: HashSet<String> = HashSet::new();
        tokio::time::sleep(Duration::from_secs(4)).await;

        loop {
            if !c.os_ctx.is_visible() {
                tokio::time::sleep(Duration::from_secs(8)).await;
                continue;
            }

            let candidates: Vec<(String, String, Option<String>)> = {
                let live = c
                    .engine
                    .live_torrents
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();
                let backup_posters: std::collections::HashMap<String, String> = c
                    .engine
                    .backup
                    .lock()
                    .map(|b| {
                        b.records
                            .iter()
                            .filter_map(|(h, r)| r.poster.clone().map(|p| (h.clone(), p)))
                            .collect()
                    })
                    .unwrap_or_default();
                live.into_iter()
                    .filter(|t| {
                        let key = t.hash.to_ascii_lowercase();
                        !attempted.contains(&key)
                            && find_cached_poster_path(&c.storage.paths.posters_dir, &key).is_none()
                    })
                    .take(2)
                    .map(|t| {
                        let key = t.hash.to_ascii_lowercase();
                        let hint = backup_posters.get(&key).cloned();
                        (key, t.title, hint)
                    })
                    .collect()
            };

            if candidates.is_empty() {
                tokio::time::sleep(Duration::from_secs(12)).await;
                continue;
            }

            let kp_key = c
                .details
                .kinopoisk_api_key
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            let vpn_proxy = resolve_active_vpn_socks5h(&c);
            let eng = c.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
            let client = c.engine.build_client(&eng);

            let mut any_new_poster = false;
            for (hash, title, poster_hint) in candidates {
                attempted.insert(hash.clone());
                let details = TorrentDetailsData {
                    hash: hash.clone(),
                    title: title.clone(),
                    poster_hint: poster_hint.unwrap_or_default(),
                    ..Default::default()
                };
                let meta = resolve_metadata_cascade_with_proxy(
                    &hash,
                    &title,
                    &details,
                    &c.storage.paths.posters_dir,
                    &kp_key,
                    c.storage.read_only,
                    false,
                    vpn_proxy.as_deref(),
                )
                .await;

                if meta.poster_local_path.is_some() {
                    any_new_poster = true;
                }
                sync_resolved_poster_to_matrix(&c, &client, &hash, &title, &meta, "").await;
            }

            if any_new_poster {
                let c_ui = Arc::clone(&c);
                let w_ui = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_ui.upgrade() {
                        re_render_torrents_from_cache(&c_ui, &win);
                    }
                });
            }

            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    });
}
