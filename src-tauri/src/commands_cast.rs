//! IPC commands for Google Cast (Chromecast) discovery/control and on-demand HLS TV streaming.

use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::cast_client::{
    cast_control_media, cast_load_media, cast_seek_media, CastStatusInfo,
};
use crate::backend::cast_discovery::{discover_cast_devices, probe_cast_device_by_ip};
use crate::backend::dlna_cast::{send_set_uri_and_play, stop_and_wait_ready, DlnaTvDevice};
use crate::backend::lan_bridge_http::guess_mime_from_url;
use crate::backend::net_lan::{detect_lan_ip_fast, rewrite_loopback_to_lan};
use crate::backend::tv_remux_hls::{start_hls_session, stop_hls_session, HlsRemuxParams, HlsSessionInfo};
use crate::backend::BackendState;

async fn ensure_lan_bridge(app: &AppHandle, backend: &BackendState) -> Result<String, String> {
    if !backend.lan_bridge.is_running() {
        let dl_cfg: torrserver_core::downloads::DownloadSettings =
            crate::backend::settings_modules::load_section(
                &backend.userdata_dir,
                "downloads_settings.json",
                "downloads",
            );
        if let Err(err) = backend
            .lan_bridge
            .start(
                backend.matrix_url.clone(),
                backend.userdata_dir.clone(),
                dl_cfg.dlna_server_enabled,
            )
            .await
        {
            emit_activity(
                app,
                &backend.userdata_dir,
                "LAN-мост",
                "warn",
                "Не удалось запустить LAN-мост для ТВ",
                &err,
                "Cast/HLS",
                0,
                None,
            );
            return Err(err);
        }
    }
    Ok(backend.lan_bridge.status().base_url)
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CastLoadResult {
    pub mode: String,
    pub stream_url: String,
    pub content_type: String,
    pub hls_session_id: String,
    pub encoder: String,
    pub audio_plan: String,
    pub start_secs: u64,
    pub detail: String,
}

#[tauri::command]
pub async fn cast_discover_tvs(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    timeout_ms: Option<u64>,
) -> Result<Vec<DlnaTvDevice>, String> {
    let t0 = std::time::Instant::now();
    let eff_timeout = timeout_ms.unwrap_or(2400);
    let (devs, stats) = discover_cast_devices(eff_timeout).await;
    let ms = t0.elapsed().as_millis() as u64;
    let ifaces = crate::backend::net_lan::detect_physical_lan_ipv4s();
    let ifaces_str = if ifaces.is_empty() {
        "none".to_string()
    } else {
        ifaces.iter().map(|ip| ip.to_string()).collect::<Vec<_>>().join(", ")
    };
    let peers_str = if stats.peer_diag.is_empty() {
        String::new()
    } else {
        format!(" | peers=[{}]", stats.peer_diag.join(", "))
    };
    if devs.is_empty() {
        emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "info",
            "Cast-поиск: устройства не найдены",
            &format!(
                "timeout={eff_timeout}ms | LAN={ifaces_str} | sockets={} replies={}{peers_str}",
                stats.sockets, stats.replies
            ),
            "mDNS Cast",
            ms,
            None,
        );
    } else {
        let names = devs
            .iter()
            .take(5)
            .map(|d| format!("{} ({}:{})", d.name, d.host_ip, d.cast_port))
            .collect::<Vec<_>>()
            .join(", ");
        emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "ok",
            &format!("Cast-поиск: найдено {}", devs.len()),
            &format!("LAN={ifaces_str} | {names}{peers_str}"),
            "mDNS Cast",
            ms,
            None,
        );
    }
    Ok(devs)
}

#[tauri::command]
pub async fn cast_probe_ip(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    ip: String,
    port: Option<u16>,
) -> Result<DlnaTvDevice, String> {
    let t0 = std::time::Instant::now();
    let res = probe_cast_device_by_ip(&ip, port).await;
    let ms = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(dev) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "ok",
            "Chromecast добавлен по IP",
            &format!("{} ({}:{}) · {}", dev.name, dev.host_ip, dev.cast_port, dev.model),
            "Cast Probe",
            ms,
            None,
        ),
        Err(err) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "warn",
            "Chromecast по IP не найден",
            &format!("{ip}: {err}"),
            "Cast Probe",
            ms,
            None,
        ),
    };
    res
}

#[tauri::command]
pub async fn tv_probe_ip(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    ip: String,
    port: Option<u16>,
) -> Result<DlnaTvDevice, String> {
    let t0 = std::time::Instant::now();
    if let Ok(dev) = probe_cast_device_by_ip(&ip, port).await {
        let ms = t0.elapsed().as_millis() as u64;
        emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "ok",
            "ТВ добавлен по IP (Cast)",
            &format!("{} ({}:{}) · {}", dev.name, dev.host_ip, dev.cast_port, dev.model),
            "TV Probe",
            ms,
            None,
        );
        return Ok(dev);
    }
    let res = crate::backend::dlna_ssdp::probe_dlna_device_by_ip(
        crate::backend::dlna_cast::tv_http_client(),
        &ip,
    )
    .await;
    let ms = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(dev) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "ok",
            "ТВ добавлен по IP (DLNA)",
            &format!("{} ({}) · {}", dev.name, dev.host_ip, dev.model),
            "TV Probe",
            ms,
            None,
        ),
        Err(err) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "warn",
            "ТВ по IP не найден",
            &format!("{ip}: {err}"),
            "TV Probe",
            ms,
            None,
        ),
    };
    res
}

fn should_use_hls_for_cast(media_url: &str, stream_mode: &str) -> bool {
    match stream_mode.trim().to_ascii_lowercase().as_str() {
        "hls" => true,
        "mpegts" | "direct" => false,
        _ => {
            let low = media_url.to_ascii_lowercase();
            let path = low.split('?').next().unwrap_or(&low);
            if path.ends_with(".m3u8") || path.ends_with(".mp4") || path.ends_with(".m4v") || path.ends_with(".webm") {
                return false;
            }
            // Cast Default Media Receiver natively supports MP4/WebM/HLS; MKV/AVI/TS benefit from HLS remux.
            true
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn cast_url(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    media_url: String,
    title: String,
    poster_url: Option<String>,
    stream_mode: Option<String>,
    start_secs: Option<u64>,
    audio_idx: Option<usize>,
    audio_codec: Option<String>,
    audio_mode: Option<String>,
    encoder_mode: Option<String>,
    force_h264: Option<bool>,
) -> Result<CastLoadResult, String> {
    let t0 = std::time::Instant::now();
    let lan_ip = detect_lan_ip_fast();
    let effective_url = rewrite_loopback_to_lan(&media_url, &lan_ip);
    let mode_pref = stream_mode.unwrap_or_else(|| "auto".to_string());
    let ss = start_secs.unwrap_or(0);
    let remux_allowed = crate::backend::lan_security::is_allowed_remux_url(&effective_url);
    let use_hls = remux_allowed
        && !effective_url.to_ascii_lowercase().contains(".m3u8")
        && should_use_hls_for_cast(&effective_url, &mode_pref);

    let (target_url, content_type, hls_sid, encoder, audio_plan, mode_label) = if use_hls {
        let lan_base = ensure_lan_bridge(&app, &backend).await?;
        let params = HlsRemuxParams {
            media_url: effective_url.clone(),
            seek_secs: ss,
            audio_idx: audio_idx.unwrap_or(0),
            audio_codec: audio_codec.unwrap_or_default(),
            aspect_mode: "fit".to_string(),
            force_h264_1080p: force_h264.unwrap_or(false),
            tonemap_hdr: false,
            audio_mode: audio_mode.unwrap_or_else(|| "aac".to_string()),
            encoder_mode: encoder_mode.unwrap_or_else(|| "auto".to_string()),
            is_samsung: false,
            owner_key: control_url.clone(),
        };
        let info = start_hls_session(&backend.userdata_dir, &lan_base, params).await?;
        (
            info.playlist_url,
            "application/vnd.apple.mpegurl".to_string(),
            info.session_id,
            info.encoder,
            info.audio_plan,
            "hls".to_string(),
        )
    } else {
        let mime = guess_mime_from_url(&effective_url);
        let eff_mime = if effective_url.to_ascii_lowercase().contains(".m3u8") {
            "application/vnd.apple.mpegurl"
        } else {
            mime
        };
        (
            effective_url.clone(),
            eff_mime.to_string(),
            String::new(),
            "direct".to_string(),
            "direct".to_string(),
            "direct".to_string(),
        )
    };

    if let Err(err) = cast_load_media(
        &control_url,
        &target_url,
        &content_type,
        &title,
        poster_url.as_deref(),
        if use_hls { 0 } else { ss },
    )
    .await
    {
        if !hls_sid.is_empty() {
            stop_hls_session(&hls_sid);
        }
        emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "error",
            "Ошибка отправки на Chromecast",
            &format!("{title} · {mode_label} · {err}"),
            "Cast v2",
            t0.elapsed().as_millis() as u64,
            None,
        );
        return Err(err);
    }

    let ms = t0.elapsed().as_millis() as u64;
    let detail = format!("cast({mode_label}) · mime={content_type} · video={encoder} · audio={audio_plan} · ss={ss}s");
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Smart TV",
        "ok",
        "Отправлено на Chromecast",
        &format!("{title} · {detail}"),
        "Cast v2",
        ms,
        None,
    );
    crate::platform::macos_power::refresh_backend_keepalive(Some(&app), &backend);
    Ok(CastLoadResult {
        mode: mode_label,
        stream_url: target_url,
        content_type,
        hls_session_id: hls_sid,
        encoder,
        audio_plan,
        start_secs: ss,
        detail,
    })
}

#[tauri::command]
pub async fn cast_control(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    action: String,
) -> Result<(), String> {
    let t0 = std::time::Instant::now();
    let res = cast_control_media(&control_url, &action).await;
    let ms = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(()) => emit_activity(&app, &backend.userdata_dir, "Smart TV", "ok", &format!("Cast команда: {action}"), &control_url, "Cast v2", ms, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "Smart TV", "warn", &format!("Cast ошибка: {action}"), err, "Cast v2", ms, None),
    };
    res
}

#[tauri::command]
pub async fn cast_seek(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    target_secs: u64,
) -> Result<(), String> {
    let t0 = std::time::Instant::now();
    let res = cast_seek_media(&control_url, target_secs).await;
    let ms = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(()) => emit_activity(&app, &backend.userdata_dir, "Smart TV", "ok", "Cast Seek", &format!("→ {target_secs}s ({ms} мс)"), "Cast v2", ms, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "Smart TV", "warn", "Cast Seek ошибка", &format!("{target_secs}s: {err}"), "Cast v2", ms, None),
    };
    res
}

#[tauri::command]
pub async fn cast_get_status(control_url: String) -> Result<CastStatusInfo, String> {
    crate::backend::cast_client::cast_get_status(&control_url).await
}

#[tauri::command]
pub async fn cast_set_volume(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    volume: u8,
) -> Result<(), String> {
    let res = crate::backend::cast_client::cast_set_volume(&control_url, volume).await;
    if let Err(err) = &res {
        emit_activity(&app, &backend.userdata_dir, "Smart TV", "warn", "Cast SetVolume ошибка", err, "Cast v2", 0, None);
    }
    res
}

#[tauri::command]
pub async fn cast_set_mute(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    muted: bool,
) -> Result<(), String> {
    let res = crate::backend::cast_client::cast_set_mute(&control_url, muted).await;
    if let Err(err) = &res {
        emit_activity(&app, &backend.userdata_dir, "Smart TV", "warn", "Cast SetMute ошибка", err, "Cast v2", 0, None);
    }
    res
}

#[tauri::command]
pub async fn hls_start_remux(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    params: HlsRemuxParams,
) -> Result<HlsSessionInfo, String> {
    let lan_base = ensure_lan_bridge(&app, &backend).await?;
    let lan_ip = detect_lan_ip_fast();
    let mut p = params;
    p.media_url = rewrite_loopback_to_lan(&p.media_url, &lan_ip);
    start_hls_session(&backend.userdata_dir, &lan_base, p).await
}

#[tauri::command]
pub async fn hls_stop_remux(session_id: String) -> Result<(), String> {
    stop_hls_session(&session_id);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn dlna_cast_hls(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    media_url: String,
    title: String,
    poster_url: Option<String>,
    seek_secs: Option<u64>,
    audio_idx: Option<usize>,
    audio_codec: Option<String>,
    aspect_mode: Option<String>,
    force_h264: Option<bool>,
    audio_mode: Option<String>,
    encoder_mode: Option<String>,
    is_samsung: Option<bool>,
) -> Result<HlsSessionInfo, String> {
    let t0 = std::time::Instant::now();
    let lan_base = ensure_lan_bridge(&app, &backend).await?;
    let lan_ip = detect_lan_ip_fast();
    let effective_url = rewrite_loopback_to_lan(&media_url, &lan_ip);
    let params = HlsRemuxParams {
        media_url: effective_url,
        seek_secs: seek_secs.unwrap_or(0),
        audio_idx: audio_idx.unwrap_or(0),
        audio_codec: audio_codec.unwrap_or_default(),
        aspect_mode: aspect_mode.unwrap_or_else(|| "fit".to_string()),
        force_h264_1080p: force_h264.unwrap_or(false),
        tonemap_hdr: false,
        audio_mode: audio_mode.unwrap_or_else(|| "auto".to_string()),
        encoder_mode: encoder_mode.unwrap_or_else(|| "auto".to_string()),
        is_samsung: is_samsung.unwrap_or(false),
        owner_key: control_url.clone(),
    };
    let info = start_hls_session(&backend.userdata_dir, &lan_base, params).await?;
    stop_and_wait_ready(&control_url).await;
    if let Err(err) = send_set_uri_and_play(
        &control_url,
        &info.playlist_url,
        &title,
        "application/vnd.apple.mpegurl",
        poster_url.as_deref(),
        false,
        None,
    )
    .await
    {
        stop_hls_session(&info.session_id);
        emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "error",
            "Ошибка отправки HLS на DLNA ТВ",
            &format!("{title} · {err}"),
            "DLNA HLS",
            t0.elapsed().as_millis() as u64,
            None,
        );
        return Err(err);
    }
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Smart TV",
        "ok",
        "Отправлено на ТВ (HLS)",
        &format!(
            "{title} · sid={} · video={} · audio={} · ss={}s",
            info.session_id, info.encoder, info.audio_plan, info.start_secs
        ),
        "DLNA HLS",
        t0.elapsed().as_millis() as u64,
        None,
    );
    crate::platform::macos_power::refresh_backend_keepalive(Some(&app), &backend);
    Ok(info)
}
