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
        let boot_t0 = std::time::Instant::now();
        crate::backend::matrix_lifecycle::init_from_userdata(&boot_backend.userdata_dir);
        let mut phases: Vec<(&'static str, u64)> = Vec::new();
        let mtx_url = boot_backend.resolve_matrix_url_now();
        if let Ok(rebased) = boot_backend.db.rebase_libreget_portable_paths(&boot_backend.userdata_dir) {
            if rebased > 0 {
                emit_activity(
                    &boot_handle,
                    &boot_backend.userdata_dir,
                    "Система",
                    "ok",
                    "Перепривязаны пути LibreGet (Portable)",
                    &format!("Обновлено записей после переноса папки: {rebased}"),
                    "Boot",
                    0,
                    None,
                );
            }
        }
        let mtx_local = crate::platform::process_guard::is_local_url(&mtx_url);
        let probe_t0 = std::time::Instant::now();
        let mtx_online = probe_matrix(&boot_backend.http, &mtx_url).await.online;
        let rqbit_online = probe_rqbit(&boot_backend.http).await;
        phases.push(("probe", probe_t0.elapsed().as_millis() as u64));

        let restore_mode = crate::backend::engine_restore::load_engine_restore_mode(&boot_backend.userdata_dir);
        let saved_snap = if restore_mode == crate::backend::engine_restore::ENGINE_RESTORE_MODE_LAST {
            crate::backend::engine_restore::load_running_engines_snapshot(&boot_backend.userdata_dir)
        } else {
            None
        };
        let use_snapshot = saved_snap.is_some();
        let snap_set: std::collections::HashSet<String> = saved_snap
            .map(|s| s.engines.into_iter().collect())
            .unwrap_or_default();

        emit_activity(
            &boot_handle,
            &boot_backend.userdata_dir,
            "Система",
            "ok",
            "Режим запуска движков",
            &if use_snapshot {
                let mut list: Vec<&str> = snap_set.iter().map(String::as_str).collect();
                list.sort_unstable();
                format!("restore_last · снимок: [{}]", list.join(", "))
            } else {
                format!("{restore_mode} · автозапуск по умолчанию")
            },
            "Boot",
            0,
            None,
        );

        let want_matrix = if use_snapshot { snap_set.contains("matrix") } else { true };
        let want_tor = if use_snapshot {
            snap_set.contains("tor")
        } else {
            should_autostart_tor(&boot_backend.userdata_dir)
        };
        let want_awg = if use_snapshot {
            snap_set.contains("amnezia_box")
        } else {
            should_autostart_awg(&boot_backend.userdata_dir).is_some()
        };
        let snap_sidecars: Vec<String> = if use_snapshot {
            ["rqbit", "asrx_p2p", "lyrebird"]
                .iter()
                .filter(|id| snap_set.contains(**id))
                .map(|id| (*id).to_string())
                .collect()
        } else {
            Vec::new()
        };

        if !want_awg && !boot_backend.process_mgr.is_running("amnezia_box") {
            if let Some(prev_hp) = crate::backend::os_utils::clear_stale_system_proxy_on_startup(&boot_backend.userdata_dir) {
                emit_activity(
                    &boot_handle,
                    &boot_backend.userdata_dir,
                    "VPN",
                    "warn",
                    "Сброшен остаточный системный прокси после аварийного выхода",
                    &format!("Прошлый сеанс оставил прокси {prev_hp} — выполнен сброс на прямой интернет"),
                    "Boot",
                    0,
                    None,
                );
            }
        }

        let sidecars_t0 = std::time::Instant::now();
        let worker_backend = boot_backend.clone();
        let worker_app = boot_handle.clone();
        let _ = tokio::task::spawn_blocking(move || {
            if mtx_local {
                if !mtx_online && want_matrix {
                    worker_backend.matrix_skipped_at_boot.store(false, std::sync::atomic::Ordering::Release);
                    if let Err(err) = worker_backend.process_mgr.start(&worker_backend.userdata_dir, "matrix") {
                        emit_activity(
                            &worker_app,
                            &worker_backend.userdata_dir,
                            "Система",
                            "warn",
                            "Не удалось запустить локальный MatriX",
                            &err,
                            "Boot",
                            0,
                            None,
                        );
                    }
                } else if !mtx_online && !want_matrix {
                    worker_backend.matrix_skipped_at_boot.store(true, std::sync::atomic::Ordering::Release);
                    emit_activity(
                        &worker_app,
                        &worker_backend.userdata_dir,
                        "Система",
                        "warn",
                        "MatriX пропущен при старте (restore_last)",
                        "В снимке прошлой сессии не было matrix — запустите вручную или переключите режим запуска движков",
                        "Boot",
                        0,
                        None,
                    );
                } else if mtx_online {
                    worker_backend.matrix_skipped_at_boot.store(false, std::sync::atomic::Ordering::Release);
                    worker_backend.process_mgr.reparent_or_adopt(&worker_backend.userdata_dir, "matrix", true);
                }
            }
            if rqbit_online {
                worker_backend.process_mgr.reparent_or_adopt(&worker_backend.userdata_dir, "rqbit", true);
            }
            for id in ["tor", "asrx_p2p", "amnezia_box", "lyrebird"] {
                let want_restart = snap_sidecars.iter().any(|s| s == id);
                worker_backend.process_mgr.reparent_or_adopt(&worker_backend.userdata_dir, id, want_restart);
            }
            for id in snap_sidecars {
                if !worker_backend.process_mgr.is_running(&id) {
                    if let Err(err) = worker_backend.process_mgr.start(&worker_backend.userdata_dir, &id) {
                        emit_activity(
                            &worker_app,
                            &worker_backend.userdata_dir,
                            "Система",
                            "warn",
                            &format!("Не удалось восстановить {id}"),
                            &err,
                            "Boot",
                            0,
                            None,
                        );
                    }
                }
            }
            if want_tor && !worker_backend.process_mgr.is_running("tor") {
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
        phases.push(("sidecars", sidecars_t0.elapsed().as_millis() as u64));

        let vpn_t0 = std::time::Instant::now();
        if want_awg {
            if !boot_backend.process_mgr.is_running("amnezia_box") {
                let _ = crate::backend::vpn_failover::start_vpn_with_failover(
                    Some(&boot_handle),
                    &boot_backend.userdata_dir,
                    &boot_backend.process_mgr,
                    if use_snapshot { "Восстановление сессии" } else { "Автозапуск при старте" },
                    false,
                )
                .await;
            } else {
                crate::backend::vpn_failover::set_vpn_expected_running(true);
                let vpn_cfg = crate::backend::vpn_state::load_tauri_vpn_settings(&boot_backend.userdata_dir);
                if vpn_cfg.sys_proxy_enabled {
                    let hp = format!("127.0.0.1:{}", vpn_cfg.base.local_socks_port);
                    if let Err(err) = crate::backend::os_utils::set_system_proxy_tracked(
                        &boot_backend.userdata_dir,
                        true,
                        &hp,
                    ) {
                        let p_lbl = crate::backend::os_utils::system_proxy_label();
                        emit_activity(
                            &boot_handle,
                            &boot_backend.userdata_dir,
                            "VPN",
                            "warn",
                            &format!("Не удалось восстановить {p_lbl}"),
                            &format!("{hp}: {err}"),
                            "Boot",
                            0,
                            None,
                        );
                    }
                }
            }
        }

        if want_awg {
            phases.push(("amnezia_box", vpn_t0.elapsed().as_millis() as u64));
        }

        let lan_t0 = std::time::Instant::now();
        let dl_cfg: DownloadSettings =
            load_section(&boot_backend.userdata_dir, "downloads_settings.json", "downloads");
        boot_backend.lan_bridge.set_dlna_enabled(dl_cfg.dlna_server_enabled);
        let want_lan = if use_snapshot { snap_set.contains("lan_bridge") } else { dl_cfg.lan_bridge_enabled };
        if want_lan {
            let _ = boot_backend
                .lan_bridge
                .start(boot_backend.matrix_url.clone(), boot_backend.userdata_dir.clone(), dl_cfg.dlna_server_enabled)
                .await;
            phases.push(("lan_bridge", lan_t0.elapsed().as_millis() as u64));
        }
        let lg_t0 = std::time::Instant::now();
        let lg_cfg = load_libreget_config(&boot_backend.userdata_dir);
        let want_lg = if use_snapshot { snap_set.contains("libreget_bridge") } else { lg_cfg.bridge_enabled };
        if want_lg {
            let _ = boot_backend
                .libreget_bridge
                .start(boot_handle.clone(), boot_backend.clone(), lg_cfg.bridge_port)
                .await;
            phases.push(("libreget_bridge", lg_t0.elapsed().as_millis() as u64));
        }
        crate::backend::engine_restore::save_running_engines_snapshot(
            &boot_backend.userdata_dir,
            &boot_backend.process_mgr,
            boot_backend.lan_bridge.is_running(),
            boot_backend.libreget_bridge.status(&boot_backend.userdata_dir).running,
        );
        let total_ms = boot_t0.elapsed().as_millis() as u64;
        let ordered = phases.iter().map(|(k, ms)| format!("{k}={ms}ms")).collect::<Vec<_>>().join(" → ");
        emit_activity(
            &boot_handle,
            &boot_backend.userdata_dir,
            "Система",
            if total_ms > 8000 { "warn" } else { "ok" },
            "Сводка старта (Boot Waterfall)",
            &format!("Движки готовы за {total_ms} ms: {ordered}"),
            "Boot",
            total_ms,
            None,
        );
        if cfg!(target_os = "android") {
            crate::platform::android_bridge::update_foreground_service(
                true,
                "MatriX, Tor/VPN и загрузки активны",
                "AsrX",
            );
            let tools = crate::platform::android_tools::tools_info();
            let tor_geo = boot_backend.userdata_dir.join("tor").join("geoip").is_file();
            emit_activity(
                &boot_handle,
                &boot_backend.userdata_dir,
                "Система",
                "ok",
                "Проверка среды Android",
                &format!(
                    "yt-dlp={} · gallery-dl={} · ffmpeg={} · geoip={}",
                    tools.ytdlp_ready, tools.gallerydl_ready, tools.ffmpeg_ready, tor_geo
                ),
                "AndroidBridge",
                0,
                None,
            );
        }
        crate::platform::macos_power::refresh_backend_keepalive(Some(&boot_handle), &boot_backend);
        crate::backend::diagnostics_watch::spawn_sidecar_exit_watcher(boot_handle.clone(), boot_backend.clone());
        crate::backend::webdav_worker::spawn_webdav_worker(boot_handle.clone(), boot_backend.clone());
        boot_backend.engines_booted.store(true, std::sync::atomic::Ordering::Release);
        let _ = boot_handle.emit("asrx://engines-booted", true);
    });
}
