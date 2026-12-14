use std::fs;
use std::sync::Arc;
use torrserver_core::{DEFAULT_UPDATE_REPO, OPEN_SOURCE_CREDITS};
use torrserver_infra::{
    apply_downloaded_update_and_relaunch, create_full_local_backup,
    download_and_verify_release_asset, fetch_github_release_details_with_channel,
    UpdateApplyOutcome,
};
use torrserver_platform::{
    open_directory_in_file_manager, set_android_foreground_service, ApkInstallPrompt,
};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{DiagnosticsState, MainWindow, OpenSourceCreditRow};

use crate::app_updater_bridge::{cached_release_details, effective_include_prereleases};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::{app_running_prerelease, effective_app_version, AppController};

pub fn push_open_source_credits_to_ui(ui: &MainWindow) {
    let is_en = ui.get_language_index() == 1;
    let rows: Vec<OpenSourceCreditRow> = OPEN_SOURCE_CREDITS
        .iter()
        .map(|c| OpenSourceCreditRow {
            name: SharedString::from(c.name),
            author: SharedString::from(c.author),
            role: SharedString::from(if is_en { c.role_en } else { c.role_ru }),
            license: SharedString::from(c.license),
            url: SharedString::from(c.url),
        })
        .collect();
    ui.global::<DiagnosticsState>()
        .set_credits(ModelRc::new(VecModel::from(rows)));
}

pub fn clear_staged_update(ctrl: &AppController, ui: Option<&MainWindow>) {
    if let Ok(mut guard) = ctrl.diag.pending_update_path.lock() {
        *guard = None;
    }
    if let Ok(mut guard) = ctrl.diag.pending_update_version.lock() {
        guard.clear();
    }
    if let Some(win) = ui {
        let ds = win.global::<DiagnosticsState>();
        ds.set_update_ready_to_apply(false);
        ds.set_update_downloaded_path(SharedString::from(""));
    }
}

/// Step 1 of two-step safe update: download into `UserData/Updates/` and strictly verify SHA-256.
/// Never replaces the running executable automatically (prevents Windows Defender false positives).
pub fn download_app_update_step1(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    if let Some(win) = weak.upgrade() {
        let s = win.global::<DiagnosticsState>();
        if s.get_update_installing() {
            return;
        }
        s.set_update_installing(true);
        s.set_update_ready_to_apply(false);
        s.set_update_progress(0.02);
        s.set_update_progress_text(SharedString::from("Подготовка загрузки обновления..."));
    }

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let repo = c
            .settings
            .lock()
            .map(|s| s.update_repo.trim().to_string())
            .unwrap_or_else(|_| DEFAULT_UPDATE_REPO.to_string());
        let include_pre = c
            .settings
            .lock()
            .map(|s| effective_include_prereleases(&s))
            .unwrap_or_else(|_| app_running_prerelease());
        let cur_ver = effective_app_version();
        let details = match cached_release_details() {
            Some(d) => d,
            None => match fetch_github_release_details_with_channel(&repo, &cur_ver, include_pre)
                .await
            {
                Ok(d) => d,
                Err(err) => {
                    finish_update_ui(&weak, false, false, "", &err);
                    return;
                }
            },
        };

        let staging = c.storage.paths.root.join("Updates");
        let w_prog = weak.clone();
        let downloaded = match download_and_verify_release_asset(&details, &staging, move |pct, text| {
            let w_inner = w_prog.clone();
            let msg = text.to_string();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w_inner.upgrade() {
                    let s = win.global::<DiagnosticsState>();
                    s.set_update_progress(pct);
                    s.set_update_progress_text(SharedString::from(msg));
                }
            });
        })
        .await
        {
            Ok(p) => p,
            Err(err) => {
                c.logger.warn(format!("Update download/SHA-256 error: {err}"));
                finish_update_ui(&weak, false, false, "", &err);
                show_toast(&c.runtime, &weak, format!("Ошибка загрузки обновления: {err}"));
                return;
            }
        };

        let path_display = downloaded.display().to_string();
        let ver_label = details.info.latest_version.clone();
        if let Ok(mut guard) = c.diag.pending_update_path.lock() {
            *guard = Some(downloaded);
        }
        if let Ok(mut guard) = c.diag.pending_update_version.lock() {
            *guard = ver_label.clone();
        }
        let status = format!(
            "Обновление {} скачано и проверено (SHA-256 OK). Нажмите «Применить обновление».",
            ver_label
        );
        c.logger
            .info(format!("Update {ver_label} staged and verified at {path_display}"));
        finish_update_ui(&weak, true, true, &path_display, &status);
        show_toast(
            &c.runtime,
            &weak,
            format!("Обновление {} готово — нажмите «Применить обновление»", ver_label),
        );
    });
}

/// Step 2 of two-step safe update: runs ONLY upon explicit user click on «Применить обновление».
/// Creates backup, stops all engines (AmneziaWG, Tor, librqbit, aria2c, TorrServer), swaps binary, relaunches.
pub fn apply_app_update_step2(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let staged_path = ctrl
        .diag
        .pending_update_path
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let Some(path) = staged_path else {
        finish_update_ui(
            &weak,
            false,
            false,
            "",
            "Скачанный файл обновления не найден. Сначала нажмите «Скачать обновление».",
        );
        return;
    };
    if !path.is_file() {
        clear_staged_update(ctrl, weak.upgrade().as_ref());
        finish_update_ui(
            &weak,
            false,
            false,
            "",
            "Файл обновления был удалён из папки Updates. Скачайте обновление повторно.",
        );
        return;
    }

    if let Some(win) = weak.upgrade() {
        let s = win.global::<DiagnosticsState>();
        if s.get_update_installing() {
            return;
        }
        s.set_update_installing(true);
        s.set_update_progress(0.35);
        s.set_update_progress_text(SharedString::from(
            "Резервное копирование и остановка служб...",
        ));
    }

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let paths = c.storage.paths.clone();
        let db = c.db.clone();
        let include_sec = c
            .settings
            .lock()
            .map(|s| s.webdav.backup_include_secrets)
            .unwrap_or(false);
        let backup_res =
            tokio::task::spawn_blocking(move || create_full_local_backup(&paths, &db, include_sec))
                .await;
        if let Ok(Err(err)) = backup_res {
            c.logger.warn(format!("Pre-update backup warning: {err}"));
        }

        // Stop embedded librqbit cleanly inside the Tokio runtime before blocking swap.
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            c.downloads.rqbit.shutdown_now().await;
        }

        let w_step = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_step.upgrade() {
                let s = win.global::<DiagnosticsState>();
                s.set_update_progress(0.75);
                s.set_update_progress_text(SharedString::from("Применение обновления..."));
            }
        });

        let c_apply = Arc::clone(&c);
        let path_for_apply = path.clone();
        let outcome = tokio::task::spawn_blocking(move || {
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            {
                crate::music_wave::drop_active_radio_torrent_sync(&c_apply);
                c_apply.music.shutdown();
                c_apply.vpn.shutdown();
                c_apply.downloads.shutdown_all();
                c_apply.engine.manager.shutdown_on_exit();
                if let Ok(snap) = c_apply.settings.lock().map(|s| s.clone()) {
                    let ro = c_apply.storage.read_only || c_apply.settings_write_locked;
                    let _ = torrserver_infra::save_settings_atomic(
                        &c_apply.storage.paths.settings_json,
                        &snap,
                        ro,
                    );
                }
                let _ = c_apply.db.checkpoint_truncate();
            }
            c_apply.p2p.shutdown();
            apply_downloaded_update_and_relaunch(&path_for_apply)
        })
        .await
        .unwrap_or_else(|e| Err(format!("Updater join error: {e}")));

        match outcome {
            Ok(UpdateApplyOutcome::RelaunchingExit) => {
                let _ = slint::invoke_from_event_loop(|| {
                    let _ = slint::quit_event_loop();
                });
            }
            Ok(UpdateApplyOutcome::AndroidPromptApk(apk_path)) => {
                set_android_foreground_service(false, "App update");
                let path_str = apk_path.display().to_string();
                match torrserver_platform::install_apk_from_path(&path_str) {
                    Ok(ApkInstallPrompt::Launched) => finish_update_ui(
                        &weak,
                        true,
                        true,
                        &path_str,
                        "Открыт системный установщик Android для обновления AsrX.",
                    ),
                    Ok(ApkInstallPrompt::PermissionSettingsOpened) => {
                        let msg = "Разрешите установку для AsrX в открывшихся настройках и нажмите «Применить обновление» ещё раз.";
                        finish_update_ui(&weak, false, true, &path_str, msg);
                        show_toast(&c.runtime, &weak, msg);
                    }
                    Err(err) => finish_update_ui(&weak, false, true, &path_str, &err),
                }
            }
            Ok(UpdateApplyOutcome::NeedsManualInstall { path: _, reason }) => {
                let display = path.display().to_string();
                finish_update_ui(&weak, true, true, &display, &reason);
                show_toast(&c.runtime, &weak, reason);
            }
            Err(err) => {
                let display = path.display().to_string();
                finish_update_ui(&weak, false, true, &display, &err);
                show_toast(&c.runtime, &weak, format!("Ошибка применения обновления: {err}"));
            }
        }
    });
}

pub fn open_updates_folder_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let dir = ctrl.storage.paths.root.join("Updates");
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let _ = fs::create_dir_all(&dir);
        if let Err(err) = open_directory_in_file_manager(&dir) {
            show_toast(
                &c.runtime,
                &weak,
                format!("Не удалось открыть папку обновлений: {err}"),
            );
        }
    });
}

fn finish_update_ui(
    weak: &slint::Weak<MainWindow>,
    ok: bool,
    ready_to_apply: bool,
    downloaded_path: &str,
    status: &str,
) {
    let w = weak.clone();
    let msg = status.to_string();
    let path_str = downloaded_path.to_string();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            let s = win.global::<DiagnosticsState>();
            s.set_update_installing(false);
            s.set_update_ready_to_apply(ready_to_apply);
            s.set_update_downloaded_path(SharedString::from(path_str));
            s.set_update_progress(if ok { 1.0 } else { 0.0 });
            s.set_update_progress_text(SharedString::from(""));
            s.set_update_status(SharedString::from(msg));
        }
    });
}
