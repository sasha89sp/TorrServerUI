use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use torrserver_core::{
    parse_amnezia_import, parse_secret_vpn_configs, AmneziaConfigEntry, AmneziaMode, Language,
};
use torrserver_infra::{
    download_vpn_proxy_binary, install_local_vpn_proxy_binary, probe_vpn_tunnel,
    select_ordered_configs, AmneziaProxyManager,
};
use torrserver_platform::{get_clipboard_text, pick_executable_file, pick_vpn_conf_file};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{AmneziaConfigRow, MainWindow, MiniConsoleState, VpnState};

use crate::stage8_helpers::show_toast;
use crate::sync_security_bridge::persist_secret_mutation;
use crate::viewmodel::AppController;
pub use crate::vpn_failover::{
    resolve_active_vpn_socks5h, run_search_with_vpn_failover, run_top_period_with_vpn_failover,
};

pub struct VpnContext {
    pub manager: AmneziaProxyManager,
    pub configs: Mutex<Vec<AmneziaConfigEntry>>,
}

impl VpnContext {
    pub fn new(vpn_dir: PathBuf, local_socks_port: u16, initial_json: &str) -> Self {
        Self {
            manager: AmneziaProxyManager::new(vpn_dir, local_socks_port),
            configs: Mutex::new(parse_secret_vpn_configs(initial_json)),
        }
    }

    pub fn reload_from_secret_json(&self, json: &str) {
        let parsed = parse_secret_vpn_configs(json);
        if let Ok(mut g) = self.configs.lock() {
            *g = parsed;
        }
    }

    pub fn snapshot_configs(&self) -> Vec<AmneziaConfigEntry> {
        self.configs
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn shutdown(&self) {
        self.manager.shutdown();
    }
}

pub fn sync_vpn_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let (cfg, lang) = ctrl
        .settings
        .lock()
        .map(|s| (s.amnezia.clone(), s.language))
        .unwrap_or_default();
    let status = ctrl.vpn.manager.status(&cfg);

    let mode_label = match lang {
        Language::Ru => cfg.mode.label_ru(),
        Language::En => cfg.mode.label_en(),
    };
    let dot_state = if status.error && cfg.mode != AmneziaMode::Off {
        3 // Red on failover failure
    } else if cfg.mode == AmneziaMode::Off {
        0 // Gray
    } else if status.running || cfg.mode == AmneziaMode::Always {
        2 // Green
    } else {
        1 // Blue (Auto standby)
    };

    let mc = ui.global::<MiniConsoleState>();
    mc.set_vpn_dot_state(dot_state);
    mc.set_vpn_mode_label(SharedString::from(mode_label));
    mc.set_vpn_status_tooltip(SharedString::from(status.status_note.as_str()));

    let rows: Vec<AmneziaConfigRow> = cfg
        .configs_meta
        .iter()
        .map(|m| AmneziaConfigRow {
            id: SharedString::from(m.id.as_str()),
            name: SharedString::from(m.name.as_str()),
            priority: m.priority as i32,
            endpoint: SharedString::from(m.endpoint.as_str()),
            protocol_tag: SharedString::from(m.protocol_tag.as_str()),
            active: (!status.active_config_id.is_empty() && status.active_config_id == m.id)
                || (!cfg.active_config_id.is_empty() && cfg.active_config_id == m.id),
        })
        .collect();

    let vs = ui.global::<VpnState>();
    vs.set_mode_index(cfg.mode.as_index());
    vs.set_error_state(status.error);
    vs.set_running(status.running);
    vs.set_proxy_installed(status.proxy_installed);
    vs.set_proxy_path_hint(SharedString::from(status.proxy_path_hint));
    vs.set_fallback_to_direct(cfg.fallback_to_direct);
    vs.set_active_config_name(SharedString::from(status.active_config_name));
    vs.set_status_note(SharedString::from(status.status_note));
    vs.set_configs(ModelRc::new(VecModel::from(rows)));
}

pub fn wire_vpn_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let vs = ui.global::<VpnState>();
    let mc = ui.global::<MiniConsoleState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        mc.on_cycle_vpn_mode(move || {
            let next = c.mutate_settings(|s| {
                s.amnezia.mode = s.amnezia.mode.cycle();
            });
            if next.amnezia.mode == AmneziaMode::Off {
                c.vpn.manager.shutdown();
                c.vpn.manager.clear_error();
            }
            let lbl = match next.language {
                Language::Ru => next.amnezia.mode.label_ru(),
                Language::En => next.amnezia.mode.label_en(),
            };
            show_toast(&c.runtime, &w, format!("AmneziaWG: {lbl}"));
            if let Some(win) = w.upgrade() {
                sync_vpn_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_set_mode(move |idx| {
            let mode = AmneziaMode::from_index(idx);
            c.mutate_settings(|s| s.amnezia.mode = mode);
            if mode == AmneziaMode::Off {
                c.vpn.manager.shutdown();
                c.vpn.manager.clear_error();
            }
            if let Some(win) = w.upgrade() {
                sync_vpn_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_toggle_fallback_direct(move || {
            c.mutate_settings(|s| s.amnezia.fallback_to_direct = !s.amnezia.fallback_to_direct);
            if let Some(win) = w.upgrade() {
                sync_vpn_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_select_config(move |id| {
            let id_str = id.to_string();
            c.mutate_settings(|s| s.amnezia.active_config_id = id_str.clone());
            c.vpn.manager.clear_error();
            let configs = c.vpn.snapshot_configs();
            if let Some(entry) = configs.into_iter().find(|cfg| cfg.id == id_str) {
                let c_bg = Arc::clone(&c);
                let w_bg = w.clone();
                c.runtime.spawn_blocking(move || {
                    match c_bg.vpn.manager.ensure_started_for_config(&entry) {
                        Ok(url) => {
                            c_bg.logger
                                .info(format!("AmneziaWG active profile '{}' -> {url}", entry.name));
                            show_toast(&c_bg.runtime, &w_bg, format!("AmneziaWG: {}", entry.name));
                        }
                        Err(err) => {
                            c_bg.logger.warn(err.clone());
                            show_toast(&c_bg.runtime, &w_bg, err);
                        }
                    }
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = w_bg.upgrade() {
                            sync_vpn_ui(&c_bg, &win);
                        }
                    });
                });
            } else if let Some(win) = w.upgrade() {
                sync_vpn_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_remove_config(move |id| {
            let target = id.to_string();
            let updated_list = {
                let mut guard = c.vpn.configs.lock().unwrap_or_else(|e| e.into_inner());
                guard.retain(|entry| entry.id != target);
                for (i, entry) in guard.iter_mut().enumerate() {
                    entry.priority = (i as u8 + 1).min(3);
                }
                guard.clone()
            };
            persist_vpn_configs(&c, &updated_list);
            if let Some(win) = w.upgrade() {
                sync_vpn_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_import_conf_file(move || {
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let Some(path) = pick_vpn_conf_file() else {
                    return;
                };
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(ToOwned::to_owned);
                match fs::read_to_string(&path) {
                    Ok(raw) => import_vpn_payload(&c_bg, &w_bg, &raw, stem.as_deref()),
                    Err(err) => show_toast(&c_bg.runtime, &w_bg, format!("Ошибка чтения .conf: {err}")),
                }
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_import_from_text(move |raw| {
            import_vpn_payload(&c, &w, raw.as_str(), None);
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_import_from_clipboard(move || {
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || match get_clipboard_text() {
                Some(text) if !text.trim().is_empty() => {
                    import_vpn_payload(&c_bg, &w_bg, &text, None);
                }
                _ => show_toast(&c_bg.runtime, &w_bg, "Буфер обмена пуст."),
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_test_vpn_failover(move || {
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn(async move {
                let cfg = c_bg.settings.lock().map(|s| s.amnezia.clone()).unwrap_or_default();
                let configs = c_bg.vpn.snapshot_configs();
                let ordered = select_ordered_configs(&cfg, &configs);
                if ordered.is_empty() {
                    c_bg.vpn.manager.set_error("Нет конфигов AmneziaWG для проверки.");
                } else {
                    let mut ok_summary: Option<String> = None;
                    let mut last_err = String::new();
                    for entry in ordered {
                        let mgr = c_bg.vpn.manager.clone();
                        let e_cl = entry.clone();
                        let started = tokio::task::spawn_blocking(move || {
                            mgr.ensure_started_for_config(&e_cl)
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
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_download_vpn_proxy(move || {
            if c.storage.read_only {
                show_toast(&c.runtime, &w, "Режим только чтения: установка прокси недоступна.");
                return;
            }
            if let Some(win) = w.upgrade() {
                win.global::<VpnState>().set_proxy_downloading(true);
            }
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn(async move {
                let vpn_dir = c_bg.vpn.manager.vpn_dir();
                let res = download_vpn_proxy_binary(&vpn_dir, None).await;
                match res {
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
                                if let Ok(Ok(_)) = tokio::task::spawn_blocking(move || {
                                    mgr.ensure_started_for_config(&entry)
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
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_pick_vpn_proxy_binary(move || {
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let Some(src) = pick_executable_file() else {
                    return;
                };
                let vpn_dir = c_bg.vpn.manager.vpn_dir();
                match install_local_vpn_proxy_binary(&vpn_dir, &src) {
                    Ok(dst) => {
                        c_bg.vpn.manager.clear_error();
                        c_bg.logger.info(format!("Installed local VPN proxy -> {}", dst.display()));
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
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_rescan_vpn_proxy(move || {
            c.vpn.manager.clear_error();
            if let Some(win) = w.upgrade() {
                sync_vpn_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_pick_warp_endpoint(move |id| {
            crate::vpn_failover::pick_warp_endpoint_action(&c, w.clone(), id.to_string());
        });
    }
}

fn import_vpn_payload(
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

pub(crate) fn persist_vpn_configs(ctrl: &Arc<AppController>, list: &[AmneziaConfigEntry]) {
    let json = serde_json::to_string(list).unwrap_or_else(|_| "[]".to_string());
    let metas = list.iter().map(AmneziaConfigEntry::to_meta).collect();
    persist_secret_mutation(ctrl, |b| b.amnezia_configs_json = json);
    ctrl.mutate_settings(|s| {
        s.amnezia.configs_meta = metas;
        if !list.iter().any(|c| c.id == s.amnezia.active_config_id) {
            s.amnezia.active_config_id = list.first().map(|c| c.id.clone()).unwrap_or_default();
        }
    });
}
