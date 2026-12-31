//! SQLite persistence for unified playback position/episode (`asrx_media_state` columns)
//! and built-in browser bookmarks (`asrx_browser_bookmarks`).

use std::path::Path;

use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::backend::db::AppDb;

#[derive(Debug, Clone, Deserialize)]
pub struct SaveMediaPositionInput {
    pub infohash: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub position_secs: i64,
    #[serde(default)]
    pub duration_secs: i64,
    #[serde(default)]
    pub episode_idx: i64,
    #[serde(default)]
    pub episode_label: String,
    #[serde(default)]
    pub source: String,
    /// When true, clears any previously stored episode label/index (e.g. old `С1` on a movie).
    #[serde(default)]
    pub is_movie: bool,
    /// Optional raw filename or playlist item title for smart `S01E03` / `1x03` parsing.
    #[serde(default)]
    pub file_name: String,
    /// Optional total number of episodes/video files in the torrent.
    #[serde(default)]
    pub total_episodes: i64,
    /// Optional client label (e.g. `Samsung TV (192.168.1.42)`).
    #[serde(default)]
    pub device_label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SaveMediaPositionResult {
    pub infohash: String,
    pub resume_text: String,
    pub auto_watched: bool,
    pub position_secs: i64,
    pub duration_secs: i64,
    pub episode_idx: i64,
    pub episode_label: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct EpisodeSavedPosition {
    pub position_secs: i64,
    pub duration_secs: i64,
    pub episode_idx: i64,
    pub episode_label: String,
    pub watched: bool,
}

pub fn emit_media_position_updated(
    app_opt: Option<&tauri::AppHandle>,
    source: &str,
    res: &SaveMediaPositionResult,
) {
    let Some(app) = app_opt else {
        return;
    };
    use tauri::Emitter;
    let payload = json!({
        "infohash": res.infohash,
        "resume_text": res.resume_text,
        "auto_watched": res.auto_watched,
        "position_secs": res.position_secs,
        "duration_secs": res.duration_secs,
        "episode_idx": res.episode_idx,
        "episode_label": res.episode_label,
        "source": source,
    });
    let _ = app.emit("asrx://media-position-updated", payload);
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserBookmark {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub created_at: i64,
}

pub fn ensure_media_pos_columns(conn: &Connection) -> Result<(), String> {
    let mut existing: Vec<String> = Vec::new();
    {
        let mut stmt = conn
            .prepare("PRAGMA table_info(asrx_media_state)")
            .map_err(|e| format!("PRAGMA table_info(asrx_media_state) failed: {e}"))?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .map_err(|e| format!("query table_info failed: {e}"))?;
        for r in rows.flatten() {
            existing.push(r.to_ascii_lowercase());
        }
    }
    let additions = [
        ("position_secs", "INTEGER NOT NULL DEFAULT 0"),
        ("duration_secs", "INTEGER NOT NULL DEFAULT 0"),
        ("episode_idx", "INTEGER NOT NULL DEFAULT 0"),
        ("episode_label", "TEXT NOT NULL DEFAULT ''"),
        ("resume_text", "TEXT NOT NULL DEFAULT ''"),
        ("last_source", "TEXT NOT NULL DEFAULT ''"),
    ];
    for (col, ddl) in additions {
        if !existing.iter().any(|c| c == col) {
            let sql = format!("ALTER TABLE asrx_media_state ADD COLUMN {col} {ddl}");
            conn.execute(&sql, [])
                .map_err(|e| format!("ALTER TABLE asrx_media_state ADD {col} failed: {e}"))?;
        }
    }
    Ok(())
}

pub fn ensure_browser_bookmarks_table(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS asrx_browser_bookmarks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            url TEXT UNIQUE NOT NULL,
            title TEXT NOT NULL,
            created_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_asrx_browser_bm_created
            ON asrx_browser_bookmarks(created_at DESC);",
    )
    .map_err(|e| format!("ensure_browser_bookmarks_table error: {e}"))
}

pub fn format_secs_clock(secs: i64) -> String {
    let s = secs.max(0);
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let r = s % 60;
    if h > 0 {
        format!("{h}:{m:02}:{r:02}")
    } else {
        format!("{m:02}:{r:02}")
    }
}

pub fn format_resume_text(pos_secs: i64, episode_idx: i64, episode_label: &str) -> String {
    let ep = if !episode_label.trim().is_empty() {
        episode_label.trim().to_string()
    } else if episode_idx > 0 {
        format!("С{episode_idx}")
    } else {
        String::new()
    };
    let time = if pos_secs >= 5 {
        format_secs_clock(pos_secs)
    } else {
        String::new()
    };
    match (ep.is_empty(), time.is_empty()) {
        (false, false) => format!("{ep} · {time}"),
        (false, true) => ep,
        (true, false) => time,
        (true, true) => String::new(),
    }
}

pub fn apply_media_position(
    conn: &Connection,
    input: &SaveMediaPositionInput,
) -> Result<SaveMediaPositionResult, String> {
    let hash = input.infohash.trim().to_lowercase();
    if hash.is_empty() {
        return Err("infohash пуст".to_string());
    }
    let pos = input.position_secs.max(0);
    let dur = input.duration_secs.max(0);
    let ep_idx = input.episode_idx.max(0);
    let ep_label = input.episode_label.trim().to_string();
    let src = input.source.trim().to_string();
    let now = Utc::now().timestamp();

    // Preserve previous episode/duration if the current update omitted them.
    let (prev_pos, prev_dur, prev_ep_idx, prev_ep_label, prev_watched): (i64, i64, i64, String, i64) =
        conn.query_row(
            "SELECT position_secs, duration_secs, episode_idx, episode_label, watched
             FROM asrx_media_state WHERE infohash = ?1",
            params![hash],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap_or((0, 0, 0, String::new(), 0));

    let parsed_ep = if input.is_movie {
        None
    } else {
        crate::backend::db_episodes::parse_episode_code(&input.file_name)
            .or_else(|| crate::backend::db_episodes::parse_episode_code(&ep_label))
            .or_else(|| crate::backend::db_episodes::parse_episode_code(&input.title))
    };
    let final_ep_idx = if input.is_movie {
        0
    } else if ep_idx > 0 {
        ep_idx
    } else if let Some((_, ep_num, _)) = parsed_ep {
        ep_num
    } else {
        prev_ep_idx
    };
    let switching_episode = !input.is_movie && final_ep_idx > 0 && prev_ep_idx > 0 && final_ep_idx != prev_ep_idx;
    let saved_ep = if pos == 0 && !input.is_movie && final_ep_idx > 0 {
        crate::backend::db_episodes::get_episode_saved_position(conn, &hash, final_ep_idx)
    } else {
        None
    };
    let final_pos = if pos > 0 {
        pos
    } else if let Some((ep_pos, _, _, _)) = saved_ep {
        if ep_pos > 0 { ep_pos } else if switching_episode { 0 } else { prev_pos }
    } else if switching_episode {
        0
    } else {
        prev_pos
    };
    let final_dur = if dur > 0 {
        dur
    } else if let Some((_, ep_dur, _, _)) = saved_ep {
        if ep_dur > 0 { ep_dur } else if switching_episode { 0 } else { prev_dur }
    } else if switching_episode {
        0
    } else {
        prev_dur
    };
    let final_ep_label = if input.is_movie {
        String::new()
    } else if let Some((_, _, code)) = parsed_ep {
        code
    } else if !ep_label.is_empty() {
        ep_label
    } else if ep_idx > 0 && ep_idx != prev_ep_idx {
        String::new()
    } else {
        prev_ep_label
    };

    let ep_auto_watched = final_dur >= 30 && final_pos.saturating_mul(100) >= final_dur.saturating_mul(90);
    let ep_sum = crate::backend::db_episodes::upsert_episode_progress(
        conn,
        &hash,
        final_ep_idx,
        &final_ep_label,
        final_pos,
        final_dur,
        ep_auto_watched,
        &input.device_label,
        &src,
    )
    .unwrap_or_default();

    let total_eps = input.total_episodes.max(ep_sum.total_known);
    let series_mode = !input.is_movie && (final_ep_idx > 0 || ep_sum.episodes.len() > 1 || total_eps > 1);
    let auto_watched = if series_mode {
        input.total_episodes > 1 && ep_sum.watched_count >= input.total_episodes
    } else {
        ep_auto_watched
    };
    let resume_text = if series_mode {
        crate::backend::db_episodes::format_series_resume_text(
            final_pos,
            final_ep_idx,
            &final_ep_label,
            ep_sum.watched_count,
            total_eps,
        )
    } else {
        format_resume_text(final_pos, 0, "")
    };
    let watched_i = if prev_watched != 0 || auto_watched { 1i64 } else { 0i64 };

    conn.execute(
        "INSERT INTO asrx_media_state(
            infohash, watched, position_secs, duration_secs, episode_idx, episode_label,
            resume_text, last_source, updated_at
         ) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(infohash) DO UPDATE SET
            watched = MAX(asrx_media_state.watched, excluded.watched),
            position_secs = excluded.position_secs,
            duration_secs = excluded.duration_secs,
            episode_idx = excluded.episode_idx,
            episode_label = excluded.episode_label,
            resume_text = excluded.resume_text,
            last_source = CASE WHEN excluded.last_source != '' THEN excluded.last_source ELSE asrx_media_state.last_source END,
            updated_at = excluded.updated_at",
        params![
            hash,
            watched_i,
            final_pos,
            final_dur,
            final_ep_idx,
            final_ep_label,
            resume_text,
            src,
            now
        ],
    )
    .map_err(|e| format!("save_media_position error: {e}"))?;

    Ok(SaveMediaPositionResult {
        infohash: hash,
        resume_text,
        auto_watched: auto_watched && prev_watched == 0,
        position_secs: final_pos,
        duration_secs: final_dur,
        episode_idx: final_ep_idx,
        episode_label: final_ep_label,
    })
}

pub fn save_position_and_history_from_userdata(
    userdata_dir: &Path,
    input: &SaveMediaPositionInput,
    record_history_if_missing: bool,
) -> Result<SaveMediaPositionResult, String> {
    let db_path = userdata_dir.join("app_data.db");
    let conn = Connection::open(&db_path).map_err(|e| format!("open db failed: {e}"))?;
    let _ = conn.execute_batch("PRAGMA busy_timeout = 5000;");
    ensure_media_pos_columns(&conn)?;
    let res = apply_media_position(&conn, input)?;
    if record_history_if_missing && !input.infohash.trim().is_empty() {
        let hash = input.infohash.trim().to_lowercase();
        let now = Utc::now().timestamp();
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(1) FROM asrx_history WHERE infohash = ?1",
                params![hash],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            let title = if input.title.trim().is_empty() {
                format!("{}…", hash.chars().take(10).collect::<String>())
            } else {
                input.title.trim().to_string()
            };
            let poster_code: String = title
                .chars()
                .filter(|c| c.is_alphanumeric())
                .take(2)
                .collect::<String>()
                .to_uppercase();
            let src_label = if input.source.is_empty() { "LAN" } else { input.source.as_str() };
            let payload = json!({
                "id": format!("his-{hash}"),
                "infohash": hash,
                "title": title,
                "raw_name": title,
                "year": 0,
                "studio": src_label,
                "tracker": src_label,
                "playlist": "История",
                "quality": "—",
                "hdr": "—",
                "kp": null,
                "imdb": null,
                "seeds": 0,
                "leechers": 0,
                "peers": 0,
                "size_gb": 0.0,
                "downloaded_gb": 0.0,
                "speed_dl_mb": 0.0,
                "speed_ul_mb": 0.0,
                "progress": 0,
                "ratio": 0.0,
                "eta": "—",
                "in_lib": false,
                "watched": false,
                "opens": 1,
                "poster_tint": "148, 163, 184",
                "poster_code": if poster_code.is_empty() { "HS" } else { poster_code.as_str() },
                "note": "",
                "files": [],
                "description": "",
                "resume": res.resume_text,
                "status": "Просмотр",
                "type": if input.episode_idx > 0 { "Сериал" } else { "Фильм" },
            });
            let _ = conn.execute(
                "INSERT INTO asrx_history(infohash, title, payload_json, opened_at) VALUES(?1, ?2, ?3, ?4)",
                params![hash, title, payload.to_string(), now],
            );
        }
    }
    Ok(res)
}

impl AppDb {
    pub fn save_media_position(&self, input: &SaveMediaPositionInput) -> Result<SaveMediaPositionResult, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        ensure_media_pos_columns(&conn)?;
        apply_media_position(&conn, input)
    }

    pub fn get_episode_saved_position(&self, infohash: &str, file_index: i64) -> Result<EpisodeSavedPosition, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        ensure_media_pos_columns(&conn)?;
        let hash = infohash.trim().to_lowercase();
        if hash.is_empty() {
            return Ok(EpisodeSavedPosition::default());
        }
        let target_idx = file_index.max(0);
        if let Some((pos, dur, code, watched)) =
            crate::backend::db_episodes::get_episode_saved_position(&conn, &hash, target_idx)
        {
            if pos > 0 || watched {
                return Ok(EpisodeSavedPosition {
                    position_secs: pos,
                    duration_secs: dur,
                    episode_idx: target_idx,
                    episode_label: code,
                    watched,
                });
            }
        }
        let (st_pos, st_dur, st_ep, st_label, st_watched): (i64, i64, i64, String, i64) = conn
            .query_row(
                "SELECT position_secs, duration_secs, episode_idx, episode_label, watched
                 FROM asrx_media_state WHERE infohash = ?1",
                params![hash],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap_or((0, 0, 0, String::new(), 0));
        if target_idx == 0 || st_ep == target_idx || (st_ep == 0 && target_idx <= 1) {
            return Ok(EpisodeSavedPosition {
                position_secs: st_pos,
                duration_secs: st_dur,
                episode_idx: if st_ep > 0 { st_ep } else { target_idx },
                episode_label: st_label,
                watched: st_watched != 0,
            });
        }
        Ok(EpisodeSavedPosition {
            episode_idx: target_idx,
            ..EpisodeSavedPosition::default()
        })
    }

    pub fn list_browser_bookmarks(&self) -> Result<Vec<BrowserBookmark>, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        ensure_browser_bookmarks_table(&conn)?;
        let mut stmt = conn
            .prepare(
                "SELECT id, url, title, created_at
                 FROM asrx_browser_bookmarks
                 ORDER BY created_at DESC
                 LIMIT 200",
            )
            .map_err(|e| format!("list_browser_bookmarks prepare: {e}"))?;
        let rows = stmt
            .query_map([], |r| {
                Ok(BrowserBookmark {
                    id: r.get(0)?,
                    url: r.get(1)?,
                    title: r.get(2)?,
                    created_at: r.get(3)?,
                })
            })
            .map_err(|e| format!("list_browser_bookmarks query: {e}"))?;
        Ok(rows.flatten().collect())
    }

    pub fn add_browser_bookmark(&self, url: &str, title: &str) -> Result<Vec<BrowserBookmark>, String> {
        let u = url.trim();
        if !u.starts_with("http://") && !u.starts_with("https://") {
            return Err("Закладка должна начинаться с http:// или https://".to_string());
        }
        let t = if title.trim().is_empty() { u } else { title.trim() };
        let now = Utc::now().timestamp();
        {
            let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
            ensure_browser_bookmarks_table(&conn)?;
            conn.execute(
                "INSERT INTO asrx_browser_bookmarks(url, title, created_at) VALUES(?1, ?2, ?3)
                 ON CONFLICT(url) DO UPDATE SET title = excluded.title, created_at = excluded.created_at",
                params![u, t, now],
            )
            .map_err(|e| format!("add_browser_bookmark error: {e}"))?;
        }
        self.list_browser_bookmarks()
    }

    pub fn remove_browser_bookmark(&self, url: &str) -> Result<Vec<BrowserBookmark>, String> {
        {
            let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
            ensure_browser_bookmarks_table(&conn)?;
            conn.execute(
                "DELETE FROM asrx_browser_bookmarks WHERE url = ?1",
                params![url.trim()],
            )
            .map_err(|e| format!("remove_browser_bookmark error: {e}"))?;
        }
        self.list_browser_bookmarks()
    }
}
