use chrono::Utc;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::{
    extract_episode_code, format_bytes, select_next_unwatched_file, DownloadBackendKind,
    DownloadStatus, OfflineDownloadRecord, TorrentFile,
};
use torrserver_infra::{resolve_category_download_dir, resolve_download_target_path};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{DownloadsState, MainWindow};

use crate::details_state::parse_watched_files_json;
use crate::downloads_bridge::{open_local_downloaded_file, sync_downloads_ui};
use crate::downloads_security::open_local_with_quarantine_check;
use crate::downloads_state::{PendingSeriesDownload, SeriesEpisodeTarget};
use crate::downloads_worker::{pump_download_queue, resolve_effective_backend};
use crate::engine_bridge::re_render_torrents_from_cache;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

fn sort_series_files(files: &[TorrentFile]) -> Vec<TorrentFile> {
    let mut videos: Vec<TorrentFile> = files.iter().filter(|f| f.is_video).cloned().collect();
    if videos.is_empty() {
        videos = files.to_vec();
    }
    videos.sort_by(|a, b| {
        let ka = extract_episode_code(&a.path);
        let kb = extract_episode_code(&b.path);
        match (ka, kb) {
            (Some(ea), Some(eb)) => ea.cmp(&eb).then_with(|| a.id.cmp(&b.id)),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.path.to_lowercase().cmp(&b.path.to_lowercase()),
        }
    });
    videos
}

fn short_file_label(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Handles clicking Download on a torrent card or Details footer:
/// - Single-file movie: opens locally if completed, otherwise queues immediately.
/// - Multi-episode series: asks the user (Variant B) whether to download the whole series
///   or only the next unwatched episode (or opens locally if all episodes are already on disk).
pub fn handle_save_torrent_offline(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
) {
    let h = hash.trim().to_ascii_lowercase();
    if h.is_empty() {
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

        let details =
            crate::torrent_playback::ensure_torrent_in_matrix(&c_bg, &client, &h, &torrent_title)
                .await;

        let Some(details) = details.filter(|d| !d.files.is_empty()) else {
            if let Some(existing_path) = c_bg.downloads.find_completed_path(&h, None) {
                let c_ui = Arc::clone(&c_bg);
                let w_ui = w_bg.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    open_local_with_quarantine_check(&c_ui, &w_ui, existing_path);
                });
                return;
            }
            let sz = c_bg.engine.find_torrent(&h).map(|t| t.size_bytes).unwrap_or(0);
            let target = SeriesEpisodeTarget {
                file_id: 1,
                file_name: format!("{torrent_title}.mkv"),
                size_bytes: sz,
            };
            enqueue_download_batch(&c_bg, w_bg, h, torrent_title, vec![target], false);
            return;
        };

        let is_multi = details.files.len() > 1;
        let ordered_videos = sort_series_files(&details.files);
        if ordered_videos.len() <= 1 {
            if let Some(existing_path) = c_bg.downloads.find_completed_path(&h, None) {
                let c_ui = Arc::clone(&c_bg);
                let w_ui = w_bg.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    open_local_downloaded_file(&c_ui, &w_ui, existing_path);
                });
                return;
            }
            let first = ordered_videos.first().unwrap_or(&details.files[0]);
            let target = SeriesEpisodeTarget {
                file_id: first.id,
                file_name: first.path.clone(),
                size_bytes: first.size_bytes,
            };
            enqueue_download_batch(&c_bg, w_bg, h, torrent_title, vec![target], is_multi);
            return;
        }

        // Multi-episode series: check how many episodes are not yet downloaded on disk.
        let remaining: Vec<TorrentFile> = ordered_videos
            .iter()
            .filter(|f| !c_bg.downloads.is_file_downloaded(&h, f.id))
            .cloned()
            .collect();

        if remaining.is_empty() {
            // Every episode is already saved on disk -> open next unwatched episode locally.
            let open_fid = select_next_unwatched_file(&ordered_videos, &watched_vec)
                .map(|t| t.file_id)
                .or_else(|| ordered_videos.first().map(|f| f.id));
            if let Some(existing) = open_fid.and_then(|fid| c_bg.downloads.find_completed_path(&h, Some(fid)))
            {
                let c_ui = Arc::clone(&c_bg);
                let w_ui = w_bg.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    open_local_downloaded_file(&c_ui, &w_ui, existing);
                });
            }
            return;
        }

        let next_file = select_next_unwatched_file(&remaining, &watched_vec)
            .and_then(|t| remaining.iter().find(|f| f.id == t.file_id).cloned())
            .unwrap_or_else(|| remaining[0].clone());

        let total_remaining_bytes: u64 = remaining.iter().map(|f| f.size_bytes).sum();
        let all_targets: Vec<SeriesEpisodeTarget> = remaining
            .iter()
            .map(|f| SeriesEpisodeTarget {
                file_id: f.id,
                file_name: f.path.clone(),
                size_bytes: f.size_bytes,
            })
            .collect();
        let next_target = SeriesEpisodeTarget {
            file_id: next_file.id,
            file_name: next_file.path.clone(),
            size_bytes: next_file.size_bytes,
        };

        let all_count = all_targets.len();
        let partial = all_count < ordered_videos.len();
        let all_label = if partial {
            format!(
                "Докачать сериал ({all_count} сер., {})",
                format_bytes(total_remaining_bytes)
            )
        } else {
            format!(
                "Весь сериал ({all_count} сер., {})",
                format_bytes(total_remaining_bytes)
            )
        };
        let next_label = if let Some(ep) = extract_episode_code(&next_target.file_name) {
            format!("Только {ep}")
        } else {
            "Только 1 серию".to_string()
        };
        let next_file_desc = if next_target.size_bytes > 0 {
            format!(
                "{} • {}",
                short_file_label(&next_target.file_name),
                format_bytes(next_target.size_bytes)
            )
        } else {
            short_file_label(&next_target.file_name).to_string()
        };
        let prompt_title = torrent_title.clone();

        if let Ok(mut slot) = c_bg.downloads.pending_series_prompt.lock() {
            *slot = Some(PendingSeriesDownload {
                hash: h,
                torrent_title,
                all_targets,
                next_target,
            });
        }

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_bg.upgrade() {
                let ds = win.global::<DownloadsState>();
                ds.set_series_prompt_title(SharedString::from(prompt_title));
                ds.set_series_prompt_all_label(SharedString::from(all_label));
                ds.set_series_prompt_next_label(SharedString::from(next_label));
                ds.set_series_prompt_next_file(SharedString::from(next_file_desc));
                ds.set_series_prompt_open(true);
            }
        });
    });
}

/// Handles user selection inside `SeriesDownloadModal`:
/// `0` = next episode only, `1` = entire series, `2` = cancel.
pub fn handle_confirm_series_download(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    choice: i32,
) {
    if let Some(win) = weak.upgrade() {
        win.global::<DownloadsState>().set_series_prompt_open(false);
    }
    let pending = ctrl
        .downloads
        .pending_series_prompt
        .lock()
        .ok()
        .and_then(|mut g| g.take());
    let Some(p) = pending else {
        return;
    };
    match choice {
        0 => enqueue_download_batch(ctrl, weak, p.hash, p.torrent_title, vec![p.next_target], true),
        1 => enqueue_download_batch(ctrl, weak, p.hash, p.torrent_title, p.all_targets, true),
        _ => {}
    }
}

/// Handles the "Скачать все" button inside the Files tab: queues all remaining episodes in order.
pub fn handle_save_all_files_offline(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
) {
    let h = hash.trim().to_ascii_lowercase();
    if h.is_empty() {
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

        let mut files = c_bg.details.snapshot_files();
        if files.is_empty() {
            if let Some(details) =
                crate::torrent_playback::ensure_torrent_in_matrix(&c_bg, &client, &h, &torrent_title)
                    .await
            {
                files = details.files;
            }
        }
        if files.is_empty() {
            show_toast(&c_bg.runtime, &w_bg, "Список файлов ещё не загружен.");
            return;
        }

        let ordered = sort_series_files(&files);
        let targets: Vec<SeriesEpisodeTarget> = ordered
            .into_iter()
            .filter(|f| {
                !c_bg.downloads.is_file_downloaded(&h, f.id)
                    && !c_bg.downloads.is_file_queued(&h, f.id)
            })
            .map(|f| SeriesEpisodeTarget {
                file_id: f.id,
                file_name: f.path,
                size_bytes: f.size_bytes,
            })
            .collect();

        if targets.is_empty() {
            show_toast(&c_bg.runtime, &w_bg, "Все серии уже скачаны или находятся в очереди.");
            return;
        }
        enqueue_download_batch(&c_bg, w_bg, h, torrent_title, targets, true);
    });
}

/// Inserts a batch of episodes preserving ascending episode order at the front of the queue
/// so Episode 1 starts downloading first, emits one toast, and refreshes UI once.
pub fn enqueue_download_batch(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
    torrent_title: String,
    targets: Vec<SeriesEpisodeTarget>,
    is_multi: bool,
) {
    if targets.is_empty() {
        return;
    }
    let dl_cfg = ctrl
        .settings
        .lock()
        .map(|s| s.downloads.clone())
        .unwrap_or_default();
    let Some(backend) = resolve_effective_backend(ctrl, &weak, &dl_cfg) else {
        return;
    };
    let raw_base = ctrl
        .downloads
        .effective_downloads_dir(&dl_cfg, &ctrl.storage.paths.downloads_dir);
    let base_dir = resolve_category_download_dir(
        &raw_base,
        &torrent_title,
        targets.first().map(|t| t.file_name.as_str()).unwrap_or(""),
        dl_cfg.category_folders,
    );

    let now = Utc::now().timestamp();
    let mut new_records = Vec::with_capacity(targets.len());
    for t in &targets {
        let target_path =
            resolve_download_target_path(&base_dir, &torrent_title, &t.file_name, is_multi);
        new_records.push(OfflineDownloadRecord {
            id: format!("{hash}:{}", t.file_id),
            torrent_hash: hash.clone(),
            torrent_title: torrent_title.clone(),
            file_id: t.file_id,
            file_name: t.file_name.clone(),
            save_path: target_path.display().to_string(),
            size_bytes: t.size_bytes,
            downloaded_bytes: 0,
            uploaded_bytes: 0,
            speed_bps: 0,
            upload_speed_bps: 0,
            status: DownloadStatus::Queued,
            backend,
            watched: false,
            error_message: String::new(),
            updated_at: now,
            ..Default::default()
        });
    }

    {
        let mut list = ctrl
            .downloads
            .records
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut insert_at = 0usize;
        for rec in &new_records {
            if let Some(existing) = list.iter_mut().find(|r| r.id == rec.id) {
                existing.status = DownloadStatus::Queued;
                existing.backend = backend;
                existing.error_message.clear();
            } else {
                list.insert(insert_at, rec.clone());
                insert_at += 1;
            }
        }
    }

    let db = ctrl.db.clone();
    let db_batch = new_records.clone();
    ctrl.runtime.spawn_blocking(move || {
        for rec in &db_batch {
            let _ = db.upsert_offline_download(rec);
        }
    });

    let msg = if new_records.len() == 1 {
        format!("Добавлено в загрузки: {}", short_file_label(&new_records[0].file_name))
    } else {
        format!(
            "Добавлено в очередь: {} сер. («{torrent_title}»)",
            new_records.len()
        )
    };
    show_toast(&ctrl.runtime, &weak, msg);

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

pub fn handle_pause_all_downloads(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let mut gids = Vec::new();
    let mut rq_tids = Vec::new();
    if let Ok(flags) = ctrl.downloads.cancel_pause.lock() {
        for (_, pause) in flags.values() {
            pause.store(true, Ordering::Relaxed);
        }
    }
    if let Ok(mut list) = ctrl.downloads.records.lock() {
        for rec in list.iter_mut() {
            if matches!(rec.status, DownloadStatus::Downloading | DownloadStatus::Queued) {
                rec.status = DownloadStatus::Paused;
                rec.speed_bps = 0;
                let _ = ctrl.db.upsert_offline_download(rec);
                if let Some(gid) = ctrl
                    .downloads
                    .aria2_gids
                    .lock()
                    .ok()
                    .and_then(|m| m.get(&rec.id).cloned())
                {
                    gids.push(gid);
                }
                if let Some((tid, _)) = ctrl
                    .downloads
                    .rqbit_tasks
                    .lock()
                    .ok()
                    .and_then(|m| m.get(&rec.id).copied())
                {
                    rq_tids.push(tid);
                }
            }
        }
    }
    if !gids.is_empty() || !rq_tids.is_empty() {
        let c_bg = Arc::clone(ctrl);
        ctrl.runtime.spawn(async move {
            for gid in gids {
                let _ = c_bg.downloads.aria2.pause_task(&gid).await;
            }
            for tid in rq_tids {
                let _ = c_bg.downloads.rqbit.pause_task(tid).await;
            }
        });
    }
    if let Some(win) = weak.upgrade() {
        sync_downloads_ui(ctrl, &win);
    }
    show_toast(&ctrl.runtime, &weak, "Активные загрузки поставлены на паузу.");
}

pub fn handle_resume_all_downloads(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let (mut resume_gids, mut resume_rq_tids, mut queued_any) = (Vec::new(), Vec::new(), false);
    if let Ok(mut list) = ctrl.downloads.records.lock() {
        for rec in list.iter_mut() {
            if matches!(
                rec.status,
                DownloadStatus::Paused | DownloadStatus::PausedStream | DownloadStatus::Error
            ) {
                crate::downloads_aria2::clear_fallback_mark(&rec.id);
                rec.error_message.clear();
                let gid = ctrl.downloads.aria2_gids.lock().ok().and_then(|m| m.get(&rec.id).cloned());
                let rq_tid = ctrl.downloads.rqbit_tasks.lock().ok().and_then(|m| m.get(&rec.id).copied()).map(|(t, _)| t);
                if rec.backend == DownloadBackendKind::Aria2 && gid.is_some() {
                    rec.status = DownloadStatus::Downloading;
                    if let Some(g) = gid { resume_gids.push(g); }
                } else if rec.backend == DownloadBackendKind::Rqbit && rq_tid.is_some() {
                    rec.status = DownloadStatus::Downloading;
                    if let Some(tid) = rq_tid { resume_rq_tids.push(tid); }
                } else {
                    rec.status = DownloadStatus::Queued;
                    queued_any = true;
                }
                let _ = ctrl.db.upsert_offline_download(rec);
            }
        }
    }
    let c_bg = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        c_bg.downloads.aria2.pause_for_playback(false).await;
        c_bg.downloads.rqbit.resume_after_playback().await;
        for gid in resume_gids { let _ = c_bg.downloads.aria2.unpause_task(&gid).await; }
        for tid in resume_rq_tids { let _ = c_bg.downloads.rqbit.resume_task(tid).await; }
    });
    if let Some(win) = weak.upgrade() { sync_downloads_ui(ctrl, &win); }
    if queued_any { pump_download_queue(ctrl, weak); }
}
