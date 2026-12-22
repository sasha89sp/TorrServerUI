//! UI callback wiring and adaptive 120ms poll loop for the unified Argus activity tracker.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use torrserver_core::global_activity_store;
use torrserver_platform::set_clipboard_text;
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{ActivityState, MainWindow, MiniConsoleState};

pub use crate::activity_rows::sync_activity_to_ui;
use crate::activity_rows::{state, DEFAULT_COL_WIDTHS, MIN_COL_WIDTHS, MODULE_OPTIONS};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

static DIRTY_FLAG: AtomicBool = AtomicBool::new(true);

pub fn mark_activity_dirty() {
    DIRTY_FLAG.store(true, Ordering::Relaxed);
}

pub fn wire_activity_monitor(ctrl: &Arc<AppController>, ui: &MainWindow) {
    sync_activity_to_ui(ui, true);
    let act = ui.global::<ActivityState>();

    {
        let w = ui.as_weak();
        act.on_toggle_popup(move || {
            if let Ok(mut g) = state().lock() {
                g.popup_open = !g.popup_open;
                if let Some(win) = w.upgrade() {
                    win.global::<ActivityState>().set_popup_open(g.popup_open);
                }
            }
            mark_activity_dirty();
            if let Some(win) = w.upgrade() {
                sync_activity_to_ui(&win, false);
            }
        });
    }
    {
        let w = ui.as_weak();
        act.on_close_popup(move || {
            if let Ok(mut g) = state().lock() {
                g.popup_open = false;
            }
            if let Some(win) = w.upgrade() {
                win.global::<ActivityState>().set_popup_open(false);
            }
        });
    }
    {
        let w = ui.as_weak();
        act.on_toggle_popup_pin(move || {
            if let Ok(mut g) = state().lock() {
                g.popup_pinned = !g.popup_pinned;
                if let Some(win) = w.upgrade() {
                    win.global::<ActivityState>().set_popup_pinned(g.popup_pinned);
                }
            }
        });
    }
    {
        let w = ui.as_weak();
        act.on_set_popup_tab(move |recent| {
            if let Ok(mut g) = state().lock() {
                g.popup_recent_tab = recent;
                if let Some(win) = w.upgrade() {
                    win.global::<ActivityState>().set_popup_recent_tab(recent);
                }
            }
            if let Some(win) = w.upgrade() {
                sync_activity_to_ui(&win, false);
            }
        });
    }
    {
        let w = ui.as_weak();
        act.on_toggle_popup_expand(move |id| {
            if let Ok(mut g) = state().lock() {
                g.popup_expanded_id = if g.popup_expanded_id == id { 0 } else { id };
                if let Some(win) = w.upgrade() {
                    win.global::<ActivityState>().set_popup_expanded_id(g.popup_expanded_id);
                }
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        act.on_clear_all(move || {
            global_activity_store().clear();
            crate::session_monitor::reset_shots_count(&c);
            if let Ok(mut g) = state().lock() {
                g.selected_id = 0;
                g.selected_trace_id = 0;
            }
            if let Some(win) = w.upgrade() {
                let a = win.global::<ActivityState>();
                a.set_selected_id(0);
                a.set_selected_trace_id(0);
                a.set_selected_header(SharedString::from(""));
                a.set_selected_detail(SharedString::from(""));
                crate::session_monitor::sync_monitor_disk_to_ui(&c, &win);
                sync_activity_to_ui(&win, true);
            }
        });
    }
    {
        let w = ui.as_weak();
        act.on_open_in_diagnostics(move |trace_id| {
            let mut close_pop = false;
            if let Ok(mut g) = state().lock() {
                g.filter.trace_id_focus = if trace_id > 0 { Some(trace_id as u64) } else { None };
                if !g.popup_pinned {
                    g.popup_open = false;
                    close_pop = true;
                }
            }
            if let Some(win) = w.upgrade() {
                let a = win.global::<ActivityState>();
                a.set_trace_focus_id(trace_id.max(0));
                if close_pop {
                    a.set_popup_open(false);
                }
                win.global::<MiniConsoleState>().set_settings_subtab(12);
                win.set_active_tab(6);
                sync_activity_to_ui(&win, true);
            }
        });
    }
    {
        let w = ui.as_weak();
        act.on_set_search(move |q| {
            if let Ok(mut g) = state().lock() {
                g.filter.search = q.to_string();
            }
            if let Some(win) = w.upgrade() {
                sync_activity_to_ui(&win, true);
            }
        });
    }
    {
        let w = ui.as_weak();
        act.on_set_status_filter(move |st| {
            if let Ok(mut g) = state().lock() {
                g.filter.status_filter = st;
            }
            if let Some(win) = w.upgrade() {
                win.global::<ActivityState>().set_status_filter(st);
                sync_activity_to_ui(&win, true);
            }
        });
    }
    {
        let w = ui.as_weak();
        act.on_set_module_filter(move |idx| {
            let m = MODULE_OPTIONS.get(idx as usize).copied().unwrap_or("Все");
            if let Ok(mut g) = state().lock() {
                g.filter.module_filter = m.to_string();
            }
            if let Some(win) = w.upgrade() {
                win.global::<ActivityState>().set_module_filter_index(idx);
                sync_activity_to_ui(&win, true);
            }
        });
    }
    {
        let w = ui.as_weak();
        act.on_clear_trace_focus(move || {
            if let Ok(mut g) = state().lock() {
                g.filter.trace_id_focus = None;
            }
            if let Some(win) = w.upgrade() {
                win.global::<ActivityState>().set_trace_focus_id(0);
                sync_activity_to_ui(&win, true);
            }
        });
    }
    {
        let w = ui.as_weak();
        act.on_toggle_grouped(move || {
            if let Ok(mut g) = state().lock() {
                g.grouped = !g.grouped;
                if let Some(win) = w.upgrade() {
                    win.global::<ActivityState>().set_grouped(g.grouped);
                }
            }
            if let Some(win) = w.upgrade() {
                sync_activity_to_ui(&win, true);
            }
        });
    }
    {
        let w = ui.as_weak();
        act.on_toggle_paused(move || {
            if let Ok(mut g) = state().lock() {
                g.paused = !g.paused;
                if let Some(win) = w.upgrade() {
                    win.global::<ActivityState>().set_paused(g.paused);
                }
            }
            if let Some(win) = w.upgrade() {
                sync_activity_to_ui(&win, true);
            }
        });
    }
    {
        let w = ui.as_weak();
        act.on_toggle_auto_scroll(move || {
            if let Ok(mut g) = state().lock() {
                g.auto_scroll = !g.auto_scroll;
                if let Some(win) = w.upgrade() {
                    win.global::<ActivityState>().set_auto_scroll(g.auto_scroll);
                }
            }
        });
    }
    {
        let w = ui.as_weak();
        act.on_select_row(move |ev_id, trace_id| {
            if let Ok(mut g) = state().lock() {
                g.selected_id = ev_id.max(0) as u64;
                g.selected_trace_id = trace_id.max(0) as u64;
            }
            if let Some(win) = w.upgrade() {
                let a = win.global::<ActivityState>();
                a.set_selected_id(ev_id.max(0));
                a.set_selected_trace_id(trace_id.max(0));
                sync_activity_to_ui(&win, true);
            }
        });
    }
    {
        let w = ui.as_weak();
        act.on_toggle_trace_group(move |trace_id| {
            let tid = trace_id.max(0) as u64;
            if let Ok(mut g) = state().lock() {
                if !g.collapsed_traces.remove(&tid) {
                    g.collapsed_traces.insert(tid);
                }
                g.selected_id = 0;
                g.selected_trace_id = tid;
            }
            if let Some(win) = w.upgrade() {
                sync_activity_to_ui(&win, true);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        act.on_copy_all(move || {
            let body = global_activity_store().get_trace_events_text(None);
            if body.trim().is_empty() {
                show_toast(&c.runtime, &w, "Лента монитора пока пуста.");
                return;
            }
            let hdr = crate::session_monitor::build_snapshot_header(&c, w.upgrade().as_ref());
            let full = format!("{hdr}{body}");
            let (c_bg, w_bg) = (Arc::clone(&c), w.clone());
            c.runtime.spawn_blocking(move || {
                let msg = match set_clipboard_text(&full) {
                    Ok(()) => "Вся лента монитора скопирована в буфер обмена.".to_string(),
                    Err(e) => format!("Ошибка копирования: {e}"),
                };
                show_toast(&c_bg.runtime, &w_bg, msg);
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        act.on_copy_selected_row(move || {
            let text = w
                .upgrade()
                .map(|win| {
                    let a = win.global::<ActivityState>();
                    format!("{}\n{}", a.get_selected_header(), a.get_selected_detail())
                })
                .unwrap_or_default();
            if text.trim().is_empty() {
                show_toast(&c.runtime, &w, "Выберите строку в таблице.");
                return;
            }
            let (c_bg, w_bg) = (Arc::clone(&c), w.clone());
            c.runtime.spawn_blocking(move || {
                let _ = set_clipboard_text(text.trim());
                show_toast(&c_bg.runtime, &w_bg, "Запись скопирована.");
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        act.on_copy_selected_trace(move || {
            let tid = state().lock().map(|g| g.selected_trace_id).unwrap_or(0);
            if tid == 0 {
                show_toast(&c.runtime, &w, "Выберите шаг цепочки (#trace_id).");
                return;
            }
            let body = global_activity_store().get_trace_events_text(Some(tid));
            let (c_bg, w_bg) = (Arc::clone(&c), w.clone());
            c.runtime.spawn_blocking(move || {
                let msg = if body.trim().is_empty() {
                    "Нет событий для этой цепочки.".to_string()
                } else {
                    let _ = set_clipboard_text(&body);
                    format!("Цепочка #{tid} скопирована в буфер.")
                };
                show_toast(&c_bg.runtime, &w_bg, msg);
            });
        });
    }
    {
        let w = ui.as_weak();
        act.on_resize_col(move |idx, next_w| {
            let i = idx as usize;
            if i < 7 {
                let widths = {
                    let Ok(mut g) = state().lock() else {
                        return;
                    };
                    g.col_widths[i] = next_w.max(MIN_COL_WIDTHS[i]).min(680);
                    g.col_widths.to_vec()
                };
                if let Some(win) = w.upgrade() {
                    win.global::<ActivityState>().set_col_widths(ModelRc::new(VecModel::from(widths)));
                }
            }
        });
    }
    {
        let w = ui.as_weak();
        act.on_reset_cols(move || {
            if let Ok(mut g) = state().lock() {
                g.col_widths = DEFAULT_COL_WIDTHS;
            }
            if let Some(win) = w.upgrade() {
                win.global::<ActivityState>()
                    .set_col_widths(ModelRc::new(VecModel::from(DEFAULT_COL_WIDTHS.to_vec())));
            }
        });
    }
}

pub fn start_activity_ui_loop(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    ctrl.runtime.spawn(async move {
        let mut last_rev = 0u64;
        let mut last_busy = false;
        loop {
            tokio::time::sleep(Duration::from_millis(120)).await;
            let store = global_activity_store();
            let rev = store.revision();
            let dirty = DIRTY_FLAG.swap(false, Ordering::Relaxed);
            let sb = store.snapshot_status_bar();
            let busy = sb.active_count > 0;
            let busy_changed = busy != last_busy;
            if rev == last_rev && !dirty && sb.active_count == 0 && !busy_changed {
                continue;
            }
            last_rev = rev;
            last_busy = busy;
            let w_ui = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w_ui.upgrade() {
                    sync_activity_to_ui(&win, false);
                    if busy_changed {
                        crate::icon_bridge::notify_active_task_busy(busy, &w_ui);
                    }
                }
            });
        }
    });
}
