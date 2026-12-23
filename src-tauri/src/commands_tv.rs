//! IPC commands for Smart LAN Bridge (`:8091`) and DLNA Smart TV discovery/cast.

use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::dlna_cast::{cast_url_to_tv, control_tv, discover_tvs, DlnaTvDevice};
use crate::backend::lan_bridge::LanBridgeStatus;
use crate::backend::BackendState;

#[tauri::command]
pub async fn lan_bridge_status(backend: State<'_, Arc<BackendState>>) -> Result<LanBridgeStatus, String> {
    Ok(backend.lan_bridge.status())
}

#[tauri::command]
pub async fn lan_bridge_start(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<LanBridgeStatus, String> {
    let mtx = backend.matrix_url.read().await.clone();
    let st = backend.lan_bridge.start(mtx, backend.userdata_dir.clone()).await?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "LAN-мост",
        "ok",
        "Smart LAN Bridge запущен",
        &st.base_url,
        "HTTP :8091",
        5,
        None,
    );
    Ok(st)
}

#[tauri::command]
pub async fn lan_bridge_stop(backend: State<'_, Arc<BackendState>>) -> Result<LanBridgeStatus, String> {
    backend.lan_bridge.stop().await;
    Ok(backend.lan_bridge.status())
}

#[tauri::command]
pub async fn dlna_discover_tvs(
    backend: State<'_, Arc<BackendState>>,
    timeout_ms: Option<u64>,
) -> Result<Vec<DlnaTvDevice>, String> {
    discover_tvs(&backend.http, timeout_ms.unwrap_or(2000)).await
}

#[tauri::command]
pub async fn dlna_cast_url(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    media_url: String,
    title: String,
) -> Result<(), String> {
    cast_url_to_tv(&backend.http, &control_url, &media_url, &title).await?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Smart TV",
        "ok",
        "Отправлено на ТВ",
        &title,
        "DLNA AVTransport",
        120,
        None,
    );
    Ok(())
}

#[tauri::command]
pub async fn dlna_control_tv(
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    action: String,
) -> Result<(), String> {
    control_tv(&backend.http, &control_url, &action).await
}
