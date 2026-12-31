//! Atomic move/copy helpers for SQLite playlists preserving original `added_at`.

use chrono::Utc;
use rusqlite::{params, OptionalExtension};

use crate::backend::db::AppDb;
use crate::backend::db_playlists::ensure_playlist_tables;

impl AppDb {
    /// Atomically copies or moves a torrent link between playlists in one SQLite transaction.
    ///
    /// When `preserve_date` is `true`, keeps `added_at` from `from_playlist_id` (or the earliest
    /// existing `added_at` for this hash across playlists, falling back to `now` only if absent).
    /// When `remove_source` is `true`, removes the link from `from_playlist_id` if different.
    /// Returns `(effective_added_at, preserved)`.
    pub fn transfer_torrent_playlist(
        &self,
        from_playlist_id: Option<&str>,
        to_playlist_id: &str,
        torrent_hash: &str,
        remove_source: bool,
        preserve_date: bool,
    ) -> Result<(i64, bool), String> {
        let hash = torrent_hash.trim().to_lowercase();
        let to_id = to_playlist_id.trim();
        let from_id = from_playlist_id
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if hash.is_empty() || to_id.is_empty() {
            return Err("Пустой infohash или целевой плейлист".to_string());
        }

        let mut conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        ensure_playlist_tables(&conn)?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("transfer_torrent_playlist tx error: {e}"))?;

        let exists: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM playlists WHERE id = ?1",
                params![to_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            return Err(format!("Плейлист «{to_id}» не найден в базе данных"));
        }

        let now = Utc::now().timestamp();
        let mut preserved = false;
        let effective_added_at = if preserve_date {
            let from_ts: Option<i64> = if let Some(fid) = from_id {
                tx.query_row(
                    "SELECT added_at FROM playlist_torrents WHERE playlist_id = ?1 AND torrent_hash = ?2",
                    params![fid, hash],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| format!("read source added_at error: {e}"))?
            } else {
                None
            };
            let picked = match from_ts.filter(|&v| v > 0) {
                Some(v) => Some(v),
                None => tx
                    .query_row(
                        "SELECT MIN(added_at) FROM playlist_torrents WHERE torrent_hash = ?1 AND added_at > 0",
                        params![hash],
                        |r| r.get::<_, Option<i64>>(0),
                    )
                    .optional()
                    .map_err(|e| format!("read min added_at error: {e}"))?
                    .flatten()
                    .filter(|&v| v > 0),
            };
            if let Some(v) = picked {
                preserved = true;
                v
            } else {
                now
            }
        } else {
            now
        };

        let next_pos: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_torrents WHERE playlist_id = ?1",
                params![to_id],
                |r| r.get(0),
            )
            .unwrap_or(0);

        tx.execute(
            "INSERT OR IGNORE INTO playlist_torrents(playlist_id, torrent_hash, added_at, position)
             VALUES(?1, ?2, ?3, ?4)",
            params![to_id, hash, effective_added_at, next_pos],
        )
        .map_err(|e| format!("transfer insert playlist error: {e}"))?;

        if remove_source {
            if let Some(fid) = from_id.filter(|&f| f != to_id) {
                tx.execute(
                    "DELETE FROM playlist_torrents WHERE playlist_id = ?1 AND torrent_hash = ?2",
                    params![fid, hash],
                )
                .map_err(|e| format!("transfer delete source error: {e}"))?;
                let _ = tx.execute(
                    "UPDATE playlists SET revision = revision + 1, updated_at = ?2 WHERE id = ?1",
                    params![fid, now],
                );
            }
        }

        let _ = tx.execute(
            "UPDATE playlists SET revision = revision + 1, updated_at = ?2 WHERE id = ?1",
            params![to_id, now],
        );

        tx.commit()
            .map_err(|e| format!("transfer_torrent_playlist commit error: {e}"))?;
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
        Ok((effective_added_at, preserved))
    }

    /// Atomically copies or moves a music track between custom playlists in one SQLite transaction.
    ///
    /// When `preserve_date` is `true`, keeps `added_at` from `from_playlist_id` (or the earliest
    /// existing `added_at` for this track across playlists, falling back to `now` only if absent).
    /// Returns `(effective_added_at, preserved)`.
    pub fn transfer_music_playlist_track(
        &self,
        from_playlist_id: Option<&str>,
        to_playlist_id: &str,
        track_id: &str,
        track_json: &str,
        remove_source: bool,
        preserve_date: bool,
    ) -> Result<(i64, bool), String> {
        let to_id = to_playlist_id.trim();
        let tid = track_id.trim();
        let from_id = from_playlist_id
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if to_id.is_empty() || tid.is_empty() {
            return Err("Не указан целевой плейлист или ID трека".to_string());
        }

        let mut conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        ensure_playlist_tables(&conn)?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("transfer_music_playlist_track tx error: {e}"))?;

        let exists: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM music_custom_playlists WHERE id = ?1",
                params![to_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            return Err(format!("Муз. плейлист «{to_id}» не найден в базе данных"));
        }

        let now = Utc::now().timestamp();
        let mut preserved = false;
        let effective_added_at = if preserve_date {
            let from_ts: Option<i64> = if let Some(fid) = from_id {
                tx.query_row(
                    "SELECT added_at FROM music_custom_playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
                    params![fid, tid],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| format!("read source music added_at error: {e}"))?
            } else {
                None
            };
            let picked = match from_ts.filter(|&v| v > 0) {
                Some(v) => Some(v),
                None => tx
                    .query_row(
                        "SELECT MIN(added_at) FROM music_custom_playlist_tracks WHERE track_id = ?1 AND added_at > 0",
                        params![tid],
                        |r| r.get::<_, Option<i64>>(0),
                    )
                    .optional()
                    .map_err(|e| format!("read min music added_at error: {e}"))?
                    .flatten()
                    .filter(|&v| v > 0),
            };
            if let Some(v) = picked {
                preserved = true;
                v
            } else {
                now
            }
        } else {
            now
        };

        let next_pos: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(position), -1) + 1 FROM music_custom_playlist_tracks WHERE playlist_id = ?1",
                params![to_id],
                |r| r.get(0),
            )
            .unwrap_or(0);

        tx.execute(
            "INSERT INTO music_custom_playlist_tracks(playlist_id, track_id, position, added_at, track_json)
             VALUES(?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(playlist_id, track_id) DO UPDATE SET track_json = excluded.track_json",
            params![to_id, tid, next_pos, effective_added_at, track_json],
        )
        .map_err(|e| format!("transfer insert music track error: {e}"))?;

        if remove_source {
            if let Some(fid) = from_id.filter(|&f| f != to_id) {
                tx.execute(
                    "DELETE FROM music_custom_playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
                    params![fid, tid],
                )
                .map_err(|e| format!("transfer delete source music track error: {e}"))?;
                let _ = tx.execute(
                    "UPDATE music_custom_playlists SET updated_at = ?2 WHERE id = ?1",
                    params![fid, now],
                );
            }
        }

        let _ = tx.execute(
            "UPDATE music_custom_playlists SET updated_at = ?2 WHERE id = ?1",
            params![to_id, now],
        );

        tx.commit()
            .map_err(|e| format!("transfer_music_playlist_track commit error: {e}"))?;
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
        Ok((effective_added_at, preserved))
    }
}
