mod bootstrap;
mod cli;
mod detached_window;
mod details_bridge;
mod details_state;
mod details_ui;
mod diagnostics_bridge;
mod diagnostics_tasks;
mod downloads_actions;
mod downloads_aria2;
mod downloads_aria2_helpers;
mod downloads_bridge;
mod downloads_series;
mod downloads_state;
mod downloads_ui;
mod downloads_worker;
mod engine_actions;
mod engine_bridge;
mod engine_callbacks;
mod engine_state;
mod episode_sync;
mod history_bridge;
mod lan_bridge_app;
mod lan_discover;
mod local_backup_bridge;
mod metadata_bridge;
mod os_bridge;
mod playback_ipc;
mod playlists_bridge;
mod playlists_export;
mod poster_sync;
mod search_add;
mod search_bridge;
mod search_config_bridge;
mod search_preview_bridge;
mod search_state;
mod search_webview;
mod series_tracker_bridge;
mod simple_mode_bridge;
mod stage8_helpers;
mod sync_security_bridge;
mod sync_security_state;
mod torrent_actions;
mod torrent_import;
mod torrent_playback;
mod torrents_ui;
mod tv_cast_app;
mod ui_strings_stage67;
mod ui_sync;
mod viewmodel;
mod vpn_bridge;
mod vpn_failover;
mod watched_actions;
mod webdav_sync;
mod workspace_bridge;

use bootstrap::bootstrap_app_on_large_stack;
use cli::CliArgs;
use diagnostics_bridge::refresh_crash_status_async;
use diagnostics_tasks::{run_self_check_action, start_live_profiler_loop};
use downloads_worker::start_downloads_maintenance_loop;
use engine_bridge::start_background_services;
#[cfg(not(target_os = "android"))]
use os_bridge::{
    attach_native_window_hooks, persist_current_geometry, show_and_focus, spawn_system_tray,
};
use std::path::PathBuf;
use std::sync::Arc;
use torrserver_infra::save_settings_atomic;
use torrserver_platform::{android_log_error, android_log_info, set_android_foreground_service};
#[cfg(not(target_os = "android"))]
use torrserver_ui::slint::{self, CloseRequestResponse, ComponentHandle};
#[cfg(target_os = "android")]
use torrserver_ui::slint::ComponentHandle;
use torrserver_ui::MainWindow;
use viewmodel::AppController;
#[cfg(target_os = "android")]
use viewmodel::APP_VERSION;
use webdav_sync::start_backup_scheduler;

/// Desktop entry point called from `main.rs` (`TorrServerUI.exe` / macOS / Linux).
pub fn run_desktop_main() {
    let cli = CliArgs::parse_from_env();
    run_torrserver_ui(cli.data_dir, cli.start_minimized);
}

/// Native Android entry point invoked by `android.app.NativeActivity` via Slint `backend-android-activity-06`.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "Rust" fn android_main(app: ::slint::android::AndroidApp) {
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let bt = std::backtrace::Backtrace::force_capture();
        android_log_error(&format!("EARLY ANDROID PANIC at {loc}: {info}\n{bt}"));
    }));
    android_log_info(&format!("android_main entered ({APP_VERSION})"));

    let data_dir = app.internal_data_path();
    torrserver_platform::init_android_runtime(
        app.vm_as_ptr(),
        app.activity_as_ptr(),
        data_dir.clone(),
    );
    if let Err(err) = ::slint::android::init(app) {
        android_log_error(&format!("Slint Android init failed: {err}"));
        return;
    }
    android_log_info("Slint Android backend initialized (software renderer)");
    let user_data = data_dir.map(|d| d.join("UserData"));
    run_torrserver_ui(user_data, false);
}

fn spawn_all_background_services(
    controller: &Arc<AppController>,
    weak: torrserver_ui::slint::Weak<MainWindow>,
) {
    start_background_services(controller, weak.clone());
    poster_sync::start_background_poster_fetcher(controller, weak.clone());
    start_backup_scheduler(controller);
    refresh_crash_status_async(controller, weak.clone());
    run_self_check_action(controller, weak.clone());
    start_live_profiler_loop(controller, weak.clone());
    start_downloads_maintenance_loop(controller, weak.clone());
    episode_sync::bootstrap_episode_sync(controller, weak.clone());
    series_tracker_bridge::start_series_tracker_loop(controller, weak.clone());
    #[cfg(not(target_os = "android"))]
    {
        lan_bridge_app::ensure_lan_bridge_listener(controller, weak.clone());
        lan_bridge_app::auto_resume_seeding_on_startup(controller, weak.clone());
        tv_cast_app::scan_tv_devices_async(controller, weak, false);
    }
}

/// Shared cross-platform startup lifecycle for Desktop and Android builds.
#[inline(never)]
pub fn run_torrserver_ui(cli_data_dir: Option<PathBuf>, cli_start_minimized: bool) {
    let Some(boot) = bootstrap_app_on_large_stack(cli_data_dir, cli_start_minimized) else {
        return;
    };

    let controller = boot.controller;
    let db = boot.db;
    let logger = boot.logger;
    let os_ctx = boot.os_ctx;
    let single_instance_guard = boot.single_instance_guard;
    let runtime = boot.runtime;
    #[cfg(not(target_os = "android"))]
    let start_minimized = boot.start_minimized;
    #[cfg(not(target_os = "android"))]
    let initial_language = boot.initial_language;

    android_log_info("Creating Slint MainWindow...");
    let ui = match MainWindow::new() {
        Ok(win) => win,
        Err(err) => {
            let msg = format!("Failed to create Slint MainWindow: {err}");
            logger.error(msg.clone());
            android_log_error(&msg);
            return;
        }
    };
    android_log_info("Slint MainWindow created; binding controller...");
    let is_dark = controller.bind_to_window(&ui);

    #[cfg(not(target_os = "android"))]
    {
        if let Err(err) = ui.show() {
            logger.error(format!("Failed to show Slint MainWindow: {err}"));
        }
        attach_native_window_hooks(&ui, &controller, is_dark);
        spawn_all_background_services(&controller, ui.as_weak());
    }
    #[cfg(target_os = "android")]
    {
        let _ = is_dark;
        let ctrl_bg = Arc::clone(&controller);
        let weak_bg = ui.as_weak();
        controller.runtime.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
            android_log_info("Starting deferred Android background services");
            spawn_all_background_services(&ctrl_bg, weak_bg);
        });
    }

    #[cfg(not(target_os = "android"))]
    let _tray_guard = {
        let weak_ipc = ui.as_weak();
        let os_ctx_ipc = Arc::clone(&os_ctx);
        if let Err(err) = single_instance_guard.start_ipc_listener(move || {
            let weak_ui = weak_ipc.clone();
            let ctx = Arc::clone(&os_ctx_ipc);
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = weak_ui.upgrade() {
                    show_and_focus(&win, &ctx);
                }
            });
        }) {
            logger.warn(format!("Single Instance IPC listener warning: {err}"));
        }

        let tray = spawn_system_tray(&ui, &controller, initial_language);
        let tray_available =
            torrserver_platform::PlatformCapabilities::current().supports_tray && tray.is_some();

        if start_minimized && tray_available {
            let _ = ui.hide();
            os_ctx.set_visible(false);
            logger.info("Started minimized to system tray (--minimized)");
        }

        let ctrl_close = Arc::clone(&controller);
        ui.window().on_close_requested(move || {
            let min_to_tray = ctrl_close
                .settings
                .lock()
                .map(|s| s.minimize_to_tray_on_close)
                .unwrap_or(false);

            persist_current_geometry(&ctrl_close);
            if min_to_tray && tray_available {
                ctrl_close.os_ctx.set_visible(false);
                CloseRequestResponse::HideWindow
            } else {
                let _ = slint::quit_event_loop();
                CloseRequestResponse::HideWindow
            }
        });
        tray
    };

    controller.refresh_logs_in_ui(&ui);

    #[cfg(target_os = "android")]
    {
        android_log_info("Entering Slint ui.run() on Android");
        if let Err(err) = ui.run() {
            let msg = format!("Slint Android ui.run() exited with error: {err}");
            logger.error(msg.clone());
            android_log_error(&msg);
        }
        android_log_info("Slint Android ui.run() exited");
    }

    #[cfg(not(target_os = "android"))]
    if let Err(err) = slint::run_event_loop_until_quit() {
        logger.error(format!("Slint event loop exited with error: {err}"));
    }

    controller.vpn.shutdown();
    controller.downloads.shutdown_all();
    set_android_foreground_service(false, "App exit");
    controller.engine.manager.shutdown_on_exit();

    let final_settings = controller.settings.lock().map(|s| s.clone()).ok();
    if let Some(snapshot) = final_settings {
        let ro = controller.storage.read_only || controller.settings_write_locked;
        let _ = save_settings_atomic(&controller.storage.paths.settings_json, &snapshot, ro);
    }

    if let Err(err) = db.checkpoint_truncate() {
        logger.warn(format!("SQLite wal_checkpoint(TRUNCATE) warning: {err}"));
    } else {
        logger.info("SQLite WAL checkpoint(TRUNCATE) completed cleanly");
    }

    #[cfg(not(target_os = "android"))]
    drop(_tray_guard);
    let _ = os_ctx;
    drop(single_instance_guard);
    drop(runtime);
}
