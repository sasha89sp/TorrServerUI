use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use torrserver_core::EngineMode;
use torrserver_infra::{detect_network_endpoints, discover_lan_torrservers};
use torrserver_ui::slint::{self, SharedString};
use torrserver_ui::MainWindow;

use crate::stage8_helpers::show_toast;
use crate::ui_sync::push_engine_settings_to_ui;
use crate::viewmodel::AppController;

static DISCOVERY_BUSY: AtomicBool = AtomicBool::new(false);

pub fn discover_lan_engine_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    if DISCOVERY_BUSY.swap(true, Ordering::AcqRel) {
        show_toast(&ctrl.runtime, &weak, "Поиск TorrServer в сети уже идёт…");
        return;
    }

    if let Some(win) = weak.upgrade() {
        win.set_engine_download_status(SharedString::from(
            "Поиск TorrServer и LAN-мостов в локальной сети (8091 / 8090)…",
        ));
    }

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let found = discover_lan_torrservers(260).await;
        DISCOVERY_BUSY.store(false, Ordering::Release);

        if found.is_empty() {
            let msg = "Серверы TorrServer (8091 / 8090) в локальной сети не найдены.".to_string();
            c.logger.info(&msg);
            show_toast(&c.runtime, &weak, msg.clone());
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = weak.upgrade() {
                    win.set_engine_download_status(SharedString::from(msg));
                }
            });
            return;
        }

        let current_url = c
            .settings
            .lock()
            .map(|s| s.engine.remote_url.trim().trim_end_matches('/').to_string())
            .unwrap_or_default();

        let pick_idx = found
            .iter()
            .position(|srv| srv.url.eq_ignore_ascii_case(&current_url))
            .map(|idx| (idx + 1) % found.len())
            .unwrap_or(0);
        let chosen = &found[pick_idx];

        let next = c.mutate_settings(|s| {
            s.engine.mode = EngineMode::Remote;
            s.engine.remote_url = chosen.url.clone();
        });
        let ep = detect_network_endpoints(next.engine.port);
        let role = if chosen.is_bridge { "LAN-мост" } else { "MatriX" };
        let status = format!(
            "Найден {role} ({}/{}, {}): {}",
            pick_idx + 1,
            found.len(),
            chosen.version,
            chosen.url
        );
        c.logger.info(&status);
        show_toast(&c.runtime, &weak, status.clone());

        let w_ui = weak.clone();
        let status_ui = status.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_ui.upgrade() {
                push_engine_settings_to_ui(&win, &next, &ep);
                win.set_engine_download_status(SharedString::from(status_ui));
            }
        });
    });
}

fn extract_lan_host(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))?;
    let host = rest.split(':').next()?.trim();
    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

/// Checks if the machine's LAN IPv4 changed since last launch/check and alerts the user to update Lampa/TV or pin IP via DHCP.
pub fn check_and_alert_lan_ip_change(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    endpoints: &torrserver_infra::NetworkEndpoints,
) {
    let Some(cur_ip) = endpoints.lan_url.as_deref().and_then(extract_lan_host) else {
        return;
    };
    let prev_ip = ctrl
        .settings
        .lock()
        .ok()
        .and_then(|s| {
            s.extra
                .get("last_known_lan_ip")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(ToOwned::to_owned)
        });

    if prev_ip.as_deref() == Some(cur_ip.as_str()) {
        return;
    }

    ctrl.mutate_settings(|s| {
        s.extra.insert(
            "last_known_lan_ip".to_string(),
            serde_json::Value::String(cur_ip.clone()),
        );
    });

    if let Some(old_ip) = prev_ip {
        let msg = format!(
            "LAN IP изменился ({old_ip} → {cur_ip}). Обновите адрес в Lampa/ТВ или закрепите IP в DHCP роутера."
        );
        ctrl.logger.warn(msg.clone());
        show_toast(&ctrl.runtime, weak, msg);
    }
}

pub fn refresh_endpoints_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let settings = ctrl_cl.settings.lock().map(|s| s.clone()).unwrap_or_default();
        let endpoints = detect_network_endpoints(settings.engine.port);
        check_and_alert_lan_ip_change(&ctrl_cl, &weak, &endpoints);
        crate::lan_bridge_app::sync_lan_bridge_state(&ctrl_cl);
        let c_ui = Arc::clone(&ctrl_cl);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                push_engine_settings_to_ui(&win, &settings, &endpoints);
                crate::downloads_bridge::sync_downloads_ui(&c_ui, &win);
            }
        });
    });
}

/// Derives the local router admin gateway URL (`http://a.b.c.1`) from the machine's LAN IPv4
/// and opens it in the system browser so the user can configure DHCP IP Reservation.
pub fn open_router_admin_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let port = c.settings.lock().map(|s| s.engine.port).unwrap_or(8090);
        let ep = detect_network_endpoints(port);
        let gw_url = ep
            .lan_url
            .as_deref()
            .and_then(extract_lan_host)
            .and_then(|ip| {
                let parts: Vec<&str> = ip.split('.').collect();
                if parts.len() == 4 {
                    Some(format!("http://{}.{}.{}.1", parts[0], parts[1], parts[2]))
                } else {
                    None
                }
            })
            .unwrap_or_else(|| "http://192.168.1.1".to_string());
        if let Err(err) = torrserver_platform::open_url_in_browser(&gw_url) {
            c.logger.warn(format!("Failed to open router {gw_url}: {err}"));
            show_toast(&c.runtime, &weak, format!("Не удалось открыть {gw_url}: {err}"));
        } else {
            show_toast(&c.runtime, &weak, format!("Открыт роутер: {gw_url}"));
        }
    });
}
