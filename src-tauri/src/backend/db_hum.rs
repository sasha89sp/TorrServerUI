//! SQLite WAL persistence for Hum (YouTube Music liked tracks & playback history).

use std::collections::HashSet;

use chrono::Utc;
use rusqlite::{params, Connection};

use crate::backend::db::AppDb;
use crate::backend::hum_ytm::HumTrack;

pub fn ensure_hum_tables(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS asrx_hum_likes (
             video_id TEXT PRIMARY KEY,
             title TEXT NOT NULL,
             artist TEXT NOT NULL,
             album TEXT NOT NULL DEFAULT '',
             duration_sec INTEGER NOT NULL DEFAULT 0,
             cover_url TEXT NOT NULL DEFAULT '',
             source TEXT NOT NULL DEFAULT 'YouTube Music',
             liked_at INTEGER NOT NULL,
             payload_json TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS asrx_hum_history (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             video_id TEXT NOT NULL UNIQUE,
             title TEXT NOT NULL,
             artist TEXT NOT NULL,
             album TEXT NOT NULL DEFAULT '',
             duration_sec INTEGER NOT NULL DEFAULT 0,
             cover_url TEXT NOT NULL DEFAULT '',
             played_at INTEGER NOT NULL,
             payload_json TEXT NOT NULL
         );",
    )
    .map_err(|e| format!("SQLite hum tables init error: {e}"))?;
    Ok(())
}

impl AppDb {
    pub fn hum_get_liked_ids(&self) -> Result<HashSet<String>, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let mut stmt = conn
            .prepare("SELECT video_id FROM asrx_hum_likes")
            .map_err(|e| format!("hum_get_liked_ids prepare: {e}"))?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| format!("hum_get_liked_ids query: {e}"))?;
        let mut out = HashSet::new();
        for id in rows.flatten() {
            if !id.trim().is_empty() {
                out.insert(id);
            }
        }
        Ok(out)
    }

    pub fn hum_toggle_like(&self, track: &HumTrack) -> Result<bool, String> {
        let vid = track.video_id.trim();
        if vid.is_empty() {
            return Err("Некорректный video_id трека".to_string());
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM asrx_hum_likes WHERE video_id = ?1",
                params![vid],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists > 0 {
            conn.execute("DELETE FROM asrx_hum_likes WHERE video_id = ?1", params![vid])
                .map_err(|e| format!("hum_unlike error: {e}"))?;
            Ok(false)
        } else {
            let now = Utc::now().timestamp();
            let mut copy = track.clone();
            copy.liked = true;
            let payload = serde_json::to_string(&copy).unwrap_or_else(|_| "{}".to_string());
            conn.execute(
                "INSERT INTO asrx_hum_likes(video_id, title, artist, album, duration_sec, cover_url, source, liked_at, payload_json)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(video_id) DO UPDATE SET
                   title = excluded.title,
                   artist = excluded.artist,
                   album = excluded.album,
                   duration_sec = excluded.duration_sec,
                   cover_url = excluded.cover_url,
                   liked_at = excluded.liked_at,
                   payload_json = excluded.payload_json",
                params![
                    vid,
                    copy.title,
                    copy.artist,
                    copy.album,
                    copy.duration_sec as i64,
                    copy.cover_url,
                    copy.source,
                    now,
                    payload
                ],
            )
            .map_err(|e| format!("hum_like error: {e}"))?;
            Ok(true)
        }
    }

    pub fn hum_get_liked(&self, limit: usize) -> Result<Vec<HumTrack>, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT video_id, title, artist, album, duration_sec, cover_url, source, payload_json
                 FROM asrx_hum_likes ORDER BY liked_at DESC LIMIT ?1",
            )
            .map_err(|e| format!("hum_get_liked prepare: {e}"))?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 500) as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                ))
            })
            .map_err(|e| format!("hum_get_liked query: {e}"))?;
        let mut out = Vec::new();
        for item in rows.flatten() {
            if let Ok(mut parsed) = serde_json::from_str::<HumTrack>(&item.7) {
                parsed.liked = true;
                out.push(parsed);
            } else {
                out.push(HumTrack::minimal(
                    item.0,
                    item.1,
                    item.2,
                    item.3,
                    item.4.max(0) as u64,
                    item.5,
                    item.6,
                    true,
                ));
            }
        }
        Ok(out)
    }

    pub fn hum_record_play(&self, track: &HumTrack) -> Result<(), String> {
        let vid = track.video_id.trim();
        if vid.is_empty() {
            return Ok(());
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let now = Utc::now().timestamp();
        let payload = serde_json::to_string(track).unwrap_or_else(|_| "{}".to_string());
        conn.execute(
            "INSERT INTO asrx_hum_history(video_id, title, artist, album, duration_sec, cover_url, played_at, payload_json)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(video_id) DO UPDATE SET
               title = excluded.title,
               artist = excluded.artist,
               album = excluded.album,
               duration_sec = excluded.duration_sec,
               cover_url = excluded.cover_url,
               played_at = excluded.played_at,
               payload_json = excluded.payload_json",
            params![
                vid,
                track.title,
                track.artist,
                track.album,
                track.duration_sec as i64,
                track.cover_url,
                now,
                payload
            ],
        )
        .map_err(|e| format!("hum_record_play error: {e}"))?;
        Ok(())
    }

    pub fn hum_get_history(&self, limit: usize) -> Result<Vec<HumTrack>, String> {
        let liked_ids = self.hum_get_liked_ids().unwrap_or_default();
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT video_id, title, artist, album, duration_sec, cover_url, payload_json
                 FROM asrx_hum_history ORDER BY played_at DESC LIMIT ?1",
            )
            .map_err(|e| format!("hum_get_history prepare: {e}"))?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 200) as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                ))
            })
            .map_err(|e| format!("hum_get_history query: {e}"))?;
        let mut out = Vec::new();
        for item in rows.flatten() {
            let is_liked = liked_ids.contains(&item.0);
            if let Ok(mut parsed) = serde_json::from_str::<HumTrack>(&item.6) {
                parsed.liked = is_liked;
                out.push(parsed);
            } else {
                out.push(HumTrack::minimal(
                    item.0,
                    item.1,
                    item.2,
                    item.3,
                    item.4.max(0) as u64,
                    item.5,
                    "YouTube Music".to_string(),
                    is_liked,
                ));
            }
        }
        Ok(out)
    }

    pub fn hum_clear_history(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        conn.execute("DELETE FROM asrx_hum_history", [])
            .map_err(|e| format!("hum_clear_history error: {e}"))?;
        Ok(())
    }
}
