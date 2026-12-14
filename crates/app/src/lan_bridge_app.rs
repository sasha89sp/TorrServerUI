use chrono::Utc;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use torrserver_core::{
    DownloadBackendKind, DownloadStatus, OfflineDownloadRecord, SeedingMode, TorrentSort,
};
use torrserver_infra::{detect_network_endpoints, LanBridgeState, LanMusicEntry, LanOfflineEntry};
use torrserver_platform::{set_clipboard_text, PlatformCapabilities};
use torrserver_ui::slint::{self, ComponentHandle};
use torrserver_ui::{DownloadsState, MainWindow};

use crate::downloads_aria2::{poll_aria2_task_loop, update_record_and_ui};
use crate::downloads_bridge::sync_downloads_ui;
use crate::stage8_helpers::show_toast;
use crate::ui_sync::push_engine_settings_to_ui;
use crate::viewmodel::AppController;

/// Builds the latest snapshot of upstream MatriX settings and on-disk offline files for the LAN Bridge.
pub fn build_lan_bridge_state(ctrl: &AppController) -> LanBridgeState {
    let settings = ctrl.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let eng = &settings.engine;
    let dl = &settings.downloads;
    let endpoints = detect_network_endpoints(eng.port);

    let lan_ip = endpoints
        .lan_url
        .as_deref()
        .and_then(|u| u.strip_prefix("http://").or_else(|| u.strip_prefix("https://")))
        .and_then(|host_port| host_port.split(':').next())
        .filter(|ip| !ip.is_empty())
        .unwrap_or("127.0.0.1")
        .to_string();

    let auth_pass = ctrl
        .engine
        .basic_auth_pass
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let upstream_auth_header = LanBridgeState::basic_auth_header(&eng.basic_auth_user, &auth_pass);

    let (posters_by_hash, added_at_by_hash, viewed_by_hash) =
        crate::episode_sync::collect_lan_bridge_maps(ctrl);

    let records = ctrl
        .downloads
        .records
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let offline_files: Vec<LanOfflineEntry> = records
        .into_iter()
        .filter(|r| r.is_on_disk() && Path::new(&r.save_path).is_file())
        .map(|r| {
            let h_low = r.torrent_hash.to_ascii_lowercase();
            let poster_url = posters_by_hash.get(&h_low).cloned().unwrap_or_default();
            LanOfflineEntry {
                id: r.id,
                torrent_hash: r.torrent_hash,
                torrent_title: r.torrent_title,
                file_id: r.file_id,
                file_name: r.file_name,
                save_path: r.save_path,
                size_bytes: r.size_bytes.max(r.downloaded_bytes),
                poster_url,
                updated_at: r.updated_at,
            }
        })
        .collect();

    let music_files: Vec<LanMusicEntry> = ctrl
        .music
        .library
        .lock()
        .map(|list| {
            list.iter()
                .filter(|t| !t.saved_path.trim().is_empty() && Path::new(&t.saved_path).is_file())
                .map(|t| LanMusicEntry {
                    id: t.id.clone(),
                    title: t.title.clone(),
                    artist: t.artist.clone(),
                    save_path: t.saved_path.clone(),
                    size_bytes: t.file_size,
                })
                .collect()
        })
        .unwrap_or_default();

    let active_sort = ctrl.engine.active_sort.lock().map(|g| *g).unwrap_or(TorrentSort::Newest);
    LanBridgeState {
        upstream_url: eng.effective_base_url(),
        upstream_auth_header,
        lan_ip,
        port: if dl.lan_bridge_port < 1024 { 8091 } else { dl.lan_bridge_port },
        expose_offline_only: dl.lan_bridge_expose_offline_only,
        auto_mark_viewed: dl.lan_bridge_auto_mark_viewed,
        dlna_enabled: dl.dlna_server_enabled,
        active_sort,
        offline_files,
        music_files,
        viewed_by_hash,
        added_at_by_hash,
    }
}

pub fn sync_lan_bridge_state(ctrl: &AppController) {
    let state = build_lan_bridge_state(ctrl);
    ctrl.downloads.lan_bridge.update_state(state);
}

pub fn ensure_lan_bridge_listener(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let c_snap = Arc::clone(&c);
        let state = tokio::task::spawn_blocking(move || build_lan_bridge_state(&c_snap))
            .await
            .unwrap_or_default();
        c.downloads.lan_bridge.update_state(state);

        let (enabled, port, dlna_on, eng_port) = c
            .settings
            .lock()
            .map(|s| {
                (
                    s.downloads.lan_bridge_enabled,
                    s.downloads.lan_bridge_port,
                    s.downloads.dlna_server_enabled,
                    s.engine.port,
                )
            })
            .unwrap_or((true, 8091, true, 8090));

        match c
            .downloads
            .lan_bridge
            .sync_listener_with_dlna(enabled, port, dlna_on)
            .await
        {
            Ok(true) => {
                let url = c.downloads.lan_bridge.build_base_url();
                c.logger
                    .info(format!("Smart LAN Bridge active on {url} (M3U: {url}/all.m3u, DLNA={dlna_on})"));
            }
            Ok(false) => {
                c.logger.info("Smart LAN Bridge stopped");
            }
            Err(err) => {
                c.logger.warn(format!("Smart LAN Bridge warning: {err}"));
                show_toast(&c.runtime, &weak, err);
            }
        }

        let settings = c.settings.lock().map(|s| s.clone()).unwrap_or_default();
        let endpoints = detect_network_endpoints(eng_port);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                push_engine_settings_to_ui(&win, &settings, &endpoints);
                sync_downloads_ui(&c, &win);
            }
        });
    });
}

/// Resumes previously seeding tasks (`librqbit` or `aria2c`) on startup when global seeding is ON.
pub fn auto_resume_seeding_on_startup(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let dl_cfg = ctrl
        .settings
        .lock()
        .map(|s| s.downloads.clone())
        .unwrap_or_default();
    if !crate::downloads_rqbit::can_seed_automatically(&dl_cfg) {
        return;
    }
    let aria2_ok = PlatformCapabilities::current().supports_aria2
        && ctrl
            .downloads
            .aria2
            .locate_binary(&dl_cfg.aria2_custom_path)
            .is_some();
    let to_seed: Vec<OfflineDownloadRecord> = ctrl
        .downloads
        .records
        .lock()
        .map(|list| {
            list.iter()
                .filter(|r| {
                    r.status == DownloadStatus::Seeding && Path::new(&r.save_path).is_file()
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    for rec in to_seed {
        if rec.backend == DownloadBackendKind::Aria2 && aria2_ok {
            spawn_aria2_seeding(ctrl, weak.clone(), rec, false);
        } else if ctrl.downloads.rqbit.is_available() {
            crate::downloads_rqbit::spawn_rqbit_seeding_item(ctrl, weak.clone(), rec, false);
        }
    }
}

pub fn locate_cached_torrent_file(ctrl: &AppController, rec: &OfflineDownloadRecord) -> Option<PathBuf> {
    let h_low = rec.torrent_hash.trim().to_ascii_lowercase();
    let h_up = h_low.to_ascii_uppercase();
    let in_cache = ctrl.storage.paths.torrents_dir.join(format!("{h_low}.torrent"));
    if in_cache.is_file() {
        return Some(in_cache);
    }
    if let Some(parent) = Path::new(&rec.save_path).parent() {
        for name in [format!("{h_low}.torrent"), format!("{h_up}.torrent")] {
            let p = parent.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

pub fn spawn_aria2_seeding(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    mut rec: OfflineDownloadRecord,
    announce: bool,
) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        if !Path::new(&rec.save_path).is_file() {
            rec.status = DownloadStatus::Completed;
            rec.upload_speed_bps = 0;
            update_record_and_ui(&c, &weak, &rec, true);
            show_toast(&c.runtime, &weak, "Файл не найден на диске для раздачи.");
            return;
        }
        let dl_cfg = c.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
        let target_dir = PathBuf::from(&rec.save_path)
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| c.storage.paths.downloads_dir.clone());
        let cached_opt = locate_cached_torrent_file(&c, &rec);
        let magnet = build_magnet_with_trackers(&rec.torrent_hash, &rec.torrent_title);

        let gid = match c
            .downloads
            .aria2
            .add_seeding_task(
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
                rec.status = DownloadStatus::Completed;
                rec.upload_speed_bps = 0;
                update_record_and_ui(&c, &weak, &rec, true);
                if announce {
                    show_toast(&c.runtime, &weak, format!("Не удалось запустить раздачу: {err}"));
                }
                return;
            }
        };

        if let Ok(mut gids) = c.downloads.aria2_gids.lock() {
            gids.insert(rec.id.clone(), gid.clone());
        }
        rec.status = DownloadStatus::Seeding;
        rec.speed_bps = 0;
        rec.updated_at = Utc::now().timestamp();
        update_record_and_ui(&c, &weak, &rec, true);
        if announce {
            show_toast(&c.runtime, &weak, format!("Раздача запущена: {}", rec.file_name));
        }
        poll_aria2_task_loop(c, weak, rec, gid, false, true).await;
    });
}

pub fn stop_manual_seeding(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    rec_id: String,
    announce: bool,
) {
    let gid = ctrl
        .downloads
        .aria2_gids
        .lock()
        .ok()
        .and_then(|mut g| g.remove(&rec_id));
    let rq_tid = ctrl
        .downloads
        .rqbit_tasks
        .lock()
        .ok()
        .and_then(|mut g| g.remove(&rec_id))
        .map(|(tid, _)| tid);
    let mut updated_rec = None;
    if let Ok(mut list) = ctrl.downloads.records.lock() {
        if let Some(rec) = list.iter_mut().find(|r| r.id == rec_id) {
            rec.status = DownloadStatus::Completed;
            rec.upload_speed_bps = 0;
            rec.updated_at = Utc::now().timestamp();
            updated_rec = Some(rec.clone());
        }
    }
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        if let Some(tid) = rq_tid {
            let _ = c.downloads.rqbit.remove_task_keep_files(tid).await;
        }
        if let Some(g) = gid {
            c.downloads.aria2.stop_seeding_task(&g).await;
        }
        if let Some(rec) = updated_rec {
            let db = c.db.clone();
            let snap = rec.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let _ = db.upsert_offline_download(&snap);
            })
            .await;
            if announce {
                show_toast(&c.runtime, &weak, format!("Раздача остановлена: {}", rec.file_name));
            }
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                sync_downloads_ui(&c, &win);
            }
        });
    });
}

pub fn wire_lan_and_seeding_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ds = ui.global::<DownloadsState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_set_seeding_mode(move |idx| {
            let mode = SeedingMode::from_index(idx);
            c.mutate_settings(|s| {
                s.downloads.aria2_seeding_mode = mode;
                s.downloads.aria2_seed_time_zero = mode == SeedingMode::Off;
                if mode == SeedingMode::Off {
                    s.downloads.seeding_enabled = false;
                }
            });
            if mode == SeedingMode::Off {
                crate::downloads_rqbit::stop_all_seeding_now(&c, w.clone());
            }
            if let Some(win) = w.upgrade() {
                sync_downloads_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_set_upload_limit(move |mbps| {
            let up_lim = mbps.max(0) as u32;
            let next = c.mutate_settings(|s| s.downloads.aria2_upload_limit_mbps = up_lim);
            let aria2 = c.downloads.aria2.clone();
            let dl_lim = next.downloads.speed_limit_mbps;
            let par = next.downloads.aria2_parallel;
            c.downloads.rqbit.apply_live_limits(dl_lim, up_lim);
            c.runtime.spawn(async move {
                let _ = aria2.apply_live_options(dl_lim, up_lim, par).await;
            });
            if let Some(win) = w.upgrade() {
                sync_downloads_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_toggle_item_seeding(move |id| {
            let id_str = id.to_string();
            let target = c
                .downloads
                .records
                .lock()
                .ok()
                .and_then(|l| l.iter().find(|r| r.id == id_str).cloned());
            let Some(rec) = target else { return; };
            if rec.status == DownloadStatus::Seeding {
                stop_manual_seeding(&c, w.clone(), id_str, true);
            } else if rec.status == DownloadStatus::Completed {
                let dl_cfg = c.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
                let use_aria2 = rec.backend == DownloadBackendKind::Aria2
                    && PlatformCapabilities::current().supports_aria2
                    && c.downloads.aria2.locate_binary(&dl_cfg.aria2_custom_path).is_some();
                if use_aria2 {
                    spawn_aria2_seeding(&c, w.clone(), rec, true);
                } else {
                    crate::downloads_rqbit::spawn_rqbit_seeding_item(&c, w.clone(), rec, true);
                }
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_toggle_lan_bridge(move || {
            let next = c.mutate_settings(|s| {
                s.downloads.lan_bridge_enabled = !s.downloads.lan_bridge_enabled;
            });
            let msg = if next.downloads.lan_bridge_enabled {
                "Умный LAN-мост включён."
            } else {
                "Умный LAN-мост выключен."
            };
            show_toast(&c.runtime, &w, msg);
            ensure_lan_bridge_listener(&c, w.clone());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_toggle_lan_bridge_expose_offline(move || {
            c.mutate_settings(|s| {
                s.downloads.lan_bridge_expose_offline_only =
                    !s.downloads.lan_bridge_expose_offline_only;
            });
            let c_bg = Arc::clone(&c);
            c.runtime.spawn_blocking(move || {
                sync_lan_bridge_state(&c_bg);
            });
            if let Some(win) = w.upgrade() {
                sync_downloads_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_toggle_lan_bridge_auto_mark_viewed(move || {
            let next = c.mutate_settings(|s| {
                s.downloads.lan_bridge_auto_mark_viewed = !s.downloads.lan_bridge_auto_mark_viewed;
            });
            let c_bg = Arc::clone(&c);
            c.runtime.spawn_blocking(move || {
                sync_lan_bridge_state(&c_bg);
            });
            let msg = if next.downloads.lan_bridge_auto_mark_viewed {
                "Автоотметка просмотренных серий между ТВ (Lampa Sync) включена."
            } else {
                "Автоотметка просмотренных серий между ТВ отключена."
            };
            show_toast(&c.runtime, &w, msg);
            if let Some(win) = w.upgrade() {
                sync_downloads_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_copy_lan_bridge_url(move || {
            let url = c.downloads.lan_bridge.build_base_url();
            let _ = set_clipboard_text(&url);
            show_toast(&c.runtime, &w, format!("LAN-мост для Lampa скопирован: {url}"));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_copy_lan_m3u_url(move || {
            let url = format!("{}/offline.m3u", c.downloads.lan_bridge.build_base_url());
            let _ = set_clipboard_text(&url);
            show_toast(&c.runtime, &w, format!("Плейлист скопирован: {url}"));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_copy_lan_lampa_plugin_url(move || {
            let url = format!("{}/lampa-sync.js", c.downloads.lan_bridge.build_base_url());
            let _ = set_clipboard_text(&url);
            show_toast(&c.runtime, &w, format!("Плагин Lampa Sync скопирован: {url}"));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_copy_item_lan_url(move |id| {
            let id_str = id.to_string();
            let rec_opt = c.downloads.records.lock().ok().and_then(|l| l.iter().find(|r| r.id == id_str).cloned());
            if let Some(rec) = rec_opt {
                let url = c.downloads.lan_bridge.build_item_url(&rec.id, &rec.save_path);
                let _ = set_clipboard_text(&url);
                show_toast(&c.runtime, &w, format!("LAN-ссылка скопирована: {}", rec.file_name));
            }
        });
    }
}
