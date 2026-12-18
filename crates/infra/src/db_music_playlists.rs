use rusqlite::params;
use torrserver_core::PinnedMusicPlaylist;

use crate::db::{AppDatabase, DbError};

impl AppDatabase {
    pub fn list_pinned_music_playlists(&self) -> Result<Vec<PinnedMusicPlaylist>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT id, query, format_index, created_at
             FROM music_pinned_playlists
             ORDER BY created_at DESC LIMIT 24",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(PinnedMusicPlaylist {
                    id: r.get(0)?,
                    query: r.get(1)?,
                    format_index: r.get(2)?,
                    created_at: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn save_pinned_music_playlist(
        &self,
        playlist: &PinnedMusicPlaylist,
    ) -> Result<(), DbError> {
        if self.is_read_only() || playlist.id.trim().is_empty() || playlist.query.trim().is_empty() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "INSERT INTO music_pinned_playlists (id, query, format_index, created_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET
                query = excluded.query,
                format_index = excluded.format_index,
                created_at = excluded.created_at",
            params![
                playlist.id,
                playlist.query,
                playlist.format_index,
                playlist.created_at
            ],
        )?;
        Ok(())
    }

    pub fn remove_pinned_music_playlist(&self, id: &str) -> Result<(), DbError> {
        if self.is_read_only() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute("DELETE FROM music_pinned_playlists WHERE id = ?1", params![id])?;
        Ok(())
    }
}
