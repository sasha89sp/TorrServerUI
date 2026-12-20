//! Read-only FTS5 offline search and stats adapter for `UserData/p2p/torrents_index.db`.
//! Lets `torrserver-app` perform instant offline general/music fallback searches and render
//! accurate storage usage counts even in Eco-mode when `asrx-p2p` is not running.

use std::path::Path;

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use torrserver_core::{build_magnet_with_trackers, parse_quality_tags, SearchProvider, SearchResult};

/// Returns the verified torrent count stored in `torrents_index.db`, or `0` if absent/unreadable.
pub fn read_p2p_index_verified_count(index_db_path: &Path) -> u64 {
    if !index_db_path.is_file() {
        return 0;
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(conn) = Connection::open_with_flags(index_db_path, flags) else {
        return 0;
    };
    let _ = conn.busy_timeout(std::time::Duration::from_millis(800));
    conn.query_row("SELECT COUNT(*) FROM torrents", [], |r| r.get::<_, i64>(0))
        .optional()
        .ok()
        .flatten()
        .unwrap_or(0)
        .max(0) as u64
}

/// Queries `torrents_index.db` directly in read-only mode (never creates or mutates the database).
pub fn search_p2p_index_offline(
    index_db_path: &Path,
    query: &str,
    music_only: bool,
    include_unverified: bool,
    limit: usize,
) -> Vec<SearchResult> {
    if !index_db_path.is_file() {
        return Vec::new();
    }
    let Some(fts_q) = build_fts5_match_query(query) else {
        return Vec::new();
    };
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(conn) = Connection::open_with_flags(index_db_path, flags) else {
        return Vec::new();
    };
    let _ = conn.busy_timeout(std::time::Duration::from_millis(1200));

    let lim = limit.clamp(1, 120) as i64;
    let cat_filter: Option<&str> = if music_only { Some("music") } else { None };
    let mut out = Vec::new();

    if let Ok(mut stmt) = conn.prepare(
        "SELECT t.infohash, t.title, t.size, t.tracker, t.magnet_uri, t.added_at
         FROM torrents_fts f
         JOIN torrents t ON t.rowid = f.rowid
         WHERE torrents_fts MATCH ?1
           AND (?2 IS NULL OR t.category = ?2)
         ORDER BY bm25(torrents_fts), t.added_at DESC
         LIMIT ?3",
    ) {
        if let Ok(rows) = stmt.query_map(params![fts_q, cat_filter, lim], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?.max(0) as u64,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, i64>(5)?,
            ))
        }) {
            for row in rows.flatten() {
                out.push(row_to_search_result(
                    row.0, row.1, row.2, row.3, row.4, row.5, true,
                ));
            }
        }
    }

    if include_unverified && out.len() < limit.clamp(1, 120) {
        let trimmed = query.trim();
        let rem = (limit.clamp(1, 120) - out.len()) as i64;
        if !trimmed.is_empty() && rem > 0 {
            let pattern = format!("%{trimmed}%");
            if let Ok(mut stmt) = conn.prepare(
                "SELECT infohash, title, size, tracker, magnet_uri, added_at
                 FROM pending_torrents
                 WHERE title LIKE ?1
                   AND (?2 IS NULL OR category = ?2)
                 ORDER BY weighted_trust DESC, added_at DESC
                 LIMIT ?3",
            ) {
                if let Ok(rows) = stmt.query_map(params![pattern, cat_filter, rem], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?.max(0) as u64,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, i64>(5)?,
                    ))
                }) {
                    for row in rows.flatten() {
                        if !out.iter().any(|existing| existing.infohash == row.0) {
                            out.push(row_to_search_result(
                                row.0, row.1, row.2, row.3, row.4, row.5, false,
                            ));
                        }
                    }
                }
            }
        }
    }

    out
}

fn build_fts5_match_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .take(12)
        .map(|t| format!("\"{}\"*", t.replace('"', "")))
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" AND "))
    }
}

fn row_to_search_result(
    infohash: String,
    title_raw: String,
    size_bytes: u64,
    tracker: String,
    magnet_raw: String,
    added_at: i64,
    is_verified: bool,
) -> SearchResult {
    let provider = match tracker.to_ascii_lowercase().as_str() {
        t if t.contains("rutracker") => SearchProvider::RuTracker,
        t if t.contains("jacred") => SearchProvider::JacRed,
        _ => SearchProvider::RuTor,
    };
    let magnet = if magnet_raw.trim().starts_with("magnet:?") {
        magnet_raw
    } else {
        build_magnet_with_trackers(&infohash, &title_raw)
    };
    let title = if is_verified {
        title_raw
    } else {
        format!("{title_raw} [Непроверено]")
    };
    let published_label = if is_verified {
        format!("Офлайн-индекс • {tracker}")
    } else {
        format!("Офлайн-индекс • Непроверено ({tracker})")
    };
    let quality_tags = parse_quality_tags(&title);
    SearchResult {
        id: format!("offline:{infohash}"),
        infohash,
        title,
        magnet,
        topic_url: String::new(),
        provider,
        size_bytes,
        seeds: u32::from(is_verified),
        leeches: 0,
        published_at: added_at,
        published_label,
        quality_tags,
        poster_url: String::new(),
        kp_id: None,
        imdb_id: String::new(),
        rating_kp: None,
        rating_imdb: None,
    }
}
