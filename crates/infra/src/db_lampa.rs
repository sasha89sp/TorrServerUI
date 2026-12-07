use rusqlite::{params, Connection};
use std::collections::HashMap;
use torrserver_core::{LampaSyncRow, PlaybackPosition};

use crate::db::{AppDatabase, DbError};

/// Idempotently creates the `lampa_timeline` and `playback_positions` tables used for
/// cross-device progress sync (PC MPV/VLC IPC + Android TV + Tizen Lampa).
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
             ON lampa_timeline(updated_at DESC);
         CREATE TABLE IF NOT EXISTS playback_positions (
             hash TEXT NOT NULL,
             file_id INTEGER NOT NULL,
             position_secs INTEGER NOT NULL DEFAULT 0,
             duration_secs INTEGER NOT NULL DEFAULT 0,
             updated_at INTEGER NOT NULL,
             PRIMARY KEY (hash, file_id)
         );
         CREATE INDEX IF NOT EXISTS idx_playback_positions_updated
             ON playback_positions(updated_at DESC);",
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

    pub fn list_playback_positions(&self) -> Result<Vec<PlaybackPosition>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        ensure_lampa_timeline_table(&conn);
        let mut stmt = conn.prepare(
            "SELECT hash, file_id, position_secs, duration_secs, updated_at
             FROM playback_positions
             ORDER BY updated_at DESC",
        )?;
        let iter = stmt.query_map([], |row| {
            Ok(PlaybackPosition {
                hash: row.get(0)?,
                file_id: row.get(1)?,
                position_secs: row.get::<_, i64>(2)?.max(0) as u64,
                duration_secs: row.get::<_, i64>(3)?.max(0) as u64,
                updated_at: row.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for item in iter {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn get_playback_position(
        &self,
        hash: &str,
        file_id: i32,
    ) -> Result<Option<PlaybackPosition>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(None);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        ensure_lampa_timeline_table(&conn);
        let mut stmt = conn.prepare(
            "SELECT hash, file_id, position_secs, duration_secs, updated_at
             FROM playback_positions
             WHERE hash = ?1 AND file_id = ?2",
        )?;
        let mut rows = stmt.query(params![hash.trim().to_ascii_lowercase(), file_id.max(1)])?;
        if let Some(row) = rows.next()? {
            return Ok(Some(PlaybackPosition {
                hash: row.get(0)?,
                file_id: row.get(1)?,
                position_secs: row.get::<_, i64>(2)?.max(0) as u64,
                duration_secs: row.get::<_, i64>(3)?.max(0) as u64,
                updated_at: row.get(4)?,
            }));
        }
        Ok(None)
    }

    pub fn upsert_playback_position(&self, pos: &PlaybackPosition) -> Result<(), DbError> {
        if self.is_read_only() {
            return Err(DbError::ReadOnly);
        }
        let Some(arc) = self.conn_arc() else {
            return Err(DbError::ReadOnly);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        ensure_lampa_timeline_table(&conn);
        conn.execute(
            "INSERT INTO playback_positions(hash, file_id, position_secs, duration_secs, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(hash, file_id) DO UPDATE SET
               position_secs = excluded.position_secs,
               duration_secs = excluded.duration_secs,
               updated_at = excluded.updated_at",
            params![
                pos.hash.trim().to_ascii_lowercase(),
                pos.file_id.max(1),
                pos.position_secs as i64,
                pos.duration_secs as i64,
                pos.updated_at,
            ],
        )?;
        Ok(())
    }

    /// Migrates saved playback positions when a series torrent is replaced with a newer hash.
    pub fn migrate_playback_positions(
        &self,
        old_hash: &str,
        new_hash: &str,
        file_id_map: &HashMap<i32, i32>,
    ) -> Result<(), DbError> {
        if self.is_read_only() {
            return Err(DbError::ReadOnly);
        }
        let Some(arc) = self.conn_arc() else {
            return Err(DbError::ReadOnly);
        };
        let old_h = old_hash.trim().to_ascii_lowercase();
        let new_h = new_hash.trim().to_ascii_lowercase();
        if old_h.is_empty() || new_h.is_empty() || old_h == new_h {
            return Ok(());
        }
        let mut conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        ensure_lampa_timeline_table(&conn);
        let existing: Vec<PlaybackPosition> = {
            let mut stmt = conn.prepare(
                "SELECT hash, file_id, position_secs, duration_secs, updated_at
                 FROM playback_positions WHERE hash = ?1",
            )?;
            let iter = stmt.query_map(params![&old_h], |row| {
                Ok(PlaybackPosition {
                    hash: row.get(0)?,
                    file_id: row.get(1)?,
                    position_secs: row.get::<_, i64>(2)?.max(0) as u64,
                    duration_secs: row.get::<_, i64>(3)?.max(0) as u64,
                    updated_at: row.get(4)?,
                })
            })?;
            iter.flatten().collect()
        };
        if existing.is_empty() {
            return Ok(());
        }
        let tx = conn.transaction()?;
        for p in existing {
            let mapped_fid = file_id_map.get(&p.file_id).copied().unwrap_or(p.file_id);
            tx.execute(
                "INSERT INTO playback_positions(hash, file_id, position_secs, duration_secs, updated_at)
                 VALUES(?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(hash, file_id) DO UPDATE SET
                   position_secs = excluded.position_secs,
                   duration_secs = excluded.duration_secs,
                   updated_at = excluded.updated_at",
                params![&new_h, mapped_fid, p.position_secs as i64, p.duration_secs as i64, p.updated_at],
            )?;
        }
        tx.execute("DELETE FROM playback_positions WHERE hash = ?1", params![&old_h])?;
        tx.commit()?;
        Ok(())
    }
}

pub(crate) fn append_lampa_snapshot_sql(conn: &Connection, sql: &mut String) {
    let has_table = |name: &str| -> bool {
        conn.query_row(
            "SELECT COUNT(*) FROM cloud_snap.sqlite_master WHERE type='table' AND name=?1",
            params![name],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
            > 0
    };
    if has_table("lampa_timeline") {
        sql.push_str(
            "DELETE FROM lampa_timeline;
             INSERT INTO lampa_timeline(kind, item_key, payload_json, updated_at)
               SELECT kind, item_key, payload_json, updated_at FROM cloud_snap.lampa_timeline;",
        );
    }
    if has_table("playback_positions") {
        sql.push_str(
            "DELETE FROM playback_positions;
             INSERT INTO playback_positions(hash, file_id, position_secs, duration_secs, updated_at)
               SELECT hash, file_id, position_secs, duration_secs, updated_at FROM cloud_snap.playback_positions;",
        );
    }
}


