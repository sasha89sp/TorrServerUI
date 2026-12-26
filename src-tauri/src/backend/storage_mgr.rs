//! Unified Storage Manager for Tauri v2:
//! - Calculates disk usage across 5 categories (`downloads`, `music`, `posters_cache`, `backups`, `logs`)
//! - Supports safe per-category cleanup
//! - Supports SQLite WAL checkpoint & backup snapshot (`VACUUM INTO`)

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Local;
use serde::Serialize;

use crate::backend::db::AppDb;
use crate::backend::process_mgr::resolve_downloads_dir;

#[derive(Debug, Clone, Serialize)]
pub struct StorageCategoryItem {
    pub id: String,
    pub label: String,
    pub path: String,
    pub files_count: usize,
    pub size_bytes: u64,
    pub size_text: String,
    pub cleanable: bool,
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} Б")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} КБ", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} МБ", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} ГБ", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

fn dir_stats(dir: &Path) -> (usize, u64) {
    let mut files = 0usize;
    let mut bytes = 0u64;
    let Ok(rd) = fs::read_dir(dir) else {
        return (0, 0);
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let (f, b) = dir_stats(&p);
            files += f;
            bytes += b;
        } else if p.is_file() {
            files += 1;
            bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
        }
    }
    (files, bytes)
}

fn category_path(userdata_dir: &Path, id: &str) -> Option<(String, PathBuf, bool)> {
    let dl = resolve_downloads_dir(userdata_dir);
    match id {
        "downloads" => Some(("Офлайн-загрузки (видео/файлы)".to_string(), dl, false)),
        "music" => Some(("Сохранённая музыка".to_string(), userdata_dir.join("Downloads").join("Music"), true)),
        "posters" => Some(("Кеш постеров и метаданных".to_string(), userdata_dir.join("cache").join("posters"), true)),
        "backups" => Some(("Снимки и бэкапы".to_string(), userdata_dir.join("Backups"), true)),
        "logs" => Some(("Журналы и временные файлы".to_string(), userdata_dir.join("Logs"), true)),
        _ => None,
    }
}

pub fn scan_storage_categories(userdata_dir: &Path) -> Vec<StorageCategoryItem> {
    ["downloads", "music", "posters", "backups", "logs"]
        .into_iter()
        .filter_map(|id| {
            let (label, path, cleanable) = category_path(userdata_dir, id)?;
            let (files_count, size_bytes) = dir_stats(&path);
            Some(StorageCategoryItem {
                id: id.to_string(),
                label,
                path: path.to_string_lossy().to_string(),
                files_count,
                size_bytes,
                size_text: format_bytes(size_bytes),
                cleanable,
            })
        })
        .collect()
}

pub fn clean_storage_category(userdata_dir: &Path, id: &str) -> Result<Vec<StorageCategoryItem>, String> {
    let Some((_, path, cleanable)) = category_path(userdata_dir, id) else {
        return Err(format!("Неизвестная категория: {id}"));
    };
    if !cleanable {
        return Err("Эту категорию нельзя очистить автоматически (удалите файлы вручную)".to_string());
    }
    if path.exists() {
        fs::remove_dir_all(&path).map_err(|e| format!("Ошибка очистки {}: {e}", path.display()))?;
    }
    let _ = fs::create_dir_all(&path);
    Ok(scan_storage_categories(userdata_dir))
}

pub fn create_db_backup_snapshot(userdata_dir: &Path, db: &AppDb) -> Result<String, String> {
    let backup_dir = userdata_dir.join("Backups");
    fs::create_dir_all(&backup_dir).map_err(|e| e.to_string())?;
    let stamp = Local::now().format("%Y%m%d_%H%M%S");
    let target = backup_dir.join(format!("app_data_{stamp}.db"));
    // Use SQLite VACUUM INTO under the connection mutex for a consistent, tear-free live WAL snapshot.
    if let Ok(conn) = db.conn.lock() {
        let escaped = target.to_string_lossy().replace('\'', "''");
        if conn.execute_batch(&format!("VACUUM INTO '{escaped}';")).is_ok() && target.is_file() {
            return Ok(target.to_string_lossy().to_string());
        }
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        let src = userdata_dir.join("app_data.db");
        if src.is_file() {
            fs::copy(&src, &target).map_err(|e| format!("Не удалось скопировать БД: {e}"))?;
            return Ok(target.to_string_lossy().to_string());
        }
        return Err("Файл app_data.db не найден".to_string());
    }
    Err("Не удалось заблокировать соединение SQLite для резервной копии".to_string())
}
