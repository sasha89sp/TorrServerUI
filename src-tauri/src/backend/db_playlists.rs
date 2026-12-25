//! Slint-compatible SQLite playlist engine for AsrX Tauri v2.
//! Uses the exact `playlists`, `playlist_torrents`, `music_custom_playlists`,
//! and `music_custom_playlist_tracks` schemas inside `UserData/app_data.db`
//! so old Slint databases open/import seamlessly with preserved order & sorting.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use chrono::{Local, Utc};
use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::backend::db::AppDb;

pub const PLAYLIST_MINE_ID: &str = "mine";
pub const PLAYLIST_SHARED_ID: &str = "shared";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistRecord {
    pub id: String,
    pub name: String,
    pub is_system: bool,
    pub revision: i64,
    pub updated_at: i64,
    pub position: i64,
    pub sort_mode: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MusicPlaylistRecord {
    pub id: String,
    pub name: String,
    pub source_url: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub track_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistsStatePayload {
    pub playlists: Vec<PlaylistRecord>,
    /// Map of playlist_id -> ordered list of lowercase torrent infohashes.
    pub links: HashMap<String, Vec<String>>,
    /// Map of playlist_id -> { infohash: added_at unix sec }.
    #[serde(default)]
    pub link_dates: HashMap<String, HashMap<String, i64>>,
    pub music_playlists: Vec<MusicPlaylistRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistImportReport {
    pub source_path: String,
    pub playlists_imported: usize,
    pub links_imported: usize,
    pub music_playlists_imported: usize,
    pub music_tracks_imported: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistExportResult {
    pub path: String,
    pub playlists_count: usize,
    pub items_count: usize,
}

pub fn ensure_playlist_tables(conn: &Connection) -> Result<(), String> {
    let now = Utc::now().timestamp();
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS playlists (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            is_system INTEGER NOT NULL DEFAULT 0,
            revision INTEGER NOT NULL DEFAULT 1,
            updated_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS playlist_torrents (
            playlist_id TEXT NOT NULL,
            torrent_hash TEXT NOT NULL,
            added_at INTEGER NOT NULL,
            PRIMARY KEY (playlist_id, torrent_hash),
            FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_playlist_torrents_hash
            ON playlist_torrents(torrent_hash);
        CREATE TABLE IF NOT EXISTS music_custom_playlists (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            source_url TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS music_custom_playlist_tracks (
            playlist_id TEXT NOT NULL,
            track_id TEXT NOT NULL,
            position INTEGER NOT NULL DEFAULT 0,
            added_at INTEGER NOT NULL DEFAULT 0,
            track_json TEXT NOT NULL,
            PRIMARY KEY (playlist_id, track_id)
        );
        CREATE INDEX IF NOT EXISTS idx_mcpt_playlist_pos
            ON music_custom_playlist_tracks(playlist_id, position ASC);",
    )
    .map_err(|e| format!("ensure_playlist_tables error: {e}"))?;

    // Idempotent additive columns for manual ordering & per-playlist sorting (safe on old Slint DBs).
    for sql in [
        "ALTER TABLE playlists ADD COLUMN position INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE playlists ADD COLUMN sort_mode TEXT NOT NULL DEFAULT 'new'",
        "ALTER TABLE playlist_torrents ADD COLUMN position INTEGER NOT NULL DEFAULT 0",
    ] {
        let _ = conn.execute(sql, []);
    }

    conn.execute(
        "INSERT OR IGNORE INTO playlists(id, name, is_system, revision, updated_at, position, sort_mode)
         VALUES(?1, ?2, 1, 1, ?3, 0, 'new')",
        params![PLAYLIST_MINE_ID, "Мой", now],
    )
    .ok();
    conn.execute(
        "INSERT OR IGNORE INTO playlists(id, name, is_system, revision, updated_at, position, sort_mode)
         VALUES(?1, ?2, 1, 1, ?3, 1, 'new')",
        params![PLAYLIST_SHARED_ID, "Общее", now],
    )
    .ok();
    deduplicate_playlists(conn);
    Ok(())
}

/// Merges duplicate playlists sharing the same case-insensitive trimmed name (e.g., `Мой` + `мой`),
/// preferring system playlists, preserving every `playlist_torrents` link without data loss.
fn deduplicate_playlists(conn: &Connection) {
    let mut rows: Vec<(String, String, i64)> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT id, name, is_system FROM playlists ORDER BY is_system DESC, position ASC, id ASC",
    ) {
        if let Ok(iter) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        }) {
            rows.extend(iter.flatten());
        }
    }
    let mut seen: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for (id, name, _is_sys) in rows {
        let key = name.trim().to_lowercase();
        if key.is_empty() {
            continue;
        }
        if let Some(keeper_id) = seen.get(&key) {
            if keeper_id != &id {
                let _ = conn.execute(
                    "INSERT OR IGNORE INTO playlist_torrents(playlist_id, torrent_hash, added_at, position)
                     SELECT ?1, torrent_hash, added_at, position FROM playlist_torrents WHERE playlist_id = ?2",
                    params![keeper_id, id],
                );
                let _ = conn.execute(
                    "DELETE FROM playlist_torrents WHERE playlist_id = ?1",
                    params![id],
                );
                let _ = conn.execute("DELETE FROM playlists WHERE id = ?1", params![id]);
            }
        } else {
            seen.insert(key, id);
        }
    }
}

fn has_column(conn: &Connection, table: &str, column: &str) -> bool {
    let sql = format!("PRAGMA table_info({table})");
    let Ok(mut stmt) = conn.prepare(&sql) else {
        return false;
    };
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(1))
        .ok();
    if let Some(iter) = rows {
        for name in iter.flatten() {
            if name.eq_ignore_ascii_case(column) {
                return true;
            }
        }
    }
    false
}

fn has_table(conn: &Connection, table: &str) -> bool {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
        params![table],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0)
        > 0
}

fn slugify_playlist_id(name: &str) -> String {
    let ts = Utc::now().timestamp_millis();
    let prefix: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(10)
        .collect::<String>()
        .to_lowercase();
    if prefix.is_empty() {
        format!("pl_{ts}")
    } else {
        format!("pl_{prefix}_{}", ts % 100_000)
    }
}

impl AppDb {
    pub fn list_playlists_state(&self) -> Result<PlaylistsStatePayload, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;

        let mut links: HashMap<String, Vec<String>> = HashMap::new();
        let mut link_dates: HashMap<String, HashMap<String, i64>> = HashMap::new();
        {
            let mut stmt = conn
                .prepare(
                    "SELECT playlist_id, torrent_hash, added_at
                     FROM playlist_torrents
                     ORDER BY position ASC, added_at DESC",
                )
                .map_err(|e| format!("list links prepare: {e}"))?;
            let iter = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2).unwrap_or(0),
                    ))
                })
                .map_err(|e| format!("list links query: {e}"))?;
            for item in iter.flatten() {
                let low = item.1.to_lowercase();
                links.entry(item.0.clone()).or_default().push(low.clone());
                link_dates.entry(item.0).or_default().insert(low, item.2);
            }
        }

        let mut playlists = Vec::new();
        {
            let mut stmt = conn
                .prepare(
                    "SELECT id, name, is_system, revision, updated_at, position, sort_mode
                     FROM playlists
                     ORDER BY position ASC, is_system DESC, updated_at ASC",
                )
                .map_err(|e| format!("list playlists prepare: {e}"))?;
            let iter = stmt
                .query_map([], |r| {
                    let id: String = r.get(0)?;
                    let count = links.get(&id).map(|v| v.len()).unwrap_or(0);
                    Ok(PlaylistRecord {
                        id,
                        name: r.get::<_, String>(1).unwrap_or_default(),
                        is_system: r.get::<_, i64>(2).unwrap_or(0) != 0,
                        revision: r.get::<_, i64>(3).unwrap_or(1),
                        updated_at: r.get::<_, i64>(4).unwrap_or(0),
                        position: r.get::<_, i64>(5).unwrap_or(0),
                        sort_mode: r.get::<_, String>(6).unwrap_or_else(|_| "new".to_string()),
                        count,
                    })
                })
                .map_err(|e| format!("list playlists query: {e}"))?;
            for row in iter {
                match row {
                    Ok(rec) => playlists.push(rec),
                    Err(e) => return Err(format!("list playlists row error: {e}")),
                }
            }
        }

        let mut music_playlists = Vec::new();
        {
            let mut stmt = conn
                .prepare(
                    "SELECT p.id, p.name, p.source_url, p.created_at, p.updated_at,
                            (SELECT COUNT(*) FROM music_custom_playlist_tracks t WHERE t.playlist_id = p.id)
                     FROM music_custom_playlists p
                     ORDER BY p.updated_at DESC, p.created_at DESC",
                )
                .map_err(|e| format!("list music playlists prepare: {e}"))?;
            let iter = stmt
                .query_map([], |r| {
                    Ok(MusicPlaylistRecord {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        source_url: r.get(2)?,
                        created_at: r.get(3)?,
                        updated_at: r.get(4)?,
                        track_count: r.get::<_, i64>(5)?.max(0) as usize,
                    })
                })
                .map_err(|e| format!("list music playlists query: {e}"))?;
            for row in iter.flatten() {
                music_playlists.push(row);
            }
        }

        Ok(PlaylistsStatePayload {
            playlists,
            links,
            link_dates,
            music_playlists,
        })
    }

    pub fn create_playlist(&self, name: &str) -> Result<PlaylistRecord, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Название плейлиста не может быть пустым".to_string());
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let existing_id: Option<String> = conn
            .query_row(
                "SELECT id FROM playlists WHERE LOWER(TRIM(name)) = LOWER(TRIM(?1)) LIMIT 1",
                params![trimmed],
                |r| r.get(0),
            )
            .ok();
        if existing_id.is_some() {
            return Err(format!("Плейлист «{trimmed}» уже существует"));
        }
        let now = Utc::now().timestamp();
        let next_pos: i64 = conn
            .query_row("SELECT COALESCE(MAX(position), -1) + 1 FROM playlists", [], |r| r.get(0))
            .unwrap_or(0);
        let id = slugify_playlist_id(trimmed);
        conn.execute(
            "INSERT INTO playlists(id, name, is_system, revision, updated_at, position, sort_mode)
             VALUES(?1, ?2, 0, 1, ?3, ?4, 'new')",
            params![id, trimmed, now, next_pos],
        )
        .map_err(|e| format!("create_playlist error: {e}"))?;
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
        Ok(PlaylistRecord {
            id,
            name: trimmed.to_string(),
            is_system: false,
            revision: 1,
            updated_at: now,
            position: next_pos,
            sort_mode: "new".to_string(),
            count: 0,
        })
    }

    pub fn rename_playlist(&self, id: &str, name: &str) -> Result<(), String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Название плейлиста не может быть пустым".to_string());
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let duplicate: Option<String> = conn
            .query_row(
                "SELECT id FROM playlists WHERE LOWER(TRIM(name)) = LOWER(TRIM(?1)) AND id != ?2 LIMIT 1",
                params![trimmed, id],
                |r| r.get(0),
            )
            .ok();
        if duplicate.is_some() {
            return Err(format!("Плейлист «{trimmed}» уже существует"));
        }
        let now = Utc::now().timestamp();
        conn.execute(
            "UPDATE playlists SET name = ?2, revision = revision + 1, updated_at = ?3 WHERE id = ?1",
            params![id, trimmed, now],
        )
        .map_err(|e| format!("rename_playlist error: {e}"))?;
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
        Ok(())
    }

    pub fn delete_playlist(&self, id: &str) -> Result<(), String> {
        if id == PLAYLIST_MINE_ID || id == PLAYLIST_SHARED_ID {
            return Err("Системные плейлисты «Мой» и «Общее» нельзя удалить".to_string());
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        conn.execute("DELETE FROM playlist_torrents WHERE playlist_id = ?1", params![id])
            .ok();
        conn.execute(
            "DELETE FROM playlists WHERE id = ?1 AND is_system = 0",
            params![id],
        )
        .map_err(|e| format!("delete_playlist error: {e}"))?;
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
        Ok(())
    }

    pub fn reorder_playlists(&self, ids: &[String]) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let tx = conn.transaction().map_err(|e| format!("tx error: {e}"))?;
        for (idx, id) in ids.iter().enumerate() {
            tx.execute(
                "UPDATE playlists SET position = ?2 WHERE id = ?1",
                params![id, idx as i64],
            )
            .map_err(|e| format!("reorder_playlists error: {e}"))?;
        }
        tx.commit().map_err(|e| format!("tx commit error: {e}"))?;
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
        Ok(())
    }

    pub fn set_playlist_sort_mode(&self, id: &str, sort_mode: &str) -> Result<(), String> {
        let allowed = match sort_mode {
            "new" | "manual" | "name" | "seeds" | "size" | "kp" | "date" => sort_mode,
            _ => "new",
        };
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        conn.execute(
            "UPDATE playlists SET sort_mode = ?2 WHERE id = ?1",
            params![id, allowed],
        )
        .map_err(|e| format!("set_playlist_sort_mode error: {e}"))?;
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
        Ok(())
    }

    pub fn toggle_torrent_playlist(
        &self,
        playlist_id: &str,
        torrent_hash: &str,
        assigned: bool,
    ) -> Result<(), String> {
        let hash = torrent_hash.trim().to_lowercase();
        if hash.is_empty() {
            return Err("Пустой infohash".to_string());
        }
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM playlists WHERE id = ?1",
                params![playlist_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            return Err(format!("Плейлист «{playlist_id}» не найден в базе данных"));
        }
        if assigned {
            let now = Utc::now().timestamp();
            let next_pos: i64 = conn
                .query_row(
                    "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_torrents WHERE playlist_id = ?1",
                    params![playlist_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            conn.execute(
                "INSERT OR IGNORE INTO playlist_torrents(playlist_id, torrent_hash, added_at, position)
                 VALUES(?1, ?2, ?3, ?4)",
                params![playlist_id, hash, now, next_pos],
            )
            .map_err(|e| format!("assign playlist error: {e}"))?;
        } else {
            conn.execute(
                "DELETE FROM playlist_torrents WHERE playlist_id = ?1 AND torrent_hash = ?2",
                params![playlist_id, hash],
            )
            .map_err(|e| format!("remove playlist error: {e}"))?;
        }
        let _ = conn.execute(
            "UPDATE playlists SET revision = revision + 1, updated_at = ?2 WHERE id = ?1",
            params![playlist_id, Utc::now().timestamp()],
        );
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
        Ok(())
    }

    pub fn reorder_playlist_torrents(
        &self,
        playlist_id: &str,
        hashes: &[String],
    ) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let tx = conn.transaction().map_err(|e| format!("tx error: {e}"))?;
        for (idx, h) in hashes.iter().enumerate() {
            tx.execute(
                "UPDATE playlist_torrents SET position = ?3 WHERE playlist_id = ?1 AND torrent_hash = ?2",
                params![playlist_id, h.trim().to_lowercase(), idx as i64],
            )
            .map_err(|e| format!("reorder_playlist_torrents error: {e}"))?;
        }
        tx.execute(
            "UPDATE playlists SET sort_mode = 'manual' WHERE id = ?1",
            params![playlist_id],
        )
        .ok();
        tx.commit().map_err(|e| format!("tx commit error: {e}"))?;
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
        Ok(())
    }

    /// Reads an old Slint `app_data.db` in READ_ONLY mode and merges all playlists,
    /// torrent links, and custom music playlists (with exact `added_at` & `position` ordering).
    pub fn import_from_slint_db(&self, src_path: &Path) -> Result<PlaylistImportReport, String> {
        if !src_path.is_file() {
            return Err(format!("Файл не найден: {}", src_path.display()));
        }
        let src = Connection::open_with_flags(
            src_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| format!("Не удалось открыть SQLite {}: {e}", src_path.display()))?;

        let mut playlists_imported = 0usize;
        let mut links_imported = 0usize;
        let mut music_playlists_imported = 0usize;
        let mut music_tracks_imported = 0usize;

        let mut conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        ensure_playlist_tables(&conn)?;
        let tx = conn.transaction().map_err(|e| format!("tx error: {e}"))?;

        if has_table(&src, "playlists") {
            let has_pos = has_column(&src, "playlists", "position");
            let has_sort = has_column(&src, "playlists", "sort_mode");
            let sql = format!(
                "SELECT id, name, is_system, revision, updated_at, {}, {} FROM playlists ORDER BY is_system DESC, updated_at ASC",
                if has_pos { "position" } else { "0" },
                if has_sort { "sort_mode" } else { "'new'" }
            );
            let mut stmt = src
                .prepare(&sql)
                .map_err(|e| format!("Ошибка чтения таблицы playlists: {e}"))?;
            let now = Utc::now().timestamp();
            let iter = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1).unwrap_or_default(),
                        r.get::<_, i64>(2).unwrap_or(0),
                        r.get::<_, i64>(3).unwrap_or(1),
                        r.get::<_, i64>(4).unwrap_or(now),
                        r.get::<_, i64>(5).unwrap_or(0),
                        r.get::<_, String>(6).unwrap_or_else(|_| "new".to_string()),
                    ))
                })
                .map_err(|e| format!("Ошибка выборки playlists: {e}"))?;
            for (idx, row_res) in iter.enumerate() {
                let row = row_res.map_err(|e| format!("Ошибка строки playlists: {e}"))?;
                if row.0.trim().is_empty() || row.1.trim().is_empty() {
                    continue;
                }
                let pos = if has_pos { row.5 } else { idx as i64 };
                tx.execute(
                    "INSERT INTO playlists(id, name, is_system, revision, updated_at, position, sort_mode)
                     VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
                     ON CONFLICT(id) DO UPDATE SET
                       name = excluded.name,
                       revision = excluded.revision,
                       updated_at = excluded.updated_at,
                       position = excluded.position,
                       sort_mode = excluded.sort_mode",
                    params![row.0, row.1, row.2, row.3, row.4, pos, row.6],
                )
                .map_err(|e| format!("Ошибка сохранения плейлиста «{}»: {e}", row.1))?;
                playlists_imported += 1;
            }
        }

        if has_table(&src, "playlist_torrents") {
            let has_pos = has_column(&src, "playlist_torrents", "position");
            let sql = format!(
                "SELECT playlist_id, torrent_hash, added_at, {} FROM playlist_torrents ORDER BY {}added_at DESC",
                if has_pos { "position" } else { "0" },
                if has_pos { "position ASC, " } else { "" }
            );
            let mut stmt = src
                .prepare(&sql)
                .map_err(|e| format!("Ошибка чтения playlist_torrents: {e}"))?;
            let now = Utc::now().timestamp();
            let iter = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2).unwrap_or(now),
                        r.get::<_, i64>(3).unwrap_or(0),
                    ))
                })
                .map_err(|e| format!("Ошибка выборки playlist_torrents: {e}"))?;
            let mut counters: HashMap<String, i64> = HashMap::new();
            for row_res in iter {
                let row = row_res.map_err(|e| format!("Ошибка строки playlist_torrents: {e}"))?;
                let hash = row.1.trim().to_lowercase();
                if row.0.trim().is_empty() || hash.is_empty() {
                    continue;
                }
                let pos = if has_pos {
                    row.3
                } else {
                    let c = counters.entry(row.0.clone()).or_insert(0);
                    let cur = *c;
                    *c += 1;
                    cur
                };
                tx.execute(
                    "INSERT OR REPLACE INTO playlist_torrents(playlist_id, torrent_hash, added_at, position)
                     VALUES(?1, ?2, ?3, ?4)",
                    params![row.0, hash, row.2, pos],
                )
                .map_err(|e| format!("Ошибка сохранения связи плейлиста: {e}"))?;
                links_imported += 1;
            }
        }

        if has_table(&src, "music_custom_playlists") {
            let mut stmt = src
                .prepare("SELECT id, name, source_url, created_at, updated_at FROM music_custom_playlists")
                .map_err(|e| format!("Ошибка чтения music_custom_playlists: {e}"))?;
            let now = Utc::now().timestamp();
            let iter = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1).unwrap_or_default(),
                        r.get::<_, String>(2).unwrap_or_default(),
                        r.get::<_, i64>(3).unwrap_or(now),
                        r.get::<_, i64>(4).unwrap_or(now),
                    ))
                })
                .map_err(|e| format!("Ошибка выборки music_custom_playlists: {e}"))?;
            for row_res in iter {
                let row = row_res.map_err(|e| format!("Ошибка строки music_custom_playlists: {e}"))?;
                tx.execute(
                    "INSERT INTO music_custom_playlists(id, name, source_url, created_at, updated_at)
                     VALUES(?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(id) DO UPDATE SET
                       name = excluded.name,
                       source_url = excluded.source_url,
                       updated_at = excluded.updated_at",
                    params![row.0, row.1, row.2, row.3, row.4],
                )
                .map_err(|e| format!("Ошибка сохранения муз. плейлиста «{}»: {e}", row.1))?;
                music_playlists_imported += 1;
            }
        }

        if has_table(&src, "music_custom_playlist_tracks") {
            let mut stmt = src
                .prepare("SELECT playlist_id, track_id, position, added_at, track_json FROM music_custom_playlist_tracks")
                .map_err(|e| format!("Ошибка чтения music_custom_playlist_tracks: {e}"))?;
            let now = Utc::now().timestamp();
            let iter = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2).unwrap_or(0),
                        r.get::<_, i64>(3).unwrap_or(now),
                        r.get::<_, String>(4).unwrap_or_else(|_| "{}".to_string()),
                    ))
                })
                .map_err(|e| format!("Ошибка выборки music_custom_playlist_tracks: {e}"))?;
            for row_res in iter {
                let row = row_res.map_err(|e| format!("Ошибка строки music_custom_playlist_tracks: {e}"))?;
                tx.execute(
                    "INSERT OR REPLACE INTO music_custom_playlist_tracks(playlist_id, track_id, position, added_at, track_json)
                     VALUES(?1, ?2, ?3, ?4, ?5)",
                    params![row.0, row.1, row.2, row.3, row.4],
                )
                .map_err(|e| format!("Ошибка сохранения трека муз. плейлиста: {e}"))?;
                music_tracks_imported += 1;
            }
        }

        tx.commit().map_err(|e| format!("tx commit error: {e}"))?;
        // Resolve name duplicates immediately so imported playlists do not disappear/merge unexpectedly on restart.
        deduplicate_playlists(&conn);
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(FULL);");
        Ok(PlaylistImportReport {
            source_path: src_path.to_string_lossy().to_string(),
            playlists_imported,
            links_imported,
            music_playlists_imported,
            music_tracks_imported,
        })
    }

    pub fn export_playlists_json(&self, userdata_dir: &Path) -> Result<PlaylistExportResult, String> {
        let dir = userdata_dir.join("Exports");
        fs::create_dir_all(&dir).map_err(|e| format!("Cannot create Exports dir: {e}"))?;
        let stamp = Local::now().format("%Y%m%d_%H%M%S");
        let path = dir.join(format!("asrx_playlists_{stamp}.json"));

        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let mut playlists = Vec::new();
        {
            let mut stmt = conn
                .prepare("SELECT id, name, is_system, revision, updated_at, position, sort_mode FROM playlists ORDER BY position ASC")
                .map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map([], |r| {
                    Ok(json!({
                        "id": r.get::<_, String>(0)?,
                        "name": r.get::<_, String>(1)?,
                        "is_system": r.get::<_, i64>(2)? != 0,
                        "revision": r.get::<_, i64>(3)?,
                        "updated_at": r.get::<_, i64>(4)?,
                        "position": r.get::<_, i64>(5)?,
                        "sort_mode": r.get::<_, String>(6)?,
                    }))
                })
                .map_err(|e| e.to_string())?;
            for item in iter.flatten() {
                playlists.push(item);
            }
        }
        let mut links = Vec::new();
        {
            let mut stmt = conn
                .prepare("SELECT playlist_id, torrent_hash, added_at, position FROM playlist_torrents ORDER BY position ASC, added_at DESC")
                .map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map([], |r| {
                    Ok(json!({
                        "playlist_id": r.get::<_, String>(0)?,
                        "torrent_hash": r.get::<_, String>(1)?,
                        "added_at": r.get::<_, i64>(2)?,
                        "position": r.get::<_, i64>(3)?,
                    }))
                })
                .map_err(|e| e.to_string())?;
            for item in iter.flatten() {
                links.push(item);
            }
        }
        let payload = json!({
            "format": "asrx_playlists_v1",
            "exported_at": Utc::now().timestamp(),
            "playlists": playlists,
            "links": links,
        });
        let encoded = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
        fs::write(&path, encoded.as_bytes()).map_err(|e| e.to_string())?;
        Ok(PlaylistExportResult {
            path: path.to_string_lossy().to_string(),
            playlists_count: playlists.len(),
            items_count: links.len(),
        })
    }

    pub fn import_playlists_json(&self, path: &Path) -> Result<PlaylistImportReport, String> {
        let raw = fs::read_to_string(path).map_err(|e| format!("Не удалось прочитать JSON: {e}"))?;
        let val: Value = serde_json::from_str(&raw).map_err(|e| format!("Некорректный JSON: {e}"))?;

        let mut playlists_imported = 0usize;
        let mut links_imported = 0usize;
        let mut conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        ensure_playlist_tables(&conn)?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;

        if let Some(arr) = val.get("playlists").and_then(|v| v.as_array()) {
            for (idx, p) in arr.iter().enumerate() {
                let Some(id) = p.get("id").and_then(|v| v.as_str()) else { continue };
                let Some(name) = p.get("name").and_then(|v| v.as_str()) else { continue };
                let is_sys = if p.get("is_system").and_then(|v| v.as_bool()).unwrap_or(false) { 1i64 } else { 0i64 };
                let rev = p.get("revision").and_then(|v| v.as_i64()).unwrap_or(1);
                let upd = p.get("updated_at").and_then(|v| v.as_i64()).unwrap_or_else(|| Utc::now().timestamp());
                let pos = p.get("position").and_then(|v| v.as_i64()).unwrap_or(idx as i64);
                let sort = p.get("sort_mode").and_then(|v| v.as_str()).unwrap_or("new");
                tx.execute(
                    "INSERT INTO playlists(id, name, is_system, revision, updated_at, position, sort_mode)
                     VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
                     ON CONFLICT(id) DO UPDATE SET
                       name = excluded.name,
                       revision = excluded.revision,
                       updated_at = excluded.updated_at,
                       position = excluded.position,
                       sort_mode = excluded.sort_mode",
                    params![id, name, is_sys, rev, upd, pos, sort],
                )
                .map_err(|e| format!("Ошибка сохранения плейлиста «{name}»: {e}"))?;
                playlists_imported += 1;
            }
        }
        if let Some(arr) = val.get("links").and_then(|v| v.as_array()) {
            for (idx, l) in arr.iter().enumerate() {
                let Some(pid) = l.get("playlist_id").and_then(|v| v.as_str()) else { continue };
                let Some(hash) = l.get("torrent_hash").and_then(|v| v.as_str()) else { continue };
                let hash_low = hash.trim().to_lowercase();
                if pid.trim().is_empty() || hash_low.is_empty() {
                    continue;
                }
                let added = l.get("added_at").and_then(|v| v.as_i64()).unwrap_or_else(|| Utc::now().timestamp());
                let pos = l.get("position").and_then(|v| v.as_i64()).unwrap_or(idx as i64);
                tx.execute(
                    "INSERT OR REPLACE INTO playlist_torrents(playlist_id, torrent_hash, added_at, position)
                     VALUES(?1, ?2, ?3, ?4)",
                    params![pid, hash_low, added, pos],
                )
                .map_err(|e| format!("Ошибка сохранения связи плейлиста: {e}"))?;
                links_imported += 1;
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        deduplicate_playlists(&conn);
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(FULL);");
        Ok(PlaylistImportReport {
            source_path: path.to_string_lossy().to_string(),
            playlists_imported,
            links_imported,
            music_playlists_imported: 0,
            music_tracks_imported: 0,
        })
    }

    pub fn export_m3u_file(
        userdata_dir: &Path,
        matrix_url: &str,
        playlist_name: &str,
        items: &[(String, String)],
    ) -> Result<PlaylistExportResult, String> {
        let dir = userdata_dir.join("Exports");
        fs::create_dir_all(&dir).map_err(|e| format!("Cannot create Exports dir: {e}"))?;
        let safe_name: String = playlist_name
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c == ' ')
            .collect::<String>()
            .trim()
            .replace(' ', "_");
        let stamp = Local::now().format("%Y%m%d_%H%M%S");
        let file_name = if safe_name.is_empty() {
            format!("asrx_{stamp}.m3u")
        } else {
            format!("asrx_{safe_name}_{stamp}.m3u")
        };
        let path = dir.join(file_name);
        let base = matrix_url.trim_end_matches('/');
        let mut out = String::from("#EXTM3U\n");
        for (title, hash) in items {
            let clean_title = title.replace('\n', " ").replace('\r', " ");
            out.push_str(&format!("#EXTINF:-1,{clean_title}\n"));
            out.push_str(&format!("{base}/stream?link={}&index=1&play\n", hash.trim()));
        }
        fs::write(&path, out.as_bytes()).map_err(|e| e.to_string())?;
        Ok(PlaylistExportResult {
            path: path.to_string_lossy().to_string(),
            playlists_count: 1,
            items_count: items.len(),
        })
    }
}
