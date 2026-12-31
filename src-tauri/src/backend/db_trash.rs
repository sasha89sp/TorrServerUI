//! SQLite Recycle Bin (`asrx_trash`) for soft-deleted releases, playlist links, offline items, and history.
//! Stores full row snapshots so accidental deletions can be restored in one click.

use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::backend::db::AppDb;

#[derive(Debug, Clone, Deserialize)]
pub struct TrashMoveInput {
    pub item_key: String,
    pub source_tab: String,
    #[serde(default)]
    pub playlist_id: String,
    pub title: String,
    #[serde(default)]
    pub infohash: String,
    pub row: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct RestoredTrashEntry {
    pub item_key: String,
    pub source_tab: String,
    pub playlist_id: String,
    pub row: Value,
}

pub fn ensure_trash_table(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS asrx_trash (
            item_key TEXT PRIMARY KEY,
            source_tab TEXT NOT NULL,
            playlist_id TEXT NOT NULL DEFAULT '',
            title TEXT NOT NULL,
            infohash TEXT NOT NULL DEFAULT '',
            row_json TEXT NOT NULL,
            deleted_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_asrx_trash_deleted_at
            ON asrx_trash(deleted_at DESC);",
    )
    .map_err(|e| format!("ensure_trash_table error: {e}"))
}

impl AppDb {
    pub fn list_trash_items(&self) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT item_key, source_tab, playlist_id, title, infohash, row_json, deleted_at
                 FROM asrx_trash
                 ORDER BY deleted_at DESC
                 LIMIT 500",
            )
            .map_err(|e| format!("list_trash_items prepare: {e}"))?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                ))
            })
            .map_err(|e| format!("list_trash_items query: {e}"))?;

        let mut out = Vec::new();
        for (item_key, source_tab, playlist_id, title, infohash, row_json, deleted_at) in rows.flatten() {
            let mut val: Value = serde_json::from_str(&row_json).unwrap_or_else(|_| {
                json!({
                    "title": title,
                    "infohash": infohash,
                    "type": "Фильм",
                    "studio": "Корзина",
                    "tracker": "SQLite",
                    "playlist": "—",
                    "quality": "—",
                    "hdr": "—",
                    "seeds": 0,
                    "leechers": 0,
                    "peers": 0,
                    "size_gb": 0.0,
                    "downloaded_gb": 0.0,
                    "speed_dl_mb": 0.0,
                    "speed_ul_mb": 0.0,
                    "progress": 0.0,
                    "ratio": 0.0,
                    "eta": "—",
                    "in_lib": false,
                    "watched": false,
                    "resume": "—",
                    "opens": 0,
                    "poster_tint": "148, 163, 184",
                    "poster_code": "TR",
                    "note": "",
                    "files": [],
                    "description": "",
                })
            });
            if let Some(obj) = val.as_object_mut() {
                obj.insert("id".to_string(), json!(format!("trash-{item_key}")));
                obj.insert("trash_key".to_string(), json!(item_key));
                obj.insert("trash_source".to_string(), json!(source_tab));
                obj.insert("trash_playlist_id".to_string(), json!(playlist_id));
                obj.insert("date_ts".to_string(), json!(deleted_at.saturating_mul(1000)));
                obj.insert("status".to_string(), json!("В корзине"));
            }
            out.push(val);
        }
        Ok(out)
    }

    pub fn move_to_trash(&self, items: &[TrashMoveInput]) -> Result<usize, String> {
        if items.is_empty() {
            return Ok(0);
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let now = Utc::now().timestamp();
        let mut count = 0usize;
        for item in items {
            let key = item.item_key.trim();
            if key.is_empty() {
                continue;
            }
            let raw_json = serde_json::to_string(&item.row).unwrap_or_else(|_| "{}".to_string());
            conn.execute(
                "INSERT INTO asrx_trash(item_key, source_tab, playlist_id, title, infohash, row_json, deleted_at)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(item_key) DO UPDATE SET
                    source_tab = excluded.source_tab,
                    playlist_id = excluded.playlist_id,
                    title = excluded.title,
                    infohash = excluded.infohash,
                    row_json = excluded.row_json,
                    deleted_at = excluded.deleted_at",
                params![
                    key,
                    item.source_tab.trim(),
                    item.playlist_id.trim(),
                    item.title.trim(),
                    item.infohash.trim().to_lowercase(),
                    raw_json,
                    now,
                ],
            )
            .map_err(|e| format!("move_to_trash error: {e}"))?;
            count += 1;
        }
        // Keep latest 500 entries in Recycle Bin.
        let _ = conn.execute(
            "DELETE FROM asrx_trash WHERE item_key NOT IN (
                SELECT item_key FROM asrx_trash ORDER BY deleted_at DESC LIMIT 500
            )",
            [],
        );
        Ok(count)
    }

    pub fn peek_trash_items(&self, item_keys: &[String]) -> Result<Vec<RestoredTrashEntry>, String> {
        if item_keys.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let mut out = Vec::new();
        for raw_key in item_keys {
            let key = raw_key.strip_prefix("trash-").unwrap_or(raw_key).trim();
            if key.is_empty() {
                continue;
            }
            let fetched: Option<(String, String, String, String)> = conn
                .query_row(
                    "SELECT source_tab, playlist_id, title, row_json FROM asrx_trash WHERE item_key = ?1",
                    params![key],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .ok();
            let Some((source_tab, playlist_id, title, row_json)) = fetched else {
                continue;
            };
            let row: Value = serde_json::from_str(&row_json).unwrap_or_else(|_| {
                json!({
                    "id": format!("restored-{key}"),
                    "title": title,
                    "raw_name": title,
                    "files": [],
                    "tracker": "Корзина",
                    "studio": "Корзина",
                    "quality": "—",
                    "hdr": "—",
                    "eta": "—",
                    "status": "Восстановлено",
                    "type": "Фильм",
                    "description": "",
                    "note": "",
                    "year": 0,
                    "seeds": 0,
                    "leechers": 0,
                    "peers": 0,
                    "size_gb": 0.0,
                    "downloaded_gb": 0.0,
                    "speed_dl_mb": 0.0,
                    "speed_ul_mb": 0.0,
                    "progress": 0,
                    "ratio": 0.0,
                    "opens": 0,
                    "in_lib": false,
                    "watched": false,
                })
            });
            out.push(RestoredTrashEntry {
                item_key: key.to_string(),
                source_tab,
                playlist_id,
                row,
            });
        }
        Ok(out)
    }

    pub fn take_trash_items(&self, item_keys: &[String]) -> Result<Vec<RestoredTrashEntry>, String> {
        let out = self.peek_trash_items(item_keys)?;
        let keys: Vec<String> = out.iter().map(|e| e.item_key.clone()).collect();
        if !keys.is_empty() {
            let _ = self.delete_trash_items(&keys)?;
        }
        Ok(out)
    }

    pub fn delete_trash_items(&self, item_keys: &[String]) -> Result<usize, String> {
        if item_keys.is_empty() {
            return Ok(0);
        }
        let mut conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let tx = conn.transaction().map_err(|e| format!("delete_trash_items tx: {e}"))?;
        let mut count = 0usize;
        for raw_key in item_keys {
            let key = raw_key.strip_prefix("trash-").unwrap_or(raw_key).trim();
            if key.is_empty() {
                continue;
            }
            count += tx
                .execute("DELETE FROM asrx_trash WHERE item_key = ?1", params![key])
                .map_err(|e| format!("delete_trash_items delete: {e}"))?;
        }
        tx.commit().map_err(|e| format!("delete_trash_items commit: {e}"))?;
        Ok(count)
    }

    pub fn empty_trash(&self) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let count = conn
            .execute("DELETE FROM asrx_trash", [])
            .map_err(|e| format!("empty_trash error: {e}"))?;
        Ok(count)
    }
}
