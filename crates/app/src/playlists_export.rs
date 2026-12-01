use chrono::Utc;
use std::fs;
use std::sync::Arc;
use torrserver_core::{
    build_magnet_with_trackers, export_playlist_json, export_playlist_m3u, Playlist,
    PlaylistExportItem, PLAYLIST_ALL_ID, PLAYLIST_MINE_ID,
};
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::engine_bridge::re_render_torrents_from_cache;
use crate::playlists_bridge::sync_playlists_ui;
use crate::stage8_helpers::show_toast;
use crate::torrent_actions::delete_torrent_action;
use crate::viewmodel::AppController;

pub fn assign_torrent_to_target_playlist(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    hash: &str,
) {
    let target_pid = ctrl
        .settings
        .lock()
        .map(|s| s.playlists.target_add_playlist_id.clone())
        .unwrap_or_else(|_| PLAYLIST_MINE_ID.to_string());
    assign_torrents_batch_to_playlist(ctrl, weak, target_pid, vec![hash.to_string()]);
}

pub fn assign_torrents_batch_to_playlist(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    target_pid: String,
    hashes: Vec<String>,
) {
    if target_pid.is_empty() || target_pid == PLAYLIST_ALL_ID {
        return;
    }
    let clean_hashes: Vec<String> = hashes
        .into_iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .filter(|h| !h.is_empty())
        .collect();
    if clean_hashes.is_empty() {
        return;
    }
    if let Ok(mut links) = ctrl.playlists.links.lock() {
        let set = links.entry(target_pid.clone()).or_default();
        for h in &clean_hashes {
            set.insert(h.clone());
        }
    }
    let db = ctrl.db.clone();
    let c_ui = Arc::clone(ctrl);
    let w_ui = weak.clone();
    ctrl.runtime.spawn_blocking(move || {
        for h in &clean_hashes {
            let _ = db.assign_torrent_to_playlist(&target_pid, h);
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_ui.upgrade() {
                sync_playlists_ui(&c_ui, &win);
                re_render_torrents_from_cache(&c_ui, &win);
            }
        });
    });
}

pub fn delete_torrent_everywhere_impl(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
) {
    let db = ctrl.db.clone();
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak.clone();
    let h_db = hash.clone();
    ctrl.runtime.spawn_blocking(move || {
        let _ = db.remove_torrent_from_all_playlists(&h_db);
        c_bg.playlists.reload_from_db(&db);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_bg.upgrade() {
                sync_playlists_ui(&c_bg, &win);
            }
        });
    });
    delete_torrent_action(ctrl, weak, hash);
}

pub fn export_active_playlist(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    as_m3u: bool,
) {
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak.clone();
    ctrl.runtime.spawn_blocking(move || {
        let active_id = c_bg.playlists.active_id();
        let playlists = c_bg
            .playlists
            .playlists
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let pl = playlists
            .into_iter()
            .find(|p| p.id == active_id)
            .unwrap_or_else(|| Playlist {
                id: PLAYLIST_ALL_ID.to_string(),
                name: "Все".to_string(),
                is_system: true,
                revision: 1,
                updated_at: Utc::now().timestamp(),
            });

        let live = c_bg
            .engine
            .live_torrents
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let filtered = c_bg.playlists.filter_torrents(&live);
        let items: Vec<PlaylistExportItem> = filtered
            .iter()
            .map(|t| PlaylistExportItem {
                hash: t.hash.clone(),
                title: t.title.clone(),
                magnet: build_magnet_with_trackers(&t.hash, &t.title),
            })
            .collect();

        let base_url = c_bg
            .settings
            .lock()
            .map(|s| s.engine.effective_base_url())
            .unwrap_or_else(|_| "http://127.0.0.1:8090".to_string());

        let (ext, content) = if as_m3u {
            ("m3u", export_playlist_m3u(&base_url, &items))
        } else {
            ("json", export_playlist_json(&pl, &items, Utc::now().timestamp()))
        };
        let dest = c_bg
            .storage
            .paths
            .exports_dir
            .join(format!("playlist_{}.{ext}", pl.id));
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match fs::write(&dest, content) {
            Ok(()) => {
                c_bg.logger
                    .info(format!("Exported playlist '{}' -> {}", pl.name, dest.display()));
                show_toast(
                    &c_bg.runtime,
                    &w_bg,
                    format!("Экспортировано: {}", dest.display()),
                );
            }
            Err(err) => {
                show_toast(&c_bg.runtime, &w_bg, format!("Ошибка экспорта: {err}"));
            }
        }
    });
}
