use chrono::Utc;
use std::collections::HashSet;
use std::fs;
use std::sync::Arc;
use torrserver_core::{
    build_magnet_with_trackers, export_playlist_json, export_playlist_m3u, DownloadStatus,
    EngineHealth, Playlist, PlaylistExportItem, TorrentStatus, PLAYLIST_ALL_ID, PLAYLIST_MINE_ID,
};
use torrserver_infra::merge_live_with_backup;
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

/// Toggles membership of `hash` in playlist `pid` from Details Overview pills.
/// Prevents accidental deletion if `pid` is the torrent's sole remaining playlist.
pub fn toggle_torrent_playlist_membership(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
    pid: String,
) {
    let h = hash.trim().to_ascii_lowercase();
    let p = pid.trim().to_string();
    if h.is_empty() || p.is_empty() || p == PLAYLIST_ALL_ID {
        return;
    }
    let (already_in, total_playlists_for_hash) = ctrl
        .playlists
        .links
        .lock()
        .map(|links| {
            let in_p = links.get(&p).map(|s| s.contains(&h)).unwrap_or(false);
            let total = links.values().filter(|s| s.contains(&h)).count();
            (in_p, total)
        })
        .unwrap_or((false, 0));

    if already_in && total_playlists_for_hash <= 1 {
        show_toast(
            &ctrl.runtime,
            &weak,
            "Это единственный плейлист раздачи. Для удаления нажмите «Удалить везде».",
        );
        return;
    }

    let db = ctrl.db.clone();
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak.clone();
    ctrl.runtime.spawn_blocking(move || {
        if already_in {
            let _ = db.remove_torrent_from_playlist(&p, &h);
            c_bg.playlists.reload_from_db(&db);
            show_toast(&c_bg.runtime, &w_bg, "Раздача убрана из плейлиста.");
        } else {
            let _ = db.assign_torrent_to_playlist(&p, &h);
            c_bg.playlists.reload_from_db(&db);
            show_toast(&c_bg.runtime, &w_bg, "Раздача добавлена в плейлист.");
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_bg.upgrade() {
                sync_playlists_ui(&c_bg, &win);
                re_render_torrents_from_cache(&c_bg, &win);
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
pub fn save_local_unpublished_torrent(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    hash: &str,
    title: &str,
    magnet: &str,
    tracker: &str,
    poster: Option<String>,
    size_bytes: u64,
    seeds: u32,
    peers: u32,
) {
    let merged = {
        let mut backup = ctrl
            .engine
            .backup
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        backup.record_added_full(hash, title, magnet, tracker, None, poster, size_bytes, seeds, peers);
        let _ = backup.persist(&ctrl.storage.paths.torrserver_dir, ctrl.storage.read_only);
        let cur = ctrl
            .engine
            .live_torrents
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        merge_live_with_backup(&cur, &backup.records)
    };
    if let Ok(mut live) = ctrl.engine.live_torrents.lock() {
        *live = merged;
    }
    assign_torrent_to_target_playlist(ctrl, weak, hash);
    ctrl.details.wake_poster_fetcher();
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

pub fn toggle_publish_selected_only_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
) {
    ctrl.mutate_settings(|s| {
        s.playlists.publish_selected_only = !s.playlists.publish_selected_only;
        if s.playlists.publish_selected_only && s.playlists.published_playlist_ids.is_empty() {
            s.playlists
                .published_playlist_ids
                .push(PLAYLIST_MINE_ID.to_string());
        }
    });
    if let Some(win) = weak.upgrade() {
        sync_playlists_ui(ctrl, &win);
    }
    sync_published_torrents_with_matrix(ctrl, weak, true);
}

pub fn toggle_playlist_published_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    pid: String,
) {
    let trimmed = pid.trim().to_string();
    if trimmed.is_empty() || trimmed == PLAYLIST_ALL_ID {
        return;
    }
    ctrl.mutate_settings(|s| {
        if let Some(pos) = s
            .playlists
            .published_playlist_ids
            .iter()
            .position(|id| id == &trimmed)
        {
            s.playlists.published_playlist_ids.remove(pos);
        } else {
            s.playlists.published_playlist_ids.push(trimmed);
        }
    });
    if let Some(win) = weak.upgrade() {
        sync_playlists_ui(ctrl, &win);
    }
    sync_published_torrents_with_matrix(ctrl, weak, true);
}

/// Synchronizes TorrServer MatriX (visible in Lampa / Smart TV) with the selected published playlists.
/// Never deletes records from local `TorrentsBackupStore` or SQLite — unpublished torrents stay intact locally.
pub fn sync_published_torrents_with_matrix(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    notify: bool,
) {
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak.clone();
    ctrl.runtime.spawn(async move {
        let (eng, pl_cfg) = c_bg
            .settings
            .lock()
            .map(|s| (s.engine.clone(), s.playlists.clone()))
            .unwrap_or_default();
        let client = c_bg.engine.build_client(&eng);
        if client.probe_echo().await.health != EngineHealth::Online {
            if notify {
                show_toast(
                    &c_bg.runtime,
                    &w_bg,
                    "Настройки публикации сохранены (TorrServer сейчас офлайн)",
                );
            }
            return;
        }

        let server_torrents = match client.list_torrents().await {
            Ok(list) => list,
            Err(err) => {
                c_bg.logger
                    .warn(format!("Published playlists sync failed to list MatriX: {err}"));
                if notify {
                    show_toast(&c_bg.runtime, &w_bg, format!("Ошибка синхронизации: {err}"));
                }
                return;
            }
        };

        let active_dl_hashes: HashSet<String> = c_bg
            .downloads
            .records
            .lock()
            .map(|list| {
                list.iter()
                    .filter(|r| {
                        matches!(
                            r.status,
                            DownloadStatus::Downloading | DownloadStatus::Queued
                        )
                    })
                    .map(|r| r.torrent_hash.trim().to_ascii_lowercase())
                    .collect()
            })
            .unwrap_or_default();

        let mut server_hashes: HashSet<String> = HashSet::new();
        let mut hidden_count = 0usize;

        for t in &server_torrents {
            let h = t.hash.trim().to_ascii_lowercase();
            if h.is_empty() {
                continue;
            }
            if !c_bg.playlists.is_hash_published(&h, &pl_cfg) {
                let busy = matches!(t.status, TorrentStatus::Active | TorrentStatus::Buffering)
                    || t.down_speed_bps > 0
                    || active_dl_hashes.contains(&h);
                if !busy && client.remove_torrent(&h).await.is_ok() {
                    hidden_count += 1;
                    continue;
                }
            }
            server_hashes.insert(h);
        }

        let mut missing_published: Vec<_> = c_bg
            .engine
            .backup
            .lock()
            .map(|b| {
                b.records
                    .values()
                    .filter(|rec| {
                        let h = rec.hash.trim().to_ascii_lowercase();
                        !h.is_empty()
                            && !server_hashes.contains(&h)
                            && c_bg.playlists.is_hash_published(&h, &pl_cfg)
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        missing_published.sort_by_key(|r| r.added_at);

        let mut added_count = 0usize;
        for chunk in missing_published.chunks(4) {
            let mut handles = Vec::with_capacity(chunk.len());
            for rec in chunk {
                let c = client.clone();
                let r = rec.clone();
                handles.push(tokio::spawn(async move {
                    c.add_magnet(&r.magnet, Some(&r.title), r.poster.as_deref())
                        .await
                        .is_ok()
                }));
            }
            for h in handles {
                if h.await.unwrap_or(false) {
                    added_count += 1;
                }
            }
        }

        if let Ok(fresh) = client.list_torrents().await {
            let merged = c_bg
                .engine
                .backup
                .lock()
                .map(|b| merge_live_with_backup(&fresh, &b.records))
                .unwrap_or(fresh);
            if let Ok(mut live) = c_bg.engine.live_torrents.lock() {
                *live = merged;
            }
        }
        let c_lan = Arc::clone(&c_bg);
        let _ = tokio::task::spawn_blocking(move || {
            crate::lan_bridge_app::sync_lan_bridge_state(&c_lan);
        })
        .await;

        c_bg.logger.info(format!(
            "TorrServer (Lampa) playlist sync: published +{added_count}, hidden {hidden_count} (selective={})",
            pl_cfg.publish_selected_only
        ));

        if notify {
            let msg = if added_count == 0 && hidden_count == 0 {
                "TorrServer (Lampa): список раздач актуален".to_string()
            } else {
                format!(
                    "TorrServer (Lampa): опубликовано +{added_count}, скрыто {hidden_count}"
                )
            };
            show_toast(&c_bg.runtime, &w_bg, msg);
        }

        let c_ui = Arc::clone(&c_bg);
        let w_ui = w_bg.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_ui.upgrade() {
                re_render_torrents_from_cache(&c_ui, &win);
            }
        });
    });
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
