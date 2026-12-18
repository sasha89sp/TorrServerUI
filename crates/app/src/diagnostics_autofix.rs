//! «Починить в 1 клик» automated recovery pipeline in Diagnostics:
//! restarts unresponsive MatriX engine, clears stale VPN/Tor fail caches, probes AWG/tracker mirrors,
//! compacts poster cache + clears temp music cache, re-runs self-check, and reports summary in Russian.

use std::sync::Arc;
use torrserver_core::{format_bytes, AmneziaMode};
use torrserver_infra::{
    build_search_http_client, clear_music_temp_cache_all, compact_posters_cache,
    probe_vpn_tunnel, select_ordered_configs, test_jacred_connection,
};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{DiagnosticsState, MainWindow};

use crate::diagnostics_tasks::run_self_check_action;
use crate::engine_bridge::re_render_torrents_from_cache;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_bridge::sync_vpn_ui;

/// Returns whether native OS notifications are enabled (`settings.extra["os_notifications_enabled"]`, default `true`).
pub fn os_notifications_enabled(ctrl: &AppController) -> bool {
    ctrl.settings
        .lock()
        .ok()
        .and_then(|s| {
            s.extra
                .get("os_notifications_enabled")
                .and_then(|v| v.as_bool())
        })
        .unwrap_or(true)
}

/// Sends a native OS notification only if enabled in settings.
pub fn notify_os_if_enabled(ctrl: &AppController, title: &str, body: &str) {
    if os_notifications_enabled(ctrl) {
        torrserver_platform::send_os_notification(title, body);
    }
}

pub fn run_one_click_repair_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    if let Some(win) = weak.upgrade() {
        let ds = win.global::<DiagnosticsState>();
        if ds.get_repair_running() {
            return;
        }
        ds.set_repair_running(true);
        ds.set_status_note(SharedString::from("Выполняется автовосстановление..."));
    }

    let c = Arc::clone(ctrl);
    let w = weak;
    ctrl.runtime.spawn(async move {
        let mut steps: Vec<String> = Vec::new();

        // 1. Clear stale VPN/Tor fail cache & cooldowns
        c.vpn.manager.clear_fail_cache();
        c.vpn.manager.clear_tor_cooldown();
        steps.push("кэш сбоев VPN/Tor очищен".to_string());

        // 2. Restart local MatriX if offline
        let online_now = c.engine.telemetry.lock().map(|t| t.online).unwrap_or(false);
        let eng_cfg = c.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
        if !online_now {
            let mgr = c.engine.manager.clone();
            let cfg_cl = eng_cfg.clone();
            let restart_res = tokio::task::spawn_blocking(move || mgr.restart_local(&cfg_cl)).await;
            match restart_res {
                Ok(Ok(())) => steps.push("MatriX перезапущен".to_string()),
                Ok(Err(_)) => steps.push("MatriX: запуск пропущен (внешний/не найден)".to_string()),
                Err(_) => steps.push("MatriX: ошибка потока перезапуска".to_string()),
            }
        } else {
            steps.push("MatriX уже онлайн".to_string());
        }

        // 3. Probe configured AWG profiles (keep first working)
        let vpn_cfg = c.settings.lock().map(|s| s.amnezia.clone()).unwrap_or_default();
        let configs = c.vpn.snapshot_configs();
        let ordered = select_ordered_configs(&vpn_cfg, &configs);
        let mut active_proxy: Option<String> = None;
        if !ordered.is_empty() && vpn_cfg.mode != AmneziaMode::Off {
            let mut found_ok: Option<String> = None;
            for entry in ordered {
                let mgr = c.vpn.manager.clone();
                let backend = vpn_cfg.backend;
                let e_cl = entry.clone();
                if let Ok(Ok(socks)) = tokio::task::spawn_blocking(move || {
                    mgr.ensure_started_for_config_with_backend(&e_cl, backend)
                })
                .await
                {
                    if probe_vpn_tunnel(&socks).await.is_ok() {
                        active_proxy = Some(socks);
                        found_ok = Some(entry.name);
                        break;
                    }
                }
            }
            if let Some(name) = found_ok {
                steps.push(format!("AWG проверен ({name})"));
            } else {
                steps.push("AWG не ответил (проверьте конфиг/Tor)".to_string());
            }
        }

        // 4. Quick probe of tracker mirror endpoints using infra HTTP client (no direct reqwest in app)
        if let Ok(cli) = build_search_http_client(active_proxy.as_deref(), 6, 8) {
            let (rutor_url, jr_url) = c
                .settings
                .lock()
                .map(|s| (s.search.rutor_url.clone(), s.search.jacred_url.clone()))
                .unwrap_or_default();
            let jr_key = c.search.current_jacred_api_key();
            let rutor_target = if rutor_url.trim().is_empty() {
                "https://rutor.info/"
            } else {
                rutor_url.trim()
            };
            let rutor_ok = cli
                .get(rutor_target)
                .send()
                .await
                .map(|r| r.status().as_u16() < 500)
                .unwrap_or(false);
            let jr_ok = if !jr_url.trim().is_empty() {
                test_jacred_connection(&cli, jr_url.trim(), &jr_key)
                    .await
                    .is_ok()
            } else {
                false
            };
            steps.push(format!(
                "трекеры: RuTor={}, JacRed={}",
                if rutor_ok { "OK" } else { "блок/ожидание VPN" },
                if jr_ok { "OK" } else { "нет ответа" }
            ));
        }

        // 5. Compact posters cache & clear temp music cache
        let posters_dir = c.storage.paths.posters_dir.clone();
        let music_cache = c.music.music_cache_dir.clone();
        let freed_bytes = tokio::task::spawn_blocking(move || {
            let (_removed, p_bytes) = compact_posters_cache(&posters_dir);
            let m_bytes = clear_music_temp_cache_all(&music_cache);
            p_bytes + m_bytes
        })
        .await
        .unwrap_or(0);
        if freed_bytes > 0 {
            steps.push(format!("очищен кэш ({})", format_bytes(freed_bytes)));
        } else {
            steps.push("кэш в порядке".to_string());
        }

        let summary = format!("Готово: {}", steps.join(" • "));
        c.logger.info(format!("One-click repair completed: {summary}"));
        show_toast(&c.runtime, &w, summary.clone());

        let c_ui = Arc::clone(&c);
        let w_ui = w.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_ui.upgrade() {
                let ds = win.global::<DiagnosticsState>();
                ds.set_repair_running(false);
                ds.set_status_note(SharedString::from(summary));
                sync_vpn_ui(&c_ui, &win);
                re_render_torrents_from_cache(&c_ui, &win);
            }
        });
        run_self_check_action(&c, w);
    });
}
