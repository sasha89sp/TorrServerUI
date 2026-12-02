use chrono::Utc;
use std::sync::Arc;
use torrserver_infra::{create_full_local_backup, load_history, restore_full_local_backup};
use torrserver_platform::{
    detect_system_appearance, open_directory_in_file_manager, pick_directory,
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
        ss.on_create_full_backup_now(move || {
            let db = c.db.clone();
            let paths = c.storage.paths.clone();
            let include_secrets = c
                .settings
                .lock()
                .map(|s| s.webdav.backup_include_secrets)
                .unwrap_or(false);
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let (ok, note) = match create_full_local_backup(&paths, &db, include_secrets) {
                    Ok(info) => {
                        let now = Utc::now().timestamp();
                        c_bg.mutate_settings(|s| s.webdav.last_backup_at = now);
                        let msg = format!(
                            "Полный бэкап сохранён ({} ф.): {}",
                            info.files_count,
                            info.dir_path.display()
                        );
                        c_bg.logger.info(msg.clone());
                        (true, msg)
                    }
                    Err(err) => {
                        c_bg.logger.warn(format!("Ошибка полного бэкапа: {err}"));
                        (false, err)
                    }
                };
                if ok {
                    show_toast(&c_bg.runtime, &w_bg, "Полный локальный бэкап создан");
                    refresh_storage_usage_async(&c_bg, w_bg.clone());
                } else {
                    show_toast(&c_bg.runtime, &w_bg, format!("Ошибка бэкапа: {note}"));
                }
                let logs = c_bg.logger.recent_events();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        win.set_storage_status_note(SharedString::from(note));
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
}
