//! Local SQLite taste profile for «Моя волна» (likes, dislikes, plays, completes, quick skips).
//! Powers Yandex-Wave-style familiarity weighting without any cloud account.

use std::collections::{HashMap, HashSet};

use chrono::Utc;
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::backend::db::DbHandle;

const RECENT_COOLDOWN_SECS: i64 = 18 * 3600;

#[derive(Debug, Clone, Default)]
pub struct MusicTasteSnapshot {
    pub liked_keys: HashSet<String>,
    pub disliked_keys: HashSet<String>,
    pub recent_keys: HashSet<String>,
    pub artist_scores: HashMap<String, i32>,
    pub top_artists: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct MusicTasteSummary {
    pub liked_count: usize,
    pub disliked_count: usize,
    pub plays_count: i64,
    pub completes_count: i64,
    pub skips_count: i64,
    pub top_artists: Vec<String>,
}

fn norm_key(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn ensure_music_taste_table(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS music_taste_tracks (
            track_key TEXT PRIMARY KEY,
            artist TEXT NOT NULL DEFAULT '',
            artist_key TEXT NOT NULL DEFAULT '',
            title TEXT NOT NULL DEFAULT '',
            source TEXT NOT NULL DEFAULT '',
            likes INTEGER NOT NULL DEFAULT 0,
            dislikes INTEGER NOT NULL DEFAULT 0,
            plays INTEGER NOT NULL DEFAULT 0,
            completes INTEGER NOT NULL DEFAULT 0,
            skips INTEGER NOT NULL DEFAULT 0,
            last_played_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_music_taste_artist
            ON music_taste_tracks(artist_key);
        CREATE INDEX IF NOT EXISTS idx_music_taste_played
            ON music_taste_tracks(last_played_at);",
    )
    .map_err(|e| format!("ensure_music_taste_table error: {e}"))
}

impl DbHandle {
    pub fn record_music_feedback(
        &self,
        track_key: &str,
        artist: &str,
        title: &str,
        source: &str,
        action: &str,
    ) -> Result<(), String> {
        let tk = if track_key.trim().is_empty() {
            format!("{}|{}", norm_key(artist), norm_key(title))
        } else {
            track_key.trim().to_lowercase()
        };
        if tk.is_empty() || tk == "|" {
            return Ok(());
        }
        let ak = norm_key(artist);
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        ensure_music_taste_table(&conn)?;
        conn.execute(
            "INSERT OR IGNORE INTO music_taste_tracks(track_key, artist, artist_key, title, source)
             VALUES(?1, ?2, ?3, ?4, ?5)",
            params![tk, artist.trim(), ak, title.trim(), source.trim()],
        )
        .map_err(|e| format!("record_music_feedback insert: {e}"))?;

        match action.trim().to_ascii_lowercase().as_str() {
            "like" => {
                conn.execute(
                    "UPDATE music_taste_tracks SET likes = 1, dislikes = 0, artist = ?2, artist_key = ?3, title = ?4 WHERE track_key = ?1",
                    params![tk, artist.trim(), ak, title.trim()],
                )
            }
            "unlike" => {
                conn.execute(
                    "UPDATE music_taste_tracks SET likes = 0 WHERE track_key = ?1",
                    params![tk],
                )
            }
            "dislike" => {
                conn.execute(
                    "UPDATE music_taste_tracks SET dislikes = 1, likes = 0, last_played_at = ?2 WHERE track_key = ?1",
                    params![tk, now],
                )
            }
            "undislike" => {
                conn.execute(
                    "UPDATE music_taste_tracks SET dislikes = 0 WHERE track_key = ?1",
                    params![tk],
                )
            }
            "play" => {
                conn.execute(
                    "UPDATE music_taste_tracks SET plays = plays + 1, last_played_at = ?2 WHERE track_key = ?1",
                    params![tk, now],
                )
            }
            "complete" => {
                conn.execute(
                    "UPDATE music_taste_tracks SET completes = completes + 1, last_played_at = ?2 WHERE track_key = ?1",
                    params![tk, now],
                )
            }
            "skip" => {
                conn.execute(
                    "UPDATE music_taste_tracks SET skips = skips + 1, last_played_at = ?2 WHERE track_key = ?1",
                    params![tk, now],
                )
            }
            _ => return Ok(()),
        }
        .map_err(|e| format!("record_music_feedback update: {e}"))?;
        Ok(())
    }

    pub fn get_music_taste_snapshot(&self) -> MusicTasteSnapshot {
        let Ok(conn) = self.conn.lock() else {
            return MusicTasteSnapshot::default();
        };
        if ensure_music_taste_table(&conn).is_err() {
            return MusicTasteSnapshot::default();
        }
        let now = Utc::now().timestamp();
        let mut out = MusicTasteSnapshot::default();
        let mut artist_display: HashMap<String, String> = HashMap::new();
        let Ok(mut stmt) = conn.prepare(
            "SELECT track_key, artist, artist_key, likes, dislikes, plays, completes, skips, last_played_at
             FROM music_taste_tracks",
        ) else {
            return out;
        };
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, i64>(7)?,
                r.get::<_, i64>(8)?,
            ))
        });
        if let Ok(iter) = rows {
            for item in iter.flatten() {
                let (tk, artist, ak, likes, dislikes, plays, completes, skips, last_at) = item;
                if likes > 0 {
                    out.liked_keys.insert(tk.clone());
                }
                if dislikes > 0 {
                    out.disliked_keys.insert(tk.clone());
                }
                if last_at > 0 && now - last_at < RECENT_COOLDOWN_SECS {
                    out.recent_keys.insert(tk);
                }
                if !ak.is_empty() && ak != "hitmotop" && ak != "sefon" && ak != "drivemusic" {
                    let delta: i32 = (likes as i32) * 3
                        + (completes.min(10) as i32) * 2
                        + (plays.min(5) as i32)
                        - (skips.min(8) as i32) * 2
                        - (dislikes as i32) * 10;
                    *out.artist_scores.entry(ak.clone()).or_insert(0) += delta;
                    if !artist.trim().is_empty() {
                        artist_display.entry(ak).or_insert_with(|| artist.trim().to_string());
                    }
                }
            }
        }
        let mut ranked: Vec<(String, i32)> = out
            .artist_scores
            .iter()
            .filter(|(_, s)| **s > 0)
            .map(|(k, s)| (k.clone(), *s))
            .collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1));
        out.top_artists = ranked
            .into_iter()
            .take(6)
            .filter_map(|(k, _)| artist_display.remove(&k))
            .collect();
        out
    }

    pub fn get_music_taste_summary(&self) -> MusicTasteSummary {
        let snap = self.get_music_taste_snapshot();
        let Ok(conn) = self.conn.lock() else {
            return MusicTasteSummary::default();
        };
        let _ = ensure_music_taste_table(&conn);
        let (plays, completes, skips): (i64, i64, i64) = conn
            .query_row(
                "SELECT COALESCE(SUM(plays),0), COALESCE(SUM(completes),0), COALESCE(SUM(skips),0)
                 FROM music_taste_tracks",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap_or((0, 0, 0));
        MusicTasteSummary {
            liked_count: snap.liked_keys.len(),
            disliked_count: snap.disliked_keys.len(),
            plays_count: plays,
            completes_count: completes,
            skips_count: skips,
            top_artists: snap.top_artists,
        }
    }
}
