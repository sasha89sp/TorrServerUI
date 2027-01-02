//! Extended Lampa TV sync storage helpers:
//! - TV client activity enrichment (`last_title`, `last_resume`, `last_hash`)
//! - Batch timeline lookup (`/api/lampa-timelines`) across `asrx_episode_progress` + `asrx_media_state`

use std::collections::{HashMap, HashSet};
use std::path::Path;

use chrono::Utc;
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::backend::db_episodes::{ensure_episode_tables, normalize_ts_ms, EpisodeProgressItem};
use crate::backend::db_media_pos::ensure_media_pos_columns;

#[derive(Debug, Clone, Serialize)]
pub struct TvClientActivityItem {
    pub client_key: String,
    pub label: String,
    pub ip: String,
    pub has_plugin: bool,
    pub ua_short: String,
    pub last_seen: i64,
    pub last_title: String,
    pub last_resume: String,
    pub last_hash: String,
}

pub fn ensure_tv_client_activity_columns(conn: &Connection) -> Result<(), String> {
    ensure_episode_tables(conn)?;
    let mut existing: Vec<String> = Vec::new();
    {
        let mut stmt = conn
            .prepare("PRAGMA table_info(asrx_tv_clients)")
            .map_err(|e| format!("PRAGMA table_info(asrx_tv_clients): {e}"))?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .map_err(|e| format!("query tv_clients info: {e}"))?;
        for r in rows.flatten() {
            existing.push(r.to_ascii_lowercase());
        }
    }
    for (col, ddl) in [
        ("last_title", "TEXT NOT NULL DEFAULT ''"),
        ("last_resume", "TEXT NOT NULL DEFAULT ''"),
        ("last_hash", "TEXT NOT NULL DEFAULT ''"),
    ] {
        if !existing.iter().any(|c| c == col) {
            let sql = format!("ALTER TABLE asrx_tv_clients ADD COLUMN {col} {ddl}");
            conn.execute(&sql, [])
                .map_err(|e| format!("ALTER asrx_tv_clients ADD {col}: {e}"))?;
        }
    }
    Ok(())
}

pub fn touch_tv_client_media(
    userdata_dir: &Path,
    ip: &str,
    label: &str,
    has_plugin: bool,
    ua_short: &str,
    last_title: &str,
    last_resume: &str,
    last_hash: &str,
) {
    let Ok(conn) = Connection::open(userdata_dir.join("app_data.db")) else {
        return;
    };
    let _ = conn.execute_batch("PRAGMA busy_timeout = 2000;");
    if ensure_tv_client_activity_columns(&conn).is_err() {
        return;
    }
    let now = Utc::now().timestamp();
    let key = format!("{}|{}", ip.trim(), label.split(" (").next().unwrap_or(label));
    let t: String = last_title.trim().chars().take(120).collect();
    let r: String = last_resume.trim().chars().take(48).collect();
    let h = last_hash.trim().to_ascii_lowercase();
    let _ = conn.execute(
        "INSERT INTO asrx_tv_clients(client_key, label, ip, has_plugin, ua_short, last_seen, last_title, last_resume, last_hash)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(client_key) DO UPDATE SET
            label = excluded.label,
            has_plugin = MAX(asrx_tv_clients.has_plugin, excluded.has_plugin),
            ua_short = CASE WHEN excluded.ua_short != '' THEN excluded.ua_short ELSE asrx_tv_clients.ua_short END,
            last_seen = excluded.last_seen,
            last_title = CASE WHEN excluded.last_title != '' THEN excluded.last_title ELSE asrx_tv_clients.last_title END,
            last_resume = CASE WHEN excluded.last_resume != '' THEN excluded.last_resume ELSE asrx_tv_clients.last_resume END,
            last_hash = CASE WHEN excluded.last_hash != '' THEN excluded.last_hash ELSE asrx_tv_clients.last_hash END",
        params![
            key,
            label.trim(),
            ip.trim(),
            if has_plugin { 1i64 } else { 0i64 },
            ua_short.trim(),
            now,
            t,
            r,
            h
        ],
    );
}

pub fn list_tv_clients_enriched(userdata_dir: &Path) -> Vec<TvClientActivityItem> {
    let Ok(conn) = Connection::open(userdata_dir.join("app_data.db")) else {
        return Vec::new();
    };
    let _ = conn.execute_batch("PRAGMA busy_timeout = 2000;");
    if ensure_tv_client_activity_columns(&conn).is_err() {
        return Vec::new();
    }
    let Ok(mut stmt) = conn.prepare(
        "SELECT client_key, label, ip, has_plugin, ua_short, last_seen, last_title, last_resume, last_hash
         FROM asrx_tv_clients ORDER BY last_seen DESC LIMIT 20",
    ) else {
        return Vec::new();
    };
    stmt.query_map([], |r| {
        Ok(TvClientActivityItem {
            client_key: r.get(0)?,
            label: r.get(1)?,
            ip: r.get(2)?,
            has_plugin: r.get::<_, i64>(3)? != 0,
            ua_short: r.get(4)?,
            last_seen: r.get(5)?,
            last_title: r.get(6)?,
            last_resume: r.get(7)?,
            last_hash: r.get(8)?,
        })
    })
    .map(|it| it.flatten().collect())
    .unwrap_or_default()
}

pub fn ip_has_lampa_plugin(userdata_dir: &Path, ip: &str) -> bool {
    let ip_trim = ip.trim();
    if ip_trim.is_empty() || ip_trim == "127.0.0.1" || ip_trim == "::1" {
        return true;
    }
    let Ok(conn) = Connection::open(userdata_dir.join("app_data.db")) else {
        return false;
    };
    let _ = conn.execute_batch("PRAGMA busy_timeout = 1000;");
    if ensure_tv_client_activity_columns(&conn).is_err() {
        return false;
    }
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(1) FROM asrx_tv_clients WHERE ip = ?1 AND has_plugin = 1",
            params![ip_trim],
            |r| r.get(0),
        )
        .unwrap_or(0);
    count > 0
}

pub fn build_lampa_timelines_payload(
    userdata_dir: &Path,
    infohashes: &[String],
    canonical_prefixes: &[String],
    include_recent: bool,
) -> serde_json::Value {
    let Ok(conn) = Connection::open(userdata_dir.join("app_data.db")) else {
        return serde_json::json!({ "ok": true, "by_hash": {}, "by_canonical": {}, "recent": [] });
    };
    let _ = conn.execute_batch("PRAGMA busy_timeout = 2000;");
    let _ = ensure_media_pos_columns(&conn);
    let _ = ensure_episode_tables(&conn);

    let mut clean_hashes: Vec<String> = infohashes
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| s.len() >= 32)
        .collect::<HashSet<_>>()
        .into_iter()
        .take(60)
        .collect();

    let mut recent_list: Vec<serde_json::Value> = Vec::new();
    let fill_from_recent = clean_hashes.is_empty();
    let mut seen_recent: HashSet<String> = HashSet::new();
    if include_recent {
        if let Ok(mut stmt) = conn.prepare(
            "SELECT infohash, watched, position_secs, duration_secs, episode_idx, episode_label,
                    resume_text, pos_updated_at, canonical_key, progress_pct
             FROM asrx_media_state
             WHERE position_secs >= 15 OR watched = 1 OR progress_pct >= 3
             ORDER BY pos_updated_at DESC, updated_at DESC
             LIMIT 80",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(serde_json::json!({
                    "infohash": r.get::<_, String>(0)?,
                    "watched": r.get::<_, i64>(1)? != 0,
                    "position_secs": r.get::<_, i64>(2)?,
                    "duration_secs": r.get::<_, i64>(3)?,
                    "episode_idx": r.get::<_, i64>(4)?,
                    "episode_label": r.get::<_, String>(5)?,
                    "resume_text": r.get::<_, String>(6)?,
                    "pos_updated_at": normalize_ts_ms(r.get::<_, i64>(7)?),
                    "canonical_key": r.get::<_, String>(8)?,
                    "progress_pct": r.get::<_, i64>(9)?,
                }))
            }) {
                for item in rows.flatten() {
                    if fill_from_recent && clean_hashes.len() < 80 {
                        if let Some(h) = item.get("infohash").and_then(|v| v.as_str()) {
                            let hl = h.trim().to_ascii_lowercase();
                            if hl.len() >= 32 && seen_recent.insert(hl.clone()) {
                                clean_hashes.push(hl);
                            }
                        }
                    }
                    recent_list.push(item);
                }
            }
        }
    }

    let mut by_hash: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    for hash in &clean_hashes {
        let mut episodes: Vec<EpisodeProgressItem> = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT file_index, episode_code, position_secs, duration_secs, watched,
                    last_device, last_source, updated_at, pos_updated_at, pos_is_exact,
                    canonical_key, progress_pct
             FROM asrx_episode_progress
             WHERE infohash = ?1
             ORDER BY file_index ASC",
        ) {
            if let Ok(rows) = stmt.query_map(params![hash], |r| {
                Ok(EpisodeProgressItem {
                    file_index: r.get(0)?,
                    episode_code: r.get(1)?,
                    position_secs: r.get(2)?,
                    duration_secs: r.get(3)?,
                    watched: r.get::<_, i64>(4)? != 0,
                    last_device: r.get(5)?,
                    last_source: r.get(6)?,
                    updated_at: r.get(7)?,
                    pos_updated_at: normalize_ts_ms(r.get(8)?),
                    pos_is_exact: r.get::<_, i64>(9)? != 0,
                    canonical_key: r.get(10)?,
                    progress_pct: r.get(11)?,
                })
            }) {
                episodes = rows.flatten().collect();
            }
        }
        let state_row = conn
            .query_row(
                "SELECT watched, position_secs, duration_secs, episode_idx, episode_label,
                        resume_text, pos_updated_at, canonical_key, progress_pct
                 FROM asrx_media_state WHERE infohash = ?1",
                params![hash],
                |r| {
                    Ok(serde_json::json!({
                        "watched": r.get::<_, i64>(0)? != 0,
                        "position_secs": r.get::<_, i64>(1)?,
                        "duration_secs": r.get::<_, i64>(2)?,
                        "episode_idx": r.get::<_, i64>(3)?,
                        "episode_label": r.get::<_, String>(4)?,
                        "resume_text": r.get::<_, String>(5)?,
                        "pos_updated_at": normalize_ts_ms(r.get::<_, i64>(6)?),
                        "canonical_key": r.get::<_, String>(7)?,
                        "progress_pct": r.get::<_, i64>(8)?,
                    }))
                },
            )
            .ok();

        if !episodes.is_empty() || state_row.is_some() {
            let watched_count = episodes.iter().filter(|e| e.watched).count();
            by_hash.insert(
                hash.clone(),
                serde_json::json!({
                    "latest": state_row,
                    "watched_count": watched_count,
                    "episodes": episodes,
                }),
            );
        }
    }

    let mut by_canonical: HashMap<String, Vec<serde_json::Value>> = HashMap::new();
    for raw_pref in canonical_prefixes.iter().take(24) {
        let pref = raw_pref.trim().to_ascii_lowercase();
        if !(pref.starts_with("kp:") || pref.starts_with("tt:")) {
            continue;
        }
        let like_pat = format!("{pref}%");
        let mut items: Vec<serde_json::Value> = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT canonical_key, episode_code, position_secs, duration_secs, watched,
                    pos_updated_at, progress_pct, last_device, file_index
             FROM asrx_episode_progress
             WHERE canonical_key LIKE ?1 AND (position_secs >= 15 OR watched = 1 OR progress_pct >= 3)
             ORDER BY pos_is_exact DESC, pos_updated_at DESC",
        ) {
            if let Ok(rows) = stmt.query_map(params![like_pat], |r| {
                Ok(serde_json::json!({
                    "canonical_key": r.get::<_, String>(0)?,
                    "episode_code": r.get::<_, String>(1)?,
                    "position_secs": r.get::<_, i64>(2)?,
                    "duration_secs": r.get::<_, i64>(3)?,
                    "watched": r.get::<_, i64>(4)? != 0,
                    "pos_updated_at": normalize_ts_ms(r.get::<_, i64>(5)?),
                    "progress_pct": r.get::<_, i64>(6)?,
                    "last_device": r.get::<_, String>(7)?,
                    "file_index": r.get::<_, i64>(8)?,
                }))
            }) {
                items = rows.flatten().collect();
            }
        }
        if !items.is_empty() {
            by_canonical.insert(pref, items);
        }
    }

    serde_json::json!({
        "ok": true,
        "by_hash": by_hash,
        "by_canonical": by_canonical,
        "recent": recent_list,
    })
}
