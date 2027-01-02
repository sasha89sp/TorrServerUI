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
    #[serde(default)]
    pub pos_updated_at: i64,
    #[serde(default = "default_true")]
    pub pos_is_exact: bool,
    #[serde(default)]
    pub canonical_key: String,
    #[serde(default)]
    pub progress_pct: i64,
}

fn default_true() -> bool {
    true
}

/// Normalizes Unix timestamp from seconds (legacy) or milliseconds to milliseconds.
pub fn normalize_ts_ms(ts: i64) -> i64 {
    if ts <= 0 {
        0
    } else if ts < 1_000_000_000_000 {
        ts.saturating_mul(1000)
    } else {
        ts
    }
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

pub fn ensure_episode_extra_columns(conn: &Connection) -> Result<(), String> {
    let mut existing: Vec<String> = Vec::new();
    {
        let mut stmt = conn
            .prepare("PRAGMA table_info(asrx_episode_progress)")
            .map_err(|e| format!("PRAGMA table_info(asrx_episode_progress) failed: {e}"))?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .map_err(|e| format!("query ep table_info failed: {e}"))?;
        for r in rows.flatten() {
            existing.push(r.to_ascii_lowercase());
        }
    }
    let additions = [
        ("pos_updated_at", "INTEGER NOT NULL DEFAULT 0"),
        ("pos_is_exact", "INTEGER NOT NULL DEFAULT 1"),
        ("canonical_key", "TEXT NOT NULL DEFAULT ''"),
        ("progress_pct", "INTEGER NOT NULL DEFAULT 0"),
    ];
    for (col, ddl) in additions {
        if !existing.iter().any(|c| c == col) {
            let sql = format!("ALTER TABLE asrx_episode_progress ADD COLUMN {col} {ddl}");
            conn.execute(&sql, [])
                .map_err(|e| format!("ALTER TABLE asrx_episode_progress ADD {col} failed: {e}"))?;
        }
    }
    let _ = conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_asrx_ep_canonical
         ON asrx_episode_progress(canonical_key, pos_updated_at DESC)",
        [],
    );
    Ok(())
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
            pos_updated_at INTEGER NOT NULL DEFAULT 0,
            pos_is_exact INTEGER NOT NULL DEFAULT 1,
            canonical_key TEXT NOT NULL DEFAULT '',
            progress_pct INTEGER NOT NULL DEFAULT 0,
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
    .map_err(|e| format!("ensure_episode_tables error: {e}"))?;
    ensure_episode_extra_columns(conn)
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

#[derive(Debug, Clone, Default)]
pub struct EpisodeUpsertArgs<'a> {
    pub infohash: &'a str,
    pub file_index: i64,
    pub ep_code_raw: &'a str,
    pub pos_secs: i64,
    pub dur_secs: i64,
    pub watched_hint: bool,
    pub device: &'a str,
    pub source: &'a str,
    pub pos_updated_at_ms: i64,
    pub is_exact: bool,
    pub reset_position: bool,
    pub canonical_key: &'a str,
    pub progress_pct: i64,
}

#[derive(Debug, Clone, Default)]
pub struct CanonicalPositionMatch {
    pub source_infohash: String,
    pub file_index: i64,
    pub position_secs: i64,
    pub duration_secs: i64,
    pub episode_code: String,
    pub watched: bool,
    pub pos_updated_at: i64,
    pub pos_is_exact: bool,
    pub progress_pct: i64,
    pub last_device: String,
    pub last_source: String,
}

pub fn upsert_episode_progress_v2(
    conn: &Connection,
    args: &EpisodeUpsertArgs<'_>,
) -> Result<EpisodeSummary, String> {
    ensure_episode_tables(conn)?;
    let hash = args.infohash.trim().to_lowercase();
    if hash.is_empty() {
        return Ok(EpisodeSummary::default());
    }
    let idx = args.file_index.max(0);
    let now_s = Utc::now().timestamp();
    let incoming_ts_ms = if args.pos_updated_at_ms > 0 {
        normalize_ts_ms(args.pos_updated_at_ms)
    } else {
        Utc::now().timestamp_millis()
    };
    let canon_in = args.canonical_key.trim().to_ascii_lowercase();

    let prev: (i64, i64, String, i64, i64, i64, String, i64, String, String) = conn
        .query_row(
            "SELECT position_secs, duration_secs, episode_code, watched,
                    pos_updated_at, pos_is_exact, canonical_key, progress_pct, last_device, last_source
             FROM asrx_episode_progress WHERE infohash = ?1 AND file_index = ?2",
            params![hash, idx],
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
                ))
            },
        )
        .unwrap_or((0, 0, String::new(), 0, 0, 1, String::new(), 0, String::new(), String::new()));

    let prev_ts_ms = normalize_ts_ms(prev.4);
    let prev_exact = prev.5 != 0;
    let incoming_pct = args.progress_pct.clamp(0, 100);
    let incoming_has_pos = args.pos_secs > 0 || args.reset_position || incoming_pct > 0;

    let accept_pos = if args.reset_position {
        true
    } else if !incoming_has_pos {
        false
    } else if !args.is_exact && prev_exact && prev.0 >= 5 {
        let newer_enough =
            args.pos_updated_at_ms == 0 || prev_ts_ms == 0 || incoming_ts_ms > prev_ts_ms + 30_000;
        let prev_approx_pct = if prev.1 > 0 {
            (prev.0.saturating_mul(100) / prev.1).clamp(0, 100)
        } else {
            prev.7
        };
        let substantially_ahead = incoming_pct >= 92
            || (prev.1 > 0 && incoming_pct >= prev_approx_pct + 15)
            || (prev.1 == 0 && prev.0 < 300 && incoming_pct >= 25);
        newer_enough && substantially_ahead
    } else if args.pos_updated_at_ms > 0 && prev_ts_ms > 0 && incoming_ts_ms < prev_ts_ms {
        false
    } else {
        true
    };

    let (final_pos, final_dur, final_ts_ms, final_exact_i, final_pct, final_dev, final_src) =
        if accept_pos && args.reset_position {
            (
                0,
                if args.dur_secs > 0 { args.dur_secs } else { prev.1 },
                incoming_ts_ms,
                1i64,
                0i64,
                if !args.device.trim().is_empty() { args.device.trim().to_string() } else { prev.8 },
                if !args.source.trim().is_empty() { args.source.trim().to_string() } else { prev.9 },
            )
        } else if accept_pos {
            let approx_replacing = !args.is_exact && args.pos_secs == 0 && incoming_pct > 0;
            let p = if approx_replacing {
                0
            } else if args.pos_secs > 0 {
                args.pos_secs
            } else {
                prev.0
            };
            let d = if args.dur_secs > 0 { args.dur_secs } else { prev.1 };
            let pct = if approx_replacing {
                incoming_pct
            } else if d > 0 && p > 0 {
                (p.saturating_mul(100) / d).clamp(0, 100)
            } else if incoming_pct > 0 {
                incoming_pct
            } else {
                prev.7
            };
            (
                p,
                d,
                incoming_ts_ms.max(prev_ts_ms),
                if args.is_exact { 1i64 } else { 0i64 },
                pct,
                if !args.device.trim().is_empty() { args.device.trim().to_string() } else { prev.8 },
                if !args.source.trim().is_empty() { args.source.trim().to_string() } else { prev.9 },
            )
        } else {
            (
                prev.0,
                if args.dur_secs > 0 { args.dur_secs } else { prev.1 },
                prev_ts_ms,
                if prev_exact { 1i64 } else { 0i64 },
                prev.7,
                if prev.8.is_empty() && !args.device.trim().is_empty() {
                    args.device.trim().to_string()
                } else {
                    prev.8
                },
                if prev.9.is_empty() && !args.source.trim().is_empty() {
                    args.source.trim().to_string()
                } else {
                    prev.9
                },
            )
        };

    let final_code = if !args.ep_code_raw.trim().is_empty() {
        args.ep_code_raw.trim().to_string()
    } else {
        prev.2
    };
    let final_canon = if !canon_in.is_empty() { canon_in } else { prev.6 };
    let auto_w = (final_dur >= 30 && final_pos.saturating_mul(100) >= final_dur.saturating_mul(90))
        || (!args.is_exact && accept_pos && final_pct >= 92 && final_pos < 5);
    let watched_i = if prev.3 != 0 || args.watched_hint || auto_w { 1i64 } else { 0i64 };

    conn.execute(
        "INSERT INTO asrx_episode_progress(
            infohash, file_index, episode_code, position_secs, duration_secs,
            watched, last_device, last_source, updated_at,
            pos_updated_at, pos_is_exact, canonical_key, progress_pct
         ) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
         ON CONFLICT(infohash, file_index) DO UPDATE SET
            episode_code = excluded.episode_code,
            position_secs = excluded.position_secs,
            duration_secs = excluded.duration_secs,
            watched = MAX(asrx_episode_progress.watched, excluded.watched),
            last_device = excluded.last_device,
            last_source = excluded.last_source,
            updated_at = MAX(asrx_episode_progress.updated_at, excluded.updated_at),
            pos_updated_at = excluded.pos_updated_at,
            pos_is_exact = excluded.pos_is_exact,
            canonical_key = excluded.canonical_key,
            progress_pct = excluded.progress_pct",
        params![
            hash,
            idx,
            final_code,
            final_pos,
            final_dur,
            watched_i,
            final_dev,
            final_src,
            now_s,
            final_ts_ms,
            final_exact_i,
            final_canon,
            final_pct
        ],
    )
    .map_err(|e| format!("upsert_episode_progress_v2 error: {e}"))?;

    get_episode_summary(conn, &hash, 0)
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
    upsert_episode_progress_v2(
        conn,
        &EpisodeUpsertArgs {
            infohash,
            file_index,
            ep_code_raw,
            pos_secs,
            dur_secs,
            watched_hint,
            device,
            source,
            pos_updated_at_ms: 0,
            is_exact: true,
            reset_position: false,
            canonical_key: "",
            progress_pct: 0,
        },
    )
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

pub fn find_canonical_position(
    conn: &Connection,
    canonical_key: &str,
    exclude_hash: &str,
) -> Option<CanonicalPositionMatch> {
    ensure_episode_tables(conn).ok()?;
    let canon = canonical_key.trim().to_ascii_lowercase();
    if canon.is_empty() {
        return None;
    }
    let excl = exclude_hash.trim().to_ascii_lowercase();
    conn.query_row(
        "SELECT infohash, file_index, position_secs, duration_secs, episode_code, watched,
                pos_updated_at, pos_is_exact, progress_pct, last_device, last_source
         FROM asrx_episode_progress
         WHERE canonical_key = ?1 AND infohash != ?2 AND (position_secs >= 15 OR progress_pct >= 3)
         ORDER BY pos_is_exact DESC, pos_updated_at DESC, updated_at DESC
         LIMIT 1",
        params![canon, excl],
        |r| {
            Ok(CanonicalPositionMatch {
                source_infohash: r.get(0)?,
                file_index: r.get(1)?,
                position_secs: r.get(2)?,
                duration_secs: r.get(3)?,
                episode_code: r.get(4)?,
                watched: r.get::<_, i64>(5)? != 0,
                pos_updated_at: normalize_ts_ms(r.get(6)?),
                pos_is_exact: r.get::<_, i64>(7)? != 0,
                progress_pct: r.get(8)?,
                last_device: r.get(9)?,
                last_source: r.get(10)?,
            })
        },
    )
    .ok()
}

pub fn get_episode_summary(conn: &Connection, infohash: &str, total_hint: i64) -> Result<EpisodeSummary, String> {
    ensure_episode_tables(conn)?;
    let hash = infohash.trim().to_lowercase();
    let mut stmt = conn
        .prepare(
            "SELECT file_index, episode_code, position_secs, duration_secs, watched,
                    last_device, last_source, updated_at,
                    pos_updated_at, pos_is_exact, canonical_key, progress_pct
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
                pos_updated_at: normalize_ts_ms(r.get(8)?),
                pos_is_exact: r.get::<_, i64>(9)? != 0,
                canonical_key: r.get(10)?,
                progress_pct: r.get(11)?,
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
