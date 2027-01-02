//! SQLite metadata cache for playlist infohashes (`asrx_playlist_meta`) and
//! playlist assignment timestamps (`playlist_torrents.added_at`).
//! Keeps resolved SQLite items self-contained without adding them into MatriX.

use std::collections::HashMap;

use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::backend::db::AppDb;

pub(crate) fn is_placeholder_desc(raw: &str) -> bool {
    let t = raw.trim();
    if t.is_empty() {
        return true;
    }
    let low = t.to_lowercase();
    low.starts_with("источник:")
        || low.starts_with("загружено напрямую из")
        || low.contains("описание пока не загружено")
        || low.contains("ещё не добавлена в matrix")
        || low.starts_with("rutracker (http")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistMetaRecord {
    pub infohash: String,
    pub title: String,
    #[serde(default)]
    pub year: i64,
    #[serde(default, rename = "type")]
    pub media_type: String,
    #[serde(default)]
    pub studio: String,
    #[serde(default)]
    pub tracker: String,
    #[serde(default)]
    pub quality: String,
    #[serde(default)]
    pub hdr: String,
    #[serde(default)]
    pub size_gb: f64,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub poster_url: Option<String>,
    #[serde(default)]
    pub kp: Option<f64>,
    #[serde(default)]
    pub imdb: Option<f64>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub topic_url: Option<String>,
    #[serde(default)]
    pub kp_id: Option<u64>,
    #[serde(default)]
    pub imdb_id: Option<String>,
}

pub fn ensure_playlist_meta_table(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS asrx_playlist_meta (
            infohash TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            year INTEGER NOT NULL DEFAULT 0,
            media_type TEXT NOT NULL DEFAULT 'Фильм',
            studio TEXT NOT NULL DEFAULT 'Плейлист',
            tracker TEXT NOT NULL DEFAULT 'iTorrents',
            quality TEXT NOT NULL DEFAULT '—',
            hdr TEXT NOT NULL DEFAULT '—',
            size_gb REAL NOT NULL DEFAULT 0,
            files_json TEXT NOT NULL DEFAULT '[]',
            poster_url TEXT NOT NULL DEFAULT '',
            kp REAL,
            imdb REAL,
            description TEXT NOT NULL DEFAULT '',
            source TEXT NOT NULL DEFAULT 'torrent',
            updated_at INTEGER NOT NULL DEFAULT 0,
            topic_url TEXT NOT NULL DEFAULT '',
            kp_id INTEGER,
            imdb_id TEXT NOT NULL DEFAULT ''
        );",
    )
    .map_err(|e| format!("ensure_playlist_meta_table error: {e}"))?;
    // Idempotent migrations for existing databases.
    let _ = conn.execute("ALTER TABLE asrx_playlist_meta ADD COLUMN topic_url TEXT NOT NULL DEFAULT ''", []);
    let _ = conn.execute("ALTER TABLE asrx_playlist_meta ADD COLUMN kp_id INTEGER", []);
    let _ = conn.execute("ALTER TABLE asrx_playlist_meta ADD COLUMN imdb_id TEXT NOT NULL DEFAULT ''", []);
    Ok(())
}

impl AppDb {
    pub fn get_playlist_meta_map(&self) -> Result<HashMap<String, PlaylistMetaRecord>, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT infohash, title, year, media_type, studio, tracker, quality, hdr,
                        size_gb, files_json, poster_url, kp, imdb, description, source,
                        topic_url, kp_id, imdb_id
                 FROM asrx_playlist_meta",
            )
            .map_err(|e| format!("get_playlist_meta_map prepare: {e}"))?;
        let mut out = HashMap::new();
        let rows = stmt
            .query_map([], |r| {
                let files_raw: String = r.get(9)?;
                let files: Vec<String> = serde_json::from_str(&files_raw).unwrap_or_default();
                let poster_raw: String = r.get(10)?;
                let desc_raw: String = r.get(13)?;
                let topic_raw: String = r.get::<_, Option<String>>(15)?.unwrap_or_default();
                let kp_id_raw: Option<i64> = r.get(16)?;
                let imdb_id_raw: String = r.get::<_, Option<String>>(17)?.unwrap_or_default();
                Ok(PlaylistMetaRecord {
                    infohash: r.get::<_, String>(0)?.to_lowercase(),
                    title: r.get(1)?,
                    year: r.get(2)?,
                    media_type: r.get(3)?,
                    studio: r.get(4)?,
                    tracker: r.get(5)?,
                    quality: r.get(6)?,
                    hdr: r.get(7)?,
                    size_gb: r.get(8)?,
                    files,
                    poster_url: if poster_raw.trim().is_empty() { None } else { Some(poster_raw) },
                    kp: r.get(11)?,
                    imdb: r.get(12)?,
                    description: if is_placeholder_desc(&desc_raw) { None } else { Some(desc_raw) },
                    source: r.get(14)?,
                    topic_url: if topic_raw.trim().is_empty() { None } else { Some(topic_raw) },
                    kp_id: kp_id_raw.filter(|&v| v > 0).map(|v| v as u64),
                    imdb_id: if imdb_id_raw.trim().is_empty() { None } else { Some(imdb_id_raw) },
                })
            })
            .map_err(|e| format!("get_playlist_meta_map query: {e}"))?;
        for rec in rows.flatten() {
            out.insert(rec.infohash.clone(), rec);
        }
        Ok(out)
    }

    pub fn upsert_playlist_meta_batch(&self, items: &[PlaylistMetaRecord]) -> Result<usize, String> {
        if items.is_empty() {
            return Ok(0);
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let now = Utc::now().timestamp();
        let tx = conn.unchecked_transaction().map_err(|e| format!("upsert_playlist_meta_batch tx: {e}"))?;
        let mut count = 0usize;
        for item in items {
            let hash = item.infohash.trim().to_lowercase();
            let title = item.title.trim();
            if hash.is_empty() || title.is_empty() {
                continue;
            }
            let files_json = serde_json::to_string(&item.files).unwrap_or_else(|_| "[]".to_string());
            let poster = item.poster_url.as_deref().unwrap_or("").trim();
            let desc_raw = item.description.as_deref().unwrap_or("").trim();
            let desc = if is_placeholder_desc(desc_raw) { "" } else { desc_raw };
            let topic = item.topic_url.as_deref().unwrap_or("").trim();
            let kp_id_i64: Option<i64> = item.kp_id.filter(|&v| v > 0).map(|v| v as i64);
            let imdb_id = item.imdb_id.as_deref().unwrap_or("").trim();
            tx.execute(
                "INSERT INTO asrx_playlist_meta(
                    infohash, title, year, media_type, studio, tracker, quality, hdr,
                    size_gb, files_json, poster_url, kp, imdb, description, source, updated_at,
                    topic_url, kp_id, imdb_id
                 ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)
                 ON CONFLICT(infohash) DO UPDATE SET
                    title = CASE WHEN excluded.title != '' THEN excluded.title ELSE asrx_playlist_meta.title END,
                    year = CASE WHEN excluded.year > 0 THEN excluded.year ELSE asrx_playlist_meta.year END,
                    media_type = CASE WHEN excluded.media_type != '' THEN excluded.media_type ELSE asrx_playlist_meta.media_type END,
                    studio = CASE WHEN excluded.studio != '' THEN excluded.studio ELSE asrx_playlist_meta.studio END,
                    tracker = CASE WHEN excluded.tracker != '' THEN excluded.tracker ELSE asrx_playlist_meta.tracker END,
                    quality = CASE WHEN excluded.quality != '' AND excluded.quality != '—' THEN excluded.quality ELSE asrx_playlist_meta.quality END,
                    hdr = CASE WHEN excluded.hdr != '' AND excluded.hdr != '—' THEN excluded.hdr ELSE asrx_playlist_meta.hdr END,
                    size_gb = CASE WHEN excluded.size_gb > 0 THEN excluded.size_gb ELSE asrx_playlist_meta.size_gb END,
                    files_json = CASE WHEN excluded.files_json != '[]' THEN excluded.files_json ELSE asrx_playlist_meta.files_json END,
                    poster_url = CASE WHEN excluded.poster_url != '' THEN excluded.poster_url ELSE asrx_playlist_meta.poster_url END,
                    kp = COALESCE(excluded.kp, asrx_playlist_meta.kp),
                    imdb = COALESCE(excluded.imdb, asrx_playlist_meta.imdb),
                    description = CASE WHEN excluded.description != '' THEN excluded.description ELSE asrx_playlist_meta.description END,
                    source = CASE WHEN excluded.source != '' THEN excluded.source ELSE asrx_playlist_meta.source END,
                    updated_at = excluded.updated_at,
                    topic_url = CASE WHEN excluded.topic_url != '' THEN excluded.topic_url ELSE asrx_playlist_meta.topic_url END,
                    kp_id = COALESCE(excluded.kp_id, asrx_playlist_meta.kp_id),
                    imdb_id = CASE WHEN excluded.imdb_id != '' THEN excluded.imdb_id ELSE asrx_playlist_meta.imdb_id END",
                params![
                    hash,
                    title,
                    item.year,
                    if item.media_type.is_empty() { "Фильм" } else { &item.media_type },
                    if item.studio.is_empty() { "Плейлист" } else { &item.studio },
                    if item.tracker.is_empty() { "iTorrents" } else { &item.tracker },
                    if item.quality.is_empty() { "—" } else { &item.quality },
                    if item.hdr.is_empty() { "—" } else { &item.hdr },
                    item.size_gb,
                    files_json,
                    poster,
                    item.kp,
                    item.imdb,
                    desc,
                    item.source,
                    now,
                    topic,
                    kp_id_i64,
                    imdb_id,
                ],
            )
            .map_err(|e| format!("upsert_playlist_meta_batch error: {e}"))?;
            count += 1;
        }
        tx.commit().map_err(|e| format!("upsert_playlist_meta_batch commit: {e}"))?;
        Ok(count)
    }

    pub fn list_playlist_link_dates(&self) -> HashMap<String, i64> {
        let mut out = HashMap::new();
        let Ok(conn) = self.conn.lock() else {
            return out;
        };
        if let Ok(mut stmt) = conn.prepare(
            "SELECT torrent_hash, MAX(added_at) FROM playlist_torrents GROUP BY torrent_hash",
        ) {
            if let Ok(iter) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            }) {
                for (h, ts) in iter.flatten() {
                    out.insert(h.trim().to_lowercase(), ts);
                }
            }
        }
        out
    }

    pub fn export_playlist_meta_for_ui(&self) -> Result<HashMap<String, Value>, String> {
        let map = self.get_playlist_meta_map()?;
        let mut out = HashMap::with_capacity(map.len());
        for (hash, rec) in map {
            let poster_code: String = rec
                .title
                .chars()
                .filter(|c| c.is_alphanumeric())
                .take(2)
                .collect::<String>()
                .to_uppercase();
            out.insert(
                hash,
                json!({
                    "title": rec.title,
                    "year": rec.year,
                    "type": rec.media_type,
                    "studio": rec.studio,
                    "quality": rec.quality,
                    "hdr": rec.hdr,
                    "size_gb": rec.size_gb,
                    "files": rec.files,
                    "poster_url": rec.poster_url,
                    "poster_code": if poster_code.is_empty() { "PL" } else { poster_code.as_str() },
                    "poster_tint": "148, 163, 184",
                    "kp": rec.kp,
                    "imdb": rec.imdb,
                    "tracker": rec.tracker,
                    "description": rec.description,
                    "topic_url": rec.topic_url,
                    "kp_id": rec.kp_id,
                    "imdb_id": rec.imdb_id,
                }),
            );
        }
        Ok(out)
    }
}
