//! Extra Tor UX actions: 1-click `lyrebird` installer, bridge batch paste & TCP reachability probe,
//! circuit rotation («Новая цепочка»), idle auto-sleep cycle, and live bootstrap progress sync.

use std::sync::Arc;
use torrserver_infra::{
    download_lyrebird_binary, extract_bridge_lines_from_text, probe_bridges_reachability,
    probe_tor_tunnel, select_ordered_configs,
};
use torrserver_platform::get_clipboard_text;
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, MiniConsoleState, VpnState};

use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_bridge::sync_vpn_ui;

const IDLE_SLEEP_STEPS: [u32; 4] = [0, 10, 15, 30];

pub fn sync_tor_extra_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let tor_cfg = ctrl
        .settings
        .lock()
        .map(|s| s.amnezia.tor.clone())
        .unwrap_or_default();
    let st = ctrl.vpn.manager.tor_status(&tor_cfg);

    let mc = ui.global::<MiniConsoleState>();
    mc.set_tor_running(st.running);
    mc.set_tor_bootstrapping(st.bootstrapping);
    mc.set_tor_bootstrap_pct(st.bootstrap_pct as i32);

    let vs = ui.global::<VpnState>();
    vs.set_tor_bootstrap_pct(st.bootstrap_pct as i32);
    vs.set_tor_bootstrap_stage(SharedString::from(st.bootstrap_stage));
    vs.set_tor_pt_installed(st.pt_installed);
    vs.set_tor_idle_sleep_min(tor_cfg.idle_sleep_minutes as i32);
}

pub fn wire_tor_extra_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let vs = ui.global::<VpnState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_install_tor_lyrebird(move || {
            install_tor_lyrebird_action(&c, w.clone());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_paste_and_probe_tor_bridges(move || {
            paste_and_probe_tor_bridges_action(&c, w.clone());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_rotate_tor_circuit(move || {
            rotate_tor_circuit_action(&c, w.clone());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_cycle_tor_idle_sleep(move || {
            let next = c
                .mutate_settings(|s| {
                    let cur = s.amnezia.tor.idle_sleep_minutes;
                    let idx = IDLE_SLEEP_STEPS
                        .iter()
                        .position(|&v| v == cur)
                        .unwrap_or(2);
                    s.amnezia.tor.idle_sleep_minutes =
                        IDLE_SLEEP_STEPS[(idx + 1) % IDLE_SLEEP_STEPS.len()];
                })
                .amnezia
                .tor
                .idle_sleep_minutes;
            let msg = if next == 0 {
                "Автосон Tor отключён".to_string()
            } else {
                format!("Автосон Tor при простое: {next} мин")
            };
            show_toast(&c.runtime, &w, msg);
            if let Some(win) = w.upgrade() {
                sync_vpn_ui(&c, &win);
            }
        });
    }
}

/// Polls Tor bootstrap percent/stage every 700ms while connecting so the UI progress bar updates live.
pub fn spawn_tor_progress_poller(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    let w = weak.clone();
    ctrl.runtime.spawn(async move {
        for _ in 0..90 {
            tokio::time::sleep(std::time::Duration::from_millis(700)).await;
            let tor_cfg = c
                .settings
                .lock()
                .map(|s| s.amnezia.tor.clone())
                .unwrap_or_default();
            let st = c.vpn.manager.tor_status(&tor_cfg);
            let still_boot = st.bootstrapping;
            let c_ui = Arc::clone(&c);
            let w_ui = w.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w_ui.upgrade() {
                    sync_tor_extra_ui(&c_ui, &win);
                    win.global::<VpnState>()
                        .set_tor_status_note(SharedString::from(st.status_note));
                }
            });
            if !still_boot {
                break;
            }
        }
    });
}

pub fn install_tor_lyrebird_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    if ctrl.storage.read_only {
        show_toast(
            &ctrl.runtime,
            &weak,
            "Режим только чтения: установка lyrebird недоступна.",
        );
        return;
    }
    if let Some(win) = weak.upgrade() {
        win.global::<VpnState>().set_tor_pt_installing(true);
        win.global::<VpnState>().set_tor_status_note(SharedString::from(
            "Загрузка официального модуля lyrebird (Tor Expert Bundle)...",
        ));
    }
    let c = Arc::clone(ctrl);
    let w = weak;
    ctrl.runtime.spawn(async move {
        let (cfg, configs) = (
            c.settings
                .lock()
                .map(|s| s.amnezia.clone())
                .unwrap_or_default(),
            c.vpn.snapshot_configs(),
        );
        let proxy_url = if !select_ordered_configs(&cfg, &configs).is_empty()
            && c.vpn.manager.status(&cfg).running
        {
            Some(c.vpn.manager.socks5h_url())
        } else {
            None
        };
        let tor_dir = c.vpn.manager.tor_dir();
        let res = download_lyrebird_binary(&tor_dir, proxy_url.as_deref()).await;
        let msg = match res {
            Ok((path, label)) => {
                c.vpn.manager.clear_tor_cooldown();
                c.logger
                    .info(format!("Installed {label} -> {}", path.display()));
                format!("Установлен {label} в UserData/tor/")
            }
            Err(err) => {
                c.logger.warn(format!("lyrebird install failed: {err}"));
                err
            }
        };
        show_toast(&c.runtime, &w, msg.clone());
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w.upgrade() {
                let vs = win.global::<VpnState>();
                vs.set_tor_pt_installing(false);
                vs.set_tor_status_note(SharedString::from(msg));
                sync_vpn_ui(&c, &win);
            }
        });
    });
}

pub fn paste_and_probe_tor_bridges_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
) {
    if let Some(win) = weak.upgrade() {
        win.global::<VpnState>().set_tor_bridges_probing(true);
        win.global::<VpnState>().set_tor_status_note(SharedString::from(
            "Чтение буфера обмена и проверка доступности мостов...",
        ));
    }
    let c = Arc::clone(ctrl);
    let w = weak;
    ctrl.runtime.spawn(async move {
        let existing_text = c
            .settings
            .lock()
            .map(|s| s.amnezia.tor.bridges_text.clone())
            .unwrap_or_default();
        let clip_text = tokio::task::spawn_blocking(get_clipboard_text)
            .await
            .ok()
            .flatten()
            .unwrap_or_default();
        let source = if !clip_text.trim().is_empty() {
            clip_text
        } else {
            existing_text
        };
        let extracted = extract_bridge_lines_from_text(&source);
        let report = probe_bridges_reachability(extracted).await;
        if !report.alive_lines.is_empty() {
            let merged = report.alive_lines.join("\n");
            c.mutate_settings(|s| {
                s.amnezia.tor.bridges_text = merged;
            });
            c.vpn.manager.shutdown_tor();
            c.vpn.manager.clear_tor_cooldown();
            c.logger
                .info(format!("Tor bridge probe: {}", report.summary_ru));
        }
        let msg = report.summary_ru;
        show_toast(&c.runtime, &w, msg.clone());
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w.upgrade() {
                let vs = win.global::<VpnState>();
                vs.set_tor_bridges_probing(false);
                vs.set_tor_status_note(SharedString::from(msg));
                sync_vpn_ui(&c, &win);
            }
        });
    });
}

pub fn rotate_tor_circuit_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let tor_cfg = ctrl
        .settings
        .lock()
        .map(|s| s.amnezia.tor.clone())
        .unwrap_or_default();
    if !tor_cfg.enabled {
        show_toast(&ctrl.runtime, &weak, "Сначала включите встроенный Tor в настройках.");
        return;
    }
    if let Some(win) = weak.upgrade() {
        let vs = win.global::<VpnState>();
        vs.set_tor_bootstrapping(true);
        vs.set_tor_bootstrap_pct(5);
        vs.set_tor_bootstrap_stage(SharedString::from(
            "Смена цепочки Tor (новый выходной IP)...",
        ));
    }
    spawn_tor_progress_poller(ctrl, &weak);
    let c = Arc::clone(ctrl);
    let w = weak;
    ctrl.runtime.spawn(async move {
        let msg = match c.vpn.manager.rotate_tor_circuit(&tor_cfg).await {
            Ok(socks) => match probe_tor_tunnel(&socks).await {
                Ok(trace) => {
                    c.logger
                        .info(format!("Tor circuit rotated OK: {trace}"));
                    format!("Новая цепочка Tor готова: {trace}")
                }
                Err(err) => {
                    format!("Цепочка перестроена ({socks}), но проверка выхода ответила: {err}")
                }
            },
            Err(err) => {
                c.logger.warn(format!("Tor circuit rotate failed: {err}"));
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
