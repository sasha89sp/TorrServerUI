use std::sync::Arc;
use torrserver_core::{format_bytes, format_speed};
use torrserver_ui::slint::{
    self, CloseRequestResponse, ComponentHandle, ModelRc, SharedString, VecModel,
};
use torrserver_ui::{DetachedItemRow, DetachedWindow, MainWindow, Theme};

use crate::os_bridge::show_and_focus;
use crate::viewmodel::AppController;

/// Spawns a real native Slint `DetachedWindow` displaying live state for the chosen module tab.
pub fn open_detached_window_for_tab(
    ctrl: &Arc<AppController>,
    main_weak: slint::Weak<MainWindow>,
    tab_idx: i32,
) {
    let Ok(detached) = DetachedWindow::new() else {
        ctrl.logger.warn("Failed to create DetachedWindow");
        return;
    };
    if let Some(main_win) = main_weak.upgrade() {
        let dark = main_win.global::<Theme>().get_dark_mode();
        detached.global::<Theme>().set_dark_mode(dark);
    }

    populate_detached_window(ctrl, &detached, tab_idx);

    {
        let c_ref = Arc::clone(ctrl);
        let dw_weak = detached.as_weak();
        detached.on_refresh_requested(move || {
            if let Some(dw) = dw_weak.upgrade() {
                populate_detached_window(&c_ref, &dw, tab_idx);
            }
        });
    }
    {
        let c_focus = Arc::clone(ctrl);
        let mw = main_weak.clone();
        detached.on_focus_main_requested(move || {
            if let Some(main_win) = mw.upgrade() {
                show_and_focus(&main_win, &c_focus.os_ctx);
            }
        });
    }
    detached
        .window()
        .on_close_requested(move || CloseRequestResponse::HideWindow);

    if let Err(err) = detached.show() {
        ctrl.logger
            .warn(format!("Failed to show DetachedWindow: {err}"));
        return;
    }
    let _ = Box::leak(Box::new(detached));
    ctrl.logger
        .info(format!("Opened DetachedWindow for tab index {tab_idx}"));
}

fn populate_detached_window(ctrl: &Arc<AppController>, dw: &DetachedWindow, tab_idx: i32) {
    let (title, header, items): (&str, String, Vec<DetachedItemRow>) = match tab_idx {
        0 => {
            let list = ctrl
                .engine
                .live_torrents
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            let rows = list
                .iter()
                .map(|t| DetachedItemRow {
                    primary: SharedString::from(t.title.as_str()),
                    secondary: SharedString::from(format!(
                        "{} • S:{} P:{}",
                        format_bytes(t.size_bytes),
                        t.seeds,
                        t.peers
                    )),
                    badge: SharedString::from(format_speed(t.down_speed_bps)),
                })
                .collect();
            (
                "Torrents (Detached)",
                format!("{} active/saved torrents", list.len()),
                rows,
            )
        }
        1 => {
            let list = ctrl
                .search
                .raw_results
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            let rows = list
                .iter()
                .take(40)
                .map(|r| DetachedItemRow {
                    primary: SharedString::from(r.title.as_str()),
                    secondary: SharedString::from(format!(
                        "{} • {}",
                        r.provider.label(),
                        format_bytes(r.size_bytes)
                    )),
                    badge: SharedString::from(format!("S:{}", r.seeds)),
                })
                .collect();
            (
                "Search & Top 24h (Detached)",
                format!("{} search results", list.len()),
                rows,
            )
        }
        2 => {
            let list = ctrl
                .downloads
                .records
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            let rows = list
                .iter()
                .take(40)
                .map(|d| DetachedItemRow {
                    primary: SharedString::from(d.file_name.as_str()),
                    secondary: SharedString::from(format!(
                        "{} • {}",
                        d.torrent_title,
                        format_bytes(d.size_bytes)
                    )),
                    badge: SharedString::from(d.status.as_str()),
                })
                .collect();
            (
                "Offline Downloads (Detached)",
                format!("{} download item(s)", list.len()),
                rows,
            )
        }
        3 => {
            let list = ctrl
                .history
                .store
                .lock()
                .map(|s| s.entries.clone())
                .unwrap_or_default();
            let rows = list
                .iter()
                .take(40)
                .map(|h| DetachedItemRow {
                    primary: SharedString::from(h.title.as_str()),
                    secondary: SharedString::from(format!(
                        "{} • plays: {}",
                        h.tracker, h.play_count
                    )),
                    badge: SharedString::from(if h.favorite { "★" } else { "" }),
                })
                .collect();
            (
                "History & Favorites (Detached)",
                format!("{} history entries", list.len()),
                rows,
            )
        }
        _ => {
            let logs = ctrl.logger.recent_events();
            let rows = logs
                .iter()
                .rev()
                .take(40)
                .map(|e| DetachedItemRow {
                    primary: SharedString::from(e.message.as_str()),
                    secondary: SharedString::from(e.timestamp.as_str()),
                    badge: SharedString::from(e.level.as_str()),
                })
                .collect();
            (
                "Diagnostics Log (Detached)",
                format!("{} buffered events", logs.len()),
                rows,
            )
        }
    };
    dw.set_module_title(SharedString::from(title));
    dw.set_summary_header(SharedString::from(header));
    dw.set_items(ModelRc::new(VecModel::from(items)));
}
