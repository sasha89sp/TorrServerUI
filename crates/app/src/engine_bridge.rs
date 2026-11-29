use std::sync::Arc;
use std::time::Duration;
use torrserver_core::{extract_magnet_from_clipboard, EngineHealth, TorrentFilter, TorrentSort};
use torrserver_infra::fetch_matrix_releases;
use torrserver_platform::get_clipboard_text;
use torrserver_ui::slint::{self, ModelRc, SharedString, VecModel};
use torrserver_ui::MainWindow;

use crate::details_ui::{apply_speed_graph_to_ui, record_selected_speed_tick};
use crate::engine_actions::{refresh_endpoints_action, rescan_players_action};
use crate::engine_state::TelemetrySnapshot;
use crate::torrent_actions::add_magnet_action;
use crate::ui_sync::push_torrents_view_to_ui;
use crate::viewmodel::AppController;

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

    push_torrents_view_to_ui(
        ui,
        &torrents,
        filter,
        sort,
        tel.down_bps,
        tel.up_bps,
        tel.cache_bytes,
        tel.ping_ms,
        tel.online,
        &tel.version_label,
        &tel.silo_warning,
    );
}

pub fn start_background_services(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    rescan_players_action(ctrl, weak.clone());
    refresh_endpoints_action(ctrl, weak.clone());

    // Fetch MatriX releases from GitHub once in background
    {
        let ctrl_rel = Arc::clone(ctrl);
        let weak_rel = weak.clone();
        ctrl.runtime.spawn(async move {
            let releases = fetch_matrix_releases().await;
            let tags: Vec<SharedString> = releases
                .iter()
                .take(5)
                .map(|r| SharedString::from(r.tag.as_str()))
                .collect();
            if let Ok(mut guard) = ctrl_rel.engine.releases.lock() {
                *guard = releases;
            }
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = weak_rel.upgrade() {
                    win.set_matrix_releases(ModelRc::new(VecModel::from(tags)));
                }
            });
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
                    .info(format!("Started local TorrServer on port {}", init_engine.port)),
                Ok(false) => {}
                Err(err) => ctrl_wd
                    .logger
                    .warn(format!("Local TorrServer auto-start: {err}")),
            }

            loop {
                let engine_cfg = ctrl_wd
                    .settings
                    .lock()
                    .map(|s| s.engine.clone())
                    .unwrap_or_default();
                let client = ctrl_wd.engine.build_client(&engine_cfg);
                let snap = ctrl_wd
                    .engine
                    .manager
                    .poll_watchdog(&engine_cfg, &client)
                    .await;

                if snap.restarted_engine {
                    ctrl_wd.logger.warn(
                        "Watchdog restarted local TorrServer after 3 consecutive failed pings",
                    );
                }

                let online = snap.probe.health == EngineHealth::Online;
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

                if online {
                    let to_restore = {
                        let mut backup = ctrl_wd
                            .engine
                            .backup
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        let restore_list = backup.reconcile_with_server(&snap.torrents);
                        let _ = backup.persist(
                            &ctrl_wd.storage.paths.torrserver_dir,
                            ctrl_wd.storage.read_only,
                        );
                        restore_list
                    };

                    if !to_restore.is_empty() {
                        ctrl_wd.logger.info(format!(
                            "Auto-restoring {} torrent(s) from UserData/torrserver/torrents_saved.json",
                            to_restore.len()
                        ));
                        for rec in to_restore {
                            let _ = client
                                .add_magnet(&rec.magnet, Some(&rec.title), None)
                                .await;
                        }
                    }

                    if let Ok(mut live) = ctrl_wd.engine.live_torrents.lock() {
                        *live = snap.torrents.clone();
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

                let delay_ms = if ctrl_wd.os_ctx.is_visible() { 1600 } else { 5000 };
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            }
        });
    }

    // Clipboard monitor loop (1.2s, paused when window hidden or toggle off)
    {
        let ctrl_cb = Arc::clone(ctrl);
        let weak_cb = weak;
        ctrl.runtime.spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(1200)).await;
                if !ctrl_cb.os_ctx.is_visible() {
                    continue;
                }
                let enabled = ctrl_cb
                    .settings
                    .lock()
                    .map(|s| s.clipboard_monitor)
                    .unwrap_or(false);
                if !enabled {
                    continue;
                }
                let text = tokio::task::spawn_blocking(get_clipboard_text)
                    .await
                    .ok()
                    .flatten();
                let Some(magnet) = text.as_deref().and_then(extract_magnet_from_clipboard) else {
                    continue;
                };
                let is_new = {
                    let mut last = ctrl_cb
                        .engine
                        .last_clipboard_magnet
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    if *last == magnet {
                        false
                    } else {
                        *last = magnet.clone();
                        true
                    }
                };
                if is_new {
                    ctrl_cb.logger.info(
                        "Clipboard monitor detected a new magnet link; adding to TorrServer",
                    );
                    add_magnet_action(&ctrl_cb, weak_cb.clone(), magnet);
                }
            }
        });
    }
}
