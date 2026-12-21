use std::path::PathBuf;
use std::sync::Arc;
use torrserver_core::{
    format_bytes, format_speed, DownloadBackendKind, DownloadStatus, OfflineTrafficStats,
};
use torrserver_infra::Aria2RuntimeState;
use torrserver_platform::{
    is_android_foreground_service_active, launch_video_player_with_title,
    open_directory_in_file_manager, PlatformCapabilities,
};
use torrserver_rqbit::{is_engine_compiled, RqbitRuntimeState};
use torrserver_ui::slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    DownloadItemRow, DownloadsState, MainWindow, MiniConsoleState, PlatformCapsState,
    StorageCategoryRow,
};

use crate::downloads_state::record_path_exists;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn sync_downloads_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let (cfg, engine_port) = ctrl
        .settings
        .lock()
        .map(|s| (s.downloads.clone(), s.engine.port))
        .unwrap_or_else(|_| (Default::default(), 8090));
    let caps = PlatformCapabilities::current();
    let effective_backend = if caps.supports_aria2 {
        cfg.backend
    } else {
        match cfg.backend {
            DownloadBackendKind::Aria2 => DownloadBackendKind::Hybrid,
            other => other,
        }
    };

    let records = ctrl.downloads.records.lock().map(|g| g.clone()).unwrap_or_default();
    let selected_set = ctrl.downloads.selected_ids.lock().map(|g| g.clone()).unwrap_or_default();
    let usage = ctrl.downloads.storage_usage.lock().map(|g| g.clone()).unwrap_or_default();

    let active_count = records
        .iter()
        .filter(|r| matches!(r.status, DownloadStatus::Downloading | DownloadStatus::Queued))
        .count() as i32;
    let video_seeding_count = records
        .iter()
        .filter(|r| r.status == DownloadStatus::Seeding)
        .count() as i32;
    let music_seeding_count = ctrl
        .downloads
        .music_seeding_tasks
        .lock()
        .map(|m| m.len() as i32)
        .unwrap_or(0);
    let seeding_count = video_seeding_count + music_seeding_count;

    let rq_snap = ctrl.downloads.rqbit.runtime_snapshot();
    let total_speed_bps: u64 = records
        .iter()
        .filter(|r| r.status == DownloadStatus::Downloading)
        .map(|r| r.speed_bps)
        .sum::<u64>()
        .max(rq_snap.live_down_bps);
    let p2p_live_down_bps: u64 = records
        .iter()
        .filter(|r| {
            matches!(
                r.backend,
                DownloadBackendKind::Aria2 | DownloadBackendKind::Rqbit | DownloadBackendKind::Hybrid
            ) && r.status == DownloadStatus::Downloading
        })
        .map(|r| r.speed_bps)
        .sum::<u64>()
        .max(rq_snap.live_down_bps);
    let p2p_live_up_bps: u64 = records
        .iter()
        .filter(|r| {
            matches!(
                r.backend,
                DownloadBackendKind::Aria2 | DownloadBackendKind::Rqbit | DownloadBackendKind::Hybrid
            ) && matches!(r.status, DownloadStatus::Downloading | DownloadStatus::Seeding)
        })
        .map(|r| r.upload_speed_bps)
        .sum::<u64>()
        .max(rq_snap.live_up_bps);

    let (tot_dl, tot_ul) = ctrl.downloads.aria2_traffic_totals();
    let traffic = OfflineTrafficStats {
        total_downloaded_bytes: tot_dl,
        total_uploaded_bytes: tot_ul,
        active_seeding_count: seeding_count.max(0) as u32,
        live_down_bps: p2p_live_down_bps,
        live_up_bps: p2p_live_up_bps,
    };

    let aria2_bin = ctrl.downloads.aria2.locate_binary(&cfg.aria2_custom_path);
    let aria2_state = ctrl.downloads.aria2.runtime_state(&cfg.aria2_custom_path);
    let rqbit_ok = is_engine_compiled();

    let (dl_state, dl_label) = match effective_backend {
        DownloadBackendKind::Rqbit => match rq_snap.state {
            RqbitRuntimeState::Disabled => (3, "rqbit • Нет rqbit.exe".to_string()),
            RqbitRuntimeState::PausedForStream => (2, "rqbit • Пауза (стрим)".to_string()),
            RqbitRuntimeState::Starting => (1, "rqbit • Запуск…".to_string()),
            RqbitRuntimeState::Active => {
                if rq_snap.live_down_bps > 0 && rq_snap.live_up_bps > 0 {
                    (
                        1,
                        format!(
                            "rqbit • ↓ {} / ↑ {}",
                            format_speed(rq_snap.live_down_bps),
                            format_speed(rq_snap.live_up_bps)
                        ),
                    )
                } else if rq_snap.live_down_bps > 0 {
                    (1, format!("rqbit • ↓ {}", format_speed(rq_snap.live_down_bps)))
                } else if rq_snap.live_up_bps > 0 {
                    (1, format!("rqbit • ↑ {}", format_speed(rq_snap.live_up_bps)))
                } else if seeding_count > 0 {
                    (1, format!("rqbit • Раздач: {seeding_count}"))
                } else {
                    (1, "rqbit • Активен".to_string())
                }
            }
            RqbitRuntimeState::Sleeping => (0, "rqbit • Спит".to_string()),
        },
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
                } else if p2p_live_up_bps > 0 {
                    (1, format!("aria2c • ↑ {}", format_speed(p2p_live_up_bps)))
                } else if seeding_count > 0 {
                    (1, format!("aria2c • Раздач: {seeding_count}"))
                } else {
                    (1, "aria2c • Активен".to_string())
                }
            }
            Aria2RuntimeState::Sleeping => (0, "aria2c • Спит".to_string()),
        },
        DownloadBackendKind::Hybrid => {
            if (rqbit_ok && rq_snap.state == RqbitRuntimeState::PausedForStream)
                || aria2_state == Aria2RuntimeState::PausedStream
            {
                (2, "Гибрид • Пауза (стрим)".to_string())
            } else if rq_snap.live_down_bps > 0 || total_speed_bps > 0 {
                (1, format!("Гибрид • ↓ {}", format_speed(total_speed_bps)))
            } else if p2p_live_up_bps > 0 {
                (1, format!("Гибрид • ↑ {}", format_speed(p2p_live_up_bps)))
            } else if rqbit_ok && rq_snap.state == RqbitRuntimeState::Starting {
                (1, "Гибрид • Запуск…".to_string())
            } else if active_count > 0 || seeding_count > 0 || rq_snap.state == RqbitRuntimeState::Active {
                (1, "Гибрид • librqbit".to_string())
            } else if !rqbit_ok && aria2_bin.is_none() {
                (2, "Гибрид (только MatriX)".to_string())
            } else {
                (0, "Гибрид • Спит".to_string())
            }
        }
    };

    let rqbit_status_hint = match rq_snap.state {
        RqbitRuntimeState::Sleeping => "Спит (0 МБ ОЗУ)".to_string(),
        RqbitRuntimeState::Starting => "Запуск сессии…".to_string(),
        RqbitRuntimeState::PausedForStream => "Пауза (идёт просмотр видео)".to_string(),
        RqbitRuntimeState::Disabled => "rqbit.exe не найден (работает MatriX)".to_string(),
        RqbitRuntimeState::Active => format!(
            "Активен • загрузок: {}, раздач: {} (порт {})",
            rq_snap.active_downloads, rq_snap.active_seeding, cfg.rqbit_bt_port
        ),
    };

    let lan_running = ctrl.downloads.lan_bridge.is_running();
    let lan_base_url = ctrl.downloads.lan_bridge.build_base_url();
    let lan_m3u_url = format!("{lan_base_url}/offline.m3u");
    let dl_engine_active = rq_snap.state == RqbitRuntimeState::Active
        || rq_snap.state == RqbitRuntimeState::Starting
        || aria2_state == Aria2RuntimeState::Active
        || active_count > 0
        || seeding_count > 0;

    let mc = ui.global::<MiniConsoleState>();
    mc.set_dl_engine_state(dl_state);
    mc.set_dl_engine_label(SharedString::from(dl_label));
    mc.set_dl_engine_active(dl_engine_active);
    mc.set_lan_bridge_enabled(cfg.lan_bridge_enabled);
    mc.set_lan_bridge_active(cfg.lan_bridge_enabled && lan_running);
    if let Some(live_host) = lan_base_url
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .split(':')
        .next()
        .filter(|h| !h.is_empty() && *h != "127.0.0.1")
    {
        let eng_port = if engine_port == 0 { 8090 } else { engine_port };
        let bridge_port = if cfg.lan_bridge_port < 1024 {
            8091
        } else {
            cfg.lan_bridge_port
        };
        let matrix_short = format!("{live_host}:{eng_port}");
        mc.set_matrix_lan_ip_short(SharedString::from(matrix_short.as_str()));
        if cfg.lan_bridge_enabled && lan_running {
            mc.set_lan_ip_short(SharedString::from(format!("{live_host}:{bridge_port}")));
        } else {
            mc.set_lan_ip_short(SharedString::from(matrix_short.as_str()));
        }
        ui.set_lan_endpoint_url(SharedString::from(format!("http://{live_host}:{eng_port}")));
    }

    let wake_active = ctrl.downloads.update_wake_lock(cfg.wake_lock_enabled);
    let p_caps = ui.global::<PlatformCapsState>();
    if p_caps.get_preview_mode() == 0 {
        p_caps.set_android_fg_active(is_android_foreground_service_active());
    }

    let active_filter = ctrl
        .downloads
        .active_filter
        .load(std::sync::atomic::Ordering::Relaxed)
        .clamp(0, 4);
    let dl_all_count = records.len() as i32;
    let dl_active_count = records
        .iter()
        .filter(|r| {
            matches!(
                r.status,
                DownloadStatus::Downloading
                    | DownloadStatus::Queued
                    | DownloadStatus::Paused
                    | DownloadStatus::PausedStream
                    | DownloadStatus::Error
            )
        })
        .count() as i32;
    let dl_done_count = records.iter().filter(|r| r.is_on_disk()).count() as i32;
    let watched_count = records
        .iter()
        .filter(|r| r.is_on_disk() && r.watched)
        .count() as i32;

    let rows: Vec<DownloadItemRow> = records
        .iter()
        .filter(|r| match active_filter {
            1 => matches!(
                r.status,
                DownloadStatus::Downloading
                    | DownloadStatus::Queued
                    | DownloadStatus::Paused
                    | DownloadStatus::PausedStream
                    | DownloadStatus::Error
            ),
            2 => r.status == DownloadStatus::Seeding,
            3 => r.is_on_disk(),
            4 => r.is_on_disk() && r.watched,
            _ => true,
        })
        .enumerate()
        .map(|(idx, r)| {
            let status_label = match r.status {
                DownloadStatus::Queued => "В очереди",
                DownloadStatus::Downloading => "Загрузка",
                DownloadStatus::Paused => "Пауза",
                DownloadStatus::PausedStream => "Пауза (стрим)",
                DownloadStatus::Seeding => "На диске • Раздаётся",
                DownloadStatus::Completed => "На диске",
                DownloadStatus::Error => "Ошибка",
            };
            let has_up = r.uploaded_bytes > 0 || r.status == DownloadStatus::Seeding;
            let uploaded_text = if has_up { format_bytes(r.uploaded_bytes) } else { String::new() };
            let upload_speed_text = if r.upload_speed_bps > 0 { format_speed(r.upload_speed_bps) } else { String::new() };
            let ratio_text = if has_up { format!("{:.2}", r.ratio()) } else { String::new() };
            let can_seed = (rqbit_ok || (caps.supports_aria2 && aria2_bin.is_some()))
                && r.is_on_disk() && !r.torrent_hash.trim().is_empty() && record_path_exists(r);
            let source_label = if r.source_label.trim().is_empty() {
                if r.torrent_hash.is_empty() { "Локальный" } else { "Трекер" }
            } else { r.source_label.as_str() };
            let pct = r.progress_pct();
            let ready = torrserver_core::is_ready_to_stream(r.is_on_disk(), r.sequential, pct, r.downloaded_bytes);
            DownloadItemRow {
                id: SharedString::from(r.id.as_str()),
                torrent_hash: SharedString::from(r.torrent_hash.as_str()),
                title: SharedString::from(r.torrent_title.as_str()),
                file_name: SharedString::from(r.file_name.as_str()),
                save_path: SharedString::from(r.save_path.as_str()),
                size_text: SharedString::from(if r.size_bytes > 0 {
                    format!("{} / {}", format_bytes(r.downloaded_bytes), format_bytes(r.size_bytes))
                } else { format_bytes(r.downloaded_bytes) }),
                speed_text: SharedString::from(if r.speed_bps > 0 { format_speed(r.speed_bps) } else { String::new() }),
                uploaded_text: SharedString::from(uploaded_text),
                upload_speed_text: SharedString::from(upload_speed_text),
                ratio_text: SharedString::from(ratio_text),
                status: SharedString::from(r.status.as_str()),
                status_label: SharedString::from(status_label),
                backend_label: SharedString::from(match r.backend {
                    DownloadBackendKind::Rqbit => "librqbit",
                    DownloadBackendKind::Aria2 => "aria2c",
                    DownloadBackendKind::Hybrid => "Гибрид",
                    DownloadBackendKind::Matrix => "MatriX",
                }),
                progress: (pct / 100.0).clamp(0.0, 1.0),
                watched: r.watched,
                can_seed,
                error_text: SharedString::from(r.error_message.as_str()),
                source_label: SharedString::from(source_label),
                blake3_ok: !r.blake3_hex.trim().is_empty(),
                quarantine: torrserver_core::is_quarantine_filename(&r.file_name),
                ready_to_stream: ready,
                sequential: r.sequential,
                priority_rank: (idx + 1) as i32,
                selected: selected_set.contains(&r.id),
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
    let queue_summary = if seeding_count > 0 {
        format!("{downloading_count} активн., {queued_count} в очереди, {seeding_count} раздаётся")
    } else {
        format!("{downloading_count} активн., {queued_count} в очереди")
    };
    let speed_limit_index = match cfg.speed_limit_mbps { 5 => 1, 10 => 2, 20 => 3, _ => 0 };
    let upload_limit_index = match cfg.aria2_upload_limit_mbps { 1 => 1, 2 => 2, 5 => 3, 10 => 4, _ => 0 };
    let parallel_index = (cfg.aria2_parallel.clamp(1, 3) - 1) as i32;
    let dl_dir = ctrl.downloads.effective_downloads_dir(&cfg, &ctrl.storage.paths.downloads_dir);

    let storage_total_bytes: u64 = usage.categories.iter().map(|c| c.bytes).sum();
    let cat_rows: Vec<StorageCategoryRow> = usage
        .categories
        .iter()
        .map(|c| StorageCategoryRow {
            id: SharedString::from(c.id.as_str()),
            title: SharedString::from(c.title.as_str()),
            detail: SharedString::from(c.description.as_str()),
            size_text: SharedString::from(format_bytes(c.bytes)),
            can_clear: c.can_clear,
            clear_label: SharedString::from(c.clear_label.as_str()),
            tone: c.tone as i32,
        })
        .collect();

    let ds = ui.global::<DownloadsState>();
    ds.set_backend_index(effective_backend.as_platform_index(caps.supports_aria2));
    ds.set_rqbit_available(rqbit_ok);
    ds.set_rqbit_status_hint(SharedString::from(rqbit_status_hint));
    ds.set_seeding_enabled(cfg.seeding_enabled);
    ds.set_seeding_wifi_only(cfg.seeding_wifi_only);
    ds.set_rqbit_upnp_enabled(cfg.rqbit_upnp_enabled);
    ds.set_rqbit_dht_pex_enabled(cfg.rqbit_dht_pex_enabled);
    ds.set_aria2_installed(aria2_bin.is_some());
    ds.set_aria2_path_hint(SharedString::from(
        aria2_bin
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "Не найден (опционально)".into()),
    ));
    ds.set_aria2_parallel(cfg.aria2_parallel as i32);
    ds.set_parallel_index(parallel_index);
    ds.set_speed_limit_mbps(cfg.speed_limit_mbps as i32);
    ds.set_speed_limit_index(speed_limit_index);
    ds.set_seeding_mode_index(cfg.aria2_seeding_mode.as_index());
    ds.set_upload_limit_index(upload_limit_index);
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
    ds.set_seeding_count(video_seeding_count);
    ds.set_music_seeding_count(music_seeding_count);
    ds.set_total_count(records.len() as i32);
    ds.set_active_dl_filter(active_filter);
    ds.set_dl_all_count(dl_all_count);
    ds.set_dl_active_count(dl_active_count);
    ds.set_dl_seeding_count(video_seeding_count);
    ds.set_dl_done_count(dl_done_count);
    ds.set_watched_count(watched_count);

    ds.set_stats_downloaded_text(SharedString::from(format_bytes(
        traffic.total_downloaded_bytes,
    )));
    ds.set_stats_uploaded_text(SharedString::from(format_bytes(
        traffic.total_uploaded_bytes,
    )));
    ds.set_stats_ratio_text(SharedString::from(format!("{:.2}", traffic.ratio())));
    ds.set_stats_live_down_text(SharedString::from(if traffic.live_down_bps > 0 {
        format_speed(traffic.live_down_bps)
    } else {
        String::new()
    }));
    ds.set_stats_live_up_text(SharedString::from(if traffic.live_up_bps > 0 {
        format_speed(traffic.live_up_bps)
    } else {
        String::new()
    }));

    ds.set_lan_bridge_enabled(cfg.lan_bridge_enabled);
    ds.set_lan_bridge_running(lan_running);
    ds.set_lan_bridge_url(SharedString::from(lan_base_url.as_str()));
    ds.set_lan_bridge_m3u_url(SharedString::from(lan_m3u_url));
    ds.set_lan_bridge_clients_hint(SharedString::from(
        ctrl.downloads.lan_bridge.client_status_hint(),
    ));
    ds.set_lan_bridge_expose_offline(cfg.lan_bridge_expose_offline_only);
    ds.set_lan_bridge_auto_mark_viewed(cfg.lan_bridge_auto_mark_viewed);
    crate::tv_cast_app::push_tv_cast_state_to_ui(ctrl, ui, &cfg, &lan_base_url);

    ds.set_size_downloads_text(SharedString::from(format_bytes(usage.downloads_bytes)));
    ds.set_size_watched_text(SharedString::from(format_bytes(usage.watched_downloads_bytes)));
    ds.set_size_posters_text(SharedString::from(format_bytes(usage.posters_bytes)));
    ds.set_size_ts_cache_text(SharedString::from(format_bytes(usage.ts_cache_bytes)));
    ds.set_size_backups_text(SharedString::from(format_bytes(usage.backups_bytes)));
    ds.set_storage_total_text(SharedString::from(format_bytes(storage_total_bytes)));
    ds.set_storage_categories(ModelRc::new(VecModel::from(cat_rows)));
    ds.set_selected_count(selected_set.len() as i32);
    ds.set_all_selected(!rows.is_empty() && rows.iter().all(|row| row.selected));
    ds.set_eco_contract_active(crate::downloads_eco::is_downloads_eco_active());
    ds.set_category_folders(cfg.category_folders);
    ds.set_quiet_schedule_enabled(cfg.quiet_schedule_enabled);
    ds.set_quiet_limit_mbps(cfg.quiet_limit_mbps as i32);
    ds.set_on_complete_action_index(cfg.on_complete_action.as_index());
    ds.set_items(ModelRc::new(VecModel::from(rows)));
    crate::downloads_inspector::sync_inspector_to_ui(ctrl, ui);
}

pub fn open_local_downloaded_file(
    ctrl: &Arc<AppController>,
    weak: &torrserver_ui::slint::Weak<MainWindow>,
    save_path: String,
) {
    let p = PathBuf::from(&save_path);
    if p.is_dir() {
        match open_directory_in_file_manager(&p) {
            Ok(()) => show_toast(&ctrl.runtime, weak, "Открыта папка загрузки"),
            Err(err) => show_toast(&ctrl.runtime, weak, err),
        }
        return;
    }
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
    if player_exe.is_none() && crate::simple_mode_bridge::maybe_prompt_macos_player(ctrl, weak, &title) {
        return;
    }
    let args = settings.player.custom_args.clone();
    let (c_bg, w_bg) = (Arc::clone(ctrl), weak.clone());
    ctrl.runtime.spawn_blocking(move || {
        match launch_video_player_with_title(player_exe.as_deref(), &args, &save_path, Some(&title)) {
            Ok(()) => {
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
