//! Remaining Tauri IPC commands for full parity:
//! aria2c JSON-RPC, ffmpeg Smart TV audio probe, WebDAV upload/download sync, and VPN/Tor proxy probe.

use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::aria2_client::{
    add_aria2_uri, control_aria2, list_aria2_active, probe_aria2, set_aria2_speed_limit,
};
use crate::backend::mpv_ipc::{launch_mpv_with_ipc, query_mpv_status, MpvPlaybackStatus};
use crate::backend::tv_remux::{probe_tv_audio_tracks, TvProbeResult};
use crate::backend::vpn_check::{check_proxy_external_ip, probe_tcp_port, ProxyProbeResult};
use crate::backend::webdav_sync::{webdav_download_profile, webdav_upload_profile, WebDavSyncReport};
use crate::backend::BackendState;

#[tauri::command]
pub async fn aria2_probe(
    backend: State<'_, Arc<BackendState>>,
    port: Option<u16>,
) -> Result<Option<String>, String> {
    Ok(probe_aria2(&backend.http, port.unwrap_or(16800)).await)
}

#[tauri::command]
pub async fn aria2_add_uri(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    uri: String,
    port: Option<u16>,
) -> Result<String, String> {
    let p = port.unwrap_or(16800);
    if probe_aria2(&backend.http, p).await.is_none() {
        let _ = backend.process_mgr.start(&backend.userdata_dir, "aria2c");
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    }
    let gid = add_aria2_uri(&backend.http, p, &uri).await?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "aria2c",
        "ok",
        "Добавлено в aria2c",
        &format!("GID {gid}"),
        "JSON-RPC",
        20,
        None,
    );
    Ok(gid)
}

#[tauri::command]
pub async fn aria2_list_active(
    backend: State<'_, Arc<BackendState>>,
    port: Option<u16>,
) -> Result<Vec<Value>, String> {
    list_aria2_active(&backend.http, port.unwrap_or(16800)).await
}

#[tauri::command]
pub async fn aria2_control(
    backend: State<'_, Arc<BackendState>>,
    gid: String,
    action: String,
    port: Option<u16>,
) -> Result<Value, String> {
    control_aria2(&backend.http, port.unwrap_or(16800), &gid, &action).await
}

#[tauri::command]
pub async fn aria2_set_speed_limit(
    backend: State<'_, Arc<BackendState>>,
    max_dl_mbps: u32,
    port: Option<u16>,
) -> Result<Value, String> {
    set_aria2_speed_limit(&backend.http, port.unwrap_or(16800), max_dl_mbps).await
}

#[tauri::command]
pub async fn tv_remux_probe_tracks(
    backend: State<'_, Arc<BackendState>>,
    media_url: String,
) -> Result<TvProbeResult, String> {
    let dir = backend.userdata_dir.clone();
    tokio::task::spawn_blocking(move || probe_tv_audio_tracks(&dir, &media_url))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn webdav_sync_upload(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    base_url: String,
    user: String,
    pass: String,
) -> Result<WebDavSyncReport, String> {
    let rep = webdav_upload_profile(&backend.http, &backend.userdata_dir, &base_url, &user, &pass).await?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "WebDAV",
        if rep.errors.is_empty() { "ok" } else { "warn" },
        "Выгрузка профиля WebDAV",
        &format!("Файлов: {}, {} байт", rep.files_synced, rep.bytes_transferred),
        "PUT",
        100,
        None,
    );
    Ok(rep)
}

#[tauri::command]
pub async fn webdav_sync_download(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    base_url: String,
    user: String,
    pass: String,
) -> Result<WebDavSyncReport, String> {
    let rep = webdav_download_profile(&backend.http, &backend.userdata_dir, &base_url, &user, &pass).await?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "WebDAV",
        if rep.errors.is_empty() { "ok" } else { "warn" },
        "Загрузка профиля WebDAV",
        &format!("Файлов: {}, {} байт", rep.files_synced, rep.bytes_transferred),
        "GET",
        100,
        None,
    );
    Ok(rep)
}

#[tauri::command]
pub fn vpn_probe_proxy_port(port: u16) -> bool {
    probe_tcp_port(port)
}

#[tauri::command]
pub async fn vpn_check_external_ip(socks_port: Option<u16>) -> Result<ProxyProbeResult, String> {
    Ok(check_proxy_external_ip(socks_port).await)
}

#[tauri::command]
pub fn mpv_launch_ipc(
    backend: State<'_, Arc<BackendState>>,
    media_url: String,
    title: String,
    start_secs: Option<u64>,
) -> Result<u32, String> {
    launch_mpv_with_ipc(&backend.userdata_dir, &media_url, &title, start_secs)
}

#[tauri::command]
pub fn mpv_get_status() -> MpvPlaybackStatus {
    query_mpv_status()
}
