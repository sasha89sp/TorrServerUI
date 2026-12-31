//! Tauri IPC commands for Slint-compatible SQLite playlists, import/export, and built-in rqbit.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::backend::activity::emit_activity;
use crate::backend::db::AppDb;
use crate::backend::db_playlists::{
    PlaylistExportResult, PlaylistImportReport, PlaylistRecord, PlaylistsStatePayload,
};
use crate::backend::rqbit_client::{
    add_rqbit_torrent, control_rqbit_torrent, list_rqbit_torrents, probe_rqbit,
};
use crate::backend::BackendState;

#[tauri::command]
pub fn list_playlists_state(
    backend: State<'_, Arc<BackendState>>,
) -> Result<PlaylistsStatePayload, String> {
    backend.db.list_playlists_state()
}

#[tauri::command]
pub fn create_playlist(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    name: String,
) -> Result<PlaylistRecord, String> {
    let rec = backend.db.create_playlist(&name)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Плейлисты",
        "ok",
        "Создан плейлист",
        &format!("«{}»", rec.name),
        "SQLite",
        4,
        None,
    );
    Ok(rec)
}

#[tauri::command]
pub fn rename_playlist(
    backend: State<'_, Arc<BackendState>>,
    id: String,
    name: String,
) -> Result<(), String> {
    backend.db.rename_playlist(&id, &name)
}

#[tauri::command]
pub fn delete_playlist(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    id: String,
) -> Result<(), String> {
    backend.db.delete_playlist(&id)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Плейлисты",
        "ok",
        "Удалён плейлист",
        &format!("ID: {id}"),
        "SQLite",
        4,
        None,
    );
    Ok(())
}

#[tauri::command]
pub fn reorder_playlists(
    backend: State<'_, Arc<BackendState>>,
    ids: Vec<String>,
) -> Result<(), String> {
    backend.db.reorder_playlists(&ids)
}

#[tauri::command]
pub fn set_playlist_sort_mode(
    backend: State<'_, Arc<BackendState>>,
    id: String,
    sort_mode: String,
) -> Result<(), String> {
    backend.db.set_playlist_sort_mode(&id, &sort_mode)
}

#[tauri::command]
pub fn toggle_torrent_playlist(
    backend: State<'_, Arc<BackendState>>,
    playlist_id: String,
    torrent_hash: String,
    assigned: bool,
) -> Result<(), String> {
    backend
        .db
        .toggle_torrent_playlist(&playlist_id, &torrent_hash, assigned)
}

#[tauri::command]
pub fn transfer_torrent_playlist(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    from_playlist_id: Option<String>,
    to_playlist_id: String,
    torrent_hash: String,
    remove_source: bool,
    preserve_date: bool,
) -> Result<i64, String> {
    let (added_at, preserved) = backend.db.transfer_torrent_playlist(
        from_playlist_id.as_deref(),
        &to_playlist_id,
        &torrent_hash,
        remove_source,
        preserve_date,
    )?;
    let from_lbl = from_playlist_id.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("-");
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Плейлисты",
        "ok",
        if remove_source { "Перенос между плейлистами" } else { "Копирование в плейлист" },
        &format!(
            "hash={} · {} → {} · date={} · preserved={}",
            &torrent_hash.chars().take(10).collect::<String>(),
            from_lbl,
            to_playlist_id,
            added_at,
            preserved
        ),
        "SQLite",
        0,
        None,
    );
    Ok(added_at)
}

#[tauri::command]
pub fn reorder_playlist_torrents(
    backend: State<'_, Arc<BackendState>>,
    playlist_id: String,
    hashes: Vec<String>,
) -> Result<(), String> {
    backend.db.reorder_playlist_torrents(&playlist_id, &hashes)
}

#[tauri::command]
pub async fn import_playlists_from_slint_db(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    db_path: Option<String>,
) -> Result<Option<PlaylistImportReport>, String> {
    let chosen: Option<PathBuf> = match db_path.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        Some(p) => Some(PathBuf::from(p)),
        None => {
            let handle = app.clone();
            tokio::task::spawn_blocking(move || {
                handle
                    .dialog()
                    .file()
                    .set_title("Выберите старую базу app_data.db (Slint)")
                    .add_filter("SQLite DB", &["db", "sqlite", "sqlite3"])
                    .blocking_pick_file()
                    .and_then(|fp| fp.into_path().ok())
            })
            .await
            .map_err(|e| format!("Dialog error: {e}"))?
        }
    };
    let Some(path) = chosen else {
        return Ok(None);
    };
    let active_db = backend.userdata_dir.join("app_data.db");
    if let (Ok(src_c), Ok(dst_c)) = (std::fs::canonicalize(&path), std::fs::canonicalize(&active_db)) {
        if src_c == dst_c {
            return Err("Нельзя импортировать текущую открытую базу app_data.db саму в себя — выберите резервную или старую копию.".to_string());
        }
    }
    let report = backend.db.import_from_slint_db(&path)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Импорт",
        "ok",
        "Импорт плейлистов из Slint",
        &format!(
            "Плейлистов: {}, связей: {}, муз. плейлистов: {}, треков: {}",
            report.playlists_imported,
            report.links_imported,
            report.music_playlists_imported,
            report.music_tracks_imported
        ),
        "SQLite",
        18,
        None,
    );
    Ok(Some(report))
}

#[tauri::command]
pub fn export_playlists_json(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<PlaylistExportResult, String> {
    let res = backend.db.export_playlists_json(&backend.userdata_dir)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Экспорт",
        "ok",
        "Экспорт плейлистов JSON",
        &format!("Сохранено: {} ({} шт., {} связей)", res.path, res.playlists_count, res.items_count),
        "JSON",
        8,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub async fn import_playlists_json(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    json_path: Option<String>,
) -> Result<Option<PlaylistImportReport>, String> {
    let chosen: Option<PathBuf> = match json_path.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        Some(p) => Some(PathBuf::from(p)),
        None => {
            let handle = app.clone();
            tokio::task::spawn_blocking(move || {
                handle
                    .dialog()
                    .file()
                    .set_title("Импорт плейлистов JSON")
                    .add_filter("JSON", &["json"])
                    .blocking_pick_file()
                    .and_then(|fp| fp.into_path().ok())
            })
            .await
            .map_err(|e| format!("Dialog error: {e}"))?
        }
    };
    let Some(path) = chosen else {
        return Ok(None);
    };
    let report = backend.db.import_playlists_json(&path)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Импорт",
        "ok",
        "Импорт плейлистов JSON",
        &format!("Плейлистов: {}, связей: {}", report.playlists_imported, report.links_imported),
        "JSON",
        10,
        None,
    );
    Ok(Some(report))
}

#[tauri::command]
pub async fn export_playlists_m3u(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    playlist_name: String,
    items: Vec<(String, String)>,
) -> Result<PlaylistExportResult, String> {
    let matrix_url = backend.matrix_url.read().await.clone();
    let res = AppDb::export_m3u_file(&backend.userdata_dir, &matrix_url, &playlist_name, &items)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Экспорт",
        "ok",
        "Экспорт M3U",
        &format!("Сохранено: {} ({} шт.)", res.path, res.items_count),
        "M3U",
        6,
        None,
    );
    Ok(res)
}

// --- Built-in rqbit REST commands (`127.0.0.1:3030`) ---

#[tauri::command]
pub async fn rqbit_probe(backend: State<'_, Arc<BackendState>>) -> Result<bool, String> {
    Ok(probe_rqbit(&backend.http).await)
}

#[tauri::command]
pub async fn rqbit_list_torrents(
    backend: State<'_, Arc<BackendState>>,
) -> Result<Vec<Value>, String> {
    if !probe_rqbit(&backend.http).await {
        return Ok(Vec::new());
    }
    list_rqbit_torrents(&backend.http).await
}

#[tauri::command]
pub async fn rqbit_add_torrent(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    link: String,
) -> Result<Value, String> {
    let t0 = std::time::Instant::now();
    let mut autostarted = false;
    if !probe_rqbit(&backend.http).await {
        autostarted = true;
        backend.process_mgr.start(&backend.userdata_dir, "rqbit")?;
        let mut ready = false;
        for _ in 0..35 {
            if probe_rqbit(&backend.http).await {
                ready = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        if !ready {
            return Err("rqbit.exe запущен, но API 127.0.0.1:3030 не ответил за 7 с".to_string());
        }
    }
    let res = add_rqbit_torrent(&backend.http, &link).await?;
    let dur_ms = t0.elapsed().as_millis() as u64;
    let suffix = if autostarted { " (автозапуск rqbit)" } else { "" };
    emit_activity(
        &app,
        &backend.userdata_dir,
        "rqbit",
        "ok",
        "Добавлено в rqbit",
        &format!("Запущена офлайн-загрузка{suffix}: {}", link.chars().take(48).collect::<String>()),
        "rqbit API",
        dur_ms,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub async fn rqbit_control_torrent(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    id_or_hash: String,
    action: String,
) -> Result<(), String> {
    let t0 = std::time::Instant::now();
    let res = control_rqbit_torrent(&backend.http, &id_or_hash, &action).await;
    let detail = match &res {
        Ok(()) => format!("id={id_or_hash} · {action} OK"),
        Err(e) => format!("id={id_or_hash} · {e}"),
    };
    emit_activity(
        &app,
        &backend.userdata_dir,
        "rqbit",
        if res.is_ok() { "ok" } else { "warn" },
        &format!("Управление rqbit: {action}"),
        &detail,
        "rqbit API",
        t0.elapsed().as_millis() as u64,
        None,
    );
    res
}

#[tauri::command]
pub async fn restore_missing_playlist_torrents(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    items: Vec<crate::backend::playlist_restore::RestoreHashInput>,
) -> Result<crate::backend::playlist_restore::RestorePlaylistBatchResult, String> {
    crate::backend::playlist_restore::restore_playlist_hashes_batch(&app, &backend, items).await
}

#[tauri::command]
pub fn load_playlist_meta_cache(
    backend: State<'_, Arc<BackendState>>,
) -> Result<std::collections::HashMap<String, Value>, String> {
    backend.db.export_playlist_meta_for_ui()
}

#[tauri::command]
pub fn save_playlist_meta_entry(
    backend: State<'_, Arc<BackendState>>,
    record: crate::backend::db_playlist_meta::PlaylistMetaRecord,
) -> Result<usize, String> {
    backend.db.upsert_playlist_meta_batch(&[record])
}
