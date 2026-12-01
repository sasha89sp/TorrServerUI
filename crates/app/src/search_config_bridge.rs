use std::sync::Arc;
use torrserver_infra::{build_search_client, test_jacred_connection};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, SearchState};

use crate::search_bridge::push_search_config_to_ui;
use crate::sync_security_bridge::persist_secret_mutation;
use crate::ui_sync::push_logs_to_ui;
use crate::viewmodel::AppController;
use crate::vpn_bridge::resolve_active_vpn_socks5h;

fn normalize_url_or_default(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        fallback.to_string()
    } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    }
}

pub fn wire_search_config_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ss = ui.global::<SearchState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_save_search_sources(move |rutor_url, rutracker_url, jacred_url, jacred_key| {
            let rutor = normalize_url_or_default(rutor_url.as_str(), "https://rutor.info");
            let rutracker =
                normalize_url_or_default(rutracker_url.as_str(), "https://rutracker.org");
            let jacred = normalize_url_or_default(jacred_url.as_str(), "https://jacred.xyz");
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
                st.set_jacred_test_status(SharedString::from("Настройки источников сохранены."));
                st.set_status_note(SharedString::from(format!("Источники сохранены • JacRed: {jacred}")));
                c.refresh_logs_in_ui(&win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_set_jacred_preset(move |preset_url| {
            let jacred = normalize_url_or_default(preset_url.as_str(), "https://jacred.xyz");
            c.mutate_settings(|s| {
                s.search.jacred_url = jacred.clone();
                s.search.enable_jacred = true;
            });
            c.logger.info(format!("Selected JacRed preset: {jacred}"));
            if let Some(win) = w.upgrade() {
                push_search_config_to_ui(&c, &win);
                win.global::<SearchState>()
                    .set_jacred_test_status(SharedString::from(format!("Выбран сервер: {jacred}")));
                c.refresh_logs_in_ui(&win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_test_jacred(move |raw_url, raw_key| {
            let jacred = normalize_url_or_default(raw_url.as_str(), "https://jacred.xyz");
            let key = raw_key.trim().to_string();
            if let Some(win) = w.upgrade() {
                let st = win.global::<SearchState>();
                st.set_jacred_testing(true);
                st.set_jacred_test_status(SharedString::from(format!("Проверка {jacred}...")));
            }
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn(async move {
                let proxy = resolve_active_vpn_socks5h(&c_bg);
                let client = build_search_client(proxy.as_deref(), 9);
                let msg = match test_jacred_connection(&client, &jacred, &key).await {
                    Ok((count, ms)) => {
                        let via = if proxy.is_some() { " через AmneziaWG" } else { "" };
                        let ok = format!("✓ JacRed отвечает{via}: {count} разд. ({ms} мс)");
                        c_bg.logger.info(format!("JacRed test OK ({jacred}): {count} items in {ms}ms"));
                        ok
                    }
                    Err(err) => {
                        c_bg.logger.warn(format!("JacRed test failed ({jacred}): {err}"));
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
