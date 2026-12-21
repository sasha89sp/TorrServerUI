use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
#[cfg(not(target_os = "android"))]
use torrserver_core::extract_magnet_from_clipboard;
use torrserver_core::{EngineHealth, TorrentFilter, TorrentSort};
use torrserver_infra::{
    fallback_matrix_releases, fetch_matrix_releases_with_proxy, merge_live_with_backup,
    scrape_udp_targets_blocking,
};
#[cfg(not(target_os = "android"))]
use torrserver_platform::get_clipboard_text;
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::details_ui::{apply_speed_graph_to_ui, record_selected_speed_tick};
use crate::engine_actions::{
    apply_releases_to_ui, refresh_endpoints_action, rescan_players_action,
};
use crate::engine_state::TelemetrySnapshot;
use crate::playlists_bridge::sync_playlists_ui;
use crate::stage8_helpers::show_toast;
#[cfg(not(target_os = "android"))]
use crate::torrent_actions::add_magnet_action;
use crate::torrent_import::backup_records_as_torrents;
use crate::ui_sync::push_torrents_view_to_ui;
use crate::viewmodel::AppController;

pub fn trigger_swarm_scrape(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let targets: Vec<(String, String)> = ctrl
        .engine
        .backup
        .lock()
        .map(|b| {
            b.records
                .values()
                .map(|r| (r.hash.clone(), r.magnet.clone()))
                .collect()
        })
        .unwrap_or_default();
    if targets.is_empty() {
        return;
    }
    let ctrl_bg = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let scraped = scrape_udp_targets_blocking(&targets);
        if scraped.is_empty() {
            return;
        }
        let mut changed = false;
        let updated_merged = {
            let mut backup = ctrl_bg
                .engine
                .backup
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            for (h, swarm) in scraped {
                if backup.update_swarm_stats(&h, swarm.seeds, swarm.peers) {
                    changed = true;
                }
            }
            if changed {
                let _ = backup.persist(
                    &ctrl_bg.storage.paths.torrserver_dir,
                    ctrl_bg.storage.read_only,
                );
            }
            let current_live = ctrl_bg
                .engine
                .live_torrents
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            merge_live_with_backup(&current_live, &backup.records)
        };
        if changed {
            if let Ok(mut live) = ctrl_bg.engine.live_torrents.lock() {
                *live = updated_merged;
            }
            let ctrl_ui = Arc::clone(&ctrl_bg);
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = weak.upgrade() {
                    re_render_torrents_from_cache(&ctrl_ui, &win);
                }
            });
        }
    });
}

pub fn re_render_torrents_from_cache(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let torrents = ctrl
        .engine
        .live_torrents
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let filter = ctrl
        .engine
        .active_filter
        .lock()
        .map(|g| *g)
        .unwrap_or(TorrentFilter::All);
    let sort = ctrl
        .engine
        .active_sort
        .lock()
        .map(|g| *g)
        .unwrap_or(TorrentSort::Newest);
    let tel = ctrl
        .engine
        .telemetry
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    let show_card_ratings = ctrl
        .settings
        .lock()
        .map(|s| s.metadata.show_ratings_cards)
        .unwrap_or(true);

    let search_query = ctrl
        .engine
        .search_query
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    push_torrents_view_to_ui(
        ctrl,
        ui,
        &torrents,
        &ctrl.playlists,
        &ctrl.downloads,
        &ctrl.details,
        &ctrl.music,
        show_card_ratings,
        &ctrl.storage.paths.posters_dir,
        filter,
        sort,
        &search_query,
        tel.down_bps,
        tel.up_bps,
        tel.cache_bytes,
        tel.ping_ms,
        tel.online,
        &tel.version_label,
        &tel.silo_warning,
    );
    sync_playlists_ui(ctrl, ui);
}

pub fn start_background_services(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    rescan_players_action(ctrl, weak.clone());
    refresh_endpoints_action(ctrl, weak.clone());

    // Background BEP-15 UDP tracker scrape on startup (3s) and per user interval (0 = disabled).
    {
        let ctrl_sc = Arc::clone(ctrl);
        let weak_sc = weak.clone();
        ctrl.runtime.spawn(async move {
            tokio::time::sleep(Duration::from_secs(3)).await;
            loop {
                let interval_secs = ctrl_sc
                    .settings
                    .lock()
                    .map(|s| s.engine.seeds_refresh_interval_secs)
                    .unwrap_or(60);
                if interval_secs == 0 {
                    ctrl_sc.engine.scrape_notify.notified().await;
                    continue;
                }
                trigger_swarm_scrape(&ctrl_sc, weak_sc.clone());
                let wait_secs = interval_secs.clamp(5, 86400);
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(wait_secs)) => {}
                    _ = ctrl_sc.engine.scrape_notify.notified() => {}
                }
            }
        });
    }

    // Fetch MatriX releases from GitHub once in background (when enabled, shows badge only, never auto-replaces)
    {
        let ctrl_rel = Arc::clone(ctrl);
        let weak_rel = weak.clone();
        ctrl.runtime.spawn(async move {
            let check_enabled = ctrl_rel
                .settings
                .lock()
                .map(|s| s.downloads.check_matrix_releases_on_start)
                .unwrap_or(true);
            if !check_enabled {
                return;
            }
            let vpn_cfg = ctrl_rel.settings.lock().map(|s| s.amnezia.clone()).unwrap_or_default();
            let configs = ctrl_rel.vpn.snapshot_configs();
            let proxy = ctrl_rel.vpn.manager.browser_proxy_url(&vpn_cfg, &configs);
            let releases = match fetch_matrix_releases_with_proxy(proxy.as_deref()).await {
                Ok(list) => list,
                Err(err) => {
                    ctrl_rel
                        .logger
                        .warn(format!("GitHub MatriX release check fallback: {err}"));
                    fallback_matrix_releases()
                }
            };
            apply_releases_to_ui(&ctrl_rel, &weak_rel, releases);
        });
    }

    // Watchdog + live polling loop (1.6s visible / 5.0s hidden in tray)
    {
        let ctrl_wd = Arc::clone(ctrl);
        let weak_wd = weak.clone();
        ctrl.runtime.spawn(async move {
            let init_engine = ctrl_wd
                .settings
                .lock()
                .map(|s| s.engine.clone())
                .unwrap_or_default();
            let init_client = ctrl_wd.engine.build_client(&init_engine);
            match ctrl_wd
                .engine
                .manager
                .ensure_local_running(&init_engine, &init_client)
                .await
            {
                Ok(true) => ctrl_wd
                    .logger
                    .info(if init_engine.low_memory_mode {
                        format!(
                            "Started local TorrServer on port {} (GOGC=50, GOMEMLIMIT={}MiB)",
                            init_engine.port,
                            init_engine.go_memory_limit_mb()
                        )
                    } else {
                        format!("Started local TorrServer on port {}", init_engine.port)
                    }),
                Ok(false) => {}
                Err(err) => ctrl_wd
                    .logger
                    .warn(format!("Local TorrServer auto-start: {err}")),
            }
            if !cfg!(target_os = "android")
                && init_engine.mode == torrserver_core::EngineMode::Local
                && init_engine.custom_binary_path.trim().is_empty()
                && !ctrl_wd.storage.read_only
                && !ctrl_wd.engine.manager.default_binary_path().is_file()
            {
                crate::simple_mode_bridge::auto_download_matrix_on_first_run(&ctrl_wd, &weak_wd);
            }

            let mut was_online = false;
            loop {
                let engine_cfg = ctrl_wd.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
                let client = ctrl_wd.engine.build_client(&engine_cfg);
                let wd_start = Instant::now();
                let snap = ctrl_wd.engine.manager.poll_watchdog(&engine_cfg, &client).await;
                ctrl_wd.diag.record_slow_op("Watchdog /torrents", wd_start.elapsed().as_millis() as u64);

                if snap.restarted_engine {
                    ctrl_wd.logger.warn("Watchdog restarted local TorrServer after 3 consecutive failed pings");
                    crate::activity_traces::record_quick_action("Сервер", torrserver_core::ActivityStatus::Retry, "Автоперезапуск MatriX после 3 таймаутов", "Watchdog", "");
                }

                let online = snap.probe.health == EngineHealth::Online;
                if online && !was_online {
                    crate::activity_traces::record_quick_action("Сервер", torrserver_core::ActivityStatus::Success, "Движок MatriX подключён", &engine_cfg.effective_base_url(), &snap.probe.version);
                    match client.push_settings(&engine_cfg).await {
                        Ok(()) => ctrl_wd.logger.info(format!("Synced local MatriX /settings (CacheSize={} MB) on connect", engine_cfg.cache_size_mb)),
                        Err(err) => ctrl_wd.logger.warn(format!("Initial MatriX /settings sync failed: {err}")),
                    }
                } else if !online && was_online {
                    crate::activity_traces::record_quick_action("Сервер", torrserver_core::ActivityStatus::Error, "Потеряна связь с MatriX", &engine_cfg.effective_base_url(), snap.probe.hint.as_deref().unwrap_or(""));
                }
                was_online = online;
                let silo_warning = snap.probe.hint.clone().unwrap_or_default();
                let version_label = if online {
                    if snap.probe.version.is_empty() {
                        "MatriX Online".to_string()
                    } else {
                        snap.probe.version.clone()
                    }
                } else if snap.probe.health == EngineHealth::SiloIncompatible {
                    "Silo Incompatible".to_string()
                } else {
                    "MatriX Idle".to_string()
                };

                if online && snap.list_ok {
                    let visible_snap_torrents: Vec<_> = snap.torrents.iter()
                        .filter(|t| crate::torrents_ui::is_movie_or_series_torrent(t, &ctrl_wd.music, &ctrl_wd.downloads, &ctrl_wd.details)).cloned().collect();
                    let pl_cfg = ctrl_wd.settings.lock().map(|s| s.playlists.clone()).unwrap_or_default();
                    let (to_restore, external_added) = {
                        let mut backup = ctrl_wd.engine.backup.lock().unwrap_or_else(|e| e.into_inner());
                        let new_ext: Vec<String> = visible_snap_torrents
                            .iter()
                            .map(|t| t.hash.trim().to_ascii_lowercase())
                            .filter(|h| !h.is_empty() && !backup.records.contains_key(h))
                            .collect();
                        let restore_list = backup.reconcile_with_server(&visible_snap_torrents);
                        let _ = backup.persist(&ctrl_wd.storage.paths.torrserver_dir, ctrl_wd.storage.read_only);
                        (restore_list, new_ext)
                    };

                    // Auto-assign externally added torrents (e.g. [LAMPA]) and any unlinked live torrents to target playlist
                    let linked_all = ctrl_wd.playlists.all_linked_hashes();
                    let mut to_link: Vec<String> = external_added.clone();
                    for t in &visible_snap_torrents {
                        let h = t.hash.trim().to_ascii_lowercase();
                        if !h.is_empty() && !linked_all.contains(&h) && !to_link.contains(&h) {
                            to_link.push(h);
                        }
                    }
                    if !to_link.is_empty() {
                        crate::playlists_export::assign_torrents_batch_to_playlist(
                            &ctrl_wd,
                            &weak_wd,
                            pl_cfg.target_add_playlist_id.clone(),
                            to_link,
                        );
                    }

                    let published_restore: Vec<_> = to_restore
                        .into_iter()
                        .filter(|rec| ctrl_wd.playlists.is_hash_published(&rec.hash, &pl_cfg))
                        .collect();

                    let mut final_torrents = visible_snap_torrents;
                    if !published_restore.is_empty() {
                        for rec in published_restore {
                            let http_poster = rec.poster.as_deref().filter(|p| p.starts_with("http://") || p.starts_with("https://"));
                            let _ = client.add_magnet(&rec.magnet, Some(&rec.title), http_poster).await;
                        }
                        if let Ok(refreshed) = client.list_torrents().await {
                            let filtered: Vec<_> = refreshed.into_iter()
                                .filter(|t| crate::torrents_ui::is_movie_or_series_torrent(t, &ctrl_wd.music, &ctrl_wd.downloads, &ctrl_wd.details)).collect();
                            if !filtered.is_empty() { final_torrents = filtered; }
                        }
                    }

                    let merged = ctrl_wd
                        .engine
                        .backup
                        .lock()
                        .map(|b| merge_live_with_backup(&final_torrents, &b.records))
                        .unwrap_or(final_torrents);

                    let prev_len = ctrl_wd.engine.live_torrents.lock().map(|g| g.len()).unwrap_or(0);
                    let list_changed = !external_added.is_empty() || merged.len() != prev_len;
                    if let Ok(mut live) = ctrl_wd.engine.live_torrents.lock() {
                        *live = merged;
                    }
                    if list_changed {
                        let c_lan = Arc::clone(&ctrl_wd);
                        let _ = tokio::task::spawn_blocking(move || {
                            crate::lan_bridge_app::sync_lan_bridge_state(&c_lan);
                        });
                    }
                } else if online {
                    if let Some(ref err) = snap.list_error {
                        ctrl_wd
                            .logger
                            .warn(format!("TorrServer /torrents list failed (keeping cache): {err}"));
                    }
                } else {
                    let needs_seed = ctrl_wd
                        .engine
                        .live_torrents
                        .lock()
                        .map(|g| g.is_empty())
                        .unwrap_or(false);
                    if needs_seed {
                        let fallback = ctrl_wd
                            .engine
                            .backup
                            .lock()
                            .map(|b| backup_records_as_torrents(&b.records))
                            .unwrap_or_default();
                        if !fallback.is_empty() {
                            if let Ok(mut live) = ctrl_wd.engine.live_torrents.lock() {
                                *live = fallback;
                            }
                        }
                    }
                }

                let tel = TelemetrySnapshot {
                    down_bps: snap.total_down_bps,
                    up_bps: snap.total_up_bps,
                    cache_bytes: snap.total_cache_bytes,
                    ping_ms: snap.probe.ping_ms,
                    online,
                    version_label,
                    silo_warning,
                };
                if let Ok(mut guard) = ctrl_wd.engine.telemetry.lock() {
                    *guard = tel;
                }

                let speed_sample = record_selected_speed_tick(&ctrl_wd, &snap.torrents);

                let ctrl_ui = Arc::clone(&ctrl_wd);
                let weak_ui = weak_wd.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = weak_ui.upgrade() {
                        re_render_torrents_from_cache(&ctrl_ui, &win);
                        if let Some((ratios, peak, current)) = speed_sample {
                            apply_speed_graph_to_ui(&win, &ratios, &peak, &current);
                        }
                    }
                });

                let active_io = snap.total_down_bps > 0 || snap.total_up_bps > 0 || snap.total_cache_bytes > 0;
                let delay_ms = if !ctrl_wd.os_ctx.is_visible() { 5500 } else if active_io { 1600 } else { 4200 };
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            }
        });
    }

    // Clipboard monitor loop (1.2s on desktop; skipped on Android to avoid OS clipboard interruptions)
    #[cfg(not(target_os = "android"))]
    {
        let ctrl_cb = Arc::clone(ctrl);
        let weak_cb = weak.clone();
        ctrl.runtime.spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(1200)).await;
                let enabled = ctrl_cb.os_ctx.is_visible()
                    && ctrl_cb.settings.lock().map(|s| s.clipboard_monitor).unwrap_or(false);
                if !enabled {
                    continue;
                }
                let text = tokio::task::spawn_blocking(get_clipboard_text).await.ok().flatten();
                let Some(magnet) = text.as_deref().and_then(extract_magnet_from_clipboard) else {
                    continue;
                };
                let is_new = {
                    let mut last = ctrl_cb.engine.last_clipboard_magnet.lock().unwrap_or_else(|e| e.into_inner());
                    if *last == magnet { false } else { *last = magnet.clone(); true }
                };
                if is_new {
                    ctrl_cb.logger.info("Clipboard monitor detected a new magnet link; adding to TorrServer");
                    add_magnet_action(&ctrl_cb, weak_cb.clone(), magnet);
                }
            }
        });
    }

    // Cross-platform Wake-from-Sleep detector: refreshes LAN IP and polls `/echo` after system sleep.
    {
        let ctrl_wake = Arc::clone(ctrl);
        let weak_wake = weak;
        ctrl.runtime.spawn(async move {
            let mut last_wall = SystemTime::now();
            let mut last_mono = Instant::now();
            loop {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let now_wall = SystemTime::now();
                let now_mono = Instant::now();
                let wall_delta = now_wall
                    .duration_since(last_wall)
                    .unwrap_or_default()
                    .as_secs();
                let mono_delta = now_mono.duration_since(last_mono).as_secs();
                last_wall = now_wall;
                last_mono = now_mono;

                if wall_delta > mono_delta.saturating_add(20) {
                    let enabled = ctrl_wake
                        .settings
                        .lock()
                        .map(|s| s.downloads.refresh_lan_on_wake)
                        .unwrap_or(true);
                    if enabled {
                        ctrl_wake.logger.info(
                            "System wake-from-sleep detected: refreshing LAN IP and polling TorrServer /echo",
                        );
                        refresh_endpoints_action(&ctrl_wake, weak_wake.clone());
                        let eng = ctrl_wake
                            .settings
                            .lock()
                            .map(|s| s.engine.clone())
                            .unwrap_or_default();
                        let client = ctrl_wake.engine.build_client(&eng);
                        let _ = client.probe_echo().await;
                        show_toast(&ctrl_wake.runtime, &weak_wake, "После сна: LAN IP и /echo обновлены");
                    }
                }
            }
        });
    }
}
