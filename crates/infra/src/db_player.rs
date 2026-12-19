//! SQLite storage for embedded player timestamp bookmarks (`player_bookmarks`).

use chrono::Utc;
use rusqlite::{params, Connection};
use torrserver_core::PlayerBookmark;

use crate::db::{AppDatabase, DbError};

pub(crate) fn ensure_player_bookmarks_table(conn: &Connection) {
    let _ = conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS player_bookmarks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            hash TEXT NOT NULL,
            file_id INTEGER NOT NULL,
            position_secs INTEGER NOT NULL,
            label TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_player_bookmarks_hf
            ON player_bookmarks(hash, file_id, position_secs);",
    );
}

impl AppDatabase {
    pub fn list_player_bookmarks(
        &self,
        hash: &str,
        file_id: i32,
    ) -> Result<Vec<PlayerBookmark>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        ensure_player_bookmarks_table(&conn);
        let h = hash.trim().to_ascii_lowercase();
        let mut stmt = conn.prepare(
            "SELECT id, hash, file_id, position_secs, label, created_at
             FROM player_bookmarks
             WHERE hash = ?1 AND file_id = ?2
             ORDER BY position_secs ASC, id ASC",
        )?;
        let iter = stmt.query_map(params![h, file_id.max(1)], |row| {
            Ok(PlayerBookmark {
                id: row.get(0)?,
                hash: row.get(1)?,
                file_id: row.get(2)?,
                position_secs: row.get::<_, i64>(3)?.max(0) as u64,
                label: row.get(4)?,
                created_at: row.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for item in iter {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn add_player_bookmark(
        &self,
        hash: &str,
        file_id: i32,
        position_secs: u64,
        label: &str,
    ) -> Result<i64, DbError> {
        if self.is_read_only() {
            return Err(DbError::ReadOnly);
        }
        let Some(arc) = self.conn_arc() else {
            return Err(DbError::ReadOnly);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        ensure_player_bookmarks_table(&conn);
        let h = hash.trim().to_ascii_lowercase();
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO player_bookmarks(hash, file_id, position_secs, label, created_at)
             VALUES(?1, ?2, ?3, ?4, ?5)",
            params![h, file_id.max(1), position_secs as i64, label.trim(), now],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn delete_player_bookmark(&self, bookmark_id: i64) -> Result<(), DbError> {
        if self.is_read_only() {
            return Err(DbError::ReadOnly);
        }
        let Some(arc) = self.conn_arc() else {
            return Err(DbError::ReadOnly);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        ensure_player_bookmarks_table(&conn);
        conn.execute(
            "DELETE FROM player_bookmarks WHERE id = ?1",
            params![bookmark_id],
        )?;
        Ok(())
    }
}
