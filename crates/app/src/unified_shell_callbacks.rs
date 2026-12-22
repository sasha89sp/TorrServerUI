//! Callback wiring for Step 2 Slint globals:
//! `UnifiedTableState`, `UnifiedHeaderState`, and `HeaderStatusState`.

use std::sync::Arc;
use torrserver_core::{
    find_column_spec, CheckboxShowMode, ColumnPin, DateFormatKind, HeaderConfig, HeaderPresetKind,
    TableV2Config, TableWidthMode, WidgetPlacement,
};
use torrserver_ui::slint::{self, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use torrserver_ui::{HeaderStatusState, MainWindow, UnifiedHeaderState, UnifiedTableState};

use crate::activity_traces::record_quick_action;
use crate::unified_shell_bridge::{
    build_row_menu_items_from_catalog, persist_header_async, persist_table_v2_async, push_undo,
    sync_header_to_ui, sync_summary_to_ui, sync_table_modal_columns, sync_table_v2_to_ui,
    sync_unified_shell_to_ui,
};
use crate::viewmodel::AppController;

fn mutate_table<F>(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    undo_label: Option<&str>,
    f: F,
) where
    F: FnOnce(&mut TableV2Config),
{
    let (prev, next) = {
        let mut g = ctrl.shell.table.lock().unwrap_or_else(|e| e.into_inner());
        let prev = g.clone();
        f(&mut g);
        *g = g.clone().normalized();
        (prev, g.clone())
    };
    if let Some(label) = undo_label {
        push_undo(ctrl, weak, label, prev);
    }
    persist_table_v2_async(ctrl, next.clone());
    crate::zones_bridge::save_active_tab_snapshot(ctrl, next);
    if let Some(win) = weak.upgrade() {
        sync_table_v2_to_ui(ctrl, &win);
        crate::tab_table_rows::sync_tab_table_rows_to_ui(ctrl, &win);
        sync_summary_to_ui(ctrl, &win);
    }
}

fn mutate_header<F>(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, f: F)
where
    F: FnOnce(&mut HeaderConfig),
{
    let next = {
        let mut g = ctrl.shell.header.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut g);
        *g = g.clone().normalized();
        g.clone()
    };
    persist_header_async(ctrl, next);
    if let Some(win) = weak.upgrade() {
        sync_header_to_ui(ctrl, &win);
    }
}

pub fn wire_unified_shell_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    sync_unified_shell_to_ui(ctrl, ui);
    wire_table_callbacks(ctrl, ui);
    wire_header_callbacks(ctrl, ui);
    wire_status_callbacks(ctrl, ui);
}

fn wire_table_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ut = ui.global::<UnifiedTableState>();

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_sort_by(move |id, multi| mutate_table(&c, &w, None, |t| t.toggle_sort(&id, multi)));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_sort_dir(move |id, desc| mutate_table(&c, &w, None, |t| t.set_sort_dir(&id, desc)));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_set_column_filter(move |id, q| mutate_table(&c, &w, None, |t| t.set_filter(&id, &q)));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_set_group_by(move |id| {
            let opt = if id.trim().is_empty() { None } else { Some(id.as_str()) };
            mutate_table(&c, &w, None, |t| t.set_group_by(opt));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_pin_column(move |id, pin_idx| {
            mutate_table(&c, &w, None, |t| t.set_pin(&id, ColumnPin::from_index(pin_idx)));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_toggle_column_visible(move |id| {
            mutate_table(&c, &w, Some("Видимость колонки"), |t| {
                if let Some(cur) = t.columns.iter().find(|col| col.id == id.as_str()).map(|col| col.visible) {
                    t.set_visible(&id, !cur);
                }
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_hide_column(move |id| {
            mutate_table(&c, &w, Some("Колонка скрыта"), |t| t.set_visible(&id, false));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_resize_column(move |id, px| mutate_table(&c, &w, None, |t| t.set_width(&id, px)));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_autofit_column(move |id| {
            let def_w = find_column_spec(&id).map(|s| s.default_width).unwrap_or(110);
            mutate_table(&c, &w, None, |t| t.set_width(&id, def_w));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_reorder_column_by_offset(move |id, offset| {
            mutate_table(&c, &w, None, |t| {
                if let Some(idx) = t.columns.iter().position(|col| col.id == id.as_str()) {
                    let target = (idx as isize + offset as isize).clamp(0, (t.columns.len() - 1) as isize) as usize;
                    let dst_id = t.columns[target].id.clone();
                    t.reorder_column(&id, &dst_id);
                }
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_set_width_mode(move |mode| {
            mutate_table(&c, &w, None, |t| {
                t.width_mode = if mode == 1 { TableWidthMode::Full } else { TableWidthMode::Auto };
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_set_date_format(move |fmt| {
            mutate_table(&c, &w, None, |t| t.date_format = DateFormatKind::from_index(fmt));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_set_checkbox_mode(move |mode| {
            mutate_table(&c, &w, None, |t| t.checkbox_mode = CheckboxShowMode::from_index(mode));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_toggle_heat_tints(move || mutate_table(&c, &w, None, |t| t.heat_tints = !t.heat_tints));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_toggle_progress_bar(move || mutate_table(&c, &w, None, |t| t.show_progress_bar = !t.show_progress_bar));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_toggle_sparklines(move || mutate_table(&c, &w, None, |t| t.show_sparklines = !t.show_sparklines));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_apply_preset(move |name| {
            mutate_table(&c, &w, Some("Применён пресет"), |t| t.apply_preset_by_name(&name));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_save_custom_preset(move |name| {
            mutate_table(&c, &w, None, |t| {
                let _ = t.save_custom_preset(&name);
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_reset_tab(move || {
            mutate_table(&c, &w, Some("Сброс настроек таблицы"), |t| {
                let saved = t.custom_presets.clone();
                *t = TableV2Config::default();
                t.custom_presets = saved;
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_set_modal_filter(move |cat, q| {
            if let Some(win) = w.upgrade() {
                let g = win.global::<UnifiedTableState>();
                g.set_modal_cat_filter(cat);
                g.set_modal_search_text(q);
                let cfg = c.shell.table.lock().map(|t| t.clone()).unwrap_or_default();
                sync_table_modal_columns(&cfg, &g);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_row_toggle_check(move |rid| {
            let count = {
                let mut set = c.shell.selected_rows.lock().unwrap_or_else(|e| e.into_inner());
                let key = rid.to_string();
                if !set.remove(&key) {
                    set.insert(key);
                }
                set.len()
            };
            if let Some(win) = w.upgrade() {
                let g = win.global::<UnifiedTableState>();
                g.set_selected_count(count as i32);
                g.set_selected_summary_text(SharedString::from(if count > 0 {
                    format!("Выбрано: {count}")
                } else {
                    String::new()
                }));
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_clear_selection(move || {
            if let Ok(mut set) = c.shell.selected_rows.lock() {
                set.clear();
            }
            if let Some(win) = w.upgrade() {
                let g = win.global::<UnifiedTableState>();
                g.set_selected_count(0);
                g.set_selected_summary_text(SharedString::from(""));
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_trigger_undo(move || {
            let entry = c.shell.undo_entry.lock().ok().and_then(|mut g| g.take());
            if let Some(e) = entry {
                if let Ok(mut t) = c.shell.table.lock() {
                    *t = e.table_snapshot.clone();
                }
                persist_table_v2_async(&c, e.table_snapshot.clone());
                crate::zones_bridge::save_active_tab_snapshot(&c, e.table_snapshot);
                if let Some(win) = w.upgrade() {
                    win.global::<UnifiedTableState>().set_undo_visible(false);
                    sync_table_v2_to_ui(&c, &win);
                    crate::zones_bridge::refresh_active_table_rows(&c, &win);
                    sync_summary_to_ui(&c, &win);
                }
                record_quick_action("Таблица", torrserver_core::ActivityStatus::Success, "Отмена (Undo)", "Undo", &e.label);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_toggle_tree_expanded(move |rid| {
            if let Some(win) = w.upgrade() {
                let mut key = rid.to_string().to_lowercase();
                let rows = win.global::<UnifiedTableState>().get_rows();
                for i in 0..rows.row_count() {
                    if let Some(r) = rows.row_data(i) {
                        if r.row_id == rid { key = r.clean_title.to_lowercase(); break; }
                    }
                }
                if let Ok(mut set) = c.zones.expanded_trees.lock() {
                    if !set.remove(&key) { set.insert(key); }
                }
                crate::zones_bridge::refresh_active_table_rows(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_row_action_clicked(move |rid, col_id| {
            if crate::music_table_actions::is_active_music_table(&c) {
                crate::music_table_actions::handle_music_table_row_action(&c, &w, rid.as_str(), col_id.as_str());
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_row_double_clicked(move |rid| {
            if crate::music_table_actions::is_active_music_table(&c) {
                crate::music_table_actions::handle_music_table_double_click(&c, &w, rid.as_str());
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_dismiss_undo(move || {
            if let Ok(mut g) = c.shell.undo_entry.lock() {
                *g = None;
            }
            if let Some(win) = w.upgrade() {
                win.global::<UnifiedTableState>().set_undo_visible(false);
            }
        });
    }
    {
        let w = ui.as_weak();
        ut.on_open_header_menu(move |cid, clbl, locked, pin, x, y| {
            if let Some(win) = w.upgrade() {
                let g = win.global::<UnifiedTableState>();
                g.close_all_popovers();
                g.set_header_menu_col_id(cid);
                g.set_header_menu_col_label(clbl);
                g.set_header_menu_col_locked(locked);
                g.set_header_menu_col_pin(pin);
                g.set_header_menu_x(x);
                g.set_header_menu_y(y);
                g.set_header_menu_open(true);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_open_filter_popover(move |cid, clbl, x, y| {
            let cur = c.shell.table.lock().ok().and_then(|t| t.column_filters.get(cid.as_str()).cloned()).unwrap_or_default();
            if let Some(win) = w.upgrade() {
                let g = win.global::<UnifiedTableState>();
                g.close_all_popovers();
                g.set_filter_popover_col_id(cid);
                g.set_filter_popover_col_label(clbl);
                g.set_filter_popover_query(SharedString::from(cur));
                g.set_filter_popover_x(x);
                g.set_filter_popover_y(y);
                g.set_filter_popover_open(true);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_open_row_menu(move |rid, title, x, y| {
            let cfg = c.shell.table.lock().map(|t| t.clone()).unwrap_or_default();
            let items = build_row_menu_items_from_catalog(&cfg);
            if let Some(win) = w.upgrade() {
                let g = win.global::<UnifiedTableState>();
                g.close_all_popovers();
                g.set_row_menu_row_id(rid);
                g.set_row_menu_title(title);
                g.set_row_menu_items(ModelRc::new(VecModel::from(items)));
                g.set_row_menu_x(x);
                g.set_row_menu_y(y);
                g.set_row_menu_open(true);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_viewport_width_changed(move |px| {
            if let Ok(mut vp) = c.shell.last_viewport_width.lock() {
                if (*vp - px).abs() < 12 {
                    return;
                }
                *vp = px.max(240);
            }
            if let Some(win) = w.upgrade() {
                sync_table_v2_to_ui(&c, &win);
            }
        });
    }
}

fn wire_header_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let uh = ui.global::<UnifiedHeaderState>();
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        uh.on_set_preset(move |idx| {
            mutate_header(&c, &w, |h| *h = HeaderConfig::for_preset(HeaderPresetKind::from_index(idx)));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        uh.on_set_search_width(move |px| {
            mutate_header(&c, &w, |h| h.search_width_px = px.clamp(180, 760) as u16);
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        uh.on_toggle_sync_search(move || mutate_header(&c, &w, |h| h.sync_search_position = !h.sync_search_position));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        uh.on_toggle_row3(move || mutate_header(&c, &w, |h| h.show_row3 = !h.show_row3));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        uh.on_set_modal_filter(move |mode| {
            if let Some(win) = w.upgrade() {
                win.global::<UnifiedHeaderState>().set_modal_filter_mode(mode);
                sync_header_to_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        uh.on_toggle_widget_visible(move |id| {
            mutate_header(&c, &w, |h| {
                let next_vis = !h.widgets.iter().find(|x| x.id == id.as_str()).is_some_and(|x| x.visible);
                h.set_widget_visible(&id, next_vis);
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        uh.on_set_widget_placement(move |id, plc| {
            mutate_header(&c, &w, |h| h.set_widget_placement(&id, WidgetPlacement::from_index(plc)));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        uh.on_header_width_changed(move |px| {
            if let Ok(mut hw) = c.shell.last_header_width.lock() {
                if (*hw - px).abs() < 16 {
                    return;
                }
                *hw = px.max(240);
            }
            if let Some(win) = w.upgrade() {
                sync_header_to_ui(&c, &win);
            }
        });
    }
}

fn wire_status_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let hs = ui.global::<HeaderStatusState>();
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        hs.on_toggle_show_summary(move || mutate_table(&c, &w, None, |t| t.show_summary = !t.show_summary));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        hs.on_toggle_metric(move |key| mutate_table(&c, &w, None, |t| t.toggle_summary(&key)));
    }
    {
        let w = ui.as_weak();
        hs.on_open_header_config(move || {
            if let Some(win) = w.upgrade() {
                win.global::<UnifiedHeaderState>().set_config_modal_open(true);
            }
        });
    }
    {
        let w = ui.as_weak();
        hs.on_open_table_config(move || {
            if let Some(win) = w.upgrade() {
                win.global::<UnifiedTableState>().set_config_modal_open(true);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        hs.on_live_status_clicked(move |x, y| {
            let lines: Vec<SharedString> = c
                .logger
                .recent_events()
                .into_iter()
                .rev()
                .take(40)
                .map(|ev| SharedString::from(format!("[{}] {}", ev.timestamp, ev.message)))
                .collect();
            if let Some(win) = w.upgrade() {
                let g = win.global::<HeaderStatusState>();
                g.set_mini_log_x(x);
                g.set_mini_log_y(y);
                g.set_mini_log_lines(ModelRc::new(VecModel::from(lines)));
                g.set_mini_log_open(!g.get_mini_log_open());
            }
        });
    }
}
