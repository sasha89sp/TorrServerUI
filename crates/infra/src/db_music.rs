use rusqlite::{params, Connection};
use torrserver_core::{MusicTasteEntry, MusicTrack};

use crate::db::{AppDatabase, DbError};

pub fn ensure_music_tables(conn: &Connection) -> Result<(), DbError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS music_tastes (
            tag TEXT PRIMARY KEY,
            weight REAL NOT NULL DEFAULT 0.0,
            updated_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS music_tracks (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            artist TEXT NOT NULL,
            genre TEXT NOT NULL DEFAULT '',
            torrent_hash TEXT NOT NULL DEFAULT '',
            torrent_title TEXT NOT NULL DEFAULT '',
            file_id INTEGER NOT NULL DEFAULT 1,
            file_name TEXT NOT NULL DEFAULT '',
            file_size INTEGER NOT NULL DEFAULT 0,
            magnet TEXT NOT NULL DEFAULT '',
            cover_url TEXT NOT NULL DEFAULT '',
            liked INTEGER NOT NULL DEFAULT 0,
            disliked INTEGER NOT NULL DEFAULT 0,
            saved_path TEXT NOT NULL DEFAULT '',
            played_at INTEGER NOT NULL DEFAULT 0,
            reason_label TEXT NOT NULL DEFAULT ''
        );
        CREATE INDEX IF NOT EXISTS idx_music_tracks_played ON music_tracks(played_at DESC);
        CREATE INDEX IF NOT EXISTS idx_music_tracks_liked ON music_tracks(liked);",
    )?;
    Ok(())
}

impl AppDatabase {
    pub fn list_music_tastes(&self) -> Result<Vec<MusicTasteEntry>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT tag, weight FROM music_tastes ORDER BY weight DESC, updated_at DESC LIMIT 64",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(MusicTasteEntry {
                    tag: r.get(0)?,
                    weight: r.get::<_, f64>(1)? as f32,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn adjust_music_taste(&self, tag: &str, delta: f32, now: i64) -> Result<(), DbError> {
        if self.is_read_only() {
            return Ok(());
        }
        let clean = tag.trim();
        if clean.is_empty() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "INSERT INTO music_tastes (tag, weight, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(tag) DO UPDATE SET
               weight = MAX(-20.0, MIN(50.0, music_tastes.weight + excluded.weight)),
               updated_at = excluded.updated_at",
            params![clean, delta as f64, now],
        )?;
        Ok(())
    }

    pub fn clear_music_tastes(&self) -> Result<(), DbError> {
        if self.is_read_only() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute("DELETE FROM music_tastes", [])?;
        Ok(())
    }

    pub fn upsert_music_track(&self, track: &MusicTrack) -> Result<(), DbError> {
        if self.is_read_only() || track.id.trim().is_empty() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "INSERT INTO music_tracks (
                id, title, artist, genre, torrent_hash, torrent_title, file_id, file_name,
                file_size, magnet, cover_url, liked, disliked, saved_path, played_at, reason_label
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                artist = excluded.artist,
                genre = excluded.genre,
                cover_url = CASE WHEN excluded.cover_url != '' THEN excluded.cover_url ELSE music_tracks.cover_url END,
                liked = CASE WHEN excluded.liked != 0 THEN 1 ELSE music_tracks.liked END,
                disliked = CASE WHEN excluded.disliked != 0 THEN 1 ELSE music_tracks.disliked END,
                saved_path = CASE WHEN excluded.saved_path != '' THEN excluded.saved_path ELSE music_tracks.saved_path END,
                played_at = MAX(music_tracks.played_at, excluded.played_at),
                reason_label = excluded.reason_label",
            params![
                track.id,
                track.title,
                track.artist,
                track.genre,
                track.torrent_hash,
                track.torrent_title,
                track.file_id,
                track.file_name,
                track.file_size as i64,
                track.magnet,
                track.cover_url,
                if track.liked { 1i32 } else { 0i32 },
                if track.disliked { 1i32 } else { 0i32 },
                track.saved_path,
                track.played_at,
                track.reason_label,
            ],
        )?;
        Ok(())
    }

    pub fn set_music_track_liked(&self, id: &str, liked: bool) -> Result<(), DbError> {
        if self.is_read_only() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "UPDATE music_tracks SET liked = ?2, disliked = CASE WHEN ?2 = 1 THEN 0 ELSE disliked END WHERE id = ?1",
            params![id, if liked { 1i32 } else { 0i32 }],
        )?;
        Ok(())
    }

    pub fn set_music_track_disliked(&self, id: &str, disliked: bool) -> Result<(), DbError> {
        if self.is_read_only() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "UPDATE music_tracks SET disliked = ?2, liked = CASE WHEN ?2 = 1 THEN 0 ELSE liked END WHERE id = ?1",
            params![id, if disliked { 1i32 } else { 0i32 }],
        )?;
        Ok(())
    }

    pub fn set_music_track_saved_path(&self, id: &str, saved_path: &str) -> Result<(), DbError> {
        if self.is_read_only() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "UPDATE music_tracks SET saved_path = ?2 WHERE id = ?1",
            params![id, saved_path],
        )?;
        Ok(())
    }

    pub fn get_music_track(&self, id: &str) -> Result<Option<MusicTrack>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(None);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT id, title, artist, genre, torrent_hash, torrent_title, file_id, file_name,
                    file_size, magnet, cover_url, liked, disliked, saved_path, played_at, reason_label
             FROM music_tracks WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], map_music_track_row)?;
        match rows.next() {
            Some(Ok(t)) => Ok(Some(t)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    pub fn list_music_library(&self) -> Result<Vec<MusicTrack>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT id, title, artist, genre, torrent_hash, torrent_title, file_id, file_name,
                    file_size, magnet, cover_url, liked, disliked, saved_path, played_at, reason_label
             FROM music_tracks
             WHERE disliked = 0 AND (liked = 1 OR saved_path != '')
             ORDER BY played_at DESC
             LIMIT 300",
        )?;
        let rows = stmt
            .query_map([], map_music_track_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn list_disliked_music_keys(&self) -> Result<Vec<(String, String, String)>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt =
            conn.prepare("SELECT id, artist, title FROM music_tracks WHERE disliked = 1")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn list_recent_music_keys(&self, limit: i64) -> Result<Vec<(String, String, String)>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT id, artist, title FROM music_tracks
             WHERE played_at > 0
             ORDER BY played_at DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn clear_music_play_history(&self) -> Result<(), DbError> {
        if self.is_read_only() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "DELETE FROM music_tracks WHERE liked = 0 AND saved_path = ''",
            [],
        )?;
        conn.execute("UPDATE music_tracks SET played_at = 0", [])?;
        Ok(())
    }
}

fn map_music_track_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<MusicTrack> {
    Ok(MusicTrack {
        id: r.get(0)?,
        title: r.get(1)?,
        artist: r.get(2)?,
        genre: r.get(3)?,
        torrent_hash: r.get(4)?,
        torrent_title: r.get(5)?,
        file_id: r.get(6)?,
        file_name: r.get(7)?,
        file_size: r.get::<_, i64>(8)?.max(0) as u64,
        magnet: r.get(9)?,
        cover_url: r.get(10)?,
        liked: r.get::<_, i32>(11)? != 0,
        disliked: r.get::<_, i32>(12)? != 0,
        saved_path: r.get(13)?,
        played_at: r.get(14)?,
        reason_label: r.get(15)?,
    })
}
