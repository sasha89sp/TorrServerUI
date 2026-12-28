//! Remaining Tauri IPC commands for full parity:
//! aria2c JSON-RPC, ffmpeg Smart TV audio probe, WebDAV upload/download sync, and VPN/Tor proxy probe.

use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, State};

use crate::backend::activity::{emit_activity, emit_activity_detailed, read_log_source_lines};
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
    let mut autostarted = false;
    if probe_aria2(&backend.http, p).await.is_none() {
        autostarted = true;
        if let Err(e) = backend.process_mgr.start(&backend.userdata_dir, "aria2c") {
            let msg = format!("Не удалось запустить aria2c: {e}");
            emit_activity(&app, &backend.userdata_dir, "aria2c", "error", "Ошибка автозапуска aria2c", &msg, "ProcessMgr", 0, None);
            return Err(msg);
        }
        let mut ready = false;
        for _ in 0..24 {
            if probe_aria2(&backend.http, p).await.is_some() {
                ready = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        if !ready {
            let msg = format!("aria2c запущен, но RPC 127.0.0.1:{p} не ответил за 6 с");
            emit_activity(&app, &backend.userdata_dir, "aria2c", "error", "Таймаут запуска aria2c", &msg, "JSON-RPC", 6000, None);
            return Err(msg);
        }
    }
    match add_aria2_uri(&backend.http, p, &uri).await {
        Ok(gid) => {
            let suffix = if autostarted { " (автозапуск aria2c)" } else { "" };
            emit_activity(&app, &backend.userdata_dir, "aria2c", "ok", "Добавлено в aria2c", &format!("GID {gid}{suffix}"), "JSON-RPC", 20, None);
            Ok(gid)
        }
        Err(err) => {
            emit_activity(&app, &backend.userdata_dir, "aria2c", "error", "Ошибка добавления в aria2c", &err, "JSON-RPC", 0, None);
            Err(err)
        }
    }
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
    let rep = webdav_upload_profile(&backend.http, &backend.userdata_dir, &backend.db, &base_url, &user, &pass).await?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "WebDAV",
        if rep.errors.is_empty() { "ok" } else { "warn" },
        "Выгрузка профиля WebDAV",
        &format!(
            "Файлов: {}, байт: {}, ревизия: rev. {}",
            rep.files_synced, rep.bytes_transferred, rep.current_revision
        ),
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
    let rep = webdav_download_profile(&backend.http, &backend.userdata_dir, &backend.db, &base_url, &user, &pass).await?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "WebDAV",
        if rep.errors.is_empty() { "ok" } else { "warn" },
        "Загрузка профиля WebDAV",
        &format!(
            "Файлов: {}, плейлистов: {}, связей: {}, заметок: {} · rev. {}",
            rep.files_synced, rep.playlists_merged, rep.links_merged, rep.notes_merged, rep.current_revision
        ),
        "GET",
        100,
        None,
    );
    Ok(rep)
}

#[tauri::command]
pub async fn webdav_check_revision(
    backend: State<'_, Arc<BackendState>>,
    base_url: String,
    user: String,
    pass: String,
) -> Result<crate::backend::webdav_sync::WebDavRevisionCheck, String> {
    let manifest_path = backend.userdata_dir.join("sync_manifest.json");
    crate::backend::webdav_sync::webdav_check_remote_revision(
        &backend.http,
        &base_url,
        &user,
        &pass,
        &manifest_path,
    )
    .await
}

#[tauri::command]
pub fn webdav_get_status(
    backend: State<'_, Arc<BackendState>>,
) -> crate::backend::webdav_worker::WebDavLiveStatus {
    crate::backend::webdav_worker::get_webdav_live_status(&backend.userdata_dir)
}

#[tauri::command]
pub fn webdav_save_prefs(
    backend: State<'_, Arc<BackendState>>,
    config: crate::backend::webdav_worker::WebDavWorkerConfig,
) -> Result<(), String> {
    crate::backend::webdav_worker::save_webdav_config(&backend.userdata_dir, &config)
}

#[tauri::command]
pub fn vpn_probe_proxy_port(port: u16) -> bool {
    probe_tcp_port(port)
}

#[tauri::command]
pub async fn vpn_check_external_ip(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    socks_port: Option<u16>,
    label: Option<String>,
) -> Result<ProxyProbeResult, String> {
    let t0 = std::time::Instant::now();
    let res = check_proxy_external_ip(socks_port, label.as_deref()).await;
    let mod_name = if label.as_deref().unwrap_or("").to_ascii_lowercase().contains("tor") || socks_port == Some(10809) {
        "Tor"
    } else {
        "VPN"
    };
    let status = if res.reachable { "ok" } else { "error" };
    let msg = if res.reachable {
        format!("IP: {} · {} мс ({})", res.external_ip, res.latency_ms, res.host_port)
    } else {
        res.error
            .clone()
            .unwrap_or_else(|| format!("Прокси {} недоступен", res.host_port))
    };
    let details = if !res.reachable {
        let mut sections = Vec::new();
        if mod_name == "Tor" {
            let tail = read_log_source_lines(&backend.userdata_dir, "tor", 12);
            if !tail.is_empty() {
                sections.push(format!("tor.log: {}", tail.join(" / ")));
            }
        } else {
            let chk = read_log_source_lines(&backend.userdata_dir, "vpn_check", 6);
            if !chk.is_empty() {
                sections.push(format!("check: {}", chk.join(" / ")));
            }
            let tail = read_log_source_lines(&backend.userdata_dir, "vpn", 18);
            if !tail.is_empty() {
                let compact: Vec<String> = tail
                    .iter()
                    .rev()
                    .filter(|l| l.contains("ERROR") || l.contains("WARN") || l.contains("FATAL") || l.contains("started"))
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                let shown = if compact.is_empty() {
                    tail.into_iter().rev().take(5).collect::<Vec<_>>().into_iter().rev().collect()
                } else {
                    compact
                };
                sections.push(format!("amnezia-box.log: {}", shown.join(" / ")));
            }
        }
        if sections.is_empty() { None } else { Some(sections.join(" | ")) }
    } else {
        None
    };
    emit_activity_detailed(
        &app,
        &backend.userdata_dir,
        mod_name,
        status,
        &format!("Проверка внешнего IP ({})", label.as_deref().unwrap_or("proxy")),
        &msg,
        "ipify/probe",
        t0.elapsed().as_millis() as u64,
        None,
        details,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub fn mpv_launch_ipc(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    media_url: String,
    title: String,
    start_secs: Option<u64>,
) -> Result<u32, String> {
    let res = launch_mpv_with_ipc(&backend.userdata_dir, &media_url, &title, start_secs);
    match &res {
        Ok(pid) => emit_activity(&app, &backend.userdata_dir, "Плеер", "ok", "Запуск mpv IPC", &format!("{title} (PID {pid})"), "mpv", 0, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "Плеер", "error", "Ошибка запуска mpv IPC", &format!("{title}: {err}"), "mpv", 0, None),
    };
    res
}

#[tauri::command]
pub fn mpv_get_status() -> MpvPlaybackStatus {
    query_mpv_status()
}
