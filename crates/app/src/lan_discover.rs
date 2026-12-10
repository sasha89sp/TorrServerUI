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
