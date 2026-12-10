use std::collections::HashSet;
use std::sync::Arc;
use torrserver_core::TorrentDetailsData;
use torrserver_infra::{
    fetch_torrent_details, resolve_metadata_with_options, MetadataResolveOptions,
};
use torrserver_platform::open_url_in_browser;
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{DetailsState, MainWindow};

use crate::details_state::{format_watched_files_json, parse_watched_files_json};
use crate::details_ui::{
    init_details_speed_graph, persist_note_async, play_single_file_action, push_files_to_ui,
    push_lightbox_to_ui, push_metadata_and_frames_to_ui, push_peers_to_ui, resolve_origin_label,
    step_lightbox,
};
use crate::viewmodel::AppController;
use crate::vpn_bridge::resolve_active_vpn_socks5h;

pub fn wire_details_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ds = ui.global::<DetailsState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_select_torrent(move |hash| {
            load_torrent_details_action(&c, w.clone(), hash.to_string(), false);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_refresh_metadata(move |hash| {
            let h = hash.to_string();
            if !h.is_empty() {
                load_torrent_details_internal(&c, w.clone(), h, true, false);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_load_frames_now(move || {
            let h = c.details.current_selected_hash();
            if !h.is_empty() {
                load_torrent_details_internal(&c, w.clone(), h, true, true);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        ds.on_open_tracker_url(move |url| {
            let u = url.trim().to_string();
            if u.starts_with("http://") || u.starts_with("https://") {
                let logger = c.logger.clone();
                c.runtime.spawn_blocking(move || {
                    if let Err(err) = open_url_in_browser(&u) {
                        logger.warn(format!("Failed to open tracker URL: {err}"));
                    }
                });
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        ds.on_open_trailer(move |url| {
            let u = url.trim().to_string();
            if u.starts_with("http://") || u.starts_with("https://") {
                let logger = c.logger.clone();
                c.runtime.spawn_blocking(move || {
                    if let Err(err) = open_url_in_browser(&u) {
                        logger.warn(format!("Failed to open trailer URL: {err}"));
                    }
                });
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_save_torrent_note(move |hash, note| {
            let h = hash.trim().to_ascii_lowercase();
            if h.is_empty() {
                return;
            }
            let note_str = note.to_string();
            if let Ok(mut guard) = c.details.note_text.lock() {
                *guard = note_str.clone();
            }
            let watched_json = format_watched_files_json(&c.details.snapshot_watched());
            persist_note_async(&c, w.clone(), h, note_str, watched_json, true);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_toggle_video_only(move || {
            let next_only = {
                let mut guard = c
                    .details
                    .video_only_filter
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                *guard = !*guard;
                *guard
            };
            let files = c.details.snapshot_files();
            let watched = c.details.snapshot_watched();
            let h = c.details.current_selected_hash();
            if let Some(win) = w.upgrade() {
                win.global::<DetailsState>().set_video_only_filter(next_only);
                push_files_to_ui(&c, &win, &h, &files, &watched, next_only);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_play_file(move |hash, file_id, file_name| {
            play_single_file_action(
                &c,
                w.clone(),
                hash.to_string(),
                file_id,
                file_name.to_string(),
            );
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_toggle_file_watched(move |hash, file_id| {
            let h = hash.trim().to_ascii_lowercase();
            if h.is_empty() {
                return;
            }
            let (is_now_watched, watched_snapshot, watched_json) = {
                let mut guard = c
                    .details
                    .watched_ids
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let now_watched = if guard.contains(&file_id) {
                    guard.remove(&file_id);
                    false
                } else {
                    guard.insert(file_id);
                    true
                };
                (now_watched, guard.clone(), format_watched_files_json(&guard))
            };
            if is_now_watched {
                c.details.clear_recently_unwatched(&h, file_id);
            } else {
                c.details.mark_recently_unwatched(&h, file_id);
            }
            c.details.set_watched_for_hash(&h, &watched_snapshot);
            crate::episode_sync::recompute_card_play_label(&c, &h, true);
            let files = c.details.snapshot_files();
            let video_only = c.details.video_only();
            let note = c.details.note();
            if let Some(win) = w.upgrade() {
                push_files_to_ui(&c, &win, &h, &files, &watched_snapshot, video_only);
                crate::engine_bridge::re_render_torrents_from_cache(&c, &win);
            }
            persist_note_async(&c, w.clone(), h.clone(), note, watched_json, false);
            let c_v = Arc::clone(&c);
            c.runtime.spawn(async move {
                let c_sync = Arc::clone(&c_v);
                let _ = tokio::task::spawn_blocking(move || {
                    crate::lan_bridge_app::sync_lan_bridge_state(&c_sync);
                })
                .await;
                let eng = c_v.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
                let client = c_v.engine.build_client(&eng);
                if is_now_watched {
                    let _ = client.mark_file_viewed(&h, file_id).await;
                } else {
                    let _ = client.remove_file_viewed(&h, file_id).await;
                }
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_open_lightbox(move |idx| {
            let target = idx.max(0) as usize;
            if let Ok(mut guard) = c.details.lightbox_index.lock() {
                *guard = target;
            }
            if let Some(win) = w.upgrade() {
                push_lightbox_to_ui(&c, &win, target, true);
            }
        });
    }
    {
        let w = ui.as_weak();
        ds.on_close_lightbox(move || {
            if let Some(win) = w.upgrade() {
                win.global::<DetailsState>().set_lightbox_open(false);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_lightbox_prev(move || step_lightbox(&c, &w, -1));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_lightbox_next(move || step_lightbox(&c, &w, 1));
    }
}

pub fn load_torrent_details_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
    force_refresh: bool,
) {
    load_torrent_details_internal(ctrl, weak, hash, force_refresh, false);
}

fn load_torrent_details_internal(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
    force_refresh: bool,
    force_load_frames: bool,
) {
    let hash_norm = hash.trim().to_ascii_lowercase();
    if hash_norm.is_empty() {
        return;
    }

    let cached_torrent = ctrl.engine.find_torrent(&hash_norm);
    let initial_title = cached_torrent
        .as_ref()
        .map(|t| t.title.clone())
        .unwrap_or_else(|| hash_norm.clone());

    let hash_changed = {
        let mut sel = ctrl
            .details
            .selected_hash
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let changed = *sel != hash_norm;
        *sel = hash_norm.clone();
        changed
    };
    if let Ok(mut title_guard) = ctrl.details.selected_title.lock() {
        *title_guard = initial_title.clone();
    }
    if hash_changed {
        if let Ok(mut hist) = ctrl.details.speed_history.lock() {
            hist.clear();
            if let Some(ref t) = cached_torrent {
                hist.push(t.down_speed_bps);
            }
        }
        if let Ok(mut idx) = ctrl.details.lightbox_index.lock() {
            *idx = 0;
        }
    }

    {
        let weak_init = weak.clone();
        let ctrl_init = Arc::clone(ctrl);
        let h_ui = hash_norm.clone();
        let t_ui = initial_title.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak_init.upgrade() {
                let ds = win.global::<DetailsState>();
                ds.set_selected_hash(SharedString::from(h_ui));
                ds.set_selected_title(SharedString::from(t_ui));
                ds.set_meta_loading(true);
                ds.set_lightbox_open(false);
                crate::playlists_bridge::sync_playlists_ui(&ctrl_init, &win);
                if hash_changed {
                    init_details_speed_graph(&win);
                }
            }
        });
    }

    let ctrl_bg = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let db = ctrl_bg.db.clone();
        let h_db = hash_norm.clone();
        let note_row = tokio::task::spawn_blocking(move || db.get_torrent_note(&h_db))
            .await
            .ok()
            .and_then(Result::ok)
            .flatten();

        let (note_text, mut watched_ids) = match note_row {
            Some(row) => (row.note, parse_watched_files_json(&row.watched_files_json)),
            None => (String::new(), HashSet::new()),
        };

        let engine_cfg = ctrl_bg
            .settings
            .lock()
            .map(|s| s.engine.clone())
            .unwrap_or_default();
        let client = ctrl_bg.engine.build_client(&engine_cfg);
        let mut remote_added = false;
        if let Ok(remote_viewed) = client.list_viewed(&hash_norm).await {
            for id in remote_viewed {
                if !ctrl_bg.details.is_recently_unwatched(&hash_norm, id) && watched_ids.insert(id) {
                    remote_added = true;
                }
            }
        }
        ctrl_bg.details.set_watched_for_hash(&hash_norm, &watched_ids);
        if remote_added {
            let db_sync = ctrl_bg.db.clone();
            let c_lan = Arc::clone(&ctrl_bg);
            let h_sync = hash_norm.clone();
            let n_sync = note_text.clone();
            let w_json = format_watched_files_json(&watched_ids);
            tokio::task::spawn_blocking(move || {
                let _ = db_sync.upsert_torrent_note(&torrserver_core::TorrentNote {
                    hash: h_sync,
                    note: n_sync,
                    watched_files_json: w_json,
                    updated_at: crate::details_state::now_unix_secs(),
                });
                crate::lan_bridge_app::sync_lan_bridge_state(&c_lan);
            });
        }
        if let Ok(mut n) = ctrl_bg.details.note_text.lock() {
            *n = note_text.clone();
        }
        if let Ok(mut w) = ctrl_bg.details.watched_ids.lock() {
            *w = watched_ids.clone();
        }

        let mut details_data = match fetch_torrent_details(&client, &hash_norm).await {
            Ok(data) => data,
            Err(err) => {
                ctrl_bg.logger.warn(format!(
                    "TorrServer details fetch fallback for {hash_norm}: {err}"
                ));
                TorrentDetailsData {
                    hash: hash_norm.clone(),
                    title: initial_title.clone(),
                    ..Default::default()
                }
            }
        };
        let (backup_poster, backup_topic_url, backup_tracker) = ctrl_bg
            .engine
            .backup
            .lock()
            .ok()
            .and_then(|b| {
                b.records
                    .get(&hash_norm)
                    .map(|r| (r.poster.clone(), r.topic_url.clone(), r.tracker.clone()))
            })
            .unwrap_or((None, None, String::new()));
        if !torrserver_core::is_valid_poster_url(&details_data.poster_hint) {
            if let Some(saved_poster) = backup_poster {
                details_data.poster_hint = saved_poster;
            }
        }
        if details_data.tracker_url_hint.trim().is_empty() {
            if let Some(saved_url) = backup_topic_url {
                details_data.tracker_url_hint = saved_url;
            }
        }

        let raw_title = if !details_data.title.trim().is_empty() && details_data.title != hash_norm
        {
            details_data.title.clone()
        } else {
            initial_title.clone()
        };

        if ctrl_bg.details.current_selected_hash() != hash_norm {
            return;
        }

        if let Ok(mut f) = ctrl_bg.details.files.lock() {
            *f = details_data.files.clone();
        }
        ctrl_bg.details.set_files_for_hash(&hash_norm, &details_data.files);
        crate::episode_sync::recompute_card_play_label(&ctrl_bg, &hash_norm, details_data.files.len() > 1);
        if let Ok(mut p) = ctrl_bg.details.peers.lock() {
            *p = details_data.peers.clone();
        }

        let video_only = ctrl_bg.details.video_only();
        let files_push = details_data.files.clone();
        let peers_push = details_data.peers.clone();
        let watched_push = watched_ids.clone();
        let note_push = note_text.clone();
        let weak_mid = weak.clone();
        let ctrl_mid = Arc::clone(&ctrl_bg);
        let h_mid = hash_norm.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak_mid.upgrade() {
                let ds = win.global::<DetailsState>();
                ds.set_note_text(SharedString::from(note_push));
                push_files_to_ui(&ctrl_mid, &win, &h_mid, &files_push, &watched_push, video_only);
                push_peers_to_ui(&win, &peers_push);
            }
        });

        let kp_key = ctrl_bg
            .details
            .kinopoisk_api_key
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let tmdb_key = ctrl_bg
            .details
            .tmdb_api_key
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let meta_cfg = ctrl_bg
            .settings
            .lock()
            .map(|s| s.metadata.clone())
            .unwrap_or_default();
        let vpn_proxy = resolve_active_vpn_socks5h(&ctrl_bg);
        let meta = resolve_metadata_with_options(
            &hash_norm,
            &raw_title,
            &details_data,
            &ctrl_bg.storage.paths.posters_dir,
            MetadataResolveOptions {
                kinopoisk_api_key: &kp_key,
                tmdb_api_key: &tmdb_key,
                settings: &meta_cfg,
                read_only: ctrl_bg.storage.read_only,
                force_refresh,
                force_load_frames,
                vpn_socks5h_proxy: vpn_proxy.as_deref(),
            },
        )
        .await;

        ctrl_bg
            .details
            .set_card_rating(&hash_norm, meta.rating_kp, meta.rating_imdb);

        if meta_cfg.sync_posters_to_matrix {
            crate::poster_sync::sync_resolved_poster_to_matrix(
                &ctrl_bg,
                &client,
                &hash_norm,
                &raw_title,
                &meta,
                &details_data.data_json_hint,
            )
            .await;
        }

        let origin_label = resolve_origin_label(
            cached_torrent.as_ref().map(|t| t.tracker.as_str()).unwrap_or(""),
            &backup_tracker,
            meta.tracker_url.as_deref(),
        );

        if ctrl_bg.details.current_selected_hash() != hash_norm {
            return;
        }
        if let Ok(mut m) = ctrl_bg.details.metadata.lock() {
            *m = Some(meta.clone());
        }

        let weak_done = weak.clone();
        let ctrl_done = Arc::clone(&ctrl_bg);
        let h_done = hash_norm.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if force_refresh {
                crate::poster_sync::evict_card_poster_cache(&h_done);
            }
            if let Some(win) = weak_done.upgrade() {
                push_metadata_and_frames_to_ui(&win, &meta, &origin_label);
                crate::engine_bridge::re_render_torrents_from_cache(&ctrl_done, &win);
            }
        });
    });
}
