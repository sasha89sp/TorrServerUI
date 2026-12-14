use std::sync::{Arc, Mutex};
use tokio::runtime::Handle;
use torrserver_core::{AppSettings, AutostartMode};
use torrserver_infra::{
    create_full_local_backup, detect_network_endpoints, save_settings_atomic, AppDatabase,
    AppLogger, StorageState,
};
use torrserver_platform::{
    apply_autostart, detect_system_appearance, inspect_autostart, parse_hex_rgb,
    set_current_process_high_priority, SystemAppearance,
};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, TorrentSummaryRow};

use crate::detached_window::open_detached_window_for_tab;
use crate::details_bridge::wire_details_callbacks;
use crate::details_state::DetailsContext;
use crate::details_ui::init_details_speed_graph;
use crate::diagnostics_bridge::{
    push_filtered_logs_to_ui, wire_diagnostics_callbacks, DiagnosticsContext,
};
use crate::downloads_bridge::{sync_downloads_ui, wire_downloads_callbacks, DownloadsContext};
use crate::engine_callbacks::wire_stage3_callbacks;
use crate::engine_state::EngineContext;
use crate::history_bridge::{push_history_to_ui, wire_history_callbacks};
use crate::metadata_bridge::{push_metadata_settings_to_ui, wire_metadata_settings_callbacks};
use crate::music_state::MusicContext;
use crate::os_bridge::WindowOsContext;
use crate::p2p_bridge::P2pContext;
use crate::playlists_bridge::{sync_playlists_ui, wire_playlists_callbacks, PlaylistsContext};
use crate::search_bridge::{push_search_config_to_ui, wire_search_callbacks};
use crate::search_state::{HistoryContext, SearchContext};
use crate::stage8_helpers::{
    apply_platform_capabilities, sync_mini_console_revision, wire_mobile_ui_callbacks,
};
use crate::sync_security_bridge::{
    apply_loaded_secrets_to_runtime, push_sync_security_to_ui, wire_sync_security_callbacks,
};
use crate::sync_security_state::SyncSecurityContext;
use crate::ui_sync::{
    apply_strings, apply_theme, autostart_to_index, index_to_autostart, index_to_lang,
    index_to_theme, lang_to_index, push_engine_settings_to_ui, push_logs_to_ui,
    push_players_to_ui, theme_to_index,
};
use crate::vpn_bridge::{sync_vpn_ui, wire_vpn_callbacks, VpnContext};
use crate::workspace_bridge::{
    push_workspace_to_ui, wire_workspace_callbacks, WorkspaceContext,
};

pub const EMBEDDED_CHANGELOG: &str = include_str!("../../../CHANGELOG.md");
pub const APP_VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
pub const APP_RC_NUMBER: &str = env!("ASRX_RC_NUMBER");

pub fn app_running_prerelease() -> bool {
    !APP_RC_NUMBER.trim().is_empty()
}

pub fn effective_app_version() -> String {
    let rc = APP_RC_NUMBER.trim();
    if rc.is_empty() {
        APP_VERSION.to_string()
    } else {
        format!("{APP_VERSION}-rc-{rc}")
    }
}

pub struct AppController {
    pub settings: Arc<Mutex<AppSettings>>,
    pub settings_write_locked: bool,
    pub storage: StorageState,
    pub db: AppDatabase,
    pub logger: AppLogger,
    pub runtime: Handle,
    pub appearance: SystemAppearance,
    pub os_ctx: Arc<WindowOsContext>,
    pub engine: Arc<EngineContext>,
    pub details: Arc<DetailsContext>,
    pub search: Arc<SearchContext>,
    pub history: Arc<HistoryContext>,
    pub sync_sec: Arc<SyncSecurityContext>,
    pub workspace: Arc<WorkspaceContext>,
    pub diag: Arc<DiagnosticsContext>,
    pub vpn: Arc<VpnContext>,
    pub playlists: Arc<PlaylistsContext>,
    pub downloads: Arc<DownloadsContext>,
    pub music: Arc<MusicContext>,
    pub p2p: Arc<P2pContext>,
}

impl AppController {
    pub fn bind_to_window(self: &Arc<Self>, ui: &MainWindow) -> bool {
        let settings = self.settings.lock().map(|g| g.clone()).unwrap_or_default();
        let autostart = inspect_autostart(settings.autostart_mode);
        let endpoints = detect_network_endpoints(settings.engine.port);

        ui.set_app_version(SharedString::from(effective_app_version()));
        ui.set_changelog_text(SharedString::from(EMBEDDED_CHANGELOG));
        ui.set_read_only_mode(self.storage.read_only);
        ui.set_data_dir_path(SharedString::from(
            self.storage.paths.root.display().to_string(),
        ));
        ui.set_engine_online(false);
        ui.set_sidebar_mode(settings.sidebar_mode.as_index());
        ui.set_theme_mode(theme_to_index(settings.theme));
        ui.set_use_system_accent(settings.use_system_accent);
        ui.set_accent_color(SharedString::from(settings.accent_color.as_str()));
        ui.set_language_index(lang_to_index(settings.language));
        ui.set_autostart_mode(autostart_to_index(settings.autostart_mode));
        ui.set_autostart_needs_repair(autostart.needs_repair);
        ui.set_minimize_on_start(settings.minimize_to_tray_on_start);
        ui.set_minimize_on_close(settings.minimize_to_tray_on_close);
        ui.set_high_priority_mode(settings.high_priority_mode);
        ui.set_torrents(ModelRc::new(VecModel::<TorrentSummaryRow>::default()));

        let initial_tags: Vec<SharedString> = self
            .engine
            .releases
            .lock()
            .map(|g| {
                g.iter()
                    .take(5)
                    .map(|r| SharedString::from(r.tag.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        ui.set_matrix_releases(ModelRc::new(VecModel::from(initial_tags)));

        push_engine_settings_to_ui(ui, &settings, &endpoints);
        push_players_to_ui(ui, &[], &settings);

        if autostart.needs_repair {
            self.logger.warn(format!(
                "Autostart path mismatch detected (recorded={:?}, current={})",
                autostart.recorded_target, autostart.current_exe
            ));
        }

        apply_platform_capabilities(ui);
        crate::simple_mode_bridge::sync_simple_mode_ui(self, ui);
        let is_dark = apply_theme(ui, &settings, &self.appearance, self.os_ctx.hwnd());
        apply_strings(ui, settings.language);
        self.refresh_logs_in_ui(ui);

        init_details_speed_graph(ui);
        apply_loaded_secrets_to_runtime(self, ui, &self.sync_sec.snapshot_secrets());
        push_metadata_settings_to_ui(self, ui);
        push_search_config_to_ui(self, ui);
        push_history_to_ui(self, ui);
        push_sync_security_to_ui(self, ui);
        push_workspace_to_ui(self, ui);
        push_filtered_logs_to_ui(self, ui);
        sync_mini_console_revision(self, ui);
        sync_vpn_ui(self, ui);
        sync_playlists_ui(self, ui);
        sync_downloads_ui(self, ui);
        crate::music_bridge::sync_music_ui(self, ui);
        crate::series_tracker_bridge::sync_series_tracker_ui(self, ui);

        self.wire_callbacks(ui);
        wire_stage3_callbacks(self, ui);
        wire_details_callbacks(self, ui);
        wire_metadata_settings_callbacks(self, ui);
        wire_search_callbacks(self, ui);
        wire_history_callbacks(self, ui);
        wire_sync_security_callbacks(self, ui);
        wire_workspace_callbacks(self, ui);
        wire_diagnostics_callbacks(self, ui);
        crate::app_updater_bridge::wire_app_updater_and_appearance(self, ui);
        wire_vpn_callbacks(self, ui);
        wire_playlists_callbacks(self, ui);
        wire_downloads_callbacks(self, ui);
        crate::music_bridge::wire_music_callbacks(self, ui);
        crate::tv_cast_app::wire_tv_cast_callbacks(self, ui);
        crate::series_tracker_bridge::wire_series_tracker_callbacks(self, ui);
        wire_mobile_ui_callbacks(self, ui);
        crate::simple_mode_bridge::wire_simple_mode_callbacks(self, ui);
        #[cfg(feature = "p2p-community")]
        crate::p2p_ui_bridge::sync_and_wire_p2p(self, ui);
        is_dark
    }

    fn wire_callbacks(self: &Arc<Self>, ui: &MainWindow) {
        {
            let ctrl = Arc::clone(self);
            let weak = ui.as_weak();
            ui.on_cycle_sidebar_mode(move || {
                let next = ctrl.mutate_settings(|s| {
                    s.sidebar_mode = s.sidebar_mode.cycle();
                });
                if let Some(win) = weak.upgrade() {
                    win.set_sidebar_mode(next.sidebar_mode.as_index());
                }
            });
        }

        {
            let ctrl = Arc::clone(self);
            let weak = ui.as_weak();
            ui.on_set_theme_mode(move |mode_idx| {
                let next = ctrl.mutate_settings(|s| {
                    s.theme = index_to_theme(mode_idx);
                });
                let appearance = detect_system_appearance();
                if let Some(win) = weak.upgrade() {
                    win.set_theme_mode(theme_to_index(next.theme));
                    apply_theme(&win, &next, &appearance, ctrl.os_ctx.hwnd());
                }
            });
        }

        {
            let ctrl = Arc::clone(self);
            let weak = ui.as_weak();
            ui.on_toggle_system_accent(move || {
                let next = ctrl.mutate_settings(|s| {
                    s.use_system_accent = !s.use_system_accent;
                });
                let appearance = detect_system_appearance();
                if let Some(win) = weak.upgrade() {
                    win.set_use_system_accent(next.use_system_accent);
                    apply_theme(&win, &next, &appearance, ctrl.os_ctx.hwnd());
                }
            });
        }

        {
            let ctrl = Arc::clone(self);
            let weak = ui.as_weak();
            ui.on_set_accent_color(move |hex| {
                let raw = hex.trim().to_string();
                let normalized = if raw.starts_with('#') {
                    raw
                } else {
                    format!("#{raw}")
                };
                if parse_hex_rgb(&normalized).is_none() {
                    crate::stage8_helpers::show_toast(
                        &ctrl.runtime,
                        &weak,
                        "Некорректный HEX-цвет (пример: #60CDFF)",
                    );
                    return;
                }
                let next = ctrl.mutate_settings(|s| {
                    s.accent_color = normalized.clone();
                    s.use_system_accent = false;
                });
                let appearance = detect_system_appearance();
                if let Some(win) = weak.upgrade() {
                    win.set_accent_color(SharedString::from(next.accent_color.as_str()));
                    win.set_use_system_accent(false);
                    apply_theme(&win, &next, &appearance, ctrl.os_ctx.hwnd());
                }
            });
        }

        {
            let ctrl = Arc::clone(self);
            let weak = ui.as_weak();
            ui.on_set_language(move |lang_idx| {
                let next = ctrl.mutate_settings(|s| {
                    s.language = index_to_lang(lang_idx);
                });
                if let Some(win) = weak.upgrade() {
                    win.set_language_index(lang_to_index(next.language));
                    apply_strings(&win, next.language);
                    sync_vpn_ui(&ctrl, &win);
                    crate::app_updater_apply::push_open_source_credits_to_ui(&win);
                }
            });
        }

        {
            let ctrl = Arc::clone(self);
            let weak = ui.as_weak();
            ui.on_set_autostart_mode(move |mode_idx| {
                let mode = index_to_autostart(mode_idx);
                let next = ctrl.mutate_settings(|s| {
                    s.autostart_mode = mode;
                });
                if let Some(win) = weak.upgrade() {
                    win.set_autostart_mode(autostart_to_index(next.autostart_mode));
                }
                ctrl.apply_autostart_async(
                    next.autostart_mode,
                    next.minimize_to_tray_on_start,
                    weak.clone(),
                );
            });
        }

        {
            let ctrl = Arc::clone(self);
            let weak = ui.as_weak();
            ui.on_repair_autostart(move || {
                let (mode, min_start) = ctrl
                    .settings
                    .lock()
                    .map(|s| (s.autostart_mode, s.minimize_to_tray_on_start))
                    .unwrap_or((AutostartMode::Off, false));
                ctrl.apply_autostart_async(mode, min_start, weak.clone());
            });
        }

        {
            let ctrl = Arc::clone(self);
            let weak = ui.as_weak();
            ui.on_toggle_minimize_on_start(move || {
                let next = ctrl.mutate_settings(|s| {
                    s.minimize_to_tray_on_start = !s.minimize_to_tray_on_start;
                });
                if let Some(win) = weak.upgrade() {
                    win.set_minimize_on_start(next.minimize_to_tray_on_start);
                }
                if next.autostart_mode != AutostartMode::Off {
                    ctrl.apply_autostart_async(
                        next.autostart_mode,
                        next.minimize_to_tray_on_start,
                        weak.clone(),
                    );
                }
            });
        }

        {
            let ctrl = Arc::clone(self);
            let weak = ui.as_weak();
            ui.on_toggle_minimize_on_close(move || {
                let next = ctrl.mutate_settings(|s| {
                    s.minimize_to_tray_on_close = !s.minimize_to_tray_on_close;
                });
                if let Some(win) = weak.upgrade() {
                    win.set_minimize_on_close(next.minimize_to_tray_on_close);
                }
            });
        }

        {
            let ctrl = Arc::clone(self);
            let weak = ui.as_weak();
            ui.on_toggle_high_priority(move || {
                let next = ctrl.mutate_settings(|s| {
                    s.high_priority_mode = !s.high_priority_mode;
                });
                ctrl.engine.manager.set_high_priority(next.high_priority_mode);
                match set_current_process_high_priority(next.high_priority_mode) {
                    Ok(()) => ctrl.logger.info(format!(
                        "Process priority switched to {}",
                        if next.high_priority_mode {
                            "ABOVE_NORMAL"
                        } else {
                            "NORMAL"
                        }
                    )),
                    Err(err) => ctrl
                        .logger
                        .warn(format!("Failed to update process priority: {err}")),
                }
                if let Some(win) = weak.upgrade() {
                    win.set_high_priority_mode(next.high_priority_mode);
                    ctrl.refresh_logs_in_ui(&win);
                }
            });
        }

        {
            let ctrl = Arc::clone(self);
            let weak = ui.as_weak();
            ui.on_trigger_db_backup(move || {
                let db = ctrl.db.clone();
                let paths = ctrl.storage.paths.clone();
                let include_secrets = ctrl
                    .settings
                    .lock()
                    .map(|s| s.webdav.backup_include_secrets)
                    .unwrap_or(false);
                let ctrl_bg = Arc::clone(&ctrl);
                let weak_inner = weak.clone();

                ctrl.runtime.spawn_blocking(move || {
                    let (note, created_dir) = match create_full_local_backup(&paths, &db, include_secrets) {
                        Ok(info) => {
                            let msg = format!(
                                "Полный бэкап ({} ф.): {}",
                                info.files_count,
                                info.dir_path.display()
                            );
                            ctrl_bg.logger.info(msg.clone());
                            (msg, Some(info.dir_path))
                        }
                        Err(err) => {
                            let msg = format!("Ошибка бэкапа: {err}");
                            ctrl_bg.logger.warn(msg.clone());
                            (msg, None)
                        }
                    };
                    if let Some(dir_path) = created_dir {
                        let c_up = Arc::clone(&ctrl_bg);
                        ctrl_bg.runtime.spawn(async move {
                            crate::local_backup_bridge::upload_backup_to_webdav_if_enabled(&c_up, dir_path)
                                .await;
                        });
                    }
                    let logs = ctrl_bg.logger.recent_events();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = weak_inner.upgrade() {
                            win.set_storage_status_note(SharedString::from(note));
                            push_logs_to_ui(&win, &logs);
                        }
                    });
                });
            });
        }

        {
            let ctrl = Arc::clone(self);
            let weak = ui.as_weak();
            ui.on_detach_requested(move || {
                let tab = weak.upgrade().map(|w| w.get_active_tab()).unwrap_or(0);
                open_detached_window_for_tab(&ctrl, weak.clone(), tab);
                if let Some(win) = weak.upgrade() {
                    ctrl.refresh_logs_in_ui(&win);
                }
            });
        }
    }

    fn apply_autostart_async(
        &self,
        mode: AutostartMode,
        start_minimized: bool,
        weak: slint::Weak<MainWindow>,
    ) {
        let logger = self.logger.clone();
        self.runtime.spawn_blocking(move || {
            let needs_repair = match apply_autostart(mode, start_minimized) {
                Ok(status) => {
                    logger.info(format!(
                        "Autostart applied (mode={:?}, minimized={}, needs_repair={})",
                        status.mode, start_minimized, status.needs_repair
                    ));
                    status.needs_repair
                }
                Err(err) => {
                    logger.warn(format!("Autostart update failed: {err}"));
                    true
                }
            };
            let logs = logger.recent_events();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = weak.upgrade() {
                    win.set_autostart_needs_repair(needs_repair);
                    push_logs_to_ui(&win, &logs);
                }
            });
        });
    }

    pub fn mutate_settings(&self, f: impl FnOnce(&mut AppSettings)) -> AppSettings {
        let updated = {
            let mut guard = self.settings.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut guard);
            guard.bump_revision();
            guard.clone()
        };

        let path = self.storage.paths.settings_json.clone();
        let read_only = self.storage.read_only || self.settings_write_locked;
        let logger = self.logger.clone();
        let snapshot = updated.clone();

        self.runtime.spawn_blocking(move || {
            if let Err(err) = save_settings_atomic(&path, &snapshot, read_only) {
                if !read_only {
                    logger.error(format!("Failed to save settings.json: {err}"));
                }
            }
        });

        updated
    }

    pub fn refresh_logs_in_ui(&self, ui: &MainWindow) {
        let logs = self.logger.recent_events();
        push_logs_to_ui(ui, &logs);
    }
}
