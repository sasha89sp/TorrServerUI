//! SQLite metadata cache for Search & Top results (`asrx_search_meta`) with configurable TTL.
//! Caches posters, descriptions, ratings, KP/IMDb IDs, and topic URLs without inflating `asrx_playlist_meta`.

use std::collections::HashMap;

use chrono::Utc;
use rusqlite::{params, Connection};

use crate::backend::db::AppDb;
use crate::backend::db_playlist_meta::PlaylistMetaRecord;

fn build_search_title_key(title: &str, year: i64) -> String {
    let (cleaned, parsed_year) = torrserver_core::clean_media_title(title.trim());
    let base = if cleaned.is_empty() { title.trim() } else { cleaned.as_str() };
    let norm: String = base
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let y = if year > 1900 {
        year
    } else {
        parsed_year.map(i64::from).unwrap_or(0)
    };
    if norm.is_empty() {
        String::new()
    } else {
        format!("{norm}|{y}")
    }
}

pub fn ensure_search_meta_table(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS asrx_search_meta (
            infohash TEXT PRIMARY KEY,
            title_key TEXT NOT NULL DEFAULT '',
            title TEXT NOT NULL,
            year INTEGER NOT NULL DEFAULT 0,
            media_type TEXT NOT NULL DEFAULT 'Фильм',
            poster_url TEXT NOT NULL DEFAULT '',
            kp REAL,
            imdb REAL,
            description TEXT NOT NULL DEFAULT '',
            source TEXT NOT NULL DEFAULT 'search',
            topic_url TEXT NOT NULL DEFAULT '',
            kp_id INTEGER,
            imdb_id TEXT NOT NULL DEFAULT '',
            updated_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_asrx_search_meta_tkey
            ON asrx_search_meta(title_key, updated_at DESC);",
    )
    .map_err(|e| format!("ensure_search_meta_table error: {e}"))?;
    Ok(())
}

impl AppDb {
    pub fn get_search_meta_map(&self, ttl_days: u16) -> Result<HashMap<String, PlaylistMetaRecord>, String> {
        if ttl_days == 0 {
            return Ok(HashMap::new());
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let cutoff = Utc::now().timestamp() - (i64::from(ttl_days) * 86_400);
        let _ = conn.execute("DELETE FROM asrx_search_meta WHERE updated_at < ?1", params![cutoff]);
        let mut stmt = conn
            .prepare(
                "SELECT infohash, title, year, media_type, poster_url, kp, imdb, description,
                        source, topic_url, kp_id, imdb_id
                 FROM asrx_search_meta
                 ORDER BY updated_at DESC
                 LIMIT 4000",
            )
            .map_err(|e| format!("get_search_meta_map prepare: {e}"))?;
        let mut out = HashMap::new();
        let rows = stmt
            .query_map([], |r| {
                let poster_raw: String = r.get(4)?;
                let desc_raw: String = r.get(7)?;
                let topic_raw: String = r.get::<_, Option<String>>(9)?.unwrap_or_default();
                let kp_id_raw: Option<i64> = r.get(10)?;
                let imdb_id_raw: String = r.get::<_, Option<String>>(11)?.unwrap_or_default();
                Ok(PlaylistMetaRecord {
                    infohash: r.get::<_, String>(0)?.to_lowercase(),
                    title: r.get(1)?,
                    year: r.get(2)?,
                    media_type: r.get(3)?,
                    studio: "Поиск".to_string(),
                    tracker: String::new(),
                    quality: "—".to_string(),
                    hdr: "—".to_string(),
                    size_gb: 0.0,
                    files: Vec::new(),
                    poster_url: if poster_raw.trim().is_empty() { None } else { Some(poster_raw) },
                    kp: r.get(5)?,
                    imdb: r.get(6)?,
                    description: if crate::backend::db_playlist_meta::is_placeholder_desc(&desc_raw) { None } else { Some(desc_raw) },
                    source: r.get(8)?,
                    topic_url: if topic_raw.trim().is_empty() { None } else { Some(topic_raw) },
                    kp_id: kp_id_raw.filter(|&v| v > 0).map(|v| v as u64),
                    imdb_id: if imdb_id_raw.trim().is_empty() { None } else { Some(imdb_id_raw) },
                })
            })
            .map_err(|e| format!("get_search_meta_map query: {e}"))?;
        for rec in rows.flatten() {
            out.insert(rec.infohash.clone(), rec);
        }
        Ok(out)
    }

    pub fn upsert_search_meta_batch(&self, items: &[PlaylistMetaRecord], ttl_days: u16) -> Result<usize, String> {
        if ttl_days == 0 || items.is_empty() {
            return Ok(0);
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let now = Utc::now().timestamp();
        let cutoff = now - (i64::from(ttl_days) * 86_400);
        let _ = conn.execute("DELETE FROM asrx_search_meta WHERE updated_at < ?1", params![cutoff]);

        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("upsert_search_meta_batch tx: {e}"))?;
        let mut count = 0usize;
        for item in items {
            let hash = item.infohash.trim().to_lowercase();
            let title = item.title.trim();
            if hash.is_empty() || title.is_empty() {
                continue;
            }
            let poster = item.poster_url.as_deref().unwrap_or("").trim();
            let desc_raw = item.description.as_deref().unwrap_or("").trim();
            let desc = if crate::backend::db_playlist_meta::is_placeholder_desc(desc_raw) { "" } else { desc_raw };
            if poster.is_empty() && desc.is_empty() && item.kp.is_none() && item.imdb.is_none() {
                continue;
            }
            let tkey = build_search_title_key(title, item.year);
            let topic = item.topic_url.as_deref().unwrap_or("").trim();
            let kp_id_i64: Option<i64> = item.kp_id.filter(|&v| v > 0).map(|v| v as i64);
            let imdb_id = item.imdb_id.as_deref().unwrap_or("").trim();
            tx.execute(
                "INSERT INTO asrx_search_meta(
                    infohash, title_key, title, year, media_type, poster_url, kp, imdb,
                    description, source, topic_url, kp_id, imdb_id, updated_at
                 ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
                 ON CONFLICT(infohash) DO UPDATE SET
                    title_key = CASE WHEN excluded.title_key != '' THEN excluded.title_key ELSE asrx_search_meta.title_key END,
                    title = CASE WHEN excluded.title != '' THEN excluded.title ELSE asrx_search_meta.title END,
                    year = CASE WHEN excluded.year > 0 THEN excluded.year ELSE asrx_search_meta.year END,
                    media_type = CASE WHEN excluded.media_type != '' THEN excluded.media_type ELSE asrx_search_meta.media_type END,
                    poster_url = CASE WHEN excluded.poster_url != '' THEN excluded.poster_url ELSE asrx_search_meta.poster_url END,
                    kp = COALESCE(excluded.kp, asrx_search_meta.kp),
                    imdb = COALESCE(excluded.imdb, asrx_search_meta.imdb),
                    description = CASE WHEN excluded.description != '' THEN excluded.description ELSE asrx_search_meta.description END,
                    source = CASE WHEN excluded.source != '' THEN excluded.source ELSE asrx_search_meta.source END,
                    topic_url = CASE WHEN excluded.topic_url != '' THEN excluded.topic_url ELSE asrx_search_meta.topic_url END,
                    kp_id = COALESCE(excluded.kp_id, asrx_search_meta.kp_id),
                    imdb_id = CASE WHEN excluded.imdb_id != '' THEN excluded.imdb_id ELSE asrx_search_meta.imdb_id END,
                    updated_at = excluded.updated_at",
                params![
                    hash,
                    tkey,
                    title,
                    item.year,
                    if item.media_type.is_empty() { "Фильм" } else { &item.media_type },
                    poster,
                    item.kp,
                    item.imdb,
                    desc,
                    if item.source.is_empty() { "search" } else { &item.source },
                    topic,
                    kp_id_i64,
                    imdb_id,
                    now,
                ],
            )
            .map_err(|e| format!("upsert_search_meta_batch error: {e}"))?;
            count += 1;
        }
        tx.commit()
            .map_err(|e| format!("upsert_search_meta_batch commit: {e}"))?;
        Ok(count)
    }

    pub fn clear_search_meta(&self) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let removed = conn
            .execute("DELETE FROM asrx_search_meta", [])
            .map_err(|e| format!("clear_search_meta error: {e}"))?;
        Ok(removed)
    }

    pub fn get_search_meta_count(&self, ttl_days: u16) -> usize {
        if ttl_days == 0 {
            return 0;
        }
        let Ok(conn) = self.conn.lock() else {
            return 0;
        };
        let cutoff = Utc::now().timestamp() - (i64::from(ttl_days) * 86_400);
        conn.query_row(
            "SELECT COUNT(*) FROM asrx_search_meta WHERE updated_at >= ?1",
            params![cutoff],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        .max(0) as usize
    }
}
