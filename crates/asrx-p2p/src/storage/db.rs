use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

use crate::error::{P2pError, P2pResult};

pub const CHAT_DB_SCHEMA_VERSION: u32 = 1;

/// Thread-safe handle to `chat.db` (SQLite 3 WAL + FTS5, pure-Rust XChaCha20Poly1305 room keys).
/// Strictly isolated from `torrents_index.db`.
#[derive(Clone)]
pub struct ChatDb {
    conn: Arc<Mutex<Connection>>,
    path: PathBuf,
}

impl ChatDb {
    pub fn open(path: &Path) -> P2pResult<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_FULL_MUTEX;
        let conn = Connection::open_with_flags(path, flags)?;
        configure_connection(&conn)?;
        run_migrations(&conn)?;
        crate::storage::db_prefs::ensure_prefs_tables(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            path: path.to_path_buf(),
        })
    }

    /// Opens an in-memory `ChatDb` (useful for unit tests and benchmarks).
    pub fn open_in_memory() -> P2pResult<Self> {
        let conn = Connection::open_in_memory()?;
        configure_connection(&conn)?;
        run_migrations(&conn)?;
        crate::storage::db_prefs::ensure_prefs_tables(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            path: PathBuf::from(":memory:"),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn schema_version(&self) -> P2pResult<u32> {
        let guard = self.lock_conn()?;
        let ver: u32 = guard.query_row("PRAGMA user_version;", [], |r| r.get(0))?;
        Ok(ver)
    }

    pub fn checkpoint_truncate(&self) -> P2pResult<()> {
        let guard = self.lock_conn()?;
        guard.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }

    pub(crate) fn lock_conn(&self) -> P2pResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| P2pError::Storage("chat.db mutex poisoned".into()))
    }
}

fn configure_connection(conn: &Connection) -> P2pResult<()> {
    conn.busy_timeout(Duration::from_millis(5000))?;
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA foreign_keys = ON;
        PRAGMA temp_store = MEMORY;
        PRAGMA cache_size = -16384;
        ",
    )?;
    Ok(())
}

fn run_migrations(conn: &Connection) -> P2pResult<()> {
    let current: u32 = conn.query_row("PRAGMA user_version;", [], |r| r.get(0))?;
    if current > CHAT_DB_SCHEMA_VERSION {
        return Err(P2pError::Storage(format!(
            "chat.db schema version {current} is newer than supported {CHAT_DB_SCHEMA_VERSION}"
        )));
    }
    if current < 1 {
        apply_v1_schema(conn)?;
    }
    Ok(())
}

fn apply_v1_schema(conn: &Connection) -> P2pResult<()> {
    conn.execute_batch(
        "
        BEGIN IMMEDIATE;

        CREATE TABLE IF NOT EXISTS messages (
            id         TEXT PRIMARY KEY,
            chat_id    TEXT NOT NULL,
            sender_id  TEXT NOT NULL,
            hlc        TEXT NOT NULL,
            content    TEXT NOT NULL,
            status     TEXT NOT NULL DEFAULT 'pending',
            is_read    INTEGER NOT NULL DEFAULT 0,
            is_pinned  INTEGER NOT NULL DEFAULT 0,
            edited_at  INTEGER,
            is_deleted INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_messages_chat_hlc
            ON messages(chat_id, hlc DESC, id DESC);
        CREATE INDEX IF NOT EXISTS idx_messages_pinned
            ON messages(is_pinned) WHERE is_pinned = 1;

        CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
            content,
            content='messages',
            content_rowid='rowid',
            tokenize='unicode61 remove_diacritics 2'
        );
        CREATE TRIGGER IF NOT EXISTS trg_messages_ai AFTER INSERT ON messages BEGIN
            INSERT INTO messages_fts(rowid, content)
            VALUES (new.rowid, CASE WHEN new.is_deleted = 1 THEN '' ELSE new.content END);
        END;
        CREATE TRIGGER IF NOT EXISTS trg_messages_ad AFTER DELETE ON messages BEGIN
            INSERT INTO messages_fts(messages_fts, rowid, content)
            VALUES('delete', old.rowid, CASE WHEN old.is_deleted = 1 THEN '' ELSE old.content END);
        END;
        CREATE TRIGGER IF NOT EXISTS trg_messages_au AFTER UPDATE OF content, is_deleted ON messages BEGIN
            INSERT INTO messages_fts(messages_fts, rowid, content)
            VALUES('delete', old.rowid, CASE WHEN old.is_deleted = 1 THEN '' ELSE old.content END);
            INSERT INTO messages_fts(rowid, content)
            VALUES (new.rowid, CASE WHEN new.is_deleted = 1 THEN '' ELSE new.content END);
        END;

        CREATE TABLE IF NOT EXISTS catalog_items (
            id              TEXT PRIMARY KEY,
            room_id         TEXT NOT NULL,
            category        TEXT NOT NULL,
            title           TEXT NOT NULL,
            version_or_year TEXT NOT NULL DEFAULT '',
            tags            TEXT NOT NULL DEFAULT '',
            description     TEXT NOT NULL DEFAULT '',
            thumb           BLOB,
            magnet_uri      TEXT,
            file_ticket     TEXT,
            content_blake3  TEXT NOT NULL,
            approve_score   REAL NOT NULL DEFAULT 0.0,
            spam_score      REAL NOT NULL DEFAULT 0.0,
            malware_score   REAL NOT NULL DEFAULT 0.0,
            is_hidden       INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_catalog_room_cat
            ON catalog_items(room_id, category, is_hidden);

        CREATE VIRTUAL TABLE IF NOT EXISTS catalog_fts USING fts5(
            title,
            tags,
            description,
            content='catalog_items',
            content_rowid='rowid',
            tokenize='unicode61 remove_diacritics 2'
        );
        CREATE TRIGGER IF NOT EXISTS trg_catalog_ai AFTER INSERT ON catalog_items BEGIN
            INSERT INTO catalog_fts(rowid, title, tags, description)
            VALUES (new.rowid, new.title, new.tags, new.description);
        END;
        CREATE TRIGGER IF NOT EXISTS trg_catalog_ad AFTER DELETE ON catalog_items BEGIN
            INSERT INTO catalog_fts(catalog_fts, rowid, title, tags, description)
            VALUES('delete', old.rowid, old.title, old.tags, old.description);
        END;
        CREATE TRIGGER IF NOT EXISTS trg_catalog_au AFTER UPDATE OF title, tags, description ON catalog_items BEGIN
            INSERT INTO catalog_fts(catalog_fts, rowid, title, tags, description)
            VALUES('delete', old.rowid, old.title, old.tags, old.description);
            INSERT INTO catalog_fts(rowid, title, tags, description)
            VALUES (new.rowid, new.title, new.tags, new.description);
        END;

        CREATE TABLE IF NOT EXISTS bookmarks (
            id             TEXT PRIMARY KEY,
            source_chat_id TEXT NOT NULL,
            title          TEXT NOT NULL,
            magnet_uri     TEXT,
            file_ticket    TEXT,
            url            TEXT,
            created_at     INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_bookmarks_created
            ON bookmarks(created_at DESC);

        CREATE TABLE IF NOT EXISTS outgoing_queue (
            id            TEXT PRIMARY KEY,
            peer_id       TEXT NOT NULL,
            payload       BLOB NOT NULL,
            created_at    INTEGER NOT NULL,
            retry_count   INTEGER NOT NULL DEFAULT 0,
            next_retry_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_outgoing_due
            ON outgoing_queue(next_retry_at ASC, peer_id);

        CREATE TABLE IF NOT EXISTS peers (
            endpoint_id   TEXT PRIMARY KEY,
            display_name  TEXT NOT NULL,
            first_seen    INTEGER NOT NULL,
            last_seen     INTEGER NOT NULL,
            trust_level   INTEGER NOT NULL DEFAULT 0,
            seeding_score REAL NOT NULL DEFAULT 0.0
        );

        CREATE TABLE IF NOT EXISTS rooms (
            room_id            TEXT PRIMARY KEY,
            room_type          TEXT NOT NULL,
            ttl_days           INTEGER NOT NULL DEFAULT 30,
            slow_mode_sec      INTEGER NOT NULL DEFAULT 0,
            max_msg_chars      INTEGER NOT NULL DEFAULT 4000,
            current_epoch      INTEGER NOT NULL DEFAULT 1,
            encrypted_room_key BLOB NOT NULL,
            admin_ids          TEXT NOT NULL DEFAULT '[]',
            ban_list           TEXT NOT NULL DEFAULT '[]'
        );

        CREATE TABLE IF NOT EXISTS attachments (
            hash          TEXT PRIMARY KEY,
            size          INTEGER NOT NULL,
            local_path    TEXT NOT NULL,
            chunk_bitmap  BLOB NOT NULL,
            is_pinned     INTEGER NOT NULL DEFAULT 0,
            downloaded_at INTEGER NOT NULL,
            last_accessed INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_attachments_lru
            ON attachments(is_pinned, last_accessed ASC);

        PRAGMA user_version = 1;
        COMMIT;
        ",
    )?;
    Ok(())
}
