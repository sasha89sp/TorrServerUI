use chrono::Utc;
use rusqlite::{params, Connection, OpenFlags};
use std::path::Path;
use torrserver_core::{
    DownloadBackendKind, DownloadStatus, OfflineDownloadRecord, Playlist, PLAYLIST_MINE_ID,
    PLAYLIST_SHARED_ID,
};
use torrserver_platform::{resolve_portable_path, to_portable_path};

use crate::db::{AppDatabase, DbError};

/// Reads `kv_meta["last_app_version"]` without opening the database for writing or mutating WAL.
pub fn peek_recorded_app_version(db_path: &Path) -> Option<String> {
    if !db_path.is_file() {
        return None;
    }
    let conn = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let mut stmt = conn
        .prepare("SELECT value FROM kv_meta WHERE key = 'last_app_version'")
        .ok()?;
    stmt.query_row([], |row| row.get::<_, String>(0)).ok()
}

pub fn migrate_to_v2(conn: &Connection) -> Result<(), DbError> {
    let now = Utc::now().timestamp();
    conn.execute_batch(
        "BEGIN;
         CREATE TABLE IF NOT EXISTS playlists (
             id TEXT PRIMARY KEY,
             name TEXT NOT NULL,
             is_system INTEGER NOT NULL DEFAULT 0,
             revision INTEGER NOT NULL DEFAULT 1,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS playlist_torrents (
             playlist_id TEXT NOT NULL,
             torrent_hash TEXT NOT NULL,
             added_at INTEGER NOT NULL,
             PRIMARY KEY (playlist_id, torrent_hash),
             FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE
         );
         CREATE INDEX IF NOT EXISTS idx_playlist_torrents_hash
             ON playlist_torrents(torrent_hash);
         CREATE TABLE IF NOT EXISTS offline_downloads (
             id TEXT PRIMARY KEY,
             torrent_hash TEXT NOT NULL,
             torrent_title TEXT NOT NULL,
             file_id INTEGER NOT NULL,
             file_name TEXT NOT NULL,
             save_path TEXT NOT NULL,
             size_bytes INTEGER NOT NULL DEFAULT 0,
             downloaded_bytes INTEGER NOT NULL DEFAULT 0,
             status TEXT NOT NULL,
             backend TEXT NOT NULL,
             watched INTEGER NOT NULL DEFAULT 0,
             error_message TEXT NOT NULL DEFAULT '',
             updated_at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_offline_downloads_hash
             ON offline_downloads(torrent_hash);
         PRAGMA user_version = 2;
         COMMIT;",
    )?;

    // Seed default smart playlists if absent.
    conn.execute(
        "INSERT OR IGNORE INTO playlists(id, name, is_system, revision, updated_at)
         VALUES(?1, ?2, 1, 1, ?3)",
        params![PLAYLIST_MINE_ID, "Мой", now],
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO playlists(id, name, is_system, revision, updated_at)
         VALUES(?1, ?2, 1, 1, ?3)",
        params![PLAYLIST_SHARED_ID, "Общее", now],
    )?;
    ensure_offline_downloads_columns(conn);
    Ok(())
}

/// Idempotently adds new `offline_downloads` columns and `lampa_timeline` without a schema bump.
pub fn ensure_offline_downloads_columns(conn: &Connection) {
    let alters = [
        "ALTER TABLE offline_downloads ADD COLUMN uploaded_bytes INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE offline_downloads ADD COLUMN source_label TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE offline_downloads ADD COLUMN blake3_hex TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE offline_downloads ADD COLUMN sequential INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE offline_downloads ADD COLUMN quarantine_ack INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE offline_downloads ADD COLUMN priority_order INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE offline_downloads ADD COLUMN files_json TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE offline_downloads ADD COLUMN magnet_uri TEXT NOT NULL DEFAULT ''",
    ];
    for sql in alters {
        let _ = conn.execute(sql, []);
    }
    crate::db_lampa::ensure_lampa_timeline_table(conn);
}

impl AppDatabase {
    pub fn list_playlists(&self) -> Result<Vec<Playlist>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT id, name, is_system, revision, updated_at
             FROM playlists
             ORDER BY is_system DESC, updated_at ASC",
        )?;
        let iter = stmt.query_map([], |row| {
            Ok(Playlist {
                id: row.get(0)?,
                name: row.get(1)?,
                is_system: row.get::<_, i64>(2)? != 0,
                revision: row.get(3)?,
                updated_at: row.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for item in iter {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn upsert_playlist(&self, playlist: &Playlist) -> Result<(), DbError> {
        if self.is_read_only() {
            return Err(DbError::ReadOnly);
        }
        let Some(arc) = self.conn_arc() else {
            return Err(DbError::ReadOnly);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "INSERT INTO playlists(id, name, is_system, revision, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               revision = excluded.revision,
               updated_at = excluded.updated_at",
            params![
                playlist.id,
                playlist.name,
                if playlist.is_system { 1i64 } else { 0i64 },
                playlist.revision,
                playlist.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn delete_playlist(&self, playlist_id: &str) -> Result<(), DbError> {
        if self.is_read_only() {
            return Err(DbError::ReadOnly);
        }
        if playlist_id == PLAYLIST_MINE_ID || playlist_id == PLAYLIST_SHARED_ID {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Err(DbError::ReadOnly);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "DELETE FROM playlists WHERE id = ?1 AND is_system = 0",
            params![playlist_id],
        )?;
        Ok(())
    }

    pub fn assign_torrent_to_playlist(
        &self,
        playlist_id: &str,
        torrent_hash: &str,
    ) -> Result<(), DbError> {
        if self.is_read_only() {
            return Err(DbError::ReadOnly);
        }
        let Some(arc) = self.conn_arc() else {
            return Err(DbError::ReadOnly);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT OR IGNORE INTO playlist_torrents(playlist_id, torrent_hash, added_at)
             VALUES(?1, ?2, ?3)",
            params![playlist_id, torrent_hash, now],
        )?;
        Ok(())
    }

    pub fn remove_torrent_from_playlist(
        &self,
        playlist_id: &str,
        torrent_hash: &str,
    ) -> Result<usize, DbError> {
        if self.is_read_only() {
            return Err(DbError::ReadOnly);
        }
        let Some(arc) = self.conn_arc() else {
            return Err(DbError::ReadOnly);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "DELETE FROM playlist_torrents WHERE playlist_id = ?1 AND torrent_hash = ?2",
            params![playlist_id, torrent_hash],
        )?;
        let remaining: i64 = conn.query_row(
            "SELECT COUNT(*) FROM playlist_torrents WHERE torrent_hash = ?1",
            params![torrent_hash],
            |r| r.get(0),
        )?;
        Ok(remaining.max(0) as usize)
    }

    pub fn remove_torrent_from_all_playlists(&self, torrent_hash: &str) -> Result<(), DbError> {
        if self.is_read_only() {
            return Err(DbError::ReadOnly);
        }
        let Some(arc) = self.conn_arc() else {
            return Err(DbError::ReadOnly);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "DELETE FROM playlist_torrents WHERE torrent_hash = ?1",
            params![torrent_hash],
        )?;
        Ok(())
    }

    pub fn list_all_playlist_links(&self) -> Result<Vec<(String, String)>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT playlist_id, torrent_hash FROM playlist_torrents ORDER BY added_at DESC",
        )?;
        let iter = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut out = Vec::new();
        for item in iter {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn list_offline_downloads(&self) -> Result<Vec<OfflineDownloadRecord>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let query_full = "SELECT id, torrent_hash, torrent_title, file_id, file_name, save_path,
                    size_bytes, downloaded_bytes, status, backend, watched, error_message, updated_at,
                    uploaded_bytes, source_label, blake3_hex, sequential, quarantine_ack,
                    priority_order, files_json, magnet_uri
             FROM offline_downloads
             ORDER BY priority_order DESC, updated_at DESC";
        let (has_ext, mut stmt) = match conn.prepare(query_full) {
            Ok(s) => (true, s),
            Err(_) => (
                false,
                conn.prepare(
                    "SELECT id, torrent_hash, torrent_title, file_id, file_name, save_path,
                            size_bytes, downloaded_bytes, status, backend, watched, error_message, updated_at
                     FROM offline_downloads
                     ORDER BY updated_at DESC",
                )?,
            ),
        };
        let iter = stmt.query_map([], |row| {
            let status_raw: String = row.get(8)?;
            let backend_raw: String = row.get(9)?;
            let uploaded = if has_ext {
                row.get::<_, i64>(13)?.max(0) as u64
            } else {
                0
            };
            Ok(OfflineDownloadRecord {
                id: row.get(0)?,
                torrent_hash: row.get(1)?,
                torrent_title: row.get(2)?,
                file_id: row.get(3)?,
                file_name: row.get(4)?,
                save_path: row.get(5)?,
                size_bytes: row.get::<_, i64>(6)?.max(0) as u64,
                downloaded_bytes: row.get::<_, i64>(7)?.max(0) as u64,
                uploaded_bytes: uploaded,
                speed_bps: 0,
                upload_speed_bps: 0,
                status: DownloadStatus::from_str_lossy(&status_raw),
                backend: DownloadBackendKind::from_str_lossy(&backend_raw),
                watched: row.get::<_, i64>(10)? != 0,
                error_message: row.get(11)?,
                updated_at: row.get(12)?,
                source_label: if has_ext { row.get(14)? } else { String::new() },
                blake3_hex: if has_ext { row.get(15)? } else { String::new() },
                sequential: if has_ext { row.get::<_, i64>(16)? != 0 } else { false },
                quarantine_ack: if has_ext { row.get::<_, i64>(17)? != 0 } else { false },
                priority_order: if has_ext { row.get(18)? } else { 0 },
                files_json: if has_ext { row.get(19)? } else { String::new() },
                magnet_uri: if has_ext { row.get(20)? } else { String::new() },
            })
        })?;
        let app_root = self.app_root().map(Path::to_path_buf);
        let mut out = Vec::new();
        for item in iter {
            let mut rec = item?;
            if let Some(ref root) = app_root {
                if !rec.save_path.trim().is_empty() {
                    rec.save_path = resolve_portable_path(root, &rec.save_path)
                        .to_string_lossy()
                        .to_string();
                }
            }
            out.push(rec);
        }
        Ok(out)
    }

    pub fn upsert_offline_download(&self, rec: &OfflineDownloadRecord) -> Result<(), DbError> {
        if self.is_read_only() {
            return Err(DbError::ReadOnly);
        }
        let Some(arc) = self.conn_arc() else {
            return Err(DbError::ReadOnly);
        };
        let stored_save_path = match self.app_root() {
            Some(root) if !rec.save_path.trim().is_empty() => {
                to_portable_path(root, Path::new(&rec.save_path))
            }
            _ => rec.save_path.clone(),
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "INSERT INTO offline_downloads(
                 id, torrent_hash, torrent_title, file_id, file_name, save_path,
                 size_bytes, downloaded_bytes, uploaded_bytes, status, backend, watched, error_message, updated_at,
                 source_label, blake3_hex, sequential, quarantine_ack, priority_order, files_json, magnet_uri
             ) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)
             ON CONFLICT(id) DO UPDATE SET
               torrent_title = excluded.torrent_title,
               save_path = excluded.save_path,
               size_bytes = excluded.size_bytes,
               downloaded_bytes = excluded.downloaded_bytes,
               uploaded_bytes = excluded.uploaded_bytes,
               status = excluded.status,
               backend = excluded.backend,
               watched = excluded.watched,
               error_message = excluded.error_message,
               updated_at = excluded.updated_at,
               source_label = excluded.source_label,
               blake3_hex = excluded.blake3_hex,
               sequential = excluded.sequential,
               quarantine_ack = excluded.quarantine_ack,
               priority_order = excluded.priority_order,
               files_json = excluded.files_json,
               magnet_uri = excluded.magnet_uri",
            params![
                rec.id,
                rec.torrent_hash,
                rec.torrent_title,
                rec.file_id,
                rec.file_name,
                stored_save_path,
                rec.size_bytes as i64,
                rec.downloaded_bytes as i64,
                rec.uploaded_bytes as i64,
                rec.status.as_str(),
                rec.backend.as_str(),
                if rec.watched { 1i64 } else { 0i64 },
                rec.error_message,
                rec.updated_at,
                rec.source_label,
                rec.blake3_hex,
                if rec.sequential { 1i64 } else { 0i64 },
                if rec.quarantine_ack { 1i64 } else { 0i64 },
                rec.priority_order,
                rec.files_json,
                rec.magnet_uri
            ],
        )?;
        Ok(())
    }

    pub fn delete_offline_download(&self, id: &str) -> Result<(), DbError> {
        if self.is_read_only() {
            return Err(DbError::ReadOnly);
        }
        let Some(arc) = self.conn_arc() else {
            return Err(DbError::ReadOnly);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute("DELETE FROM offline_downloads WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Loads cumulative lifetime `aria2c` downloaded and uploaded byte counters from `kv_meta`.
    pub fn load_aria2_traffic_totals(&self) -> (u64, u64) {
        let dl = self
            .get_kv("aria2_total_downloaded_bytes")
            .ok()
            .flatten()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let ul = self
            .get_kv("aria2_total_uploaded_bytes")
            .ok()
            .flatten()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        (dl, ul)
    }

    pub fn save_aria2_traffic_totals(&self, downloaded: u64, uploaded: u64) {
        let _ = self.set_kv("aria2_total_downloaded_bytes", &downloaded.to_string());
        let _ = self.set_kv("aria2_total_uploaded_bytes", &uploaded.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn refuses_downgrade_over_newer_user_version() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("tsui_db_downgrade_{stamp}"));
        let db_path = dir.join("UserData").join("app_data.db");

        let db = AppDatabase::open(&db_path, false).expect("open db");
        db.set_kv("last_app_version", "v9.9.9").expect("set ver");
        drop(db);

        assert_eq!(peek_recorded_app_version(&db_path).as_deref(), Some("v9.9.9"));
        let conn = Connection::open(&db_path).expect("raw open");
        conn.execute_batch("PRAGMA user_version = 99;").expect("bump version");
        drop(conn);

        let err = AppDatabase::open(&db_path, false);
        assert!(matches!(err, Err(DbError::NewerSchema { found: 99, .. })));

        let ro = AppDatabase::open(&db_path, true).expect("ro fallback");
        assert!(ro.is_read_only());
        assert_eq!(ro.get_kv("last_app_version").unwrap().as_deref(), Some("v9.9.9"));

        let _ = fs::remove_dir_all(&dir);
    }
}
