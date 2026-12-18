use chrono::Utc;
use rusqlite::{params, Connection};
use torrserver_core::{MusicTasteEntry, MusicTrack};

use crate::db::{AppDatabase, DbError};
pub use crate::db_music_sync::{MusicSyncBundle, MusicSyncTrack};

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
            reason_label TEXT NOT NULL DEFAULT '',
            duration_ms INTEGER NOT NULL DEFAULT 0,
            audio_format TEXT NOT NULL DEFAULT '',
            bitrate_kbps INTEGER NOT NULL DEFAULT 0,
            sample_rate_hz INTEGER NOT NULL DEFAULT 0,
            bit_depth INTEGER NOT NULL DEFAULT 0,
            replay_gain_db REAL,
            album TEXT NOT NULL DEFAULT '',
            stream_url TEXT NOT NULL DEFAULT '',
            source_provider TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE IF NOT EXISTS music_pinned_playlists (
            id TEXT PRIMARY KEY,
            query TEXT NOT NULL,
            format_index INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_music_tracks_played ON music_tracks(played_at DESC);
        CREATE INDEX IF NOT EXISTS idx_music_tracks_liked ON music_tracks(liked);",
    )?;
    // Idempotent schema migrations for existing app_data.db databases.
    let alter_stmts = [
        "ALTER TABLE music_tracks ADD COLUMN duration_ms INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE music_tracks ADD COLUMN audio_format TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE music_tracks ADD COLUMN bitrate_kbps INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE music_tracks ADD COLUMN sample_rate_hz INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE music_tracks ADD COLUMN bit_depth INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE music_tracks ADD COLUMN replay_gain_db REAL",
        "ALTER TABLE music_tracks ADD COLUMN album TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE music_tracks ADD COLUMN stream_url TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE music_tracks ADD COLUMN source_provider TEXT NOT NULL DEFAULT ''",
    ];
    for stmt in alter_stmts {
        let _ = conn.execute(stmt, []);
    }
    crate::db_music_custom::ensure_custom_music_playlist_tables(conn)?;
    Ok(())
}

pub(crate) const TRACK_SELECT_COLS: &str = "id, title, artist, genre, torrent_hash, torrent_title, file_id, file_name,
    file_size, magnet, cover_url, liked, disliked, saved_path, played_at, reason_label,
    duration_ms, audio_format, bitrate_kbps, sample_rate_hz, bit_depth, replay_gain_db,
    album, stream_url, source_provider";

/// Applies a gentle 30-day half-life decay so old likes gradually fade when user's taste shifts.
fn effective_taste_score(entry: &MusicTasteEntry, now_ts: i64) -> f32 {
    if entry.updated_at <= 0 || now_ts <= entry.updated_at {
        return entry.weight;
    }
    let age_days = ((now_ts - entry.updated_at) as f32) / 86_400.0;
    let decay = 0.5_f32.powf((age_days / 30.0).min(4.0));
    entry.weight * decay
}

impl AppDatabase {
    pub fn list_music_tastes(&self) -> Result<Vec<MusicTasteEntry>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT tag, weight, updated_at FROM music_tastes ORDER BY updated_at DESC, weight DESC LIMIT 96",
        )?;
        let mut rows = stmt
            .query_map([], |r| {
                Ok(MusicTasteEntry {
                    tag: r.get(0)?,
                    weight: r.get::<_, f64>(1)? as f32,
                    updated_at: r.get(2)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let now = Utc::now().timestamp();
        rows.sort_by(|a, b| {
            let sa = effective_taste_score(a, now);
            let sb = effective_taste_score(b, now);
            sb.partial_cmp(&sa)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        });
        rows.truncate(64);
        Ok(rows)
    }

    pub fn list_liked_artist_names(&self, limit: usize) -> Result<Vec<String>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();

        // 1. Artists from recently liked tracks.
        let mut stmt = conn.prepare(
            "SELECT artist FROM music_tracks
             WHERE liked = 1 AND disliked = 0 AND artist != ''
             ORDER BY played_at DESC LIMIT 40",
        )?;
        let liked_rows = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        for artist in liked_rows {
            let clean = artist.trim();
            if clean.len() < 2 || clean == "Неизвестный исполнитель" {
                continue;
            }
            let key = clean.to_lowercase();
            if seen.insert(key) {
                out.push(clean.to_string());
                if out.len() >= limit {
                    return Ok(out);
                }
            }
        }

        // 2. High-weight artist:* taste entries.
        let mut tstmt = conn.prepare(
            "SELECT tag FROM music_tastes
             WHERE tag LIKE 'artist:%' AND weight > 0.5
             ORDER BY weight DESC, updated_at DESC LIMIT 30",
        )?;
        let taste_rows = tstmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        for tag in taste_rows {
            let clean = tag.trim_start_matches("artist:").trim();
            if clean.len() < 2 {
                continue;
            }
            let key = clean.to_lowercase();
            if seen.insert(key) {
                out.push(clean.to_string());
                if out.len() >= limit {
                    break;
                }
            }
        }
        Ok(out)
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
                file_size, magnet, cover_url, liked, disliked, saved_path, played_at, reason_label,
                duration_ms, audio_format, bitrate_kbps, sample_rate_hz, bit_depth, replay_gain_db,
                album, stream_url, source_provider
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                artist = excluded.artist,
                genre = CASE WHEN excluded.genre != '' THEN excluded.genre ELSE music_tracks.genre END,
                cover_url = CASE WHEN excluded.cover_url != '' THEN excluded.cover_url ELSE music_tracks.cover_url END,
                liked = CASE WHEN excluded.liked != 0 THEN 1 ELSE music_tracks.liked END,
                disliked = CASE WHEN excluded.disliked != 0 THEN 1 ELSE music_tracks.disliked END,
                saved_path = CASE WHEN excluded.saved_path != '' THEN excluded.saved_path ELSE music_tracks.saved_path END,
                played_at = MAX(music_tracks.played_at, excluded.played_at),
                reason_label = excluded.reason_label,
                duration_ms = CASE WHEN excluded.duration_ms > 0 THEN excluded.duration_ms ELSE music_tracks.duration_ms END,
                audio_format = CASE WHEN excluded.audio_format != '' THEN excluded.audio_format ELSE music_tracks.audio_format END,
                bitrate_kbps = CASE WHEN excluded.bitrate_kbps > 0 THEN excluded.bitrate_kbps ELSE music_tracks.bitrate_kbps END,
                sample_rate_hz = CASE WHEN excluded.sample_rate_hz > 0 THEN excluded.sample_rate_hz ELSE music_tracks.sample_rate_hz END,
                bit_depth = CASE WHEN excluded.bit_depth > 0 THEN excluded.bit_depth ELSE music_tracks.bit_depth END,
                replay_gain_db = COALESCE(excluded.replay_gain_db, music_tracks.replay_gain_db),
                album = CASE WHEN excluded.album != '' THEN excluded.album ELSE music_tracks.album END,
                stream_url = CASE WHEN excluded.stream_url != '' THEN excluded.stream_url ELSE music_tracks.stream_url END,
                source_provider = CASE WHEN excluded.source_provider != '' THEN excluded.source_provider ELSE music_tracks.source_provider END",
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
                track.duration_ms as i64,
                track.audio_format,
                track.bitrate_kbps as i64,
                track.sample_rate_hz as i64,
                track.bit_depth as i64,
                track.replay_gain_db.map(|v| v as f64),
                track.album,
                track.stream_url,
                track.source_provider,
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
        let sql = format!("SELECT {TRACK_SELECT_COLS} FROM music_tracks WHERE id = ?1");
        let mut stmt = conn.prepare(&sql)?;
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
        let sql = format!(
            "SELECT {TRACK_SELECT_COLS} FROM music_tracks
             WHERE disliked = 0 AND (liked = 1 OR saved_path != '')
             ORDER BY played_at DESC LIMIT 300"
        );
        let mut stmt = conn.prepare(&sql)?;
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

pub(crate) fn map_music_track_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<MusicTrack> {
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
        duration_ms: r.get::<_, i64>(16).unwrap_or(0).max(0) as u64,
        audio_format: r.get::<_, String>(17).unwrap_or_default(),
        bitrate_kbps: r.get::<_, i64>(18).unwrap_or(0).max(0) as u32,
        sample_rate_hz: r.get::<_, i64>(19).unwrap_or(0).max(0) as u32,
        bit_depth: r.get::<_, i64>(20).unwrap_or(0).clamp(0, 64) as u8,
        replay_gain_db: r.get::<_, Option<f64>>(21).unwrap_or(None).map(|v| v as f32),
        album: r.get::<_, String>(22).unwrap_or_default(),
        stream_url: r.get::<_, String>(23).unwrap_or_default(),
        source_provider: r.get::<_, String>(24).unwrap_or_default(),
    })
}
