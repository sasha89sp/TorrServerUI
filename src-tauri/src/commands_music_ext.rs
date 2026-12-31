//! IPC commands for local music taste feedback (likes/dislikes/skips/completes)
//! and isolated SQLite music playlists (`music_custom_playlists`).

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::db_music_taste::MusicTasteSummary;
use crate::backend::db_playlists::MusicPlaylistRecord;
use crate::backend::BackendState;

#[tauri::command]
pub fn music_record_feedback(
    backend: State<'_, Arc<BackendState>>,
    track_key: String,
    artist: String,
    title: String,
    source: Option<String>,
    action: String,
) -> Result<(), String> {
    backend.db.record_music_feedback(
        &track_key,
        &artist,
        &title,
        source.as_deref().unwrap_or(""),
        &action,
    )
}

#[tauri::command]
pub fn music_get_taste_summary(backend: State<'_, Arc<BackendState>>) -> MusicTasteSummary {
    backend.db.get_music_taste_summary()
}

#[tauri::command]
pub fn create_music_playlist(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    name: String,
) -> Result<MusicPlaylistRecord, String> {
    let rec = backend.db.create_music_playlist(&name)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Музыка",
        "ok",
        "Создан плейлист музыки",
        &format!("«{}» (только SQLite, отдельно от фильмов)", rec.name),
        "SQLite/Music",
        0,
        None,
    );
    Ok(rec)
}

#[tauri::command]
pub fn rename_music_playlist(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    playlist_id: String,
    name: String,
) -> Result<(), String> {
    backend.db.rename_music_playlist(&playlist_id, &name)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Музыка",
        "ok",
        "Переименован плейлист музыки",
        &format!("{playlist_id} → «{}»", name.trim()),
        "SQLite/Music",
        0,
        None,
    );
    Ok(())
}

#[tauri::command]
pub fn delete_music_playlist(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    playlist_id: String,
) -> Result<(), String> {
    backend.db.delete_music_playlist(&playlist_id)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Музыка",
        "ok",
        "Удалён плейлист музыки",
        &format!("ID: {playlist_id}"),
        "SQLite/Music",
        0,
        None,
    );
    Ok(())
}

#[tauri::command]
pub fn list_music_playlist_tracks(
    backend: State<'_, Arc<BackendState>>,
    playlist_id: String,
) -> Result<Vec<Value>, String> {
    backend.db.list_music_playlist_tracks(&playlist_id)
}

#[tauri::command]
pub fn list_music_playlist_links(
    backend: State<'_, Arc<BackendState>>,
) -> HashMap<String, Vec<String>> {
    backend.db.list_music_playlist_links()
}

#[tauri::command]
pub fn toggle_music_playlist_track(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    playlist_id: String,
    track_id: String,
    track_json: String,
    assigned: bool,
) -> Result<(), String> {
    backend
        .db
        .toggle_music_playlist_track(&playlist_id, &track_id, &track_json, assigned)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Музыка",
        "ok",
        if assigned { "Трек добавлен в плейлист музыки" } else { "Трек убран из плейлиста музыки" },
        &format!("playlist={playlist_id} · track={track_id}"),
        "SQLite/Music",
        0,
        None,
    );
    Ok(())
}

#[tauri::command]
pub fn transfer_music_playlist_track(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    from_playlist_id: Option<String>,
    to_playlist_id: String,
    track_id: String,
    track_json: String,
    remove_source: bool,
    preserve_date: bool,
) -> Result<i64, String> {
    let (added_at, preserved) = backend.db.transfer_music_playlist_track(
        from_playlist_id.as_deref(),
        &to_playlist_id,
        &track_id,
        &track_json,
        remove_source,
        preserve_date,
    )?;
    let from_lbl = from_playlist_id.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("-");
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Музыка",
        "ok",
        if remove_source { "Перенос трека между плейлистами" } else { "Копирование трека в плейлист" },
        &format!("track={track_id} · {from_lbl} → {to_playlist_id} · date={added_at} · preserved={preserved}"),
        "SQLite/Music",
        0,
        None,
    );
    Ok(added_at)
}
