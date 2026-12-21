use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use torrserver_core::{
    format_bytes, parse_secret_vpn_configs, AmneziaConfigEntry, AmneziaMode, Language,
    VpnBackendKind,
};
use torrserver_infra::AmneziaProxyManager;
use torrserver_platform::{get_clipboard_text, pick_vpn_conf_file, WinProxySnapshot};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{AmneziaConfigRow, MainWindow, MiniConsoleState, VpnState};

use crate::stage8_helpers::show_toast;
use crate::sync_security_bridge::persist_secret_mutation;
use crate::viewmodel::AppController;
pub use crate::vpn_failover::{
    resolve_active_vpn_socks5h, resolve_proxy_for_url, run_search_with_vpn_failover,
    run_top_period_with_vpn_failover,
};

pub struct VpnContext {
    pub manager: AmneziaProxyManager,
    pub configs: Mutex<Vec<AmneziaConfigEntry>>,
    pub sys_proxy_enabled: AtomicBool,
    pub sys_proxy_saved: Mutex<Option<WinProxySnapshot>>,
}

impl VpnContext {
    pub fn new(
        vpn_dir: PathBuf,
        tor_dir: PathBuf,
        local_socks_port: u16,
        tor_socks_port: u16,
        rt_handle: tokio::runtime::Handle,
        initial_json: &str,
    ) -> Self {
        Self {
            manager: AmneziaProxyManager::new(
                vpn_dir,
                tor_dir,
                local_socks_port,
                tor_socks_port,
                rt_handle,
            ),
            configs: Mutex::new(parse_secret_vpn_configs(initial_json)),
            sys_proxy_enabled: AtomicBool::new(false),
            sys_proxy_saved: Mutex::new(None),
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
        crate::vpn_sysproxy::disable_windows_sys_proxy_sync(self);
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
        3
    } else if cfg.mode == AmneziaMode::Off {
        0
    } else if status.running || status.tor.running || cfg.mode == AmneziaMode::Always {
        2
    } else {
        1
    };

    let traffic = ctrl.vpn.manager.traffic_snapshot();
    let sess_str = format_bytes(traffic.session_total());
    let month_str = format!("{} ({})", format_bytes(traffic.month_total()), traffic.month_key);
    let total_str = format_bytes(traffic.all_time_total());
    let detail_str = format!(
        "↓ {}  ↑ {} (сессия)",
        format_bytes(traffic.session_rx),
        format_bytes(traffic.session_tx)
    );
    let full_tooltip = format!(
        "{}\nТрафик поиска (VPN/Tor): сессия {} • месяц {} • всего {}",
        status.status_note,
        sess_str,
        format_bytes(traffic.month_total()),
        total_str
    );

    let mc = ui.global::<MiniConsoleState>();
    mc.set_vpn_dot_state(dot_state);
    mc.set_vpn_mode_label(SharedString::from(mode_label));
    mc.set_vpn_status_tooltip(SharedString::from(full_tooltip.as_str()));
    mc.set_tor_running(status.tor.running);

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
    vs.set_backend_index(cfg.backend.as_index());
    vs.set_active_backend_label(SharedString::from(status.active_backend_label));
    vs.set_error_state(status.error);
    vs.set_running(status.running);
    vs.set_proxy_installed(status.proxy_installed);
    vs.set_proxy_path_hint(SharedString::from(status.proxy_path_hint));
    vs.set_fallback_to_direct(cfg.fallback_to_direct);
    vs.set_active_config_name(SharedString::from(status.active_config_name));
    vs.set_status_note(SharedString::from(status.status_note));
    vs.set_tor_enabled(cfg.tor.enabled);
    vs.set_tor_running(status.tor.running);
    vs.set_tor_bootstrapping(status.tor.bootstrapping);
    vs.set_tor_bridges_text(SharedString::from(cfg.tor.bridges_text.as_str()));
    vs.set_tor_status_note(SharedString::from(status.tor.status_note));
    vs.set_traffic_session_text(SharedString::from(sess_str));
    vs.set_traffic_month_text(SharedString::from(month_str));
    vs.set_traffic_total_text(SharedString::from(total_str));
    vs.set_traffic_detail_text(SharedString::from(detail_str));
    vs.set_configs(ModelRc::new(VecModel::from(rows)));
    crate::tor_bridge::sync_tor_extra_ui(ctrl, ui);
    crate::vpn_sysproxy::sync_sys_proxy_ui(ctrl, ui);
}

pub fn sync_vpn_traffic_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let traffic = ctrl.vpn.manager.traffic_snapshot();
    let sess_str = format_bytes(traffic.session_total());
    let month_str = format!("{} ({})", format_bytes(traffic.month_total()), traffic.month_key);
    let total_str = format_bytes(traffic.all_time_total());
    let detail_str = format!(
        "↓ {}  ↑ {} (сессия)",
        format_bytes(traffic.session_rx),
        format_bytes(traffic.session_tx)
    );
    let vs = ui.global::<VpnState>();
    vs.set_traffic_session_text(SharedString::from(sess_str.as_str()));
    vs.set_traffic_month_text(SharedString::from(month_str.as_str()));
    vs.set_traffic_total_text(SharedString::from(total_str.as_str()));
    vs.set_traffic_detail_text(SharedString::from(detail_str.as_str()));

    let status_note = vs.get_status_note().to_string();
    let full_tooltip = format!(
        "{}\nТрафик поиска (VPN/Tor): сессия {} • месяц {} • всего {}",
        status_note,
        sess_str,
        format_bytes(traffic.month_total()),
        total_str
    );
    ui.global::<MiniConsoleState>()
        .set_vpn_status_tooltip(SharedString::from(full_tooltip.as_str()));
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
            crate::activity_traces::record_quick_action("Сеть", torrserver_core::ActivityStatus::Success, format!("Режим AmneziaWG: {lbl}"), "AmneziaWG", "");
            if let Some(win) = w.upgrade() { sync_vpn_ui(&c, &win); }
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
        vs.on_set_backend(move |idx| {
            let backend = VpnBackendKind::from_index(idx);
            c.mutate_settings(|s| s.amnezia.backend = backend);
            c.vpn.manager.shutdown();
            c.vpn.manager.clear_error();
            c.logger
                .info(format!("Switched AmneziaWG backend -> {:?}", backend));
            show_toast(&c.runtime, &w, format!("Движок AWG: {}", backend.label_ru()));
            if let Some(win) = w.upgrade() {
                sync_vpn_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_toggle_tor_enabled(move || {
            let updated = c.mutate_settings(|s| {
                s.amnezia.tor.enabled = !s.amnezia.tor.enabled;
            });
            if !updated.amnezia.tor.enabled {
                c.vpn.manager.shutdown_tor();
            } else {
                c.vpn.manager.clear_tor_cooldown();
            }
            if let Some(win) = w.upgrade() {
                sync_vpn_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_save_tor_bridges(move |raw| {
            let text = raw.trim().to_string();
            c.mutate_settings(|s| {
                s.amnezia.tor.bridges_text = text.clone();
            });
            c.vpn.manager.shutdown_tor();
            c.vpn.manager.clear_tor_cooldown();
            let count = text
                .lines()
                .flat_map(|l| l.split(';'))
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .count();
            c.logger
                .info(format!("Updated embedded Tor bridges ({count} lines)"));
            show_toast(
                &c.runtime,
                &w,
                if count == 0 {
                    "Tor-мосты очищены (прямое подключение к Tor)".to_string()
                } else {
                    format!("Сохранено Tor-мостов: {count}")
                },
            );
            if let Some(win) = w.upgrade() {
                sync_vpn_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_test_tor_connection(move || {
            crate::vpn_warp::test_tor_connection_action(&c, w.clone());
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
            let backend = c
                .mutate_settings(|s| s.amnezia.active_config_id = id_str.clone())
                .amnezia
                .backend;
            c.vpn.manager.clear_error();
            let configs = c.vpn.snapshot_configs();
            if let Some(entry) = configs.into_iter().find(|cfg| cfg.id == id_str) {
                let c_bg = Arc::clone(&c);
                let w_bg = w.clone();
                c.runtime.spawn_blocking(move || {
                    match c_bg
                        .vpn
                        .manager
                        .ensure_started_for_config_with_backend(&entry, backend)
                    {
                        Ok(url) => {
                            if let Some(notice) = c_bg.vpn.manager.take_fallback_notice() {
                                c_bg.logger.warn(notice.clone());
                                show_toast(&c_bg.runtime, &w_bg, notice);
                            } else {
                                c_bg.logger.info(format!(
                                    "AmneziaWG active profile '{}' -> {url}",
                                    entry.name
                                ));
                                show_toast(&c_bg.runtime, &w_bg, format!("AmneziaWG: {}", entry.name));
                            }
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
                    Ok(raw) => {
                        crate::vpn_warp::import_vpn_payload(&c_bg, &w_bg, &raw, stem.as_deref())
                    }
                    Err(err) => {
                        show_toast(&c_bg.runtime, &w_bg, format!("Ошибка чтения .conf: {err}"))
                    }
                }
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_import_from_text(move |raw| {
            crate::vpn_warp::import_vpn_payload(&c, &w, raw.as_str(), None);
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
                    crate::vpn_warp::import_vpn_payload(&c_bg, &w_bg, &text, None);
                }
                _ => show_toast(&c_bg.runtime, &w_bg, "Буфер обмена пуст."),
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_test_vpn_failover(move || {
            crate::vpn_warp::test_vpn_failover_action(&c, w.clone());
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_download_vpn_proxy(move || {
            crate::vpn_warp::download_vpn_proxy_action(&c, w.clone());
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_pick_vpn_proxy_binary(move || {
            crate::vpn_warp::pick_vpn_proxy_binary_action(&c, w.clone());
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
            crate::vpn_warp::pick_warp_endpoint_action(&c, w.clone(), id.to_string());
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_reset_traffic_stats(move || {
            let fresh = c.vpn.manager.reset_traffic_stats();
            c.mutate_settings(|s| s.amnezia.traffic = fresh);
            c.logger.info("VPN/Tor search traffic counters reset");
            show_toast(&c.runtime, &w, "Счётчик трафика поиска (VPN/Tor) сброшен");
            if let Some(win) = w.upgrade() {
                sync_vpn_ui(&c, &win);
            }
        });
    }

    crate::tor_bridge::wire_tor_extra_callbacks(ctrl, ui);
    crate::vpn_sysproxy::wire_sys_proxy_callbacks(ctrl, ui);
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
