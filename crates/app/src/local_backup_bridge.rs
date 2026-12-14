use chrono::Utc;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use torrserver_core::{format_bytes, AppSettings, HistoryStore};
use torrserver_infra::{
    collect_backup_files, create_full_local_backup, download_github_source_into_backup,
    export_text_artifact, load_history, restore_full_local_backup, save_history_atomic,
    save_settings_atomic, WebDavClient,
};
use torrserver_platform::{
    detect_system_appearance, open_directory_in_file_manager, pick_directory, pick_json_file,
};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, SyncSecurityState};

use crate::downloads_worker::refresh_storage_usage_async;
use crate::history_bridge::push_history_to_ui;
use crate::playlists_bridge::sync_playlists_ui;
use crate::stage8_helpers::show_toast;
use crate::sync_security_bridge::push_sync_security_to_ui;
use crate::ui_sync::{apply_strings, apply_theme, lang_to_index, push_logs_to_ui, theme_to_index};
use crate::viewmodel::AppController;
use crate::workspace_bridge::reload_presets_and_push;

pub fn wire_local_backup_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ss = ui.global::<SyncSecurityState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_toggle_backup_include_secrets(move || {
            c.mutate_settings(|s| {
                s.webdav.backup_include_secrets = !s.webdav.backup_include_secrets;
            });
            if let Some(win) = w.upgrade() {
                push_sync_security_to_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_toggle_backup_include_source(move || {
            let next = c.mutate_settings(|s| {
                s.webdav.backup_include_github_source = !s.webdav.backup_include_github_source;
            });
            let state = if next.webdav.backup_include_github_source {
                "включён"
            } else {
                "выключен"
            };
            show_toast(
                &c.runtime,
                &w,
                format!("Бэкап исходного кода GitHub в локальную копию и облако {state}"),
            );
            if let Some(win) = w.upgrade() {
                push_sync_security_to_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_create_full_backup_now(move || {
            spawn_full_backup_task(&c, Some(w.clone()));
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_restore_full_backup(move || {
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let Some(dir) = pick_directory() else {
                    return;
                };
                let res = restore_full_local_backup(
                    &dir,
                    &c_bg.storage.paths,
                    &c_bg.db,
                    c_bg.storage.read_only,
                );
                match res {
                    Ok(restored_settings) => {
                        if let Some(loaded) = restored_settings {
                            if let Ok(mut g) = c_bg.settings.lock() {
                                *g = loaded;
                            }
                        }
                        c_bg.playlists.reload_from_db(&c_bg.db);
                        let new_hist = load_history(&c_bg.storage.paths.history_json);
                        if let Ok(mut g) = c_bg.history.store.lock() {
                            *g = new_hist;
                        }
                        c_bg.logger.info(format!(
                            "Restored full local backup from {}",
                            dir.display()
                        ));
                        show_toast(
                            &c_bg.runtime,
                            &w_bg,
                            "Бэкап восстановлен! Настройки, БД и плейлисты обновлены.",
                        );
                        reload_presets_and_push(&c_bg, w_bg.clone());
                        let note = format!("Восстановлено из: {}", dir.display());
                        let logs = c_bg.logger.recent_events();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(win) = w_bg.upgrade() {
                                let cfg = c_bg
                                    .settings
                                    .lock()
                                    .map(|g| g.clone())
                                    .unwrap_or_default();
                                let app = detect_system_appearance();
                                win.set_theme_mode(theme_to_index(cfg.theme));
                                win.set_use_system_accent(cfg.use_system_accent);
                                win.set_accent_color(SharedString::from(cfg.accent_color.as_str()));
                                win.set_language_index(lang_to_index(cfg.language));
                                apply_theme(&win, &cfg, &app, c_bg.os_ctx.hwnd());
                                apply_strings(&win, cfg.language);
                                crate::stage8_helpers::sync_mobile_ui_props(&c_bg, &win);
                                sync_playlists_ui(&c_bg, &win);
                                push_history_to_ui(&c_bg, &win);
                                push_sync_security_to_ui(&c_bg, &win);
                                win.set_storage_status_note(SharedString::from(note));
                                push_logs_to_ui(&win, &logs);
                            }
                        });
                    }
                    Err(err) => {
                        c_bg.logger.warn(format!("Restore backup failed: {err}"));
                        show_toast(&c_bg.runtime, &w_bg, err);
                    }
                }
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_open_backups_dir(move || {
            let dir = c.storage.paths.backups_dir.clone();
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                if let Err(err) = open_directory_in_file_manager(&dir) {
                    show_toast(&c_bg.runtime, &w_bg, err);
                }
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_export_settings_json(move || {
            export_portable_settings_action(&c, w.clone());
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_import_settings_json(move || {
            import_portable_settings_action(&c, w.clone());
        });
    }
}

fn export_portable_settings_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let settings = c.settings.lock().map(|s| s.clone()).unwrap_or_default();
        let history = c.history.store.lock().map(|h| h.clone()).unwrap_or_default();
        let bundle = serde_json::json!({
            "bundle_version": 1,
            "exported_at": Utc::now().timestamp(),
            "settings": settings,
            "history": history,
        });
        let Ok(json) = serde_json::to_string_pretty(&bundle) else {
            show_toast(&c.runtime, &weak, "Не удалось сериализовать настройки в JSON.");
            return;
        };
        match export_text_artifact(
            &c.storage.paths.exports_dir,
            "torrserverui_settings",
            "json",
            &json,
            c.storage.read_only,
        ) {
            Ok(path) => {
                let msg = format!("Настройки и Избранное экспортированы: {}", path.display());
                c.logger.info(msg.clone());
                show_toast(&c.runtime, &weak, "Экспорт настроек (.json) сохранён в Exports");
                let _ = open_directory_in_file_manager(&c.storage.paths.exports_dir);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = weak.upgrade() {
                        win.set_storage_status_note(SharedString::from(msg));
                    }
                });
            }
            Err(err) => {
                c.logger.warn(format!("Export settings JSON failed: {err}"));
                show_toast(&c.runtime, &weak, format!("Ошибка экспорта: {err}"));
            }
        }
    });
}

fn import_portable_settings_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let Some(path) = pick_json_file() else {
            return;
        };
        let raw = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(err) => {
                show_toast(&c.runtime, &weak, format!("Не удалось прочитать файл: {err}"));
                return;
            }
        };
        let parsed: Option<(AppSettings, Option<HistoryStore>)> =
            serde_json::from_str::<serde_json::Value>(&raw).ok().and_then(|val| {
                if let Some(s_val) = val.get("settings") {
                    let cfg = serde_json::from_value::<AppSettings>(s_val.clone()).ok()?;
                    let hist = val
                        .get("history")
                        .and_then(|h| serde_json::from_value::<HistoryStore>(h.clone()).ok());
                    Some((cfg, hist))
                } else {
                    serde_json::from_value::<AppSettings>(val).ok().map(|cfg| (cfg, None))
                }
            });
        let Some((imported_settings, imported_history)) = parsed else {
            show_toast(
                &c.runtime,
                &weak,
                "Файл не похож на экспорт настроек AsrX (.json).",
            );
            return;
        };

        if let Ok(mut g) = c.settings.lock() {
            *g = imported_settings.clone();
        }
        if !c.storage.read_only {
            let _ = save_settings_atomic(&c.storage.paths.settings_json, &imported_settings, c.storage.read_only);
        }
        if let Some(hist) = imported_history {
            if let Ok(mut g) = c.history.store.lock() {
                for entry in hist.entries {
                    if !g.entries.iter().any(|e| e.hash == entry.hash) {
                        g.entries.push(entry);
                    }
                }
                if !c.storage.read_only {
                    let _ = save_history_atomic(&c.storage.paths.history_json, &g, c.storage.read_only);
                }
            }
        }
        let msg = format!("Настройки импортированы из: {}", path.display());
        c.logger.info(msg.clone());
        show_toast(&c.runtime, &weak, "Настройки и Избранное успешно импортированы!");
        let c_ui = Arc::clone(&c);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                let app = detect_system_appearance();
                win.set_theme_mode(theme_to_index(imported_settings.theme));
                win.set_use_system_accent(imported_settings.use_system_accent);
                win.set_accent_color(SharedString::from(imported_settings.accent_color.as_str()));
                win.set_language_index(lang_to_index(imported_settings.language));
                apply_theme(&win, &imported_settings, &app, c_ui.os_ctx.hwnd());
                apply_strings(&win, imported_settings.language);
                crate::simple_mode_bridge::sync_simple_mode_ui(&c_ui, &win);
                crate::search_bridge::push_search_config_to_ui(&c_ui, &win);
                push_history_to_ui(&c_ui, &win);
                push_sync_security_to_ui(&c_ui, &win);
                win.set_storage_status_note(SharedString::from(msg));
            }
        });
    });
}

pub fn spawn_full_backup_task(ctrl: &Arc<AppController>, weak: Option<slint::Weak<MainWindow>>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        execute_full_backup_pipeline(&c, weak, false).await;
    });
}

pub async fn execute_full_backup_pipeline(
    ctrl: &Arc<AppController>,
    weak: Option<slint::Weak<MainWindow>>,
    scheduled: bool,
) {
    let (include_secrets, include_source, update_repo, webdav_enabled) = ctrl
        .settings
        .lock()
        .map(|s| {
            (
                s.webdav.backup_include_secrets,
                s.webdav.backup_include_github_source,
                s.update_repo.clone(),
                s.webdav.enabled && !s.webdav.username.trim().is_empty(),
            )
        })
        .unwrap_or((false, false, String::new(), false));

    let db = ctrl.db.clone();
    let paths = ctrl.storage.paths.clone();
    let backup_res =
        tokio::task::spawn_blocking(move || create_full_local_backup(&paths, &db, include_secrets))
            .await
            .map_err(|e| format!("Ошибка потока бэкапа: {e}"))
            .and_then(|r| r);

    match backup_res {
        Ok(mut info) => {
            let now = Utc::now().timestamp();
            ctrl.mutate_settings(|s| s.webdav.last_backup_at = now);

            let mut extra_notes = Vec::new();
            if include_source {
                if let Some(ref w) = weak {
                    show_toast(
                        &ctrl.runtime,
                        w,
                        "Загрузка исходного кода GitHub в бэкап...",
                    );
                }
                let vpn_proxy = crate::vpn_failover::resolve_active_vpn_socks5h(ctrl);
                match download_github_source_into_backup(
                    &info.dir_path,
                    &update_repo,
                    vpn_proxy.as_deref(),
                )
                .await
                {
                    Ok((_, sz)) => {
                        info.files_count += 1;
                        let sz_str = format_bytes(sz);
                        ctrl.logger.info(format!(
                            "GitHub source archive saved into backup ({sz_str})"
                        ));
                        extra_notes.push(format!("исходный код GitHub ({sz_str})"));
                    }
                    Err(err) => {
                        ctrl.logger
                            .warn(format!("GitHub source backup skipped/failed: {err}"));
                        extra_notes.push("исходники GitHub: не скачаны".to_string());
                    }
                }
            }

            if webdav_enabled {
                if let Some(uploaded) =
                    upload_backup_to_webdav_if_enabled(ctrl, info.dir_path.clone()).await
                {
                    extra_notes.push(format!("облако WebDAV: {uploaded} ф."));
                }
            }

            let suffix = if extra_notes.is_empty() {
                String::new()
            } else {
                format!(" [{}]", extra_notes.join(", "))
            };
            let prefix = if scheduled {
                "Автобэкап"
            } else {
                "Полный бэкап"
            };
            let msg = format!(
                "{prefix} сохранён ({} ф.){suffix}: {}",
                info.files_count,
                info.dir_path.display()
            );
            ctrl.logger.info(msg.clone());
            if let Some(ref w) = weak {
                show_toast(&ctrl.runtime, w, format!("{prefix} создан{suffix}"));
                refresh_storage_usage_async(ctrl, w.clone());
                let logs = ctrl.logger.recent_events();
                let c_ui = Arc::clone(ctrl);
                let w_ui = w.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_ui.upgrade() {
                        win.set_storage_status_note(SharedString::from(msg));
                        push_sync_security_to_ui(&c_ui, &win);
                        push_logs_to_ui(&win, &logs);
                    }
                });
            }
        }
        Err(err) => {
            ctrl.logger.warn(format!("Ошибка полного бэкапа: {err}"));
            if let Some(ref w) = weak {
                show_toast(&ctrl.runtime, w, format!("Ошибка бэкапа: {err}"));
                let logs = ctrl.logger.recent_events();
                let c_ui = Arc::clone(ctrl);
                let w_ui = w.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_ui.upgrade() {
                        win.set_storage_status_note(SharedString::from(err));
                        push_sync_security_to_ui(&c_ui, &win);
                        push_logs_to_ui(&win, &logs);
                    }
                });
            }
        }
    }
}

/// Uploads a completed `full_backup_*` directory to WebDAV cloud (`<folder>/backups/<name>/`)
/// whenever WebDAV is enabled and credentials are unlocked. Rotates remote copies (max 5).
pub async fn upload_backup_to_webdav_if_enabled(
    ctrl: &Arc<AppController>,
    backup_dir: PathBuf,
) -> Option<usize> {
    let webdav_cfg = ctrl
        .settings
        .lock()
        .map(|s| s.webdav.clone())
        .unwrap_or_default();
    if !webdav_cfg.enabled || webdav_cfg.username.trim().is_empty() {
        return None;
    }
    let pw = ctrl.sync_sec.snapshot_secrets().webdav_password;
    let Ok(client) = WebDavClient::from_settings(&webdav_cfg, &pw) else {
        return None;
    };
    let folder_name = backup_dir
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)?;
    let dir_clone = backup_dir.clone();
    let files = tokio::task::spawn_blocking(move || collect_backup_files(&dir_clone))
        .await
        .unwrap_or_default();
    if files.is_empty() {
        return None;
    }
    match client.upload_backup_folder(&folder_name, &files, 5).await {
        Ok(cnt) => {
            ctrl.logger.info(format!(
                "Full backup uploaded to WebDAV ({cnt} files): backups/{folder_name}"
            ));
            Some(cnt)
        }
        Err(err) => {
            ctrl.logger
                .warn(format!("WebDAV cloud backup upload skipped/failed: {err}"));
            None
        }
    }
}
