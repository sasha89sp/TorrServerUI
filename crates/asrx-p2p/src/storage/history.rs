use chrono::Utc;
use rusqlite::{params, OptionalExtension};

use crate::crypto::{MasterStorageKey, RoomKeyCipher};
use crate::error::{P2pError, P2pResult};
pub(crate) use crate::storage::history_rows::{
    collect_rows, map_bookmark_row, map_catalog_row, map_message_row,
};
use crate::storage::{build_fts5_match_query, ChatDb, HistoryStore};
use crate::types::{
    extract_bookmarks_from_message, AttachmentRecord, BookmarkRecord, CatalogItem, ChatMessage,
    PeerRecord, RoomRecord, TorrentCategory, TrustLevel,
};

impl HistoryStore for ChatDb {
    fn upsert_message(&self, msg: &ChatMessage) -> P2pResult<bool> {
        let conn = self.lock_conn()?;
        let changed = conn.execute(
            "INSERT OR IGNORE INTO messages
                (id, chat_id, sender_id, hlc, content, status, is_read, is_pinned, edited_at, is_deleted)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                msg.id,
                msg.chat_id,
                msg.sender_id,
                msg.hlc,
                msg.content,
                msg.status.as_str(),
                i32::from(msg.is_read),
                i32::from(msg.is_pinned),
                msg.edited_at,
                i32::from(msg.is_deleted),
            ],
        )?;
        if changed == 0 {
            return Ok(false);
        }
        if !msg.is_deleted {
            let now = Utc::now().timestamp();
            for bm in extract_bookmarks_from_message(&msg.id, &msg.chat_id, &msg.content, now) {
                let _ = conn.execute(
                    "INSERT OR IGNORE INTO bookmarks
                        (id, source_chat_id, title, magnet_uri, file_ticket, url, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        bm.id,
                        bm.source_chat_id,
                        bm.title,
                        bm.magnet_uri,
                        bm.file_ticket,
                        bm.url,
                        bm.created_at,
                    ],
                );
            }
        }
        Ok(true)
    }

    fn edit_message(&self, msg_id: &str, new_content: &str, edited_at: i64) -> P2pResult<()> {
        let conn = self.lock_conn()?;
        let rows = conn.execute(
            "UPDATE messages
             SET content = ?1, edited_at = ?2
             WHERE id = ?3 AND is_deleted = 0",
            params![new_content, edited_at, msg_id],
        )?;
        if rows == 0 {
            return Err(P2pError::NotFound(format!("message {msg_id}")));
        }
        Ok(())
    }

    fn delete_message_tombstone(&self, msg_id: &str, edited_at: i64) -> P2pResult<()> {
        let conn = self.lock_conn()?;
        let rows = conn.execute(
            "UPDATE messages
             SET content = '', is_deleted = 1, is_pinned = 0, edited_at = ?1
             WHERE id = ?2",
            params![edited_at, msg_id],
        )?;
        if rows == 0 {
            return Err(P2pError::NotFound(format!("message {msg_id}")));
        }
        Ok(())
    }

    fn list_messages(
        &self,
        chat_id: &str,
        limit: usize,
        before_hlc: Option<&str>,
    ) -> P2pResult<Vec<ChatMessage>> {
        let conn = self.lock_conn()?;
        let lim = limit.clamp(1, 500) as i64;
        let mut out = if let Some(cursor) = before_hlc {
            let mut stmt = conn.prepare_cached(
                "SELECT id, chat_id, sender_id, hlc, content, status, is_read, is_pinned, edited_at, is_deleted
                 FROM messages
                 WHERE chat_id = ?1 AND hlc < ?2
                 ORDER BY hlc DESC, id DESC
                 LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![chat_id, cursor, lim], map_message_row)?;
            collect_rows(rows)?
        } else {
            let mut stmt = conn.prepare_cached(
                "SELECT id, chat_id, sender_id, hlc, content, status, is_read, is_pinned, edited_at, is_deleted
                 FROM messages
                 WHERE chat_id = ?1
                 ORDER BY hlc DESC, id DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![chat_id, lim], map_message_row)?;
            collect_rows(rows)?
        };
        out.reverse();
        Ok(out)
    }

    fn search_messages_fts(
        &self,
        chat_id: Option<&str>,
        query: &str,
        limit: usize,
    ) -> P2pResult<Vec<ChatMessage>> {
        let Some(fts_q) = build_fts5_match_query(query) else {
            return Ok(Vec::new());
        };
        let conn = self.lock_conn()?;
        let lim = limit.clamp(1, 200) as i64;
        if let Some(cid) = chat_id {
            let mut stmt = conn.prepare_cached(
                "SELECT m.id, m.chat_id, m.sender_id, m.hlc, m.content, m.status, m.is_read, m.is_pinned, m.edited_at, m.is_deleted
                 FROM messages_fts f
                 JOIN messages m ON m.rowid = f.rowid
                 WHERE messages_fts MATCH ?1 AND m.chat_id = ?2 AND m.is_deleted = 0
                 ORDER BY m.hlc DESC
                 LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![fts_q, cid, lim], map_message_row)?;
            collect_rows(rows)
        } else {
            let mut stmt = conn.prepare_cached(
                "SELECT m.id, m.chat_id, m.sender_id, m.hlc, m.content, m.status, m.is_read, m.is_pinned, m.edited_at, m.is_deleted
                 FROM messages_fts f
                 JOIN messages m ON m.rowid = f.rowid
                 WHERE messages_fts MATCH ?1 AND m.is_deleted = 0
                 ORDER BY m.hlc DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![fts_q, lim], map_message_row)?;
            collect_rows(rows)
        }
    }

    fn upsert_catalog_item(&self, item: &CatalogItem) -> P2pResult<()> {
        let conn = self.lock_conn()?;
        let tags_str = item.tags.join(", ");
        conn.execute(
            "INSERT INTO catalog_items
                (id, room_id, category, title, version_or_year, tags, description, thumb,
                 magnet_uri, file_ticket, content_blake3, approve_score, spam_score, malware_score, is_hidden)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                version_or_year = excluded.version_or_year,
                tags = excluded.tags,
                description = excluded.description,
                thumb = excluded.thumb,
                magnet_uri = excluded.magnet_uri,
                file_ticket = excluded.file_ticket,
                content_blake3 = excluded.content_blake3,
                approve_score = excluded.approve_score,
                spam_score = excluded.spam_score,
                malware_score = excluded.malware_score,
                is_hidden = excluded.is_hidden",
            params![
                item.id,
                item.room_id,
                item.category.as_str(),
                item.title,
                item.version_or_year,
                tags_str,
                item.description,
                item.thumb,
                item.magnet_uri,
                item.file_ticket,
                item.content_blake3,
                item.approve_score,
                item.spam_score,
                item.malware_score,
                i32::from(item.is_hidden),
            ],
        )?;
        Ok(())
    }

    fn search_catalog_fts(
        &self,
        room_id: Option<&str>,
        category: Option<TorrentCategory>,
        query: &str,
        limit: usize,
    ) -> P2pResult<Vec<CatalogItem>> {
        let conn = self.lock_conn()?;
        let lim = limit.clamp(1, 200) as i64;
        let cat_str = category.map(TorrentCategory::as_str);
        if let Some(fts_q) = build_fts5_match_query(query) {
            let mut stmt = conn.prepare_cached(
                "SELECT c.id, c.room_id, c.category, c.title, c.version_or_year, c.tags, c.description,
                        c.thumb, c.magnet_uri, c.file_ticket, c.content_blake3,
                        c.approve_score, c.spam_score, c.malware_score, c.is_hidden
                 FROM catalog_fts f
                 JOIN catalog_items c ON c.rowid = f.rowid
                 WHERE catalog_fts MATCH ?1
                   AND c.is_hidden = 0
                   AND (?2 IS NULL OR c.room_id = ?2)
                   AND (?3 IS NULL OR c.category = ?3)
                 ORDER BY (c.approve_score - c.spam_score - c.malware_score * 3.0) DESC
                 LIMIT ?4",
            )?;
            let rows = stmt.query_map(params![fts_q, room_id, cat_str, lim], map_catalog_row)?;
            collect_rows(rows)
        } else {
            let mut stmt = conn.prepare_cached(
                "SELECT id, room_id, category, title, version_or_year, tags, description,
                        thumb, magnet_uri, file_ticket, content_blake3,
                        approve_score, spam_score, malware_score, is_hidden
                 FROM catalog_items
                 WHERE is_hidden = 0
                   AND (?1 IS NULL OR room_id = ?1)
                   AND (?2 IS NULL OR category = ?2)
                 ORDER BY (approve_score - spam_score - malware_score * 3.0) DESC
                 LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![room_id, cat_str, lim], map_catalog_row)?;
            collect_rows(rows)
        }
    }

    fn list_bookmarks(&self, query: Option<&str>, limit: usize) -> P2pResult<Vec<BookmarkRecord>> {
        let conn = self.lock_conn()?;
        let lim = limit.clamp(1, 500) as i64;
        if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
            let pattern = format!("%{q}%");
            let mut stmt = conn.prepare_cached(
                "SELECT id, source_chat_id, title, magnet_uri, file_ticket, url, created_at
                 FROM bookmarks
                 WHERE title LIKE ?1 OR COALESCE(magnet_uri,'') LIKE ?1 OR COALESCE(url,'') LIKE ?1
                 ORDER BY created_at DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![pattern, lim], map_bookmark_row)?;
            collect_rows(rows)
        } else {
            let mut stmt = conn.prepare_cached(
                "SELECT id, source_chat_id, title, magnet_uri, file_ticket, url, created_at
                 FROM bookmarks
                 ORDER BY created_at DESC
                 LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![lim], map_bookmark_row)?;
            collect_rows(rows)
        }
    }

    fn upsert_peer(&self, peer: &PeerRecord) -> P2pResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO peers (endpoint_id, display_name, first_seen, last_seen, trust_level, seeding_score)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(endpoint_id) DO UPDATE SET
                display_name = excluded.display_name,
                last_seen = MAX(peers.last_seen, excluded.last_seen),
                trust_level = excluded.trust_level,
                seeding_score = excluded.seeding_score",
            params![
                peer.endpoint_id,
                peer.display_name,
                peer.first_seen,
                peer.last_seen,
                peer.trust_level as i32,
                peer.seeding_score,
            ],
        )?;
        Ok(())
    }

    fn get_peer(&self, endpoint_id: &str) -> P2pResult<Option<PeerRecord>> {
        let conn = self.lock_conn()?;
        let rec = conn
            .query_row(
                "SELECT endpoint_id, display_name, first_seen, last_seen, trust_level, seeding_score
                 FROM peers WHERE endpoint_id = ?1",
                params![endpoint_id],
                |r| {
                    Ok(PeerRecord {
                        endpoint_id: r.get(0)?,
                        display_name: r.get(1)?,
                        first_seen: r.get(2)?,
                        last_seen: r.get(3)?,
                        trust_level: TrustLevel::from_i32(r.get(4)?),
                        seeding_score: r.get(5)?,
                    })
                },
            )
            .optional()?;
        Ok(rec)
    }

    fn upsert_room(&self, room: &RoomRecord) -> P2pResult<()> {
        let conn = self.lock_conn()?;
        let admins = serde_json::to_string(&room.admin_ids)
            .map_err(|e| P2pError::Codec(e.to_string()))?;
        let bans =
            serde_json::to_string(&room.ban_list).map_err(|e| P2pError::Codec(e.to_string()))?;
        conn.execute(
            "INSERT INTO rooms
                (room_id, room_type, ttl_days, slow_mode_sec, max_msg_chars, current_epoch,
                 encrypted_room_key, admin_ids, ban_list)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(room_id) DO UPDATE SET
                room_type = excluded.room_type,
                ttl_days = excluded.ttl_days,
                slow_mode_sec = excluded.slow_mode_sec,
                max_msg_chars = excluded.max_msg_chars,
                current_epoch = excluded.current_epoch,
                encrypted_room_key = excluded.encrypted_room_key,
                admin_ids = excluded.admin_ids,
                ban_list = excluded.ban_list",
            params![
                room.room_id,
                room.room_type.as_str(),
                room.ttl_days,
                room.slow_mode_sec,
                room.max_msg_chars,
                room.current_epoch as i64,
                room.encrypted_room_key,
                admins,
                bans,
            ],
        )?;
        Ok(())
    }

    fn create_or_update_room_encrypted(
        &self,
        room: &RoomRecord,
        plain_room_key: &[u8; 32],
        master: &MasterStorageKey,
    ) -> P2pResult<()> {
        let mut secured = room.clone();
        secured.encrypted_room_key = RoomKeyCipher::encrypt_room_key(
            master,
            &room.room_id,
            room.current_epoch,
            plain_room_key,
        )?;
        self.upsert_room(&secured)
    }

    fn decrypt_room_key(&self, room_id: &str, master: &MasterStorageKey) -> P2pResult<[u8; 32]> {
        let conn = self.lock_conn()?;
        let row: Option<(i64, Vec<u8>)> = conn
            .query_row(
                "SELECT current_epoch, encrypted_room_key FROM rooms WHERE room_id = ?1",
                params![room_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((epoch, blob)) = row else {
            return Err(P2pError::NotFound(format!("room {room_id}")));
        };
        RoomKeyCipher::decrypt_room_key(master, room_id, epoch.max(0) as u64, &blob)
    }

    fn upsert_attachment(&self, att: &AttachmentRecord) -> P2pResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO attachments
                (hash, size, local_path, chunk_bitmap, is_pinned, downloaded_at, last_accessed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(hash) DO UPDATE SET
                size = excluded.size,
                local_path = excluded.local_path,
                chunk_bitmap = excluded.chunk_bitmap,
                is_pinned = excluded.is_pinned,
                last_accessed = MAX(attachments.last_accessed, excluded.last_accessed)",
            params![
                att.hash,
                att.size as i64,
                att.local_path,
                att.chunk_bitmap,
                i32::from(att.is_pinned),
                att.downloaded_at,
                att.last_accessed,
            ],
        )?;
        Ok(())
    }
}
