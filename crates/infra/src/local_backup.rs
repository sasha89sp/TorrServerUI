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

    // 5. P2P chat database (`p2p/chat.db` -> `p2p_chat.db`).
    let p2p_chat_src = paths.p2p_dir.join("chat.db");
    if p2p_chat_src.is_file() {
        if fs::copy(&p2p_chat_src, dest_dir.join("p2p_chat.db")).is_ok() {
            files.push("p2p_chat.db".to_string());
        }
    }

    // 6. Encrypted secrets bundle (`secrets.enc`) — only when explicitly enabled.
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

    rotate_prefixed_backups(&paths.backups_dir, "full_backup_", MAX_FULL_BACKUPS);

    Ok(FullBackupInfo {
        dir_path: dest_dir,
        files_count: files.len(),
    })
}

fn parse_semver_tuple(raw: &str) -> Option<(u32, u32, u32)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next().unwrap_or(clean);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some((major, minor, patch))
}

pub fn is_version_upgrade(prev: &str, current: &str) -> bool {
    match (parse_semver_tuple(prev), parse_semver_tuple(current)) {
        (Some(p), Some(c)) => c > p,
        _ => prev.trim() != current.trim(),
    }
}

pub fn is_version_downgrade(prev: &str, current: &str) -> bool {
    match (parse_semver_tuple(prev), parse_semver_tuple(current)) {
        (Some(p), Some(c)) => c < p,
        _ => false,
    }
}

fn sanitize_ver_tag(v: &str) -> String {
    v.trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-') { c } else { '_' })
        .collect()
}

/// Automatically snapshots `UserData/` into `UserData/Backups/pre_upgrade_<prev>_to_<curr>_<ts>/`
/// before opening/migrating `app_data.db` whenever a newer `.exe` version is launched over existing data.
pub fn create_pre_upgrade_backup_if_needed(
    paths: &DataPaths,
    prev_version: Option<&str>,
    current_version: &str,
    read_only: bool,
) -> Result<Option<FullBackupInfo>, String> {
    if read_only {
        return Ok(None);
    }
    let Some(prev) = prev_version.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if !is_version_upgrade(prev, current_version) {
        return Ok(None);
    }
    fs::create_dir_all(&paths.backups_dir)
        .map_err(|e| format!("Не удалось создать папку pre_upgrade бэкапов: {e}"))?;
    let stamp = Utc::now().format("%Y%m%d_%H%M%S");
    let tag_prev = sanitize_ver_tag(prev);
    let tag_curr = sanitize_ver_tag(current_version);
    let dest_dir = paths
        .backups_dir
        .join(format!("pre_upgrade_{tag_prev}_to_{tag_curr}_{stamp}"));
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("Не удалось создать каталог pre_upgrade бэкапа: {e}"))?;

    let mut files = Vec::new();
    let copy_if = |src: &Path, name: &str, dst: &Path, list: &mut Vec<String>| {
        if src.is_file() && fs::copy(src, dst.join(name)).is_ok() {
            list.push(name.to_string());
        }
    };
    copy_if(&paths.app_data_db, "app_data.db", &dest_dir, &mut files);
    let wal = PathBuf::from(format!("{}-wal", paths.app_data_db.display()));
    let shm = PathBuf::from(format!("{}-shm", paths.app_data_db.display()));
    copy_if(&wal, "app_data.db-wal", &dest_dir, &mut files);
    copy_if(&shm, "app_data.db-shm", &dest_dir, &mut files);
    copy_if(&paths.settings_json, "settings.json", &dest_dir, &mut files);
    let torrents_saved = paths.torrserver_dir.join("torrents_saved.json");
    copy_if(&torrents_saved, "torrents_saved.json", &dest_dir, &mut files);
    copy_if(&paths.history_json, "history.json", &dest_dir, &mut files);
    copy_if(&paths.p2p_dir.join("chat.db"), "p2p_chat.db", &dest_dir, &mut files);
    copy_if(&paths.secrets_enc, "secrets.enc", &dest_dir, &mut files);

    let manifest = FullBackupManifest {
        created_at_utc: Utc::now().to_rfc3339(),
        timestamp: Utc::now().timestamp(),
        files: files.clone(),
        includes_secrets: files.iter().any(|f| f == "secrets.enc"),
    };
    if let Ok(json) = serde_json::to_vec_pretty(&manifest) {
        let _ = fs::write(dest_dir.join("manifest.json"), json);
    }

    rotate_prefixed_backups(&paths.backups_dir, "pre_upgrade_", 3);
    Ok(Some(FullBackupInfo {
        dir_path: dest_dir,
        files_count: files.len(),
    }))
}

/// Appends an extra file (such as `asrx_source.zip`) into an existing `manifest.json`.
pub fn append_file_to_backup_manifest(backup_dir: &Path, filename: &str) {
    let manifest_path = backup_dir.join("manifest.json");
    let Ok(raw) = fs::read(&manifest_path) else {
        return;
    };
    let Ok(mut manifest) = serde_json::from_slice::<FullBackupManifest>(&raw) else {
        return;
    };
    if !manifest.files.iter().any(|f| f == filename) {
        manifest.files.push(filename.to_string());
        if let Ok(json) = serde_json::to_vec_pretty(&manifest) {
            let _ = fs::write(&manifest_path, json);
        }
    }
}

/// Reads all standard files inside a `full_backup_*` directory for cloud WebDAV upload.
pub fn collect_backup_files(backup_dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for name in [
        "manifest.json",
        "app_data.db",
        "settings.json",
        "torrents_saved.json",
        "history.json",
        "p2p_chat.db",
        "secrets.enc",
        "asrx_source.zip",
    ] {
        let path = backup_dir.join(name);
        if path.is_file() {
            if let Ok(bytes) = fs::read(&path) {
                out.push((name.to_string(), bytes));
            }
        }
    }
    out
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

    let snap_p2p_chat = backup_dir.join("p2p_chat.db");
    if snap_p2p_chat.is_file() {
        let _ = fs::create_dir_all(&paths.p2p_dir);
        let _ = fs::copy(&snap_p2p_chat, paths.p2p_dir.join("chat.db"));
    }

    let snap_secrets = backup_dir.join("secrets.enc");
    if snap_secrets.is_file() {
        let _ = fs::copy(&snap_secrets, &paths.secrets_enc);
    }

    Ok(restored_settings)
}

fn rotate_prefixed_backups(backups_dir: &Path, prefix: &str, keep: usize) {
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
                    .map(|n| n.starts_with(prefix))
                    .unwrap_or(false)
        })
        .collect();
    dirs.sort();
    while dirs.len() > keep {
        let oldest = dirs.remove(0);
        let _ = fs::remove_dir_all(oldest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_semver_upgrade_and_downgrade() {
        assert!(is_version_upgrade("v1.0.9", "v1.1.0"));
        assert!(is_version_upgrade("1.1.0", "v1.2.0"));
        assert!(!is_version_upgrade("v1.1.0", "v1.1.0"));
        assert!(!is_version_upgrade("v1.2.0", "v1.1.0"));
        assert!(is_version_downgrade("v1.2.0", "v1.1.0"));
        assert!(!is_version_downgrade("v1.1.0", "v1.2.0"));
    }
}
