use chrono::Utc;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use torrserver_core::{
    select_next_unwatched_file, DownloadBackendKind, DownloadStatus, OfflineDownloadRecord,
};
use torrserver_infra::{
    download_via_matrix_http, resolve_download_target_path, MatrixDownloadOutcome,
    MatrixDownloadRequest,
};
use torrserver_platform::PlatformCapabilities;
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::details_state::parse_watched_files_json;
pub use crate::downloads_aria2::{
    claim_aria2_targets, clear_fallback_mark, mark_fallback_once, refresh_storage_usage_async,
    spawn_aria2_download, start_downloads_maintenance_loop, update_record_and_ui,
};
use crate::downloads_bridge::{open_local_downloaded_file, sync_downloads_ui};
use crate::engine_bridge::re_render_torrents_from_cache;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

/// Handles Quick Save (`⬇` / `✓`) on a torrent row or Details footer:
/// - If already downloaded (`✓`), opens locally without internet.
/// - For movies queues the primary file; for series queues the next unwatched episode.
pub fn queue_or_open_torrent_offline(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
) {
    let h = hash.trim().to_ascii_lowercase();
    if h.is_empty() {
        return;
    }
    if let Some(existing_path) = ctrl.downloads.find_completed_path(&h, None) {
        open_local_downloaded_file(ctrl, &weak, existing_path);
        return;
    }

    let c_bg = Arc::clone(ctrl);
    let w_bg = weak.clone();
    ctrl.runtime.spawn(async move {
        let eng = c_bg.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
        let client = c_bg.engine.build_client(&eng);
        let torrent_title = c_bg
            .engine
            .find_torrent(&h)
            .map(|t| t.title)
            .unwrap_or_else(|| h.clone());

        let db = c_bg.db.clone();
        let h_db = h.clone();
        let watched_vec: Vec<i32> = tokio::task::spawn_blocking(move || {
            db.get_torrent_note(&h_db)
                .ok()
                .flatten()
                .map(|n| parse_watched_files_json(&n.watched_files_json).into_iter().collect())
                .unwrap_or_default()
        })
        .await
        .unwrap_or_default();

        let (file_id, file_name, size_bytes, is_multi) =
            match crate::torrent_playback::ensure_torrent_in_matrix(&c_bg, &client, &h, &torrent_title)
                .await
            {
                Some(details) if !details.files.is_empty() => {
                    let multi = details.files.len() > 1;
                    if let Some(target) = select_next_unwatched_file(&details.files, &watched_vec) {
                        let sz = details
                            .files
                            .iter()
                            .find(|f| f.id == target.file_id)
                            .map(|f| f.size_bytes)
                            .unwrap_or(0);
                        (target.file_id, target.file_name, sz, multi)
                    } else {
                        let first = &details.files[0];
                        (first.id, first.path.clone(), first.size_bytes, multi)
                    }
                }
                _ => {
                    let sz = c_bg
                        .engine
                        .find_torrent(&h)
                        .map(|t| t.size_bytes)
                        .unwrap_or(0);
                    (1, format!("{torrent_title}.mkv"), sz, false)
                }
            };

        enqueue_download_record(&c_bg, w_bg, h, torrent_title, file_id, file_name, size_bytes, is_multi);
    });
}

/// Handles Quick Save (`⬇` / `✓`) for a specific file in the Files tab.
pub fn queue_or_open_file_offline(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
    file_id: i32,
    file_name: String,
) {
    let h = hash.trim().to_ascii_lowercase();
    if h.is_empty() {
        return;
    }
    if let Some(existing_path) = ctrl.downloads.find_completed_path(&h, Some(file_id)) {
        open_local_downloaded_file(ctrl, &weak, existing_path);
        return;
    }

    let torrent_title = ctrl
        .engine
        .find_torrent(&h)
        .map(|t| t.title)
        .unwrap_or_else(|| file_name.clone());
    let files = ctrl.details.snapshot_files();
    let is_multi = files.len() > 1;
    let size_bytes = files
        .iter()
        .find(|f| f.id == file_id)
        .map(|f| f.size_bytes)
        .unwrap_or(0);

    enqueue_download_record(ctrl, weak, h, torrent_title, file_id, file_name, size_bytes, is_multi);
}

#[allow(clippy::too_many_arguments)]
fn enqueue_download_record(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
    torrent_title: String,
    file_id: i32,
    file_name: String,
    size_bytes: u64,
    is_multi: bool,
) {
    let dl_cfg = ctrl
        .settings
        .lock()
        .map(|s| s.downloads.clone())
        .unwrap_or_default();
    let base_dir = ctrl
        .downloads
        .effective_downloads_dir(&dl_cfg, &ctrl.storage.paths.downloads_dir);
    let target_path = resolve_download_target_path(&base_dir, &torrent_title, &file_name, is_multi);

    let aria2_ok = PlatformCapabilities::current().supports_aria2
        && ctrl
            .downloads
            .aria2
            .locate_binary(&dl_cfg.aria2_custom_path)
            .is_some();
    let backend = match dl_cfg.backend {
        DownloadBackendKind::Hybrid if aria2_ok => DownloadBackendKind::Hybrid,
        DownloadBackendKind::Hybrid => {
            show_toast(
                &ctrl.runtime,
                &weak,
                "aria2c не найден — Гибрид использует MatriX.",
            );
            DownloadBackendKind::Matrix
        }
        DownloadBackendKind::Aria2 if aria2_ok => DownloadBackendKind::Aria2,
        DownloadBackendKind::Aria2
            if PlatformCapabilities::current().supports_aria2 && dl_cfg.aria2_fallback_matrix =>
        {
            show_toast(
                &ctrl.runtime,
                &weak,
                "aria2c не найден — используем встроенный MatriX.",
            );
            DownloadBackendKind::Matrix
        }
        DownloadBackendKind::Aria2 if PlatformCapabilities::current().supports_aria2 => {
            show_toast(
                &ctrl.runtime,
                &weak,
                "aria2c не установлен. Установите aria2c или переключитесь на MatriX.",
            );
            return;
        }
        _ => DownloadBackendKind::Matrix,
    };

    let rec_id = format!("{hash}:{file_id}");
    let rec = OfflineDownloadRecord {
        id: rec_id.clone(),
        torrent_hash: hash,
        torrent_title,
        file_id,
        file_name: file_name.clone(),
        save_path: target_path.display().to_string(),
        size_bytes,
        downloaded_bytes: 0,
        uploaded_bytes: 0,
        speed_bps: 0,
        upload_speed_bps: 0,
        status: DownloadStatus::Queued,
        backend,
        watched: false,
        error_message: String::new(),
        updated_at: Utc::now().timestamp(),
    };

    {
        let mut list = ctrl
            .downloads
            .records
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = list.iter_mut().find(|r| r.id == rec_id) {
            existing.status = DownloadStatus::Queued;
            existing.backend = backend;
            existing.error_message.clear();
        } else {
            list.insert(0, rec.clone());
        }
    }

    let db = ctrl.db.clone();
    let rec_db = rec.clone();
    ctrl.runtime.spawn_blocking(move || {
        let _ = db.upsert_offline_download(&rec_db);
    });

    show_toast(&ctrl.runtime, &weak, format!("Добавлено в загрузки: {file_name}"));
    let c_ui = Arc::clone(ctrl);
    let w_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_ui.upgrade() {
            sync_downloads_ui(&c_ui, &win);
            re_render_torrents_from_cache(&c_ui, &win);
        }
    });

    pump_download_queue(ctrl, weak);
}

pub fn pump_download_queue(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let dl_cfg = ctrl
        .settings
        .lock()
        .map(|s| s.downloads.clone())
        .unwrap_or_default();
    let aria2_available = PlatformCapabilities::current().supports_aria2
        && ctrl
            .downloads
            .aria2
            .locate_binary(&dl_cfg.aria2_custom_path)
            .is_some();

    // Dispatch Aria2 + Hybrid queued items into free aria2c slots.
    let aria2_targets = claim_aria2_targets(ctrl, aria2_available, dl_cfg.aria2_parallel);
    for rec in aria2_targets {
        spawn_aria2_download(ctrl, weak.clone(), rec);
    }

    // Dispatch MatriX sequential worker (simultaneously takes remaining Hybrid or Matrix tasks).
    if ctrl
        .downloads
        .matrix_worker_busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        let c = Arc::clone(ctrl);
        let w = weak;
        ctrl.runtime.spawn(async move {
            loop {
                let next_rec = {
                    let mut list = c
                        .downloads
                        .records
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    if let Some(r) = list.iter_mut().find(|r| {
                        r.backend == DownloadBackendKind::Matrix
                            && r.status == DownloadStatus::Queued
                    }) {
                        Some(r.clone())
                    } else if let Some(r) = list.iter_mut().find(|r| {
                        r.backend == DownloadBackendKind::Hybrid
                            && r.status == DownloadStatus::Queued
                    }) {
                        r.backend = DownloadBackendKind::Matrix;
                        Some(r.clone())
                    } else {
                        None
                    }
                };
                let Some(rec) = next_rec else {
                    break;
                };
                run_matrix_single_download(&c, &w, rec).await;
            }
            c.downloads.matrix_worker_busy.store(false, Ordering::SeqCst);
            refresh_storage_usage_async(&c, w);
        });
    }
}

async fn run_matrix_single_download(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    mut rec: OfflineDownloadRecord,
) {
    let cancel = Arc::new(AtomicBool::new(false));
    let pause = Arc::new(AtomicBool::new(false));
    if let Ok(mut map) = ctrl.downloads.cancel_pause.lock() {
        map.insert(rec.id.clone(), (Arc::clone(&cancel), Arc::clone(&pause)));
    }

    rec.status = DownloadStatus::Downloading;
    rec.error_message.clear();
    update_record_and_ui(ctrl, weak, &rec, true);

    let eng = ctrl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
    let client = ctrl.engine.build_client(&eng);

    // Ensure the torrent exists in MatriX and resolve real file index/name/size if previously unknown.
    if let Some(details) = crate::torrent_playback::ensure_torrent_in_matrix(
        ctrl,
        &client,
        &rec.torrent_hash,
        &rec.torrent_title,
    )
    .await
    {
        if !details.files.is_empty() {
            let matched = details
                .files
                .iter()
                .find(|f| f.id == rec.file_id)
                .or_else(|| details.files.iter().find(|f| f.is_video))
                .or_else(|| details.files.first());
            if let Some(f) = matched {
                let mut changed = false;
                if rec.file_id != f.id {
                    rec.file_id = f.id;
                    changed = true;
                }
                if rec.size_bytes == 0 && f.size_bytes > 0 {
                    rec.size_bytes = f.size_bytes;
                    changed = true;
                }
                if rec.downloaded_bytes == 0 && !f.path.is_empty() && rec.file_name != f.path {
                    rec.file_name = f.path.clone();
                    let dl_cfg = ctrl
                        .settings
                        .lock()
                        .map(|s| s.downloads.clone())
                        .unwrap_or_default();
                    let base_dir = ctrl
                        .downloads
                        .effective_downloads_dir(&dl_cfg, &ctrl.storage.paths.downloads_dir);
                    let updated_target = resolve_download_target_path(
                        &base_dir,
                        &rec.torrent_title,
                        &rec.file_name,
                        details.files.len() > 1,
                    );
                    rec.save_path = updated_target.display().to_string();
                    changed = true;
                }
                if changed {
                    update_record_and_ui(ctrl, weak, &rec, true);
                }
            }
        }
    }

    let stream_url = client.build_stream_url(&rec.torrent_hash, rec.file_id, &rec.file_name);
    let logged_url = crate::torrent_playback::mask_url_credentials(&stream_url);
    ctrl.logger.info(format!(
        "Starting MatriX offline download: {} -> {} ({logged_url})",
        rec.file_name, rec.save_path
    ));

    let auth_pass = ctrl
        .engine
        .basic_auth_pass
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let basic_auth = if !eng.basic_auth_user.is_empty() || !auth_pass.is_empty() {
        Some((eng.basic_auth_user.clone(), auth_pass))
    } else {
        None
    };

    let req = MatrixDownloadRequest {
        stream_url,
        basic_auth,
        target_path: PathBuf::from(&rec.save_path),
        expected_size_bytes: rec.size_bytes,
    };

    let c_prog = Arc::clone(ctrl);
    let w_prog = weak.clone();
    let rec_id = rec.id.clone();

    let res = download_via_matrix_http(
        req,
        cancel,
        pause,
        Arc::clone(&ctrl.downloads.speed_limit_mbps),
        move |upd| {
            if let Ok(mut list) = c_prog.downloads.records.lock() {
                if let Some(item) = list.iter_mut().find(|r| r.id == rec_id) {
                    item.downloaded_bytes = upd.downloaded_bytes;
                    item.size_bytes = upd.total_bytes.max(item.size_bytes);
                    item.speed_bps = upd.speed_bps;
                }
            }
            let c_ui = Arc::clone(&c_prog);
            let w_ui = w_prog.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w_ui.upgrade() {
                    sync_downloads_ui(&c_ui, &win);
                }
            });
        },
    )
    .await;

    if let Ok(mut map) = ctrl.downloads.cancel_pause.lock() {
        map.remove(&rec.id);
    }

    match res {
        Ok(MatrixDownloadOutcome::Completed {
            final_path,
            total_bytes,
        }) => {
            rec.save_path = final_path.display().to_string();
            rec.size_bytes = total_bytes;
            rec.downloaded_bytes = total_bytes;
            rec.speed_bps = 0;
            rec.status = DownloadStatus::Completed;
            rec.updated_at = Utc::now().timestamp();
            clear_fallback_mark(&rec.id);
            update_record_and_ui(ctrl, weak, &rec, true);
            {
                let c_lan = Arc::clone(ctrl);
                ctrl.runtime.spawn_blocking(move || {
                    crate::lan_bridge_app::sync_lan_bridge_state(&c_lan);
                });
            }
            ctrl.logger.info(format!(
                "Completed MatriX offline download: {} ({} bytes)",
                rec.file_name, total_bytes
            ));
            show_toast(&ctrl.runtime, weak, format!("✓ Скачано: {}", rec.file_name));
        }
        Ok(MatrixDownloadOutcome::Paused { downloaded_bytes }) => {
            rec.downloaded_bytes = downloaded_bytes;
            rec.speed_bps = 0;
            rec.status = DownloadStatus::Paused;
            update_record_and_ui(ctrl, weak, &rec, true);
        }
        Ok(MatrixDownloadOutcome::Cancelled) => {}
        Err(err) => {
            rec.speed_bps = 0;
            let dl_cfg = ctrl.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
            let can_aria2_fb = dl_cfg.backend == DownloadBackendKind::Hybrid
                && PlatformCapabilities::current().supports_aria2
                && ctrl.downloads.aria2.locate_binary(&dl_cfg.aria2_custom_path).is_some()
                && mark_fallback_once(&rec.id);
            if can_aria2_fb {
                rec.backend = DownloadBackendKind::Aria2;
                rec.status = DownloadStatus::Queued;
                rec.error_message.clear();
                update_record_and_ui(ctrl, weak, &rec, true);
                ctrl.logger.warn(format!("MatriX download failed ({err}); falling back to aria2c"));
                show_toast(&ctrl.runtime, weak, "MatriX сбой — переключаем задачу на aria2c");
                pump_download_queue(ctrl, weak.clone());
            } else {
                rec.status = DownloadStatus::Error;
                rec.error_message = err.clone();
                update_record_and_ui(ctrl, weak, &rec, true);
                ctrl.logger.warn(format!("MatriX download failed: {err}"));
                show_toast(&ctrl.runtime, weak, format!("Ошибка загрузки: {err}"));
            }
        }
    }
}
