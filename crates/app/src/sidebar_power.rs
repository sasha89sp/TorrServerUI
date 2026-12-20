use std::sync::atomic::Ordering;
use std::sync::Arc;
#[cfg(feature = "p2p-community")]
use asrx_p2p::P2pUiCommand;
use torrserver_core::{DownloadStatus, EngineMode};
use torrserver_infra::Aria2RuntimeState;
use torrserver_rqbit::RqbitRuntimeState;
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, MiniConsoleState, P2pState};

use crate::downloads_bridge::sync_downloads_ui;
use crate::engine_bridge::re_render_torrents_from_cache;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_bridge::sync_vpn_ui;

pub fn wire_sidebar_power_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let mc = ui.global::<MiniConsoleState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        mc.on_toggle_matrix_power(move || {
            let eng = c
                .settings
                .lock()
                .map(|s| s.engine.clone())
                .unwrap_or_default();
            let online = c.engine.telemetry.lock().map(|t| t.online).unwrap_or(false);
            let managed_running = c.engine.manager.managed_pid().is_some();

            if eng.mode != EngineMode::Local {
                show_toast(
                    &c.runtime,
                    &w,
                    "Внешний TorrServer управляется на удалённом сервере",
                );
                return;
            }

            if online || managed_running {
                c.engine.manager.set_manually_stopped(true);
                c.engine.manager.stop_managed_process();
                if let Ok(mut tel) = c.engine.telemetry.lock() {
                    tel.online = false;
                    tel.down_bps = 0;
                    tel.up_bps = 0;
                    tel.cache_bytes = 0;
                    tel.version_label = "MatriX Выкл".to_string();
                }
                c.logger.info("TorrServer MatriX stopped via sidebar power toggle");
                if let Some(win) = w.upgrade() {
                    win.set_engine_online(false);
                    win.set_engine_version_label(SharedString::from("MatriX Выкл"));
                    re_render_torrents_from_cache(&c, &win);
                }
                show_toast(&c.runtime, &w, "TorrServer MatriX остановлен (ОЗУ освобождено)");
            } else {
                c.engine.manager.set_manually_stopped(false);
                c.logger.info("TorrServer MatriX started via sidebar power toggle");
                crate::engine_actions::restart_engine_action(&c, w.clone());
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        mc.on_stop_download_engine(move || {
            let aria2_custom = c
                .settings
                .lock()
                .map(|s| s.downloads.aria2_custom_path.clone())
                .unwrap_or_default();
            let rq_snap = c.downloads.rqbit.runtime_snapshot();
            let aria2_st = c.downloads.aria2.runtime_state(&aria2_custom);
            let active_in_ui = w
                .upgrade()
                .map(|win| win.global::<MiniConsoleState>().get_dl_engine_active())
                .unwrap_or(false);

            let has_paused = c
                .downloads
                .records
                .lock()
                .map(|list| {
                    list.iter().any(|r| {
                        matches!(
                            r.status,
                            DownloadStatus::Paused | DownloadStatus::PausedStream
                        )
                    })
                })
                .unwrap_or(false);

            let running_now = active_in_ui
                || matches!(
                    rq_snap.state,
                    RqbitRuntimeState::Active
                        | RqbitRuntimeState::Starting
                        | RqbitRuntimeState::PausedForStream
                )
                || matches!(
                    aria2_st,
                    Aria2RuntimeState::Active | Aria2RuntimeState::PausedStream
                );

            if running_now {
                crate::downloads_rqbit::stop_all_seeding_now(&c, w.clone());
                if let Ok(flags) = c.downloads.cancel_pause.lock() {
                    for (_, pause) in flags.values() {
                        pause.store(true, Ordering::Relaxed);
                    }
                }
                if let Ok(mut list) = c.downloads.records.lock() {
                    for rec in list.iter_mut() {
                        if matches!(
                            rec.status,
                            DownloadStatus::Downloading | DownloadStatus::Queued
                        ) {
                            rec.status = DownloadStatus::Paused;
                            rec.speed_bps = 0;
                            let _ = c.db.upsert_offline_download(rec);
                        } else if rec.status == DownloadStatus::Seeding {
                            rec.status = DownloadStatus::Completed;
                            rec.upload_speed_bps = 0;
                            let _ = c.db.upsert_offline_download(rec);
                        }
                    }
                }
                let c_bg = Arc::clone(&c);
                let w_bg = w.clone();
                c.runtime.spawn(async move {
                    c_bg.downloads.rqbit.shutdown_now().await;
                    c_bg.downloads.aria2.shutdown_now().await;
                    c_bg.logger
                        .info("Download engines (librqbit + aria2c) stopped via sidebar toggle");
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = w_bg.upgrade() {
                            sync_downloads_ui(&c_bg, &win);
                        }
                    });
                });
                if let Some(win) = w.upgrade() {
                    sync_downloads_ui(&c, &win);
                }
                show_toast(
                    &c.runtime,
                    &w,
                    "Движки загрузок остановлены (0 МБ ОЗУ)",
                );
            } else if has_paused {
                crate::downloads_series::handle_resume_all_downloads(&c, w.clone());
                show_toast(&c.runtime, &w, "Возобновляем приостановленные загрузки…");
            } else {
                let c_bg = Arc::clone(&c);
                let w_bg = w.clone();
                c.runtime.spawn(async move {
                    c_bg.downloads.rqbit.shutdown_now().await;
                    c_bg.downloads.aria2.shutdown_now().await;
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = w_bg.upgrade() {
                            sync_downloads_ui(&c_bg, &win);
                        }
                    });
                });
                show_toast(&c.runtime, &w, "Движок загрузок уже спит (0 МБ ОЗУ)");
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        mc.on_toggle_tor_power(move || {
            let tor_cfg = c
                .settings
                .lock()
                .map(|s| s.amnezia.tor.clone())
                .unwrap_or_default();
            let st = c.vpn.manager.tor_status(&tor_cfg);
            if st.running || st.bootstrapping {
                c.vpn.manager.shutdown_tor();
                c.logger.info("Embedded Tor stopped via sidebar toggle");
                if let Some(win) = w.upgrade() {
                    sync_vpn_ui(&c, &win);
                }
                show_toast(
                    &c.runtime,
                    &w,
                    "Встроенный Tor остановлен (ОЗУ освобождено)",
                );
            } else {
                if !tor_cfg.enabled {
                    c.mutate_settings(|s| s.amnezia.tor.enabled = true);
                }
                c.vpn.manager.clear_tor_cooldown();
                c.logger.info("Embedded Tor started via sidebar toggle");
                crate::vpn_warp::test_tor_connection_action(&c, w.clone());
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        mc.on_toggle_p2p_power(move || {
            let next = c.mutate_settings(|s| s.p2p.enabled = !s.p2p.enabled);
            let enabled = next.p2p.enabled;
            #[cfg(feature = "p2p-community")]
            {
                let _ = c.p2p.send_cmd(P2pUiCommand::SetEnabled(enabled));
            }
            #[cfg(not(feature = "p2p-community"))]
            if enabled {
                crate::p2p_sidecar_ui::ensure_sidecar_and_poll(&c, w.clone(), true, next.p2p.relay_only);
            } else if c.p2p.is_running() {
                let c_bg = Arc::clone(&c);
                std::thread::spawn(move || { let _ = c_bg.p2p.send_set_enabled(false); });
            }
            if let Some(win) = w.upgrade() {
                win.global::<P2pState>().set_enabled(enabled);
                win.global::<MiniConsoleState>().set_p2p_enabled(enabled);
            }
            show_toast(
                &c.runtime,
                &w,
                if enabled {
                    "P2P-сообщество и чаты включены"
                } else {
                    "P2P-сообщество отключено (ОЗУ и сеть освобождены)"
                },
            );
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        mc.on_toggle_lan_bridge_power(move || {
            let next = c.mutate_settings(|s| {
                s.downloads.lan_bridge_enabled = !s.downloads.lan_bridge_enabled;
            });
            crate::lan_bridge_app::ensure_lan_bridge_listener(&c, w.clone());
            if let Some(win) = w.upgrade() {
                win.global::<MiniConsoleState>()
                    .set_lan_bridge_enabled(next.downloads.lan_bridge_enabled);
            }
            show_toast(
                &c.runtime,
                &w,
                if next.downloads.lan_bridge_enabled {
                    "Smart LAN Bridge (Lampa / DLNA) включён"
                } else {
                    "Smart LAN Bridge остановлен (ОЗУ освобождено)"
                },
            );
        });
    }
}
