//! Stage 3 system IPC commands: Sidecar Hub, player launcher, WebDAV probe, snapshots, ZIP export, and folders.

use std::process::Command;
use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::sidecars::{
    export_profile_zip, inspect_all_sidecars, launch_external_player, list_snapshots,
    load_snapshot_payload, probe_webdav, save_snapshot, ProfileArchiveResult, ProfileSnapshotMeta,
    SidecarInfo, WebDavProbeResult,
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
