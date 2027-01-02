//! Read-only SQLite progress/watched label formatter for UPnP/DLNA Browse (`AsrX LAN`).
//! Adds concise visual markers (`✓`, `[MM:SS]`, `[~NN%]`, `[✓ X/Y]`) to `dc:title` so players
//! like Vimu / Nova Video Player show watched state and last stop position synced from PC / Samsung / Lampa.

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use rusqlite::{Connection, OpenFlags};

use crate::backend::db_episodes::format_clock;

#[derive(Debug, Clone, Default)]
pub struct DlnaMediaLabelState {
    pub watched: bool,
    pub resume_text: String,
    pub position_secs: i64,
    pub progress_pct: i64,
    pub watched_eps: usize,
}

#[derive(Debug, Clone, Default)]
pub struct DlnaEpisodeLabelState {
    pub watched: bool,
    pub position_secs: i64,
    pub progress_pct: i64,
}

fn open_readonly_db(userdata_dir: &Path) -> Option<Connection> {
    let path = userdata_dir.join("app_data.db");
    if !path.is_file() {
        return None;
    }
    let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let _ = conn.execute_batch("PRAGMA busy_timeout = 800;");
    Some(conn)
}

fn has_column(conn: &Connection, table: &str, col: &str) -> bool {
    let Ok(mut stmt) = conn.prepare(&format!("PRAGMA table_info({table})")) else {
        return false;
    };
    let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(1)) else {
        return false;
    };
    let found = rows.flatten().any(|name| name.eq_ignore_ascii_case(col));
    found
}

pub fn load_media_label_map(userdata_dir: &Path) -> HashMap<String, DlnaMediaLabelState> {
    let mut map: HashMap<String, DlnaMediaLabelState> = HashMap::new();
    let Some(conn) = open_readonly_db(userdata_dir) else {
        return map;
    };
    let has_pos = has_column(&conn, "asrx_media_state", "position_secs");
    let has_pct = has_column(&conn, "asrx_media_state", "progress_pct");
    let sql = match (has_pos, has_pct) {
        (true, true) => {
            "SELECT infohash, watched, resume_text, position_secs, progress_pct FROM asrx_media_state"
        }
        (true, false) => {
            "SELECT infohash, watched, resume_text, position_secs, 0 FROM asrx_media_state"
        }
        _ => "SELECT infohash, watched, resume_text, 0, 0 FROM asrx_media_state",
    };
    if let Ok(mut stmt) = conn.prepare(sql) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)? != 0,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
            ))
        }) {
            for (h, watched, resume_text, position_secs, progress_pct) in rows.flatten() {
                let key = h.trim().to_ascii_lowercase();
                if key.is_empty() {
                    continue;
                }
                map.insert(
                    key,
                    DlnaMediaLabelState {
                        watched,
                        resume_text: resume_text.trim().to_string(),
                        position_secs,
                        progress_pct,
                        watched_eps: 0,
                    },
                );
            }
        }
    }
    if has_column(&conn, "asrx_episode_progress", "watched") {
        if let Ok(mut stmt) = conn.prepare(
            "SELECT infohash, COUNT(*) FROM asrx_episode_progress WHERE watched != 0 AND file_index > 0 GROUP BY infohash",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            }) {
                for (h, cnt) in rows.flatten() {
                    let key = h.trim().to_ascii_lowercase();
                    if key.is_empty() || cnt <= 0 {
                        continue;
                    }
                    map.entry(key).or_default().watched_eps = cnt as usize;
                }
            }
        }
    }
    map
}

pub fn load_episode_label_map(
    userdata_dir: &Path,
    infohash: &str,
) -> HashMap<i64, DlnaEpisodeLabelState> {
    let mut map: HashMap<i64, DlnaEpisodeLabelState> = HashMap::new();
    let Some(conn) = open_readonly_db(userdata_dir) else {
        return map;
    };
    if !has_column(&conn, "asrx_episode_progress", "file_index") {
        return map;
    }
    let has_pct = has_column(&conn, "asrx_episode_progress", "progress_pct");
    let sql = if has_pct {
        "SELECT file_index, watched, position_secs, progress_pct FROM asrx_episode_progress WHERE infohash = ?1"
    } else {
        "SELECT file_index, watched, position_secs, 0 FROM asrx_episode_progress WHERE infohash = ?1"
    };
    if let Ok(mut stmt) = conn.prepare(sql) {
        if let Ok(rows) = stmt.query_map([infohash.trim().to_ascii_lowercase()], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)? != 0,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        }) {
            for (fi, watched, position_secs, progress_pct) in rows.flatten() {
                map.insert(
                    fi,
                    DlnaEpisodeLabelState {
                        watched,
                        position_secs,
                        progress_pct,
                    },
                );
            }
        }
    }
    map
}

pub fn format_media_item_title(
    title: &str,
    state: Option<&DlnaMediaLabelState>,
) -> (String, bool) {
    let Some(st) = state else {
        return (title.to_string(), false);
    };
    if st.watched {
        return (format!("✓ {title}"), true);
    }
    if st.position_secs >= 15 {
        return (format!("[{}] {title}", format_clock(st.position_secs)), true);
    }
    if st.progress_pct >= 3 {
        return (format!("[~{}%] {title}", st.progress_pct), true);
    }
    (title.to_string(), false)
}

pub fn format_series_folder_title(
    title: &str,
    total_eps: usize,
    state: Option<&DlnaMediaLabelState>,
) -> (String, bool) {
    let Some(st) = state else {
        return (title.to_string(), false);
    };
    if st.watched {
        return (format!("✓ {title}"), true);
    }
    if st.watched_eps > 0 && !st.resume_text.is_empty() {
        return (
            format!("{title} [{} · ✓{}/{total_eps}]", st.resume_text, st.watched_eps),
            true,
        );
    }
    if st.watched_eps > 0 {
        return (format!("{title} [✓ {}/{total_eps}]", st.watched_eps), true);
    }
    if !st.resume_text.is_empty() {
        return (format!("{title} [{}]", st.resume_text), true);
    }
    if st.progress_pct >= 3 {
        return (format!("{title} [~{}%]", st.progress_pct), true);
    }
    (title.to_string(), false)
}

pub fn format_episode_title(
    title: &str,
    state: Option<&DlnaEpisodeLabelState>,
) -> (String, bool) {
    let Some(st) = state else {
        return (title.to_string(), false);
    };
    if st.watched {
        return (format!("✓ {title}"), true);
    }
    if st.position_secs >= 15 {
        return (format!("[{}] {title}", format_clock(st.position_secs)), true);
    }
    if st.progress_pct >= 3 {
        return (format!("[~{}%] {title}", st.progress_pct), true);
    }
    (title.to_string(), false)
}

pub fn log_browse_labels_throttled(scope: &str, total: usize, marked: usize) {
    if scope.starts_with("torrent:") && marked == 0 {
        return;
    }
    static LAST: OnceLock<std::sync::Mutex<HashMap<String, Instant>>> = OnceLock::new();
    let now = Instant::now();
    let cell = LAST.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    if let Ok(mut g) = cell.lock() {
        if let Some(prev) = g.get(scope) {
            if now.duration_since(*prev) < Duration::from_secs(60) {
                return;
            }
        }
        if g.len() > 64 {
            g.clear();
        }
        g.insert(scope.to_string(), now);
    }
    crate::backend::hum_audio_proxy::log_module_event(
        "Smart TV",
        "ok",
        "DLNA Browse: метки прогресса",
        &format!("{scope} · отмечено {marked}/{total} (✓ / [MM:SS] / [~%])"),
        None,
    );
}
