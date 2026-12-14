use rusqlite::{params, Row};

use crate::error::P2pResult;
use crate::storage::ChatDb;
use crate::types::{
    BookmarkRecord, CatalogItem, ChatMessage, MessageStatus, PeerRecord, RoomRecord, RoomType,
    TorrentCategory, TrustLevel,
};

impl ChatDb {
    /// Batch-inserts messages inside a single SQLite transaction (used by sync & benchmarks).
    pub fn insert_messages_batch(&self, messages: &[ChatMessage]) -> P2pResult<usize> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let mut inserted = 0usize;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR IGNORE INTO messages
                    (id, chat_id, sender_id, hlc, content, status, is_read, is_pinned, edited_at, is_deleted)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;
            for msg in messages {
                let c = stmt.execute(params![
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
                ])?;
                inserted += c;
            }
        }
        tx.commit()?;
        Ok(inserted)
    }

    pub(crate) fn list_all_rooms(&self) -> P2pResult<Vec<RoomRecord>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT room_id, room_type, ttl_days, slow_mode_sec, max_msg_chars, current_epoch,
                    encrypted_room_key, admin_ids, ban_list
             FROM rooms",
        )?;
        let rows = stmt.query_map([], |r| {
            let admins_raw: String = r.get(7)?;
            let bans_raw: String = r.get(8)?;
            Ok(RoomRecord {
                room_id: r.get(0)?,
                room_type: RoomType::from_str_lossy(&r.get::<_, String>(1)?),
                ttl_days: r.get::<_, u32>(2)?,
                slow_mode_sec: r.get::<_, u32>(3)?,
                max_msg_chars: r.get::<_, u32>(4)?,
                current_epoch: r.get::<_, i64>(5)?.max(0) as u64,
                encrypted_room_key: r.get(6)?,
                admin_ids: serde_json::from_str(&admins_raw).unwrap_or_default(),
                ban_list: serde_json::from_str(&bans_raw).unwrap_or_default(),
            })
        })?;
        collect_rows(rows)
    }

    pub(crate) fn list_all_peers(&self) -> P2pResult<Vec<PeerRecord>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT endpoint_id, display_name, first_seen, last_seen, trust_level, seeding_score
             FROM peers",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(PeerRecord {
                endpoint_id: r.get(0)?,
                display_name: r.get(1)?,
                first_seen: r.get(2)?,
                last_seen: r.get(3)?,
                trust_level: TrustLevel::from_i32(r.get(4)?),
                seeding_score: r.get(5)?,
            })
        })?;
        collect_rows(rows)
    }

    pub(crate) fn list_pinned_messages(&self) -> P2pResult<Vec<ChatMessage>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, chat_id, sender_id, hlc, content, status, is_read, is_pinned, edited_at, is_deleted
             FROM messages
             WHERE is_pinned = 1 AND is_deleted = 0
             ORDER BY hlc ASC",
        )?;
        let rows = stmt.query_map([], map_message_row)?;
        collect_rows(rows)
    }
}

pub(crate) fn map_message_row(r: &Row<'_>) -> rusqlite::Result<ChatMessage> {
    let status_str: String = r.get(5)?;
    Ok(ChatMessage {
        id: r.get(0)?,
        chat_id: r.get(1)?,
        sender_id: r.get(2)?,
        hlc: r.get(3)?,
        content: r.get(4)?,
        status: MessageStatus::from_str_lossy(&status_str),
        is_read: r.get::<_, i32>(6)? != 0,
        is_pinned: r.get::<_, i32>(7)? != 0,
        edited_at: r.get(8)?,
        is_deleted: r.get::<_, i32>(9)? != 0,
    })
}

pub(crate) fn map_catalog_row(r: &Row<'_>) -> rusqlite::Result<CatalogItem> {
    let cat_raw: String = r.get(2)?;
    let tags_raw: String = r.get(5)?;
    let tags = tags_raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    Ok(CatalogItem {
        id: r.get(0)?,
        room_id: r.get(1)?,
        category: TorrentCategory::from_str_lossy(&cat_raw),
        title: r.get(3)?,
        version_or_year: r.get(4)?,
        tags,
        description: r.get(6)?,
        thumb: r.get(7)?,
        magnet_uri: r.get(8)?,
        file_ticket: r.get(9)?,
        content_blake3: r.get(10)?,
        approve_score: r.get(11)?,
        spam_score: r.get(12)?,
        malware_score: r.get(13)?,
        is_hidden: r.get::<_, i32>(14)? != 0,
    })
}

pub(crate) fn map_bookmark_row(r: &Row<'_>) -> rusqlite::Result<BookmarkRecord> {
    Ok(BookmarkRecord {
        id: r.get(0)?,
        source_chat_id: r.get(1)?,
        title: r.get(2)?,
        magnet_uri: r.get(3)?,
        file_ticket: r.get(4)?,
        url: r.get(5)?,
        created_at: r.get(6)?,
    })
}

pub(crate) fn collect_rows<T>(
    iter: rusqlite::MappedRows<'_, impl FnMut(&Row<'_>) -> rusqlite::Result<T>>,
) -> P2pResult<Vec<T>> {
    let mut items = Vec::new();
    for item in iter {
        items.push(item?);
    }
    Ok(items)
}
