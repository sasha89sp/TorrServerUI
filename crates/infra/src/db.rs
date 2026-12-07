use chrono::Utc;
use rusqlite::{params, Connection, OpenFlags};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use thiserror::Error;
use torrserver_core::{TorrentNote, WorkspacePreset};

pub const DB_SCHEMA_VERSION: u32 = 2;
const MAX_BACKUP_COPIES: usize = 3;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("I/O error during database operation: {0}")]
    Io(#[from] std::io::Error),
    #[error("Database is opened in Read-Only mode")]
    ReadOnly,
    #[error("Database mutex poisoned")]
    LockPoisoned,
    #[error("app_data.db user_version={found} is newer than supported version {supported}")]
    NewerSchema { found: u32, supported: u32 },
}

#[derive(Clone)]
pub struct AppDatabase {
    conn: Option<Arc<Mutex<Connection>>>,
    read_only: bool,
    app_root: Option<PathBuf>,
}

impl AppDatabase {
    pub fn open(db_path: &Path, read_only: bool) -> Result<Self, DbError> {
        let app_root = db_path.parent().and_then(Path::parent).map(Path::to_path_buf);
        if read_only {
            if !db_path.exists() {
                return Ok(Self { conn: None, read_only: true, app_root });
            }
            let uri = sqlite_immutable_uri(db_path);
            let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
                | OpenFlags::SQLITE_OPEN_URI
                | OpenFlags::SQLITE_OPEN_NO_MUTEX;
            let conn = Connection::open_with_flags(uri, flags)?;
            return Ok(Self { conn: Some(Arc::new(Mutex::new(conn))), read_only: true, app_root });
        }

        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)?;
        }
        if db_path.exists() {
            if let Ok(ro) = Connection::open_with_flags(
                db_path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            ) {
                let found: u32 = ro
                    .pragma_query_value(None, "user_version", |row| row.get(0))
                    .unwrap_or(0);
                if found > DB_SCHEMA_VERSION {
                    return Err(DbError::NewerSchema { found, supported: DB_SCHEMA_VERSION });
                }
            }
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA busy_timeout = 5000;
             PRAGMA foreign_keys = ON;",
        )?;
        run_migrations(&conn)?;

        Ok(Self { conn: Some(Arc::new(Mutex::new(conn))), read_only: false, app_root })
    }

    pub fn empty_read_only() -> Self {
        Self { conn: None, read_only: true, app_root: None }
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub(crate) fn app_root(&self) -> Option<&Path> {
        self.app_root.as_deref()
    }

    pub(crate) fn conn_arc(&self) -> Option<&Arc<Mutex<Connection>>> {
        self.conn.as_ref()
    }

    pub fn get_kv(&self, key: &str) -> Result<Option<String>, DbError> {
        let Some(ref arc) = self.conn else {
            return Ok(None);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare("SELECT value FROM kv_meta WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    pub fn set_kv(&self, key: &str, value: &str) -> Result<(), DbError> {
        if self.read_only {
            return Err(DbError::ReadOnly);
        }
        let Some(ref arc) = self.conn else {
            return Err(DbError::ReadOnly);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO kv_meta(key, value, updated_at) VALUES(?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value, now],
        )?;
        Ok(())
    }

    pub fn upsert_workspace_preset(&self, preset: &WorkspacePreset) -> Result<(), DbError> {
        if self.read_only {
            return Err(DbError::ReadOnly);
        }
        let Some(ref arc) = self.conn else {
            return Err(DbError::ReadOnly);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "INSERT INTO workspace_presets(id, name, layout_json, revision, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               layout_json = excluded.layout_json,
               revision = excluded.revision,
               updated_at = excluded.updated_at",
            params![
                preset.id,
                preset.name,
                preset.layout_json,
                preset.revision as i64,
                preset.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn list_workspace_presets(&self) -> Result<Vec<WorkspacePreset>, DbError> {
        let Some(ref arc) = self.conn else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT id, name, layout_json, revision, updated_at FROM workspace_presets ORDER BY updated_at DESC",
        )?;
        let iter = stmt.query_map([], |row| {
            Ok(WorkspacePreset {
                id: row.get(0)?,
                name: row.get(1)?,
                layout_json: row.get(2)?,
                revision: row.get::<_, i64>(3)? as u64,
                updated_at: row.get(4)?,
            })
        })?;
        let mut result = Vec::new();
        for item in iter {
            result.push(item?);
        }
        Ok(result)
    }

    pub fn get_torrent_note(&self, hash: &str) -> Result<Option<TorrentNote>, DbError> {
        let Some(ref arc) = self.conn else {
            return Ok(None);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT hash, note, watched_files_json, updated_at FROM torrents_notes WHERE hash = ?1",
        )?;
        let mut rows = stmt.query(params![hash])?;
        if let Some(row) = rows.next()? {
            Ok(Some(TorrentNote {
                hash: row.get(0)?,
                note: row.get(1)?,
                watched_files_json: row.get(2)?,
                updated_at: row.get(3)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn upsert_torrent_note(&self, note: &TorrentNote) -> Result<(), DbError> {
        if self.read_only {
            return Err(DbError::ReadOnly);
        }
        let Some(ref arc) = self.conn else {
            return Err(DbError::ReadOnly);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "INSERT INTO torrents_notes(hash, note, watched_files_json, updated_at)
             VALUES(?1, ?2, ?3, ?4)
             ON CONFLICT(hash) DO UPDATE SET
               note = excluded.note,
               watched_files_json = excluded.watched_files_json,
               updated_at = excluded.updated_at",
            params![note.hash, note.note, note.watched_files_json, note.updated_at],
        )?;
        Ok(())
    }

    pub fn list_all_torrent_notes(&self) -> Result<Vec<TorrentNote>, DbError> {
        let Some(ref arc) = self.conn else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT hash, note, watched_files_json, updated_at FROM torrents_notes",
        )?;
        let iter = stmt.query_map([], |row| {
            Ok(TorrentNote {
                hash: row.get(0)?,
                note: row.get(1)?,
                watched_files_json: row.get(2)?,
                updated_at: row.get(3)?,
            })
        })?;
        let mut out = Vec::new();
        for item in iter {
            out.push(item?);
        }
        Ok(out)
    }

    /// Creates a consistent backup via `VACUUM INTO` and rotates older copies keeping 3 latest.
    pub fn backup_vacuum_into(&self, backups_dir: &Path) -> Result<PathBuf, DbError> {
        if self.read_only {
            return Err(DbError::ReadOnly);
        }
        let Some(ref arc) = self.conn else {
            return Err(DbError::ReadOnly);
        };
        fs::create_dir_all(backups_dir)?;

        let stamp = Utc::now().format("%Y%m%d_%H%M%S_%3f");
        let dest = backups_dir.join(format!("app_data_{stamp}.db"));
        let dest_str = dest.to_string_lossy().to_string();

        {
            let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
            conn.execute("VACUUM INTO ?1", params![dest_str])?;
        }

        rotate_backups(backups_dir, MAX_BACKUP_COPIES)?;
        Ok(dest)
    }

    pub fn delete_workspace_preset(&self, id: &str) -> Result<(), DbError> {
        if self.read_only {
            return Err(DbError::ReadOnly);
        }
        let Some(ref arc) = self.conn else {
            return Err(DbError::ReadOnly);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute("DELETE FROM workspace_presets WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Exports a clean single-file SQLite snapshot to `dest` via `VACUUM INTO`.
    pub fn export_snapshot_to(&self, dest: &Path) -> Result<(), DbError> {
        let Some(ref arc) = self.conn else {
            return Err(DbError::ReadOnly);
        };
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        if dest.exists() {
            let _ = fs::remove_file(dest);
        }
        let dest_str = dest.to_string_lossy().to_string();
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute("VACUUM INTO ?1", params![dest_str])?;
        Ok(())
    }

    /// Atomically replaces live tables (`kv_meta`, `workspace_presets`, `torrents_notes`)
    /// from a verified SQLite snapshot using `ATTACH DATABASE` without closing WAL handles.
    pub fn replace_from_snapshot(&self, snapshot_path: &Path) -> Result<(), DbError> {
        if self.read_only {
            return Err(DbError::ReadOnly);
        }
        let Some(ref arc) = self.conn else {
            return Err(DbError::ReadOnly);
        };
        let snap_str = snapshot_path.to_string_lossy().to_string();
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute("ATTACH DATABASE ?1 AS cloud_snap", params![snap_str])?;
        let has_playlists: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM cloud_snap.sqlite_master WHERE type='table' AND name='playlists'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0)
            > 0;
        let has_links: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM cloud_snap.sqlite_master WHERE type='table' AND name='playlist_torrents'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0)
            > 0;
        let has_lampa: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM cloud_snap.sqlite_master WHERE type='table' AND name='lampa_timeline'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0)
            > 0;

        let mut sql = String::from(
            "BEGIN IMMEDIATE;
             DELETE FROM kv_meta;
             INSERT INTO kv_meta(key, value, updated_at)
               SELECT key, value, updated_at FROM cloud_snap.kv_meta;
             DELETE FROM workspace_presets;
             INSERT INTO workspace_presets(id, name, layout_json, revision, updated_at)
               SELECT id, name, layout_json, revision, updated_at FROM cloud_snap.workspace_presets;
             DELETE FROM torrents_notes;
             INSERT INTO torrents_notes(hash, note, watched_files_json, updated_at)
               SELECT hash, note, watched_files_json, updated_at FROM cloud_snap.torrents_notes;",
        );
        if has_playlists {
            sql.push_str(
                "DELETE FROM playlists;
                 INSERT INTO playlists(id, name, is_system, revision, updated_at)
                   SELECT id, name, is_system, revision, updated_at FROM cloud_snap.playlists;",
            );
        }
        if has_links {
            sql.push_str(
                "DELETE FROM playlist_torrents;
                 INSERT INTO playlist_torrents(playlist_id, torrent_hash, added_at)
                   SELECT playlist_id, torrent_hash, added_at FROM cloud_snap.playlist_torrents;",
            );
        }
        if has_lampa {
            sql.push_str(
                "DELETE FROM lampa_timeline;
                 INSERT INTO lampa_timeline(kind, item_key, payload_json, updated_at)
                   SELECT kind, item_key, payload_json, updated_at FROM cloud_snap.lampa_timeline;",
            );
        }
        sql.push_str("COMMIT;");

        let res = conn.execute_batch(&sql);
        if res.is_err() {
            let _ = conn.execute_batch("ROLLBACK;");
        }
        let _ = conn.execute_batch("DETACH DATABASE cloud_snap;");
        res?;
        Ok(())
    }

    /// Flushes and truncates the WAL journal cleanly on application shutdown.
    pub fn checkpoint_truncate(&self) -> Result<(), DbError> {
        if self.read_only {
            return Ok(());
        }
        let Some(ref arc) = self.conn else {
            return Ok(());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }
}

fn run_migrations(conn: &Connection) -> Result<(), DbError> {
    let version: u32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version > DB_SCHEMA_VERSION {
        return Err(DbError::NewerSchema { found: version, supported: DB_SCHEMA_VERSION });
    }
    if version < 1 {
        conn.execute_batch(
            "BEGIN;
             CREATE TABLE IF NOT EXISTS kv_meta (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS workspace_presets (
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 layout_json TEXT NOT NULL,
                 revision INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS torrents_notes (
                 hash TEXT PRIMARY KEY,
                 note TEXT NOT NULL,
                 watched_files_json TEXT NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             PRAGMA user_version = 1;
             COMMIT;",
        )?;
    }
    if version < 2 {
        crate::db_stage8::migrate_to_v2(conn)?;
    }
    crate::db_stage8::ensure_offline_downloads_columns(conn);
    Ok(())
}

fn rotate_backups(backups_dir: &Path, keep: usize) -> Result<(), DbError> {
    let mut files: Vec<PathBuf> = fs::read_dir(backups_dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("app_data_") && n.ends_with(".db"))
                    .unwrap_or(false)
        })
        .collect();

    files.sort();
    files.reverse();

    for stale in files.into_iter().skip(keep) {
        let _ = fs::remove_file(stale);
    }
    Ok(())
}

fn sqlite_immutable_uri(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let encoded = raw
        .replace('%', "%25")
        .replace('?', "%3F")
        .replace('#', "%23");
    if encoded.starts_with('/') {
        format!("file:{encoded}?immutable=1")
    } else {
        format!("file:///{encoded}?immutable=1")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn opens_wal_migrates_and_rotates_three_backups() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("tsui_db_test_{stamp}"));
        let db_path = dir.join("app_data.db");
        let backups_dir = dir.join("Backups");

        let db = AppDatabase::open(&db_path, false).expect("open db");
        db.set_kv("app_version", "0.1.0").expect("set kv");
        assert_eq!(db.get_kv("app_version").unwrap().as_deref(), Some("0.1.0"));

        for _ in 0..4 {
            db.backup_vacuum_into(&backups_dir).expect("backup");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        let backup_count = fs::read_dir(&backups_dir).unwrap().count();
        assert_eq!(backup_count, 3);

        db.checkpoint_truncate().expect("checkpoint");
        drop(db);

        let ro_db = AppDatabase::open(&db_path, true).expect("open immutable");
        assert_eq!(ro_db.get_kv("app_version").unwrap().as_deref(), Some("0.1.0"));
        assert!(matches!(ro_db.set_kv("x", "y"), Err(DbError::ReadOnly)));

        let _ = fs::remove_dir_all(&dir);
    }
}
