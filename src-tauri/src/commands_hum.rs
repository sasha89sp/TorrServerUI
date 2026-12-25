//! Tauri IPC commands for the integrated Hum YouTube Music player.

use std::fs;
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::hum_lyrics::{fetch_hum_lyrics, HumLyricsPayload};
use crate::backend::hum_ytm::{
    hum_browse as ytm_browse, hum_get_radio as ytm_radio, hum_home_picks as ytm_home,
    hum_resolve_stream as ytm_resolve, hum_search as ytm_search, resolve_hum_clients,
    HumBrowseResult, HumProxyInfo, HumSearchResult, HumStreamResult, HumTrack,
};
use crate::backend::mpv_ipc::{
    hum_mpv_command as mpv_cmd_send, hum_mpv_play as mpv_audio_play,
    hum_mpv_status as mpv_audio_status, HumMpvStatus,
};
use crate::backend::BackendState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumLibraryPayload {
    pub liked: Vec<HumTrack>,
    pub history: Vec<HumTrack>,
}

fn sanitize_audio_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    let t = cleaned.trim();
    if t.is_empty() {
        "track".to_string()
    } else {
        t.chars().take(110).collect()
    }
}

#[tauri::command]
pub async fn hum_proxy_info(backend: State<'_, Arc<BackendState>>) -> Result<HumProxyInfo, String> {
    let (_, info) = resolve_hum_clients(&backend.userdata_dir, &backend.process_mgr, &backend.http);
    Ok(info)
}

#[tauri::command]
pub async fn hum_home_picks(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<HumSearchResult, String> {
    let t0 = Instant::now();
    let liked = backend.db.hum_get_liked_ids().unwrap_or_default();
    let res = ytm_home(&backend.userdata_dir, &backend.process_mgr, &backend.http, &liked).await;
    let dur = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(r) => emit_activity(&app, &backend.userdata_dir, "Hum", "ok", "Подборка Hum", &format!("Треков: {}, маршрут: {}", r.tracks.len(), r.proxy_used), "YTM", dur, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "Hum", "error", "Ошибка подборки Hum", err, "YTM", dur, None),
    };
    res
}

#[tauri::command]
pub async fn hum_search(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    query: String,
    filter: Option<String>,
) -> Result<HumSearchResult, String> {
    let t0 = Instant::now();
    let liked = backend.db.hum_get_liked_ids().unwrap_or_default();
    let flt = filter.unwrap_or_else(|| "songs".to_string());
    let res = ytm_search(
        &backend.userdata_dir,
        &backend.process_mgr,
        &backend.http,
        &query,
        &flt,
        &liked,
    )
    .await;
    let dur = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(r) => emit_activity(&app, &backend.userdata_dir, "Hum", "ok", "Поиск Hum", &format!("«{query}» ({flt}): {} треков", r.tracks.len()), "YTM", dur, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "Hum", "error", "Ошибка поиска Hum", &format!("«{query}»: {err}"), "YTM", dur, None),
    };
    res
}

#[tauri::command]
pub async fn hum_browse(
    backend: State<'_, Arc<BackendState>>,
    browse_id: String,
) -> Result<HumBrowseResult, String> {
    let liked = backend.db.hum_get_liked_ids().unwrap_or_default();
    ytm_browse(
        &backend.userdata_dir,
        &backend.process_mgr,
        &backend.http,
        &browse_id,
        &liked,
    )
    .await
}

#[tauri::command]
pub async fn hum_get_radio(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    video_id: String,
    playlist_id: Option<String>,
) -> Result<Vec<HumTrack>, String> {
    let t0 = Instant::now();
    let liked = backend.db.hum_get_liked_ids().unwrap_or_default();
    let res = ytm_radio(
        &backend.userdata_dir,
        &backend.process_mgr,
        &backend.http,
        &video_id,
        playlist_id.as_deref(),
        &liked,
    )
    .await;
    let dur = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(tracks) => emit_activity(&app, &backend.userdata_dir, "Hum", "ok", "Радио Hum", &format!("{video_id}: {} треков", tracks.len()), "YTM", dur, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "Hum", "error", "Ошибка радио Hum", &format!("{video_id}: {err}"), "YTM", dur, None),
    };
    res
}

#[tauri::command]
pub async fn hum_resolve_stream(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    video_id: String,
) -> Result<HumStreamResult, String> {
    let t0 = Instant::now();
    let res = ytm_resolve(
        &backend.userdata_dir,
        &backend.process_mgr,
        &backend.http,
        &video_id,
    )
    .await;
    let dur = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(s) => emit_activity(&app, &backend.userdata_dir, "Hum", "ok", "Play/резолв Hum", &format!("{video_id} → {} ({} kbps, {}, {})", s.mime_type, s.bitrate, s.client_used, s.proxy_used), "Stream", dur, Some(format!("hum-{video_id}"))),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "Hum", "error", "Ошибка резолва Hum", &format!("{video_id}: {err}"), "Stream", dur, Some(format!("hum-{video_id}"))),
    };
    res
}

#[tauri::command]
pub async fn hum_get_lyrics(
    backend: State<'_, Arc<BackendState>>,
    track_id: String,
    artist: String,
    title: String,
    album: Option<String>,
    duration_sec: Option<u64>,
    force_refresh: Option<bool>,
) -> Result<HumLyricsPayload, String> {
    fetch_hum_lyrics(
        &backend.userdata_dir,
        &backend.process_mgr,
        &backend.http,
        &track_id,
        &artist,
        &title,
        album.as_deref().unwrap_or(""),
        duration_sec.unwrap_or(0),
        force_refresh.unwrap_or(false),
    )
    .await
}

#[tauri::command]
pub fn hum_get_library(backend: State<'_, Arc<BackendState>>) -> Result<HumLibraryPayload, String> {
    let liked = backend.db.hum_get_liked(200)?;
    let history = backend.db.hum_get_history(80)?;
    Ok(HumLibraryPayload { liked, history })
}

#[tauri::command]
pub fn hum_toggle_like(
    backend: State<'_, Arc<BackendState>>,
    track: HumTrack,
) -> Result<bool, String> {
    backend.db.hum_toggle_like(&track)
}

#[tauri::command]
pub fn hum_record_play(
    backend: State<'_, Arc<BackendState>>,
    track: HumTrack,
) -> Result<(), String> {
    backend.db.hum_record_play(&track)
}

#[tauri::command]
pub fn hum_clear_history(backend: State<'_, Arc<BackendState>>) -> Result<(), String> {
    backend.db.hum_clear_history()
}

#[tauri::command]
pub async fn hum_save_offline(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    video_id: String,
    artist: String,
    title: String,
) -> Result<String, String> {
    let stream = ytm_resolve(
        &backend.userdata_dir,
        &backend.process_mgr,
        &backend.http,
        &video_id,
    )
    .await?;
    let ext = if stream.mime_type.contains("webm") {
        "webm"
    } else if stream.mime_type.contains("mpeg") {
        "mp3"
    } else {
        "m4a"
    };
    let dir = backend.userdata_dir.join("Downloads").join("Music");
    fs::create_dir_all(&dir).map_err(|e| format!("Не удалось создать Downloads/Music: {e}"))?;
    let fname = format!(
        "{} - {}.{}",
        sanitize_audio_filename(&artist),
        sanitize_audio_filename(&title),
        ext
    );
    let target = dir.join(fname);

    let (clients, _) = resolve_hum_clients(&backend.userdata_dir, &backend.process_mgr, &backend.http);
    let bytes = crate::backend::hum_audio_proxy::download_audio_bytes(&stream.url, &clients).await?;
    fs::write(&target, &bytes).map_err(|e| format!("Ошибка сохранения трека: {e}"))?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Hum",
        "ok",
        "Трек Hum сохранён офлайн",
        &format!("{artist} — {title}"),
        "Downloads/Music",
        140,
        None,
    );
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
pub fn hum_mpv_play(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    url: String,
    title: String,
    volume_pct: Option<f64>,
    replay_gain: Option<bool>,
) -> Result<u32, String> {
    let res = mpv_audio_play(
        &backend.userdata_dir,
        &url,
        &title,
        volume_pct.unwrap_or(85.0),
        replay_gain.unwrap_or(true),
    );
    match &res {
        Ok(pid) => emit_activity(&app, &backend.userdata_dir, "Hum", "ok", "Воспроизведение Hum (mpv)", &format!("{title} (PID {pid})"), "mpv", 0, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "Hum", "error", "Ошибка mpv Hum", &format!("{title}: {err}"), "mpv", 0, None),
    };
    res
}

#[tauri::command]
pub fn hum_mpv_command(args: Vec<Value>) -> Result<Value, String> {
    mpv_cmd_send(args)
}

#[tauri::command]
pub fn hum_mpv_status() -> HumMpvStatus {
    mpv_audio_status()
}
