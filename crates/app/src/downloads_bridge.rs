use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::{format_bytes, DownloadBackendKind, DownloadStatus};
use torrserver_infra::{
    clear_poster_cache, delete_watched_downloads, download_aria2_binary_with_proxy,
};
use torrserver_platform::{
    open_directory_in_file_manager, pick_directory, pick_executable_file, reveal_in_file_manager,
    to_portable_path, PlatformCapabilities,
};
use torrserver_ui::slint::{self, ComponentHandle};
use torrserver_ui::{DetailsState, DownloadsState, MainWindow, MiniConsoleState};

pub use crate::downloads_state::DownloadsContext;
pub use crate::downloads_ui::{open_local_downloaded_file, sync_downloads_ui};
use crate::downloads_series::{
    handle_confirm_series_download, handle_pause_all_downloads, handle_resume_all_downloads,
    handle_save_all_files_offline, handle_save_torrent_offline,
};
use crate::downloads_worker::{
    pump_download_queue, queue_or_open_file_offline, refresh_storage_usage_async,
};
use crate::engine_bridge::re_render_torrents_from_cache;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn notify_playback_started(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let auto_pause = ctrl
        .settings
        .lock()
        .map(|s| s.downloads.aria2_auto_pause_on_play)
        .unwrap_or(true);
    if !auto_pause {
        return;
    }
    let c = Arc::clone(ctrl);
    let w = weak.clone();
    ctrl.runtime.spawn(async move {
        c.downloads.aria2.pause_for_playback(true).await;
        if let Ok(mut list) = c.downloads.records.lock() {
            for rec in list.iter_mut() {
                if rec.backend == DownloadBackendKind::Aria2 {
                    if rec.status == DownloadStatus::Downloading {
                        rec.status = DownloadStatus::PausedStream;
                        rec.speed_bps = 0;
                    } else if rec.status == DownloadStatus::Seeding {
                        rec.upload_speed_bps = 0;
                    }
                }
            }
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w.upgrade() {
                sync_downloads_ui(&c, &win);
            }
        });
    });
}

pub fn wire_downloads_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ds = ui.global::<DownloadsState>();
    let mc = ui.global::<MiniConsoleState>();
    let det = ui.global::<DetailsState>();

    {
        let w = ui.as_weak();
        mc.on_open_downloads_tab(move || {
            if let Some(win) = w.upgrade() {
                win.set_active_tab(2);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        mc.on_toggle_download_backend(move || {
            if !PlatformCapabilities::current().supports_aria2 {
                return;
            }
            let next = c.mutate_settings(|s| s.downloads.backend = s.downloads.backend.toggle());
            let label = match next.downloads.backend {
                DownloadBackendKind::Aria2 => "Движок загрузок: aria2c",
                DownloadBackendKind::Hybrid => "Движок загрузок: Гибрид (MatriX + aria2c)",
                DownloadBackendKind::Matrix => "Движок загрузок: MatriX",
            };
            show_toast(&c.runtime, &w, label);
            if let Some(win) = w.upgrade() {
                sync_downloads_ui(&c, &win);
            }
            pump_download_queue(&c, w.clone());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        det.on_save_torrent_offline(move |hash| {
            handle_save_torrent_offline(&c, w.clone(), hash.to_string());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        det.on_save_all_files_offline(move |hash| {
            handle_save_all_files_offline(&c, w.clone(), hash.to_string());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        det.on_save_file_offline(move |hash, file_id, file_name| {
            queue_or_open_file_offline(&c, w.clone(), hash.to_string(), file_id, file_name.to_string());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_confirm_series_download(move |choice| {
            handle_confirm_series_download(&c, w.clone(), choice);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_pause_all_downloads(move || handle_pause_all_downloads(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_resume_all_downloads(move || handle_resume_all_downloads(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_set_backend(move |idx| {
            let kind = DownloadBackendKind::from_index(idx);
            c.mutate_settings(|s| s.downloads.backend = kind);
            if let Some(win) = w.upgrade() {
                sync_downloads_ui(&c, &win);
            }
            pump_download_queue(&c, w.clone());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_set_speed_limit(move |mbps| {
            let lim = mbps.max(0) as u32;
            c.downloads.speed_limit_mbps.store(lim, Ordering::Relaxed);
            let next = c.mutate_settings(|s| s.downloads.speed_limit_mbps = lim);
            let aria2 = c.downloads.aria2.clone();
            let up_lim = next.downloads.aria2_upload_limit_mbps;
            let par = next.downloads.aria2_parallel;
            c.runtime.spawn(async move {
                let _ = aria2.apply_live_options(lim, up_lim, par).await;
            });
            if let Some(win) = w.upgrade() {
                sync_downloads_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_set_aria2_parallel(move |par| {
            let clamped = par.clamp(1, 3) as u8;
            let next = c.mutate_settings(|s| s.downloads.aria2_parallel = clamped);
            let aria2 = c.downloads.aria2.clone();
            let lim = next.downloads.speed_limit_mbps;
            let up_lim = next.downloads.aria2_upload_limit_mbps;
            c.runtime.spawn(async move {
                let _ = aria2.apply_live_options(lim, up_lim, clamped).await;
            });
            if let Some(win) = w.upgrade() {
                sync_downloads_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_toggle_download_option(move |opt| {
            c.mutate_settings(|s| match opt {
                0 => s.downloads.aria2_seed_time_zero = !s.downloads.aria2_seed_time_zero,
                1 => s.downloads.aria2_file_alloc_trunc = !s.downloads.aria2_file_alloc_trunc,
                2 => s.downloads.aria2_dht_pex = !s.downloads.aria2_dht_pex,
                3 => s.downloads.aria2_auto_pause_on_play = !s.downloads.aria2_auto_pause_on_play,
                4 => s.downloads.aria2_fallback_matrix = !s.downloads.aria2_fallback_matrix,
                5 => s.downloads.wake_lock_enabled = !s.downloads.wake_lock_enabled,
                6 => s.downloads.refresh_lan_on_wake = !s.downloads.refresh_lan_on_wake,
                7 => {
                    s.downloads.check_matrix_releases_on_start =
                        !s.downloads.check_matrix_releases_on_start
                }
                _ => {}
            });
            if let Some(win) = w.upgrade() {
                sync_downloads_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_pick_downloads_dir(move || {
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                if let Some(dir) = pick_directory() {
                    let portable = to_portable_path(&c_bg.storage.paths.app_root(), &dir);
                    c_bg.mutate_settings(|s| {
                        s.downloads.custom_downloads_dir = portable;
                    });
                    refresh_storage_usage_async(&c_bg, w_bg);
                }
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_open_downloads_dir(move || {
            let dl_cfg = c.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
            let dir = c.downloads.effective_downloads_dir(&dl_cfg, &c.storage.paths.downloads_dir);
            let (c_bg, w_bg) = (Arc::clone(&c), w.clone());
            c.runtime.spawn_blocking(move || {
                if let Err(err) = open_directory_in_file_manager(&dir) {
                    show_toast(&c_bg.runtime, &w_bg, err);
                }
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_pick_aria2_binary(move || {
            let (c_bg, w_bg) = (Arc::clone(&c), w.clone());
            c.runtime.spawn_blocking(move || {
                if let Some(bin) = pick_executable_file() {
                    let portable = to_portable_path(&c_bg.storage.paths.app_root(), &bin);
                    c_bg.mutate_settings(|s| s.downloads.aria2_custom_path = portable);
                    show_toast(&c_bg.runtime, &w_bg, format!("aria2c выбран: {}", bin.display()));
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = w_bg.upgrade() { sync_downloads_ui(&c_bg, &win); }
                    });
                }
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_download_aria2_binary(move || {
            if let Some(win) = w.upgrade() { win.global::<DownloadsState>().set_aria2_downloading(true); }
            show_toast(&c.runtime, &w, "Скачивание aria2c (Win64) с GitHub Releases...");
            let (c_bg, w_bg) = (Arc::clone(&c), w.clone());
            c.runtime.spawn(async move {
                let proxy = crate::vpn_bridge::resolve_active_vpn_socks5h(&c_bg);
                match download_aria2_binary_with_proxy(&c_bg.storage.paths.aria2_dir, proxy.as_deref()).await {
                    Ok(bin_path) => {
                        c_bg.mutate_settings(|s| s.downloads.aria2_custom_path.clear());
                        c_bg.logger.info(format!("Downloaded aria2c binary to {}", bin_path.display()));
                        show_toast(&c_bg.runtime, &w_bg, "✓ aria2c установлен в UserData/modules/aria2!");
                    }
                    Err(err) => {
                        c_bg.logger.warn(format!("aria2c download failed: {err}"));
                        show_toast(&c_bg.runtime, &w_bg, format!("Ошибка загрузки aria2c: {err}"));
                    }
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        win.global::<DownloadsState>().set_aria2_downloading(false);
                        sync_downloads_ui(&c_bg, &win);
                    }
                });
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_rescan_aria2(move || {
            if let Some(win) = w.upgrade() { sync_downloads_ui(&c, &win); }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_pause_download(move |id| {
            let id_str = id.to_string();
            if let Ok(flags) = c.downloads.cancel_pause.lock() {
                if let Some((_, pause)) = flags.get(&id_str) { pause.store(true, Ordering::Relaxed); }
            }
            if let Ok(mut list) = c.downloads.records.lock() {
                if let Some(rec) = list.iter_mut().find(|r| r.id == id_str) {
                    rec.status = DownloadStatus::Paused;
                    rec.speed_bps = 0;
                    let _ = c.db.upsert_offline_download(rec);
                }
            }
            if let Some(gid) = c.downloads.aria2_gids.lock().ok().and_then(|g| g.get(&id_str).cloned()) {
                let aria2 = c.downloads.aria2.clone();
                c.runtime.spawn(async move { let _ = aria2.pause_task(&gid).await; });
            }
            if let Some(win) = w.upgrade() { sync_downloads_ui(&c, &win); }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_resume_download(move |id| {
            let id_str = id.to_string();
            crate::downloads_aria2::clear_fallback_mark(&id_str);
            let existing_gid = c.downloads.aria2_gids.lock().ok().and_then(|g| g.get(&id_str).cloned());
            let mut resumed_live_aria2 = false;
            if let Ok(mut list) = c.downloads.records.lock() {
                if let Some(rec) = list.iter_mut().find(|r| r.id == id_str) {
                    rec.error_message.clear();
                    if rec.backend == DownloadBackendKind::Aria2 && existing_gid.is_some() {
                        rec.status = DownloadStatus::Downloading;
                        resumed_live_aria2 = true;
                    } else {
                        rec.status = DownloadStatus::Queued;
                    }
                    let _ = c.db.upsert_offline_download(rec);
                }
            }
            let aria2 = c.downloads.aria2.clone();
            c.runtime.spawn(async move {
                aria2.pause_for_playback(false).await;
                if let Some(gid) = existing_gid.filter(|_| resumed_live_aria2) {
                    let _ = aria2.unpause_task(&gid).await;
                }
            });
            if let Some(win) = w.upgrade() { sync_downloads_ui(&c, &win); }
            if !resumed_live_aria2 { pump_download_queue(&c, w.clone()); }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_cancel_download(move |id| {
            let id_str = id.to_string();
            crate::downloads_aria2::clear_fallback_mark(&id_str);
            if let Ok(flags) = c.downloads.cancel_pause.lock() {
                if let Some((cancel, _)) = flags.get(&id_str) { cancel.store(true, Ordering::Relaxed); }
            }
            let removed = {
                let mut list = c.downloads.records.lock().unwrap_or_else(|e| e.into_inner());
                list.iter().position(|r| r.id == id_str).map(|i| list.remove(i))
            };
            let gid = c.downloads.aria2_gids.lock().ok().and_then(|mut g| g.remove(&id_str));
            let (c_bg, w_bg) = (Arc::clone(&c), w.clone());
            c.runtime.spawn(async move {
                if let Some(rec) = removed {
                    let target = PathBuf::from(&rec.save_path);
                    let part = PathBuf::from(format!("{}.part", rec.save_path));
                    if let Some(g) = gid {
                        if rec.is_on_disk() {
                            c_bg.downloads.aria2.stop_seeding_task(&g).await;
                        } else {
                            c_bg.downloads.aria2.cancel_and_cleanup(&g, &target).await;
                        }
                    }
                    let _ = fs::remove_file(&part);
                    if !rec.is_on_disk() { let _ = fs::remove_file(&target); }
                    let _ = c_bg.db.delete_offline_download(&rec.id);
                    let c_lan = Arc::clone(&c_bg);
                    let _ = tokio::task::spawn_blocking(move || crate::lan_bridge_app::sync_lan_bridge_state(&c_lan)).await;
                }
                show_toast(&c_bg.runtime, &w_bg, "Загрузка отменена и временные файлы удалены.");
                pump_download_queue(&c_bg, w_bg.clone());
                refresh_storage_usage_async(&c_bg, w_bg.clone());
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        sync_downloads_ui(&c_bg, &win);
                        re_render_torrents_from_cache(&c_bg, &win);
                    }
                });
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_open_local_file(move |save_path| {
            open_local_downloaded_file(&c, &w, save_path.to_string());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_reveal_in_finder(move |save_path| {
            let p = PathBuf::from(save_path.as_str());
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                if let Err(err) = reveal_in_file_manager(&p) {
                    show_toast(&c_bg.runtime, &w_bg, err);
                }
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_refresh_storage_usage(move || refresh_storage_usage_async(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_clear_poster_cache(move || {
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || match clear_poster_cache(&c_bg.storage.paths) {
                Ok(freed) => {
                    show_toast(
                        &c_bg.runtime,
                        &w_bg,
                        format!("Кеш постеров очищен (освобождено {})", format_bytes(freed)),
                    );
                    let c_ui = Arc::clone(&c_bg);
                    let w_ui = w_bg.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        crate::poster_sync::clear_card_poster_cache();
                        c_ui.details.clear_card_ratings();
                        if let Some(win) = w_ui.upgrade() {
                            re_render_torrents_from_cache(&c_ui, &win);
                        }
                    });
                    refresh_storage_usage_async(&c_bg, w_bg);
                }
                Err(err) => show_toast(&c_bg.runtime, &w_bg, err),
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_clear_watched_downloads(move || {
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let snapshot = c_bg
                    .downloads
                    .records
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();
                let (removed_ids, freed) = delete_watched_downloads(&snapshot);
                if let Ok(mut list) = c_bg.downloads.records.lock() {
                    list.retain(|r| !removed_ids.contains(&r.id));
                }
                for id in &removed_ids {
                    let _ = c_bg.db.delete_offline_download(id);
                    if let Some(gid) = c_bg
                        .downloads
                        .aria2_gids
                        .lock()
                        .ok()
                        .and_then(|mut m| m.remove(id))
                    {
                        let aria2 = c_bg.downloads.aria2.clone();
                        c_bg.runtime.spawn(async move {
                            aria2.stop_seeding_task(&gid).await;
                        });
                    }
                }
                crate::lan_bridge_app::sync_lan_bridge_state(&c_bg);
                show_toast(
                    &c_bg.runtime,
                    &w_bg,
                    format!(
                        "Удалено просмотренных загрузок: {} ({})",
                        removed_ids.len(),
                        format_bytes(freed)
                    ),
                );
                refresh_storage_usage_async(&c_bg, w_bg);
            });
        });
    }
    crate::lan_bridge_app::wire_lan_and_seeding_callbacks(ctrl, ui);
}
