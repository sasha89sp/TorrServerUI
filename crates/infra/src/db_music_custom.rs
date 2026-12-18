use chrono::Utc;
use rusqlite::{params, Connection};
use torrserver_core::{CustomMusicPlaylist, MusicTrack};

use crate::db::{AppDatabase, DbError};

pub fn ensure_custom_music_playlist_tables(conn: &Connection) -> Result<(), DbError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS music_custom_playlists (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            source_url TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS music_custom_playlist_tracks (
            playlist_id TEXT NOT NULL,
            track_id TEXT NOT NULL,
            position INTEGER NOT NULL DEFAULT 0,
            added_at INTEGER NOT NULL DEFAULT 0,
            track_json TEXT NOT NULL,
            PRIMARY KEY (playlist_id, track_id)
        );
        CREATE INDEX IF NOT EXISTS idx_mcpt_playlist_pos
            ON music_custom_playlist_tracks(playlist_id, position ASC);",
    )?;
    Ok(())
}

impl AppDatabase {
    pub fn list_custom_music_playlists(&self) -> Result<Vec<CustomMusicPlaylist>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT p.id, p.name, p.source_url, p.created_at, p.updated_at,
                    (SELECT COUNT(*) FROM music_custom_playlist_tracks t WHERE t.playlist_id = p.id)
             FROM music_custom_playlists p
             ORDER BY p.updated_at DESC, p.created_at DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                let cnt: i64 = r.get(5)?;
                Ok(CustomMusicPlaylist {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    source_url: r.get(2)?,
                    created_at: r.get(3)?,
                    updated_at: r.get(4)?,
                    track_count: cnt.max(0) as usize,
                })
            })?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    }

    pub fn create_custom_music_playlist(
        &self,
        id: &str,
        name: &str,
        source_url: &str,
    ) -> Result<(), DbError> {
        if self.is_read_only() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let now = Utc::now().timestamp();
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "INSERT INTO music_custom_playlists (id, name, source_url, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, source_url = excluded.source_url, updated_at = excluded.updated_at",
            params![id, name.trim(), source_url.trim(), now],
        )?;
        Ok(())
    }

    pub fn rename_custom_music_playlist(&self, id: &str, new_name: &str) -> Result<(), DbError> {
        if self.is_read_only() || new_name.trim().is_empty() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let now = Utc::now().timestamp();
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "UPDATE music_custom_playlists SET name = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, new_name.trim(), now],
        )?;
        Ok(())
    }

    pub fn delete_custom_music_playlist(&self, id: &str) -> Result<(), DbError> {
        if self.is_read_only() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let mut conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM music_custom_playlist_tracks WHERE playlist_id = ?1",
            params![id],
        )?;
        tx.execute("DELETE FROM music_custom_playlists WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_custom_playlist_tracks(
        &self,
        playlist_id: &str,
    ) -> Result<Vec<MusicTrack>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT track_json FROM music_custom_playlist_tracks
             WHERE playlist_id = ?1
             ORDER BY position ASC, added_at ASC",
        )?;
        let rows = stmt
            .query_map(params![playlist_id], |r| r.get::<_, String>(0))?
            .filter_map(Result::ok)
            .filter_map(|json| serde_json::from_str::<MusicTrack>(&json).ok())
            .collect();
        Ok(rows)
    }

    pub fn add_track_to_custom_playlist(
        &self,
        playlist_id: &str,
        track: &MusicTrack,
    ) -> Result<(), DbError> {
        if self.is_read_only() || playlist_id.trim().is_empty() || track.id.trim().is_empty() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let now = Utc::now().timestamp();
        let json = serde_json::to_string(track).unwrap_or_default();
        if json.is_empty() {
            return Ok(());
        }
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let next_pos: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(position), -1) + 1 FROM music_custom_playlist_tracks WHERE playlist_id = ?1",
                params![playlist_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        conn.execute(
            "INSERT INTO music_custom_playlist_tracks (playlist_id, track_id, position, added_at, track_json)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(playlist_id, track_id) DO UPDATE SET track_json = excluded.track_json",
            params![playlist_id, track.id, next_pos, now, json],
        )?;
        let _ = conn.execute(
            "UPDATE music_custom_playlists SET updated_at = ?2 WHERE id = ?1",
            params![playlist_id, now],
        );
        Ok(())
    }

    pub fn remove_track_from_custom_playlist(
        &self,
        playlist_id: &str,
        track_id: &str,
    ) -> Result<(), DbError> {
        if self.is_read_only() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let now = Utc::now().timestamp();
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "DELETE FROM music_custom_playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
            params![playlist_id, track_id],
        )?;
        let _ = conn.execute(
            "UPDATE music_custom_playlists SET updated_at = ?2 WHERE id = ?1",
            params![playlist_id, now],
        );
        Ok(())
    }

    pub fn move_custom_playlist_track(
        &self,
        playlist_id: &str,
        track_id: &str,
        delta: i32,
    ) -> Result<(), DbError> {
        if self.is_read_only() || delta == 0 {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let mut conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut ids: Vec<String> = {
            let mut stmt = conn.prepare(
                "SELECT track_id FROM music_custom_playlist_tracks
                 WHERE playlist_id = ?1
                 ORDER BY position ASC, added_at ASC",
            )?;
            let out: Vec<String> = stmt
                .query_map(params![playlist_id], |r| r.get(0))?
                .filter_map(Result::ok)
                .collect();
            out
        };
        let Some(idx) = ids.iter().position(|x| x == track_id) else {
            return Ok(());
        };
        let target = if delta < 0 {
            idx.saturating_sub(1)
        } else {
            (idx + 1).min(ids.len().saturating_sub(1))
        };
        if target == idx {
            return Ok(());
        }
        ids.swap(idx, target);
        let tx = conn.transaction()?;
        for (pos, tid) in ids.iter().enumerate() {
            tx.execute(
                "UPDATE music_custom_playlist_tracks SET position = ?3
                 WHERE playlist_id = ?1 AND track_id = ?2",
                params![playlist_id, tid, pos as i64],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}
