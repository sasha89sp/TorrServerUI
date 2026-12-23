mod activity_bridge; mod activity_rows; mod activity_traces; mod app_updater_apply;
mod app_updater_bridge;
mod appearance_bridge;
mod bootstrap;
mod browser_bridge;
mod changelog_fmt;
mod design_bridge; mod profile_archive_bridge; mod icon_bridge;
mod detached_window;
mod details_bridge;
mod details_state;
mod details_ui;
mod diagnostics_autofix;
mod diagnostics_bridge;
mod diagnostics_tasks;
mod downloads_actions;
mod downloads_aria2;
mod downloads_aria2_helpers;
mod downloads_bridge;
mod downloads_eco;
mod downloads_inspector;
mod downloads_intake;
mod downloads_rqbit;
mod downloads_rqbit_seeding;
mod downloads_search_bridge;
mod downloads_security;
mod downloads_series;
mod downloads_state;
mod downloads_ui;
mod downloads_worker;
mod downloads_workspace_wire;
mod embedded_player_bridge;
mod embedded_player_cmds;
mod embedded_player_gpu;
mod embedded_player_wire;
mod embedded_player_wire_media;
mod engine_actions;
mod engine_bridge;
mod engine_callbacks;
mod engine_state;
mod episode_sync;
mod history_bridge;
mod lan_bridge_app;
mod lan_discover;
mod link_opener;
mod local_backup_bridge;
mod metadata_bridge;
mod music_actions;
mod music_bridge;
mod music_bridge_extra;
mod music_bridge_wire;
mod music_direct_actions;
mod music_discovery;
mod music_discovery_fast;
mod music_explore;
mod music_fallback;
mod music_media;
mod music_playlists_bridge;
mod music_rebuild;
mod music_search_helper;
mod music_state;
mod music_wave;
mod os_bridge;
mod p2p_bridge;
#[cfg(feature = "p2p-community")] mod p2p_ui_bridge;
#[cfg(feature = "p2p-community")] mod p2p_ui_community;
#[cfg(feature = "p2p-community")] mod p2p_ui_family;
#[cfg(feature = "p2p-community")] mod p2p_ui_mappers;
#[cfg(feature = "p2p-community")] mod p2p_ui_prefs;
#[cfg(feature = "p2p-community")] mod p2p_ui_sink;
mod p2p_updater_host;
#[cfg(not(feature = "p2p-community"))] mod p2p_sidecar;
#[cfg(not(feature = "p2p-community"))] mod p2p_sidecar_cache;
#[cfg(not(feature = "p2p-community"))] mod p2p_sidecar_ui;
mod playback_ipc;
mod playlists_bridge;
mod playlists_export;
mod poster_sync;
mod power_bridge;
mod qa_checklist;
mod search_add;
mod search_bridge;
mod search_config_bridge;
mod search_preview_bridge;
mod search_row_builder;
mod search_state;
mod search_webview;
mod series_tracker_bridge;
mod session_monitor;
mod share_bridge;
mod sidecar_hub_bridge;
mod sidebar_power;
mod simple_mode_bridge;
mod stage8_helpers;
mod sync_security_bridge;
mod sync_security_state;
mod table_actions; mod table_bridge; mod table_rows;
mod tor_bridge;
mod torrent_actions;
mod torrent_import;
mod torrent_playback;
mod torrents_ui;
mod tv_cast_app; mod tv_remote_app;
mod ui_strings_stage67; mod unified_shell_actions; mod unified_shell_bridge; mod unified_shell_callbacks; mod tab_table_rows; mod table_sort_helper; mod zones_bridge; mod music_table_rows; mod music_table_actions;
mod ui_sync;
mod viewmodel;
mod vpn_bridge;
mod vpn_failover;
mod vpn_sysproxy;
mod vpn_warp;
mod watched_actions;
mod webdav_sync;
mod workspace_bridge;

use bootstrap::bootstrap_app_on_large_stack;
use diagnostics_bridge::refresh_crash_status_async;
use torrserver_core::CliArgs;
use diagnostics_tasks::{run_self_check_action, start_live_profiler_loop};
use downloads_worker::start_downloads_maintenance_loop;
use engine_bridge::start_background_services;
#[cfg(not(target_os = "android"))]
use os_bridge::{attach_native_window_hooks, persist_current_geometry, spawn_system_tray};
use std::path::PathBuf;
use std::sync::Arc;
use torrserver_infra::save_settings_atomic;
use torrserver_platform::{android_log_error, android_log_info, set_android_foreground_service};
#[cfg(not(target_os = "android"))]
use torrserver_ui::slint::{self, CloseRequestResponse, ComponentHandle};
#[cfg(target_os = "android")]
use torrserver_ui::slint::{self, ComponentHandle};
use torrserver_ui::MainWindow;
use viewmodel::AppController;
#[cfg(target_os = "android")]
use viewmodel::APP_VERSION;
use webdav_sync::start_backup_scheduler;

/// Desktop entry point called from `main.rs` (`AsrX.exe` / macOS / Linux).
pub fn run_desktop_main() {
    let cli = CliArgs::parse_from_env();
    if let Some(url) = cli.internal_webview_url.as_deref() {
        let title = cli.webview_title.as_deref().unwrap_or("AsrX");
        if let Err(err) =
            torrserver_platform::run_macos_webview_subprocess(url, title, cli.harvest_cookies)
        {
            eprintln!("AsrX WebView subprocess error: {err}");
        }
        return;
    }
    torrserver_infra::cleanup_old_windows_exe();
    if let Err(err) =
        run_torrserver_ui_inner(cli.data_dir, cli.start_minimized, cli.after_update, cli.wait_pid)
    {
        eprintln!("AsrX startup error: {err}");
    }
}

/// Native Android entry point invoked by `android.app.NativeActivity` via Slint `backend-android-activity-06`.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "Rust" fn android_main(app: ::slint::android::AndroidApp) {
    let last_panic: Arc<std::sync::Mutex<Option<String>>> = Arc::new(std::sync::Mutex::new(None));
    let panic_capture = Arc::clone(&last_panic);
    std::panic::set_hook(Box::new(move |info| {
        let payload = if let Some(msg) = info.payload().downcast_ref::<&str>() {
            (*msg).to_string()
        } else if let Some(msg) = info.payload().downcast_ref::<String>() {
            msg.clone()
        } else {
            "Unknown panic".to_string()
        };
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let bt = std::backtrace::Backtrace::force_capture();
        let report = format!("Location: {loc}\nMessage: {payload}\nBacktrace:\n{bt}");
        if let Ok(mut guard) = panic_capture.lock() {
            *guard = Some(report.clone());
        }
        android_log_error(&format!("ANDROID PANIC: {report}"));
    }));
    android_log_info(&format!("android_main entered ({APP_VERSION})"));

    // Keep `slint::android::init` + `ui.run()` on the `android_main` thread because `android-activity`
    // prepares and binds its `ALooper` + `AInputQueue` to this thread; heavy bootstrap still runs on
    // a dedicated 8 MB thread inside `bootstrap_app_on_large_stack`.
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        run_android_inner(app)
    }));
    match outcome {
        Ok(Ok(())) => {
            android_log_info("Android UI session completed cleanly");
        }
        Ok(Err((title, details))) => {
            android_log_error(&format!("{title}: {details}"));
            torrserver_platform::show_android_startup_error(&title, &details);
        }
        Err(panic_err) => {
            let msg = if let Some(s) = panic_err.downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = panic_err.downcast_ref::<String>() {
                s.clone()
            } else {
                "Panic without string message".to_string()
            };
            let details = last_panic
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .unwrap_or(msg);
            android_log_error(&format!("Caught Android startup panic: {details}"));
            torrserver_platform::show_android_startup_error(
                "Критическая ошибка запуска (Panic)",
                &details,
            );
        }
    }
}

#[cfg(target_os = "android")]
fn run_android_inner(app: ::slint::android::AndroidApp) -> Result<(), (String, String)> {
    android_log_info("Android startup thread running on android-activity ALooper thread");
    let data_dir = app.internal_data_path();
    torrserver_platform::init_android_runtime(
        app.vm_as_ptr(),
        app.activity_as_ptr(),
        data_dir.clone(),
    );
    let resolved_dir = data_dir.or_else(torrserver_platform::android_internal_data_dir);
    let user_data = resolved_dir.map(|d| d.join("UserData"));
    android_log_info(&format!(
        "Android UserData target: {}",
        user_data
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "<fallback>".to_string())
    ));

    if let Err(err) = ::slint::android::init(app) {
        return Err((
            "Ошибка инициализации Slint Android".to_string(),
            format!("slint::android::init failed: {err}"),
        ));
    }
    android_log_info("Slint Android backend initialized (software renderer)");
    run_torrserver_ui_inner(user_data, false, false, None)
        .map_err(|err| ("Ошибка запуска AsrX".to_string(), err))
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
    music_wave::start_music_monitor_loop(controller, weak.clone());
    activity_bridge::start_activity_ui_loop(controller, weak.clone()); power_bridge::start_power_timer_loop(controller, weak.clone());
    app_updater_bridge::start_silent_startup_update_check(controller, weak.clone());
    lan_bridge_app::ensure_lan_bridge_listener(controller, weak.clone());
    lan_bridge_app::auto_resume_seeding_on_startup(controller, weak.clone());
    #[cfg(feature = "p2p-community")]
    {
        let p2p_cfg = controller
            .settings
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        let sink = p2p_ui_bridge::build_p2p_sink(controller, weak.clone());
        if let Err(err) = controller.p2p.start_worker(&p2p_cfg, sink) {
            controller
                .logger
                .warn(format!("P2P worker startup warning: {err}"));
        } else if p2p_cfg.p2p.enabled {
            p2p_updater_host::check_cold_start_bootstrap_async(controller, weak.clone());
        }
    }
    #[cfg(not(feature = "p2p-community"))]
    {
        let (on, ro) = controller.settings.lock().map(|s| (s.p2p.enabled, s.p2p.relay_only)).unwrap_or((false, false));
        if on {
            p2p_sidecar_ui::ensure_sidecar_and_poll(controller, weak.clone(), true, ro);
            p2p_updater_host::check_cold_start_bootstrap_async(controller, weak.clone());
        }
    }
    #[cfg(not(target_os = "android"))]
    tv_cast_app::scan_tv_devices_async(controller, weak.clone(), false);
    tv_remote_app::start_tv_remote_poller(controller, weak);
}

/// Shared cross-platform startup lifecycle for Desktop and Android builds.
#[inline(never)]
pub fn run_torrserver_ui(cli_data_dir: Option<PathBuf>, cli_start_minimized: bool) {
    if let Err(err) = run_torrserver_ui_inner(cli_data_dir, cli_start_minimized, false, None) {
        eprintln!("AsrX startup error: {err}");
    }
}

#[inline(never)]
fn run_torrserver_ui_inner(
    cli_data_dir: Option<PathBuf>,
    cli_start_minimized: bool,
    after_update: bool,
    wait_pid: Option<u32>,
) -> Result<(), String> {
    let Some(boot) =
        bootstrap_app_on_large_stack(cli_data_dir, cli_start_minimized, after_update, wait_pid)?
    else {
        return Ok(());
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
            return Err(msg);
        }
    };
    android_log_info("Slint MainWindow created; binding controller...");
    let is_dark = controller.bind_to_window(&ui);
    android_log_info("AppController bound to Slint MainWindow");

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
        sync_android_safe_insets_to_ui(&ui);
        let weak_insets = ui.as_weak();
        controller.runtime.spawn(async move {
            for delay_ms in [250u64, 700, 1500] {
                tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                let (top_dp, bottom_dp) = torrserver_platform::android_safe_insets_dp();
                let w_ui = weak_insets.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_ui.upgrade() {
                        let m = win.global::<torrserver_ui::MobileUiState>();
                        m.set_safe_top_inset(top_dp as f32);
                        m.set_safe_bottom_inset(bottom_dp as f32);
                    }
                });
            }
        });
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
        let os_ctx_ipc = Arc::clone(&os_ctx);
        let weak_ipc = crate::stage8_helpers::SendWeakMainWindow(ui.as_weak());
        if let Err(err) = single_instance_guard.start_ipc_listener(move || {
            let ctx = Arc::clone(&os_ctx_ipc);
            let w = weak_ipc.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w.upgrade() {
                    os_bridge::show_and_focus(&win, &ctx);
                }
            });
        }) {
            logger.warn(format!("Single Instance IPC listener warning: {err}"));
        }

        let tray = spawn_system_tray(&ui, &controller, initial_language);
        let tray_available =
            torrserver_platform::PlatformCapabilities::current().supports_tray && tray.is_some();

        if start_minimized && tray_available {
            let hwnd = os_ctx.hwnd();
            if hwnd != 0 {
                torrserver_platform::hide_native_window(hwnd);
            }
            os_ctx.set_visible(false); icon_bridge::notify_window_visible(false, &ui.as_weak());
            logger.info("Started minimized to system tray");
        }

        let (ctrl_close, w_close) = (Arc::clone(&controller), ui.as_weak());
        ui.window().on_close_requested(move || {
            let min_to_tray = ctrl_close
                .settings
                .lock()
                .map(|s| s.minimize_to_tray_on_close)
                .unwrap_or(false);

            persist_current_geometry(&ctrl_close);
            if min_to_tray && tray_available {
                let hwnd = ctrl_close.os_ctx.hwnd();
                if hwnd != 0 {
                    torrserver_platform::hide_native_window(hwnd);
                }
                ctrl_close.os_ctx.set_visible(false); icon_bridge::notify_window_visible(false, &w_close);
                CloseRequestResponse::KeepWindowShown
            } else {
                let _ = slint::quit_event_loop();
                CloseRequestResponse::HideWindow
            }
        });
        tray
    };

    controller.refresh_logs_in_ui(&ui);

    #[cfg(target_os = "android")]
    let mut ui_run_error: Option<String> = None;

    #[cfg(target_os = "android")]
    {
        android_log_info("Entering Slint ui.run() on Android");
        if let Err(err) = ui.run() {
            let msg = format!("Slint Android ui.run() exited with error: {err}");
            logger.error(msg.clone());
            android_log_error(&msg);
            ui_run_error = Some(msg);
        } else {
            android_log_info("Slint Android ui.run() exited");
        }
    }

    #[cfg(not(target_os = "android"))]
    if let Err(err) = slint::run_event_loop_until_quit() {
        logger.error(format!("Slint event loop exited with error: {err}"));
    }

    embedded_player_bridge::stop_embedded_player_if_running();
    music_wave::drop_active_radio_torrent_sync(&controller);
    controller.music.shutdown();
    controller.p2p.shutdown();
    controller.vpn.shutdown();
    runtime.block_on(controller.downloads.lan_bridge.stop_tv_remux());
    runtime.block_on(controller.downloads.rqbit.shutdown_now());
    controller.downloads.shutdown_all();
    set_android_foreground_service(false, "App exit");
    controller.engine.manager.shutdown_on_exit();

    let traffic_persisted = controller.vpn.manager.traffic_snapshot().to_persisted_stats(chrono::Utc::now().timestamp());
    if let Ok(mut s) = controller.settings.lock() {
        s.amnezia.traffic = traffic_persisted;
        let ro = controller.storage.read_only || controller.settings_write_locked;
        let _ = save_settings_atomic(&controller.storage.paths.settings_json, &s, ro);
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

    #[cfg(target_os = "android")]
    if let Some(err) = ui_run_error {
        return Err(err);
    }
    Ok(())
}

#[cfg(target_os = "android")]
fn sync_android_safe_insets_to_ui(ui: &MainWindow) {
    let (top_dp, bottom_dp) = torrserver_platform::android_safe_insets_dp();
    android_log_info(&format!(
        "Android Edge-to-Edge safe insets: top={top_dp}dp, bottom={bottom_dp}dp"
    ));
    let m = ui.global::<torrserver_ui::MobileUiState>();
    m.set_safe_top_inset(top_dp as f32);
    m.set_safe_bottom_inset(bottom_dp as f32);
}
