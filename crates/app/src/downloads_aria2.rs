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
use crate::downloads_worker::{pump_download_queue, update_record_and_ui};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn spawn_aria2_download(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    mut rec: OfflineDownloadRecord,
) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let dl_cfg = c.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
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
                if dl_cfg.aria2_fallback_matrix {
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
                            update_record_and_ui(&c, &weak, &rec, true);
                            show_toast(
                                &c.runtime,
                                &weak,
                                format!("✓ Скачано (aria2c): {}", rec.file_name),
                            );
                            break;
                        }
                        "error" | "removed" => {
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
