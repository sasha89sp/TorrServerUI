use chrono::Utc;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use torrserver_core::{
    build_magnet_with_trackers, DownloadBackendKind, DownloadStatus, OfflineDownloadRecord,
};
use torrserver_infra::compute_storage_usage;
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::downloads_bridge::sync_downloads_ui;
use crate::downloads_worker::pump_download_queue;
use crate::engine_bridge::re_render_torrents_from_cache;
use crate::lan_bridge_app::{locate_cached_torrent_file, sync_lan_bridge_state};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

static FALLBACK_ATTEMPTED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn fallback_set() -> &'static Mutex<HashSet<String>> {
    FALLBACK_ATTEMPTED.get_or_init(|| Mutex::new(HashSet::new()))
}

pub fn mark_fallback_once(rec_id: &str) -> bool {
    fallback_set()
        .lock()
        .map(|mut set| set.insert(rec_id.to_string()))
        .unwrap_or(false)
}

pub fn clear_fallback_mark(rec_id: &str) {
    if let Ok(mut set) = fallback_set().lock() {
        set.remove(rec_id);
    }
}

pub fn claim_aria2_targets(
    ctrl: &Arc<AppController>,
    aria2_available: bool,
    aria2_parallel: u8,
) -> Vec<OfflineDownloadRecord> {
    let mut list = ctrl
        .downloads
        .records
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if !aria2_available {
        for rec in list.iter_mut() {
            if rec.backend == DownloadBackendKind::Hybrid && rec.status == DownloadStatus::Queued {
                rec.backend = DownloadBackendKind::Matrix;
            }
        }
        return Vec::new();
    }
    let active = list
        .iter()
        .filter(|r| {
            r.backend == DownloadBackendKind::Aria2 && r.status == DownloadStatus::Downloading
        })
        .count();
    let mut slots = (aria2_parallel.clamp(1, 3) as usize).saturating_sub(active);
    let mut claimed = Vec::new();
    for rec in list.iter_mut() {
        if slots == 0 {
            break;
        }
        if rec.backend == DownloadBackendKind::Aria2 && rec.status == DownloadStatus::Queued {
            rec.status = DownloadStatus::Downloading;
            rec.error_message.clear();
            claimed.push(rec.clone());
            slots -= 1;
        }
    }
    for rec in list.iter_mut() {
        if slots == 0 {
            break;
        }
        if rec.backend == DownloadBackendKind::Hybrid && rec.status == DownloadStatus::Queued {
            rec.backend = DownloadBackendKind::Aria2;
            rec.status = DownloadStatus::Downloading;
            rec.error_message.clear();
            claimed.push(rec.clone());
            slots -= 1;
        }
    }
    claimed
}

pub fn spawn_aria2_download(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    mut rec: OfflineDownloadRecord,
) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let dl_cfg = c.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
        let allow_matrix_fallback =
            dl_cfg.aria2_fallback_matrix || dl_cfg.backend == DownloadBackendKind::Hybrid;
        rec.backend = DownloadBackendKind::Aria2;
        rec.status = DownloadStatus::Downloading;
        update_record_and_ui(&c, &weak, &rec, true);

        let target_dir = PathBuf::from(&rec.save_path)
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| c.storage.paths.downloads_dir.clone());
        let cached_opt = locate_cached_torrent_file(&c, &rec);
        let magnet = build_magnet_with_trackers(&rec.torrent_hash, &rec.torrent_title);

        let gid = match c
            .downloads
            .aria2
            .add_download(
                &dl_cfg,
                &target_dir,
                cached_opt.as_deref(),
                &magnet,
                Some(rec.file_id),
            )
            .await
        {
            Ok(g) => g,
            Err(err) => {
                if allow_matrix_fallback && mark_fallback_once(&rec.id) {
                    rec.backend = DownloadBackendKind::Matrix;
                    rec.status = DownloadStatus::Queued;
                    rec.error_message.clear();
                    update_record_and_ui(&c, &weak, &rec, true);
                    show_toast(&c.runtime, &weak, format!("aria2c сбой ({err}) — переход на MatriX"));
                    pump_download_queue(&c, weak);
                } else {
                    rec.status = DownloadStatus::Error;
                    rec.error_message = err;
                    update_record_and_ui(&c, &weak, &rec, true);
                    pump_download_queue(&c, weak);
                }
                return;
            }
        };

        if let Ok(mut gids) = c.downloads.aria2_gids.lock() {
            gids.insert(rec.id.clone(), gid.clone());
        }

        poll_aria2_task_loop(c, weak, rec, gid, allow_matrix_fallback, false).await;
    });
}

/// Polls an active `aria2c` task through download -> seeding (ratio target) -> completion,
/// tracking exact byte deltas into lifetime SQLite counters and syncing Smart LAN Bridge.
pub async fn poll_aria2_task_loop(
    c: Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    mut rec: OfflineDownloadRecord,
    gid: String,
    allow_matrix_fallback: bool,
    started_as_seeding: bool,
) {
    let base_uploaded = rec.uploaded_bytes;
    let mut prev_session_dl: u64 = if started_as_seeding {
        rec.downloaded_bytes
    } else {
        0
    };
    let mut prev_session_ul: u64 = 0;
    let mut announced_done = started_as_seeding;
    let mut ticks: u32 = 0;

    loop {
        let interval_ms = if rec.status == DownloadStatus::Seeding {
            1500
        } else {
            800
        };
        tokio::time::sleep(Duration::from_millis(interval_ms)).await;
        ticks = ticks.wrapping_add(1);

        let still_active = c
            .downloads
            .records
            .lock()
            .map(|l| {
                l.iter()
                    .find(|r| r.id == rec.id)
                    .map(|r| {
                        !(rec.status == DownloadStatus::Seeding
                            && r.status == DownloadStatus::Completed)
                    })
                    .unwrap_or(false)
            })
            .unwrap_or(false);
        if !still_active {
            break;
        }

        match c.downloads.aria2.tell_status(&gid).await {
            Ok(st) => {
                if !st.primary_file_path.is_empty() {
                    rec.save_path = st.primary_file_path.clone();
                }
                let dl_delta = if started_as_seeding {
                    0
                } else {
                    st.completed_length.saturating_sub(prev_session_dl)
                };
                let ul_delta = st.upload_length.saturating_sub(prev_session_ul);
                if !started_as_seeding && st.completed_length > prev_session_dl {
                    prev_session_dl = st.completed_length;
                }
                if st.upload_length > prev_session_ul {
                    prev_session_ul = st.upload_length;
                }
                if dl_delta > 0 || ul_delta > 0 {
                    let (tot_dl, tot_ul) = c.downloads.add_aria2_traffic_delta(dl_delta, ul_delta);
                    if ticks % 8 == 0 {
                        persist_traffic_totals(&c, tot_dl, tot_ul);
                    }
                }

                rec.size_bytes = st.total_length.max(rec.size_bytes);
                if !started_as_seeding {
                    rec.downloaded_bytes = st.completed_length.max(rec.downloaded_bytes);
                }
                rec.uploaded_bytes = base_uploaded.saturating_add(st.upload_length);
                rec.speed_bps = if st.is_seeding { 0 } else { st.download_speed };
                rec.upload_speed_bps = st.upload_speed;

                if st.status == "active" && st.is_seeding {
                    let first_transition = !announced_done;
                    rec.status = DownloadStatus::Seeding;
                    rec.speed_bps = 0;
                    if first_transition {
                        announced_done = true;
                        rec.downloaded_bytes = rec.size_bytes.max(rec.downloaded_bytes);
                        rec.updated_at = Utc::now().timestamp();
                        clear_fallback_mark(&rec.id);
                        let (tot_dl, tot_ul) = c.downloads.aria2_traffic_totals();
                        persist_traffic_totals(&c, tot_dl, tot_ul);
                        update_record_and_ui(&c, &weak, &rec, true);
                        sync_lan_bridge_async(&c);
                        show_toast(
                            &c.runtime,
                            &weak,
                            format!("✓ Скачано (aria2c): {} — идёт раздача", rec.file_name),
                        );
                        pump_download_queue(&c, weak.clone());
                        refresh_storage_usage_async(&c, weak.clone());
                    } else {
                        update_record_and_ui(&c, &weak, &rec, ticks % 12 == 0);
                    }
                    continue;
                }

                match st.status.as_str() {
                    "complete" => {
                        rec.status = DownloadStatus::Completed;
                        rec.speed_bps = 0;
                        rec.upload_speed_bps = 0;
                        rec.updated_at = Utc::now().timestamp();
                        clear_fallback_mark(&rec.id);
                        let (tot_dl, tot_ul) = c.downloads.aria2_traffic_totals();
                        persist_traffic_totals(&c, tot_dl, tot_ul);
                        update_record_and_ui(&c, &weak, &rec, true);
                        sync_lan_bridge_async(&c);
                        if !announced_done {
                            show_toast(
                                &c.runtime,
                                &weak,
                                format!("✓ Скачано (aria2c): {}", rec.file_name),
                            );
                        } else {
                            show_toast(
                                &c.runtime,
                                &weak,
                                format!("✓ Раздача завершена: {}", rec.file_name),
                            );
                        }
                        break;
                    }
                    "error" => {
                        rec.speed_bps = 0;
                        rec.upload_speed_bps = 0;
                        if announced_done {
                            rec.status = DownloadStatus::Completed;
                            update_record_and_ui(&c, &weak, &rec, true);
                        } else if allow_matrix_fallback && mark_fallback_once(&rec.id) {
                            rec.backend = DownloadBackendKind::Matrix;
                            rec.status = DownloadStatus::Queued;
                            rec.error_message.clear();
                            update_record_and_ui(&c, &weak, &rec, true);
                            show_toast(
                                &c.runtime,
                                &weak,
                                "aria2c вернул ошибку — переключаем задачу на MatriX",
                            );
                        } else {
                            rec.status = DownloadStatus::Error;
                            rec.error_message = st.error_message;
                            update_record_and_ui(&c, &weak, &rec, true);
                        }
                        break;
                    }
                    "removed" => {
                        rec.speed_bps = 0;
                        rec.upload_speed_bps = 0;
                        if announced_done {
                            rec.status = DownloadStatus::Completed;
                        } else {
                            rec.status = DownloadStatus::Error;
                            rec.error_message = st.error_message;
                        }
                        update_record_and_ui(&c, &weak, &rec, true);
                        break;
                    }
                    "paused" => {
                        rec.speed_bps = 0;
                        rec.upload_speed_bps = 0;
                        update_record_and_ui(&c, &weak, &rec, false);
                    }
                    _ => update_record_and_ui(&c, &weak, &rec, false),
                }
            }
            Err(_) => {
                if announced_done {
                    rec.status = DownloadStatus::Completed;
                    rec.upload_speed_bps = 0;
                    update_record_and_ui(&c, &weak, &rec, true);
                }
                break;
            }
        }
    }

    if let Ok(mut gids) = c.downloads.aria2_gids.lock() {
        gids.remove(&rec.id);
    }
    let (tot_dl, tot_ul) = c.downloads.aria2_traffic_totals();
    persist_traffic_totals(&c, tot_dl, tot_ul);
    pump_download_queue(&c, weak.clone());
    refresh_storage_usage_async(&c, weak);
}

fn persist_traffic_totals(ctrl: &Arc<AppController>, tot_dl: u64, tot_ul: u64) {
    let db = ctrl.db.clone();
    ctrl.runtime.spawn_blocking(move || {
        db.save_aria2_traffic_totals(tot_dl, tot_ul);
    });
}

fn sync_lan_bridge_async(ctrl: &Arc<AppController>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        sync_lan_bridge_state(&c);
    });
}

pub fn refresh_storage_usage_async(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let dl_cfg = c.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
        let dl_dir = c
            .downloads
            .effective_downloads_dir(&dl_cfg, &c.storage.paths.downloads_dir);
        let records = c.downloads.records.lock().map(|g| g.clone()).unwrap_or_default();
        let usage = compute_storage_usage(&c.storage.paths, &dl_dir, &records);
        if let Ok(mut g) = c.downloads.storage_usage.lock() {
            *g = usage;
        }
        sync_lan_bridge_state(&c);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                sync_downloads_ui(&c, &win);
            }
        });
    });
}

/// Periodic 5-second maintenance loop:
/// - Shuts down On-Demand `aria2c` after 45s idle (kept alive while downloading or seeding).
/// - Refreshes free disk space, LAN bridge offline snapshot, and mini-console status pill.
pub fn start_downloads_maintenance_loop(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    refresh_storage_usage_async(ctrl, weak.clone());
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let mut tick_count: u64 = 0;
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            tick_count = tick_count.wrapping_add(1);
            let has_aria2_work = c.downloads.has_active_aria2_tasks();
            let has_dl = c.downloads.has_active_downloads();
            c.downloads.aria2.maybe_shutdown_if_idle(has_aria2_work).await;
            if tick_count % 6 == 0 || has_dl {
                refresh_storage_usage_async(&c, weak.clone());
            } else {
                let c_ui = Arc::clone(&c);
                let w_ui = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_ui.upgrade() {
                        sync_downloads_ui(&c_ui, &win);
                    }
                });
            }
        }
    });
}

pub fn update_record_and_ui(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    rec: &OfflineDownloadRecord,
    persist_db: bool,
) {
    if let Ok(mut list) = ctrl.downloads.records.lock() {
        if let Some(item) = list.iter_mut().find(|r| r.id == rec.id) {
            *item = rec.clone();
        }
    }
    if persist_db {
        let db = ctrl.db.clone();
        let snap = rec.clone();
        ctrl.runtime.spawn_blocking(move || {
            let _ = db.upsert_offline_download(&snap);
        });
    }
    let c_ui = Arc::clone(ctrl);
    let w_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_ui.upgrade() {
            sync_downloads_ui(&c_ui, &win);
            if persist_db {
                re_render_torrents_from_cache(&c_ui, &win);
            }
        }
    });
}
