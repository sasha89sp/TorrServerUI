//! Local user preferences for peers (`petname`, `WoT`, `ignored`), rooms (`muted`, `unread_count`),
//! and local profile settings inside `chat.db`. Strictly UI-agnostic.

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::P2pResult;
use crate::storage::db::ChatDb;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerPrefRecord {
    pub peer_id: String,
    pub display_name: String,
    pub petname: String,
    pub wot_trusted: bool,
    pub ignored: bool,
    pub updated_at: i64,
}

impl PeerPrefRecord {
    /// Returns the preferred human-readable label: local petname -> remote display_name -> short id.
    pub fn effective_label(&self) -> String {
        let pet = self.petname.trim();
        if !pet.is_empty() {
            return pet.to_string();
        }
        let disp = self.display_name.trim();
        if !disp.is_empty() {
            return disp.to_string();
        }
        self.peer_id.chars().take(10).collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomPrefRecord {
    pub room_id: String,
    pub muted: bool,
    pub unread_count: u32,
}

pub(crate) fn ensure_prefs_tables(conn: &Connection) -> P2pResult<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS peer_prefs (
            peer_id      TEXT PRIMARY KEY,
            display_name TEXT NOT NULL DEFAULT '',
            petname      TEXT NOT NULL DEFAULT '',
            wot_trusted  INTEGER NOT NULL DEFAULT 0,
            ignored      INTEGER NOT NULL DEFAULT 0,
            updated_at   INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS room_prefs (
            room_id      TEXT PRIMARY KEY,
            muted        INTEGER NOT NULL DEFAULT 0,
            unread_count INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS local_profile (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL DEFAULT ''
        );
        ",
    )?;
    Ok(())
}

impl ChatDb {
    pub fn get_local_profile_value(&self, key: &str) -> P2pResult<Option<String>> {
        let conn = self.lock_conn()?;
        let val = conn
            .query_row(
                "SELECT value FROM local_profile WHERE key = ?1",
                params![key],
                |r| r.get::<_, String>(0),
            )
            .optional()?;
        Ok(val)
    }

    pub fn set_local_profile_value(&self, key: &str, value: &str) -> P2pResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO local_profile (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_peer_pref(&self, peer_id: &str) -> P2pResult<Option<PeerPrefRecord>> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                "SELECT peer_id, display_name, petname, wot_trusted, ignored, updated_at
                 FROM peer_prefs WHERE peer_id = ?1",
                params![peer_id],
                |r| {
                    Ok(PeerPrefRecord {
                        peer_id: r.get(0)?,
                        display_name: r.get(1)?,
                        petname: r.get(2)?,
                        wot_trusted: r.get::<_, i32>(3)? != 0,
                        ignored: r.get::<_, i32>(4)? != 0,
                        updated_at: r.get(5)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_peer_prefs(&self) -> P2pResult<Vec<PeerPrefRecord>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT peer_id, display_name, petname, wot_trusted, ignored, updated_at
             FROM peer_prefs ORDER BY updated_at DESC",
        )?;
        let iter = stmt.query_map([], |r| {
            Ok(PeerPrefRecord {
                peer_id: r.get(0)?,
                display_name: r.get(1)?,
                petname: r.get(2)?,
                wot_trusted: r.get::<_, i32>(3)? != 0,
                ignored: r.get::<_, i32>(4)? != 0,
                updated_at: r.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for item in iter.flatten() {
            out.push(item);
        }
        Ok(out)
    }

    pub fn upsert_peer_pref(&self, rec: &PeerPrefRecord) -> P2pResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO peer_prefs (peer_id, display_name, petname, wot_trusted, ignored, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(peer_id) DO UPDATE SET
                 display_name = excluded.display_name,
                 petname      = excluded.petname,
                 wot_trusted  = excluded.wot_trusted,
                 ignored      = excluded.ignored,
                 updated_at   = excluded.updated_at",
            params![
                rec.peer_id,
                rec.display_name,
                rec.petname,
                i32::from(rec.wot_trusted),
                i32::from(rec.ignored),
                rec.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn set_peer_display_name(&self, peer_id: &str, display_name: &str) -> P2pResult<()> {
        let clean: String = display_name.trim().chars().take(40).collect();
        let now = Utc::now().timestamp();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO peer_prefs (peer_id, display_name, petname, wot_trusted, ignored, updated_at)
             VALUES (?1, ?2, '', 0, 0, ?3)
             ON CONFLICT(peer_id) DO UPDATE SET
                 display_name = excluded.display_name,
                 updated_at   = excluded.updated_at",
            params![peer_id, clean, now],
        )?;
        Ok(())
    }

    pub fn set_peer_pref(
        &self,
        peer_id: &str,
        display_name: &str,
        wot_trusted: bool,
        ignored: bool,
    ) -> P2pResult<()> {
        let now = Utc::now().timestamp();
        let existing = self.get_peer_pref(peer_id)?.unwrap_or_default();
        let disp = if !display_name.trim().is_empty() {
            display_name.trim().to_string()
        } else {
            existing.display_name
        };
        self.upsert_peer_pref(&PeerPrefRecord {
            peer_id: peer_id.to_string(),
            display_name: disp,
            petname: existing.petname,
            wot_trusted,
            ignored,
            updated_at: now,
        })
    }

    pub fn get_room_pref(&self, room_id: &str) -> P2pResult<RoomPrefRecord> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                "SELECT room_id, muted, unread_count FROM room_prefs WHERE room_id = ?1",
                params![room_id],
                |r| {
                    Ok(RoomPrefRecord {
                        room_id: r.get(0)?,
                        muted: r.get::<_, i32>(1)? != 0,
                        unread_count: r.get::<_, u32>(2)?,
                    })
                },
            )
            .optional()?;
        Ok(row.unwrap_or_else(|| RoomPrefRecord {
            room_id: room_id.to_string(),
            muted: false,
            unread_count: 0,
        }))
    }

    pub fn list_room_prefs(&self) -> P2pResult<Vec<RoomPrefRecord>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare("SELECT room_id, muted, unread_count FROM room_prefs")?;
        let iter = stmt.query_map([], |r| {
            Ok(RoomPrefRecord {
                room_id: r.get(0)?,
                muted: r.get::<_, i32>(1)? != 0,
                unread_count: r.get::<_, u32>(2)?,
            })
        })?;
        let mut out = Vec::new();
        for item in iter.flatten() {
            out.push(item);
        }
        Ok(out)
    }

    pub fn set_room_muted(&self, room_id: &str, muted: bool) -> P2pResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO room_prefs (room_id, muted, unread_count) VALUES (?1, ?2, 0)
             ON CONFLICT(room_id) DO UPDATE SET muted = excluded.muted",
            params![room_id, i32::from(muted)],
        )?;
        Ok(())
    }

    pub fn increment_room_unread(&self, room_id: &str) -> P2pResult<u32> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO room_prefs (room_id, muted, unread_count) VALUES (?1, 0, 1)
             ON CONFLICT(room_id) DO UPDATE SET unread_count = unread_count + 1",
            params![room_id],
        )?;
        let count: u32 = conn.query_row(
            "SELECT unread_count FROM room_prefs WHERE room_id = ?1",
            params![room_id],
            |r| r.get(0),
        )?;
        Ok(count)
    }

    pub fn mark_room_read(&self, room_id: &str) -> P2pResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO room_prefs (room_id, muted, unread_count) VALUES (?1, 0, 0)
             ON CONFLICT(room_id) DO UPDATE SET unread_count = 0",
            params![room_id],
        )?;
        conn.execute(
            "UPDATE messages SET is_read = 1 WHERE chat_id = ?1 AND is_read = 0",
            params![room_id],
        )?;
        Ok(())
    }

    pub fn total_unmuted_unread(&self) -> P2pResult<u32> {
        let conn = self.lock_conn()?;
        let total: u32 = conn.query_row(
            "SELECT COALESCE(SUM(unread_count), 0) FROM room_prefs WHERE muted = 0",
            [],
            |r| r.get(0),
        )?;
        Ok(total)
    }
}
