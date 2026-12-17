use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::SysProxyTarget;
use torrserver_infra::select_ordered_configs;
use torrserver_platform::{
    cleanup_stale_asrx_win_proxy, enable_windows_system_proxy, restore_windows_system_proxy,
    supports_windows_system_proxy,
};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, MiniConsoleState, VpnState};

use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_bridge::sync_vpn_ui;

pub fn cleanup_stale_win_proxy_on_startup(ctrl: &AppController) {
    if !supports_windows_system_proxy() {
        return;
    }
    let port = ctrl
        .settings
        .lock()
        .map(|s| s.amnezia.sys_proxy_port)
        .unwrap_or(10810);
    if cleanup_stale_asrx_win_proxy(port) {
        ctrl.logger.warn(
            "Cleaned up stale Windows System Proxy left from a previous non-clean exit",
        );
    }
}

pub fn sync_sys_proxy_ui(ctrl: &AppController, ui: &MainWindow) {
    let target = ctrl
        .settings
        .lock()
        .map(|s| s.amnezia.sys_proxy_target)
        .unwrap_or_default();
    let enabled = ctrl.vpn.sys_proxy_enabled.load(Ordering::SeqCst);
    let port = ctrl.vpn.manager.system_http_bridge_port();

    let note = if !supports_windows_system_proxy() {
        "Системный прокси ОС доступен на Windows x64".to_string()
    } else if enabled {
        let p = port.unwrap_or(10810);
        format!(
            "Активен: 127.0.0.1:{p} → {} (браузеры и программы Windows)",
            target.label_ru()
        )
    } else {
        format!(
            "Выкл (при включении пойдёт через {})",
            target.label_ru()
        )
    };

    let vs = ui.global::<VpnState>();
    vs.set_sys_proxy_enabled(enabled);
    vs.set_sys_proxy_target_index(target.as_index());
    vs.set_sys_proxy_note(SharedString::from(note.as_str()));

    let mc = ui.global::<MiniConsoleState>();
    mc.set_sys_proxy_enabled(enabled);
    mc.set_sys_proxy_target_index(target.as_index());
}

pub fn disable_windows_sys_proxy_sync(ctrl: &crate::vpn_bridge::VpnContext) {
    let was_enabled = ctrl.sys_proxy_enabled.swap(false, Ordering::SeqCst);
    ctrl.manager.stop_system_http_bridge();
    if was_enabled {
        let prev = ctrl
            .sys_proxy_saved
            .lock()
            .ok()
            .and_then(|mut g| g.take());
        let _ = restore_windows_system_proxy(prev.as_ref());
    }
}

pub fn toggle_windows_sys_proxy_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
) {
    if !supports_windows_system_proxy() {
        show_toast(
            &ctrl.runtime,
            &weak,
            "Системный прокси без прав админа поддерживается только на Windows",
        );
        return;
    }

    if ctrl.vpn.sys_proxy_enabled.load(Ordering::SeqCst) {
        let c = Arc::clone(ctrl);
        let w = weak.clone();
        ctrl.runtime.spawn_blocking(move || {
            disable_windows_sys_proxy_sync(&c.vpn);
            c.logger.info("Windows System Proxy disabled");
            show_toast(&c.runtime, &w, "Системный прокси Windows выключен");
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w.upgrade() {
                    sync_vpn_ui(&c, &win);
                }
            });
        });
        return;
    }

    if let Some(win) = weak.upgrade() {
        win.global::<VpnState>().set_sys_proxy_busy(true);
    }

    let c = Arc::clone(ctrl);
    let w = weak.clone();
    ctrl.runtime.spawn(async move {
        let (cfg, configs) = {
            let amz = c
                .settings
                .lock()
                .map(|s| s.amnezia.clone())
                .unwrap_or_default();
            let list = c.vpn.snapshot_configs();
            (amz, list)
        };

        let upstream_res: Result<u16, String> = match cfg.sys_proxy_target {
            SysProxyTarget::Tor => match c.vpn.manager.ensure_tor_started_interactive(&cfg.tor).await {
                Ok(_) => Ok(cfg.tor.effective_port()),
                Err(e) => Err(format!("Не удалось запустить Tor: {e}")),
            },
            SysProxyTarget::Awg => {
                let ordered = select_ordered_configs(&cfg, &configs);
                if let Some(first) = ordered.into_iter().next() {
                    let c_awg = Arc::clone(&c);
                    let backend = cfg.backend;
                    let awg_res = tokio::task::spawn_blocking(move || {
                        c_awg
                            .vpn
                            .manager
                            .ensure_started_for_config_with_backend(&first, backend)
                    })
                    .await
                    .unwrap_or_else(|e| Err(format!("Ошибка запуска AmneziaWG: {e}")));
                    match awg_res {
                        Ok(_) => Ok(cfg.local_socks_port),
                        Err(e) => Err(format!("Не удалось запустить AmneziaWG: {e}")),
                    }
                } else {
                    Err("Нет импортированных конфигов AmneziaWG (переключите цель на Tor или добавьте конфиг)".to_string())
                }
            }
        };

        let final_res = match upstream_res {
            Ok(socks_port) => {
                let pref_port = cfg.sys_proxy_port;
                let c_bridge = Arc::clone(&c);
                tokio::task::spawn_blocking(move || {
                    let bound_port = c_bridge
                        .vpn
                        .manager
                        .start_system_http_bridge(pref_port, socks_port)?;
                    match enable_windows_system_proxy(bound_port) {
                        Ok(snap) => {
                            if let Ok(mut guard) = c_bridge.vpn.sys_proxy_saved.lock() {
                                *guard = Some(snap);
                            }
                            c_bridge.vpn.sys_proxy_enabled.store(true, Ordering::SeqCst);
                            Ok(bound_port)
                        }
                        Err(err) => {
                            c_bridge.vpn.manager.stop_system_http_bridge();
                            Err(err)
                        }
                    }
                })
                .await
                .unwrap_or_else(|e| Err(format!("Ошибка моста прокси: {e}")))
            }
            Err(e) => Err(e),
        };

        match final_res {
            Ok(port) => {
                let msg = format!(
                    "Системный прокси Windows включён: 127.0.0.1:{port} ({})",
                    cfg.sys_proxy_target.label_ru()
                );
                c.logger.info(msg.clone());
                show_toast(&c.runtime, &w, msg);
            }
            Err(err) => {
                c.logger.warn(format!("Windows System Proxy failed: {err}"));
                show_toast(&c.runtime, &w, err);
            }
        }

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w.upgrade() {
                win.global::<VpnState>().set_sys_proxy_busy(false);
                sync_vpn_ui(&c, &win);
            }
        });
    });
}

pub fn set_sys_proxy_target_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    idx: i32,
) {
    let target = SysProxyTarget::from_index(idx);
    ctrl.mutate_settings(|s| s.amnezia.sys_proxy_target = target);
    let was_running = ctrl.vpn.sys_proxy_enabled.load(Ordering::SeqCst);
    if was_running {
        disable_windows_sys_proxy_sync(&ctrl.vpn);
        show_toast(
            &ctrl.runtime,
            &weak,
            format!(
                "Цель прокси изменена на {} — нажмите ещё раз, чтобы перезапустить",
                target.label_ru()
            ),
        );
    }
    if let Some(win) = weak.upgrade() {
        sync_vpn_ui(ctrl, &win);
    }
}

pub fn wire_sys_proxy_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let vs = ui.global::<VpnState>();
    let mc = ui.global::<MiniConsoleState>();
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_toggle_sys_proxy(move || toggle_windows_sys_proxy_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        mc.on_toggle_sys_proxy(move || toggle_windows_sys_proxy_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        vs.on_set_sys_proxy_target(move |idx| set_sys_proxy_target_action(&c, w.clone(), idx));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        mc.on_cycle_sys_proxy_target(move || {
            let cur = c
                .settings
                .lock()
                .map(|s| s.amnezia.sys_proxy_target)
                .unwrap_or_default();
            let next_idx = if cur == SysProxyTarget::Awg { 1 } else { 0 };
            set_sys_proxy_target_action(&c, w.clone(), next_idx);
        });
    }
}
