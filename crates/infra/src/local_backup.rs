use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use torrserver_core::AppSettings;
use torrserver_platform::DataPaths;

use crate::db::AppDatabase;
use crate::settings_store::{load_settings, save_settings_atomic};

const MAX_FULL_BACKUPS: usize = 5;

#[derive(Debug, Clone)]
pub struct FullBackupInfo {
    pub dir_path: PathBuf,
    pub files_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FullBackupManifest {
    created_at_utc: String,
    timestamp: i64,
    files: Vec<String>,
    includes_secrets: bool,
}

/// Creates a full portable local backup directory under `UserData/Backups/full_backup_YYYYMMDD_HHMMSS/`
/// containing a consistent SQLite snapshot (`VACUUM INTO`), `settings.json`, saved torrents/playlists
/// backup, `history.json`, and optionally `secrets.enc`. Rotates older copies keeping the latest 5.
pub fn create_full_local_backup(
    paths: &DataPaths,
    db: &AppDatabase,
    include_secrets: bool,
) -> Result<FullBackupInfo, String> {
    fs::create_dir_all(&paths.backups_dir)
        .map_err(|e| format!("Не удалось создать папку бэкапов: {e}"))?;

    let stamp = Utc::now().format("%Y%m%d_%H%M%S");
    let dest_dir = paths.backups_dir.join(format!("full_backup_{stamp}"));
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("Не удалось создать каталог бэкапа: {e}"))?;

    let mut files = Vec::new();

    // 1. Consistent SQLite snapshot (playlists, playlist links, watched marks, presets, downloads).
    let db_dst = dest_dir.join("app_data.db");
    db.export_snapshot_to(&db_dst)
        .map_err(|e| format!("Ошибка снимка SQLite: {e}"))?;
    files.push("app_data.db".to_string());

    // 2. Application settings (`settings.json`).
    if paths.settings_json.is_file() {
        fs::copy(&paths.settings_json, dest_dir.join("settings.json"))
            .map_err(|e| format!("Ошибка копирования settings.json: {e}"))?;
        files.push("settings.json".to_string());
    }

    // 3. Saved torrents metadata & local-only playlists mirror (`torrents_saved.json`).
    let torrents_saved = paths.torrserver_dir.join("torrents_saved.json");
    if torrents_saved.is_file() {
        if fs::copy(&torrents_saved, dest_dir.join("torrents_saved.json")).is_ok() {
            files.push("torrents_saved.json".to_string());
        }
    }

    // 4. Watch history & favorites (`history.json`).
    if paths.history_json.is_file() {
        if fs::copy(&paths.history_json, dest_dir.join("history.json")).is_ok() {
            files.push("history.json".to_string());
        }
    }

    // 5. Encrypted secrets bundle (`secrets.enc`) — only when explicitly enabled.
    let mut secrets_copied = false;
    if include_secrets && paths.secrets_enc.is_file() {
        if fs::copy(&paths.secrets_enc, dest_dir.join("secrets.enc")).is_ok() {
            files.push("secrets.enc".to_string());
            secrets_copied = true;
        }
    }

    let manifest = FullBackupManifest {
        created_at_utc: Utc::now().to_rfc3339(),
        timestamp: Utc::now().timestamp(),
        files: files.clone(),
        includes_secrets: secrets_copied,
    };
    if let Ok(json) = serde_json::to_vec_pretty(&manifest) {
        let _ = fs::write(dest_dir.join("manifest.json"), json);
    }

    rotate_old_full_backups(&paths.backups_dir, MAX_FULL_BACKUPS);

    Ok(FullBackupInfo {
        dir_path: dest_dir,
        files_count: files.len(),
    })
}

/// Restores application state from a previously created `full_backup_*` directory.
/// Automatically creates a safety backup before overwriting active data.
pub fn restore_full_local_backup(
    backup_dir: &Path,
    paths: &DataPaths,
    db: &AppDatabase,
    read_only: bool,
) -> Result<Option<AppSettings>, String> {
    if read_only {
        return Err("Восстановление недоступно в режиме только чтения.".to_string());
    }
    if !backup_dir.is_dir() {
        return Err("Выбранный путь не является папкой бэкапа.".to_string());
    }
    let snap_db = backup_dir.join("app_data.db");
    let snap_settings = backup_dir.join("settings.json");
    if !snap_db.is_file() && !snap_settings.is_file() {
        return Err(
            "В выбранной папке не найдены файлы бэкапа (app_data.db или settings.json)."
                .to_string(),
        );
    }

    // Create a safety snapshot before replacing active files.
    let _ = create_full_local_backup(paths, db, false);

    if snap_db.is_file() {
        db.replace_from_snapshot(&snap_db)
            .map_err(|e| format!("Ошибка восстановления app_data.db: {e}"))?;
    }

    let mut restored_settings = None;
    if snap_settings.is_file() {
        let loaded = load_settings(&snap_settings)
            .map_err(|e| format!("Некорректный settings.json в бэкапе: {e}"))?;
        save_settings_atomic(&paths.settings_json, &loaded, false)
            .map_err(|e| format!("Не удалось записать settings.json: {e}"))?;
        restored_settings = Some(loaded);
    }

    let snap_torrents = backup_dir.join("torrents_saved.json");
    if snap_torrents.is_file() {
        let _ = fs::create_dir_all(&paths.torrserver_dir);
        let _ = fs::copy(&snap_torrents, paths.torrserver_dir.join("torrents_saved.json"));
    }

    let snap_history = backup_dir.join("history.json");
    if snap_history.is_file() {
        let _ = fs::create_dir_all(&paths.torrserver_dir);
        let _ = fs::copy(&snap_history, &paths.history_json);
    }

    let snap_secrets = backup_dir.join("secrets.enc");
    if snap_secrets.is_file() {
        let _ = fs::copy(&snap_secrets, &paths.secrets_enc);
    }

    Ok(restored_settings)
}

fn rotate_old_full_backups(backups_dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(backups_dir) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("full_backup_"))
                    .unwrap_or(false)
        })
        .collect();
    dirs.sort();
    while dirs.len() > keep {
        let oldest = dirs.remove(0);
        let _ = fs::remove_dir_all(oldest);
    }
}
