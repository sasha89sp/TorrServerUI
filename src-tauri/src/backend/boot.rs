//! Background startup orchestration for desktop/mobile engines (`MatriX`, `AmneziaWG`, `Tor`,
//! `Lampa LAN Bridge + DLNA`, and `LibreGet` browser bridge).

use std::sync::Arc;

use tauri::{AppHandle, Emitter};
use torrserver_core::downloads::DownloadSettings;

use crate::backend::activity::emit_activity;
use crate::backend::awg_config::{should_autostart_awg, should_autostart_tor};
use crate::backend::libreget_types::load_libreget_config;
use crate::backend::matrix::probe_matrix;
use crate::backend::rqbit_client::probe_rqbit;
use crate::backend::settings_modules::load_section;
use crate::backend::BackendState;

pub fn spawn_boot_engines(boot_handle: AppHandle, boot_backend: Arc<BackendState>) {
    tauri::async_runtime::spawn(async move {
        let mtx_url = boot_backend.resolve_matrix_url_now();
        let mtx_local = crate::platform::process_guard::is_local_url(&mtx_url);
        let mtx_online = probe_matrix(&boot_backend.http, &mtx_url).await.online;
        let rqbit_online = probe_rqbit(&boot_backend.http).await;

        let worker_backend = boot_backend.clone();
        let worker_app = boot_handle.clone();
        let _ = tokio::task::spawn_blocking(move || {
            if mtx_local {
                if !mtx_online {
                    let _ = worker_backend.process_mgr.start(&worker_backend.userdata_dir, "matrix");
                } else {
                    worker_backend.process_mgr.reparent_or_adopt(&worker_backend.userdata_dir, "matrix", true);
                }
            }
            if rqbit_online {
                worker_backend.process_mgr.reparent_or_adopt(&worker_backend.userdata_dir, "rqbit", true);
            }
            for id in ["aria2c", "tor", "asrx_p2p", "amnezia_box", "lyrebird"] {
                worker_backend.process_mgr.reparent_or_adopt(&worker_backend.userdata_dir, id, true);
            }
            if let Some(awg_port) = should_autostart_awg(&worker_backend.userdata_dir) {
                if !worker_backend.process_mgr.is_running("amnezia_box") {
                    let chk_tail = crate::backend::activity::read_log_source_lines(&worker_backend.userdata_dir, "vpn_check", 6);
                    let chk_details = if chk_tail.is_empty() { None } else { Some(chk_tail.join(" / ")) };
                    match worker_backend.process_mgr.start(&worker_backend.userdata_dir, "amnezia_box") {
                        Ok(info) => {
                            let chk_after = crate::backend::activity::read_log_source_lines(&worker_backend.userdata_dir, "vpn_check", 6);
                            let details = if chk_after.is_empty() { chk_details } else { Some(chk_after.join(" / ")) };
                            crate::backend::activity::emit_activity_detailed(
                                &worker_app,
                                &worker_backend.userdata_dir,
                                "VPN",
                                "ok",
                                "amnezia-box запущен при старте",
                                &format!("mixed 127.0.0.1:{awg_port} · PID {}", info.pid),
                                "amnezia-box",
                                0,
                                None,
                                details,
                                None,
                            );
                        }
                        Err(err) => {
                            let chk_after = crate::backend::activity::read_log_source_lines(&worker_backend.userdata_dir, "vpn_check", 8);
                            let details = if chk_after.is_empty() { chk_details } else { Some(chk_after.join(" / ")) };
                            crate::backend::activity::emit_activity_detailed(
                                &worker_app,
                                &worker_backend.userdata_dir,
                                "VPN",
                                "warn",
                                "Автозапуск amnezia-box не выполнен",
                                &err,
                                "amnezia-box",
                                0,
                                None,
                                details,
                                None,
                            );
                        }
                    }
                }
            }
            if should_autostart_tor(&worker_backend.userdata_dir)
                && !worker_backend.process_mgr.is_running("tor")
            {
                match worker_backend.process_mgr.start(&worker_backend.userdata_dir, "tor") {
                    Ok(info) => {
                        emit_activity(
                            &worker_app,
                            &worker_backend.userdata_dir,
                            "Tor",
                            "ok",
                            "Tor запущен при старте",
                            &format!("PID {}", info.pid),
                            "tor",
                            0,
                            None,
                        );
                    }
                    Err(err) => {
                        let tor_tail = crate::backend::activity::read_log_source_lines(&worker_backend.userdata_dir, "tor", 12);
                        let details = if tor_tail.is_empty() {
                            Some("tor.log пуст (возможно неверный флаг torrc или отсутствие прав/dll)".to_string())
                        } else {
                            Some(format!("tor.log: {}", tor_tail.join(" / ")))
                        };
                        crate::backend::activity::emit_activity_detailed(
                            &worker_app,
                            &worker_backend.userdata_dir,
                            "Tor",
                            "warn",
                            "Автозапуск Tor не выполнен",
                            &err,
                            "tor",
                            0,
                            None,
                            details,
                            None,
                        );
                    }
                }
            }
        })
        .await;

        let dl_cfg: DownloadSettings =
            load_section(&boot_backend.userdata_dir, "downloads_settings.json", "downloads");
        boot_backend.lan_bridge.set_dlna_enabled(dl_cfg.dlna_server_enabled);
        if dl_cfg.lan_bridge_enabled {
            let _ = boot_backend
                .lan_bridge
                .start(mtx_url, boot_backend.userdata_dir.clone(), dl_cfg.dlna_server_enabled)
                .await;
        }
        let lg_cfg = load_libreget_config(&boot_backend.userdata_dir);
        if lg_cfg.bridge_enabled {
            let _ = boot_backend
                .libreget_bridge
                .start(boot_handle.clone(), boot_backend.clone(), lg_cfg.bridge_port)
                .await;
        }
        crate::backend::webdav_worker::spawn_webdav_worker(boot_handle.clone(), boot_backend.clone());
        let _ = boot_handle.emit("asrx://engines-booted", true);
    });
}
