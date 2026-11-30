use std::collections::BTreeMap;
use std::sync::Arc;
use torrserver_core::{detect_is_series, parse_quality_tags, EngineHealth, TorrentItem, TorrentStatus};
use torrserver_infra::{SavedTorrentRecord, TorrentsBackupStore};
use torrserver_platform::pick_json_file;
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::engine_bridge::re_render_torrents_from_cache;
use crate::playlists_bridge::assign_torrent_to_target_playlist;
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
                "Локальный бэкап".to_string()
            } else {
                rec.tracker.clone()
            },
            is_series: detect_is_series(&rec.title, 0),
            size_bytes: rec.size_bytes,
            down_speed_bps: 0,
            up_speed_bps: 0,
            seeds: 0,
            peers: 0,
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
        set_torrents_note(&weak, format!("Импорт {total} раздач..."));

        let ctrl_async = Arc::clone(&ctrl_cl);
        let weak_async = weak.clone();
        ctrl_cl.runtime.spawn(async move {
            let eng = ctrl_async
                .settings
                .lock()
                .map(|s| s.engine.clone())
                .unwrap_or_default();
            let client = ctrl_async.engine.build_client(&eng);
            let server_online = client.probe_echo().await.health == EngineHealth::Online;

            let mut added_online = 0usize;
            let mut saved_offline = 0usize;

            for rec in records {
                let hash = rec.hash.clone();
                if server_online
                    && client
                        .add_magnet(&rec.magnet, Some(&rec.title), rec.poster.as_deref())
                        .await
                        .is_ok()
                {
                    added_online += 1;
                    if let Ok(mut backup) = ctrl_async.engine.backup.lock() {
                        backup.record_added_full(
                            &rec.hash,
                            &rec.title,
                            &rec.magnet,
                            &rec.tracker,
                            rec.torrent_file,
                            rec.poster,
                            rec.size_bytes,
                        );
                    }
                } else {
                    saved_offline += 1;
                    if let Ok(mut backup) = ctrl_async.engine.backup.lock() {
                        backup.record_offline_import(rec);
                    }
                }
                assign_torrent_to_target_playlist(&ctrl_async, &weak_async, &hash);
            }

            let offline_snapshot = {
                let backup = ctrl_async
                    .engine
                    .backup
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let _ = backup.persist(
                    &ctrl_async.storage.paths.torrserver_dir,
                    ctrl_async.storage.read_only,
                );
                backup_records_as_torrents(&backup.records)
            };

            if server_online {
                if let Ok(fresh) = client.list_torrents().await {
                    if let Ok(mut live) = ctrl_async.engine.live_torrents.lock() {
                        *live = fresh;
                    }
                }
            } else if let Ok(mut live) = ctrl_async.engine.live_torrents.lock() {
                *live = offline_snapshot;
            }

            let msg = if server_online && saved_offline == 0 {
                format!("Импортировано {added_online}/{total} раздач в TorrServer.")
            } else if !server_online {
                format!(
                    "Импортировано {total} раздач в локальный бэкап (автозагрузка при запуске MatriX)."
                )
            } else {
                format!(
                    "Импортировано в TorrServer: {added_online}/{total}, в локальный бэкап: {saved_offline}."
                )
            };

            ctrl_async.logger.info(msg.clone());
            set_torrents_note(&weak_async, msg.clone());
            show_toast(&ctrl_async.runtime, &weak_async, msg);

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
