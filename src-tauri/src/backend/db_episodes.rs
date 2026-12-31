//! Per-episode playback progress (`asrx_episode_progress`), smart episode code parsing
//! (`S02E05` / `2x05` / `05 серия`), and connected TV client registry (`asrx_tv_clients`).

use std::path::Path;

use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EpisodeProgressItem {
    pub file_index: i64,
    pub episode_code: String,
    pub position_secs: i64,
    pub duration_secs: i64,
    pub watched: bool,
    pub last_device: String,
    pub last_source: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EpisodeSummary {
    pub watched_count: i64,
    pub total_known: i64,
    pub episodes: Vec<EpisodeProgressItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TvClientRecord {
    pub client_key: String,
    pub label: String,
    pub ip: String,
    pub has_plugin: bool,
    pub ua_short: String,
    pub last_seen: i64,
}

pub fn ensure_episode_tables(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS asrx_episode_progress (
            infohash TEXT NOT NULL,
            file_index INTEGER NOT NULL,
            episode_code TEXT NOT NULL DEFAULT '',
            position_secs INTEGER NOT NULL DEFAULT 0,
            duration_secs INTEGER NOT NULL DEFAULT 0,
            watched INTEGER NOT NULL DEFAULT 0,
            last_device TEXT NOT NULL DEFAULT '',
            last_source TEXT NOT NULL DEFAULT '',
            updated_at INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (infohash, file_index)
        );
        CREATE INDEX IF NOT EXISTS idx_asrx_ep_hash
            ON asrx_episode_progress(infohash, updated_at DESC);
        CREATE TABLE IF NOT EXISTS asrx_tv_clients (
            client_key TEXT PRIMARY KEY,
            label TEXT NOT NULL,
            ip TEXT NOT NULL,
            has_plugin INTEGER NOT NULL DEFAULT 0,
            ua_short TEXT NOT NULL DEFAULT '',
            last_seen INTEGER NOT NULL DEFAULT 0
        );",
    )
    .map_err(|e| format!("ensure_episode_tables error: {e}"))
}

/// Parses episode notation from a torrent filename / playlist item title:
/// - `S02E05`, `s2.e05`, `S1 E12` -> `С2Е5`
/// - `2x05`, `01x12` -> `С2Е5`
/// - `05 серия`, `серия 5`, `Ep 05`, `Episode 5`, `E05` -> `Е5`
pub fn parse_episode_code(raw: &str) -> Option<(i64, i64, String)> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();

    let read_digits = |mut i: usize| -> Option<(i64, usize)> {
        let start = i;
        while i < len && chars[i].is_ascii_digit() && (i - start) < 4 {
            i += 1;
        }
        if i == start {
            return None;
        }
        let num_str: String = chars[start..i].iter().collect();
        let val = num_str.parse::<i64>().ok()?;
        Some((val, i))
    };

    let is_boundary = |idx: isize| -> bool {
        if idx < 0 || idx as usize >= len {
            return true;
        }
        !chars[idx as usize].is_ascii_alphanumeric()
    };

    // 1. S02E05 / s2_e5 / S01 E03
    for i in 0..len {
        let c = chars[i].to_ascii_lowercase();
        if c == 's' && is_boundary(i as isize - 1) {
            if let Some((season, mut j)) = read_digits(i + 1) {
                if (1..=50).contains(&season) {
                    while j < len && (chars[j] == ' ' || chars[j] == '.' || chars[j] == '_' || chars[j] == '-') {
                        j += 1;
                    }
                    if j < len && chars[j].to_ascii_lowercase() == 'e' {
                        if let Some((ep, k)) = read_digits(j + 1) {
                            if (1..=999).contains(&ep) && is_boundary(k as isize) {
                                return Some((season, ep, format!("С{season}Е{ep}")));
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. 2x05 / 01x12 (avoid 1920x1080 resolution!)
    for i in 0..len {
        if chars[i].to_ascii_lowercase() == 'x' && i > 0 && chars[i - 1].is_ascii_digit() {
            let mut s_start = i;
            while s_start > 0 && chars[s_start - 1].is_ascii_digit() {
                s_start -= 1;
            }
            if is_boundary(s_start as isize - 1) {
                let s_str: String = chars[s_start..i].iter().collect();
                if let Ok(season) = s_str.parse::<i64>() {
                    if (1..=30).contains(&season) {
                        if let Some((ep, k)) = read_digits(i + 1) {
                            if (1..=200).contains(&ep) && is_boundary(k as isize) {
                                return Some((season, ep, format!("С{season}Е{ep}")));
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. Russian / English words: `серия 5`, `05 серия`, `ep 05`, `episode 5`, `e05`
    let low = s.to_ascii_lowercase();
    for kw in ["episode", "ep.", "ep", "серия", "выпуск"] {
        if let Some(pos) = low.find(kw) {
            let after = low[pos + kw.len()..].trim_start_matches(|c: char| c == ' ' || c == '_' || c == '-' || c == '.' || c == '#');
            let dig: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(ep) = dig.parse::<i64>() {
                if (1..=999).contains(&ep) {
                    return Some((0, ep, format!("Е{ep}")));
                }
            }
        }
    }
    let lower_full = s.to_lowercase();
    for kw in ["серия", "сер."] {
        if let Some(pos) = lower_full.find(kw) {
            let before = lower_full[..pos].trim_end_matches(|c: char| c == ' ' || c == '_' || c == '-' || c == '.');
            let dig_rev: String = before.chars().rev().take_while(|c| c.is_ascii_digit()).collect();
            let dig: String = dig_rev.chars().rev().collect();
            if let Ok(ep) = dig.parse::<i64>() {
                if (1..=999).contains(&ep) {
                    return Some((0, ep, format!("Е{ep}")));
                }
            }
        }
    }
    // Standalone `E05`
    for i in 0..len {
        if chars[i].to_ascii_lowercase() == 'e' && is_boundary(i as isize - 1) {
            if let Some((ep, k)) = read_digits(i + 1) {
                if (1..=999).contains(&ep) && is_boundary(k as isize) {
                    return Some((0, ep, format!("Е{ep}")));
                }
            }
        }
    }
    None
}

pub fn format_clock(secs: i64) -> String {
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

pub fn format_series_resume_text(
    pos_secs: i64,
    file_index: i64,
    ep_code: &str,
    watched_count: i64,
    total_eps: i64,
) -> String {
    let ep = if !ep_code.trim().is_empty() {
        ep_code.trim().to_string()
    } else if file_index > 0 {
        format!("С{file_index}")
    } else {
        String::new()
    };
    let time = if pos_secs >= 5 {
        format_clock(pos_secs)
    } else {
        String::new()
    };
    let base = match (ep.is_empty(), time.is_empty()) {
        (false, false) => format!("{ep} · {time}"),
        (false, true) => ep,
        (true, false) => time,
        (true, true) => String::new(),
    };
    if total_eps > 1 && watched_count > 0 {
        if base.is_empty() {
            format!("({watched_count}/{total_eps})")
        } else {
            format!("{base} ({watched_count}/{total_eps})")
        }
    } else if watched_count > 1 && !base.is_empty() && file_index > 0 {
        format!("{base} (✓{watched_count})")
    } else {
        base
    }
}

#[allow(clippy::too_many_arguments)]
pub fn upsert_episode_progress(
    conn: &Connection,
    infohash: &str,
    file_index: i64,
    ep_code_raw: &str,
    pos_secs: i64,
    dur_secs: i64,
    watched_hint: bool,
    device: &str,
    source: &str,
) -> Result<EpisodeSummary, String> {
    ensure_episode_tables(conn)?;
    let hash = infohash.trim().to_lowercase();
    if hash.is_empty() {
        return Ok(EpisodeSummary::default());
    }
    let idx = file_index.max(0);
    let now = Utc::now().timestamp();

    let (prev_pos, prev_dur, prev_code, prev_watched): (i64, i64, String, i64) = conn
        .query_row(
            "SELECT position_secs, duration_secs, episode_code, watched
             FROM asrx_episode_progress WHERE infohash = ?1 AND file_index = ?2",
            params![hash, idx],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap_or((0, 0, String::new(), 0));

    let final_pos = if pos_secs > 0 { pos_secs } else { prev_pos };
    let final_dur = if dur_secs > 0 { dur_secs } else { prev_dur };
    let final_code = if !ep_code_raw.trim().is_empty() {
        ep_code_raw.trim().to_string()
    } else {
        prev_code
    };
    let auto_w = final_dur >= 30 && final_pos.saturating_mul(100) >= final_dur.saturating_mul(90);
    let watched_i = if prev_watched != 0 || watched_hint || auto_w { 1i64 } else { 0i64 };

    conn.execute(
        "INSERT INTO asrx_episode_progress(
            infohash, file_index, episode_code, position_secs, duration_secs,
            watched, last_device, last_source, updated_at
         ) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(infohash, file_index) DO UPDATE SET
            episode_code = CASE WHEN excluded.episode_code != '' THEN excluded.episode_code ELSE asrx_episode_progress.episode_code END,
            position_secs = CASE WHEN excluded.position_secs > 0 THEN excluded.position_secs ELSE asrx_episode_progress.position_secs END,
            duration_secs = CASE WHEN excluded.duration_secs > 0 THEN excluded.duration_secs ELSE asrx_episode_progress.duration_secs END,
            watched = MAX(asrx_episode_progress.watched, excluded.watched),
            last_device = CASE WHEN excluded.last_device != '' THEN excluded.last_device ELSE asrx_episode_progress.last_device END,
            last_source = CASE WHEN excluded.last_source != '' THEN excluded.last_source ELSE asrx_episode_progress.last_source END,
            updated_at = excluded.updated_at",
        params![hash, idx, final_code, final_pos, final_dur, watched_i, device.trim(), source.trim(), now],
    )
    .map_err(|e| format!("upsert_episode_progress error: {e}"))?;

    get_episode_summary(conn, &hash, 0)
}

pub fn get_episode_saved_position(
    conn: &Connection,
    infohash: &str,
    file_index: i64,
) -> Option<(i64, i64, String, bool)> {
    ensure_episode_tables(conn).ok()?;
    let hash = infohash.trim().to_lowercase();
    if hash.is_empty() {
        return None;
    }
    conn.query_row(
        "SELECT position_secs, duration_secs, episode_code, watched
         FROM asrx_episode_progress WHERE infohash = ?1 AND file_index = ?2",
        params![hash, file_index.max(0)],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? != 0)),
    )
    .ok()
}

pub fn get_episode_summary(conn: &Connection, infohash: &str, total_hint: i64) -> Result<EpisodeSummary, String> {
    ensure_episode_tables(conn)?;
    let hash = infohash.trim().to_lowercase();
    let mut stmt = conn
        .prepare(
            "SELECT file_index, episode_code, position_secs, duration_secs, watched, last_device, last_source, updated_at
             FROM asrx_episode_progress WHERE infohash = ?1 ORDER BY file_index ASC",
        )
        .map_err(|e| format!("get_episode_summary prepare: {e}"))?;
    let rows = stmt
        .query_map(params![hash], |r| {
            Ok(EpisodeProgressItem {
                file_index: r.get(0)?,
                episode_code: r.get(1)?,
                position_secs: r.get(2)?,
                duration_secs: r.get(3)?,
                watched: r.get::<_, i64>(4)? != 0,
                last_device: r.get(5)?,
                last_source: r.get(6)?,
                updated_at: r.get(7)?,
            })
        })
        .map_err(|e| format!("get_episode_summary query: {e}"))?;
    let episodes: Vec<EpisodeProgressItem> = rows.flatten().collect();
    let watched_count = episodes.iter().filter(|e| e.watched).count() as i64;
    let total_known = total_hint.max(episodes.len() as i64);
    Ok(EpisodeSummary { watched_count, total_known, episodes })
}

pub fn set_episode_viewed_from_userdata(
    userdata_dir: &Path,
    infohash: &str,
    file_index: i64,
    watched: bool,
    device: &str,
) -> Result<EpisodeSummary, String> {
    let conn = Connection::open(userdata_dir.join("app_data.db")).map_err(|e| format!("open db failed: {e}"))?;
    let _ = conn.execute_batch("PRAGMA busy_timeout = 5000;");
    ensure_episode_tables(&conn)?;
    let hash = infohash.trim().to_lowercase();
    let idx = file_index.max(0);
    let now = Utc::now().timestamp();
    conn.execute(
        "INSERT INTO asrx_episode_progress(infohash, file_index, watched, last_device, last_source, updated_at)
         VALUES(?1, ?2, ?3, ?4, 'viewed_api', ?5)
         ON CONFLICT(infohash, file_index) DO UPDATE SET
            watched = excluded.watched,
            last_device = excluded.last_device,
            last_source = 'viewed_api',
            updated_at = excluded.updated_at",
        params![hash, idx, if watched { 1i64 } else { 0i64 }, device.trim(), now],
    )
    .map_err(|e| format!("set_episode_viewed error: {e}"))?;
    get_episode_summary(&conn, &hash, 0)
}

pub fn list_viewed_indices_from_userdata(userdata_dir: &Path, infohash: &str) -> Vec<i64> {
    let Ok(conn) = Connection::open(userdata_dir.join("app_data.db")) else {
        return Vec::new();
    };
    let _ = conn.execute_batch("PRAGMA busy_timeout = 3000;");
    if ensure_episode_tables(&conn).is_err() {
        return Vec::new();
    }
    let hash = infohash.trim().to_lowercase();
    let Ok(mut stmt) = conn.prepare(
        "SELECT file_index FROM asrx_episode_progress WHERE infohash = ?1 AND watched = 1 ORDER BY file_index ASC",
    ) else {
        return Vec::new();
    };
    stmt.query_map(params![hash], |r| r.get::<_, i64>(0))
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
}

pub fn touch_tv_client(userdata_dir: &Path, ip: &str, label: &str, has_plugin: bool, ua_short: &str) {
    let Ok(conn) = Connection::open(userdata_dir.join("app_data.db")) else {
        return;
    };
    let _ = conn.execute_batch("PRAGMA busy_timeout = 2000;");
    if ensure_episode_tables(&conn).is_err() {
        return;
    }
    let now = Utc::now().timestamp();
    let key = format!("{}|{}", ip.trim(), label.split(" (").next().unwrap_or(label));
    let _ = conn.execute(
        "INSERT INTO asrx_tv_clients(client_key, label, ip, has_plugin, ua_short, last_seen)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(client_key) DO UPDATE SET
            label = excluded.label,
            has_plugin = MAX(asrx_tv_clients.has_plugin, excluded.has_plugin),
            ua_short = CASE WHEN excluded.ua_short != '' THEN excluded.ua_short ELSE asrx_tv_clients.ua_short END,
            last_seen = excluded.last_seen",
        params![key, label.trim(), ip.trim(), if has_plugin { 1i64 } else { 0i64 }, ua_short.trim(), now],
    );
}

pub fn list_tv_clients(userdata_dir: &Path) -> Vec<TvClientRecord> {
    let Ok(conn) = Connection::open(userdata_dir.join("app_data.db")) else {
        return Vec::new();
    };
    let _ = conn.execute_batch("PRAGMA busy_timeout = 2000;");
    if ensure_episode_tables(&conn).is_err() {
        return Vec::new();
    }
    let Ok(mut stmt) = conn.prepare(
        "SELECT client_key, label, ip, has_plugin, ua_short, last_seen
         FROM asrx_tv_clients ORDER BY last_seen DESC LIMIT 20",
    ) else {
        return Vec::new();
    };
    stmt.query_map([], |r| {
        Ok(TvClientRecord {
            client_key: r.get(0)?,
            label: r.get(1)?,
            ip: r.get(2)?,
            has_plugin: r.get::<_, i64>(3)? != 0,
            ua_short: r.get(4)?,
            last_seen: r.get(5)?,
        })
    })
    .map(|it| it.flatten().collect())
    .unwrap_or_default()
}
