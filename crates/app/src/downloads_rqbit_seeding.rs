use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use torrserver_core::{build_magnet_with_trackers, DownloadStatus, MusicTrack};
use torrserver_platform::{is_unmetered_wifi_network, PlatformCapabilities};
use torrserver_rqbit::RqbitStartRequest;
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::downloads_bridge::sync_downloads_ui;
use crate::downloads_rqbit::{
    build_rqbit_config, resolve_torrent_root_dir, should_stop_seeding,
};
use crate::music_bridge::push_music_ui_async;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn toggle_music_track_seeding(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    track: MusicTrack,
) {
    let existing = ctrl
        .downloads
        .music_seeding_tasks
        .lock()
        .ok()
        .and_then(|mut m| m.remove(&track.id));
    if let Some((tid, _)) = existing {
        let c = Arc::clone(ctrl);
        let title = track.title.clone();
        ctrl.runtime.spawn(async move {
            let _ = c.downloads.rqbit.remove_task_keep_files(tid).await;
            show_toast(&c.runtime, &weak, format!("Раздача трека остановлена: {title}"));
            push_music_ui_async(&c, &weak);
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = weak.upgrade() {
                    sync_downloads_ui(&c, &win);
                }
            });
        });
        return;
    }

    spawn_music_track_seeding(ctrl, weak, track, true);
}

pub fn seed_all_saved_music_tracks(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    announce: bool,
) {
    if !ctrl.downloads.rqbit.is_available() {
        if announce {
            show_toast(&ctrl.runtime, &weak, "Движок librqbit недоступен.");
        }
        return;
    }
    let dl_cfg = ctrl.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
    if PlatformCapabilities::current().is_android
        && dl_cfg.seeding_wifi_only
        && !is_unmetered_wifi_network()
    {
        if announce {
            show_toast(&ctrl.runtime, &weak, "Раздача ограничена Wi-Fi.");
        }
        return;
    }
    let active_ids: std::collections::HashSet<String> = ctrl
        .downloads
        .music_seeding_tasks
        .lock()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    let candidates: Vec<MusicTrack> = ctrl
        .music
        .library
        .lock()
        .map(|list| {
            list.iter()
                .filter(|t| {
                    !active_ids.contains(&t.id)
                        && !t.saved_path.trim().is_empty()
                        && !t.torrent_hash.trim().is_empty()
                        && Path::new(&t.saved_path).is_file()
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let count = candidates.len();
    for track in candidates {
        spawn_music_track_seeding(ctrl, weak.clone(), track, false);
    }
    if announce {
        let msg = if count > 0 {
            format!("Запущена раздача сохранённых треков: {count}")
        } else {
            "Нет новых сохранённых треков для раздачи".to_string()
        };
        show_toast(&ctrl.runtime, &weak, msg);
    }
}

pub fn spawn_music_track_seeding(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    track: MusicTrack,
    announce: bool,
) {
    if track.saved_path.trim().is_empty() || !Path::new(&track.saved_path).is_file() {
        if announce {
            show_toast(&ctrl.runtime, &weak, "Сначала сохраните трек на диск для раздачи.");
        }
        return;
    }
    if track.torrent_hash.trim().is_empty() {
        if announce {
            show_toast(&ctrl.runtime, &weak, "Нет torrent-метаданных для раздачи трека.");
        }
        return;
    }
    let dl_cfg = ctrl.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
    if PlatformCapabilities::current().is_android
        && dl_cfg.seeding_wifi_only
        && !is_unmetered_wifi_network()
    {
        if announce {
            show_toast(&ctrl.runtime, &weak, "Раздача ограничена Wi-Fi.");
        }
        return;
    }

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let dl_cfg = c.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
        let rq_cfg = build_rqbit_config(&c, &dl_cfg);
        let output_dir =
            resolve_torrent_root_dir(&track.saved_path, &track.file_name, &rq_cfg.default_output_dir);
        let magnet = if track.magnet.trim().is_empty() {
            build_magnet_with_trackers(&track.torrent_hash, &track.torrent_title)
        } else {
            track.magnet.clone()
        };
        let req = RqbitStartRequest {
            hash: track.torrent_hash.clone(),
            magnet,
            output_dir,
            target_file_name: track.file_name.clone(),
            target_file_id: track.file_id,
            target_file_size: track.file_size,
            seeding_only: true,
            extra_trackers: Vec::new(),
        };

        let started = match c.downloads.rqbit.start_or_attach(&rq_cfg, req).await {
            Ok(s) => s,
            Err(err) => {
                if announce {
                    show_toast(&c.runtime, &weak, format!("Не удалось раздать трек: {err}"));
                }
                return;
            }
        };
        if let Ok(mut map) = c.downloads.music_seeding_tasks.lock() {
            map.insert(track.id.clone(), (started.torrent_id, track.saved_path.clone()));
        }
        c.downloads.rqbit.mark_seeding(started.torrent_id, true);
        if announce {
            show_toast(&c.runtime, &weak, format!("Трек раздаётся: {}", track.title));
        }
        push_music_ui_async(&c, &weak);

        let started_at = Instant::now();
        let mut prev_ul = 0u64;
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let still_tracked = c
                .downloads
                .music_seeding_tasks
                .lock()
                .ok()
                .map(|m| m.contains_key(&track.id))
                .unwrap_or(false);
            if !still_tracked {
                return;
            }
            if !Path::new(&track.saved_path).is_file() {
                let _ = c.downloads.rqbit.remove_task_keep_files(started.torrent_id).await;
                if let Ok(mut map) = c.downloads.music_seeding_tasks.lock() {
                    map.remove(&track.id);
                }
                push_music_ui_async(&c, &weak);
                return;
            }
            if let Some(snap) = c
                .downloads
                .rqbit
                .poll_task(started.torrent_id, started.selected_file_index)
            {
                let ul_delta = snap.uploaded_bytes.saturating_sub(prev_ul);
                if ul_delta > 0 {
                    c.downloads.add_aria2_traffic_delta(0, ul_delta);
                }
                prev_ul = snap.uploaded_bytes.max(prev_ul);
                let denom = track.file_size.max(snap.total_bytes).max(1) as f64;
                let ratio = snap.uploaded_bytes as f64 / denom;
                let cfg_now = c.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
                if should_stop_seeding(&cfg_now, ratio, started_at) {
                    let _ = c.downloads.rqbit.remove_task_keep_files(started.torrent_id).await;
                    if let Ok(mut map) = c.downloads.music_seeding_tasks.lock() {
                        map.remove(&track.id);
                    }
                    push_music_ui_async(&c, &weak);
                    return;
                }
            } else {
                if let Ok(mut map) = c.downloads.music_seeding_tasks.lock() {
                    map.remove(&track.id);
                }
                push_music_ui_async(&c, &weak);
                return;
            }
        }
    });
}

pub fn stop_music_track_seeding_sync_spawn(ctrl: &Arc<AppController>, track_id: &str) {
    if let Some((tid, _)) = ctrl
        .downloads
        .music_seeding_tasks
        .lock()
        .ok()
        .and_then(|mut m| m.remove(track_id))
    {
        let c = Arc::clone(ctrl);
        ctrl.runtime.spawn(async move {
            let _ = c.downloads.rqbit.remove_task_keep_files(tid).await;
        });
    }
}

pub fn stop_all_seeding_now(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let seeding_ids: Vec<String> = ctrl
        .downloads
        .records
        .lock()
        .map(|l| {
            l.iter()
                .filter(|r| r.status == DownloadStatus::Seeding)
                .map(|r| r.id.clone())
                .collect()
        })
        .unwrap_or_default();
    for id in seeding_ids {
        crate::lan_bridge_app::stop_manual_seeding(ctrl, weak.clone(), id, false);
    }

    let music_tids: Vec<usize> = ctrl
        .downloads
        .music_seeding_tasks
        .lock()
        .map(|mut m| m.drain().map(|(_, (tid, _))| tid).collect())
        .unwrap_or_default();
    if !music_tids.is_empty() {
        let c = Arc::clone(ctrl);
        let w = weak.clone();
        ctrl.runtime.spawn(async move {
            for tid in music_tids {
                let _ = c.downloads.rqbit.remove_task_keep_files(tid).await;
            }
            push_music_ui_async(&c, &w);
        });
    }
}

/// Periodic deleted-file sweep ensuring manually deleted files are silently dropped from seeding.
pub async fn sweep_deleted_seeding_files(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let missing_ids: Vec<String> = ctrl
        .downloads
        .records
        .lock()
        .map(|list| {
            list.iter()
                .filter(|r| r.status == DownloadStatus::Seeding && !Path::new(&r.save_path).is_file())
                .map(|r| r.id.clone())
                .collect()
        })
        .unwrap_or_default();

    let missing_music: Vec<(String, usize)> = ctrl
        .downloads
        .music_seeding_tasks
        .lock()
        .map(|mut m| {
            let stale: Vec<(String, usize)> = m
                .iter()
                .filter(|(_, (_, path))| !Path::new(path).is_file())
                .map(|(k, (tid, _))| (k.clone(), *tid))
                .collect();
            for (k, _) in &stale {
                m.remove(k);
            }
            stale
        })
        .unwrap_or_default();

    let needs_push = !missing_music.is_empty();
    for (_, tid) in missing_music {
        let _ = ctrl.downloads.rqbit.remove_task_keep_files(tid).await;
    }

    for id in missing_ids {
        crate::lan_bridge_app::stop_manual_seeding(ctrl, weak.clone(), id, false);
    }
    if needs_push {
        push_music_ui_async(ctrl, weak);
    }
}
