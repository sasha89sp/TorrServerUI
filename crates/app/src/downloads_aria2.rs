use chrono::Utc;
use std::path::PathBuf;
use std::sync::Arc;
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
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

static FALLBACK_ATTEMPTED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn fallback_set() -> &'static Mutex<HashSet<String>> {
    FALLBACK_ATTEMPTED.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Returns `true` the first time a download record requests cross-backend fallback,
/// preventing infinite ping-pong loops between `aria2c` and `MatriX`.
pub fn mark_fallback_once(rec_id: &str) -> bool {
    fallback_set()
        .lock()
        .map(|mut set| set.insert(rec_id.to_string()))
        .unwrap_or(false)
}

/// Resets cross-backend fallback tracking when a download is manually resumed, cancelled, or completed.
pub fn clear_fallback_mark(rec_id: &str) {
    if let Ok(mut set) = fallback_set().lock() {
        set.remove(rec_id);
    }
}

/// Claims up to `slots` queued Aria2/Hybrid downloads atomically under lock,
/// transitioning claimed records to `Downloading` (`Aria2`) so concurrent pumps never double-spawn.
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
    // Pass 1: explicit Aria2 queued items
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
    // Pass 2: Hybrid queued items (simultaneously fills aria2c slots while MatriX takes another item)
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
        let cached_torrent = c
            .storage
            .paths
            .torrents_dir
            .join(format!("{}.torrent", rec.torrent_hash));
        let cached_opt = if cached_torrent.is_file() {
            Some(cached_torrent.as_path())
        } else {
            None
        };
        let magnet = build_magnet_with_trackers(&rec.torrent_hash, &rec.torrent_title);

        let gid = match c
            .downloads
            .aria2
            .add_download(&dl_cfg, &target_dir, cached_opt, &magnet, Some(rec.file_id))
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

        loop {
            tokio::time::sleep(Duration::from_millis(800)).await;
            let still_present = c
                .downloads
                .records
                .lock()
                .map(|l| l.iter().any(|r| r.id == rec.id))
                .unwrap_or(false);
            if !still_present {
                break;
            }
            match c.downloads.aria2.tell_status(&gid).await {
                Ok(st) => {
                    if !st.primary_file_path.is_empty() {
                        rec.save_path = st.primary_file_path.clone();
                    }
                    rec.size_bytes = st.total_length.max(rec.size_bytes);
                    rec.downloaded_bytes = st.completed_length;
                    rec.speed_bps = st.download_speed;
                    match st.status.as_str() {
                        "complete" => {
                            rec.status = DownloadStatus::Completed;
                            rec.speed_bps = 0;
                            rec.updated_at = Utc::now().timestamp();
                            clear_fallback_mark(&rec.id);
                            update_record_and_ui(&c, &weak, &rec, true);
                            show_toast(
                                &c.runtime,
                                &weak,
                                format!("✓ Скачано (aria2c): {}", rec.file_name),
                            );
                            break;
                        }
                        "error" => {
                            rec.speed_bps = 0;
                            if allow_matrix_fallback && mark_fallback_once(&rec.id) {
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
                            rec.status = DownloadStatus::Error;
                            rec.speed_bps = 0;
                            rec.error_message = st.error_message;
                            update_record_and_ui(&c, &weak, &rec, true);
                            break;
                        }
                        "paused" => {
                            rec.speed_bps = 0;
                            update_record_and_ui(&c, &weak, &rec, false);
                        }
                        _ => update_record_and_ui(&c, &weak, &rec, false),
                    }
                }
                Err(_) => break,
            }
        }
        pump_download_queue(&c, weak.clone());
        refresh_storage_usage_async(&c, weak);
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
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                sync_downloads_ui(&c, &win);
            }
        });
    });
}

/// Periodic 5-second maintenance loop:
/// - Shuts down On-Demand `aria2c` after 45 seconds of idle time.
/// - Refreshes free disk space and mini-console status pill.
pub fn start_downloads_maintenance_loop(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    refresh_storage_usage_async(ctrl, weak.clone());
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let mut tick_count: u64 = 0;
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            tick_count = tick_count.wrapping_add(1);
            let has_active = c.downloads.has_active_downloads();
            c.downloads.aria2.maybe_shutdown_if_idle(has_active).await;
            if tick_count % 6 == 0 || has_active {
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
