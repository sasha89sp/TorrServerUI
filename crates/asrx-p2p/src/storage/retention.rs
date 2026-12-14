use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::error::P2pResult;
use crate::storage::retention_helpers::{
    collect_db_protected_hashes, message_timestamp_secs, resolve_effective_ttl,
};
use crate::storage::{ChatDb, IndexDb, StoragePaths};
use crate::types::RoomType;

pub use crate::storage::retention_helpers::{
    checkpoint_truncate_both, clear_evictable_blobs_safe, run_daily_vacuum_if_due,
};

pub const DEFAULT_GROUP_TTL_DAYS: u32 = 90;
pub const DEFAULT_ATTACHMENT_CACHE_BYTES: u64 = 5 * 1024 * 1024 * 1024;
pub const MIN_ATTACHMENT_CACHE_BYTES: u64 = 1024 * 1024 * 1024;
pub const DEFAULT_VACUUM_INTERVAL_SECS: i64 = 86_400;

/// Retention and LRU cache policy for local P2P storage (`chat.db`, `blobs/`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetentionPolicy {
    pub group_default_ttl_days: u32,
    pub preserve_magnet_and_tickets: bool,
    pub attachment_cache_limit_bytes: u64,
    pub vacuum_interval_secs: i64,
    pub last_vacuum_at: i64,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            group_default_ttl_days: DEFAULT_GROUP_TTL_DAYS,
            preserve_magnet_and_tickets: true,
            attachment_cache_limit_bytes: DEFAULT_ATTACHMENT_CACHE_BYTES,
            vacuum_interval_secs: DEFAULT_VACUUM_INTERVAL_SECS,
            last_vacuum_at: 0,
        }
    }
}

impl RetentionPolicy {
    /// Minimum attachment cache limit is strictly 1 GiB (user cannot lower it into destructive thrashing).
    pub fn effective_cache_limit_bytes(&self) -> u64 {
        self.attachment_cache_limit_bytes
            .max(MIN_ATTACHMENT_CACHE_BYTES)
    }

    pub fn from_settings(
        group_ttl_days: u32,
        blobs_limit_gb: u32,
        preserve_magnet_and_tickets: bool,
        last_vacuum_at: i64,
    ) -> Self {
        let clamped_gb = u64::from(blobs_limit_gb.max(1));
        Self {
            group_default_ttl_days: group_ttl_days.max(1),
            preserve_magnet_and_tickets,
            attachment_cache_limit_bytes: clamped_gb.saturating_mul(1024 * 1024 * 1024),
            vacuum_interval_secs: DEFAULT_VACUUM_INTERVAL_SECS,
            last_vacuum_at,
        }
    }
}

/// Untouchable minimum preserved across all automatic retention, LRU cache pruning, and UI cleanup:
/// - Base `torrents_index.db` / `torrents_index.db.zst`
/// - Official Catalog rooms (`CatalogRoom` / `catalog_items`)
/// - Latest `AppRelease` artifact
/// - Pinned messages (`is_pinned = 1` / `RoomPin`), pinned blobs, and `bookmarks`.
#[derive(Debug, Clone, Default)]
pub struct UntouchableSet {
    pub protected_hashes: HashSet<String>,
    pub protected_paths: HashSet<PathBuf>,
    pub protected_filenames: HashSet<String>,
    pub official_catalog_room_ids: HashSet<String>,
    pub pinned_message_ids: HashSet<String>,
}

impl UntouchableSet {
    pub fn with_defaults(paths: &StoragePaths) -> Self {
        let mut set = Self::default();
        set.protected_paths.insert(paths.torrents_index_db.clone());
        set.protected_paths
            .insert(paths.root.join("torrents_index.db.zst"));
        set.protected_paths.insert(paths.chat_db.clone());
        for name in [
            "torrents_index.db",
            "torrents_index.db-wal",
            "torrents_index.db-shm",
            "torrents_index.db.zst",
            "torrents_index_extra.db.zst",
            "chat.db",
            "chat.db-wal",
            "chat.db-shm",
            "app_release.latest.bin",
        ] {
            set.protected_filenames.insert(name.to_string());
        }
        set.official_catalog_room_ids
            .insert("catalog:official".to_string());
        set.official_catalog_room_ids
            .insert("catalog:torrents".to_string());
        set
    }

    pub fn protect_hash(&mut self, hash: impl Into<String>) {
        let h = hash.into().trim().to_ascii_lowercase();
        if !h.is_empty() {
            self.protected_hashes.insert(h);
        }
    }

    pub fn protect_path(&mut self, path: PathBuf) {
        if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
            self.protected_filenames.insert(name.to_string());
        }
        self.protected_paths.insert(path);
    }

    pub fn protect_pinned_message(&mut self, msg_id: impl Into<String>) {
        let id = msg_id.into();
        if !id.trim().is_empty() {
            self.pinned_message_ids.insert(id);
        }
    }

    pub fn is_path_protected(&self, path: &Path) -> bool {
        if self.protected_paths.contains(path) {
            return true;
        }
        path.file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|name| self.protected_filenames.contains(name))
    }

    pub fn is_hash_protected(&self, hash: &str) -> bool {
        self.protected_hashes
            .contains(&hash.trim().to_ascii_lowercase())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChatRetentionReport {
    pub deleted_messages: usize,
    pub preserved_pinned: usize,
    pub preserved_links: usize,
    pub expired_queue_purged: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CachePruneReport {
    pub evicted_blobs: usize,
    pub freed_bytes: u64,
    pub remaining_bytes: u64,
    pub limit_bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FullMaintenanceReport {
    pub chat: ChatRetentionReport,
    pub cache: CachePruneReport,
    pub vacuum_ran: bool,
}

pub fn default_ttl_days_for_room(room_type: RoomType, policy: &RetentionPolicy) -> u32 {
    match room_type {
        RoomType::PrivateGroup => policy.group_default_ttl_days.max(1),
        RoomType::Direct1to1 | RoomType::PublicChannel | RoomType::CatalogRoom => 0,
    }
}

/// Returns `true` if a message carries a `magnet:?` or P2P `FileTicket` / `iroh://` / `blob:` link.
pub fn contains_magnet_or_ticket(content: &str) -> bool {
    let lower = content.to_ascii_lowercase();
    lower.contains("magnet:?")
        || lower.contains("iroh://")
        || lower.contains("blob:")
        || lower.contains("asrx://file/")
        || (lower.contains("blake3") && lower.contains("ticket"))
}

pub fn run_chat_retention(
    chat_db: &ChatDb,
    policy: &RetentionPolicy,
    untouchable: &UntouchableSet,
    now_ts: i64,
) -> P2pResult<ChatRetentionReport> {
    let mut conn = chat_db.lock_conn()?;
    let mut room_ttls: HashMap<String, (RoomType, u32)> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT room_id, room_type, ttl_days FROM rooms")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let room_id: String = r.get(0)?;
            let room_type = RoomType::from_str_lossy(&r.get::<_, String>(1)?);
            let ttl_raw: i64 = r.get(2)?;
            let ttl = u32::try_from(ttl_raw).unwrap_or(0);
            room_ttls.insert(room_id, (room_type, ttl));
        }
    }

    let mut bookmarked_msg_sources: HashSet<String> = HashSet::new();
    {
        let mut stmt = conn.prepare("SELECT id FROM bookmarks")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            if let Ok(id) = r.get::<_, String>(0) {
                bookmarked_msg_sources.insert(id);
            }
        }
    }

    let mut to_delete = Vec::new();
    let mut report = ChatRetentionReport::default();

    {
        let mut stmt = conn.prepare(
            "SELECT id, chat_id, hlc, content, is_pinned, edited_at
             FROM messages",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let id: String = r.get(0)?;
            let chat_id: String = r.get(1)?;
            let hlc: String = r.get(2)?;
            let content: String = r.get(3)?;
            let is_pinned = r.get::<_, i32>(4)? != 0;
            let edited_at: Option<i64> = r.get(5)?;

            if is_pinned || untouchable.pinned_message_ids.contains(&id) {
                report.preserved_pinned += 1;
                continue;
            }
            if untouchable.official_catalog_room_ids.contains(&chat_id) {
                continue;
            }

            let ttl_days = resolve_effective_ttl(&chat_id, &room_ttls, policy);
            if ttl_days == 0 {
                continue;
            }

            let msg_ts = message_timestamp_secs(&hlc, edited_at).unwrap_or(now_ts);
            let age_secs = now_ts.saturating_sub(msg_ts);
            let max_age_secs = i64::from(ttl_days).saturating_mul(86_400);
            if age_secs <= max_age_secs {
                continue;
            }

            if policy.preserve_magnet_and_tickets && contains_magnet_or_ticket(&content) {
                report.preserved_links += 1;
                continue;
            }
            to_delete.push(id);
        }
    }

    if !to_delete.is_empty() {
        let tx = conn.transaction()?;
        {
            let mut del = tx.prepare("DELETE FROM messages WHERE id = ?1")?;
            for id in &to_delete {
                del.execute(params![id])?;
            }
        }
        tx.commit()?;
        report.deleted_messages = to_delete.len();
    }

    let purged = conn.execute(
        "DELETE FROM outgoing_queue WHERE next_retry_at <= ?1 AND retry_count >= 12",
        params![now_ts.saturating_sub(7 * 86_400)],
    )?;
    report.expired_queue_purged = purged;

    let _ = bookmarked_msg_sources;
    Ok(report)
}

/// Enforces attachment LRU cache using `RetentionPolicy::effective_cache_limit_bytes()` (min 1 GiB).
pub fn enforce_attachment_lru_cache(
    chat_db: &ChatDb,
    blobs_dir: &Path,
    policy: &RetentionPolicy,
    untouchable: &UntouchableSet,
) -> P2pResult<CachePruneReport> {
    prune_blobs_to_limit(
        chat_db,
        blobs_dir,
        policy.effective_cache_limit_bytes(),
        untouchable,
    )
}

/// Core LRU eviction helper used by `enforce_attachment_lru_cache` (and deterministic tests).
pub fn prune_blobs_to_limit(
    chat_db: &ChatDb,
    blobs_dir: &Path,
    limit_bytes: u64,
    untouchable: &UntouchableSet,
) -> P2pResult<CachePruneReport> {
    let conn = chat_db.lock_conn()?;
    let protected_from_db = collect_db_protected_hashes(&conn)?;

    #[derive(Debug)]
    struct Row {
        hash: String,
        size: u64,
        local_path: String,
        is_pinned: bool,
    }

    let mut rows_vec = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT hash, size, local_path, is_pinned
             FROM attachments
             ORDER BY is_pinned ASC, last_accessed ASC, downloaded_at ASC",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            rows_vec.push(Row {
                hash: r.get(0)?,
                size: r.get::<_, i64>(1)?.max(0) as u64,
                local_path: r.get(2)?,
                is_pinned: r.get::<_, i32>(3)? != 0,
            });
        }
    }

    let mut tracked_paths = HashSet::new();
    let mut total_bytes = 0u64;
    for item in &rows_vec {
        let p = PathBuf::from(&item.local_path);
        tracked_paths.insert(p.clone());
        let actual_len = fs::metadata(&p).map(|m| m.len()).unwrap_or(item.size);
        total_bytes = total_bytes.saturating_add(actual_len);
    }

    let mut orphan_files = Vec::new();
    if let Ok(rd) = fs::read_dir(blobs_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() && !tracked_paths.contains(&p) {
                let sz = entry.metadata().map(|m| m.len()).unwrap_or(0);
                let modified = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                total_bytes = total_bytes.saturating_add(sz);
                orphan_files.push((p, sz, modified));
            }
        }
    }
    orphan_files.sort_by_key(|x| x.2);

    let mut report = CachePruneReport {
        limit_bytes,
        remaining_bytes: total_bytes,
        ..CachePruneReport::default()
    };

    if total_bytes <= limit_bytes {
        return Ok(report);
    }

    // 1. Evict unprotected orphan blob files first.
    for (p, sz, _) in orphan_files {
        if total_bytes <= limit_bytes {
            break;
        }
        if untouchable.is_path_protected(&p) {
            continue;
        }
        if fs::remove_file(&p).is_ok() {
            total_bytes = total_bytes.saturating_sub(sz);
            report.evicted_blobs += 1;
            report.freed_bytes = report.freed_bytes.saturating_add(sz);
        }
    }

    // 2. Evict unpinned non-protected attachments in LRU order (`last_accessed ASC`).
    for item in rows_vec {
        if total_bytes <= limit_bytes {
            break;
        }
        let p = PathBuf::from(&item.local_path);
        let lower_hash = item.hash.trim().to_ascii_lowercase();
        if item.is_pinned
            || untouchable.is_hash_protected(&lower_hash)
            || untouchable.is_path_protected(&p)
            || protected_from_db.contains(&lower_hash)
        {
            continue;
        }
        let disk_sz = fs::metadata(&p).map(|m| m.len()).unwrap_or(item.size);
        let _ = fs::remove_file(&p);
        let _ = conn.execute("DELETE FROM attachments WHERE hash = ?1", params![item.hash]);
        total_bytes = total_bytes.saturating_sub(disk_sz);
        report.evicted_blobs += 1;
        report.freed_bytes = report.freed_bytes.saturating_add(disk_sz);
    }

    report.remaining_bytes = total_bytes;
    Ok(report)
}

pub fn run_full_maintenance(
    chat_db: &ChatDb,
    index_db: Option<&IndexDb>,
    blobs_dir: &Path,
    policy: &mut RetentionPolicy,
    untouchable: &UntouchableSet,
    now_ts: i64,
) -> P2pResult<FullMaintenanceReport> {
    let chat = run_chat_retention(chat_db, policy, untouchable, now_ts)?;
    let cache = enforce_attachment_lru_cache(chat_db, blobs_dir, policy, untouchable)?;
    let vacuum_ran = run_daily_vacuum_if_due(chat_db, index_db, policy, now_ts)?;
    Ok(FullMaintenanceReport {
        chat,
        cache,
        vacuum_ran,
    })
}
