//! SQLite WAL persistence (`UserData/app_data.db`) for AsrX Tauri v2 Stage 3.
//! Keeps schema compatible with `crates/infra/src/db.rs` and stores notes, flags, history, and P2P chat.

use std::fs;
use std::path::Path;
use std::sync::Mutex;

use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbMediaRowPatch {
    pub id: String,
    pub field: String,
    pub value: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct P2pMessageRecord {
    pub id: i64,
    pub room: String,
    pub author: String,
    pub time: String,
    pub text: String,
}

pub struct AppDb {
    pub(crate) conn: Mutex<Connection>,
    is_in_memory: bool,
    open_error: Option<String>,
}

impl AppDb {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create DB directory {}: {e}", parent.display()))?;
        }
        let mut last_err = String::new();
        for attempt in 0..4u8 {
            match Connection::open(path) {
                Ok(conn) => {
                    let db = Self {
                        conn: Mutex::new(conn),
                        is_in_memory: false,
                        open_error: None,
                    };
                    match db.init_schema() {
                        Ok(()) => return Ok(db),
                        Err(err) => {
                            last_err = err;
                        }
                    }
                }
                Err(e) => {
                    last_err = format!("SQLite open failed {}: {e}", path.display());
                }
            }
            if attempt < 3 {
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
        Err(last_err)
    }

    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("SQLite in-memory open failed: {e}"))?;
        let db = Self {
            conn: Mutex::new(conn),
            is_in_memory: true,
            open_error: None,
        };
        db.init_schema()?;
        Ok(db)
    }

    pub fn open_in_memory_with_error(err: String) -> Result<Self, String> {
        let mut db = Self::open_in_memory()?;
        db.open_error = Some(err);
        Ok(db)
    }

    pub fn storage_status(&self) -> (bool, Option<String>) {
        (self.is_in_memory, self.open_error.clone())
    }

    fn init_schema(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        // busy_timeout must precede journal_mode = WAL so quick restarts do not fail immediately with SQLITE_BUSY.
        conn.execute_batch(
            "PRAGMA busy_timeout = 5000;
             PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS kv_meta (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS asrx_media_state (
                 infohash TEXT PRIMARY KEY,
                 in_lib INTEGER NOT NULL DEFAULT 0,
                 watched INTEGER NOT NULL DEFAULT 0,
                 liked INTEGER NOT NULL DEFAULT 0,
                 opens INTEGER NOT NULL DEFAULT 0,
                 note TEXT NOT NULL DEFAULT '',
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS asrx_history (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 infohash TEXT NOT NULL,
                 title TEXT NOT NULL,
                 payload_json TEXT NOT NULL,
                 opened_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS asrx_p2p_messages (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 room TEXT NOT NULL,
                 author TEXT NOT NULL,
                 text TEXT NOT NULL,
                 created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS asrx_seeds_cache (
                 infohash TEXT PRIMARY KEY,
                 seeds INTEGER NOT NULL DEFAULT 0,
                 leechers INTEGER NOT NULL DEFAULT 0,
                 updated_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_asrx_history_infohash ON asrx_history(infohash);
             CREATE INDEX IF NOT EXISTS idx_asrx_history_opened_at ON asrx_history(opened_at DESC);
             CREATE INDEX IF NOT EXISTS idx_asrx_p2p_room_id ON asrx_p2p_messages(room, id);",
        )
        .map_err(|e| format!("SQLite schema init error: {e}"))?;

        crate::backend::db_playlists::ensure_playlist_tables(&conn)?;
        crate::backend::db_playlist_meta::ensure_playlist_meta_table(&conn)?;
        crate::backend::db_search_meta::ensure_search_meta_table(&conn)?;
        crate::backend::db_trash::ensure_trash_table(&conn)?;
        crate::backend::db_hum::ensure_hum_tables(&conn)?;
        crate::backend::db_libreget::ensure_libreget_tables(&conn)?;
        crate::backend::db_media_pos::ensure_media_pos_columns(&conn)?;
        crate::backend::db_media_pos::ensure_browser_bookmarks_table(&conn)?;

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM asrx_p2p_messages", [], |r| r.get(0))
            .unwrap_or(0);
        if count == 0 {
            let now = Utc::now().timestamp();
            let _ = conn.execute(
                "INSERT INTO asrx_p2p_messages(room, author, text, created_at) VALUES(?1, ?2, ?3, ?4)",
                params!["ru", "argus_node_07", "Локальное хранилище SQLite WAL подключено. Ретранслятор asrx-p2p готов.", now - 600],
            );
            let _ = conn.execute(
                "INSERT INTO asrx_p2p_messages(room, author, text, created_at) VALUES(?1, ?2, ?3, ?4)",
                params!["kino", "cinema_fan", "Вышла раздача Разделение S02E03 в 1080p HDR10 — 620 сидов на RuTor.", now - 300],
            );
            let _ = conn.execute(
                "INSERT INTO asrx_p2p_messages(room, author, text, created_at) VALUES(?1, ?2, ?3, ?4)",
                params!["music", "hi_res_lab", "Поделился подборкой FLAC 24-bit саундтреков (ReplayGain откалиброван).", now - 120],
            );
        }
        Ok(())
    }

    pub fn upsert_note(&self, infohash: &str, note: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO asrx_media_state(infohash, note, updated_at) VALUES(?1, ?2, ?3)
             ON CONFLICT(infohash) DO UPDATE SET note = excluded.note, updated_at = excluded.updated_at",
            params![infohash.to_lowercase(), note, now],
        )
        .map_err(|e| format!("upsert_note error: {e}"))?;
        Ok(())
    }

    pub fn toggle_flag(&self, infohash: &str, field: &str, value: bool) -> Result<(), String> {
        let col = match field {
            "in_lib" => "in_lib",
            "watched" => "watched",
            "liked" => "liked",
            _ => return Err(format!("Unsupported flag field: {field}")),
        };
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let now = Utc::now().timestamp();
        let val_i = if value { 1i64 } else { 0i64 };
        let sql = format!(
            "INSERT INTO asrx_media_state(infohash, {col}, updated_at) VALUES(?1, ?2, ?3)
             ON CONFLICT(infohash) DO UPDATE SET {col} = excluded.{col}, updated_at = excluded.updated_at"
        );
        conn.execute(&sql, params![infohash.to_lowercase(), val_i, now])
            .map_err(|e| format!("toggle_flag error: {e}"))?;
        Ok(())
    }

    pub fn get_media_states_map(&self) -> Result<Value, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT infohash, in_lib, watched, liked, opens, note,
                        position_secs, duration_secs, episode_idx, episode_label, resume_text, last_source
                 FROM asrx_media_state",
            )
            .map_err(|e| format!("prepare error: {e}"))?;
        let mut map = serde_json::Map::new();
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    json!({
                        "in_lib": r.get::<_, i64>(1)? != 0,
                        "watched": r.get::<_, i64>(2)? != 0,
                        "liked": r.get::<_, i64>(3)? != 0,
                        "opens": r.get::<_, i64>(4)?,
                        "note": r.get::<_, String>(5)?,
                        "position_secs": r.get::<_, i64>(6)?,
                        "duration_secs": r.get::<_, i64>(7)?,
                        "episode_idx": r.get::<_, i64>(8)?,
                        "episode_label": r.get::<_, String>(9)?,
                        "resume_text": r.get::<_, String>(10)?,
                        "last_source": r.get::<_, String>(11)?,
                    }),
                ))
            })
            .map_err(|e| format!("query error: {e}"))?;
        for row in rows.flatten() {
            map.insert(row.0, row.1);
        }
        Ok(Value::Object(map))
    }

    pub fn record_history(&self, infohash: &str, title: &str, payload: &Value) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let now = Utc::now().timestamp();
        let hash = infohash.to_lowercase();
        let encoded = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
        conn.execute("DELETE FROM asrx_history WHERE infohash = ?1", params![hash])
            .ok();
        conn.execute(
            "INSERT INTO asrx_history(infohash, title, payload_json, opened_at) VALUES(?1, ?2, ?3, ?4)",
            params![hash, title, encoded, now],
        )
        .map_err(|e| format!("record_history error: {e}"))?;
        conn.execute(
            "INSERT INTO asrx_media_state(infohash, opens, updated_at) VALUES(?1, 1, ?2)
             ON CONFLICT(infohash) DO UPDATE SET opens = opens + 1, updated_at = excluded.updated_at",
            params![hash, now],
        )
        .ok();
        Ok(())
    }

    pub fn list_history(&self, limit: usize) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let mut stmt = conn
            .prepare("SELECT payload_json, opened_at FROM asrx_history ORDER BY opened_at DESC LIMIT ?1")
            .map_err(|e| format!("list_history prepare: {e}"))?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                let raw: String = r.get(0)?;
                let ts: i64 = r.get(1)?;
                Ok((raw, ts))
            })
            .map_err(|e| format!("list_history query: {e}"))?;
        let mut out = Vec::new();
        for item in rows.flatten() {
            if let Ok(mut v) = serde_json::from_str::<Value>(&item.0) {
                if let Some(obj) = v.as_object_mut() {
                    obj.insert("date_ts".to_string(), json!(item.1 * 1000));
                    let title_fallback = obj
                        .get("title")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    let ih_fallback = obj
                        .get("infohash")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    if !obj.get("id").and_then(|x| x.as_str()).is_some_and(|s| !s.is_empty()) {
                        obj.insert("id".to_string(), json!(format!("his-{ih_fallback}")));
                    }
                    if !obj.get("raw_name").is_some_and(|x| x.is_string()) {
                        obj.insert("raw_name".to_string(), json!(title_fallback));
                    }
                    if !obj.get("files").is_some_and(|x| x.is_array()) {
                        obj.insert("files".to_string(), json!([]));
                    }
                    for (k, def) in [
                        ("tracker", json!("История")),
                        ("studio", json!("История")),
                        ("playlist", json!("История")),
                        ("quality", json!("—")),
                        ("hdr", json!("—")),
                        ("eta", json!("—")),
                        ("status", json!("Просмотр")),
                        ("type", json!("Фильм")),
                        ("resume", json!("—")),
                        ("note", json!("")),
                        ("description", json!("")),
                        ("poster_tint", json!("148, 163, 184")),
                        ("poster_code", json!("HS")),
                        ("year", json!(0)),
                        ("seeds", json!(0)),
                        ("leechers", json!(0)),
                        ("peers", json!(0)),
                        ("size_gb", json!(0.0)),
                        ("downloaded_gb", json!(0.0)),
                        ("speed_dl_mb", json!(0.0)),
                        ("speed_ul_mb", json!(0.0)),
                        ("progress", json!(0)),
                        ("ratio", json!(0.0)),
                        ("opens", json!(1)),
                        ("in_lib", json!(false)),
                        ("watched", json!(false)),
                    ] {
                        if !obj.contains_key(k) || obj.get(k).is_some_and(|x| x.is_null()) {
                            obj.insert(k.to_string(), def);
                        }
                    }
                }
                out.push(v);
            }
        }
        Ok(out)
    }

    pub fn clear_history(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        conn.execute("DELETE FROM asrx_history", [])
            .map_err(|e| format!("clear_history error: {e}"))?;
        conn.execute("UPDATE asrx_media_state SET opens = 0", [])
            .map_err(|e| format!("reset_opens error: {e}"))?;
        Ok(())
    }

    pub fn remove_history_item(&self, infohash: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        conn.execute(
            "DELETE FROM asrx_history WHERE infohash = ?1",
            params![infohash.to_lowercase()],
        )
        .map_err(|e| format!("remove_history_item error: {e}"))?;
        Ok(())
    }

    pub fn list_p2p_messages(&self, room: Option<&str>) -> Result<Vec<P2pMessageRecord>, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let sql = if room.is_some() {
            "SELECT id, room, author, text, created_at FROM asrx_p2p_messages WHERE room = ?1 ORDER BY id ASC LIMIT 200"
        } else {
            "SELECT id, room, author, text, created_at FROM asrx_p2p_messages ORDER BY id ASC LIMIT 300"
        };
        let mut stmt = conn.prepare(sql).map_err(|e| format!("p2p prepare: {e}"))?;
        let mapper = |r: &rusqlite::Row<'_>| {
            let ts: i64 = r.get(4)?;
            let time_str = chrono::DateTime::from_timestamp(ts, 0)
                .map(|dt| dt.with_timezone(&chrono::Local).format("%H:%M").to_string())
                .unwrap_or_else(|| "—".to_string());
            Ok(P2pMessageRecord {
                id: r.get(0)?,
                room: r.get(1)?,
                author: r.get(2)?,
                text: r.get(3)?,
                time: time_str,
            })
        };
        let mut out = Vec::new();
        if let Some(rm) = room {
            let rows = stmt.query_map(params![rm], mapper).map_err(|e| format!("p2p query: {e}"))?;
            for r in rows.flatten() {
                out.push(r);
            }
        } else {
            let rows = stmt.query_map([], mapper).map_err(|e| format!("p2p query: {e}"))?;
            for r in rows.flatten() {
                out.push(r);
            }
        }
        Ok(out)
    }

    pub fn insert_p2p_message(&self, room: &str, author: &str, text: &str) -> Result<P2pMessageRecord, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO asrx_p2p_messages(room, author, text, created_at) VALUES(?1, ?2, ?3, ?4)",
            params![room, author, text, now],
        )
        .map_err(|e| format!("insert_p2p_message: {e}"))?;
        let id = conn.last_insert_rowid();
        let time = chrono::Local::now().format("%H:%M").to_string();
        Ok(P2pMessageRecord {
            id,
            room: room.to_string(),
            author: author.to_string(),
            text: text.to_string(),
            time,
        })
    }

    pub fn checkpoint_truncate(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(|e| format!("wal_checkpoint error: {e}"))
    }

    pub fn sum_playlist_revisions(&self) -> u64 {
        let Ok(conn) = self.conn.lock() else {
            return 0;
        };
        conn.query_row("SELECT COALESCE(SUM(revision), 0) FROM playlists", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap_or(0)
        .max(0) as u64
    }

    pub fn check_health(&self) -> (bool, usize, bool) {
        let Ok(conn) = self.conn.lock() else {
            return (false, 0, true);
        };
        let tables: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let read_only: i64 = conn
            .query_row("PRAGMA query_only", [], |r| r.get(0))
            .unwrap_or(0);
        (tables > 0, tables.max(0) as usize, read_only != 0)
    }

    pub fn upsert_seeds_cache(&self, infohash: &str, seeds: u64, leechers: u64) -> Result<(), String> {
        let low = infohash.trim().to_lowercase();
        if low.is_empty() {
            return Ok(());
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO asrx_seeds_cache(infohash, seeds, leechers, updated_at)
             VALUES(?1, ?2, ?3, ?4)
             ON CONFLICT(infohash) DO UPDATE SET
               seeds = excluded.seeds,
               leechers = excluded.leechers,
               updated_at = excluded.updated_at",
            params![low, seeds as i64, leechers as i64, now],
        )
        .map_err(|e| format!("upsert_seeds_cache error: {e}"))?;
        Ok(())
    }

    pub fn get_seeds_cache_map(&self) -> Result<std::collections::HashMap<String, (u64, u64, i64)>, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let mut stmt = conn
            .prepare("SELECT infohash, seeds, leechers, updated_at FROM asrx_seeds_cache")
            .map_err(|e| format!("get_seeds_cache_map prepare: {e}"))?;
        let mut out = std::collections::HashMap::new();
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?.max(0) as u64,
                    r.get::<_, i64>(2)?.max(0) as u64,
                    r.get::<_, i64>(3)?,
                ))
            })
            .map_err(|e| format!("get_seeds_cache_map query: {e}"))?;
        for row in rows.flatten() {
            out.insert(row.0.to_lowercase(), (row.1, row.2, row.3));
        }
        Ok(out)
    }

    pub fn get_playlist_hash_set(&self, playlist_id: &str) -> Result<std::collections::HashSet<String>, String> {
        let pid = playlist_id.trim();
        if pid.is_empty() {
            return Ok(std::collections::HashSet::new());
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let mut stmt = conn
            .prepare("SELECT torrent_hash FROM playlist_torrents WHERE playlist_id = ?1")
            .map_err(|e| format!("get_playlist_hash_set prepare: {e}"))?;
        let mut out = std::collections::HashSet::new();
        let rows = stmt
            .query_map(params![pid], |r| r.get::<_, String>(0))
            .map_err(|e| format!("get_playlist_hash_set query: {e}"))?;
        for h in rows.flatten() {
            out.insert(h.trim().to_lowercase());
        }
        Ok(out)
    }

    pub fn lookup_history_hints(
        &self,
        hashes: &[String],
    ) -> std::collections::HashMap<String, (String, String)> {
        let mut out = std::collections::HashMap::new();
        if hashes.is_empty() {
            return out;
        }
        let Ok(conn) = self.conn.lock() else {
            return out;
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT title, payload_json FROM asrx_history WHERE infohash = ?1 ORDER BY opened_at DESC LIMIT 1",
        ) else {
            return out;
        };
        for h in hashes {
            let low = h.trim().to_lowercase();
            if low.is_empty() {
                continue;
            }
            if let Ok((title, payload_raw)) = stmt.query_row(params![&low], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            }) {
                let clean = title.trim().to_string();
                if clean.is_empty() || clean.eq_ignore_ascii_case(&low) {
                    continue;
                }
                let poster = serde_json::from_str::<Value>(&payload_raw)
                    .ok()
                    .and_then(|v| v.get("poster_url").and_then(|p| p.as_str()).map(|s| s.trim().to_string()))
                    .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
                    .unwrap_or_default();
                out.insert(low, (clean, poster));
            }
        }
        out
    }
}
