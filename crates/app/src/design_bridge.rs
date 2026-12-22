//! App-layer bridge for the Argus Studio Standard Step 1 foundation:
//! - Holds `DesignConfig` (`design.json`), `LayoutConfig` (`layout.json`), and `LibraryPlaylistsRef`
//! - Computes cached `ResolvedView` once on tab/settings change (never on scroll)
//! - Syncs `ArgusDesignState` + `Theme.argus-theme-id`
//! - Implements `trigger_ui_rescue()` (`Ctrl+Shift+R` & System Tray menu item)

use std::sync::{Arc, Mutex};
use torrserver_core::{
    ArgusThemeId, CapsuleStyle, DesignConfig, DeviceProfileKind, GridMode, LayoutConfig,
    ResolvedView, ZoneId,
};
use torrserver_infra::{
    save_design_config_atomic, save_layout_config_atomic, ArgusProfileFiles, LibraryPlaylistsRef,
};
use torrserver_platform::parse_hex_rgb;
use torrserver_ui::slint::{Color, ComponentHandle};
use torrserver_ui::{ArgusDesignState, MainWindow, Theme};

use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub struct DesignContext {
    pub design: Mutex<DesignConfig>,
    pub layout: Mutex<LayoutConfig>,
    pub library_ref: LibraryPlaylistsRef,
    pub write_locked: bool,
    cached_view: Mutex<Option<ResolvedView>>,
}

impl DesignContext {
    pub fn from_profile(profile: ArgusProfileFiles) -> Self {
        let initial_view = profile.layout.resolve_for_tab("torrents", &profile.design);
        Self {
            design: Mutex::new(profile.design),
            layout: Mutex::new(profile.layout),
            library_ref: profile.library_ref,
            write_locked: profile.write_locked,
            cached_view: Mutex::new(Some(initial_view)),
        }
    }

    pub fn recompute_resolved_view(&self, tab_id: &str) -> ResolvedView {
        let d = self.design.lock().map(|g| g.clone()).unwrap_or_default();
        let l = self.layout.lock().map(|g| g.clone()).unwrap_or_default();
        let view = l.resolve_for_tab(tab_id, &d);
        if let Ok(mut cache) = self.cached_view.lock() {
            *cache = Some(view.clone());
        }
        view
    }

    pub fn current_view(&self) -> Option<ResolvedView> {
        self.cached_view.lock().ok().and_then(|g| g.clone())
    }
}

pub fn tab_index_to_id(tab: i32) -> &'static str {
    match tab {
        0 => "torrents",
        1 => "search",
        2 => "downloads",
        3 => "history",
        4 => "workspace",
        5 => "diagnostics",
        6 => "settings",
        7 => "about",
        8 => "music",
        9 => "community",
        _ => "torrents",
    }
}

pub fn sync_design_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let d = ctrl.design.design.lock().map(|g| g.clone()).unwrap_or_default();
    let l = ctrl.design.layout.lock().map(|g| g.clone()).unwrap_or_default();
    let tab_id = tab_index_to_id(ui.get_active_tab());
    let view = l.resolve_for_tab(tab_id, &d);
    if let Ok(mut cache) = ctrl.design.cached_view.lock() {
        *cache = Some(view.clone());
    }

    let theme = ui.global::<Theme>();
    theme.set_argus_theme_id(d.theme_id.as_index());

    let ad = ui.global::<ArgusDesignState>();
    ad.set_theme_id(d.theme_id.as_index());
    ad.set_use_system_accent(d.use_system_accent);
    if let Some((r, g, b)) = parse_hex_rgb(&d.accent_hex) {
        ad.set_accent_color(Color::from_rgb_u8(r, g, b));
    }

    ad.set_grid_mode(d.grid_mode.as_index());
    ad.set_settings_grid_mode(d.effective_grid_mode("settings").as_index());
    ad.set_grid_opacity_pct(d.sliders.grid_opacity_pct as i32);

    ad.set_capsules_enabled(d.capsules.enabled);
    ad.set_capsule_style(d.capsules.style.as_index());
    ad.set_capsule_width(d.sliders.capsule_width_px as f32);
    ad.set_capsule_height(d.sliders.capsule_height_px as f32);

    ad.set_table_row_height(d.sliders.table_row_height_px as f32);
    ad.set_settings_row_height(d.sliders.settings_row_height_px as f32);
    ad.set_base_font_size(d.sliders.base_font_size_px as f32);
    ad.set_poster_size(d.sliders.poster_size_px as f32);
    ad.set_corner_radius(d.sliders.corner_radius_px as f32);
    ad.set_mica_glow_pct(d.sliders.mica_glow_pct as i32);
    ad.set_left_nav_width(d.sliders.left_nav_width_px as f32);
    ad.set_right_inspector_width(d.sliders.right_inspector_width_px as f32);
    ad.set_unified_search_width(d.sliders.unified_search_width_px as f32);
    ad.set_header_row1_height(d.sliders.header_row1_height_px as f32);
    ad.set_header_row2_height(d.sliders.header_row2_height_px as f32);
    ad.set_header_status_height(d.sliders.header_status_height_px as f32);
    ad.set_bottom_status_height(d.sliders.bottom_status_height_px as f32);
    ad.set_settings_col2_width(d.sliders.settings_col2_width_px as f32);
    ad.set_settings_col3_width(d.sliders.settings_col3_width_px as f32);

    ad.set_heatmaps_enabled(d.decorators.heatmaps_enabled);
    ad.set_progress_underline(d.decorators.progress_underline);
    ad.set_row_style(d.decorators.row_style.as_index());
    ad.set_selection_style(d.decorators.selection_style.as_index());
    ad.set_badge_style(d.decorators.badge_style.as_index());
    ad.set_ambient_poster_tint(d.decorators.ambient_poster_tint);
    ad.set_active_row_pulse(d.decorators.active_row_pulse);
    ad.set_cell_sparklines(d.decorators.cell_sparklines);
    ad.set_motion_level(d.decorators.motion_level.as_index());
    ad.set_hide_gear_buttons(d.hide_gear_buttons);

    ad.set_device_profile(l.active_device_profile.as_index());
    ad.set_sync_search_position(l.sync_search_position);
    apply_resolved_view_to_ui(&ad, &view);
}

fn apply_resolved_view_to_ui(ad: &ArgusDesignState<'_>, view: &ResolvedView) {
    ad.set_resolved_revision(view.revision as i32);
    ad.set_has_new_catalog_items(view.has_new_items);
    let vis = |z: ZoneId| view.zones.get(&z).map(|v| v.visible).unwrap_or(true);
    ad.set_zone_left_nav_visible(vis(ZoneId::LeftNav));
    ad.set_zone_quick_settings_visible(vis(ZoneId::QuickSettings));
    ad.set_zone_header_visible(vis(ZoneId::Header));
    ad.set_zone_header_status_visible(vis(ZoneId::HeaderStatus));
    ad.set_zone_table_visible(vis(ZoneId::Table));
    ad.set_zone_inspector_visible(vis(ZoneId::Inspector));
    ad.set_zone_bottom_status_visible(vis(ZoneId::BottomStatus));
}

pub(crate) fn persist_design_async(ctrl: &Arc<AppController>, snapshot: DesignConfig) {
    let path = ctrl.storage.paths.design_json.clone();
    let ro = ctrl.storage.read_only || ctrl.design.write_locked;
    let logger = ctrl.logger.clone();
    ctrl.runtime.spawn_blocking(move || {
        if let Err(err) = save_design_config_atomic(&path, &snapshot, ro) {
            if !ro {
                logger.error(format!("Failed to save design.json: {err}"));
            }
        }
    });
}

pub(crate) fn persist_layout_async(ctrl: &Arc<AppController>, snapshot: LayoutConfig) {
    let path = ctrl.storage.paths.layout_json.clone();
    let ro = ctrl.storage.read_only || ctrl.design.write_locked;
    let logger = ctrl.logger.clone();
    ctrl.runtime.spawn_blocking(move || {
        if let Err(err) = save_layout_config_atomic(&path, &snapshot, ro) {
            if !ro {
                logger.error(format!("Failed to save layout.json: {err}"));
            }
        }
    });
}

fn mutate_design<F>(ctrl: &Arc<AppController>, ui: &torrserver_ui::slint::Weak<MainWindow>, f: F)
where
    F: FnOnce(&mut DesignConfig),
{
    let next = {
        let mut g = ctrl.design.design.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut g);
        *g = g.clone().normalized();
        g.clone()
    };
    persist_design_async(ctrl, next);
    if let Some(win) = ui.upgrade() {
        sync_design_to_ui(ctrl, &win);
    }
}

/// Global rescue action (`Ctrl+Shift+R` and System Tray item):
/// restores `hide_gear_buttons = false`, unhides all zones across profiles/tabs,
/// and switches to «Конструктор» (tab 4).
pub fn trigger_ui_rescue(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let next_design = {
        let mut d = ctrl.design.design.lock().unwrap_or_else(|e| e.into_inner());
        d.hide_gear_buttons = false;
        d.clone()
    };
    let next_layout = {
        let mut l = ctrl.design.layout.lock().unwrap_or_else(|e| e.into_inner());
        l.rescue_all_hidden();
        l.clone()
    };
    persist_design_async(ctrl, next_design);
    persist_layout_async(ctrl, next_layout);

    ui.set_active_tab(4);
    sync_design_to_ui(ctrl, ui);
    ctrl.logger.info("UI rescue triggered (Ctrl+Shift+R): restored hidden panels and opened Constructor");
    crate::activity_traces::record_quick_action(
        "Система",
        torrserver_core::ActivityStatus::Success,
        "Восстановление интерфейса (Ctrl+Shift+R)",
        "Rescue",
        "Возвращены скрытые зоны и шестерёнки, открыт Конструктор.",
    );
    show_toast(
        &ctrl.runtime,
        &ui.as_weak(),
        "Интерфейс восстановлен: открыт Конструктор (Ctrl+Shift+R).",
    );
}

pub fn wire_design_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    sync_design_to_ui(ctrl, ui);
    let ad = ui.global::<ArgusDesignState>();

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_set_theme(move |idx| {
            mutate_design(&c, &w, |d| {
                d.theme_id = ArgusThemeId::from_index(idx);
                if !d.use_system_accent {
                    d.accent_hex = d.theme_id.palette().accent.to_string();
                }
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_set_grid_mode(move |idx| mutate_design(&c, &w, |d| d.grid_mode = GridMode::from_index(idx)));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_set_capsule_style(move |idx| {
            mutate_design(&c, &w, |d| d.capsules.style = CapsuleStyle::from_index(idx));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_toggle_capsules(move || mutate_design(&c, &w, |d| d.capsules.enabled = !d.capsules.enabled));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_set_slider(move |key, val| {
            let k = key.to_string();
            mutate_design(&c, &w, |d| {
                let _ = d.set_slider_by_key(&k, val);
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_set_device_profile(move |idx| {
            let next = {
                let mut l = c.design.layout.lock().unwrap_or_else(|e| e.into_inner());
                l.active_device_profile = DeviceProfileKind::from_index(idx);
                l.revision = l.revision.saturating_add(1);
                l.clone()
            };
            persist_layout_async(&c, next);
            if let Some(win) = w.upgrade() {
                sync_design_to_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_toggle_hide_gears(move || {
            mutate_design(&c, &w, |d| d.hide_gear_buttons = !d.hide_gear_buttons);
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_toggle_heatmaps(move || {
            mutate_design(&c, &w, |d| d.decorators.heatmaps_enabled = !d.decorators.heatmaps_enabled);
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_toggle_progress_underline(move || {
            mutate_design(&c, &w, |d| d.decorators.progress_underline = !d.decorators.progress_underline);
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_set_settings_grid_mode(move |idx| {
            mutate_design(&c, &w, |d| d.settings_grid_override = Some(GridMode::from_index(idx)));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_set_row_style(move |idx| {
            mutate_design(&c, &w, |d| d.decorators.row_style = torrserver_core::RowStyle::from_index(idx));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_set_selection_style(move |idx| {
            mutate_design(&c, &w, |d| d.decorators.selection_style = torrserver_core::SelectionStyle::from_index(idx));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_set_badge_style(move |idx| {
            mutate_design(&c, &w, |d| d.decorators.badge_style = torrserver_core::BadgeStyle::from_index(idx));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_toggle_ambient_poster_tint(move || {
            mutate_design(&c, &w, |d| d.decorators.ambient_poster_tint = !d.decorators.ambient_poster_tint);
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_toggle_active_row_pulse(move || {
            mutate_design(&c, &w, |d| d.decorators.active_row_pulse = !d.decorators.active_row_pulse);
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_toggle_cell_sparklines(move || {
            mutate_design(&c, &w, |d| d.decorators.cell_sparklines = !d.decorators.cell_sparklines);
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_set_motion_level(move |idx| {
            mutate_design(&c, &w, |d| d.decorators.motion_level = torrserver_core::MotionLevel::from_index(idx));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_reset_design_sliders(move || {
            crate::profile_archive_bridge::auto_snapshot_async(&c, "before_slider_reset");
            mutate_design(&c, &w, |d| d.reset_sliders());
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_active_tab_changed(move |tab_idx| {
            let view = c.design.recompute_resolved_view(tab_index_to_id(tab_idx));
            if let Some(win) = w.upgrade() {
                let g = win.global::<ArgusDesignState>();
                apply_resolved_view_to_ui(&g, &view);
                crate::zones_bridge::switch_active_tab(&c, &win, tab_idx);
                crate::unified_shell_bridge::sync_header_to_ui(&c, &win);
                if tab_idx != 8 { crate::icon_bridge::notify_wait_visible(false, &w); }
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ad.on_rescue_ui(move || {
            if let Some(win) = w.upgrade() {
                trigger_ui_rescue(&c, &win);
            }
        });
    }
}
