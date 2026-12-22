//! App-layer bridge for Step 3:
//! - Independent per-`tab_id` `PerTabTableStore` (`table_v2_tabs.json`)
//! - All 7 modular zones (`zones_state.json`), responsive breakpoints, edit mode,
//!   Z4↔Z7 widget transfer, `ZoneConfigModal`, and «Конструктор» JSON preview.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use torrserver_core::{
    normalize_managed_tab_id, BreakpointMode, CapsuleStyle, GridMode, PerTabTableStore,
    TableV2Config, ZonesWorkspaceConfig, MANAGED_VIDEO_TABS,
};
use torrserver_infra::{
    load_per_tab_table_store, load_zones_workspace_config, save_per_tab_table_store_atomic,
    save_zones_workspace_config_atomic, table_v2_tabs_path, zones_state_path,
};
use torrserver_ui::slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    ArgusApplyTargetTab, ArgusDesignState, ArgusZoneItem, ArgusZoneSummary, ArgusZonesState,
    MainWindow,
};

use crate::design_bridge::tab_index_to_id;
use crate::viewmodel::AppController;

pub struct ZonesContext {
    pub per_tab: Mutex<PerTabTableStore>,
    pub workspace: Mutex<ZonesWorkspaceConfig>,
    pub active_tab_id: Mutex<String>,
    pub selected_apply_targets: Mutex<HashSet<String>>,
    pub expanded_trees: Mutex<HashSet<String>>,
}

impl ZonesContext {
    pub fn bootstrap(data_root: &std::path::Path, logger: &torrserver_infra::AppLogger) -> Self {
        let (per_tab, t_warn) = load_per_tab_table_store(&table_v2_tabs_path(data_root));
        let (workspace, z_warn) = load_zones_workspace_config(&zones_state_path(data_root));
        if let Some(w) = t_warn {
            logger.warn(w);
        }
        if let Some(w) = z_warn {
            logger.warn(w);
        }
        Self {
            per_tab: Mutex::new(per_tab),
            workspace: Mutex::new(workspace),
            active_tab_id: Mutex::new("search_and_top".to_string()),
            selected_apply_targets: Mutex::new(HashSet::new()),
            expanded_trees: Mutex::new(HashSet::new()),
        }
    }

    pub fn current_tab_id(&self) -> String {
        self.active_tab_id
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "search_and_top".to_string())
    }

    pub fn config_for_tab(&self, tab_id: &str) -> TableV2Config {
        self.per_tab
            .lock()
            .map(|g| g.config_for(tab_id).clone())
            .unwrap_or_default()
    }
}

pub fn persist_per_tab_async(ctrl: &Arc<AppController>, snapshot: PerTabTableStore) {
    let path = table_v2_tabs_path(&ctrl.storage.paths.root);
    let ro = ctrl.storage.read_only || ctrl.settings_write_locked;
    let logger = ctrl.logger.clone();
    ctrl.runtime.spawn_blocking(move || {
        if let Err(err) = save_per_tab_table_store_atomic(&path, &snapshot, ro) {
            if !ro {
                logger.error(format!("Failed to save table_v2_tabs.json: {err}"));
            }
        }
    });
}

pub fn persist_zones_async(ctrl: &Arc<AppController>, snapshot: ZonesWorkspaceConfig) {
    let path = zones_state_path(&ctrl.storage.paths.root);
    let ro = ctrl.storage.read_only || ctrl.settings_write_locked;
    let logger = ctrl.logger.clone();
    ctrl.runtime.spawn_blocking(move || {
        if let Err(err) = save_zones_workspace_config_atomic(&path, &snapshot, ro) {
            if !ro {
                logger.error(format!("Failed to save zones_state.json: {err}"));
            }
        }
    });
}

fn tab_label_ru(tab_id: &str) -> &'static str {
    let norm = normalize_managed_tab_id(tab_id);
    MANAGED_VIDEO_TABS
        .iter()
        .find(|(id, _)| *id == norm)
        .map(|(_, l)| *l)
        .unwrap_or("Поиск и Топ")
}

pub fn refresh_active_table_rows(ctrl: &Arc<AppController>, ui: &MainWindow) {
    if torrserver_core::is_music_tab_id(&ctrl.zones.current_tab_id()) {
        crate::music_table_rows::sync_music_table_rows_to_ui(ctrl, ui);
    } else {
        crate::tab_table_rows::sync_tab_table_rows_to_ui(ctrl, ui);
    }
}

pub fn music_tab_id_for_state(ctrl: &AppController) -> &'static str {
    let sub = ctrl.music.subtab.load(std::sync::atomic::Ordering::SeqCst);
    match sub {
        0 => "my_wave",
        1 => {
            let mode = ctrl.music.top_mode.lock().map(|g| *g).unwrap_or_default();
            if mode == torrserver_core::MusicTopMode::TrackerReleases {
                "music_top_trackers"
            } else {
                "music_top_chart"
            }
        }
        2 | 5 => "music_search",
        3 => "my_tracks",
        4 => "queue",
        6 => "music_playlists",
        _ => "my_wave",
    }
}

pub fn switch_to_named_tab_id(ctrl: &Arc<AppController>, ui: &MainWindow, raw_id: &str) {
    let norm = normalize_managed_tab_id(raw_id).to_string();
    if let Ok(mut g) = ctrl.zones.active_tab_id.lock() {
        *g = norm.clone();
    }
    let tab_cfg = ctrl.zones.config_for_tab(&norm);
    if let Ok(mut sh) = ctrl.shell.table.lock() {
        *sh = tab_cfg;
    }
    let ut = ui.global::<torrserver_ui::UnifiedTableState>();
    ut.set_resize_active(false);
    ut.set_drag_col_id(SharedString::default());
    sync_zones_to_ui(ctrl, ui);
    refresh_active_table_rows(ctrl, ui);
    crate::unified_shell_bridge::sync_unified_shell_to_ui(ctrl, ui);
}

pub fn switch_active_tab(ctrl: &Arc<AppController>, ui: &MainWindow, raw_tab_idx: i32) {
    let mapped = match raw_tab_idx {
        0 => "releases",
        1 => "search_and_top",
        2 => "offline_downloads",
        3 => "history",
        8 => music_tab_id_for_state(ctrl),
        _ => tab_index_to_id(raw_tab_idx),
    };
    switch_to_named_tab_id(ctrl, ui, mapped);
}

pub fn sync_zones_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let tab_id = ctrl.zones.current_tab_id();
    let per_tab = ctrl.zones.per_tab.lock().map(|g| g.clone()).unwrap_or_default();
    let ws = ctrl.zones.workspace.lock().map(|g| g.clone()).unwrap_or_default();
    let targets = ctrl
        .zones
        .selected_apply_targets
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let az = ui.global::<ArgusZonesState>();
    let tab_cfg = per_tab.config_for(&tab_id);

    az.set_active_tab_id(SharedString::from(tab_id.as_str()));
    az.set_active_tab_label(SharedString::from(tab_label_ru(&tab_id)));
    az.set_active_tab_preset(SharedString::from(tab_cfg.active_preset.as_str()));
    az.set_active_tab_custom_scope(per_tab.is_custom_scope(&tab_id));
    az.set_use_v2_tables(true);
    az.set_music_use_v2(true);
    az.set_two_line_compact(ws.two_line_compact);
    az.set_edit_mode(ws.edit_layout_mode);
    az.set_header_rows_count(ws.header_rows_count as i32);

    let modal_idx = az.get_zone_modal_index().clamp(1, 7) as u8;
    let mz = ws.zone(modal_idx);
    az.set_zone_modal_title(SharedString::from(mz.title.as_str()));
    az.set_zone_modal_visible(mz.visible);
    az.set_zone_modal_custom_scope(mz.custom_for_tab);
    az.set_zone_modal_grid(mz.grid_mode.as_index());
    az.set_zone_modal_capsules(mz.uniform_capsules);
    az.set_zone_modal_capsule_style(mz.capsule_style.as_index());
    az.set_zone_modal_row_height(mz.row_height_px as i32);
    az.set_zone_modal_width(mz.width_px as i32);
    let to_zone_items = |z: &torrserver_core::SingleZoneSettings| -> ModelRc<ArgusZoneItem> {
        let items: Vec<ArgusZoneItem> = z
            .items
            .iter()
            .map(|it| ArgusZoneItem {
                id: SharedString::from(it.id.as_str()),
                label: SharedString::from(it.label.as_str()),
                visible: it.visible,
                order: it.order,
            })
            .collect();
        ModelRc::new(VecModel::from(items))
    };
    az.set_zone_modal_items(to_zone_items(mz));
    az.set_zone4_items(to_zone_items(ws.zone(4)));
    az.set_zone7_items(to_zone_items(ws.zone(7)));

    let all_z: Vec<ArgusZoneSummary> = (1..=7u8)
        .map(|i| {
            let z = ws.zone(i);
            ArgusZoneSummary {
                index: i as i32,
                title: SharedString::from(z.title.as_str()),
                visible: z.visible,
                custom_for_tab: z.custom_for_tab,
                grid_mode: z.grid_mode.as_index(),
                uniform_capsules: z.uniform_capsules,
                row_height_px: z.row_height_px as i32,
                width_px: z.width_px as i32,
                item_count: z.items.len() as i32,
            }
        })
        .collect();
    az.set_all_zones(ModelRc::new(VecModel::from(all_z)));

    let apply_list: Vec<ArgusApplyTargetTab> = MANAGED_VIDEO_TABS
        .iter()
        .filter(|(id, _)| *id != tab_id)
        .map(|(id, label)| ArgusApplyTargetTab {
            tab_id: SharedString::from(*id),
            label: SharedString::from(*label),
            selected: targets.contains(*id),
        })
        .collect();
    az.set_apply_target_tabs(ModelRc::new(VecModel::from(apply_list)));
    az.set_json_preview_text(SharedString::from(ws.export_layout_json()));

    // Reflect zone visibility into ArgusDesignState flags.
    let ad = ui.global::<ArgusDesignState>();
    ad.set_zone_left_nav_visible(ws.zone(1).visible);
    ad.set_zone_quick_settings_visible(ws.zone(2).visible);
    ad.set_zone_header_visible(ws.zone(3).visible);
    ad.set_zone_header_status_visible(ws.zone(4).visible);
    ad.set_zone_table_visible(ws.zone(5).visible);
    ad.set_zone_inspector_visible(ws.zone(6).visible);
    ad.set_zone_bottom_status_visible(ws.zone(7).visible);
}

fn mutate_ws<F>(ctrl: &Arc<AppController>, weak: &torrserver_ui::slint::Weak<MainWindow>, f: F)
where
    F: FnOnce(&mut ZonesWorkspaceConfig),
{
    let next = {
        let mut g = ctrl.zones.workspace.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut g);
        *g = g.clone().normalized();
        g.clone()
    };
    persist_zones_async(ctrl, next);
    if let Some(win) = weak.upgrade() {
        sync_zones_to_ui(ctrl, &win);
    }
}

pub fn save_active_tab_snapshot(ctrl: &Arc<AppController>, snapshot: TableV2Config) {
    let tab_id = ctrl.zones.current_tab_id();
    let next_store = {
        let mut g = ctrl.zones.per_tab.lock().unwrap_or_else(|e| e.into_inner());
        *g.config_for_mut(&tab_id) = snapshot;
        g.clone()
    };
    persist_per_tab_async(ctrl, next_store);
}

pub fn wire_zones_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    sync_zones_to_ui(ctrl, ui);
    crate::tab_table_rows::sync_tab_table_rows_to_ui(ctrl, ui);
    let az = ui.global::<ArgusZonesState>();

    {
        let w = ui.as_weak();
        az.on_breakpoint_mode_changed(move |mode| {
            let bp = match mode {
                1 => BreakpointMode::Tablet,
                2 => BreakpointMode::Compact,
                3 => BreakpointMode::Phone,
                _ => BreakpointMode::Full,
            };
            if let Some(win) = w.upgrade() {
                let g = win.global::<ArgusZonesState>();
                g.set_breakpoint_mode(bp.as_index());
                g.set_breakpoint_label(SharedString::from(bp.label_ru()));
                if bp == BreakpointMode::Full {
                    g.set_zone2_popover_open(false);
                }
            }
        });
    }
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_toggle_edit_mode(move || mutate_ws(&c, &w, |ws| ws.edit_layout_mode = !ws.edit_layout_mode));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_toggle_use_v2_tables(move || {
        mutate_ws(&c, &w, |ws| ws.use_v2_tables = true);
        if let Some(win) = w.upgrade() {
            refresh_active_table_rows(&c, &win);
        }
    });
    let w = ui.as_weak();
    az.on_toggle_music_use_v2(move || {
        if let Some(win) = w.upgrade() {
            win.global::<ArgusZonesState>().set_music_use_v2(true);
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_set_music_filter_chip(move |chip| {
        if let Some(win) = w.upgrade() {
            win.global::<ArgusZonesState>().set_music_filter_chip(chip.clamp(0, 4));
            crate::music_table_rows::sync_music_table_rows_to_ui(&c, &win);
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_move_queue_track(move |tid, delta| {
        crate::music_table_actions::move_queue_track_action(&c, &w, tid.as_str(), delta);
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_toggle_two_line_compact(move || mutate_ws(&c, &w, |ws| ws.two_line_compact = !ws.two_line_compact));
    let w = ui.as_weak();
    az.on_toggle_zone2_popover(move || {
        if let Some(win) = w.upgrade() {
            let g = win.global::<ArgusZonesState>();
            g.set_zone2_popover_open(!g.get_zone2_popover_open());
        }
    });
    let w = ui.as_weak();
    az.on_toggle_zone6_drawer(move || {
        if let Some(win) = w.upgrade() {
            let g = win.global::<ArgusZonesState>();
            g.set_zone6_drawer_open(!g.get_zone6_drawer_open());
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_open_zone_config(move |idx| {
        if let Some(win) = w.upgrade() {
            let g = win.global::<ArgusZonesState>();
            if idx == 5 {
                g.set_zone_modal_open(false);
                win.global::<torrserver_ui::UnifiedTableState>().set_config_modal_open(true);
            } else {
                g.set_zone_modal_index(idx.clamp(1, 7));
                g.set_zone_modal_open(true);
            }
            sync_zones_to_ui(&c, &win);
        }
    });
    let w = ui.as_weak();
    az.on_close_zone_config(move || {
        if let Some(win) = w.upgrade() {
            win.global::<ArgusZonesState>().set_zone_modal_open(false);
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_toggle_zone_visible(move |z| mutate_ws(&c, &w, |ws| ws.zone_mut(z as u8).visible = !ws.zone(z as u8).visible));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_toggle_zone_tab_scope(move |z| {
        mutate_ws(&c, &w, |ws| ws.zone_mut(z as u8).custom_for_tab = !ws.zone(z as u8).custom_for_tab);
        let tab_id = c.zones.current_tab_id();
        let next_store = {
            let mut p = c.zones.per_tab.lock().unwrap_or_else(|e| e.into_inner());
            let cur = p.is_custom_scope(&tab_id);
            p.set_custom_scope(&tab_id, !cur);
            p.clone()
        };
        persist_per_tab_async(&c, next_store);
        if let Some(win) = w.upgrade() {
            sync_zones_to_ui(&c, &win);
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_set_zone_grid(move |z, gm| mutate_ws(&c, &w, |ws| ws.zone_mut(z as u8).grid_mode = GridMode::from_index(gm)));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_toggle_zone_capsules(move |z| mutate_ws(&c, &w, |ws| ws.zone_mut(z as u8).uniform_capsules = !ws.zone(z as u8).uniform_capsules));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_set_zone_capsule_style(move |z, cs| mutate_ws(&c, &w, |ws| ws.zone_mut(z as u8).capsule_style = CapsuleStyle::from_index(cs)));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_set_zone_row_height(move |z, px| mutate_ws(&c, &w, |ws| ws.zone_mut(z as u8).row_height_px = px.clamp(22, 64) as u16));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_set_zone_width(move |z, px| {
        let clamped = px.clamp(160, 560);
        mutate_ws(&c, &w, |ws| ws.zone_mut(z as u8).width_px = clamped as u16);
        if z == 1 || z == 6 {
            let key = if z == 1 { "left_nav_width_px" } else { "right_inspector_width_px" };
            let next_d = c.design.design.lock().ok().map(|mut d| { let _ = d.set_slider_by_key(key, clamped); *d = d.clone().normalized(); d.clone() });
            if let Some(d) = next_d { crate::design_bridge::persist_design_async(&c, d); }
            if let Some(win) = w.upgrade() { crate::design_bridge::sync_design_to_ui(&c, &win); }
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_set_header_rows(move |rows| mutate_ws(&c, &w, |ws| ws.header_rows_count = rows.clamp(1, 3) as u8));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_toggle_zone_item(move |z, item_id| mutate_ws(&c, &w, |ws| ws.toggle_zone_item(z as u8, &item_id)));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_move_zone_item(move |z, item_id, delta| mutate_ws(&c, &w, |ws| ws.move_zone_item(z as u8, &item_id, delta)));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_move_widget_z4_z7(move |from_z, item_id| {
        mutate_ws(&c, &w, |ws| {
            let _ = ws.move_widget_between_z4_and_z7(from_z as u8, &item_id);
        });
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    az.on_reset_zone(move |z| mutate_ws(&c, &w, |ws| ws.reset_zone(z as u8)));
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        az.on_apply_tab_preset(move |preset_id| {
            let tab_id = c.zones.current_tab_id();
            let (next_store, next_tab_cfg) = {
                let mut p = c.zones.per_tab.lock().unwrap_or_else(|e| e.into_inner());
                p.apply_named_preset(&tab_id, &preset_id);
                (p.clone(), p.config_for(&tab_id).clone())
            };
            if let Ok(mut sh) = c.shell.table.lock() {
                *sh = next_tab_cfg.clone();
            }
            crate::unified_shell_bridge::persist_table_v2_async(&c, next_tab_cfg);
            persist_per_tab_async(&c, next_store);
            if let Some(win) = w.upgrade() {
                sync_zones_to_ui(&c, &win);
                refresh_active_table_rows(&c, &win);
                crate::unified_shell_bridge::sync_unified_shell_to_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        az.on_toggle_apply_target_tab(move |target_id| {
            if let Ok(mut set) = c.zones.selected_apply_targets.lock() {
                let k = target_id.to_string();
                if !set.remove(&k) {
                    set.insert(k);
                }
            }
            if let Some(win) = w.upgrade() {
                sync_zones_to_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        az.on_apply_view_to_selected_tabs(move || {
            let src = c.zones.current_tab_id();
            let targets: Vec<String> = c
                .zones
                .selected_apply_targets
                .lock()
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default();
            if targets.is_empty() {
                return;
            }
            let next_store = {
                let mut p = c.zones.per_tab.lock().unwrap_or_else(|e| e.into_inner());
                p.apply_tab_view_to(&src, &targets);
                p.clone()
            };
            if let Ok(mut s) = c.zones.selected_apply_targets.lock() {
                s.clear();
            }
            persist_per_tab_async(&c, next_store);
            if let Some(win) = w.upgrade() {
                sync_zones_to_ui(&c, &win);
            }
        });
    }
    {
        let w = ui.as_weak();
        az.on_toggle_json_preview(move || {
            if let Some(win) = w.upgrade() {
                let g = win.global::<ArgusZonesState>();
                g.set_json_preview_open(!g.get_json_preview_open());
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        az.on_copy_json_preview(move || {
            let json = c.zones.workspace.lock().map(|g| g.export_layout_json()).unwrap_or_default();
            if let Err(err) = torrserver_platform::set_clipboard_text(&json) {
                c.logger.warn(format!("Failed to copy layout JSON: {err}"));
            }
        });
    }
}
