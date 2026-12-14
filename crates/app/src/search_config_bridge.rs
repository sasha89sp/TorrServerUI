use std::sync::Arc;
use torrserver_infra::{build_search_client, test_jacred_detailed};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, SearchState};

use crate::sync_security_bridge::persist_secret_mutation;
use crate::ui_sync::push_logs_to_ui;
use crate::viewmodel::AppController;
use crate::vpn_bridge::resolve_active_vpn_socks5h;

pub fn push_search_config_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let cfg = ctrl
        .settings
        .lock()
        .map(|s| s.search.clone())
        .unwrap_or_default();
    let has_cookie = !ctrl.search.current_cookie().trim().is_empty();
    let jacred_key = ctrl.search.current_jacred_api_key();
    let ss = ui.global::<SearchState>();
    ss.set_enable_rutor(cfg.enable_rutor);
    ss.set_enable_rutracker(cfg.enable_rutracker);
    ss.set_enable_jacred(cfg.enable_jacred);
    ss.set_rutor_url(SharedString::from(cfg.rutor_url.as_str()));
    ss.set_rutracker_url(SharedString::from(cfg.rutracker_url.as_str()));
    ss.set_jacred_url(SharedString::from(cfg.jacred_url.as_str()));
    ss.set_jacred_api_key(SharedString::from(jacred_key));
    ss.set_rutracker_proxy(SharedString::from(cfg.rutracker_proxy.as_str()));
    ss.set_has_rutracker_cookie(has_cookie);
    ss.set_show_inspector(cfg.show_search_inspector);
}

fn normalize_mirrors_or_default(raw: &str, defaults: &[&str]) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
        return defaults.join(", ");
    }
    torrserver_core::parse_mirror_list(trimmed, defaults).join(", ")
}

fn normalize_jacred_input(raw: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.is_empty() || lower == "auto" || lower == "all" {
        return "auto".to_string();
    }
    if trimmed.contains(',') || trimmed.contains(';') || trimmed.contains('\n') {
        return trimmed.to_string();
    }
    let clean = trimmed.trim_end_matches('/');
    if clean.starts_with("http://") || clean.starts_with("https://") {
        clean.to_string()
    } else if lower.contains(":9117")
        || lower.starts_with("127.0.0.1")
        || lower.starts_with("localhost")
    {
        format!("http://{clean}")
    } else {
        format!("https://{clean}")
    }
}

pub fn wire_search_config_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ss = ui.global::<SearchState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_save_search_sources(move |rutor_url, rutracker_url, jacred_url, jacred_key| {
            let rutor = normalize_mirrors_or_default(
                rutor_url.as_str(),
                torrserver_core::DEFAULT_RUTOR_MIRRORS,
            );
            let rutracker = normalize_mirrors_or_default(
                rutracker_url.as_str(),
                &["https://rutracker.org"],
            );
            let jacred = normalize_jacred_input(jacred_url.as_str());
            let key_trimmed = jacred_key.trim().to_string();

            c.mutate_settings(|s| {
                s.search.rutor_url = rutor.clone();
                s.search.rutracker_url = rutracker.clone();
                s.search.jacred_url = jacred.clone();
            });
            if let Ok(mut g) = c.search.jacred_api_key.lock() {
                *g = key_trimmed.clone();
            }
            persist_secret_mutation(&c, |b| b.jacred_api_key = key_trimmed);
            c.logger.info(format!(
                "Updated search sources (JacRed={jacred}, RuTor={rutor}, RuTracker={rutracker})"
            ));
            if let Some(win) = w.upgrade() {
                push_search_config_to_ui(&c, &win);
                let st = win.global::<SearchState>();
                st.set_jacred_test_status(SharedString::from("Настройки зеркал и источников сохранены."));
                st.set_status_note(SharedString::from(format!(
                    "Источники сохранены • JacRed: {jacred}"
                )));
                c.refresh_logs_in_ui(&win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_add_rutracker_onion_mirror(move || {
            let updated = c.mutate_settings(|s| {
                s.search.rutracker_url = torrserver_core::append_mirror_if_missing(
                    &s.search.rutracker_url,
                    torrserver_core::RUTRACKER_ONION_MIRROR,
                );
            });
            c.logger.info(format!(
                "Added official Tor v3 RuTracker onion mirror -> {}",
                updated.search.rutracker_url
            ));
            if let Some(win) = w.upgrade() {
                push_search_config_to_ui(&c, &win);
                win.global::<SearchState>().set_jacred_test_status(SharedString::from(
                    "Добавлено официальное Tor v3 .onion-зеркало RuTracker (маршрутизируется через встроенный Tor).",
                ));
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_set_jacred_preset(move |preset_url| {
            let jacred = normalize_jacred_input(preset_url.as_str());
            c.mutate_settings(|s| {
                s.search.jacred_url = jacred.clone();
                s.search.enable_jacred = true;
            });
            c.logger.info(format!("Selected JacRed preset: {jacred}"));
            if let Some(win) = w.upgrade() {
                push_search_config_to_ui(&c, &win);
                let label = if jacred == "auto" {
                    "Выбран пул из 12 публичных зеркал (одновременный поиск)".to_string()
                } else {
                    format!("Выбран сервер: {jacred}")
                };
                win.global::<SearchState>()
                    .set_jacred_test_status(SharedString::from(label));
                c.refresh_logs_in_ui(&win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_test_jacred(move |raw_url, raw_key| {
            let jacred = normalize_jacred_input(raw_url.as_str());
            let key = raw_key.trim().to_string();
            if let Some(win) = w.upgrade() {
                let st = win.global::<SearchState>();
                st.set_jacred_testing(true);
                let label = if jacred == "auto" {
                    "Проверка всех 12 публичных зеркал JacRed...".to_string()
                } else {
                    format!("Проверка {jacred}...")
                };
                st.set_jacred_test_status(SharedString::from(label));
            }
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn(async move {
                let proxy = resolve_active_vpn_socks5h(&c_bg);
                let client = build_search_client(proxy.as_deref(), 8);
                let msg = match test_jacred_detailed(&client, &jacred, &key).await {
                    Ok(report) => {
                        let via = if proxy.is_some() { " (AmneziaWG)" } else { "" };
                        let ok_list = report.ok_hosts.join(", ");
                        let summary = format!(
                            "✓ Ответили {}/{} зеркал{via}: {} разд. ({} мс) • Работают: {}",
                            report.responded, report.total, report.total_items, report.elapsed_ms, ok_list
                        );
                        c_bg.logger.info(format!(
                            "JacRed test OK ({jacred}): {}/{} hosts ({ok_list}), {} items in {}ms",
                            report.responded, report.total, report.total_items, report.elapsed_ms
                        ));
                        summary
                    }
                    Err(err) => {
                        c_bg.logger
                            .warn(format!("JacRed test failed ({jacred}): {err}"));
                        format!("Ошибка: {err}")
                    }
                };
                let logs = c_bg.logger.recent_events();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        let st = win.global::<SearchState>();
                        st.set_jacred_testing(false);
                        st.set_jacred_test_status(SharedString::from(msg));
                        push_logs_to_ui(&win, &logs);
                    }
                });
            });
        });
    }
}
