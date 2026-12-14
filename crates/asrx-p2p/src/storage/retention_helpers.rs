use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use rusqlite::OptionalExtension;

use crate::error::P2pResult;
use crate::hlc::HlcTimestamp;
use crate::storage::retention::{prune_blobs_to_limit, RetentionPolicy, UntouchableSet};
use crate::storage::{ChatDb, IndexDb};
use crate::types::RoomType;

/// Clears all user-clearable non-pinned cached P2P blobs while preserving the untouchable minimum.
pub fn clear_evictable_blobs_safe(
    chat_db: Option<&ChatDb>,
    blobs_dir: &Path,
    untouchable: &UntouchableSet,
) -> P2pResult<u64> {
    if let Some(db) = chat_db {
        let rep = prune_blobs_to_limit(db, blobs_dir, 0, untouchable)?;
        return Ok(rep.freed_bytes);
    }
    let Ok(rd) = fs::read_dir(blobs_dir) else {
        return Ok(0);
    };
    let mut freed = 0u64;
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() || untouchable.is_path_protected(&p) {
            continue;
        }
        let sz = entry.metadata().map(|m| m.len()).unwrap_or(0);
        if fs::remove_file(&p).is_ok() {
            freed = freed.saturating_add(sz);
        }
    }
    Ok(freed)
}

/// Runs `PRAGMA wal_checkpoint(TRUNCATE); VACUUM;` once per 24h (`vacuum_interval_secs`).
pub fn run_daily_vacuum_if_due(
    chat_db: &ChatDb,
    index_db: Option<&IndexDb>,
    policy: &mut RetentionPolicy,
    now_ts: i64,
) -> P2pResult<bool> {
    let interval = policy.vacuum_interval_secs.max(3_600);
    if policy.last_vacuum_at > 0 && now_ts.saturating_sub(policy.last_vacuum_at) < interval {
        return Ok(false);
    }
    {
        let conn = chat_db.lock_conn()?;
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")?;
    }
    if let Some(idx) = index_db {
        let conn = idx.lock_conn()?;
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")?;
    }
    policy.last_vacuum_at = now_ts;
    Ok(true)
}

pub fn checkpoint_truncate_both(chat_db: Option<&ChatDb>, index_db: Option<&IndexDb>) -> P2pResult<()> {
    if let Some(c) = chat_db {
        c.checkpoint_truncate()?;
    }
    if let Some(i) = index_db {
        let conn = i.lock_conn()?;
        conn.query_row("PRAGMA wal_checkpoint(TRUNCATE);", [], |_| Ok(()))
            .optional()?;
    }
    Ok(())
}

pub(crate) fn collect_db_protected_hashes(conn: &rusqlite::Connection) -> P2pResult<HashSet<String>> {
    let mut set = HashSet::new();
    {
        let mut stmt = conn.prepare("SELECT content_blake3, file_ticket FROM catalog_items")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            if let Ok(h) = r.get::<_, String>(0) {
                if !h.trim().is_empty() {
                    set.insert(h.trim().to_ascii_lowercase());
                }
            }
            if let Ok(Some(t)) = r.get::<_, Option<String>>(1) {
                extract_hex64_tokens(&t, &mut set);
            }
        }
    }
    {
        let mut stmt = conn.prepare("SELECT file_ticket FROM bookmarks WHERE file_ticket IS NOT NULL")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            if let Ok(t) = r.get::<_, String>(0) {
                extract_hex64_tokens(&t, &mut set);
            }
        }
    }
    Ok(set)
}

fn extract_hex64_tokens(raw: &str, out: &mut HashSet<String>) {
    for tok in raw.split(|c: char| !c.is_ascii_hexdigit()) {
        if tok.len() == 64 {
            out.insert(tok.to_ascii_lowercase());
        }
    }
}

pub(crate) fn resolve_effective_ttl(
    chat_id: &str,
    room_ttls: &HashMap<String, (RoomType, u32)>,
    policy: &RetentionPolicy,
) -> u32 {
    if let Some((room_type, configured)) = room_ttls.get(chat_id) {
        return match room_type {
            RoomType::CatalogRoom => 0,
            RoomType::Direct1to1 | RoomType::PublicChannel => *configured,
            RoomType::PrivateGroup => {
                if *configured == 0 {
                    policy.group_default_ttl_days.max(1)
                } else {
                    *configured
                }
            }
        };
    }
    if chat_id.starts_with("catalog:") || chat_id.starts_with("dm:") || chat_id.starts_with("geo:") {
        0
    } else {
        policy.group_default_ttl_days.max(1)
    }
}

pub(crate) fn message_timestamp_secs(hlc: &str, edited_at: Option<i64>) -> Option<i64> {
    if let Ok(parsed) = HlcTimestamp::parse(hlc) {
        return Some((parsed.wall_ms / 1000) as i64);
    }
    edited_at
}
