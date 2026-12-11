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

use cli::CliArgs;
use details_state::DetailsContext;
use diagnostics_bridge::{refresh_crash_status_async, DiagnosticsContext};
use diagnostics_tasks::{run_self_check_action, start_live_profiler_loop};
use downloads_bridge::DownloadsContext;
use downloads_worker::start_downloads_maintenance_loop;
use engine_bridge::start_background_services;
use engine_state::EngineContext;
#[cfg(not(target_os = "android"))]
use os_bridge::{
    attach_native_window_hooks, persist_current_geometry, show_and_focus, spawn_system_tray,
};
use os_bridge::WindowOsContext;
use playlists_bridge::PlaylistsContext;
use search_state::{HistoryContext, SearchContext};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use sync_security_state::SyncSecurityContext;
use tokio::runtime::Builder as RuntimeBuilder;
use torrserver_core::{AppSettings, ModuleRegistry, SecretBundle, SecretStoreMode};
use torrserver_infra::{
    bootstrap_storage, create_pre_upgrade_backup_if_needed, inspect_secrets_file_mode,
    install_panic_hook, is_version_downgrade, load_history, load_secrets_dpapi, load_settings,
    peek_recorded_app_version, save_settings_atomic, scan_external_modules, AppDatabase, AppLogger,
    DbError, SettingsStoreError,
};
use torrserver_platform::{
    acquire_single_instance, android_log_error, android_log_info, detect_system_appearance,
    set_android_foreground_service, set_current_process_high_priority, SingleInstanceOutcome,
};
#[cfg(not(target_os = "android"))]
use torrserver_ui::slint::{self, CloseRequestResponse, ComponentHandle};
#[cfg(target_os = "android")]
use torrserver_ui::slint::ComponentHandle;
use torrserver_ui::MainWindow;
use viewmodel::{AppController, APP_VERSION};
use vpn_bridge::VpnContext;
use webdav_sync::start_backup_scheduler;
use workspace_bridge::WorkspaceContext;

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
    android_log_info("Slint Android backend initialized");
    let user_data = data_dir.map(|d| d.join("UserData"));
    run_torrserver_ui(user_data, false);
}

/// Shared cross-platform startup lifecycle for Desktop and Android builds.
pub fn run_torrserver_ui(cli_data_dir: Option<PathBuf>, cli_start_minimized: bool) {
    let mut storage = bootstrap_storage(cli_data_dir.as_deref());

    // Single Instance guard bound to SHA-256 of UserData/ path.
    let single_instance_guard = match acquire_single_instance(&storage.paths.root) {
        SingleInstanceOutcome::Primary(guard) => guard,
        SingleInstanceOutcome::SecondaryNotified => return,
    };

    install_panic_hook(
        storage.paths.crash_log.clone(),
        APP_VERSION,
        storage.read_only,
    );

    let logger = AppLogger::new(storage.paths.log_file.clone(), storage.read_only);
    logger.info(format!(
        "TorrServerUI {APP_VERSION} starting (data_dir={}, read_only={}, minimized={})",
        storage.paths.root.display(),
        storage.read_only,
        cli_start_minimized
    ));

    if storage.migrated_from_legacy {
        logger.info("Migrated legacy data/ and config.json into UserData/");
    }
    for warn in &storage.warnings {
        logger.warn(warn.clone());
    }

    let mut settings_write_locked = false;
    let settings = match load_settings(&storage.paths.settings_json) {
        Ok(loaded) => loaded,
        Err(SettingsStoreError::Version(err)) => {
            settings_write_locked = true;
            logger.error(format!(
                "Schema downgrade protection triggered: {err}. Locking settings writes and loading safe defaults."
            ));
            AppSettings::default()
        }
        Err(err) => {
            logger.warn(format!("Failed to load settings.json ({err}); using defaults"));
            AppSettings::default()
        }
    };

    if !storage.read_only && !settings_write_locked && !storage.paths.settings_json.exists() {
        if let Err(err) = save_settings_atomic(&storage.paths.settings_json, &settings, false) {
            logger.warn(format!("Initial settings.json write failed: {err}"));
        }
    }

    if let Err(err) = set_current_process_high_priority(settings.high_priority_mode) {
        logger.warn(format!("Process priority init warning: {err}"));
    }

    // Pre-upgrade automatic backup before opening/migrating app_data.db on upgrade.
    let recorded_ver = peek_recorded_app_version(&storage.paths.app_data_db);
    let version_downgraded = recorded_ver
        .as_deref()
        .map(|prev| is_version_downgrade(prev, APP_VERSION))
        .unwrap_or(false);
    if version_downgraded {
        let prev = recorded_ver.as_deref().unwrap_or("unknown");
        logger.warn(format!(
            "App version downgrade detected ({prev} -> {APP_VERSION}); skipping upgrade backup."
        ));
    } else if let Ok(Some(info)) = create_pre_upgrade_backup_if_needed(
        &storage.paths,
        recorded_ver.as_deref(),
        APP_VERSION,
        storage.read_only,
    ) {
        logger.info(format!(
            "Auto pre-upgrade backup created ({} files) before {APP_VERSION}: {}",
            info.files_count,
            info.dir_path.display()
        ));
    }

    let db = match AppDatabase::open(&storage.paths.app_data_db, storage.read_only) {
        Ok(database) => {
            logger.info(format!(
                "SQLite app_data.db ready (read_only={})",
                database.is_read_only()
            ));
            if !database.is_read_only() && !version_downgraded {
                let _ = database.set_kv("last_app_version", APP_VERSION);
            }
            database
        }
        Err(DbError::NewerSchema { found, supported }) => {
            settings_write_locked = true;
            storage.read_only = true;
            let msg = format!(
                "Защита от отката БД: app_data.db версии {found} новее поддерживаемой {supported}. Включён режим только чтения."
            );
            storage.warnings.push(msg.clone());
            logger.error(msg);
            AppDatabase::open(&storage.paths.app_data_db, true)
                .unwrap_or_else(|_| AppDatabase::empty_read_only())
        }
        Err(err) => {
            logger.error(format!(
                "SQLite open failed ({err}); falling back to empty read-only database handle"
            ));
            AppDatabase::empty_read_only()
        }
    };

    let mut module_registry = ModuleRegistry::with_builtins(APP_VERSION);
    let ext_count = scan_external_modules(&storage.paths.modules_dir, &mut module_registry);
    logger.info(format!(
        "ModuleRegistry initialized ({} built-in, {} external in UserData/modules/)",
        module_registry.list().len().saturating_sub(ext_count),
        ext_count
    ));

    let runtime = match RuntimeBuilder::new_multi_thread()
        .enable_all()
        .worker_threads(3)
        .thread_name("tsui-worker")
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            let msg = format!("Failed to start background tokio runtime: {err}");
            logger.error(msg.clone());
            android_log_error(&msg);
            return;
        }
    };

    #[cfg(not(target_os = "android"))]
    let start_minimized = cli_start_minimized || settings.minimize_to_tray_on_start;
    #[cfg(not(target_os = "android"))]
    let initial_language = settings.language;
    let appearance = detect_system_appearance();
    let os_ctx = Arc::new(WindowOsContext::new());
    let engine = Arc::new(EngineContext::new(
        storage.paths.torrserver_dir.clone(),
        settings.engine.keep_alive_on_exit,
        settings.high_priority_mode,
    ));

    let details = Arc::new(DetailsContext::default());
    let search = Arc::new(SearchContext::default());
    let history_store = load_history(&storage.paths.history_json);
    let history = Arc::new(HistoryContext::new(history_store));

    // Bootstrap SecretStore (`UserData/secrets.enc`) via Native OS store (DPAPI/Keychain/Keystore) or Master Password.
    let file_secret_mode = inspect_secrets_file_mode(&storage.paths.secrets_enc);
    let effective_secret_mode = file_secret_mode.unwrap_or(settings.secret_store_mode);
    let (secrets_unlocked, master_unlock_req, initial_secrets) = match effective_secret_mode {
        SecretStoreMode::MasterPassword => {
            let needs_unlock = file_secret_mode == Some(SecretStoreMode::MasterPassword);
            if needs_unlock {
                logger.info("SecretStore locked: waiting for Master Password unlock");
            }
            (false, needs_unlock, SecretBundle::default())
        }
        SecretStoreMode::Dpapi => match load_secrets_dpapi(&storage.paths.secrets_enc) {
            Ok(bundle) => {
                logger.info("SecretStore loaded via native OS keystore");
                (true, false, bundle)
            }
            Err(err) => {
                logger.warn(format!("SecretStore native load fallback: {err}"));
                (false, false, SecretBundle::default())
            }
        },
    };
    let initial_vpn_json = initial_secrets.amnezia_configs_json.clone();
    let sync_sec = Arc::new(SyncSecurityContext::new(
        effective_secret_mode,
        secrets_unlocked,
        master_unlock_req,
        initial_secrets,
        settings.webdav.enabled,
    ));
    let workspace = Arc::new(WorkspaceContext::bootstrap(
        &storage.paths.modules_dir,
        &db,
        storage.read_only,
    ));
    let diag = Arc::new(DiagnosticsContext::default());
    let vpn = Arc::new(VpnContext::new(
        storage.paths.vpn_dir.clone(),
        settings.amnezia.local_socks_port,
        &initial_vpn_json,
    ));
    let playlists = Arc::new(PlaylistsContext::bootstrap(
        &db,
        &settings.playlists.default_playlist_id,
    ));
    let downloads = Arc::new(DownloadsContext::bootstrap(
        &db,
        storage.paths.aria2_dir.clone(),
        &settings.downloads,
    ));

    let controller = Arc::new(AppController {
        settings: Arc::new(Mutex::new(settings)),
        settings_write_locked,
        storage,
        db: db.clone(),
        logger: logger.clone(),
        runtime: runtime.handle().clone(),
        appearance,
        os_ctx: Arc::clone(&os_ctx),
        engine,
        details,
        search,
        history,
        sync_sec,
        workspace,
        diag,
        vpn,
        playlists,
        downloads,
    });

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
    }
    #[cfg(target_os = "android")]
    let _ = is_dark;

    // Start TorrServer Watchdog, MatriX release check, player discovery, Wake-from-Sleep, and Clipboard Monitor.
    start_background_services(&controller, ui.as_weak());
    poster_sync::start_background_poster_fetcher(&controller, ui.as_weak());
    start_backup_scheduler(&controller);
    refresh_crash_status_async(&controller, ui.as_weak());
    run_self_check_action(&controller, ui.as_weak());
    start_live_profiler_loop(&controller, ui.as_weak());
    start_downloads_maintenance_loop(&controller, ui.as_weak());
    lan_bridge_app::ensure_lan_bridge_listener(&controller, ui.as_weak());
    episode_sync::bootstrap_episode_sync(&controller, ui.as_weak());
    series_tracker_bridge::start_series_tracker_loop(&controller, ui.as_weak());
    lan_bridge_app::auto_resume_seeding_on_startup(&controller, ui.as_weak());
    tv_cast_app::scan_tv_devices_async(&controller, ui.as_weak(), false);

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

    // Guaranteed clean shutdown of AmneziaWG local proxy, On-Demand aria2c, Wake Lock, and Android FG Service.
    controller.vpn.shutdown();
    controller.downloads.shutdown_all();
    set_android_foreground_service(false, "App exit");

    // Respect `keep_alive_on_exit`: stop managed local TorrServer if false.
    controller.engine.manager.shutdown_on_exit();

    // Save final window geometry synchronously before shutting down runtime.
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
    drop(single_instance_guard);
    drop(runtime);
}
