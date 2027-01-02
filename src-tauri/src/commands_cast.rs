//! IPC commands for Google Cast (Chromecast) discovery/control and on-demand HLS TV streaming.

use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::cast_client::{
    cast_control_media, cast_load_media, cast_seek_media, CastStatusInfo,
};
use crate::backend::dlna_cast::{send_set_uri_and_play, stop_and_wait_ready};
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
    aspect_mode: Option<String>,
) -> Result<CastLoadResult, String> {
    let t0 = std::time::Instant::now();
    let lan_ip = detect_lan_ip_fast();
    let effective_url = rewrite_loopback_to_lan(&media_url, &lan_ip);
    let mode_pref = stream_mode.unwrap_or_else(|| "auto".to_string());
    let mode_low = mode_pref.trim().to_ascii_lowercase();
    let ss = start_secs.unwrap_or(0);
    let remux_allowed = crate::backend::lan_security::is_allowed_remux_url(&effective_url);
    let is_already_hls = effective_url.to_ascii_lowercase().contains(".m3u8");

    let probed = if remux_allowed && !is_already_hls && mode_low != "direct" {
        let dir = backend.userdata_dir.clone();
        let u_c = effective_url.clone();
        tokio::task::spawn_blocking(move || crate::backend::tv_remux::probe_tv_audio_tracks(&dir, &u_c))
            .await
            .ok()
    } else {
        None
    };

    let probed_audio_idx = audio_idx.unwrap_or(0);
    let probed_audio = probed
        .as_ref()
        .and_then(|p| p.tracks.iter().find(|t| t.index == probed_audio_idx).or_else(|| p.tracks.first()))
        .map(|t| t.codec.clone())
        .unwrap_or_default();
    let eff_audio_codec = audio_codec
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(probed_audio);
    let audio_base = eff_audio_codec
        .trim()
        .to_ascii_lowercase()
        .split(|c: char| c.is_whitespace() || c == '(' || c == '/')
        .next()
        .unwrap_or("")
        .to_string();
    let audio_needs_cast_aac = !audio_base.is_empty() && !matches!(audio_base.as_str(), "aac" | "mp3" | "opus");
    let probed_video = probed.as_ref().and_then(|p| p.video.as_ref());
    let video_needs_h264 = probed_video.map(|v| v.needs_legacy_transcode).unwrap_or(false);
    let is_hdr = probed_video.map(|v| v.is_hdr).unwrap_or(false);

    let use_hls = remux_allowed
        && !is_already_hls
        && (should_use_hls_for_cast(&effective_url, &mode_pref)
            || (mode_low == "auto" && (video_needs_h264 || audio_needs_cast_aac)));

    let (target_url, content_type, hls_sid, encoder, audio_plan, mode_label) = if use_hls {
        let lan_base = ensure_lan_bridge(&app, &backend).await?;
        let eff_force_h264 = force_h264.unwrap_or(false) || video_needs_h264;
        let tonemap_hdr = if eff_force_h264 && is_hdr {
            if let Some(bin) = crate::backend::tv_remux_video::resolve_ffmpeg_binary(&backend.userdata_dir) {
                tokio::task::spawn_blocking(move || crate::backend::tv_remux_video::supports_hdr_tonemap(&bin))
                    .await
                    .unwrap_or(false)
            } else {
                false
            }
        } else {
            false
        };
        let req_amode = audio_mode.unwrap_or_else(|| "auto".to_string());
        let eff_amode = if req_amode.trim().eq_ignore_ascii_case("auto") {
            if audio_base == "aac" { "auto".to_string() } else { "aac".to_string() }
        } else {
            req_amode
        };
        let params = HlsRemuxParams {
            media_url: effective_url.clone(),
            seek_secs: ss,
            audio_idx: probed_audio_idx,
            audio_codec: eff_audio_codec.clone(),
            aspect_mode: aspect_mode.unwrap_or_else(|| "fit".to_string()),
            force_h264_1080p: eff_force_h264,
            tonemap_hdr,
            audio_mode: eff_amode,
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
        let eff_mime = if is_already_hls {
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
