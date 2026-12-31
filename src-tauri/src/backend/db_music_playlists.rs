//! Dedicated SQLite CRUD for music custom playlists (`music_custom_playlists` +
//! `music_custom_playlist_tracks`), completely isolated from movie/MatriX playlists.

use std::collections::HashMap;

use chrono::Utc;
use rusqlite::params;
use serde_json::Value;

use crate::backend::db::AppDb;
use crate::backend::db_playlists::{ensure_playlist_tables, MusicPlaylistRecord, MUSIC_FAVORITES_ID};

fn make_music_playlist_id(name: &str) -> String {
    let mut slug = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if (c.is_whitespace() || c == '-' || c == '_') && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let clean = slug.trim_matches('-');
    let ts = Utc::now().timestamp_millis();
    if clean.is_empty() {
        format!("mpl-{ts}")
    } else {
        let prefix: String = clean.chars().take(28).collect();
        format!("mpl-{prefix}-{}", ts % 100_000)
    }
}

impl AppDb {
    pub fn create_music_playlist(&self, name: &str) -> Result<MusicPlaylistRecord, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Название музыкального плейлиста не может быть пустым".to_string());
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        ensure_playlist_tables(&conn)?;
        let exists: Option<String> = conn
            .query_row(
                "SELECT id FROM music_custom_playlists WHERE LOWER(TRIM(name)) = LOWER(TRIM(?1)) LIMIT 1",
                params![trimmed],
                |r| r.get(0),
            )
            .ok();
        if exists.is_some() {
            return Err(format!("Музыкальный плейлист «{trimmed}» уже существует"));
        }
        let now = Utc::now().timestamp();
        let id = make_music_playlist_id(trimmed);
        conn.execute(
            "INSERT INTO music_custom_playlists(id, name, source_url, created_at, updated_at)
             VALUES(?1, ?2, '', ?3, ?3)",
            params![id, trimmed, now],
        )
        .map_err(|e| format!("create_music_playlist error: {e}"))?;
        Ok(MusicPlaylistRecord {
            id,
            name: trimmed.to_string(),
            source_url: String::new(),
            created_at: now,
            updated_at: now,
            track_count: 0,
        })
    }

    pub fn rename_music_playlist(&self, playlist_id: &str, new_name: &str) -> Result<(), String> {
        if playlist_id.trim() == MUSIC_FAVORITES_ID {
            return Err("Системный плейлист «★ Избранное» нельзя переименовать".to_string());
        }
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err("Название плейлиста не может быть пустым".to_string());
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        ensure_playlist_tables(&conn)?;
        let now = Utc::now().timestamp();
        let dup: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM music_custom_playlists WHERE LOWER(name) = LOWER(?1) AND id != ?2",
                params![trimmed, playlist_id],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if dup > 0 {
            return Err(format!("Плейлист «{trimmed}» уже существует"));
        }
        conn.execute(
            "UPDATE music_custom_playlists SET name = ?1, updated_at = ?2 WHERE id = ?3",
            params![trimmed, now, playlist_id],
        )
        .map_err(|e| format!("rename_music_playlist error: {e}"))?;
        Ok(())
    }

    pub fn delete_music_playlist(&self, playlist_id: &str) -> Result<(), String> {
        if playlist_id.trim() == MUSIC_FAVORITES_ID {
            return Err("Системный плейлист «★ Избранное» нельзя удалить".to_string());
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        ensure_playlist_tables(&conn)?;
        conn.execute(
            "DELETE FROM music_custom_playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
        )
        .map_err(|e| format!("delete_music_playlist tracks: {e}"))?;
        conn.execute(
            "DELETE FROM music_custom_playlists WHERE id = ?1",
            params![playlist_id],
        )
        .map_err(|e| format!("delete_music_playlist error: {e}"))?;
        Ok(())
    }

    pub fn toggle_music_playlist_track(
        &self,
        playlist_id: &str,
        track_id: &str,
        track_json: &str,
        assigned: bool,
    ) -> Result<(), String> {
        let pid = playlist_id.trim();
        let tid = track_id.trim();
        if pid.is_empty() || tid.is_empty() {
            return Err("Не указан плейлист или ID трека".to_string());
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        ensure_playlist_tables(&conn)?;
        let now = Utc::now().timestamp();
        if assigned {
            let next_pos: i64 = conn
                .query_row(
                    "SELECT COALESCE(MAX(position), -1) + 1 FROM music_custom_playlist_tracks WHERE playlist_id = ?1",
                    params![pid],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            conn.execute(
                "INSERT INTO music_custom_playlist_tracks(playlist_id, track_id, position, added_at, track_json)
                 VALUES(?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(playlist_id, track_id) DO UPDATE SET track_json = excluded.track_json",
                params![pid, tid, next_pos, now, track_json],
            )
            .map_err(|e| format!("add music track error: {e}"))?;
        } else {
            conn.execute(
                "DELETE FROM music_custom_playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
                params![pid, tid],
            )
            .map_err(|e| format!("remove music track error: {e}"))?;
        }
        let _ = conn.execute(
            "UPDATE music_custom_playlists SET updated_at = ?2 WHERE id = ?1",
            params![pid, now],
        );
        Ok(())
    }

    pub fn list_music_playlist_tracks(&self, playlist_id: &str) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        ensure_playlist_tables(&conn)?;
        let mut stmt = conn
            .prepare(
                "SELECT track_json FROM music_custom_playlist_tracks
                 WHERE playlist_id = ?1
                 ORDER BY position ASC, added_at DESC",
            )
            .map_err(|e| format!("list_music_playlist_tracks prepare: {e}"))?;
        let iter = stmt
            .query_map(params![playlist_id.trim()], |r| r.get::<_, String>(0))
            .map_err(|e| format!("list_music_playlist_tracks query: {e}"))?;
        let mut out = Vec::new();
        for raw in iter.flatten() {
            let raw: String = raw;
            if let Ok(v) = serde_json::from_str::<Value>(raw.as_str()) {
                out.push(v);
            }
        }
        Ok(out)
    }

    pub fn list_music_playlist_links(&self) -> HashMap<String, Vec<String>> {
        let mut out: HashMap<String, Vec<String>> = HashMap::new();
        let Ok(conn) = self.conn.lock() else {
            return out;
        };
        if ensure_playlist_tables(&conn).is_err() {
            return out;
        }
        let Ok(mut stmt) = conn.prepare(
            "SELECT playlist_id, track_id FROM music_custom_playlist_tracks ORDER BY position ASC",
        ) else {
            return out;
        };
        if let Ok(iter) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
            for (pid, tid) in iter.flatten() {
                out.entry(pid).or_default().push(tid);
            }
        }
        out
    }
}
