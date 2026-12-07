use std::collections::BTreeMap;
use std::sync::Arc;
use torrserver_core::{
    detect_is_series, parse_quality_tags, EngineHealth, TorrentItem, TorrentStatus,
    PLAYLIST_ALL_ID, PLAYLIST_MINE_ID,
};
use torrserver_infra::{merge_live_with_backup, SavedTorrentRecord, TorrentsBackupStore};
use torrserver_platform::pick_json_file;
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::engine_bridge::{re_render_torrents_from_cache, trigger_swarm_scrape};
use crate::playlists_bridge::assign_torrents_batch_to_playlist;
use crate::stage8_helpers::show_toast;
use crate::torrent_actions::{push_recent_logs, set_torrents_note};
use crate::viewmodel::AppController;

pub fn backup_records_as_torrents(
    records: &BTreeMap<String, SavedTorrentRecord>,
) -> Vec<TorrentItem> {
    let mut items: Vec<TorrentItem> = records
        .values()
        .map(|rec| TorrentItem {
            hash: rec.hash.clone(),
            title: if rec.title.is_empty() {
                rec.hash.clone()
            } else {
                rec.title.clone()
            },
            tracker: if rec.tracker.is_empty() {
                "Библиотека".to_string()
            } else {
                rec.tracker.clone()
            },
            is_series: detect_is_series(&rec.title, 0),
            size_bytes: rec.size_bytes,
            down_speed_bps: 0,
            up_speed_bps: 0,
            seeds: rec.seeds,
            peers: rec.peers,
            cache_bytes: 0,
            preload_pct: 0,
            status: TorrentStatus::Paused,
            added_at: rec.added_at,
            tags: parse_quality_tags(&rec.title),
        })
        .collect();
    items.sort_by(|a, b| b.added_at.cmp(&a.added_at));
    items
}

pub fn export_torrents_json_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let store = ctrl_cl
            .engine
            .backup
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        match store.export_to_json(&ctrl_cl.storage.paths.exports_dir) {
            Ok(path) => {
                ctrl_cl
                    .logger
                    .info(format!("Exported torrents JSON: {}", path.display()));
                set_torrents_note(&weak, format!("Экспортировано: {}", path.display()));
                show_toast(&ctrl_cl.runtime, &weak, "Экспорт раздач JSON сохранён");
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("JSON export failed: {err}"));
                set_torrents_note(&weak, format!("Ошибка экспорта: {err}"));
            }
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub fn import_torrents_json_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let Some(path) = pick_json_file() else {
            return;
        };
        let records = match TorrentsBackupStore::parse_import_json(&path) {
            Ok(list) => list,
            Err(err) => {
                ctrl_cl.logger.warn(format!("JSON import parse failed: {err}"));
                set_torrents_note(&weak, format!("Ошибка импорта: {err}"));
                push_recent_logs(&ctrl_cl, &weak);
                return;
            }
        };
        let total = records.len();
        let imported_hashes: Vec<String> = records.iter().map(|r| r.hash.clone()).collect();

        // Import into currently active playlist when viewing a specific playlist, else target playlist.
        let active_pid = ctrl_cl.playlists.active_id();
        let target_pid = if !active_pid.is_empty() && active_pid != PLAYLIST_ALL_ID {
            active_pid
        } else {
            ctrl_cl
                .settings
                .lock()
                .map(|s| s.playlists.target_add_playlist_id.clone())
                .unwrap_or_else(|_| PLAYLIST_MINE_ID.to_string())
        };

        // 1. Immediately persist all imported records into local backup so NOTHING ever vanishes.
        let merged_snapshot = {
            let mut backup = ctrl_cl
                .engine
                .backup
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            for rec in &records {
                backup.record_offline_import(rec.clone());
            }
            let _ = backup.persist(
                &ctrl_cl.storage.paths.torrserver_dir,
                ctrl_cl.storage.read_only,
            );
            let current_live = ctrl_cl
                .engine
                .live_torrents
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            merge_live_with_backup(&current_live, &backup.records)
        };
        if let Ok(mut live) = ctrl_cl.engine.live_torrents.lock() {
            *live = merged_snapshot;
        }

        let pl_cfg = ctrl_cl
            .settings
            .lock()
            .map(|s| s.playlists.clone())
            .unwrap_or_default();
        let publish_target = ctrl_cl.playlists.is_playlist_published(&target_pid, &pl_cfg);

        // 2. Single batched SQLite playlist assignment + instant UI update.
        assign_torrents_batch_to_playlist(&ctrl_cl, &weak, target_pid, imported_hashes);
        if publish_target {
            set_torrents_note(
                &weak,
                format!("Импортировано {total} раздач. Синхронизация с TorrServer и сидами..."),
            );
            show_toast(
                &ctrl_cl.runtime,
                &weak,
                format!("Импортировано {total} раздач"),
            );
        } else {
            set_torrents_note(
                &weak,
                format!(
                    "Импортировано {total} раздач локально (плейлист скрыт от TorrServer / Lampa)."
                ),
            );
            show_toast(
                &ctrl_cl.runtime,
                &weak,
                format!("Импортировано локально: {total} (скрыто от Lampa)"),
            );
        }

        // 3. Scrape live seeders/peers and fetch missing posters in background right away.
        trigger_swarm_scrape(&ctrl_cl, weak.clone());
        ctrl_cl.details.wake_poster_fetcher();

        if !publish_target {
            ctrl_cl.logger.info(format!(
                "Imported {total} torrent(s) into local-only playlist (not published to MatriX/Lampa)"
            ));
            push_recent_logs(&ctrl_cl, &weak);
            return;
        }

        let mut sorted_records = records;
        sorted_records.sort_by_key(|r| r.added_at);

        // 4. Gently register imported torrents in MatriX in small chunks without ever dropping records.
        let ctrl_async = Arc::clone(&ctrl_cl);
        let weak_async = weak.clone();
        ctrl_cl.runtime.spawn(async move {
            let c_lan = Arc::clone(&ctrl_async);
            let _ = tokio::task::spawn_blocking(move || {
                crate::lan_bridge_app::sync_lan_bridge_state(&c_lan);
            })
            .await;
            let eng = ctrl_async
                .settings
                .lock()
                .map(|s| s.engine.clone())
                .unwrap_or_default();
            let client = ctrl_async.engine.build_client(&eng);
            let server_online = client.probe_echo().await.health == EngineHealth::Online;
            if !server_online {
                ctrl_async.logger.info(format!(
                    "Imported {total} torrent(s) into local library (MatriX offline; will sync on Play)"
                ));
                push_recent_logs(&ctrl_async, &weak_async);
                return;
            }

            let mut added_online = 0usize;
            for chunk in sorted_records.chunks(4) {
                let mut handles = Vec::with_capacity(chunk.len());
                for rec in chunk {
                    let c = client.clone();
                    let r = rec.clone();
                    handles.push(tokio::spawn(async move {
                        let http_poster = r
                            .poster
                            .as_deref()
                            .filter(|p| p.starts_with("http://") || p.starts_with("https://"));
                        c.add_magnet(&r.magnet, Some(&r.title), http_poster)
                            .await
                            .is_ok()
                    }));
                }
                for h in handles {
                    if h.await.unwrap_or(false) {
                        added_online += 1;
                    }
                }
            }

            if let Ok(fresh) = client.list_torrents().await {
                let merged = ctrl_async
                    .engine
                    .backup
                    .lock()
                    .map(|b| merge_live_with_backup(&fresh, &b.records))
                    .unwrap_or(fresh);
                if let Ok(mut live) = ctrl_async.engine.live_torrents.lock() {
                    *live = merged;
                }
            }

            let msg = format!(
                "Импорт завершён: {total} раздач сохранено (в MatriX: {added_online}/{total})."
            );
            ctrl_async.logger.info(msg.clone());
            set_torrents_note(&weak_async, msg);

            let ctrl_ui = Arc::clone(&ctrl_async);
            let weak_ui = weak_async.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = weak_ui.upgrade() {
                    re_render_torrents_from_cache(&ctrl_ui, &win);
                }
            });
            push_recent_logs(&ctrl_async, &weak_async);
        });
    });
}
