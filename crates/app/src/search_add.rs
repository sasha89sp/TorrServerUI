use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::{
    build_magnet_with_trackers, extract_infohash_from_magnet, media_title_cache_key,
    SearchGenreFilter, SearchPreviewScope, SearchProvider, SearchResult, TorrentDetailsData,
    TorrentMetadata,
};
use torrserver_infra::{
    clone_cached_metadata_to_hash, fetch_rutracker_topic_magnet, find_cached_card_thumb_path,
    merge_live_with_backup, resolve_metadata_with_options, MetadataResolveOptions,
};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, SearchState};

use crate::engine_bridge::{re_render_torrents_from_cache, trigger_swarm_scrape};
use crate::playlists_bridge::assign_torrent_to_target_playlist;
use crate::playlists_export::save_local_unpublished_torrent;
use crate::poster_sync::{evict_card_poster_cache, sync_resolved_poster_to_matrix};
use crate::search_bridge::push_search_results_to_ui;
use crate::search_preview_bridge::resolve_search_cache_key;
use crate::stage8_helpers::SendWeakMainWindow;
use crate::viewmodel::AppController;
use crate::vpn_bridge::resolve_active_vpn_socks5h;

pub fn build_search_details_data(cache_key: String, item: &SearchResult) -> TorrentDetailsData {
    let mut lampa_obj = serde_json::Map::new();
    if !item.title.trim().is_empty() {
        lampa_obj.insert("title".to_string(), serde_json::json!(item.title));
    }
    if let Some(kp) = item.kp_id {
        lampa_obj.insert("kp_id".to_string(), serde_json::json!(kp));
    }
    if let Some(rk) = item.rating_kp {
        lampa_obj.insert("kp_rating".to_string(), serde_json::json!(rk));
    }
    if let Some(ri) = item.rating_imdb {
        lampa_obj.insert("imdb_rating".to_string(), serde_json::json!(ri));
    }
    if !item.poster_url.trim().is_empty() {
        lampa_obj.insert("img".to_string(), serde_json::json!(item.poster_url));
    }
    let data_json_hint = if !lampa_obj.is_empty() {
        serde_json::json!({ "lampa": lampa_obj }).to_string()
    } else {
        String::new()
    };
    TorrentDetailsData {
        hash: cache_key,
        title: item.title.clone(),
        poster_hint: item.poster_url.clone(),
        tracker_url_hint: item.topic_url.clone(),
        data_json_hint,
        ..Default::default()
    }
}

pub fn seed_search_results_metadata(ctrl: &Arc<AppController>, results: &[SearchResult]) {
    let scope = ctrl
        .settings
        .lock()
        .map(|s| s.metadata.search_preview_scope)
        .unwrap_or_default();
    let mut batch: HashMap<String, (Option<f32>, Option<f32>)> = HashMap::new();
    for item in results {
        if item.rating_kp.is_none() && item.rating_imdb.is_none() {
            continue;
        }
        let ratings = (item.rating_kp, item.rating_imdb);
        let key = resolve_search_cache_key(&ctrl.storage.paths.posters_dir, item, scope);
        batch.insert(key, ratings);
        let ih = item.infohash.trim().to_ascii_lowercase();
        if !ih.is_empty() {
            batch.insert(ih, ratings);
        }
    }
    ctrl.details.load_card_ratings_batch(batch);
}

fn read_api_keys_and_proxy(ctrl: &Arc<AppController>) -> (String, String, Option<String>) {
    let kp = ctrl.details.kinopoisk_api_key.lock().map(|g| g.clone()).unwrap_or_default();
    let tmdb = ctrl.details.tmdb_api_key.lock().map(|g| g.clone()).unwrap_or_default();
    (kp, tmdb, resolve_active_vpn_socks5h(ctrl))
}

fn apply_item_card_ratings(
    ctrl: &AppController,
    hash: &str,
    meta: &Option<TorrentMetadata>,
    item: &SearchResult,
) {
    let (rk, ri) = meta
        .as_ref()
        .map(|m| (m.rating_kp, m.rating_imdb))
        .unwrap_or((item.rating_kp, item.rating_imdb));
    ctrl.details.set_card_rating(hash, rk, ri);
}

pub fn spawn_search_batch_enrichment(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    generation: u64,
) {
    let meta_cfg = ctrl.settings.lock().map(|s| s.metadata.clone()).unwrap_or_default();
    let results = ctrl.search.raw_results.lock().map(|g| g.clone()).unwrap_or_default();
    if !meta_cfg.auto_fetch
        || meta_cfg.search_preview_scope == SearchPreviewScope::SelectedOnly
        || results.is_empty()
    {
        ctrl.search.genres_enriching.store(false, Ordering::Relaxed);
        return;
    }

    let (c, w) = (Arc::clone(ctrl), weak.clone());
    ctrl.runtime.spawn(async move {
        let (kp_key, tmdb_key, vpn_proxy) = read_api_keys_and_proxy(&c);
        let mut seen_keys = HashSet::new();
        let mut queue: Vec<(String, SearchResult)> = Vec::new();
        for item in results {
            let key = resolve_search_cache_key(&c.storage.paths.posters_dir, &item, meta_cfg.search_preview_scope);
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let has_thumb = find_cached_card_thumb_path(&c.storage.paths.posters_dir, &key).is_some();
            let (rk, ri) = c.details.get_card_rating(&key);
            let has_genres = c.search.has_cached_genres(&key)
                || (!item.infohash.trim().is_empty() && c.search.has_cached_genres(&item.infohash));
            if has_thumb && (rk.is_some() || ri.is_some()) && has_genres {
                continue;
            }
            queue.push((key, item));
            if queue.len() >= 60 {
                break;
            }
        }

        c.search.genres_enriching.store(!queue.is_empty(), Ordering::Relaxed);
        for chunk in queue.chunks(3) {
            if c.search.query_generation() != generation {
                return;
            }
            let mut handles = Vec::with_capacity(chunk.len());
            for (key, item) in chunk {
                let key_c = key.clone();
                let item_c = item.clone();
                let dir = c.storage.paths.posters_dir.clone();
                let kp_c = kp_key.clone();
                let tmdb_c = tmdb_key.clone();
                let cfg_c = meta_cfg.clone();
                let ro = c.storage.read_only;
                let vpn_c = vpn_proxy.clone();
                handles.push(tokio::spawn(async move {
                    let details = build_search_details_data(key_c.clone(), &item_c);
                    let meta = resolve_metadata_with_options(
                        &key_c,
                        &item_c.title,
                        &details,
                        &dir,
                        MetadataResolveOptions {
                            kinopoisk_api_key: &kp_c,
                            tmdb_api_key: &tmdb_c,
                            settings: &cfg_c,
                            read_only: ro,
                            force_refresh: false,
                            force_load_frames: false,
                            vpn_socks5h_proxy: vpn_c.as_deref(),
                        },
                    )
                    .await;
                    (key_c, item_c.infohash.to_ascii_lowercase(), meta)
                }));
            }

            let mut updated_keys = Vec::new();
            for h in handles {
                if let Ok((key_c, ih, meta)) = h.await {
                    c.details
                        .set_card_rating(&key_c, meta.rating_kp, meta.rating_imdb);
                    c.search.cache_genres(&key_c, &meta.genres);
                    if !ih.is_empty() {
                        c.details
                            .set_card_rating(&ih, meta.rating_kp, meta.rating_imdb);
                        c.search.cache_genres(&ih, &meta.genres);
                    }
                    updated_keys.push(key_c);
                }
            }

            if !updated_keys.is_empty() && c.search.query_generation() == generation {
                let c_ui = Arc::clone(&c);
                let w_ui = w.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    for k in &updated_keys {
                        evict_card_poster_cache(k);
                    }
                    if let Some(win) = w_ui.upgrade() {
                        push_search_results_to_ui(&c_ui, &win);
                    }
                });
            }
        }
        if c.search.query_generation() == generation {
            c.search.genres_enriching.store(false, Ordering::Relaxed);
            let active_genre = c.search.genre_filter.lock().map(|g| *g).unwrap_or(SearchGenreFilter::All);
            if active_genre != SearchGenreFilter::All {
                let c_ui = Arc::clone(&c);
                let w_ui = w.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_ui.upgrade() {
                        push_search_results_to_ui(&c_ui, &win);
                    }
                });
            }
        }
    });
}

fn find_cached_search_meta_for_item(
    ctrl: &AppController,
    item: &SearchResult,
    target_hash: &str,
) -> Option<TorrentMetadata> {
    let posters_dir = &ctrl.storage.paths.posters_dir;
    let scope = ctrl
        .settings
        .lock()
        .map(|s| s.metadata.search_preview_scope)
        .unwrap_or_default();
    let mut keys = Vec::new();
    let primary = resolve_search_cache_key(posters_dir, item, scope);
    keys.push(primary);
    let ih = item.infohash.trim().to_ascii_lowercase();
    if !ih.is_empty() {
        keys.push(ih);
    }
    if scope != SearchPreviewScope::SelectedOnly {
        keys.push(media_title_cache_key(&item.title));
    }
    for key in keys {
        if let Some(meta) =
            clone_cached_metadata_to_hash(posters_dir, &key, target_hash, &item.title)
        {
            return Some(meta);
        }
    }
    None
}

pub fn add_search_result_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    id: String,
    play_after: bool,
    offline_after: bool,
) {
    let Some(item) = ctrl.search.find_result(&id) else {
        return;
    };
    let ctrl_bg = Arc::clone(ctrl);
    let weak_send = SendWeakMainWindow(weak);
    ctrl.runtime.spawn(async move {
        let mut magnet = item.magnet.clone();
        if magnet.trim().is_empty() && item.provider == SearchProvider::RuTracker {
            let manual_proxy = ctrl_bg
                .settings
                .lock()
                .map(|s| s.search.rutracker_proxy.clone())
                .unwrap_or_default();
            let proxy = crate::vpn_bridge::resolve_proxy_for_url(
                &ctrl_bg,
                &item.topic_url,
                manual_proxy,
            )
            .await;
            let cookie = ctrl_bg.search.current_cookie();
            match fetch_rutracker_topic_magnet(&proxy, &cookie, &item.topic_url).await {
                Ok(m) => magnet = m,
                Err(err) => {
                    ctrl_bg.logger.warn(format!("RuTracker magnet resolve: {err}"));
                    set_search_note(&weak_send, err);
                    return;
                }
            }
        }
        if magnet.trim().is_empty() && !item.infohash.is_empty() {
            magnet = build_magnet_with_trackers(&item.infohash, &item.title);
        }
        if magnet.trim().is_empty() {
            set_search_note(&weak_send, "Magnet URI unavailable for this result.");
            return;
        }

        let (eng, pl_cfg, meta_cfg) = ctrl_bg
            .settings
            .lock()
            .map(|s| (s.engine.clone(), s.playlists.clone(), s.metadata.clone()))
            .unwrap_or_default();
        let publish_target = ctrl_bg
            .playlists
            .is_playlist_published(&pl_cfg.target_add_playlist_id, &pl_cfg);

        let pre_hash = if !item.infohash.is_empty() {
            item.infohash.trim().to_ascii_lowercase()
        } else {
            extract_infohash_from_magnet(&magnet).unwrap_or_default()
        };
        let cloned_meta = if !pre_hash.is_empty() {
            find_cached_search_meta_for_item(&ctrl_bg, &item, &pre_hash)
        } else {
            None
        };
        let initial_poster: Option<String> = cloned_meta
            .as_ref()
            .and_then(|m| m.poster_url.clone())
            .filter(|u| torrserver_core::is_valid_poster_url(u))
            .or_else(|| {
                let p = item.poster_url.trim();
                torrserver_core::is_valid_poster_url(p).then(|| p.to_string())
            });

        if !play_after && !offline_after && !publish_target && !pre_hash.is_empty() {
            apply_item_card_ratings(&ctrl_bg, &pre_hash, &cloned_meta, &item);
            save_local_unpublished_torrent(
                &ctrl_bg,
                &weak,
                &pre_hash,
                &item.title,
                &magnet,
                item.provider.label(),
                initial_poster.clone(),
                item.size_bytes,
                item.seeds,
                item.seeds.saturating_add(item.leeches),
            );
            if let Ok(mut b) = ctrl_bg.engine.backup.lock() {
                if b.update_topic_url(&pre_hash, &item.topic_url) {
                    let _ = b.persist(&ctrl_bg.storage.paths.torrserver_dir, ctrl_bg.storage.read_only);
                }
            }
            if cloned_meta.is_none() {
                resolve_and_sync_added_item(&ctrl_bg, &weak, &pre_hash, &item).await;
            } else {
                trigger_library_ui_refresh(&ctrl_bg, &weak, &pre_hash);
            }
            set_search_note(&weak, format!("Добавлено локально (скрыто от Lampa): {}", item.title));
            return;
        }

        let client = ctrl_bg.engine.build_client(&eng);
        match client
            .add_magnet(&magnet, Some(&item.title), initial_poster.as_deref())
            .await
        {
            Ok(hash) => {
                let effective_hash = if hash.is_empty() {
                    pre_hash.clone()
                } else {
                    hash.trim().to_ascii_lowercase()
                };
                let final_meta = if effective_hash != pre_hash && !effective_hash.is_empty() {
                    find_cached_search_meta_for_item(&ctrl_bg, &item, &effective_hash)
                } else {
                    cloned_meta
                };
                apply_item_card_ratings(&ctrl_bg, &effective_hash, &final_meta, &item);
                let merged = {
                    let mut backup = ctrl_bg
                        .engine
                        .backup
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    backup.record_added_full(
                        &effective_hash,
                        &item.title,
                        &magnet,
                        item.provider.label(),
                        None,
                        initial_poster.clone(),
                        item.size_bytes,
                        item.seeds,
                        item.seeds.saturating_add(item.leeches),
                    );
                    backup.update_topic_url(&effective_hash, &item.topic_url);
                    let _ = backup.persist(&ctrl_bg.storage.paths.torrserver_dir, ctrl_bg.storage.read_only);
                    let cur = ctrl_bg
                        .engine
                        .live_torrents
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default();
                    merge_live_with_backup(&cur, &backup.records)
                };
                if let Ok(mut live) = ctrl_bg.engine.live_torrents.lock() {
                    *live = merged;
                }
                assign_torrent_to_target_playlist(&ctrl_bg, &weak, &effective_hash);
                ctrl_bg.logger.info(format!(
                    "Added search result from {}: {} ({effective_hash})",
                    item.provider.label(),
                    item.title
                ));
                set_search_note(&weak, format!("Добавлено: {}", item.title));
                trigger_library_ui_refresh(&ctrl_bg, &weak, &effective_hash);

                if let Some(ref m) = final_meta {
                    if meta_cfg.sync_posters_to_matrix {
                        sync_resolved_poster_to_matrix(&ctrl_bg, &client, &effective_hash, &item.title, m, "").await;
                    }
                } else {
                    let c_meta = Arc::clone(&ctrl_bg);
                    let w_meta = weak.clone();
                    let h_meta = effective_hash.clone();
                    let it_meta = item.clone();
                    ctrl_bg.runtime.spawn(async move {
                        resolve_and_sync_added_item(&c_meta, &w_meta, &h_meta, &it_meta).await;
                    });
                }

                if play_after && !effective_hash.is_empty() {
                    crate::torrent_actions::play_torrent_action(&ctrl_bg, weak.clone(), effective_hash);
                } else if offline_after && !effective_hash.is_empty() {
                    crate::downloads_series::handle_save_torrent_offline(&ctrl_bg, weak.clone(), effective_hash);
                }
            }
            Err(err) => {
                ctrl_bg.logger.warn(format!("Add search result failed: {err}"));
                set_search_note(&weak, format!("Ошибка добавления: {err}"));
            }
        }
    });
}

async fn resolve_and_sync_added_item(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    hash: &str,
    item: &SearchResult,
) {
    let (meta_cfg, eng) = ctrl
        .settings
        .lock()
        .map(|s| (s.metadata.clone(), s.engine.clone()))
        .unwrap_or_default();
    let (kp_key, tmdb_key, vpn_proxy) = read_api_keys_and_proxy(ctrl);
    let details = build_search_details_data(hash.to_string(), item);
    let meta = resolve_metadata_with_options(
        hash,
        &item.title,
        &details,
        &ctrl.storage.paths.posters_dir,
        MetadataResolveOptions {
            kinopoisk_api_key: &kp_key,
            tmdb_api_key: &tmdb_key,
            settings: &meta_cfg,
            read_only: ctrl.storage.read_only,
            force_refresh: false,
            force_load_frames: false,
            vpn_socks5h_proxy: vpn_proxy.as_deref(),
        },
    )
    .await;

    ctrl.details
        .set_card_rating(hash, meta.rating_kp, meta.rating_imdb);
    if meta_cfg.sync_posters_to_matrix {
        let client = ctrl.engine.build_client(&eng);
        sync_resolved_poster_to_matrix(ctrl, &client, hash, &item.title, &meta, "").await;
    }
    trigger_library_ui_refresh(ctrl, weak, hash);
    ctrl.details.wake_poster_fetcher();
    trigger_swarm_scrape(ctrl, weak.clone());
}

fn trigger_library_ui_refresh(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    hash: &str,
) {
    let c_ui = Arc::clone(ctrl);
    let w_ui = weak.clone();
    let h_evict = hash.to_string();
    let _ = slint::invoke_from_event_loop(move || {
        evict_card_poster_cache(&h_evict);
        if let Some(win) = w_ui.upgrade() {
            re_render_torrents_from_cache(&c_ui, &win);
            push_search_results_to_ui(&c_ui, &win);
        }
    });
}

pub fn set_search_note(weak: &SendWeakMainWindow, msg: impl Into<String>) {
    let text = msg.into();
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            win.global::<SearchState>()
                .set_status_note(SharedString::from(text));
        }
    });
}
