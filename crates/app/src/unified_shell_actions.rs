//! Row click, double-click, action-column, RMB menu, and keyboard/TSV handlers
//! for `UnifiedTableV2` across ALL tabs (delegating to existing music/video/offline/history logic).

use std::sync::Arc;
use torrserver_core::{
    normalize_managed_tab_id, TAB_ALL_PLAYLISTS, TAB_FAVORITES, TAB_HISTORY,
    TAB_OFFLINE_DOWNLOADS, TAB_OFFLINE_DOWNLOADS_SEARCH, TAB_RELEASES, TAB_SEARCH,
    TAB_SEARCH_AND_TOP, TAB_TOP,
};
use torrserver_platform::set_clipboard_text;
use torrserver_ui::slint::{self, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    DownloadsState, HistoryState, MainWindow, PlaylistsState, SearchState, UnifiedTableState,
};

use crate::music_table_actions::{
    handle_music_table_double_click, handle_music_table_row_action, is_active_music_table,
};
use crate::stage8_helpers::show_toast;
use crate::table_actions::{handle_row_action, handle_row_select};
use crate::viewmodel::AppController;

fn map_action_col_to_legacy(col_id: &str) -> &str {
    match col_id {
        "act_play" | "act_play_next" | "act_queue_add" => "play",
        "act_tv" => "tv",
        "act_download" => "download",
        "act_favorite" => "favorite",
        "act_versions" => "versions",
        "act_share" => "share",
        "act_watched" => "watched",
        "act_m3u" => "m3u",
        "act_copy_magnet" => "copy_magnet",
        "act_open_topic" => "open_topic",
        "act_remove_list" | "act_drop" => "drop",
        "act_delete_disk" | "act_delete" => "delete",
        other => other,
    }
}

fn set_selected_row_in_ui(win: &MainWindow, row_id: &str) {
    let ut = win.global::<UnifiedTableState>();
    let rows = ut.get_rows();
    let count = rows.row_count();
    let mut updated = Vec::with_capacity(count);
    for i in 0..count {
        if let Some(mut r) = rows.row_data(i) {
            r.selected = r.row_id.as_str() == row_id;
            updated.push(r);
        }
    }
    ut.set_rows(ModelRc::new(VecModel::from(updated)));
}

fn dispatch_non_music_select(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, row_id: &str) {
    let tab = normalize_managed_tab_id(&ctrl.zones.current_tab_id());
    if let Some(win) = weak.upgrade() {
        set_selected_row_in_ui(&win, row_id);
        if matches!(tab, TAB_SEARCH_AND_TOP | TAB_SEARCH | TAB_TOP) {
            win.global::<SearchState>().set_selected_id(SharedString::from(row_id));
        }
    }
    match tab {
        TAB_SEARCH_AND_TOP | TAB_SEARCH | TAB_TOP => handle_row_select(ctrl, weak, 0, row_id),
        TAB_RELEASES => handle_row_select(ctrl, weak, 1, row_id),
        TAB_OFFLINE_DOWNLOADS | TAB_OFFLINE_DOWNLOADS_SEARCH => {
            if let Some(win) = weak.upgrade() {
                win.global::<DownloadsState>().invoke_inspect_download(SharedString::from(row_id));
            }
        }
        TAB_ALL_PLAYLISTS => {
            if let Some(win) = weak.upgrade() {
                win.global::<PlaylistsState>().invoke_select_playlist(SharedString::from(row_id));
            }
        }
        _ => {}
    }
}

fn dispatch_non_music_action(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    row_id: &str,
    col_id: &str,
) {
    let tab = normalize_managed_tab_id(&ctrl.zones.current_tab_id());
    let rid = SharedString::from(row_id);
    match tab {
        TAB_SEARCH_AND_TOP | TAB_SEARCH | TAB_TOP => {
            handle_row_action(ctrl, weak, 0, row_id, map_action_col_to_legacy(col_id));
        }
        TAB_RELEASES => {
            handle_row_action(ctrl, weak, 1, row_id, map_action_col_to_legacy(col_id));
        }
        TAB_OFFLINE_DOWNLOADS | TAB_OFFLINE_DOWNLOADS_SEARCH => {
            let Some(win) = weak.upgrade() else { return };
            let ds = win.global::<DownloadsState>();
            match col_id {
                "act_play" => ds.invoke_open_local_file(rid),
                "act_pause" => ds.invoke_pause_download(rid),
                "act_resume" => ds.invoke_resume_download(rid),
                "act_tv" => ds.invoke_cast_offline_to_tv(rid),
                "act_reveal" => ds.invoke_reveal_in_finder(rid),
                "act_copy_magnet" => ds.invoke_copy_item_magnet(rid),
                "act_watched" => ds.invoke_toggle_item_watched(rid),
                "act_seed" => ds.invoke_toggle_item_seeding(rid),
                "act_delete_disk" | "act_delete" => ds.invoke_request_remove_download(rid),
                "act_remove_list" => ds.invoke_cancel_download(rid),
                _ => ds.invoke_inspect_download(rid),
            }
        }
        TAB_HISTORY | TAB_FAVORITES => {
            let Some(win) = weak.upgrade() else { return };
            let hs = win.global::<HistoryState>();
            match col_id {
                "act_play" => hs.invoke_play_entry(rid),
                "act_favorite" => hs.invoke_toggle_favorite(rid),
                "act_open_topic" => hs.invoke_open_entry_topic(rid),
                "act_remove_list" | "act_delete" | "act_delete_disk" => hs.invoke_remove_entry(rid),
                _ => hs.invoke_play_entry(rid),
            }
        }
        TAB_ALL_PLAYLISTS => {
            if let Some(win) = weak.upgrade() {
                win.global::<PlaylistsState>().invoke_select_playlist(rid);
            }
        }
        _ => {}
    }
}

fn dispatch_row_activate(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, row_id: &str) {
    if is_active_music_table(ctrl) {
        handle_music_table_double_click(ctrl, weak, row_id);
    } else {
        dispatch_non_music_action(ctrl, weak, row_id, "act_play");
    }
}

fn build_selected_tsv(win: &MainWindow, selected: &std::collections::HashSet<String>) -> String {
    let ut = win.global::<UnifiedTableState>();
    let rows = ut.get_rows();
    let mut lines = Vec::new();
    for i in 0..rows.row_count() {
        let Some(r) = rows.row_data(i) else { continue };
        if r.is_group_header || r.is_skeleton {
            continue;
        }
        if !selected.is_empty() && !selected.contains(r.row_id.as_str()) && !r.selected {
            continue;
        }
        let mut parts = vec![r.clean_title.to_string()];
        for c in r.mid_cells.iter() {
            if !c.is_action {
                parts.push(c.text.to_string());
            }
        }
        lines.push(parts.join("\t"));
    }
    lines.join("\n")
}

fn move_row_selection(ctrl: &Arc<AppController>, win: &MainWindow, delta: isize) {
    let ut = win.global::<UnifiedTableState>();
    let rows = ut.get_rows();
    let count = rows.row_count();
    if count == 0 {
        return;
    }
    let mut cur = 0isize;
    for i in 0..count {
        if let Some(r) = rows.row_data(i) {
            if r.selected {
                cur = i as isize;
                break;
            }
        }
    }
    let target = (cur + delta).clamp(0, (count - 1) as isize) as usize;
    if let Some(r) = rows.row_data(target) {
        if !r.is_group_header && !r.is_skeleton {
            let rid = r.row_id.as_str();
            if is_active_music_table(ctrl) {
                set_selected_row_in_ui(win, rid);
            } else {
                let w = win.as_weak();
                dispatch_non_music_select(ctrl, &w, rid);
            }
        }
    }
}

pub fn wire_row_and_key_callbacks(
    ctrl: &Arc<AppController>,
    ut: &UnifiedTableState<'_>,
    ui: &MainWindow,
) {
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_row_clicked(move |rid| {
            if is_active_music_table(&c) {
                if let Some(win) = w.upgrade() {
                    set_selected_row_in_ui(&win, rid.as_str());
                }
            } else {
                dispatch_non_music_select(&c, &w, rid.as_str());
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_row_action_clicked(move |rid, col_id| {
            if is_active_music_table(&c) {
                handle_music_table_row_action(&c, &w, rid.as_str(), col_id.as_str());
            } else {
                dispatch_non_music_action(&c, &w, rid.as_str(), col_id.as_str());
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_row_menu_action_clicked(move |rid, action_id| {
            if is_active_music_table(&c) {
                handle_music_table_row_action(&c, &w, rid.as_str(), action_id.as_str());
            } else {
                dispatch_non_music_action(&c, &w, rid.as_str(), action_id.as_str());
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_row_double_clicked(move |rid| dispatch_row_activate(&c, &w, rid.as_str()));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ut.on_key_command(move |key, _ctrl_mod, _shift| {
            let Some(win) = w.upgrade() else { return };
            match key.as_str() {
                "up" => move_row_selection(&c, &win, -1),
                "down" => move_row_selection(&c, &win, 1),
                "enter" => {
                    let rows = win.global::<UnifiedTableState>().get_rows();
                    for i in 0..rows.row_count() {
                        if let Some(r) = rows.row_data(i) {
                            if r.selected && !r.is_group_header {
                                dispatch_row_activate(&c, &w, r.row_id.as_str());
                                break;
                            }
                        }
                    }
                }
                "space" => {
                    let rows = win.global::<UnifiedTableState>().get_rows();
                    for i in 0..rows.row_count() {
                        if let Some(r) = rows.row_data(i) {
                            if r.selected && !r.is_group_header {
                                win.global::<UnifiedTableState>().invoke_row_toggle_check(r.row_id);
                                break;
                            }
                        }
                    }
                }
                "delete" => {
                    let rows = win.global::<UnifiedTableState>().get_rows();
                    for i in 0..rows.row_count() {
                        if let Some(r) = rows.row_data(i) {
                            if r.selected && !r.is_group_header {
                                let action = "act_remove_list";
                                if is_active_music_table(&c) {
                                    handle_music_table_row_action(&c, &w, r.row_id.as_str(), action);
                                } else {
                                    dispatch_non_music_action(&c, &w, r.row_id.as_str(), action);
                                }
                                break;
                            }
                        }
                    }
                }
                "a" => {
                    let rows = win.global::<UnifiedTableState>().get_rows();
                    let count = {
                        let mut set = c.shell.selected_rows.lock().unwrap_or_else(|e| e.into_inner());
                        for i in 0..rows.row_count() {
                            if let Some(r) = rows.row_data(i) {
                                if !r.is_group_header && !r.is_skeleton {
                                    set.insert(r.row_id.to_string());
                                }
                            }
                        }
                        set.len()
                    };
                    let g = win.global::<UnifiedTableState>();
                    g.set_selected_count(count as i32);
                    g.set_selected_summary_text(SharedString::from(format!("Выбрано: {count}")));
                }
                "c" => {
                    let sel = c.shell.selected_rows.lock().map(|s| s.clone()).unwrap_or_default();
                    let tsv = build_selected_tsv(&win, &sel);
                    if !tsv.is_empty() {
                        let rt = c.runtime.clone();
                        let w_t = w.clone();
                        c.runtime.spawn_blocking(move || {
                            if set_clipboard_text(&tsv).is_ok() {
                                show_toast(&rt, &w_t, "Строки скопированы (TSV)");
                            }
                        });
                    }
                }
                "escape" => {
                    win.global::<UnifiedTableState>().invoke_clear_selection();
                }
                _ => {}
            }
        });
    }
}
