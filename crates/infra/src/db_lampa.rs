use rusqlite::{params, Connection};
use torrserver_core::LampaSyncRow;

use crate::db::{AppDatabase, DbError};

/// Idempotently creates the `lampa_timeline` table used for cross-TV Lampa timeline sync
/// (`file_view`, `online_watched_last`, `torrents_view`) without breaking v2 compatibility.
pub fn ensure_lampa_timeline_table(conn: &Connection) {
    let _ = conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS lampa_timeline (
             kind TEXT NOT NULL,
             item_key TEXT NOT NULL,
             payload_json TEXT NOT NULL,
             updated_at INTEGER NOT NULL,
             PRIMARY KEY (kind, item_key)
         );
         CREATE INDEX IF NOT EXISTS idx_lampa_timeline_updated
             ON lampa_timeline(updated_at DESC);",
    );
}

impl AppDatabase {
    pub fn list_lampa_sync_rows(&self) -> Result<Vec<LampaSyncRow>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        ensure_lampa_timeline_table(&conn);
        let mut stmt = conn.prepare(
            "SELECT kind, item_key, payload_json, updated_at
             FROM lampa_timeline
             ORDER BY updated_at ASC",
        )?;
        let iter = stmt.query_map([], |row| {
            Ok(LampaSyncRow {
                kind: row.get(0)?,
                key: row.get(1)?,
                payload_json: row.get(2)?,
                updated_at: row.get(3)?,
            })
        })?;
        let mut out = Vec::new();
        for item in iter {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn upsert_lampa_sync_rows(&self, rows: &[LampaSyncRow]) -> Result<(), DbError> {
        if rows.is_empty() {
            return Ok(());
        }
        if self.is_read_only() {
            return Err(DbError::ReadOnly);
        }
        let Some(arc) = self.conn_arc() else {
            return Err(DbError::ReadOnly);
        };
        let mut conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        ensure_lampa_timeline_table(&conn);
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO lampa_timeline(kind, item_key, payload_json, updated_at)
                 VALUES(?1, ?2, ?3, ?4)
                 ON CONFLICT(kind, item_key) DO UPDATE SET
                   payload_json = excluded.payload_json,
                   updated_at = excluded.updated_at
                 WHERE excluded.updated_at >= lampa_timeline.updated_at",
            )?;
            for row in rows {
                stmt.execute(params![row.kind, row.key, row.payload_json, row.updated_at])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}
