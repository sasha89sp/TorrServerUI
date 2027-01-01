//! Stage 3 system IPC commands: Sidecar Hub, player launcher, WebDAV probe, snapshots, ZIP export, and folders.

use std::process::Command;
use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::process_mgr::RunningSidecarInfo;
use crate::backend::sidecars::{
    export_profile_zip, inspect_all_sidecars, launch_external_player, list_snapshots,
    load_snapshot_payload, probe_webdav, save_snapshot, ProfileArchiveResult, ProfileSnapshotMeta,
    SidecarInfo, WebDavProbeResult,
};
use crate::backend::updater::{
    cancel_current_update, check_github_update, download_and_install_update, get_about_bundle,
    updates_folder_path, AboutBundlePayload, AppUpdateCheckResult,
};
use crate::backend::BackendState;

#[tauri::command]
pub fn inspect_sidecars(backend: State<'_, Arc<BackendState>>) -> Vec<SidecarInfo> {
    inspect_all_sidecars(&backend.userdata_dir)
}

#[tauri::command]
pub fn launch_player_stream(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    url: String,
    custom_path: Option<String>,
) -> Result<String, String> {
    let res = launch_external_player(&backend.userdata_dir, &url, custom_path.as_deref())?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Плеер",
        "ok",
        "Запуск потока",
        &res,
        "OS Launcher",
        12,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub async fn probe_webdav_endpoint(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    url: String,
    username: Option<String>,
    password: Option<String>,
) -> Result<WebDavProbeResult, String> {
    let res = probe_webdav(&backend.http, &url, username.as_deref(), password.as_deref()).await;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "WebDAV",
        if res.ok { "ok" } else { "warn" },
        "Проверка WebDAV",
        &res.message,
        &url,
        res.latency_ms,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub fn list_profile_snapshots(backend: State<'_, Arc<BackendState>>) -> Vec<ProfileSnapshotMeta> {
    list_snapshots(&backend.userdata_dir)
}

#[tauri::command]
pub fn save_profile_snapshot(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    label: String,
    design: Value,
    layout: Value,
) -> Result<Vec<ProfileSnapshotMeta>, String> {
    save_snapshot(&backend.userdata_dir, &label, design, layout)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Профиль",
        "ok",
        "Снимок профиля",
        &format!("Сохранён снимок «{label}»"),
        "UserData/Backups",
        6,
        None,
    );
    Ok(list_snapshots(&backend.userdata_dir))
}

#[tauri::command]
pub fn load_profile_snapshot(
    backend: State<'_, Arc<BackendState>>,
    id: String,
) -> Result<Value, String> {
    load_snapshot_payload(&backend.userdata_dir, &id)
}

#[tauri::command]
pub fn export_profile_archive_zip(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<ProfileArchiveResult, String> {
    let res = export_profile_zip(&backend.userdata_dir)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Бэкап",
        "ok",
        "Архив профиля .zip",
        &format!("Сохранено файлов: {} ({} байт) → {}", res.files_count, res.size_bytes, res.path),
        "ZIP",
        18,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub fn reveal_userdata_folder(backend: State<'_, Arc<BackendState>>) -> Result<String, String> {
    let path = &backend.userdata_dir;
    if cfg!(target_os = "android") {
        crate::platform::android_bridge::open_path_in_android(path)?;
        return Ok(path.to_string_lossy().to_string());
    }
    let res = if cfg!(target_os = "windows") {
        Command::new("explorer").arg(path).spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg(path).spawn()
    } else {
        Command::new("xdg-open").arg(path).spawn()
    };
    res.map_err(|e| format!("Не удалось открыть папку: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn start_sidecar_process(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    id: String,
) -> Result<RunningSidecarInfo, String> {
    let info = match backend.process_mgr.start(&backend.userdata_dir, &id) {
        Ok(i) => {
            if id == "matrix" {
                backend.matrix_skipped_at_boot.store(false, std::sync::atomic::Ordering::Release);
            }
            i
        }
        Err(err) => {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Sidecar",
                "error",
                "Ошибка запуска сайдкара",
                &format!("Не удалось запустить {id}: {err}"),
                "ProcessManager",
                0,
                None,
            );
            return Err(err);
        }
    };
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Sidecar",
        "ok",
        "Запуск сайдкара",
        &format!("Запущен {id} (PID {})", info.pid),
        "ProcessManager",
        15,
        None,
    );
    crate::backend::engine_restore::save_running_engines_snapshot(
        &backend.userdata_dir,
        &backend.process_mgr,
        backend.lan_bridge.is_running(),
        backend.libreget_bridge.status(&backend.userdata_dir).running,
    );
    Ok(info)
}

#[tauri::command]
pub fn stop_sidecar_process(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    id: String,
) -> Result<bool, String> {
    let stopped = backend.process_mgr.stop(&backend.userdata_dir, &id)?;
    let msg = if stopped {
        format!("Остановлен процесс {id}")
    } else {
        format!("Процесс {id} не был запущен")
    };
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Sidecar",
        if stopped { "ok" } else { "warn" },
        "Остановка сайдкара",
        &msg,
        "ProcessManager",
        10,
        None,
    );
    if stopped {
        crate::backend::engine_restore::save_running_engines_snapshot(
            &backend.userdata_dir,
            &backend.process_mgr,
            backend.lan_bridge.is_running(),
            backend.libreget_bridge.status(&backend.userdata_dir).running,
        );
    }
    Ok(stopped)
}

#[tauri::command]
pub async fn get_running_sidecars(backend: State<'_, Arc<BackendState>>) -> Result<Vec<RunningSidecarInfo>, String> {
    Ok(backend.process_mgr.list_running(&backend.userdata_dir))
}

#[tauri::command]
pub async fn check_app_update(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    repo: Option<String>,
    include_prereleases: Option<bool>,
) -> Result<AppUpdateCheckResult, String> {
    let res = check_github_update(
        &backend.http,
        Some(&backend.userdata_dir),
        repo.as_deref(),
        include_prereleases.unwrap_or(true),
    )
    .await;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Обновление",
        if res.error.is_some() { "warn" } else { "ok" },
        "Проверка релизов GitHub",
        &if let Some(err) = &res.error {
            format!("Ошибка проверки: {err}")
        } else if res.has_update {
            match res.current_build_number {
                Some(bn) => format!(
                    "Доступна версия {} (текущая {} #{bn})",
                    res.latest_version, res.current_version
                ),
                None => format!(
                    "Доступна версия {} (текущая {})",
                    res.latest_version, res.current_version
                ),
            }
        } else {
            match res.current_build_number {
                Some(bn) => format!("Актуальная версия {} (сборка #{bn})", res.current_version),
                None => format!("Актуальная версия {}", res.current_version),
            }
        },
        "GitHub Releases",
        120,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub async fn download_and_install_app_update(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    asset_url: String,
    asset_name: String,
    checksums_url: Option<String>,
) -> Result<String, String> {
    download_and_install_update(
        &app,
        &backend,
        &asset_url,
        &asset_name,
        checksums_url.as_deref(),
    )
    .await
}

#[tauri::command]
pub fn cancel_app_update(app: AppHandle, backend: State<'_, Arc<BackendState>>) -> Result<(), String> {
    cancel_current_update();
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Обновление",
        "warn",
        "Отмена обновления",
        "Запрос отмены скачивания обновления пользователем",
        "Updater",
        0,
        None,
    );
    Ok(())
}

#[tauri::command]
pub fn open_updates_folder(backend: State<'_, Arc<BackendState>>) -> Result<String, String> {
    let dir = updates_folder_path(&backend.userdata_dir);
    open_path_in_os(&dir)?;
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
pub fn get_about_bundle_cmd() -> AboutBundlePayload {
    get_about_bundle()
}

#[tauri::command]
pub fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err("Разрешены только http:// и https:// ссылки".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        let _ = app;
        return crate::backend::os_url::open_web_url_windows(trimmed);
    }
    #[cfg(not(target_os = "windows"))]
    {
        use tauri_plugin_opener::OpenerExt;
        app.opener()
            .open_url(trimmed, None::<&str>)
            .map_err(|e| format!("Не удалось открыть ссылку: {e}"))?;
        Ok(())
    }
}

fn open_path_in_os(path: &std::path::Path) -> Result<(), String> {
    if cfg!(target_os = "android") {
        return crate::platform::android_bridge::open_path_in_android(path);
    }
    let res = if cfg!(target_os = "windows") {
        Command::new("explorer").arg(path).spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg(path).spawn()
    } else {
        Command::new("xdg-open").arg(path).spawn()
    };
    res.map_err(|e| format!("Не удалось открыть путь: {e}"))?;
    Ok(())
}

#[tauri::command]
pub fn reveal_downloads_folder(
    backend: State<'_, Arc<BackendState>>,
    subpath: Option<String>,
) -> Result<String, String> {
    let base = crate::backend::process_mgr::resolve_downloads_dir(&backend.userdata_dir);
    let base_canon = std::fs::canonicalize(&base).unwrap_or_else(|_| base.clone());
    let ud_canon = std::fs::canonicalize(&backend.userdata_dir).unwrap_or_else(|_| backend.userdata_dir.clone());
    let target = if let Some(sp) = subpath.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        let candidate = std::path::PathBuf::from(&sp);
        let raw_path = if candidate.is_absolute() { candidate } else { base.join(&sp) };
        match std::fs::canonicalize(&raw_path) {
            Ok(canon) if canon.is_dir() && (canon.starts_with(&base_canon) || canon.starts_with(&ud_canon)) => canon,
            _ => base.clone(),
        }
    } else {
        base.clone()
    };
    open_path_in_os(&target)?;
    Ok(target.to_string_lossy().to_string())
}

