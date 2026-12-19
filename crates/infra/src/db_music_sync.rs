use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use torrserver_core::{MusicTasteEntry, MusicTrack};

use crate::db::{AppDatabase, DbError};
use crate::db_music::{map_music_track_row, TRACK_SELECT_COLS};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MusicSyncTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub genre: String,
    pub torrent_hash: String,
    pub torrent_title: String,
    pub file_id: i32,
    pub file_name: String,
    pub file_size: u64,
    pub magnet: String,
    pub cover_url: String,
    pub liked: bool,
    pub disliked: bool,
    pub played_at: i64,
    pub reason_label: String,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub audio_format: String,
    #[serde(default)]
    pub bitrate_kbps: u32,
    #[serde(default)]
    pub sample_rate_hz: u32,
    #[serde(default)]
    pub bit_depth: u8,
    #[serde(default)]
    pub replay_gain_db: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MusicSyncCustomPlaylist {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub tracks: Vec<MusicTrack>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MusicSyncBundle {
    pub exported_at: i64,
    #[serde(default)]
    pub tastes: Vec<MusicTasteEntry>,
    #[serde(default)]
    pub tracks: Vec<MusicSyncTrack>,
    #[serde(default)]
    pub custom_playlists: Vec<MusicSyncCustomPlaylist>,
}

impl AppDatabase {
    /// Exports music tastes, likes, dislikes, custom playlists, and «Мои треки» metadata without device-local `saved_path`.
    pub fn export_music_sync_bundle(&self) -> Result<MusicSyncBundle, DbError> {
        let tastes = self.list_music_tastes()?;
        let Some(arc) = self.conn_arc() else {
            return Ok(MusicSyncBundle {
                exported_at: Utc::now().timestamp(),
                tastes,
                tracks: Vec::new(),
                custom_playlists: Vec::new(),
            });
        };
        let tracks = {
            let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
            let sql = format!(
                "SELECT {TRACK_SELECT_COLS} FROM music_tracks
                 WHERE liked = 1 OR disliked = 1
                 ORDER BY played_at DESC LIMIT 400"
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map([], map_music_track_row)?;
            let list: Vec<MusicTrack> = rows.collect::<Result<Vec<_>, _>>()?;
            drop(stmt);
            drop(conn);
            list.into_iter()
                .map(|t| MusicSyncTrack {
                    id: t.id,
                    title: t.title,
                    artist: t.artist,
                    genre: t.genre,
                    torrent_hash: t.torrent_hash,
                    torrent_title: t.torrent_title,
                    file_id: t.file_id,
                    file_name: t.file_name,
                    file_size: t.file_size,
                    magnet: t.magnet,
                    cover_url: t.cover_url,
                    liked: t.liked,
                    disliked: t.disliked,
                    played_at: t.played_at,
                    reason_label: t.reason_label,
                    duration_ms: t.duration_ms,
                    audio_format: t.audio_format,
                    bitrate_kbps: t.bitrate_kbps,
                    sample_rate_hz: t.sample_rate_hz,
                    bit_depth: t.bit_depth,
                    replay_gain_db: t.replay_gain_db,
                })
                .collect()
        };
        let mut custom_playlists = Vec::new();
        for pl in self.list_custom_music_playlists().unwrap_or_default() {
            let mut pl_tracks = self.list_custom_playlist_tracks(&pl.id).unwrap_or_default();
            for tr in &mut pl_tracks {
                tr.saved_path.clear();
            }
            custom_playlists.push(MusicSyncCustomPlaylist {
                id: pl.id,
                name: pl.name,
                source_url: pl.source_url,
                created_at: pl.created_at,
                updated_at: pl.updated_at,
                tracks: pl_tracks,
            });
        }
        Ok(MusicSyncBundle {
            exported_at: Utc::now().timestamp(),
            tastes,
            tracks,
            custom_playlists,
        })
    }

    /// Merges remote WebDAV music tastes, liked/disliked tracks, and `custom_playlists` WITHOUT overwriting local `saved_path`.
    pub fn merge_music_sync_bundle(&self, bundle: &MusicSyncBundle) -> Result<usize, DbError> {
        if self.is_read_only() {
            return Ok(0);
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(0);
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut merged = 0usize;

        for t in &bundle.tastes {
            let clean = t.tag.trim();
            if clean.is_empty() {
                continue;
            }
            conn.execute(
                "INSERT INTO music_tastes (tag, weight, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(tag) DO UPDATE SET
                   weight = CASE WHEN excluded.updated_at > music_tastes.updated_at THEN excluded.weight ELSE music_tastes.weight END,
                   updated_at = MAX(music_tastes.updated_at, excluded.updated_at)",
                params![clean, t.weight as f64, t.updated_at],
            )?;
            merged += 1;
        }

        for tr in &bundle.tracks {
            if tr.id.trim().is_empty() {
                continue;
            }
            conn.execute(
                "INSERT INTO music_tracks (
                    id, title, artist, genre, torrent_hash, torrent_title, file_id, file_name,
                    file_size, magnet, cover_url, liked, disliked, saved_path, played_at, reason_label,
                    duration_ms, audio_format, bitrate_kbps, sample_rate_hz, bit_depth, replay_gain_db
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, '', ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)
                 ON CONFLICT(id) DO UPDATE SET
                    liked = CASE WHEN excluded.played_at >= music_tracks.played_at THEN excluded.liked ELSE MAX(music_tracks.liked, excluded.liked) END,
                    disliked = CASE WHEN excluded.played_at >= music_tracks.played_at THEN excluded.disliked ELSE MAX(music_tracks.disliked, excluded.disliked) END,
                    played_at = MAX(music_tracks.played_at, excluded.played_at),
                    cover_url = CASE WHEN music_tracks.cover_url = '' THEN excluded.cover_url ELSE music_tracks.cover_url END,
                    duration_ms = CASE WHEN music_tracks.duration_ms = 0 THEN excluded.duration_ms ELSE music_tracks.duration_ms END,
                    audio_format = CASE WHEN music_tracks.audio_format = '' THEN excluded.audio_format ELSE music_tracks.audio_format END",
                params![
                    tr.id,
                    tr.title,
                    tr.artist,
                    tr.genre,
                    tr.torrent_hash,
                    tr.torrent_title,
                    tr.file_id,
                    tr.file_name,
                    tr.file_size as i64,
                    tr.magnet,
                    tr.cover_url,
                    if tr.liked { 1i32 } else { 0i32 },
                    if tr.disliked { 1i32 } else { 0i32 },
                    tr.played_at,
                    tr.reason_label,
                    tr.duration_ms as i64,
                    tr.audio_format,
                    tr.bitrate_kbps as i64,
                    tr.sample_rate_hz as i64,
                    tr.bit_depth as i64,
                    tr.replay_gain_db.map(|v| v as f64),
                ],
            )?;
            merged += 1;
        }

        for pl in &bundle.custom_playlists {
            let pid = pl.id.trim();
            if pid.is_empty() || pl.name.trim().is_empty() {
                continue;
            }
            let local_upd: Option<i64> = conn
                .query_row(
                    "SELECT updated_at FROM music_custom_playlists WHERE id = ?1",
                    params![pid],
                    |r| r.get(0),
                )
                .ok();
            let should_apply_meta = local_upd.map(|lu| pl.updated_at >= lu).unwrap_or(true);
            if should_apply_meta {
                conn.execute(
                    "INSERT INTO music_custom_playlists (id, name, source_url, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(id) DO UPDATE SET
                        name = excluded.name,
                        source_url = excluded.source_url,
                        updated_at = excluded.updated_at",
                    params![pid, pl.name.trim(), pl.source_url.trim(), pl.created_at, pl.updated_at],
                )?;
                let mut pos: i64 = conn
                    .query_row(
                        "SELECT COALESCE(MAX(position), -1) + 1 FROM music_custom_playlist_tracks WHERE playlist_id = ?1",
                        params![pid],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                for tr in &pl.tracks {
                    if tr.id.trim().is_empty() {
                        continue;
                    }
                    let mut clean_tr = tr.clone();
                    clean_tr.saved_path.clear();
                    if let Ok(json) = serde_json::to_string(&clean_tr) {
                        conn.execute(
                            "INSERT INTO music_custom_playlist_tracks (playlist_id, track_id, position, added_at, track_json)
                             VALUES (?1, ?2, ?3, ?4, ?5)
                             ON CONFLICT(playlist_id, track_id) DO UPDATE SET track_json = excluded.track_json",
                            params![pid, clean_tr.id, pos, pl.updated_at, json],
                        )?;
                        pos += 1;
                    }
                }
                merged += 1;
            }
        }
        Ok(merged)
    }
}
