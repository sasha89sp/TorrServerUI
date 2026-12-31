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
    let entries = backend.db.peek_trash_items(&item_keys)?;
    if entries.is_empty() {
        return Ok(entries);
    }

    let matrix_url = backend.matrix_url.read().await.clone();
    let matrix_online = probe_matrix(&backend.http, &matrix_url).await.online;
    let mut mtx_restored = 0usize;
    let mut pl_restored = 0usize;
    let mut hist_restored = 0usize;
    let mut kept_in_trash = 0usize;
    let mut restored_entries = Vec::with_capacity(entries.len());
    let mut delete_keys = Vec::with_capacity(entries.len());
    let mut err_notes = Vec::new();

    for entry in entries {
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

        let mut any_ok = false;
        let mut had_hard_fail = false;

        if !entry.playlist_id.is_empty() && !hash.is_empty() {
            match backend.db.toggle_torrent_playlist(&entry.playlist_id, &hash, true) {
                Ok(_) => {
                    pl_restored += 1;
                    any_ok = true;
                }
                Err(e) => {
                    had_hard_fail = true;
                    err_notes.push(format!("{title}: плейлист ({e})"));
                }
            }
        }

        if entry.source_tab == "history" && !hash.is_empty() {
            match backend.db.record_history(&hash, title, &entry.row) {
                Ok(_) => {
                    hist_restored += 1;
                    any_ok = true;
                }
                Err(e) => {
                    had_hard_fail = true;
                    err_notes.push(format!("{title}: история ({e})"));
                }
            }
        }

        let not_in_matrix = entry
            .row
            .get("not_in_matrix")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let needs_matrix = !not_in_matrix
            && !hash.is_empty()
            && (entry.source_tab == "releases" || entry.source_tab == "offline_downloads");
        if needs_matrix {
            if !matrix_online {
                had_hard_fail = true;
                err_notes.push(format!("{title}: MatriX оффлайн"));
            } else {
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
                match add_torrent(&backend.http, &matrix_url, &link, title, poster, cat).await {
                    Ok(_) => {
                        mtx_restored += 1;
                        any_ok = true;
                    }
                    Err(e) => {
                        had_hard_fail = true;
                        err_notes.push(format!("{title}: MatriX ({e})"));
                    }
                }
            }
        }

        // Remove from Recycle Bin only when restored cleanly (or nothing needed backend restore).
        if !had_hard_fail || any_ok && !needs_matrix {
            delete_keys.push(entry.item_key.clone());
            restored_entries.push(entry);
        } else {
            kept_in_trash += 1;
        }
    }

    if !delete_keys.is_empty() {
        let _ = backend.db.delete_trash_items(&delete_keys);
    }

    let status = if kept_in_trash > 0 { "warn" } else { "ok" };
    let msg = if kept_in_trash > 0 {
        format!(
            "Восстановлено: {}, оставлено в корзине: {} (MatriX: {}, плейлисты: {}, история: {}) · {}",
            restored_entries.len(),
            kept_in_trash,
            mtx_restored,
            pl_restored,
            hist_restored,
            err_notes.into_iter().take(3).collect::<Vec<_>>().join("; ")
        )
    } else {
        format!(
            "Записей: {} (MatriX: {}, плейлисты: {}, история: {})",
            restored_entries.len(),
            mtx_restored,
            pl_restored,
            hist_restored
        )
    };

    emit_activity(
        &app,
        &backend.userdata_dir,
        "Корзина",
        status,
        "Восстановлено из корзины",
        &msg,
        "SQLite",
        t0.elapsed().as_millis() as u64,
        None,
    );
    Ok(restored_entries)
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
