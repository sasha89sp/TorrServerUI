//! Slint SQLite import + JSON / M3U playlist export/import operations (split from db_playlists.rs).

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use chrono::{Local, Utc};
use rusqlite::{params, Connection, OpenFlags};
use serde_json::{json, Value};

use crate::backend::db::AppDb;
use crate::backend::db_playlists::{
    deduplicate_playlists, ensure_playlist_tables, has_column, has_table, slugify_playlist_id,
    PlaylistExportResult, PlaylistImportReport, PLAYLIST_MINE_ID, PLAYLIST_SHARED_ID,
};

impl AppDb {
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
