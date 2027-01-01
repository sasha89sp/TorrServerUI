//! Extra Tauri IPC commands completing parity with Slint:
//! Storage Manager, DB backup snapshots, P2P sidecar daemon client, WinINET proxy, and autostart.

use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::os_utils::{set_system_proxy_tracked, set_windows_autostart};
use crate::backend::p2p_client::{
    fetch_p2p_daemon_events, probe_p2p_daemon, send_p2p_daemon_command, send_p2p_daemon_message,
    P2pDaemonStatus,
};
use crate::backend::sidecars::{
    delete_snapshot, scan_user_modules as scan_modules_dir, ProfileSnapshotMeta, UserModuleInfo,
};
use crate::backend::storage_mgr::{
    clean_storage_category, create_db_backup_snapshot, scan_storage_categories, StorageCategoryItem,
};
use crate::backend::BackendState;

#[tauri::command]
pub fn storage_scan_categories(backend: State<'_, Arc<BackendState>>) -> Vec<StorageCategoryItem> {
    scan_storage_categories(&backend.userdata_dir)
}

#[tauri::command]
pub fn storage_clean_category(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    category_id: String,
) -> Result<Vec<StorageCategoryItem>, String> {
    let res = clean_storage_category(&backend.userdata_dir, &category_id)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Хранилище",
        "ok",
        "Очищена категория",
        &category_id,
        "UserData",
        20,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub fn storage_create_db_backup(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<String, String> {
    let path = create_db_backup_snapshot(&backend.userdata_dir, &backend.db)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Бэкап",
        "ok",
        "Создан снимок БД",
        &path,
        "SQLite",
        15,
        None,
    );
    Ok(path)
}

#[tauri::command]
pub async fn p2p_daemon_status(
    backend: State<'_, Arc<BackendState>>,
    port: Option<u16>,
) -> Result<P2pDaemonStatus, String> {
    Ok(probe_p2p_daemon(&backend.http, port.unwrap_or(17890)).await)
}

#[tauri::command]
pub async fn p2p_daemon_send_message(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    room_id: String,
    text: String,
    port: Option<u16>,
) -> Result<Value, String> {
    let res = send_p2p_daemon_message(&backend.http, port.unwrap_or(17890), &room_id, &text).await;
    if let Err(ref err) = res {
        emit_activity(&app, &backend.userdata_dir, "P2P", "warn", "Ошибка отправки в asrx-p2p", err, "asrx-p2p", 0, None);
    }
    res
}

#[tauri::command]
pub async fn p2p_daemon_command(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    command: Value,
    port: Option<u16>,
) -> Result<Value, String> {
    let cmd_name = command.get("cmd").and_then(Value::as_str).unwrap_or("command").to_string();
    let res = send_p2p_daemon_command(&backend.http, port.unwrap_or(17890), command).await;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "P2P",
        if res.is_ok() { "ok" } else { "warn" },
        &format!("Команда asrx-p2p: {cmd_name}"),
        res.as_ref().err().map(String::as_str).unwrap_or("отправлена"),
        "asrx-p2p",
        0,
        None,
    );
    res
}

#[tauri::command]
pub async fn p2p_daemon_events(
    backend: State<'_, Arc<BackendState>>,
    after: Option<u64>,
    port: Option<u16>,
) -> Result<Value, String> {
    fetch_p2p_daemon_events(&backend.http, port.unwrap_or(17890), after.unwrap_or(0)).await
}

#[tauri::command]
pub fn os_set_system_proxy(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    enable: bool,
    host_port: String,
) -> Result<(), String> {
    set_system_proxy_tracked(&backend.userdata_dir, enable, &host_port)?;
    let mut vpn_cfg = crate::backend::vpn_state::load_tauri_vpn_settings(&backend.userdata_dir);
    vpn_cfg.sys_proxy_enabled = enable;
    let _ = crate::backend::vpn_state::save_tauri_vpn_settings(&backend.userdata_dir, &vpn_cfg);
    let proxy_label = crate::backend::os_utils::system_proxy_label();
    emit_activity(
        &app,
        &backend.userdata_dir,
        "VPN",
        "ok",
        &format!("{proxy_label} {}", if enable { "включён" } else { "выключен" }),
        if enable { &host_port } else { "direct" },
        "OS Proxy",
        0,
        None,
    );
    crate::backend::vpn_failover::emit_vpn_state_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn os_set_autostart(mode: String) -> Result<(), String> {
    set_windows_autostart(&mode)
}

#[tauri::command]
pub fn scan_user_modules(backend: State<'_, Arc<BackendState>>) -> Vec<UserModuleInfo> {
    scan_modules_dir(&backend.userdata_dir)
}

#[tauri::command]
pub fn delete_profile_snapshot(
    backend: State<'_, Arc<BackendState>>,
    id: String,
) -> Result<Vec<ProfileSnapshotMeta>, String> {
    delete_snapshot(&backend.userdata_dir, &id)
}
