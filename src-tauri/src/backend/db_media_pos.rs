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
    /// Client/event UTC timestamp (ms or legacy s) used for Last-Write-Wins merging.
    #[serde(default)]
    pub pos_updated_at: i64,
    /// True for exact player timestamps (mpv/VLC/Lampa/HLS/DLNA remote); false for approximate Range estimates.
    #[serde(default)]
    pub is_exact: Option<bool>,
    /// Explicit user reset to 0s (restart from beginning) vs omitted position field.
    #[serde(default)]
    pub reset_position: bool,
    /// Cross-release canonical media key (e.g. `kp:12345:0` or `kp:12345:s01e02` or `tt:tt123:0`).
    #[serde(default)]
    pub canonical_key: String,
    /// Optional progress percentage (0..=100) for approximate DLNA Range estimates without known duration.
    #[serde(default)]
    pub progress_pct: i64,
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
    #[serde(default)]
    pub pos_updated_at: i64,
    #[serde(default = "default_true")]
    pub is_exact: bool,
    #[serde(default)]
    pub canonical_key: String,
    #[serde(default)]
    pub progress_pct: i64,
    #[serde(default)]
    pub stale_ignored: bool,
    #[serde(default)]
    pub approx_blocked: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct EpisodeSavedPosition {
    pub position_secs: i64,
    pub duration_secs: i64,
    pub episode_idx: i64,
    pub episode_label: String,
    pub watched: bool,
    #[serde(default)]
    pub pos_updated_at: i64,
    #[serde(default = "default_true")]
    pub is_exact: bool,
    #[serde(default)]
    pub canonical_key: String,
    #[serde(default)]
    pub progress_pct: i64,
    #[serde(default)]
    pub last_device: String,
    #[serde(default)]
    pub last_source: String,
    #[serde(default)]
    pub from_canonical: bool,
    #[serde(default)]
    pub source_infohash: String,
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
        "pos_updated_at": res.pos_updated_at,
        "is_exact": res.is_exact,
        "canonical_key": res.canonical_key,
        "progress_pct": res.progress_pct,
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
        ("pos_updated_at", "INTEGER NOT NULL DEFAULT 0"),
        ("pos_is_exact", "INTEGER NOT NULL DEFAULT 1"),
        ("canonical_key", "TEXT NOT NULL DEFAULT ''"),
        ("progress_pct", "INTEGER NOT NULL DEFAULT 0"),
    ];
    for (col, ddl) in additions {
        if !existing.iter().any(|c| c == col) {
            let sql = format!("ALTER TABLE asrx_media_state ADD COLUMN {col} {ddl}");
            conn.execute(&sql, [])
                .map_err(|e| format!("ALTER TABLE asrx_media_state ADD {col} failed: {e}"))?;
        }
    }
    let _ = conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_asrx_state_canonical
         ON asrx_media_state(canonical_key, pos_updated_at DESC)",
        [],
    );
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
    let now_s = Utc::now().timestamp();
    let incoming_exact = input.is_exact.unwrap_or(true);
    let incoming_ts_ms = if input.pos_updated_at > 0 {
        crate::backend::db_episodes::normalize_ts_ms(input.pos_updated_at)
    } else {
        Utc::now().timestamp_millis()
    };
    let incoming_canon = input.canonical_key.trim().to_ascii_lowercase();
    let incoming_pct = input.progress_pct.clamp(0, 100);

    // Preserve previous episode/duration/position metadata if the current update omitted them.
    let prev: (i64, i64, i64, String, i64, i64, i64, String, i64, String, String) = conn
        .query_row(
            "SELECT position_secs, duration_secs, episode_idx, episode_label, watched,
                    pos_updated_at, pos_is_exact, canonical_key, progress_pct, last_source, resume_text
             FROM asrx_media_state WHERE infohash = ?1",
            params![hash],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                ))
            },
        )
        .unwrap_or((0, 0, 0, String::new(), 0, 0, 1, String::new(), 0, String::new(), String::new()));

    let prev_pos = prev.0;
    let prev_dur = prev.1;
    let prev_ep_idx = prev.2;
    let prev_ep_label = prev.3;
    let prev_watched = prev.4;
    let prev_ts_ms = crate::backend::db_episodes::normalize_ts_ms(prev.5);
    let prev_exact = prev.6 != 0;
    let prev_canon = prev.7;
    let prev_pct = prev.8;
    let prev_src = prev.9;
    let prev_resume_text = prev.10;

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
    let switching_episode =
        !input.is_movie && final_ep_idx > 0 && prev_ep_idx > 0 && final_ep_idx != prev_ep_idx;
    let saved_ep = if pos == 0 && !input.reset_position && !input.is_movie && final_ep_idx > 0 {
        crate::backend::db_episodes::get_episode_saved_position(conn, &hash, final_ep_idx)
    } else {
        None
    };

    let incoming_has_pos = pos > 0 || input.reset_position || incoming_pct > 0;
    let mut stale_ignored = false;
    let mut approx_blocked = false;

    if !input.reset_position && incoming_has_pos {
        if !incoming_exact && prev_exact && prev_pos >= 5 && !switching_episode {
            let newer_enough =
                input.pos_updated_at == 0 || prev_ts_ms == 0 || incoming_ts_ms > prev_ts_ms + 30_000;
            let prev_approx_pct = if prev_dur > 0 {
                (prev_pos.saturating_mul(100) / prev_dur).clamp(0, 100)
            } else {
                prev_pct
            };
            let substantially_ahead = incoming_pct >= 92
                || (prev_dur > 0 && incoming_pct >= prev_approx_pct + 15)
                || (prev_dur == 0 && prev_pos < 300 && incoming_pct >= 25);
            if !(newer_enough && substantially_ahead) {
                approx_blocked = true;
            }
        } else if input.pos_updated_at > 0 && prev_ts_ms > 0 && incoming_ts_ms < prev_ts_ms {
            stale_ignored = true;
        }
    }

    let approx_replacing = !incoming_exact && pos == 0 && incoming_pct > 0 && !approx_blocked && !stale_ignored;

    let final_pos = if input.reset_position || approx_replacing {
        0
    } else if stale_ignored || approx_blocked {
        prev_pos
    } else if pos > 0 {
        pos
    } else if let Some((ep_pos, _, _, _)) = saved_ep {
        if ep_pos > 0 {
            ep_pos
        } else if switching_episode {
            0
        } else {
            prev_pos
        }
    } else if switching_episode {
        0
    } else {
        prev_pos
    };

    let final_dur = if stale_ignored || approx_blocked {
        if dur > 0 { dur } else { prev_dur }
    } else if dur > 0 {
        dur
    } else if let Some((_, ep_dur, _, _)) = saved_ep {
        if ep_dur > 0 {
            ep_dur
        } else if switching_episode {
            0
        } else {
            prev_dur
        }
    } else if switching_episode {
        0
    } else {
        prev_dur
    };

    let final_ep_label = if input.is_movie {
        String::new()
    } else if stale_ignored || approx_blocked {
        prev_ep_label
    } else if let Some((_, _, code)) = parsed_ep {
        code
    } else if !ep_label.is_empty() {
        ep_label
    } else if ep_idx > 0 && ep_idx != prev_ep_idx {
        String::new()
    } else {
        prev_ep_label
    };

    let final_canon = if !incoming_canon.is_empty() {
        incoming_canon.clone()
    } else {
        prev_canon
    };

    let final_pct = if input.reset_position {
        0
    } else if stale_ignored || approx_blocked {
        prev_pct
    } else if approx_replacing {
        incoming_pct
    } else if final_dur > 0 && final_pos > 0 {
        (final_pos.saturating_mul(100) / final_dur).clamp(0, 100)
    } else if incoming_pct > 0 {
        incoming_pct
    } else if switching_episode {
        0
    } else {
        prev_pct
    };

    let (final_ts_ms, final_exact, final_src) = if input.reset_position {
        (incoming_ts_ms, true, if src.is_empty() { prev_src } else { src.clone() })
    } else if stale_ignored || approx_blocked || !incoming_has_pos {
        (
            prev_ts_ms,
            prev_exact,
            if prev_src.is_empty() { src.clone() } else { prev_src },
        )
    } else {
        (
            incoming_ts_ms.max(prev_ts_ms),
            incoming_exact,
            if src.is_empty() { prev_src } else { src.clone() },
        )
    };

    let ep_auto_watched = (final_dur >= 30
        && final_pos.saturating_mul(100) >= final_dur.saturating_mul(90))
        || (!final_exact
            && final_pos < 5
            && final_pct >= 92
            && !approx_blocked
            && !stale_ignored);
    let ep_sum = crate::backend::db_episodes::upsert_episode_progress_v2(
        conn,
        &crate::backend::db_episodes::EpisodeUpsertArgs {
            infohash: &hash,
            file_index: if stale_ignored || approx_blocked { prev_ep_idx } else { final_ep_idx },
            ep_code_raw: &final_ep_label,
            pos_secs: if input.reset_position {
                0
            } else if stale_ignored || approx_blocked {
                0
            } else {
                pos
            },
            dur_secs: dur,
            watched_hint: ep_auto_watched,
            device: &input.device_label,
            source: &src,
            pos_updated_at_ms: if input.pos_updated_at > 0 { incoming_ts_ms } else { 0 },
            is_exact: incoming_exact,
            reset_position: input.reset_position,
            canonical_key: &final_canon,
            progress_pct: incoming_pct,
        },
    )
    .unwrap_or_default();

    let total_eps = input.total_episodes.max(ep_sum.total_known);
    let series_mode =
        !input.is_movie && (final_ep_idx > 0 || ep_sum.episodes.len() > 1 || total_eps > 1);
    let auto_watched = if series_mode {
        input.total_episodes > 1 && ep_sum.watched_count >= input.total_episodes
    } else {
        ep_auto_watched
    };

    let resume_text = if (stale_ignored
        || approx_blocked
        || (!incoming_has_pos && !switching_episode && input.total_episodes <= 1))
        && !prev_resume_text.trim().is_empty()
    {
        prev_resume_text
    } else if !final_exact && final_pos < 5 && final_pct >= 3 {
        if series_mode && !final_ep_label.is_empty() {
            format!("{final_ep_label} · ~{final_pct}%")
        } else if series_mode && final_ep_idx > 0 {
            format!("С{final_ep_idx} · ~{final_pct}%")
        } else {
            format!("~{final_pct}%")
        }
    } else if series_mode {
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
    let write_ep_idx = if stale_ignored || approx_blocked { prev_ep_idx } else { final_ep_idx };

    conn.execute(
        "INSERT INTO asrx_media_state(
            infohash, watched, position_secs, duration_secs, episode_idx, episode_label,
            resume_text, last_source, updated_at,
            pos_updated_at, pos_is_exact, canonical_key, progress_pct
         ) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
         ON CONFLICT(infohash) DO UPDATE SET
            watched = MAX(asrx_media_state.watched, excluded.watched),
            position_secs = excluded.position_secs,
            duration_secs = excluded.duration_secs,
            episode_idx = excluded.episode_idx,
            episode_label = excluded.episode_label,
            resume_text = excluded.resume_text,
            last_source = CASE WHEN excluded.last_source != '' THEN excluded.last_source ELSE asrx_media_state.last_source END,
            updated_at = MAX(asrx_media_state.updated_at, excluded.updated_at),
            pos_updated_at = excluded.pos_updated_at,
            pos_is_exact = excluded.pos_is_exact,
            canonical_key = CASE WHEN excluded.canonical_key != '' THEN excluded.canonical_key ELSE asrx_media_state.canonical_key END,
            progress_pct = excluded.progress_pct",
        params![
            hash,
            watched_i,
            final_pos,
            final_dur,
            write_ep_idx,
            final_ep_label,
            resume_text,
            final_src,
            now_s,
            final_ts_ms,
            if final_exact { 1i64 } else { 0i64 },
            final_canon,
            final_pct
        ],
    )
    .map_err(|e| format!("save_media_position error: {e}"))?;

    Ok(SaveMediaPositionResult {
        infohash: hash,
        resume_text,
        auto_watched: auto_watched && prev_watched == 0,
        position_secs: final_pos,
        duration_secs: final_dur,
        episode_idx: write_ep_idx,
        episode_label: final_ep_label,
        pos_updated_at: final_ts_ms,
        is_exact: final_exact,
        canonical_key: final_canon,
        progress_pct: final_pct,
        stale_ignored,
        approx_blocked,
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
        self.get_episode_saved_position_with_canonical(infohash, file_index, None)
    }

    pub fn get_episode_saved_position_with_canonical(
        &self,
        infohash: &str,
        file_index: i64,
        canonical_key: Option<&str>,
    ) -> Result<EpisodeSavedPosition, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        ensure_media_pos_columns(&conn)?;
        let _ = crate::backend::db_episodes::ensure_episode_tables(&conn);
        let hash = infohash.trim().to_lowercase();
        let target_idx = file_index.max(0);
        let mut fallback_canon = canonical_key
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();

        if !hash.is_empty() {
            if let Ok(ep_row) = conn.query_row(
                "SELECT position_secs, duration_secs, episode_code, watched,
                        pos_updated_at, pos_is_exact, canonical_key, progress_pct, last_device, last_source
                 FROM asrx_episode_progress WHERE infohash = ?1 AND file_index = ?2",
                params![hash, target_idx],
                |r| {
                    Ok(EpisodeSavedPosition {
                        position_secs: r.get(0)?,
                        duration_secs: r.get(1)?,
                        episode_idx: target_idx,
                        episode_label: r.get(2)?,
                        watched: r.get::<_, i64>(3)? != 0,
                        pos_updated_at: crate::backend::db_episodes::normalize_ts_ms(r.get(4)?),
                        is_exact: r.get::<_, i64>(5)? != 0,
                        canonical_key: r.get(6)?,
                        progress_pct: r.get(7)?,
                        last_device: r.get(8)?,
                        last_source: r.get(9)?,
                        from_canonical: false,
                        source_infohash: hash.clone(),
                    })
                },
            ) {
                if fallback_canon.is_empty() && !ep_row.canonical_key.is_empty() {
                    fallback_canon = ep_row.canonical_key.clone();
                }
                if ep_row.position_secs >= 5 || ep_row.watched || ep_row.progress_pct >= 3 {
                    return Ok(ep_row);
                }
            }

            if let Ok(st_row) = conn.query_row(
                "SELECT position_secs, duration_secs, episode_idx, episode_label, watched,
                        pos_updated_at, pos_is_exact, canonical_key, progress_pct, last_source
                 FROM asrx_media_state WHERE infohash = ?1",
                params![hash],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)? != 0,
                        crate::backend::db_episodes::normalize_ts_ms(r.get::<_, i64>(5)?),
                        r.get::<_, i64>(6)? != 0,
                        r.get::<_, String>(7)?,
                        r.get::<_, i64>(8)?,
                        r.get::<_, String>(9)?,
                    ))
                },
            ) {
                if fallback_canon.is_empty() && !st_row.7.is_empty() {
                    fallback_canon = st_row.7.clone();
                }
                if (target_idx == 0 || st_row.2 == target_idx || (st_row.2 == 0 && target_idx <= 1))
                    && (st_row.0 >= 5 || st_row.4 || st_row.8 >= 3)
                {
                    return Ok(EpisodeSavedPosition {
                        position_secs: st_row.0,
                        duration_secs: st_row.1,
                        episode_idx: if st_row.2 > 0 { st_row.2 } else { target_idx },
                        episode_label: st_row.3,
                        watched: st_row.4,
                        pos_updated_at: st_row.5,
                        is_exact: st_row.6,
                        canonical_key: st_row.7,
                        progress_pct: st_row.8,
                        last_device: String::new(),
                        last_source: st_row.9,
                        from_canonical: false,
                        source_infohash: hash,
                    });
                }
            }
        }

        // Cross-release canonical fallback (e.g. switched from 1080p torrent to 4K torrent).
        if !fallback_canon.is_empty() {
            if let Some(m) =
                crate::backend::db_episodes::find_canonical_position(&conn, &fallback_canon, &hash)
            {
                return Ok(EpisodeSavedPosition {
                    position_secs: m.position_secs,
                    duration_secs: m.duration_secs,
                    episode_idx: target_idx,
                    episode_label: m.episode_code,
                    watched: m.watched,
                    pos_updated_at: m.pos_updated_at,
                    is_exact: m.pos_is_exact,
                    canonical_key: fallback_canon,
                    progress_pct: m.progress_pct,
                    last_device: m.last_device,
                    last_source: m.last_source,
                    from_canonical: true,
                    source_infohash: m.source_infohash,
                });
            }
            if let Ok(st_m) = conn.query_row(
                "SELECT infohash, position_secs, duration_secs, episode_idx, episode_label, watched,
                        pos_updated_at, pos_is_exact, progress_pct, last_source
                 FROM asrx_media_state
                 WHERE canonical_key = ?1 AND infohash != ?2 AND (position_secs >= 15 OR progress_pct >= 3)
                 ORDER BY pos_is_exact DESC, pos_updated_at DESC, updated_at DESC
                 LIMIT 1",
                params![fallback_canon, hash],
                |r| {
                    Ok(EpisodeSavedPosition {
                        source_infohash: r.get(0)?,
                        position_secs: r.get(1)?,
                        duration_secs: r.get(2)?,
                        episode_idx: r.get(3)?,
                        episode_label: r.get(4)?,
                        watched: r.get::<_, i64>(5)? != 0,
                        pos_updated_at: crate::backend::db_episodes::normalize_ts_ms(r.get(6)?),
                        is_exact: r.get::<_, i64>(7)? != 0,
                        progress_pct: r.get(8)?,
                        last_source: r.get(9)?,
                        last_device: String::new(),
                        canonical_key: fallback_canon.clone(),
                        from_canonical: true,
                    })
                },
            ) {
                return Ok(st_m);
            }
        }

        Ok(EpisodeSavedPosition {
            episode_idx: target_idx,
            canonical_key: fallback_canon,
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
