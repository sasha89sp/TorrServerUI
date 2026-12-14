use chrono::{DateTime, Local};
use std::sync::Arc;
use torrserver_core::{
    BackupSchedule, DbConflictResolution, SecretBundle, SecretStoreMode, WebDavProvider,
};
use torrserver_infra::{
    load_secrets_master, save_secrets_dpapi, save_secrets_master, WebDavClient,
};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{
    MainWindow, MetadataSettingsState, MiniConsoleState, SearchState, SyncSecurityState,
};

use crate::ui_sync::push_logs_to_ui;
use crate::viewmodel::AppController;
use crate::vpn_bridge::sync_vpn_ui;
use crate::webdav_sync::{
    resolve_db_conflict_action, run_webdav_sync_action, update_webdav_ui,
};

pub fn apply_loaded_secrets_to_runtime(
    ctrl: &Arc<AppController>,
    ui: &MainWindow,
    bundle: &SecretBundle,
) {
    if let Ok(mut g) = ctrl.engine.basic_auth_pass.lock() {
        *g = bundle.engine_auth_pass.clone();
    }
    if let Ok(mut g) = ctrl.details.kinopoisk_api_key.lock() {
        *g = bundle.kinopoisk_api_key.clone();
    }
    if let Ok(mut g) = ctrl.details.tmdb_api_key.lock() {
        *g = bundle.tmdb_api_key.clone();
    }
    if let Ok(mut g) = ctrl.search.rutracker_cookie.lock() {
        *g = bundle.rutracker_cookie.clone();
    }
    if let Ok(mut g) = ctrl.search.jacred_api_key.lock() {
        *g = bundle.jacred_api_key.clone();
    }
    ui.set_engine_auth_pass(SharedString::from(bundle.engine_auth_pass.as_str()));
    let ms = ui.global::<MetadataSettingsState>();
    ms.set_kinopoisk_api_key(SharedString::from(bundle.kinopoisk_api_key.as_str()));
    ms.set_tmdb_api_key(SharedString::from(bundle.tmdb_api_key.as_str()));
    let ss = ui.global::<SearchState>();
    ss.set_has_rutracker_cookie(!bundle.rutracker_cookie.trim().is_empty());
    ss.set_jacred_api_key(SharedString::from(bundle.jacred_api_key.as_str()));
    ui.global::<SyncSecurityState>()
        .set_webdav_pass(SharedString::from(bundle.webdav_password.as_str()));
    ctrl.vpn.reload_from_secret_json(&bundle.amnezia_configs_json);
    sync_vpn_ui(ctrl, ui);
}

pub fn push_sync_security_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let settings = ctrl.settings.lock().map(|g| g.clone()).unwrap_or_default();
    let ss = ui.global::<SyncSecurityState>();
    let mode_idx = match ctrl.sync_sec.current_mode() {
        SecretStoreMode::Dpapi => 0,
        SecretStoreMode::MasterPassword => 1,
    };
    ss.set_secret_mode(mode_idx);
    ss.set_secret_unlocked(ctrl.sync_sec.is_unlocked());
    ss.set_master_unlock_required(ctrl.sync_sec.is_master_unlock_required());
    ss.set_secret_status_text(SharedString::from(ctrl.sync_sec.status_summary()));

    ss.set_webdav_enabled(settings.webdav.enabled);
    ss.set_webdav_provider(settings.webdav.provider.as_index());
    ss.set_webdav_custom_url(SharedString::from(settings.webdav.custom_url.as_str()));
    ss.set_webdav_folder(SharedString::from(settings.webdav.remote_folder.as_str()));
    ss.set_webdav_user(SharedString::from(settings.webdav.username.as_str()));
    ss.set_backup_schedule(settings.webdav.backup_schedule.as_index());
    ss.set_backup_include_secrets(settings.webdav.backup_include_secrets);
    ss.set_source_backup_unlocked(
        settings.webdav.source_backup_unlocked || settings.webdav.backup_include_github_source,
    );
    ss.set_backup_include_source(settings.webdav.backup_include_github_source);
    let last_backup_text = if settings.webdav.last_backup_at > 0 {
        DateTime::from_timestamp(settings.webdav.last_backup_at, 0)
            .map(|dt| dt.with_timezone(&Local).format("%d.%m.%Y %H:%M").to_string())
            .unwrap_or_else(|| "Выполнен".to_string())
    } else {
        "Ещё не создавался".to_string()
    };
    ss.set_backup_last_text(SharedString::from(last_backup_text));

    ui.set_webdav_status(SharedString::from(ctrl.sync_sec.webdav_status()));
}

/// Persists updated secrets into `UserData/secrets.enc` asynchronously if the store is unlocked.
pub fn persist_secret_mutation(ctrl: &Arc<AppController>, mutate: impl FnOnce(&mut SecretBundle)) {
    let snapshot = {
        let mut g = ctrl
            .sync_sec
            .secrets
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        mutate(&mut g);
        g.clone()
    };
    if !ctrl.sync_sec.is_unlocked() {
        return;
    }
    let mode = ctrl.sync_sec.current_mode();
    let master_pw = ctrl
        .sync_sec
        .master_password
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let path = ctrl.storage.paths.secrets_enc.clone();
    let ro = ctrl.storage.read_only;
    let logger = ctrl.logger.clone();

    ctrl.runtime.spawn_blocking(move || {
        let res = match mode {
            SecretStoreMode::Dpapi => save_secrets_dpapi(&path, &snapshot, ro),
            SecretStoreMode::MasterPassword => match master_pw.as_deref() {
                Some(pw) => save_secrets_master(&path, &snapshot, pw, ro),
                None => Err("Master password not unlocked in session".to_string()),
            },
        };
        if let Err(err) = res {
            if !ro {
                logger.warn(format!("SecretStore save warning: {err}"));
            }
        }
    });
}

pub fn wire_sync_security_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ss = ui.global::<SyncSecurityState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_set_secret_mode(move |mode_idx, master_pw| {
            let target = if mode_idx == 1 {
                SecretStoreMode::MasterPassword
            } else {
                SecretStoreMode::Dpapi
            };
            let pw = master_pw.to_string();
            let path = c.storage.paths.secrets_enc.clone();
            let ro = c.storage.read_only;
            let bundle = c.sync_sec.snapshot_secrets();
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();

            c.runtime.spawn_blocking(move || {
                let result = match target {
                    SecretStoreMode::Dpapi => save_secrets_dpapi(&path, &bundle, ro),
                    SecretStoreMode::MasterPassword => {
                        save_secrets_master(&path, &bundle, &pw, ro)
                    }
                };
                match result {
                    Ok(()) => {
                        if let Ok(mut g) = c_bg.sync_sec.mode.lock() {
                            *g = target;
                        }
                        if let Ok(mut g) = c_bg.sync_sec.unlocked.lock() {
                            *g = true;
                        }
                        if let Ok(mut g) = c_bg.sync_sec.master_unlock_required.lock() {
                            *g = false;
                        }
                        if let Ok(mut g) = c_bg.sync_sec.master_password.lock() {
                            *g = if target == SecretStoreMode::MasterPassword {
                                Some(pw)
                            } else {
                                None
                            };
                        }
                        c_bg.mutate_settings(|s| s.secret_store_mode = target);
                        c_bg.logger
                            .info(format!("SecretStore switched to {:?}", target));
                    }
                    Err(err) => {
                        c_bg.logger.warn(format!("SecretStore switch failed: {err}"));
                    }
                }
                let logs = c_bg.logger.recent_events();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        push_sync_security_to_ui(&c_bg, &win);
                        push_logs_to_ui(&win, &logs);
                    }
                });
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_unlock_secret_store(move |master_pw| {
            let pw = master_pw.to_string();
            let path = c.storage.paths.secrets_enc.clone();
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();

            c.runtime
                .spawn_blocking(move || match load_secrets_master(&path, &pw) {
                    Ok(bundle) => {
                        if let Ok(mut g) = c_bg.sync_sec.secrets.lock() {
                            *g = bundle.clone();
                        }
                        if let Ok(mut g) = c_bg.sync_sec.unlocked.lock() {
                            *g = true;
                        }
                        if let Ok(mut g) = c_bg.sync_sec.master_unlock_required.lock() {
                            *g = false;
                        }
                        if let Ok(mut g) = c_bg.sync_sec.master_password.lock() {
                            *g = Some(pw);
                        }
                        c_bg.logger
                            .info("SecretStore unlocked with Master Password");
                        let logs = c_bg.logger.recent_events();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(win) = w_bg.upgrade() {
                                apply_loaded_secrets_to_runtime(&c_bg, &win, &bundle);
                                push_sync_security_to_ui(&c_bg, &win);
                                push_logs_to_ui(&win, &logs);
                            }
                        });
                    }
                    Err(err) => {
                        c_bg.logger.warn(format!("SecretStore unlock failed: {err}"));
                        let logs = c_bg.logger.recent_events();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(win) = w_bg.upgrade() {
                                win.global::<SyncSecurityState>()
                                    .set_secret_status_text(SharedString::from(err));
                                push_logs_to_ui(&win, &logs);
                            }
                        });
                    }
                });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_lock_secret_store(move || {
            if let Ok(mut g) = c.sync_sec.master_password.lock() {
                *g = None;
            }
            if let Ok(mut g) = c.sync_sec.unlocked.lock() {
                *g = false;
            }
            if let Ok(mut g) = c.sync_sec.master_unlock_required.lock() {
                *g = true;
            }
            if let Ok(mut g) = c.sync_sec.secrets.lock() {
                *g = SecretBundle::default();
            }
            c.logger
                .info("SecretStore locked and in-memory secrets cleared");
            if let Some(win) = w.upgrade() {
                apply_loaded_secrets_to_runtime(&c, &win, &SecretBundle::default());
                push_sync_security_to_ui(&c, &win);
                c.refresh_logs_in_ui(&win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_set_webdav_provider(move |idx| {
            c.mutate_settings(|s| s.webdav.provider = WebDavProvider::from_index(idx));
            if let Some(win) = w.upgrade() {
                push_sync_security_to_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_toggle_webdav_enabled(move || {
            let next = c.mutate_settings(|s| s.webdav.enabled = !s.webdav.enabled);
            if let Ok(mut g) = c.sync_sec.webdav_status_label.lock() {
                *g = if next.webdav.enabled {
                    "WebDAV: Ready".to_string()
                } else {
                    "WebDAV: Off".to_string()
                };
            }
            if let Some(win) = w.upgrade() {
                push_sync_security_to_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_set_backup_schedule(move |idx| {
            c.mutate_settings(|s| s.webdav.backup_schedule = BackupSchedule::from_index(idx));
            if let Some(win) = w.upgrade() {
                push_sync_security_to_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_save_webdav_config(move |custom_url, folder, user, pass| {
            let pass_str = pass.to_string();
            c.mutate_settings(|s| {
                s.webdav.custom_url = custom_url.trim().to_string();
                s.webdav.remote_folder = folder.trim().to_string();
                s.webdav.username = user.trim().to_string();
            });
            persist_secret_mutation(&c, |b| b.webdav_password = pass_str);
            c.logger
                .info("Saved WebDAV endpoint settings (password encrypted in SecretStore)");
            if let Some(win) = w.upgrade() {
                push_sync_security_to_ui(&c, &win);
                win.global::<SyncSecurityState>()
                    .set_webdav_note(SharedString::from("WebDAV settings saved."));
                c.refresh_logs_in_ui(&win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_test_webdav(move || {
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn(async move {
                let cfg = c_bg
                    .settings
                    .lock()
                    .map(|s| s.webdav.clone())
                    .unwrap_or_default();
                let pw = c_bg.sync_sec.snapshot_secrets().webdav_password;
                let msg = match WebDavClient::from_settings(&cfg, &pw) {
                    Ok(client) => match client.test_connection().await {
                        Ok(ok) => ok,
                        Err(err) => err,
                    },
                    Err(err) => err,
                };
                c_bg.logger.info(format!("WebDAV test: {msg}"));
                update_webdav_ui(&c_bg, &w_bg, None, Some(msg), false);
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_sync_webdav_now(move || run_webdav_sync_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.global::<MiniConsoleState>()
            .on_sync_webdav_now(move || run_webdav_sync_action(&c, w.clone()));
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_resolve_db_conflict(move |choice| {
            let res = match choice {
                0 => Some(DbConflictResolution::KeepLocal),
                1 => Some(DbConflictResolution::UseCloud),
                2 => Some(DbConflictResolution::BackupAndUseCloud),
                _ => None,
            };
            resolve_db_conflict_action(&c, w.clone(), res);
        });
    }

    crate::local_backup_bridge::wire_local_backup_callbacks(ctrl, ui);
}
