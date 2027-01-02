//! IPC commands for Wi-Fi ADB onboarding & BubbleUPnP permission fix on Android TV / Yandex TV.

use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::tv_adb::{
    execute_adb_action, inspect_adb_status, install_adb_platform_tools, TvAdbActionResult,
    TvAdbStatus,
};
use crate::backend::BackendState;

#[tauri::command]
pub async fn tv_adb_status(
    backend: State<'_, Arc<BackendState>>,
    ip: String,
) -> Result<TvAdbStatus, String> {
    let ud = backend.userdata_dir.clone();
    tokio::task::spawn_blocking(move || inspect_adb_status(&ud, &ip))
        .await
        .map_err(|e| format!("tv_adb_status join: {e}"))
}

#[tauri::command]
pub async fn tv_adb_install_tools(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<TvAdbActionResult, String> {
    let res = install_adb_platform_tools(&backend.http, &backend.userdata_dir).await;
    match &res {
        Ok(r) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "ok",
            "ADB (platform-tools) установлен",
            &r.message,
            "tv_adb",
            0,
            Some(r.detail.clone()),
        ),
        Err(err) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "warn",
            "Ошибка установки ADB",
            err,
            "tv_adb",
            0,
            None,
        ),
    };
    res
}

#[tauri::command]
pub async fn tv_adb_run_action(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    ip: String,
    action: String,
    payload: Option<String>,
) -> Result<TvAdbActionResult, String> {
    let ud = backend.userdata_dir.clone();
    let ip_c = ip.clone();
    let act_c = action.clone();
    let pay_c = payload.unwrap_or_default();
    let res = tokio::task::spawn_blocking(move || execute_adb_action(&ud, &ip_c, &act_c, &pay_c))
        .await
        .map_err(|e| format!("tv_adb_run_action join: {e}"))?;
    match &res {
        Ok(r) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "ok",
            &format!("ADB [{action}] → {ip}"),
            &r.message,
            "tv_adb",
            0,
            if r.detail.is_empty() { None } else { Some(r.detail.clone()) },
        ),
        Err(err) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "warn",
            &format!("ADB [{action}] ошибка ({ip})"),
            err,
            "tv_adb",
            0,
            None,
        ),
    };
    res
}
