use chrono::Utc;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use torrserver_core::{
    DownloadBackendKind, DownloadSettings, DownloadStatus, OfflineDownloadRecord, SeedingMode,
};
use torrserver_platform::{is_unmetered_wifi_network, PlatformCapabilities};
use torrserver_rqbit::{RqbitConfig, RqbitStartRequest};
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::downloads_aria2::{clear_fallback_mark, update_record_and_ui};
use crate::downloads_aria2_helpers::resolve_aria2_magnet;
use crate::downloads_state::record_path_exists;
use crate::downloads_worker::pump_download_queue;
use crate::lan_bridge_app::sync_lan_bridge_state;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub use crate::downloads_rqbit_seeding::{
    seed_all_saved_music_tracks, spawn_music_track_seeding, stop_all_seeding_now,
    stop_music_track_seeding_sync_spawn, sweep_deleted_seeding_files, toggle_music_track_seeding,
};

pub fn build_rqbit_config(ctrl: &AppController, dl_cfg: &DownloadSettings) -> RqbitConfig {
    let default_output_dir = ctrl
        .downloads
        .effective_downloads_dir(dl_cfg, &ctrl.storage.paths.downloads_dir);
    RqbitConfig {
        default_output_dir,
        state_dir: ctrl.storage.paths.rqbit_state_dir.clone(),
        torrents_meta_dir: ctrl.storage.paths.torrents_meta_dir.clone(),
        bt_port: dl_cfg.rqbit_bt_port,
        upnp_enabled: dl_cfg.rqbit_upnp_enabled,
        dht_pex_enabled: dl_cfg.rqbit_dht_pex_enabled,
        download_limit_mbps: torrserver_infra::effective_download_limit_mbps(dl_cfg),
        upload_limit_mbps: dl_cfg.aria2_upload_limit_mbps,
    }
}

/// Checks global seeding switch + stop policy + Android unmetered Wi-Fi guard.
pub fn can_seed_automatically(dl_cfg: &DownloadSettings) -> bool {
    if !dl_cfg.seeding_enabled || dl_cfg.aria2_seeding_mode == SeedingMode::Off {
        return false;
    }
    if PlatformCapabilities::current().is_android
        && dl_cfg.seeding_wifi_only
        && !is_unmetered_wifi_network()
    {
        return false;
    }
    true
}

pub(crate) fn should_stop_seeding(
    dl_cfg: &DownloadSettings,
    ratio: f64,
    started_at: Instant,
) -> bool {
    if !dl_cfg.seeding_enabled {
        return true;
    }
    if PlatformCapabilities::current().is_android
        && dl_cfg.seeding_wifi_only
        && !is_unmetered_wifi_network()
    {
        return true;
    }
    match dl_cfg.aria2_seeding_mode {
        SeedingMode::Off => true,
        SeedingMode::Ratio1 => ratio >= 1.0,
        SeedingMode::Ratio2 => ratio >= 2.0,
        SeedingMode::TimedHours => {
            let secs = u64::from(dl_cfg.seeding_time_limit_mins.max(5)) * 60;
            started_at.elapsed() >= Duration::from_secs(secs)
        }
        SeedingMode::UntilExit => false,
    }
}

pub fn claim_rqbit_targets(
    ctrl: &Arc<AppController>,
    parallel: u8,
) -> Vec<OfflineDownloadRecord> {
    if !ctrl.downloads.rqbit.is_available() {
        return Vec::new();
    }
    let mut list = ctrl
        .downloads
        .records
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let active = list
        .iter()
        .filter(|r| {
            matches!(r.backend, DownloadBackendKind::Rqbit | DownloadBackendKind::Hybrid)
                && r.status == DownloadStatus::Downloading
        })
        .count();
    let mut slots = (parallel.clamp(1, 3) as usize).saturating_sub(active);
    let mut claimed = Vec::new();
    for target_kind in [DownloadBackendKind::Rqbit, DownloadBackendKind::Hybrid] {
        while slots > 0 {
            let best_idx = list
                .iter()
                .enumerate()
                .filter(|(_, r)| r.backend == target_kind && r.status == DownloadStatus::Queued)
                .max_by_key(|(_, r)| (r.priority_order, r.updated_at))
                .map(|(i, _)| i);
            let Some(idx) = best_idx else { break };
            list[idx].status = DownloadStatus::Downloading;
            list[idx].error_message.clear();
            claimed.push(list[idx].clone());
            slots -= 1;
        }
    }
    claimed
}

pub fn spawn_rqbit_download(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    mut rec: OfflineDownloadRecord,
) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let dl_cfg = c.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
        let rq_cfg = build_rqbit_config(&c, &dl_cfg);
        let output_dir = if rec.file_id == 0 {
            PathBuf::from(&rec.save_path)
        } else {
            PathBuf::from(&rec.save_path)
                .parent()
                .map(PathBuf::from)
                .unwrap_or_else(|| rq_cfg.default_output_dir.clone())
        };
        let magnet = resolve_aria2_magnet(&c, &rec.torrent_hash, &rec.torrent_title);

        let req = RqbitStartRequest {
            hash: rec.torrent_hash.clone(),
            magnet,
            output_dir: output_dir.clone(),
            target_file_name: if rec.file_id == 0 {
                String::new()
            } else {
                rec.file_name.clone()
            },
            target_file_id: rec.file_id,
            target_file_size: rec.size_bytes,
            seeding_only: false,
            extra_trackers: Vec::new(),
        };

        let started = match c.downloads.rqbit.start_or_attach(&rq_cfg, req).await {
            Ok(s) => s,
            Err(err) => {
                handle_rqbit_start_error(&c, &weak, &mut rec, &dl_cfg, err);
                return;
            }
        };

        if let Some(ref disk_path) = started.resolved_disk_path {
            rec.save_path = disk_path.display().to_string();
        }
        if started.selected_file_len > 0 {
            rec.size_bytes = started.selected_file_len;
        }
        if let Ok(mut map) = c.downloads.rqbit_tasks.lock() {
            map.insert(rec.id.clone(), (started.torrent_id, started.selected_file_index));
        }
        rec.backend = DownloadBackendKind::Rqbit;
        rec.status = DownloadStatus::Downloading;
        update_record_and_ui(&c, &weak, &rec, true);

        poll_rqbit_record_loop(
            c,
            weak,
            rec,
            started.torrent_id,
            started.selected_file_index,
            false,
        )
        .await;
    });
}

fn handle_rqbit_start_error(
    c: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    rec: &mut OfflineDownloadRecord,
    dl_cfg: &DownloadSettings,
    err: String,
) {
    if !crate::downloads_aria2_helpers::handle_rqbit_failure_fallback(
        c,
        weak,
        rec,
        dl_cfg,
        err.clone(),
    ) {
        rec.status = DownloadStatus::Error;
        rec.error_message = err.clone();
        update_record_and_ui(c, weak, rec, true);
        c.logger.warn(format!("librqbit download failed: {err}"));
        show_toast(&c.runtime, weak, format!("Ошибка librqbit: {err}"));
    }
}

pub fn spawn_rqbit_seeding_item(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    mut rec: OfflineDownloadRecord,
    announce: bool,
) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        if !record_path_exists(&rec) {
            rec.status = DownloadStatus::Completed;
            rec.upload_speed_bps = 0;
            update_record_and_ui(&c, &weak, &rec, true);
            if announce {
                show_toast(&c.runtime, &weak, "Файл не найден на диске для раздачи.");
            }
            return;
        }
        let dl_cfg = c.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
        if PlatformCapabilities::current().is_android
            && dl_cfg.seeding_wifi_only
            && !is_unmetered_wifi_network()
        {
            if announce {
                show_toast(
                    &c.runtime,
                    &weak,
                    "Раздача ограничена Wi-Fi. Подключитесь к Wi-Fi или снимите ограничение.",
                );
            }
            return;
        }
        let rq_cfg = build_rqbit_config(&c, &dl_cfg);
        let output_dir = if rec.file_id == 0 && Path::new(&rec.save_path).is_dir() {
            PathBuf::from(&rec.save_path)
        } else {
            resolve_torrent_root_dir(&rec.save_path, &rec.file_name, &rq_cfg.default_output_dir)
        };
        let magnet = resolve_aria2_magnet(&c, &rec.torrent_hash, &rec.torrent_title);

        let req = RqbitStartRequest {
            hash: rec.torrent_hash.clone(),
            magnet,
            output_dir,
            target_file_name: if rec.file_id == 0 {
                String::new()
            } else {
                rec.file_name.clone()
            },
            target_file_id: rec.file_id,
            target_file_size: rec.size_bytes,
            seeding_only: true,
            extra_trackers: Vec::new(),
        };

        let started = match c.downloads.rqbit.start_or_attach(&rq_cfg, req).await {
            Ok(s) => s,
            Err(err) => {
                rec.status = DownloadStatus::Completed;
                rec.upload_speed_bps = 0;
                update_record_and_ui(&c, &weak, &rec, true);
                if announce {
                    show_toast(&c.runtime, &weak, format!("Не удалось запустить раздачу: {err}"));
                }
                return;
            }
        };

        if let Ok(mut map) = c.downloads.rqbit_tasks.lock() {
            map.insert(rec.id.clone(), (started.torrent_id, started.selected_file_index));
        }
        c.downloads.rqbit.mark_seeding(started.torrent_id, true);
        rec.status = DownloadStatus::Seeding;
        rec.speed_bps = 0;
        rec.updated_at = Utc::now().timestamp();
        update_record_and_ui(&c, &weak, &rec, true);
        if announce {
            show_toast(&c.runtime, &weak, format!("Раздача запущена: {}", rec.file_name));
        }

        poll_rqbit_record_loop(
            c,
            weak,
            rec,
            started.torrent_id,
            started.selected_file_index,
            true,
        )
        .await;
    });
}

async fn poll_rqbit_record_loop(
    c: Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    mut rec: OfflineDownloadRecord,
    torrent_id: usize,
    selected_file_index: Option<usize>,
    mut in_seeding: bool,
) {
    let mut prev_dl = rec.downloaded_bytes;
    let mut prev_ul = rec.uploaded_bytes;
    let mut last_db_flush = Instant::now();
    let mut seeding_started = Instant::now();

    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;

        let tracked = c
            .downloads
            .rqbit_tasks
            .lock()
            .ok()
            .and_then(|m| m.get(&rec.id).copied());
        if tracked.is_none() {
            return;
        }

        // Deleted-file guard while seeding: silently remove without re-downloading.
        if in_seeding && !record_path_exists(&rec) {
            let _ = c.downloads.rqbit.remove_task_keep_files(torrent_id).await;
            if let Ok(mut map) = c.downloads.rqbit_tasks.lock() {
                map.remove(&rec.id);
            }
            rec.status = DownloadStatus::Completed;
            rec.upload_speed_bps = 0;
            rec.speed_bps = 0;
            update_record_and_ui(&c, &weak, &rec, true);
            return;
        }

        let Some(snap) = c.downloads.rqbit.poll_task(torrent_id, selected_file_index) else {
            if let Ok(mut map) = c.downloads.rqbit_tasks.lock() {
                map.remove(&rec.id);
            }
            if in_seeding {
                rec.status = DownloadStatus::Completed;
                rec.upload_speed_bps = 0;
                update_record_and_ui(&c, &weak, &rec, true);
            }
            return;
        };

        if let Some(err) = snap.error {
            let _ = c.downloads.rqbit.remove_task_keep_files(torrent_id).await;
            if let Ok(mut map) = c.downloads.rqbit_tasks.lock() {
                map.remove(&rec.id);
            }
            if !in_seeding {
                let dl_cfg = c.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
                if crate::downloads_aria2_helpers::handle_rqbit_failure_fallback(
                    &c,
                    &weak,
                    &mut rec,
                    &dl_cfg,
                    err.clone(),
                ) {
                    return;
                }
            }
            rec.speed_bps = 0;
            rec.upload_speed_bps = 0;
            rec.status = if in_seeding {
                DownloadStatus::Completed
            } else {
                DownloadStatus::Error
            };
            if !in_seeding {
                rec.error_message = err;
            }
            update_record_and_ui(&c, &weak, &rec, true);
            return;
        }

        let dl_delta = snap.progress_bytes.saturating_sub(prev_dl);
        let ul_delta = snap.uploaded_bytes.saturating_sub(prev_ul);
        if dl_delta > 0 || ul_delta > 0 {
            let (tot_dl, tot_ul) = c.downloads.add_aria2_traffic_delta(dl_delta, ul_delta);
            if last_db_flush.elapsed() >= Duration::from_secs(5) {
                let db = c.db.clone();
                c.runtime.spawn_blocking(move || db.save_aria2_traffic_totals(tot_dl, tot_ul));
            }
        }
        prev_dl = snap.progress_bytes.max(prev_dl);
        prev_ul = snap.uploaded_bytes.max(prev_ul);

        rec.downloaded_bytes = snap.progress_bytes.max(rec.downloaded_bytes);
        if snap.total_bytes > 0 {
            rec.size_bytes = snap.total_bytes;
        }
        rec.uploaded_bytes = snap.uploaded_bytes.max(rec.uploaded_bytes);
        rec.speed_bps = if in_seeding { 0 } else { snap.down_bps };
        rec.upload_speed_bps = snap.up_bps;

        let dl_cfg = c.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();

        if !in_seeding && snap.finished {
            clear_fallback_mark(&rec.id);
            rec.downloaded_bytes = rec.size_bytes.max(rec.downloaded_bytes);
            rec.speed_bps = 0;
            rec.updated_at = Utc::now().timestamp();
            {
                let c_lan = Arc::clone(&c);
                c.runtime.spawn_blocking(move || sync_lan_bridge_state(&c_lan));
            }
            show_toast(&c.runtime, &weak, format!("✓ Скачано: {}", rec.file_name));

            if can_seed_automatically(&dl_cfg) {
                in_seeding = true;
                seeding_started = Instant::now();
                c.downloads.rqbit.mark_seeding(torrent_id, true);
                rec.status = DownloadStatus::Seeding;
                update_record_and_ui(&c, &weak, &rec, true);
            } else {
                let _ = c.downloads.rqbit.remove_task_keep_files(torrent_id).await;
                if let Ok(mut map) = c.downloads.rqbit_tasks.lock() {
                    map.remove(&rec.id);
                }
                rec.status = DownloadStatus::Completed;
                rec.upload_speed_bps = 0;
                update_record_and_ui(&c, &weak, &rec, true);
                crate::downloads_intake::apply_on_complete_policy(&c, &weak);
                pump_download_queue(&c, weak.clone());
                return;
            }
        } else if in_seeding {
            if should_stop_seeding(&dl_cfg, rec.ratio(), seeding_started) {
                let _ = c.downloads.rqbit.remove_task_keep_files(torrent_id).await;
                if let Ok(mut map) = c.downloads.rqbit_tasks.lock() {
                    map.remove(&rec.id);
                }
                rec.status = DownloadStatus::Completed;
                rec.upload_speed_bps = 0;
                update_record_and_ui(&c, &weak, &rec, true);
                return;
            }
        } else if snap.is_paused {
            rec.status = if c.downloads.rqbit.is_paused_for_stream() {
                DownloadStatus::PausedStream
            } else {
                DownloadStatus::Paused
            };
        } else if snap.is_live || snap.is_initializing {
            rec.status = DownloadStatus::Downloading;
        }

        let flush_db = last_db_flush.elapsed() >= Duration::from_secs(5);
        if flush_db {
            last_db_flush = Instant::now();
        }
        update_record_and_ui(&c, &weak, &rec, flush_db);
    }
}

/// Resolves the torrent's root output folder by stripping relative path components of `file_name`.
pub(crate) fn resolve_torrent_root_dir(
    save_path: &str,
    file_name: &str,
    fallback: &Path,
) -> PathBuf {
    let p = Path::new(save_path);
    let depth = file_name
        .trim()
        .replace('\\', "/")
        .split('/')
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .count();
    let mut curr = p;
    for _ in 0..depth.max(1) {
        if let Some(parent) = curr.parent() {
            curr = parent;
        }
    }
    if curr.as_os_str().is_empty() {
        fallback.to_path_buf()
    } else {
        curr.to_path_buf()
    }
}
