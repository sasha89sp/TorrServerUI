use std::path::PathBuf;
use std::sync::Arc;
use torrserver_core::{format_bytes, format_speed, DownloadBackendKind, DownloadStatus};
use torrserver_infra::Aria2RuntimeState;
use torrserver_platform::{
    is_android_foreground_service_active, launch_video_player_with_title, PlatformCapabilities,
};
use torrserver_ui::slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    DownloadItemRow, DownloadsState, MainWindow, MiniConsoleState, PlatformCapsState,
};

use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn sync_downloads_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let cfg = ctrl
        .settings
        .lock()
        .map(|s| s.downloads.clone())
        .unwrap_or_default();
    let caps = PlatformCapabilities::current();
    let effective_backend = if caps.supports_aria2 {
        cfg.backend
    } else {
        DownloadBackendKind::Matrix
    };

    let records = ctrl
        .downloads
        .records
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let usage = ctrl
        .downloads
        .storage_usage
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    let active_count = records
        .iter()
        .filter(|r| matches!(r.status, DownloadStatus::Downloading | DownloadStatus::Queued))
        .count() as i32;
    let total_speed_bps: u64 = records
        .iter()
        .filter(|r| r.status == DownloadStatus::Downloading)
        .map(|r| r.speed_bps)
        .sum();

    let aria2_bin = ctrl.downloads.aria2.locate_binary(&cfg.aria2_custom_path);
    let aria2_state = ctrl.downloads.aria2.runtime_state(&cfg.aria2_custom_path);

    let (dl_state, dl_label) = match effective_backend {
        DownloadBackendKind::Matrix => {
            if active_count > 0 && total_speed_bps > 0 {
                (1, format!("MatriX • {}", format_speed(total_speed_bps)))
            } else {
                (0, "Загрузки: MatriX".to_string())
            }
        }
        DownloadBackendKind::Aria2 => match aria2_state {
            Aria2RuntimeState::NotInstalled => (3, "aria2c • Нет".to_string()),
            Aria2RuntimeState::PausedStream => (2, "aria2c • Пауза (стрим)".to_string()),
            Aria2RuntimeState::Active => {
                if total_speed_bps > 0 {
                    (1, format!("aria2c • {}", format_speed(total_speed_bps)))
                } else {
                    (1, "aria2c • Активен".to_string())
                }
            }
            Aria2RuntimeState::Sleeping => (0, "aria2c • Спит".to_string()),
        },
        DownloadBackendKind::Hybrid => {
            if active_count > 0 && total_speed_bps > 0 {
                (1, format!("Гибрид • {}", format_speed(total_speed_bps)))
            } else if aria2_bin.is_none() {
                (2, "Гибрид (только MatriX)".to_string())
            } else if aria2_state == Aria2RuntimeState::PausedStream {
                (2, "Гибрид • Пауза (стрим)".to_string())
            } else if active_count > 0 {
                (1, "Гибрид • Активен".to_string())
            } else {
                (0, "Загрузки: Гибрид".to_string())
            }
        }
    };

    let mc = ui.global::<MiniConsoleState>();
    mc.set_dl_engine_state(dl_state);
    mc.set_dl_engine_label(SharedString::from(dl_label));

    let wake_active = ctrl.downloads.update_wake_lock(cfg.wake_lock_enabled);
    ui.global::<PlatformCapsState>()
        .set_android_fg_active(is_android_foreground_service_active());

    let rows: Vec<DownloadItemRow> = records
        .iter()
        .map(|r| {
            let status_label = match r.status {
                DownloadStatus::Queued => "В очереди",
                DownloadStatus::Downloading => "Загрузка",
                DownloadStatus::Paused => "Пауза",
                DownloadStatus::PausedStream => "Пауза (стрим)",
                DownloadStatus::Completed => "✓ На диске",
                DownloadStatus::Error => "Ошибка",
            };
            DownloadItemRow {
                id: SharedString::from(r.id.as_str()),
                torrent_hash: SharedString::from(r.torrent_hash.as_str()),
                title: SharedString::from(r.torrent_title.as_str()),
                file_name: SharedString::from(r.file_name.as_str()),
                save_path: SharedString::from(r.save_path.as_str()),
                size_text: SharedString::from(if r.size_bytes > 0 {
                    format!(
                        "{} / {}",
                        format_bytes(r.downloaded_bytes),
                        format_bytes(r.size_bytes)
                    )
                } else {
                    format_bytes(r.downloaded_bytes)
                }),
                speed_text: SharedString::from(if r.speed_bps > 0 {
                    format_speed(r.speed_bps)
                } else {
                    String::new()
                }),
                status: SharedString::from(r.status.as_str()),
                status_label: SharedString::from(status_label),
                backend_label: SharedString::from(match r.backend {
                    DownloadBackendKind::Aria2 => "aria2c",
                    DownloadBackendKind::Hybrid => "Гибрид",
                    DownloadBackendKind::Matrix => "MatriX",
                }),
                progress: (r.progress_pct() / 100.0).clamp(0.0, 1.0),
                watched: r.watched,
                error_text: SharedString::from(r.error_message.as_str()),
            }
        })
        .collect();

    let downloading_count = records
        .iter()
        .filter(|r| r.status == DownloadStatus::Downloading)
        .count() as i32;
    let queued_count = records
        .iter()
        .filter(|r| r.status == DownloadStatus::Queued)
        .count() as i32;
    let queue_summary = format!("{downloading_count} активн., {queued_count} в очереди");
    let speed_limit_index = match cfg.speed_limit_mbps {
        5 => 1,
        10 => 2,
        20 => 3,
        _ => 0,
    };
    let parallel_index = (cfg.aria2_parallel.clamp(1, 3) - 1) as i32;

    let dl_dir = ctrl
        .downloads
        .effective_downloads_dir(&cfg, &ctrl.storage.paths.downloads_dir);

    let ds = ui.global::<DownloadsState>();
    ds.set_backend_index(effective_backend.as_index());
    ds.set_aria2_installed(aria2_bin.is_some());
    ds.set_aria2_path_hint(SharedString::from(
        aria2_bin
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "Не найден (поместите в UserData/modules/aria2/ или выберите)".into()),
    ));
    ds.set_aria2_parallel(cfg.aria2_parallel as i32);
    ds.set_parallel_index(parallel_index);
    ds.set_speed_limit_mbps(cfg.speed_limit_mbps as i32);
    ds.set_speed_limit_index(speed_limit_index);
    ds.set_queue_summary_text(SharedString::from(queue_summary));
    ds.set_aria2_seed_zero(cfg.aria2_seed_time_zero);
    ds.set_aria2_file_alloc_trunc(cfg.aria2_file_alloc_trunc);
    ds.set_aria2_dht_pex(cfg.aria2_dht_pex);
    ds.set_aria2_auto_pause(cfg.aria2_auto_pause_on_play);
    ds.set_aria2_fallback_matrix(cfg.aria2_fallback_matrix);
    ds.set_wake_lock_enabled(cfg.wake_lock_enabled);
    ds.set_wake_lock_active(wake_active);
    ds.set_refresh_lan_on_wake(cfg.refresh_lan_on_wake);
    ds.set_check_matrix_releases_on_start(cfg.check_matrix_releases_on_start);
    ds.set_downloads_dir(SharedString::from(dl_dir.display().to_string()));
    ds.set_free_space_text(SharedString::from(format_bytes(usage.free_disk_bytes)));
    ds.set_active_count(active_count);
    ds.set_total_count(records.len() as i32);
    ds.set_size_downloads_text(SharedString::from(format_bytes(usage.downloads_bytes)));
    ds.set_size_watched_text(SharedString::from(format_bytes(usage.watched_downloads_bytes)));
    ds.set_size_posters_text(SharedString::from(format_bytes(usage.posters_bytes)));
    ds.set_size_ts_cache_text(SharedString::from(format_bytes(usage.ts_cache_bytes)));
    ds.set_size_backups_text(SharedString::from(format_bytes(usage.backups_bytes)));
    ds.set_items(ModelRc::new(VecModel::from(rows)));
}

pub fn open_local_downloaded_file(
    ctrl: &Arc<AppController>,
    weak: &torrserver_ui::slint::Weak<MainWindow>,
    save_path: String,
) {
    let p = PathBuf::from(&save_path);
    if !p.is_file() {
        show_toast(&ctrl.runtime, weak, "Локальный файл не найден на диске.");
        return;
    }
    let title = p
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("video")
        .to_string();
    let settings = ctrl.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let player_exe = ctrl.engine.resolve_selected_player_exe(&settings.player);
    let args = settings.player.custom_args.clone();
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak.clone();
    ctrl.runtime.spawn_blocking(move || {
        match launch_video_player_with_title(player_exe.as_deref(), &args, &save_path, Some(&title))
        {
            Ok(()) => {
                // Mark matching offline record as watched so Storage Manager can clean it up later.
                if let Ok(mut list) = c_bg.downloads.records.lock() {
                    if let Some(rec) = list.iter_mut().find(|r| r.save_path == save_path) {
                        rec.watched = true;
                        let _ = c_bg.db.upsert_offline_download(rec);
                    }
                }
                show_toast(&c_bg.runtime, &w_bg, format!("Офлайн-просмотр: {title}"));
            }
            Err(err) => show_toast(&c_bg.runtime, &w_bg, format!("Ошибка плеера: {err}")),
        }
    });
}
