//! SQLite payload serialization and transactional merging for WebDAV synchronization.
//! Exports and safely merges Playlists, Links, Custom Music Playlists, Tracks, Liked Songs, and Media Notes.

use std::sync::Arc;

use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::backend::db::AppDb;
use crate::backend::db_playlists::ensure_playlist_tables;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WebDavImportCounts {
    pub playlists: usize,
    pub links: usize,
    pub music_playlists: usize,
    pub music_tracks: usize,
    pub media_notes: usize,
    pub episode_progress: usize,
    pub hum_likes: usize,
}

pub fn export_sync_payload(db: &Arc<AppDb>) -> Result<Value, String> {
    let conn = db.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
    ensure_playlist_tables(&conn)?;
    let _ = crate::backend::db_media_pos::ensure_media_pos_columns(&conn);
    let _ = crate::backend::db_episodes::ensure_episode_tables(&conn);

    let mut playlists = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT id, name, is_system, revision, updated_at, position, sort_mode FROM playlists ORDER BY position ASC",
    ) {
        if let Ok(iter) = stmt.query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "is_system": r.get::<_, i64>(2)? != 0,
                "revision": r.get::<_, i64>(3)?,
                "updated_at": r.get::<_, i64>(4)?,
                "position": r.get::<_, i64>(5)?,
                "sort_mode": r.get::<_, String>(6)?,
            }))
        }) {
            for item in iter.flatten() {
                playlists.push(item);
            }
        }
    }

    let mut links = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT playlist_id, torrent_hash, added_at, position FROM playlist_torrents ORDER BY position ASC, added_at DESC",
    ) {
        if let Ok(iter) = stmt.query_map([], |r| {
            Ok(json!({
                "playlist_id": r.get::<_, String>(0)?,
                "torrent_hash": r.get::<_, String>(1)?,
                "added_at": r.get::<_, i64>(2)?,
                "position": r.get::<_, i64>(3)?,
            }))
        }) {
            for item in iter.flatten() {
                links.push(item);
            }
        }
    }

    let mut music_playlists = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT id, name, source_url, created_at, updated_at FROM music_custom_playlists ORDER BY updated_at DESC",
    ) {
        if let Ok(iter) = stmt.query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "source_url": r.get::<_, String>(2)?,
                "created_at": r.get::<_, i64>(3)?,
                "updated_at": r.get::<_, i64>(4)?,
            }))
        }) {
            for item in iter.flatten() {
                music_playlists.push(item);
            }
        }
    }

    let mut music_tracks = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT playlist_id, track_id, position, added_at, track_json FROM music_custom_playlist_tracks ORDER BY playlist_id, position ASC",
    ) {
        if let Ok(iter) = stmt.query_map([], |r| {
            Ok(json!({
                "playlist_id": r.get::<_, String>(0)?,
                "track_id": r.get::<_, String>(1)?,
                "position": r.get::<_, i64>(2)?,
                "added_at": r.get::<_, i64>(3)?,
                "track_json": r.get::<_, String>(4)?,
            }))
        }) {
            for item in iter.flatten() {
                music_tracks.push(item);
            }
        }
    }

    let mut media_notes = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT infohash, in_lib, watched, liked, opens, note, updated_at,
                position_secs, duration_secs, episode_idx, episode_label, resume_text, last_source,
                pos_updated_at, pos_is_exact, canonical_key, progress_pct
         FROM asrx_media_state ORDER BY updated_at DESC",
    ) {
        if let Ok(iter) = stmt.query_map([], |r| {
            Ok(json!({
                "infohash": r.get::<_, String>(0)?,
                "in_lib": r.get::<_, i64>(1)?,
                "watched": r.get::<_, i64>(2)?,
                "liked": r.get::<_, i64>(3)?,
                "opens": r.get::<_, i64>(4)?,
                "note": r.get::<_, String>(5)?,
                "updated_at": r.get::<_, i64>(6)?,
                "position_secs": r.get::<_, i64>(7)?,
                "duration_secs": r.get::<_, i64>(8)?,
                "episode_idx": r.get::<_, i64>(9)?,
                "episode_label": r.get::<_, String>(10)?,
                "resume_text": r.get::<_, String>(11)?,
                "last_source": r.get::<_, String>(12)?,
                "pos_updated_at": crate::backend::db_episodes::normalize_ts_ms(r.get::<_, i64>(13)?),
                "pos_is_exact": r.get::<_, i64>(14)? != 0,
                "canonical_key": r.get::<_, String>(15)?,
                "progress_pct": r.get::<_, i64>(16)?,
            }))
        }) {
            for item in iter.flatten() {
                media_notes.push(item);
            }
        }
    }

    let mut episode_progress = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT infohash, file_index, episode_code, position_secs, duration_secs, watched,
                last_device, last_source, updated_at,
                pos_updated_at, pos_is_exact, canonical_key, progress_pct
         FROM asrx_episode_progress ORDER BY pos_updated_at DESC, updated_at DESC",
    ) {
        if let Ok(iter) = stmt.query_map([], |r| {
            Ok(json!({
                "infohash": r.get::<_, String>(0)?,
                "file_index": r.get::<_, i64>(1)?,
                "episode_code": r.get::<_, String>(2)?,
                "position_secs": r.get::<_, i64>(3)?,
                "duration_secs": r.get::<_, i64>(4)?,
                "watched": r.get::<_, i64>(5)? != 0,
                "last_device": r.get::<_, String>(6)?,
                "last_source": r.get::<_, String>(7)?,
                "updated_at": r.get::<_, i64>(8)?,
                "pos_updated_at": crate::backend::db_episodes::normalize_ts_ms(r.get::<_, i64>(9)?),
                "pos_is_exact": r.get::<_, i64>(10)? != 0,
                "canonical_key": r.get::<_, String>(11)?,
                "progress_pct": r.get::<_, i64>(12)?,
            }))
        }) {
            for item in iter.flatten() {
                episode_progress.push(item);
            }
        }
    }

    let mut hum_likes = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT video_id, title, artist, album, duration_sec, cover_url, source, liked_at, payload_json FROM asrx_hum_likes ORDER BY liked_at DESC",
    ) {
        if let Ok(iter) = stmt.query_map([], |r| {
            Ok(json!({
                "video_id": r.get::<_, String>(0)?,
                "title": r.get::<_, String>(1)?,
                "artist": r.get::<_, String>(2)?,
                "album": r.get::<_, String>(3)?,
                "duration_sec": r.get::<_, i64>(4)?,
                "cover_url": r.get::<_, String>(5)?,
                "source": r.get::<_, String>(6)?,
                "liked_at": r.get::<_, i64>(7)?,
                "payload_json": r.get::<_, String>(8)?,
            }))
        }) {
            for item in iter.flatten() {
                hum_likes.push(item);
            }
        }
    }

    Ok(json!({
        "format": "asrx_sync_v3",
        "exported_at": Utc::now().timestamp(),
        "platform": std::env::consts::OS,
        "playlists": playlists,
        "links": links,
        "music_playlists": music_playlists,
        "music_tracks": music_tracks,
        "media_notes": media_notes,
        "episode_progress": episode_progress,
        "hum_likes": hum_likes,
    }))
}

pub fn import_sync_payload(db: &Arc<AppDb>, val: &Value) -> Result<WebDavImportCounts, String> {
    let mut counts = WebDavImportCounts::default();
    let mut conn = db.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
    ensure_playlist_tables(&conn)?;
    crate::backend::db_media_pos::ensure_media_pos_columns(&conn)?;
    crate::backend::db_episodes::ensure_episode_tables(&conn)?;
    crate::backend::db_hum::ensure_hum_tables(&conn)?;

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
                   name = CASE WHEN excluded.updated_at >= playlists.updated_at THEN excluded.name ELSE playlists.name END,
                   revision = max(playlists.revision, excluded.revision),
                   updated_at = max(playlists.updated_at, excluded.updated_at),
                   position = CASE WHEN excluded.updated_at >= playlists.updated_at THEN excluded.position ELSE playlists.position END,
                   sort_mode = CASE WHEN excluded.updated_at >= playlists.updated_at THEN excluded.sort_mode ELSE playlists.sort_mode END",
                params![id, name, is_sys, rev, upd, pos, sort],
            )
            .map_err(|e| format!("Плейлист «{name}»: {e}"))?;
            counts.playlists += 1;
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
            .map_err(|e| format!("Связь раздачи {hash_low}: {e}"))?;
            counts.links += 1;
        }
    }

    if let Some(arr) = val.get("music_playlists").and_then(|v| v.as_array()) {
        for p in arr {
            let Some(id) = p.get("id").and_then(|v| v.as_str()) else { continue };
            let Some(name) = p.get("name").and_then(|v| v.as_str()) else { continue };
            let source = p.get("source_url").and_then(|v| v.as_str()).unwrap_or("");
            let created = p.get("created_at").and_then(|v| v.as_i64()).unwrap_or(0);
            let updated = p.get("updated_at").and_then(|v| v.as_i64()).unwrap_or_else(|| Utc::now().timestamp());

            tx.execute(
                "INSERT INTO music_custom_playlists(id, name, source_url, created_at, updated_at)
                 VALUES(?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET
                   name = excluded.name,
                   source_url = excluded.source_url,
                   updated_at = max(music_custom_playlists.updated_at, excluded.updated_at)",
                params![id, name, source, created, updated],
            )
            .map_err(|e| format!("Музыкальный плейлист {name}: {e}"))?;
            counts.music_playlists += 1;
        }
    }

    if let Some(arr) = val.get("music_tracks").and_then(|v| v.as_array()) {
        for t in arr {
            let Some(pid) = t.get("playlist_id").and_then(|v| v.as_str()) else { continue };
            let Some(tid) = t.get("track_id").and_then(|v| v.as_str()) else { continue };
            let pos = t.get("position").and_then(|v| v.as_i64()).unwrap_or(0);
            let added = t.get("added_at").and_then(|v| v.as_i64()).unwrap_or(0);
            let json_str = t.get("track_json").and_then(|v| v.as_str()).unwrap_or("{}");

            tx.execute(
                "INSERT OR REPLACE INTO music_custom_playlist_tracks(playlist_id, track_id, position, added_at, track_json)
                 VALUES(?1, ?2, ?3, ?4, ?5)",
                params![pid, tid, pos, added, json_str],
            )
            .map_err(|e| format!("Трек плейлиста {tid}: {e}"))?;
            counts.music_tracks += 1;
        }
    }

    if let Some(arr) = val.get("media_notes").and_then(|v| v.as_array()) {
        for n in arr {
            let Some(hash) = n.get("infohash").and_then(|v| v.as_str()) else { continue };
            let hash_low = hash.trim().to_lowercase();
            if hash_low.is_empty() {
                continue;
            }
            let in_lib = n.get("in_lib").and_then(|v| v.as_i64()).unwrap_or(0);
            let watched = n.get("watched").and_then(|v| v.as_i64()).unwrap_or(0);
            let liked = n.get("liked").and_then(|v| v.as_i64()).unwrap_or(0);
            let opens = n.get("opens").and_then(|v| v.as_i64()).unwrap_or(0);
            let note = n.get("note").and_then(|v| v.as_str()).unwrap_or("");
            let updated = n.get("updated_at").and_then(|v| v.as_i64()).unwrap_or_else(|| Utc::now().timestamp());

            // 1. Merge non-position state (never clobbers position_secs / pos_updated_at!).
            tx.execute(
                "INSERT INTO asrx_media_state(infohash, in_lib, watched, liked, opens, note, updated_at)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(infohash) DO UPDATE SET
                   in_lib = max(asrx_media_state.in_lib, excluded.in_lib),
                   watched = max(asrx_media_state.watched, excluded.watched),
                   liked = max(asrx_media_state.liked, excluded.liked),
                   opens = max(asrx_media_state.opens, excluded.opens),
                   note = CASE WHEN excluded.note != '' AND excluded.updated_at >= asrx_media_state.updated_at THEN excluded.note ELSE asrx_media_state.note END,
                   updated_at = max(asrx_media_state.updated_at, excluded.updated_at)",
                params![hash_low, in_lib, watched, liked, opens, note, updated],
            )
            .map_err(|e| format!("Заметка {hash_low}: {e}"))?;

            // 2. Separately LWW-merge playback position if present (asrx_sync_v3).
            let pos_secs = n.get("position_secs").and_then(|v| v.as_i64()).unwrap_or(0).max(0);
            let dur_secs = n.get("duration_secs").and_then(|v| v.as_i64()).unwrap_or(0).max(0);
            let ep_idx = n.get("episode_idx").and_then(|v| v.as_i64()).unwrap_or(0).max(0);
            let ep_label = n.get("episode_label").and_then(|v| v.as_str()).unwrap_or("");
            let resume_text = n.get("resume_text").and_then(|v| v.as_str()).unwrap_or("");
            let last_source = n.get("last_source").and_then(|v| v.as_str()).unwrap_or("");
            let in_pos_ts = crate::backend::db_episodes::normalize_ts_ms(
                n.get("pos_updated_at").and_then(|v| v.as_i64()).unwrap_or(0),
            );
            let in_exact = n.get("pos_is_exact").and_then(|v| v.as_bool()).unwrap_or(true);
            let in_canon = n.get("canonical_key").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
            let in_pct = n.get("progress_pct").and_then(|v| v.as_i64()).unwrap_or(0).clamp(0, 100);

            if pos_secs > 0 || in_pct > 0 || in_pos_ts > 0 {
                let (cur_pos, cur_ts_raw, cur_exact_i, cur_canon): (i64, i64, i64, String) = tx
                    .query_row(
                        "SELECT position_secs, pos_updated_at, pos_is_exact, canonical_key
                         FROM asrx_media_state WHERE infohash = ?1",
                        params![hash_low],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .unwrap_or((0, 0, 1, String::new()));
                let cur_ts = crate::backend::db_episodes::normalize_ts_ms(cur_ts_raw);
                let cur_exact = cur_exact_i != 0;
                let exact_blocked = !in_exact && cur_exact && cur_pos >= 5;
                let accept = !exact_blocked
                    && (in_pos_ts > cur_ts || (cur_ts == 0 && pos_secs > cur_pos));
                if accept {
                    tx.execute(
                        "UPDATE asrx_media_state SET
                            position_secs = ?2,
                            duration_secs = CASE WHEN ?3 > 0 THEN ?3 ELSE duration_secs END,
                            episode_idx = ?4,
                            episode_label = ?5,
                            resume_text = ?6,
                            last_source = CASE WHEN ?7 != '' THEN ?7 ELSE last_source END,
                            pos_updated_at = ?8,
                            pos_is_exact = ?9,
                            canonical_key = CASE WHEN ?10 != '' THEN ?10 ELSE canonical_key END,
                            progress_pct = ?11
                         WHERE infohash = ?1",
                        params![
                            hash_low,
                            pos_secs,
                            dur_secs,
                            ep_idx,
                            ep_label,
                            resume_text,
                            last_source,
                            in_pos_ts,
                            if in_exact { 1i64 } else { 0i64 },
                            in_canon,
                            in_pct,
                        ],
                    )
                    .map_err(|e| format!("Позиция {hash_low}: {e}"))?;
                } else if cur_canon.is_empty() && !in_canon.is_empty() {
                    let _ = tx.execute(
                        "UPDATE asrx_media_state SET canonical_key = ?2 WHERE infohash = ?1",
                        params![hash_low, in_canon],
                    );
                }
            }
            counts.media_notes += 1;
        }
    }

    if let Some(arr) = val.get("episode_progress").and_then(|v| v.as_array()) {
        for e in arr {
            let Some(hash) = e.get("infohash").and_then(|v| v.as_str()) else { continue };
            let hash_low = hash.trim().to_lowercase();
            if hash_low.is_empty() {
                continue;
            }
            let file_idx = e.get("file_index").and_then(|v| v.as_i64()).unwrap_or(0).max(0);
            let ep_code = e.get("episode_code").and_then(|v| v.as_str()).unwrap_or("");
            let pos_secs = e.get("position_secs").and_then(|v| v.as_i64()).unwrap_or(0).max(0);
            let dur_secs = e.get("duration_secs").and_then(|v| v.as_i64()).unwrap_or(0).max(0);
            let watched_i = if e.get("watched").and_then(|v| v.as_bool()).unwrap_or(false)
                || e.get("watched").and_then(|v| v.as_i64()).unwrap_or(0) != 0
            {
                1i64
            } else {
                0i64
            };
            let last_dev = e.get("last_device").and_then(|v| v.as_str()).unwrap_or("");
            let last_src = e.get("last_source").and_then(|v| v.as_str()).unwrap_or("");
            let upd_s = e.get("updated_at").and_then(|v| v.as_i64()).unwrap_or_else(|| Utc::now().timestamp());
            let in_pos_ts = crate::backend::db_episodes::normalize_ts_ms(
                e.get("pos_updated_at").and_then(|v| v.as_i64()).unwrap_or(upd_s),
            );
            let in_exact = e.get("pos_is_exact").and_then(|v| v.as_bool()).unwrap_or(true);
            let in_canon = e.get("canonical_key").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
            let in_pct = e.get("progress_pct").and_then(|v| v.as_i64()).unwrap_or(0).clamp(0, 100);

            let prev: Option<(i64, i64, i64, String)> = tx
                .query_row(
                    "SELECT position_secs, pos_updated_at, pos_is_exact, canonical_key
                     FROM asrx_episode_progress WHERE infohash = ?1 AND file_index = ?2",
                    params![hash_low, file_idx],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .ok();
            let (accept_pos, cur_canon) = match prev {
                None => (true, String::new()),
                Some((cur_pos, cur_ts_raw, cur_exact_i, c_key)) => {
                    let cur_ts = crate::backend::db_episodes::normalize_ts_ms(cur_ts_raw);
                    let cur_exact = cur_exact_i != 0;
                    let exact_blocked = !in_exact && cur_exact && cur_pos >= 5;
                    (!exact_blocked && (in_pos_ts > cur_ts || (cur_ts == 0 && pos_secs > cur_pos)), c_key)
                }
            };
            if accept_pos {
                tx.execute(
                    "INSERT INTO asrx_episode_progress(
                        infohash, file_index, episode_code, position_secs, duration_secs,
                        watched, last_device, last_source, updated_at,
                        pos_updated_at, pos_is_exact, canonical_key, progress_pct
                     ) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                     ON CONFLICT(infohash, file_index) DO UPDATE SET
                        episode_code = CASE WHEN excluded.episode_code != '' THEN excluded.episode_code ELSE asrx_episode_progress.episode_code END,
                        position_secs = excluded.position_secs,
                        duration_secs = CASE WHEN excluded.duration_secs > 0 THEN excluded.duration_secs ELSE asrx_episode_progress.duration_secs END,
                        watched = MAX(asrx_episode_progress.watched, excluded.watched),
                        last_device = CASE WHEN excluded.last_device != '' THEN excluded.last_device ELSE asrx_episode_progress.last_device END,
                        last_source = CASE WHEN excluded.last_source != '' THEN excluded.last_source ELSE asrx_episode_progress.last_source END,
                        updated_at = MAX(asrx_episode_progress.updated_at, excluded.updated_at),
                        pos_updated_at = excluded.pos_updated_at,
                        pos_is_exact = excluded.pos_is_exact,
                        canonical_key = CASE WHEN excluded.canonical_key != '' THEN excluded.canonical_key ELSE asrx_episode_progress.canonical_key END,
                        progress_pct = excluded.progress_pct",
                    params![
                        hash_low,
                        file_idx,
                        ep_code,
                        pos_secs,
                        dur_secs,
                        watched_i,
                        last_dev,
                        last_src,
                        upd_s,
                        in_pos_ts,
                        if in_exact { 1i64 } else { 0i64 },
                        in_canon,
                        in_pct,
                    ],
                )
                .map_err(|err| format!("Прогресс серии {hash_low}#{file_idx}: {err}"))?;
            } else {
                let _ = tx.execute(
                    "UPDATE asrx_episode_progress SET
                        watched = MAX(watched, ?3),
                        canonical_key = CASE WHEN canonical_key = '' AND ?4 != '' THEN ?4 ELSE canonical_key END
                     WHERE infohash = ?1 AND file_index = ?2",
                    params![hash_low, file_idx, watched_i, if cur_canon.is_empty() { in_canon } else { cur_canon }],
                );
            }
            counts.episode_progress += 1;
        }
    }

    if let Some(arr) = val.get("hum_likes").and_then(|v| v.as_array()) {
        for l in arr {
            let Some(vid) = l.get("video_id").and_then(|v| v.as_str()) else { continue };
            let title = l.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let artist = l.get("artist").and_then(|v| v.as_str()).unwrap_or("");
            let album = l.get("album").and_then(|v| v.as_str()).unwrap_or("");
            let duration = l.get("duration_sec").and_then(|v| v.as_i64()).unwrap_or(0);
            let cover = l.get("cover_url").and_then(|v| v.as_str()).unwrap_or("");
            let source = l.get("source").and_then(|v| v.as_str()).unwrap_or("YouTube Music");
            let liked_at = l.get("liked_at").and_then(|v| v.as_i64()).unwrap_or_else(|| Utc::now().timestamp());
            let payload = l.get("payload_json").and_then(|v| v.as_str()).unwrap_or("{}");

            tx.execute(
                "INSERT OR REPLACE INTO asrx_hum_likes(video_id, title, artist, album, duration_sec, cover_url, source, liked_at, payload_json)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![vid, title, artist, album, duration, cover, source, liked_at, payload],
            )
            .map_err(|e| format!("Лайк {vid}: {e}"))?;
            counts.hum_likes += 1;
        }
    }

    tx.commit().map_err(|e| e.to_string())?;
    let _ = conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
    Ok(counts)
}
