//! Background VPN helper actions: Cloudflare WARP IP probing, AWG failover test,
//! external `awg-proxy` installation, `.conf`/`vpn://` import, and On-Demand Tor diagnostics.

use std::sync::Arc;
use torrserver_core::{parse_amnezia_import, AmneziaMode};
use torrserver_infra::{
    decode_amnezia_vpn_uri, download_vpn_proxy_binary, install_local_vpn_proxy_binary,
    probe_tor_tunnel, probe_vpn_tunnel, replace_endpoint_in_config, select_ordered_configs,
    CLOUDFLARE_WARP_ENDPOINTS,
};
use torrserver_platform::pick_executable_file;
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, VpnState};

use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_bridge::{persist_vpn_configs, sync_vpn_ui};

/// Imports a WireGuard/AmneziaWG `.conf` or `vpn://` payload into `SecretStore` (up to 3 profiles).
pub fn import_vpn_payload(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    raw: &str,
    suggested_name: Option<&str>,
) {
    let next_prio = {
        let guard = ctrl.vpn.configs.lock().unwrap_or_else(|e| e.into_inner());
        if guard.len() >= 3 {
            show_toast(
                &ctrl.runtime,
                weak,
                "Достигнут лимит 3 профилей AmneziaWG. Удалите один перед добавлением.",
            );
            return;
        }
        (guard.len() as u8 + 1).min(3)
    };

    match parse_amnezia_import(raw, suggested_name, next_prio) {
        Ok(entry) => {
            let name = entry.name.clone();
            let updated = {
                let mut guard = ctrl.vpn.configs.lock().unwrap_or_else(|e| e.into_inner());
                guard.push(entry);
                guard.clone()
            };
            persist_vpn_configs(ctrl, &updated);
            ctrl.vpn.manager.clear_error();
            ctrl.logger
                .info(format!("Imported AmneziaWG config '{name}' into SecretStore"));
            show_toast(&ctrl.runtime, weak, format!("AmneziaWG: добавлен «{name}»"));
            let c_ui = Arc::clone(ctrl);
            let w_ui = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w_ui.upgrade() {
                    win.global::<VpnState>().set_paste_input(SharedString::from(""));
                    sync_vpn_ui(&c_ui, &win);
                }
            });
        }
        Err(err) => {
            ctrl.logger.warn(format!("AmneziaWG import failed: {err}"));
            show_toast(&ctrl.runtime, weak, err);
        }
    }
}

/// Probes all configured AmneziaWG profiles in priority order against Cloudflare trace.
pub fn test_vpn_failover_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak;
    ctrl.runtime.spawn(async move {
        let cfg = c_bg
            .settings
            .lock()
            .map(|s| s.amnezia.clone())
            .unwrap_or_default();
        let configs = c_bg.vpn.snapshot_configs();
        let ordered = select_ordered_configs(&cfg, &configs);
        if ordered.is_empty() {
            c_bg.vpn
                .manager
                .set_error("Нет конфигов AmneziaWG для проверки.");
        } else {
            let mut ok_summary: Option<String> = None;
            let mut last_err = String::new();
            for entry in ordered {
                let mgr = c_bg.vpn.manager.clone();
                let e_cl = entry.clone();
                let backend = cfg.backend;
                let started = tokio::task::spawn_blocking(move || {
                    mgr.ensure_started_for_config_with_backend(&e_cl, backend)
                })
                .await
                .map_err(|e| format!("Ошибка запуска потока прокси: {e}"))
                .and_then(|r| r);
                match started {
                    Ok(socks) => match probe_vpn_tunnel(&socks).await {
                        Ok(trace) => {
                            ok_summary = Some(format!("{} ({trace})", entry.name));
                            break;
                        }
                        Err(err) => last_err = format!("{}: {err}", entry.name),
                    },
                    Err(err) => last_err = err,
                }
            }
            if let Some(summary) = ok_summary {
                c_bg.vpn.manager.clear_error();
                c_bg.logger.info(format!("AmneziaWG probe OK: {summary}"));
                show_toast(&c_bg.runtime, &w_bg, format!("AmneziaWG работает: {summary}"));
            } else {
                let err_msg = if last_err.is_empty() {
                    "Все конфиги AmneziaWG недоступны.".to_string()
                } else {
                    last_err
                };
                c_bg.vpn.manager.set_error(err_msg.clone());
                c_bg.logger.warn(format!("AmneziaWG probe failed: {err_msg}"));
                show_toast(&c_bg.runtime, &w_bg, err_msg);
            }
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_bg.upgrade() {
                sync_vpn_ui(&c_bg, &win);
            }
        });
    });
}

/// Downloads and installs the external `awg-proxy` / `wireproxy` binary into `UserData/vpn/`.
pub fn download_vpn_proxy_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    if ctrl.storage.read_only {
        show_toast(
            &ctrl.runtime,
            &weak,
            "Режим только чтения: установка прокси недоступна.",
        );
        return;
    }
    if let Some(win) = weak.upgrade() {
        win.global::<VpnState>().set_proxy_downloading(true);
    }
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak;
    ctrl.runtime.spawn(async move {
        let vpn_dir = c_bg.vpn.manager.vpn_dir();
        match download_vpn_proxy_binary(&vpn_dir, None).await {
            Ok((path, label)) => {
                c_bg.vpn.manager.clear_error();
                c_bg.logger.info(format!(
                    "Installed AmneziaWG proxy ({label}) -> {}",
                    path.display()
                ));
                let cfg = c_bg
                    .settings
                    .lock()
                    .map(|s| s.amnezia.clone())
                    .unwrap_or_default();
                let configs = c_bg.vpn.snapshot_configs();
                let mut toast = format!("Установлен прокси-модуль: {label}");
                if cfg.mode != AmneziaMode::Off {
                    if let Some(first) = select_ordered_configs(&cfg, &configs).into_iter().next() {
                        let mgr = c_bg.vpn.manager.clone();
                        let entry = first.clone();
                        let backend = cfg.backend;
                        if let Ok(Ok(_)) = tokio::task::spawn_blocking(move || {
                            mgr.ensure_started_for_config_with_backend(&entry, backend)
                        })
                        .await
                        {
                            toast = format!(
                                "Установлен {label} и запущен профиль «{}»",
                                first.name
                            );
                        }
                    }
                }
                show_toast(&c_bg.runtime, &w_bg, toast);
            }
            Err(err) => {
                c_bg.vpn.manager.set_error(err.clone());
                c_bg.logger.warn(format!("VPN proxy install failed: {err}"));
                show_toast(&c_bg.runtime, &w_bg, err);
            }
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_bg.upgrade() {
                win.global::<VpnState>().set_proxy_downloading(false);
                sync_vpn_ui(&c_bg, &win);
            }
        });
    });
}

/// Lets the user manually pick a local `awg-proxy` / `wireproxy` executable.
pub fn pick_vpn_proxy_binary_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak;
    ctrl.runtime.spawn_blocking(move || {
        let Some(src) = pick_executable_file() else {
            return;
        };
        let vpn_dir = c_bg.vpn.manager.vpn_dir();
        match install_local_vpn_proxy_binary(&vpn_dir, &src) {
            Ok(dst) => {
                c_bg.vpn.manager.clear_error();
                c_bg.logger
                    .info(format!("Installed local VPN proxy -> {}", dst.display()));
                show_toast(&c_bg.runtime, &w_bg, "Прокси-модуль AmneziaWG установлен");
            }
            Err(err) => {
                c_bg.vpn.manager.set_error(err.clone());
                show_toast(&c_bg.runtime, &w_bg, err);
            }
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_bg.upgrade() {
                sync_vpn_ui(&c_bg, &win);
            }
        });
    });
}

/// Probes curated direct IPv4 Cloudflare WARP endpoints for a given profile and saves the first working IP.
pub fn pick_warp_endpoint_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    config_id: String,
) {
    if let Some(win) = weak.upgrade() {
        win.global::<VpnState>().set_picking_warp(true);
    }
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let backend_kind = c
            .settings
            .lock()
            .map(|s| s.amnezia.backend)
            .unwrap_or_default();
        let target = c
            .vpn
            .snapshot_configs()
            .into_iter()
            .find(|e| e.id == config_id);
        let Some(entry) = target else {
            finish_warp_pick(&c, &weak, Err("Профиль AmneziaWG не найден.".to_string()));
            return;
        };

        let trimmed_raw = entry.raw_config.trim();
        let base_ini = if trimmed_raw.starts_with("vpn://") {
            match decode_amnezia_vpn_uri(trimmed_raw) {
                Ok(ini) => ini,
                Err(err) => {
                    finish_warp_pick(&c, &weak, Err(err));
                    return;
                }
            }
        } else {
            trimmed_raw.to_string()
        };

        let mut found: Option<(String, String, String)> = None;
        let mut last_err = String::new();
        for &ep in CLOUDFLARE_WARP_ENDPOINTS {
            let candidate_ini = replace_endpoint_in_config(&base_ini, ep);
            let mut test_entry = entry.clone();
            test_entry.endpoint = ep.to_string();
            test_entry.raw_config = candidate_ini.clone();
            test_entry.source_kind = "conf".to_string();

            let mgr = c.vpn.manager.clone();
            let started = tokio::task::spawn_blocking(move || {
                mgr.shutdown();
                mgr.ensure_started_for_config_with_backend(&test_entry, backend_kind)
            })
            .await
            .map_err(|e| format!("Ошибка потока: {e}"))
            .and_then(|r| r);

            match started {
                Ok(socks) => match probe_vpn_tunnel(&socks).await {
                    Ok(trace) => {
                        found = Some((ep.to_string(), candidate_ini, trace));
                        break;
                    }
                    Err(err) => last_err = format!("{ep}: {err}"),
                },
                Err(err) => last_err = err,
            }
        }

        if let Some((best_ep, new_ini, trace)) = found {
            let updated_list = {
                let mut guard = c.vpn.configs.lock().unwrap_or_else(|e| e.into_inner());
                for item in guard.iter_mut() {
                    if item.id == config_id {
                        item.endpoint = best_ep.clone();
                        item.raw_config = new_ini.clone();
                        item.source_kind = "conf".to_string();
                    }
                }
                guard.clone()
            };
            persist_vpn_configs(&c, &updated_list);
            c.vpn.manager.clear_error();
            let ok_msg = format!("WARP IP подобран: {best_ep} ({trace})");
            c.logger.info(ok_msg.clone());
            finish_warp_pick(&c, &weak, Ok(ok_msg));
        } else {
            let err_msg = if last_err.is_empty() {
                "Ни один из 8 WARP IP не ответил — возможно, нужен другой конфиг или провайдер блокирует UDP."
                    .to_string()
            } else {
                format!("Не удалось подобрать рабочий WARP IP: {last_err}")
            };
            c.vpn.manager.set_error(err_msg.clone());
            c.logger.warn(err_msg.clone());
            finish_warp_pick(&c, &weak, Err(err_msg));
        }
    });
}

/// Bootstraps the embedded On-Demand Tor client (`arti-client`) or cancels an in-flight attempt.
pub fn test_tor_connection_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let tor_cfg = ctrl
        .settings
        .lock()
        .map(|s| s.amnezia.tor.clone())
        .unwrap_or_default();
    if ctrl.vpn.manager.tor_status(&tor_cfg).bootstrapping {
        ctrl.vpn.manager.cancel_tor_bootstrap();
        show_toast(&ctrl.runtime, &weak, "Подключение к Tor отменено");
        if let Some(win) = weak.upgrade() {
            sync_vpn_ui(ctrl, &win);
        }
        return;
    }

    let c = Arc::clone(ctrl);
    let w = weak.clone();
    if let Some(win) = weak.upgrade() {
        let vs = win.global::<VpnState>();
        vs.set_tor_bootstrapping(true);
        vs.set_tor_bootstrap_pct(5);
        vs.set_tor_status_note(SharedString::from("Подключение к сети Tor (Arti)..."));
    }
    crate::tor_bridge::spawn_tor_progress_poller(ctrl, &weak);
    ctrl.runtime.spawn(async move {
        let msg = match c.vpn.manager.ensure_tor_started_interactive(&tor_cfg).await {
            Ok(socks) => match probe_tor_tunnel(&socks).await {
                Ok(trace) => {
                    c.logger.info(format!("Embedded Tor probe OK: {trace}"));
                    format!("Встроенный Tor работает: {trace}")
                }
                Err(err) => {
                    c.logger
                        .info(format!("Embedded Tor bootstrapped ({socks}), probe note: {err}"));
                    format!("Tor подключён ({socks}), но проверка выхода ответила: {err}")
                }
            },
            Err(err) => {
                c.logger.warn(format!("Embedded Tor bootstrap failed: {err}"));
                err
            }
        };
        show_toast(&c.runtime, &w, msg);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w.upgrade() {
                sync_vpn_ui(&c, &win);
            }
        });
    });
}

fn finish_warp_pick(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    outcome: Result<String, String>,
) {
    let msg = match outcome {
        Ok(m) | Err(m) => m,
    };
    show_toast(&ctrl.runtime, weak, msg);
    let c = Arc::clone(ctrl);
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            win.global::<VpnState>().set_picking_warp(false);
            sync_vpn_ui(&c, &win);
        }
    });
}
