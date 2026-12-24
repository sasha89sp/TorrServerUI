//! Tauri IPC commands for real Music charts, search, wave builder, and offline saving.

use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::music::{
    build_wave_tracks, fetch_music_charts, save_music_track_offline, search_music_tracks,
};
use crate::backend::BackendState;

#[tauri::command]
pub async fn music_fetch_charts(
    backend: State<'_, Arc<BackendState>>,
    limit: Option<usize>,
) -> Result<Vec<Value>, String> {
    fetch_music_charts(&backend.http, limit.unwrap_or(35)).await
}

#[tauri::command]
pub async fn music_search_tracks(
    backend: State<'_, Arc<BackendState>>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<Value>, String> {
    search_music_tracks(&backend.http, &query, limit.unwrap_or(30)).await
}

#[tauri::command]
pub async fn music_build_wave(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    genre: String,
    language: String,
    vibe: String,
    subgenre: Option<String>,
) -> Result<Vec<Value>, String> {
    let sg = subgenre.unwrap_or_default();
    let rows = build_wave_tracks(&backend.http, &genre, &language, &vibe, &sg).await?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Музыка",
        "ok",
        "Пересобрана «Моя волна»",
        &format!("Найдено {} треков ({genre} / {sg} / {language} / {vibe})", rows.len()),
        "Deezer / iTunes",
        180,
        None,
    );
    Ok(rows)
}

#[tauri::command]
pub async fn music_save_track_offline(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    stream_url: String,
    artist: String,
    title: String,
) -> Result<String, String> {
    let saved = save_music_track_offline(&backend.http, &backend.userdata_dir, &stream_url, &artist, &title).await?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Музыка",
        "ok",
        "Трек сохранён офлайн",
        &format!("{artist} — {title}"),
        "Downloads/Music",
        120,
        None,
    );
    Ok(saved)
}
