pub mod builder;
pub mod db;
pub mod db_prefs;
pub mod export;
pub mod history;
pub(crate) mod history_rows;
pub mod index;
pub mod index_quarantine;
pub(crate) mod index_sync;
pub mod queue;
pub mod retention;
pub mod retention_helpers;

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use torrserver_core::{StorageCategoryStats, StorageStatsProvider};

use crate::crypto::MasterStorageKey;
use crate::error::P2pResult;
use crate::types::{
    AttachmentRecord, BookmarkRecord, CatalogItem, ChatMessage, FreshTorrentMeta, IndexDbStats,
    IndexedTorrent, PeerRecord, RoomRecord, TorrentCategory, TrustLevel,
};

pub use builder::{build_index_zst_from_csv, build_index_zst_from_jacred_filedb, build_index_zst_from_xml, IndexBuildReport};
pub use db::ChatDb;
pub use db_prefs::{PeerPrefRecord, RoomPrefRecord};
pub use index::IndexDb;
pub use retention::{
    checkpoint_truncate_both, clear_evictable_blobs_safe, contains_magnet_or_ticket,
    default_ttl_days_for_room, enforce_attachment_lru_cache, prune_blobs_to_limit,
    run_chat_retention, run_daily_vacuum_if_due, run_full_maintenance, CachePruneReport,
    ChatRetentionReport, FullMaintenanceReport, RetentionPolicy, UntouchableSet,
    DEFAULT_ATTACHMENT_CACHE_BYTES, DEFAULT_GROUP_TTL_DAYS, DEFAULT_VACUUM_INTERVAL_SECS,
    MIN_ATTACHMENT_CACHE_BYTES,
};

/// Portable directory layout rooted at `UserData/p2p/` (zero OS registry / DPAPI usage).
#[derive(Debug, Clone)]
pub struct StoragePaths {
    pub root: PathBuf,
    pub chat_db: PathBuf,
    pub torrents_index_db: PathBuf,
    pub blobs_dir: PathBuf,
    pub exports_dir: PathBuf,
    pub device_identity: PathBuf,
    pub account_bundle: PathBuf,
    pub bootstrap_cache: PathBuf,
}

impl StoragePaths {
    pub fn from_root(root: PathBuf) -> Self {
        Self {
            chat_db: root.join("chat.db"),
            torrents_index_db: root.join("torrents_index.db"),
            blobs_dir: root.join("blobs"),
            exports_dir: root.join("exports"),
            device_identity: root.join("device_identity.enc"),
            account_bundle: root.join("account_bundle.enc"),
            bootstrap_cache: root.join("bootstrap_cache.json"),
            root,
        }
    }

    pub fn ensure_dirs(&self) -> P2pResult<()> {
        fs::create_dir_all(&self.root)?;
        fs::create_dir_all(&self.blobs_dir)?;
        fs::create_dir_all(&self.exports_dir)?;
        Ok(())
    }
}

/// Quarantine policy controlling when P2P `FreshTorrentMeta` moves from `pending_torrents`
/// into the verified `torrents` index.
#[derive(Debug, Clone)]
pub struct QuarantinePolicy {
    pub min_distinct_peers: u32,
    pub min_weighted_trust: f64,
    pub max_pending_age_days: u32,
}

impl Default for QuarantinePolicy {
    fn default() -> Self {
        Self {
            min_distinct_peers: 3,
            min_weighted_trust: 3.0,
            max_pending_age_days: 14,
        }
    }
}

/// Search parameters for the isolated FTS5 offline index (`torrents_index.db`).
#[derive(Debug, Clone, Default)]
pub struct IndexSearchQuery {
    pub text: String,
    pub category: Option<TorrentCategory>,
    pub tracker: Option<String>,
    pub include_unverified: bool,
    pub limit: usize,
    pub offset: usize,
}

/// Incremental delta batch (2-5 MB compressed) applied atomically to `torrents_index.db`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexDeltaBatch {
    pub delta_id: String,
    pub base_epoch: u64,
    pub target_epoch: u64,
    pub upserts: Vec<FreshTorrentMeta>,
    pub tombstones: Vec<String>,
}

/// Store-and-forward queue item for 1-to-1 offline direct messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutgoingQueueEntry {
    pub id: String,
    pub peer_id: String,
    pub payload: Vec<u8>,
    pub created_at: i64,
    pub retry_count: u32,
    pub next_retry_at: i64,
}

/// Compact encrypted backup payload containing only critical user state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportantAutoBackup {
    pub created_at: i64,
    pub rooms: Vec<RoomRecord>,
    pub peers: Vec<PeerRecord>,
    pub pinned_messages: Vec<ChatMessage>,
    pub bookmarks: Vec<BookmarkRecord>,
}

/// Public CRUD + FTS5 storage contract for `chat.db`.
pub trait HistoryStore: Send + Sync {
    fn upsert_message(&self, msg: &ChatMessage) -> P2pResult<bool>;
    fn edit_message(&self, msg_id: &str, new_content: &str, edited_at: i64) -> P2pResult<()>;
    fn delete_message_tombstone(&self, msg_id: &str, edited_at: i64) -> P2pResult<()>;
    fn list_messages(
        &self,
        chat_id: &str,
        limit: usize,
        before_hlc: Option<&str>,
    ) -> P2pResult<Vec<ChatMessage>>;
    fn search_messages_fts(
        &self,
        chat_id: Option<&str>,
        query: &str,
        limit: usize,
    ) -> P2pResult<Vec<ChatMessage>>;

    fn upsert_catalog_item(&self, item: &CatalogItem) -> P2pResult<()>;
    fn search_catalog_fts(
        &self,
        room_id: Option<&str>,
        category: Option<TorrentCategory>,
        query: &str,
        limit: usize,
    ) -> P2pResult<Vec<CatalogItem>>;

    fn list_bookmarks(&self, query: Option<&str>, limit: usize) -> P2pResult<Vec<BookmarkRecord>>;
    fn upsert_peer(&self, peer: &PeerRecord) -> P2pResult<()>;
    fn get_peer(&self, endpoint_id: &str) -> P2pResult<Option<PeerRecord>>;

    fn upsert_room(&self, room: &RoomRecord) -> P2pResult<()>;
    fn create_or_update_room_encrypted(
        &self,
        room: &RoomRecord,
        plain_room_key: &[u8; 32],
        master: &MasterStorageKey,
    ) -> P2pResult<()>;
    fn decrypt_room_key(&self, room_id: &str, master: &MasterStorageKey) -> P2pResult<[u8; 32]>;
    fn upsert_attachment(&self, att: &AttachmentRecord) -> P2pResult<()>;
}

/// Store-and-forward outgoing message queue contract.
pub trait OutgoingQueueStore: Send + Sync {
    fn enqueue(&self, id: &str, peer_id: &str, payload: &[u8], now_ts: i64) -> P2pResult<()>;
    fn fetch_due(&self, now_ts: i64, limit: usize) -> P2pResult<Vec<OutgoingQueueEntry>>;
    fn mark_sent(&self, id: &str) -> P2pResult<()>;
    fn mark_delivered(&self, id: &str) -> P2pResult<()>;
    fn schedule_retry(&self, id: &str, now_ts: i64) -> P2pResult<Option<i64>>;
    fn purge_expired(&self, now_ts: i64) -> P2pResult<usize>;
}

/// Isolated FTS5 offline torrent index + quarantine contract (`torrents_index.db`).
pub trait TorrentIndexStorage: Send + Sync {
    fn search_fts(&self, query: &IndexSearchQuery) -> P2pResult<Vec<IndexedTorrent>>;
    fn submit_fresh_meta(
        &self,
        meta: &FreshTorrentMeta,
        peer_id: &str,
        peer_trust: TrustLevel,
        policy: &QuarantinePolicy,
        now_ts: i64,
    ) -> P2pResult<bool>;
    fn import_zst_snapshot(
        &self,
        zst_path: &Path,
        expected_blake3: Option<&str>,
    ) -> P2pResult<u64>;
    fn apply_zst_delta(
        &self,
        zst_delta_path: &Path,
        expected_blake3: Option<&str>,
    ) -> P2pResult<usize>;
    fn stats(&self) -> P2pResult<IndexDbStats>;
}

/// JSONL history export & compact encrypted auto-backup contract.
pub trait ExportService: Send + Sync {
    fn export_history_jsonl(
        &self,
        chat_id: Option<&str>,
        out_path: &Path,
        prune_after: bool,
    ) -> P2pResult<usize>;
    fn export_important_encrypted(
        &self,
        out_path: &Path,
        master: &MasterStorageKey,
    ) -> P2pResult<()>;
    fn import_important_encrypted(
        &self,
        in_path: &Path,
        master: &MasterStorageKey,
    ) -> P2pResult<ImportantAutoBackup>;
}

/// Shared safe FTS5 MATCH expression builder (escapes quotes and turns tokens into prefix AND query).
pub fn build_fts5_match_query(raw: &str) -> Option<String> {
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

/// Storage provider for `chat.db` plugged into AsrX's unified `StorageStatsRegistry`.
pub struct ChatDbStorageProvider {
    pub chat_db_path: PathBuf,
}

impl StorageStatsProvider for ChatDbStorageProvider {
    fn id(&self) -> &'static str {
        "p2p_chat_db"
    }

    fn collect(&self) -> StorageCategoryStats {
        let bytes = sqlite_family_size(&self.chat_db_path);
        StorageCategoryStats {
            id: self.id().to_string(),
            title: "P2P-чаты и закладки (chat.db)".to_string(),
            description: if bytes > 0 {
                "Локальная история чатов, комнат и закладок".to_string()
            } else {
                "Ещё не используется".to_string()
            },
            bytes,
            item_count: u64::from(bytes > 0),
            can_clear: false,
            clear_label: String::new(),
            tone: 0,
        }
    }
}

/// Storage provider for `torrents_index.db` plugged into AsrX's unified `StorageStatsRegistry`.
pub struct TorrentIndexStorageProvider {
    pub index_db_path: PathBuf,
    pub record_count: u64,
}

impl StorageStatsProvider for TorrentIndexStorageProvider {
    fn id(&self) -> &'static str {
        "p2p_torrent_index"
    }

    fn collect(&self) -> StorageCategoryStats {
        let bytes = sqlite_family_size(&self.index_db_path);
        StorageCategoryStats {
            id: self.id().to_string(),
            title: "Офлайн-индекс торрентов (torrents_index.db)".to_string(),
            description: if self.record_count > 0 {
                format!("Записей в офлайн-поиске: {}", self.record_count)
            } else {
                "Локальный офлайн-индекс (RuTor + музыка)".to_string()
            },
            bytes,
            item_count: self.record_count,
            can_clear: false,
            clear_label: String::new(),
            tone: 1,
        }
    }
}

/// Storage provider for `UserData/p2p/blobs/` plugged into AsrX's unified `StorageStatsRegistry`.
pub struct P2pBlobsStorageProvider {
    pub blobs_dir: PathBuf,
}

impl StorageStatsProvider for P2pBlobsStorageProvider {
    fn id(&self) -> &'static str {
        "p2p_blobs"
    }

    fn collect(&self) -> StorageCategoryStats {
        let (bytes, count) = dir_size_and_count(&self.blobs_dir);
        StorageCategoryStats {
            id: self.id().to_string(),
            title: "Кэш вложений P2P (blobs)".to_string(),
            description: format!("Файлов в кэше: {count} (закреплённое и каталог защищены)"),
            bytes,
            item_count: count,
            can_clear: bytes > 0,
            clear_label: if bytes > 0 {
                "Очистить кэш P2P".to_string()
            } else {
                String::new()
            },
            tone: 0,
        }
    }
}

fn sqlite_family_size(db_path: &Path) -> u64 {
    let mut total = fs::metadata(db_path).map(|m| m.len()).unwrap_or(0);
    for suffix in ["-wal", "-shm"] {
        let mut s = db_path.as_os_str().to_os_string();
        s.push(suffix);
        let p = PathBuf::from(s);
        total = total.saturating_add(fs::metadata(p).map(|m| m.len()).unwrap_or(0));
    }
    total
}

fn dir_size_and_count(dir: &Path) -> (u64, u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    let mut bytes = 0u64;
    let mut count = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let (b, c) = dir_size_and_count(&path);
            bytes = bytes.saturating_add(b);
            count = count.saturating_add(c);
        } else if let Ok(meta) = entry.metadata() {
            bytes = bytes.saturating_add(meta.len());
            count = count.saturating_add(1);
        }
    }
    (bytes, count)
}
