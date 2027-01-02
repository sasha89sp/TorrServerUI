//! IPC commands for Kodi JSON-RPC remote control (`kodi://<ip>:<port>`).

use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::cast_client::CastStatusInfo;
use crate::backend::kodi_client::{
    kodi_control_media, kodi_get_status, kodi_load_media, kodi_seek_media, kodi_set_mute,
    kodi_set_volume,
};
use crate::backend::net_lan::{detect_lan_ip_fast, rewrite_loopback_to_lan};
use crate::backend::BackendState;

#[tauri::command]
pub async fn kodi_url(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    media_url: String,
    title: String,
) -> Result<String, String> {
    let t0 = std::time::Instant::now();
    let lan_ip = detect_lan_ip_fast();
    let effective_url = rewrite_loopback_to_lan(&media_url, &lan_ip);
    if !backend.lan_bridge.is_running() {
        let dl_cfg: torrserver_core::downloads::DownloadSettings =
            crate::backend::settings_modules::load_section(
                &backend.userdata_dir,
                "downloads_settings.json",
                "downloads",
            );
        let _ = backend
            .lan_bridge
            .start(
                backend.matrix_url.clone(),
                backend.userdata_dir.clone(),
                dl_cfg.dlna_server_enabled,
            )
            .await;
    }

    match kodi_load_media(&control_url, &effective_url).await {
        Ok(()) => {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Smart TV",
                "ok",
                "Отправлено в Kodi",
                &format!("{title} · {control_url}"),
                "Kodi JSON-RPC",
                t0.elapsed().as_millis() as u64,
                None,
            );
            crate::platform::macos_power::refresh_backend_keepalive(Some(&app), &backend);
            Ok(effective_url)
        }
        Err(err) => {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Smart TV",
                "error",
                "Ошибка отправки в Kodi",
                &format!("{title} · {err}"),
                "Kodi JSON-RPC",
                t0.elapsed().as_millis() as u64,
                None,
            );
            Err(err)
        }
    }
}

#[tauri::command]
pub async fn kodi_control(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    action: String,
) -> Result<(), String> {
    let t0 = std::time::Instant::now();
    let res = kodi_control_media(&control_url, &action).await;
    let ms = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(()) => emit_activity(&app, &backend.userdata_dir, "Smart TV", "ok", &format!("Kodi команда: {action}"), &control_url, "Kodi JSON-RPC", ms, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "Smart TV", "warn", &format!("Kodi ошибка: {action}"), err, "Kodi JSON-RPC", ms, None),
    };
    res
}

#[tauri::command]
pub async fn kodi_seek(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    target_secs: u64,
) -> Result<(), String> {
    let t0 = std::time::Instant::now();
    let res = kodi_seek_media(&control_url, target_secs).await;
    let ms = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(()) => emit_activity(&app, &backend.userdata_dir, "Smart TV", "ok", "Kodi Seek", &format!("→ {target_secs}s ({ms} мс)"), "Kodi JSON-RPC", ms, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "Smart TV", "warn", "Kodi Seek ошибка", &format!("{target_secs}s: {err}"), "Kodi JSON-RPC", ms, None),
    };
    res
}

#[tauri::command]
pub async fn kodi_get_status_cmd(control_url: String) -> Result<CastStatusInfo, String> {
    kodi_get_status(&control_url).await
}

#[tauri::command]
pub async fn kodi_set_volume_cmd(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    volume: u8,
) -> Result<(), String> {
    let res = kodi_set_volume(&control_url, volume).await;
    if let Err(err) = &res {
        emit_activity(&app, &backend.userdata_dir, "Smart TV", "warn", "Kodi SetVolume ошибка", err, "Kodi JSON-RPC", 0, None);
    }
    res
}

#[tauri::command]
pub async fn kodi_set_mute_cmd(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    muted: bool,
) -> Result<(), String> {
    let res = kodi_set_mute(&control_url, muted).await;
    if let Err(err) = &res {
        emit_activity(&app, &backend.userdata_dir, "Smart TV", "warn", "Kodi SetMute ошибка", err, "Kodi JSON-RPC", 0, None);
    }
    res
}
