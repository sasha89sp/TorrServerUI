use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::runtime::{Builder as RuntimeBuilder, Runtime};
use torrserver_core::{AppSettings, ModuleRegistry, SecretBundle, SecretStoreMode};
use torrserver_infra::{
    bootstrap_storage, create_pre_upgrade_backup_if_needed, inspect_secrets_file_mode,
    install_panic_hook, is_version_downgrade, load_argus_profile_files, load_history,
    load_secrets_dpapi, load_settings, peek_recorded_app_version, save_settings_atomic,
    scan_external_modules, AppDatabase, AppLogger, DbError, SettingsStoreError,
};
use torrserver_platform::{
    acquire_single_instance_with_wait, android_log_error, android_log_info,
    detect_system_appearance, set_current_process_high_priority, wait_for_parent_exit,
    SingleInstanceGuard, SingleInstanceOutcome,
};

use crate::details_state::DetailsContext;
use crate::diagnostics_bridge::DiagnosticsContext;
use crate::downloads_bridge::DownloadsContext;
use crate::engine_state::EngineContext;
use crate::music_state::MusicContext;
use crate::os_bridge::WindowOsContext;
use crate::p2p_bridge::P2pContext;
use crate::playlists_bridge::PlaylistsContext;
use crate::search_state::{HistoryContext, SearchContext};
use crate::sync_security_state::SyncSecurityContext;
use crate::viewmodel::{AppController, APP_VERSION};
use crate::vpn_bridge::VpnContext;
use crate::workspace_bridge::WorkspaceContext;

pub struct BootstrappedApp {
    pub controller: Arc<AppController>,
    pub db: AppDatabase,
    pub logger: AppLogger,
    pub os_ctx: Arc<WindowOsContext>,
    pub single_instance_guard: SingleInstanceGuard,
    pub runtime: Runtime,
    #[cfg(not(target_os = "android"))]
    pub start_minimized: bool,
    #[cfg(not(target_os = "android"))]
    pub initial_language: torrserver_core::Language,
}

/// Runs non-UI startup initialization on an explicit 8 MB stack thread so Android/Windows stacks stay safe.
#[inline(never)]
pub fn bootstrap_app_on_large_stack(
    cli_data_dir: Option<PathBuf>,
    cli_start_minimized: bool,
    after_update: bool,
    wait_pid: Option<u32>,
) -> Result<Option<Box<BootstrappedApp>>, String> {
    let handle = std::thread::Builder::new()
        .name("tsui-bootstrap".to_string())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            bootstrap_app_inner(cli_data_dir, cli_start_minimized, after_update, wait_pid)
        })
        .map_err(|err| format!("Failed to spawn 8 MB bootstrap thread: {err}"))?;

    match handle.join() {
        Ok(res) => res,
        Err(panic_err) => {
            let msg = if let Some(s) = panic_err.downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = panic_err.downcast_ref::<String>() {
                s.clone()
            } else {
                "Bootstrap thread panicked".to_string()
            };
            Err(format!("Panic during app bootstrap: {msg}"))
        }
    }
}

#[inline(never)]
fn bootstrap_app_inner(
    cli_data_dir: Option<PathBuf>,
    cli_start_minimized: bool,
    after_update: bool,
    wait_pid: Option<u32>,
) -> Result<Option<Box<BootstrappedApp>>, String> {
    if after_update || wait_pid.is_some() {
        wait_for_parent_exit(wait_pid, 4500);
    }
    let mut storage = bootstrap_storage(cli_data_dir.as_deref());

    let single_instance_guard =
        match acquire_single_instance_with_wait(&storage.paths.root, after_update) {
            SingleInstanceOutcome::Primary(guard) => guard,
            SingleInstanceOutcome::SecondaryNotified => return Ok(None),
        };
    if after_update {
        torrserver_infra::cleanup_old_windows_exe();
    }
    torrserver_platform::init_windows_app_identity();

    install_panic_hook(
        storage.paths.crash_log.clone(),
        APP_VERSION,
        storage.read_only,
    );

    let logger = AppLogger::new(storage.paths.log_file.clone(), storage.read_only);
    torrserver_infra::attach_logger_to_activity_store();
    for note in torrserver_platform::init_process_guard(&storage.paths.pids_dir()) {
        logger.info(note);
    }
    logger.info(format!(
        "AsrX {APP_VERSION} starting (data_dir={}, read_only={}, minimized={})",
        storage.paths.root.display(),
        storage.read_only,
        cli_start_minimized
    ));
    android_log_info(&format!(
        "Storage ready (data_dir={}, read_only={})",
        storage.paths.root.display(),
        storage.read_only
    ));

    if storage.migrated_from_legacy {
        logger.info("Migrated legacy data/ and config.json into UserData/");
    }
    for warn in &storage.warnings {
        logger.warn(warn.clone());
    }

    let mut settings_write_locked = false;
    let mut settings = match load_settings(&storage.paths.settings_json) {
        Ok(loaded) => loaded,
        Err(SettingsStoreError::Version(err)) => {
            settings_write_locked = true;
            logger.error(format!(
                "Schema downgrade protection triggered: {err}. Locking settings writes and loading safe defaults."
            ));
            AppSettings::default()
        }
        Err(err) => {
            logger.warn(format!(
                "Failed to load settings.json ({err}); using defaults"
            ));
            AppSettings::default()
        }
    };

    // One-time v1.5.1 migration: switch default download engine to Hybrid (`librqbit` first, auto-fallback aria2c/MatriX)
    // and ensure global seeding master switch defaults to OFF; explicit aria2/matrix user choices are preserved.
    let mut migrated_dl_default = false;
    if !settings.extra.contains_key("hybrid_rqbit_default_v151") {
        let was_first_v150 = !settings.extra.contains_key("rqbit_default_migrated_v150");
        if was_first_v150 || settings.downloads.backend == torrserver_core::DownloadBackendKind::Rqbit {
            settings.downloads.backend = torrserver_core::DownloadBackendKind::Hybrid;
        }
        if was_first_v150 {
            settings.downloads.seeding_enabled = false;
            settings.extra.insert(
                "rqbit_default_migrated_v150".to_string(),
                serde_json::Value::Bool(true),
            );
        }
        settings.extra.insert(
            "hybrid_rqbit_default_v151".to_string(),
            serde_json::Value::Bool(true),
        );
        migrated_dl_default = true;
        logger.info("Applied one-time v1.5.1 migration: default download backend -> Hybrid (librqbit first)");
    }

    // One-time v1.5.2 migration: shut down managed local TorrServer cleanly on exit by default
    // so it always stays grouped under AsrX in Task Manager instead of running as an orphan.
    if !settings.extra.contains_key("torrserver_managed_child_v152") {
        settings.engine.keep_alive_on_exit = false;
        settings.extra.insert(
            "torrserver_managed_child_v152".to_string(),
            serde_json::Value::Bool(true),
        );
        migrated_dl_default = true;
        logger.info("Applied one-time v1.5.2 migration: keep_alive_on_exit -> false (managed under AsrX)");
    }

    if !storage.read_only
        && !settings_write_locked
        && (!storage.paths.settings_json.exists() || migrated_dl_default)
    {
        if let Err(err) = save_settings_atomic(&storage.paths.settings_json, &settings, false) {
            logger.warn(format!("Initial settings.json write failed: {err}"));
        }
    }

    if let Err(err) = set_current_process_high_priority(settings.high_priority_mode) {
        logger.warn(format!("Process priority init warning: {err}"));
    }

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
            return Err(msg);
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
        storage.paths.tor_dir.clone(),
        settings.amnezia.local_socks_port,
        settings.amnezia.tor.effective_port(),
        runtime.handle().clone(),
        &initial_vpn_json,
    ));
    vpn.manager.load_persisted_traffic(&settings.amnezia.traffic);
    let playlists = Arc::new(PlaylistsContext::bootstrap(
        &db,
        &settings.playlists.default_playlist_id,
    ));
    let downloads = Arc::new(DownloadsContext::bootstrap(
        &db,
        storage.paths.aria2_dir.clone(),
        &settings.downloads,
    ));
    let music = Arc::new(MusicContext::bootstrap(
        &db,
        &storage.paths.torrserver_dir,
        settings.music.volume,
    ));
    let p2p = Arc::new(P2pContext::new(storage.paths.p2p_dir.clone()));
    let power = Arc::new(crate::power_bridge::PowerContext::default());
    let argus_profile = load_argus_profile_files(
        &storage.paths.design_json,
        &storage.paths.layout_json,
        &storage.paths.app_data_db,
    );
    for w in &argus_profile.warnings {
        logger.warn(w.clone());
    }
    let design = Arc::new(crate::design_bridge::DesignContext::from_profile(argus_profile));
    let shell = Arc::new(crate::unified_shell_bridge::UnifiedShellContext::bootstrap(
        &storage.paths.root,
        &logger,
    ));
    let zones = Arc::new(crate::zones_bridge::ZonesContext::bootstrap(&storage.paths.root, &logger));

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
        music,
        p2p,
        power,
        design,
        shell,
        zones,
    });

    android_log_info("AppController bootstrap finished");
    Ok(Some(Box::new(BootstrappedApp {
        controller,
        db,
        logger,
        os_ctx,
        single_instance_guard,
        runtime,
        #[cfg(not(target_os = "android"))]
        start_minimized,
        #[cfg(not(target_os = "android"))]
        initial_language,
    })))
}
