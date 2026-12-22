#[cfg(target_os = "windows")]
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[cfg(target_os = "windows")]
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;
use torrserver_core::{strings_for, Language};
#[cfg(target_os = "windows")]
use torrserver_platform::{
    apply_window_dark_titlebar, apply_window_geometry, apply_window_icon,
    install_torrent_drop_handler,
};
use torrserver_platform::{
    capture_window_geometry, hide_native_window, open_url_in_browser, restore_and_focus_window,
    TrayAction, TrayHandle, TrayIconUpdater, TrayLabels,
};
use std::sync::Mutex;
use torrserver_ui::slint::{self, ComponentHandle};
use torrserver_ui::MainWindow;

use crate::stage8_helpers::SendWeakMainWindow;
use crate::viewmodel::AppController;

pub fn extract_win32_hwnd(ui: &MainWindow) -> isize {
    #[cfg(target_os = "windows")]
    {
        let handle = ui.window().window_handle();
        if let Ok(raw) = handle.window_handle() {
            if let RawWindowHandle::Win32(win32) = raw.as_raw() {
                return win32.hwnd.get();
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = ui;
    0
}

pub struct WindowOsContext {
    pub hwnd: AtomicIsize,
    pub visible: AtomicBool,
    tray_updater: Mutex<Option<TrayIconUpdater>>,
}

impl WindowOsContext {
    pub fn new() -> Self {
        Self {
            hwnd: AtomicIsize::new(0),
            visible: AtomicBool::new(true),
            tray_updater: Mutex::new(None),
        }
    }

    pub fn set_hwnd(&self, hwnd: isize) {
        self.hwnd.store(hwnd, Ordering::Relaxed);
    }

    pub fn hwnd(&self) -> isize {
        self.hwnd.load(Ordering::Relaxed)
    }

    pub fn is_visible(&self) -> bool {
        self.visible.load(Ordering::Relaxed)
    }

    pub fn set_visible(&self, vis: bool) {
        self.visible.store(vis, Ordering::Relaxed);
    }

    pub fn set_tray_updater(&self, updater: TrayIconUpdater) {
        if let Ok(mut g) = self.tray_updater.lock() {
            *g = Some(updater);
        }
    }

    pub fn update_tray_icon_rgba(&self, rgba: Vec<u8>, width: u32, height: u32) {
        if let Ok(g) = self.tray_updater.lock() {
            if let Some(ref updater) = *g {
                updater.set_icon_rgba(rgba, width, height);
            }
        }
    }
}

pub fn show_and_focus(ui: &MainWindow, os_ctx: &WindowOsContext) {
    let _ = ui.show();
    let hwnd = os_ctx.hwnd();
    if hwnd != 0 {
        restore_and_focus_window(hwnd);
    }
    os_ctx.set_visible(true);
    crate::icon_bridge::notify_window_visible(true, &ui.as_weak());
}

pub fn hide_to_tray(ui: &MainWindow, ctrl: &Arc<AppController>) {
    persist_current_geometry(ctrl);
    let hwnd = ctrl.os_ctx.hwnd();
    if hwnd != 0 {
        hide_native_window(hwnd);
    } else {
        let _ = ui.hide();
    }
    ctrl.os_ctx.set_visible(false);
    crate::icon_bridge::notify_window_visible(false, &ui.as_weak());
}

pub fn persist_current_geometry(ctrl: &Arc<AppController>) {
    let hwnd = ctrl.os_ctx.hwnd();
    if let Some(geom) = capture_window_geometry(hwnd) {
        let _ = ctrl.mutate_settings(|s| {
            s.window = geom;
        });
    }
}

pub fn attach_native_window_hooks(ui: &MainWindow, ctrl: &Arc<AppController>, is_dark: bool) {
    #[cfg(target_os = "windows")]
    {
        let hwnd = extract_win32_hwnd(ui);
        ctrl.os_ctx.set_hwnd(hwnd);

        let saved_geom = ctrl
            .settings
            .lock()
            .map(|s| s.window.clone())
            .unwrap_or_default();

        apply_window_geometry(hwnd, &saved_geom);
        apply_window_dark_titlebar(hwnd, is_dark);
        apply_window_icon(hwnd);
        crate::icon_bridge::apply_os_icons_now(ctrl);

        let ctrl_drop = Arc::clone(ctrl);
        let weak_drop = SendWeakMainWindow(ui.as_weak());
        install_torrent_drop_handler(hwnd, move |paths: Vec<PathBuf>| {
            let c_d = Arc::clone(&ctrl_drop);
            let w_d = weak_drop.clone();
            let _ = slint::invoke_from_event_loop(move || {
                let in_downloads = w_d
                    .upgrade()
                    .map(|win| win.get_active_tab() == 2)
                    .unwrap_or(false);
                if in_downloads {
                    crate::downloads_intake::handle_dropped_torrent_files(&c_d, w_d.clone_weak(), paths);
                } else {
                    crate::torrent_actions::upload_torrent_paths_action(&c_d, w_d.clone_weak(), paths);
                }
            });
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (ui, ctrl, is_dark);
    }
}

pub fn spawn_system_tray(
    ui: &MainWindow,
    ctrl: &Arc<AppController>,
    language: Language,
) -> Option<TrayHandle> {
    if !torrserver_platform::PlatformCapabilities::current().supports_tray {
        return None;
    }
    let bundle = strings_for(language);
    let labels = TrayLabels {
        tooltip: format!("{} {}", bundle.app_title, crate::viewmodel::APP_VERSION),
        open_window: bundle.tray_open_window.to_string(),
        rescue_ui: "Восстановить интерфейс (Ctrl+Shift+R)".to_string(),
        restart_engine: bundle.tray_restart_engine.to_string(),
        open_web_ui: bundle.tray_open_web.to_string(),
        exit_app: bundle.tray_exit.to_string(),
    };

    let weak = SendWeakMainWindow(ui.as_weak());
    let ctrl_cb = Arc::clone(ctrl);

    match TrayHandle::spawn(labels, move |action| match action {
        TrayAction::ToggleVisibility => {
            let weak_ui = weak.clone();
            let ctrl_inner = Arc::clone(&ctrl_cb);
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = weak_ui.upgrade() {
                    if ctrl_inner.os_ctx.is_visible() {
                        hide_to_tray(&win, &ctrl_inner);
                    } else {
                        show_and_focus(&win, &ctrl_inner.os_ctx);
                    }
                }
            });
        }
        TrayAction::RestoreForeground => {
            let weak_ui = weak.clone();
            let ctrl_inner = Arc::clone(&ctrl_cb);
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = weak_ui.upgrade() {
                    show_and_focus(&win, &ctrl_inner.os_ctx);
                }
            });
        }
        TrayAction::RescueUi => {
            let weak_ui = weak.clone();
            let ctrl_inner = Arc::clone(&ctrl_cb);
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = weak_ui.upgrade() {
                    show_and_focus(&win, &ctrl_inner.os_ctx);
                    crate::design_bridge::trigger_ui_rescue(&ctrl_inner, &win);
                }
            });
        }
        TrayAction::RestartEngine => {
            crate::engine_actions::restart_engine_action(&ctrl_cb, weak.clone_weak());
        }
        TrayAction::OpenWebUi => {
            let url = ctrl_cb
                .settings
                .lock()
                .map(|s| s.engine.effective_base_url())
                .unwrap_or_else(|_| "http://127.0.0.1:8090".to_string());
            if let Err(err) = open_url_in_browser(&url) {
                ctrl_cb
                    .logger
                    .warn(format!("Failed to open browser for {url}: {err}"));
            } else {
                ctrl_cb.logger.info(format!("Opened Web UI in browser: {url}"));
            }
        }
        TrayAction::Exit => {
            let ctrl_inner = Arc::clone(&ctrl_cb);
            let _ = slint::invoke_from_event_loop(move || {
                persist_current_geometry(&ctrl_inner);
                let _ = slint::quit_event_loop();
            });
        }
    }) {
        Ok(handle) => {
            ctrl.os_ctx.set_tray_updater(handle.updater());
            crate::icon_bridge::apply_os_icons_now(ctrl);
            ctrl.logger.info("Windows system tray initialized");
            Some(handle)
        }
        Err(err) => {
            ctrl.logger
                .warn(format!("System tray unavailable: {err}"));
            None
        }
    }
}
