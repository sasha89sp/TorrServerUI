//! Tauri IPC commands for Recycle Bin («Корзина»).

use std::sync::Arc;
use std::time::Instant;

use serde_json::Value;
use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::db_trash::{RestoredTrashEntry, TrashMoveInput};
use crate::backend::matrix::{add_torrent, probe_matrix};
use crate::backend::BackendState;

#[tauri::command]
pub fn list_trash_items(backend: State<'_, Arc<BackendState>>) -> Result<Vec<Value>, String> {
    backend.db.list_trash_items()
}

#[tauri::command]
pub fn move_to_trash(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    items: Vec<TrashMoveInput>,
) -> Result<usize, String> {
    let t0 = Instant::now();
    let count = backend.db.move_to_trash(&items)?;
    let sample = items
        .first()
        .map(|x| x.title.as_str())
        .unwrap_or("—");
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Корзина",
        "ok",
        "Перемещено в корзину",
        &format!("{count} шт. (пример: {sample})"),
        "SQLite",
        t0.elapsed().as_millis() as u64,
        None,
    );
    Ok(count)
}

#[tauri::command]
pub async fn restore_trash_items(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    item_keys: Vec<String>,
) -> Result<Vec<RestoredTrashEntry>, String> {
    let t0 = Instant::now();
    let entries = backend.db.take_trash_items(&item_keys)?;
    if entries.is_empty() {
        return Ok(entries);
    }

    let matrix_url = backend.matrix_url.read().await.clone();
    let matrix_online = probe_matrix(&backend.http, &matrix_url).await.online;
    let mut mtx_restored = 0usize;
    let mut pl_restored = 0usize;
    let mut hist_restored = 0usize;

    for entry in &entries {
        let hash = entry
            .row
            .get("infohash")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_lowercase();
        let title = entry
            .row
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Без названия");

        if !entry.playlist_id.is_empty() && !hash.is_empty() {
            if backend.db.toggle_torrent_playlist(&entry.playlist_id, &hash, true).is_ok() {
                pl_restored += 1;
            }
        }

        if entry.source_tab == "history" && !hash.is_empty() {
            if backend.db.record_history(&hash, title, &entry.row).is_ok() {
                hist_restored += 1;
            }
        }

        let not_in_matrix = entry
            .row
            .get("not_in_matrix")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if matrix_online && !not_in_matrix && !hash.is_empty() && (entry.source_tab == "releases" || entry.source_tab == "offline_downloads") {
            let link = entry
                .row
                .get("magnet")
                .and_then(|v| v.as_str())
                .filter(|s| s.starts_with("magnet:"))
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("magnet:?xt=urn:btih:{hash}"));
            let poster = entry
                .row
                .get("poster_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let cat = entry
                .row
                .get("playlist")
                .and_then(|v| v.as_str())
                .unwrap_or("Мой");
            if add_torrent(&backend.http, &matrix_url, &link, title, poster, cat)
                .await
                .is_ok()
            {
                mtx_restored += 1;
            }
        }
    }

    emit_activity(
        &app,
        &backend.userdata_dir,
        "Корзина",
        "ok",
        "Восстановлено из корзины",
        &format!(
            "Записей: {} (MatriX: {}, плейлисты: {}, история: {})",
            entries.len(),
            mtx_restored,
            pl_restored,
            hist_restored
        ),
        "SQLite",
        t0.elapsed().as_millis() as u64,
        None,
    );
    Ok(entries)
}

#[tauri::command]
pub fn delete_trash_items(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    item_keys: Vec<String>,
) -> Result<usize, String> {
    let t0 = Instant::now();
    let count = backend.db.delete_trash_items(&item_keys)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Корзина",
        "ok",
        "Удалено из корзины навсегда",
        &format!("{count} шт."),
        "SQLite",
        t0.elapsed().as_millis() as u64,
        None,
    );
    Ok(count)
}

#[tauri::command]
pub fn empty_trash(app: AppHandle, backend: State<'_, Arc<BackendState>>) -> Result<usize, String> {
    let t0 = Instant::now();
    let count = backend.db.empty_trash()?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Корзина",
        "ok",
        "Корзина очищена",
        &format!("Удалено навсегда: {count} шт."),
        "SQLite",
        t0.elapsed().as_millis() as u64,
        None,
    );
    Ok(count)
}
