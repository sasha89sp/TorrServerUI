use std::path::PathBuf;
#[cfg(feature = "p2p-community")]
use std::sync::{Arc, Mutex};

use torrserver_core::{SearchResult, StorageCategoryStats};

#[cfg(feature = "p2p-community")]
use asrx_p2p::{
    ChatDbStorageProvider, FallbackSearchBridge, IndexDb, IndexedTorrent,
    P2pBlobsStorageProvider, StoragePaths, TorrentIndexStorageProvider,
};
#[cfg(feature = "p2p-community")]
use torrserver_core::{
    build_magnet_with_trackers, parse_quality_tags, SearchProvider, StorageStatsProvider,
};

/// Lightweight host context bridging `asrx-p2p` into `AppController`.
/// Respects Eco-mode: opens `torrents_index.db` lazily only when present or queried,
/// and starts zero network tasks until the user enables P2P community networking.
pub struct P2pContext {
    #[cfg(feature = "p2p-community")]
    paths: StoragePaths,
    #[cfg(feature = "p2p-community")]
    index_db: Mutex<Option<Arc<IndexDb>>>,
    #[cfg(not(feature = "p2p-community"))]
    _p2p_root: PathBuf,
}

impl P2pContext {
    pub fn new(p2p_root: PathBuf) -> Self {
        #[cfg(feature = "p2p-community")]
        {
            Self {
                paths: StoragePaths::from_root(p2p_root),
                index_db: Mutex::new(None),
            }
        }
        #[cfg(not(feature = "p2p-community"))]
        {
            Self {
                _p2p_root: p2p_root,
            }
        }
    }

    #[cfg(feature = "p2p-community")]
    fn open_index_if_present(&self) -> Option<Arc<IndexDb>> {
        if let Ok(guard) = self.index_db.lock() {
            if let Some(db) = guard.as_ref() {
                return Some(Arc::clone(db));
            }
        }
        if !self.paths.torrents_index_db.is_file() {
            return None;
        }
        let db = IndexDb::open(&self.paths.torrents_index_db).ok()?;
        let arc = Arc::new(db);
        if let Ok(mut guard) = self.index_db.lock() {
            *guard = Some(Arc::clone(&arc));
        }
        Some(arc)
    }

    /// Queries local `torrents_index.db` (FTS5) as an automatic offline fallback for general/video search.
    pub fn search_general_fallback(
        &self,
        query: &str,
        include_unverified: bool,
        limit: usize,
    ) -> Vec<SearchResult> {
        #[cfg(feature = "p2p-community")]
        {
            let Some(db) = self.open_index_if_present() else {
                return Vec::new();
            };
            let bridge = FallbackSearchBridge::new(db);
            bridge
                .search_general_fallback(query, include_unverified, limit)
                .unwrap_or_default()
                .into_iter()
                .map(indexed_to_search_result)
                .collect()
        }
        #[cfg(not(feature = "p2p-community"))]
        {
            let _ = (query, include_unverified, limit);
            Vec::new()
        }
    }

    /// Queries local `torrents_index.db` (FTS5, category = Music) as an offline reserve for «Моя волна».
    pub fn search_music_fallback(
        &self,
        query: &str,
        include_unverified: bool,
        limit: usize,
    ) -> Vec<SearchResult> {
        #[cfg(feature = "p2p-community")]
        {
            let Some(db) = self.open_index_if_present() else {
                return Vec::new();
            };
            let bridge = FallbackSearchBridge::new(db);
            bridge
                .search_music_fallback(query, include_unverified, limit)
                .unwrap_or_default()
                .into_iter()
                .map(indexed_to_search_result)
                .collect()
        }
        #[cfg(not(feature = "p2p-community"))]
        {
            let _ = (query, include_unverified, limit);
            Vec::new()
        }
    }

    /// Collects P2P storage stats (`chat.db`, `torrents_index.db`, `blobs`) for the unified Storage screen.
    pub fn collect_storage_categories(&self) -> Vec<StorageCategoryStats> {
        #[cfg(feature = "p2p-community")]
        {
            let mut out = Vec::new();
            let index_count = self
                .open_index_if_present()
                .and_then(|db| FallbackSearchBridge::new(db).stats().ok())
                .map(|s| s.verified_count)
                .unwrap_or(0);

            let idx_cat = TorrentIndexStorageProvider {
                index_db_path: self.paths.torrents_index_db.clone(),
                record_count: index_count,
            }
            .collect();
            if idx_cat.bytes > 0 || idx_cat.item_count > 0 {
                out.push(idx_cat);
            }

            let chat_cat = ChatDbStorageProvider {
                chat_db_path: self.paths.chat_db.clone(),
            }
            .collect();
            if chat_cat.bytes > 0 {
                out.push(chat_cat);
            }

            let blobs_cat = P2pBlobsStorageProvider {
                blobs_dir: self.paths.blobs_dir.clone(),
            }
            .collect();
            if blobs_cat.bytes > 0 {
                out.push(blobs_cat);
            }
            out
        }
        #[cfg(not(feature = "p2p-community"))]
        {
            Vec::new()
        }
    }

    /// Clears non-pinned cached P2P attachment blobs and returns freed bytes.
    pub fn clear_p2p_blobs(&self) -> u64 {
        #[cfg(feature = "p2p-community")]
        {
            clear_dir_files(&self.paths.blobs_dir)
        }
        #[cfg(not(feature = "p2p-community"))]
        {
            0
        }
    }
}

#[cfg(feature = "p2p-community")]
fn indexed_to_search_result(item: IndexedTorrent) -> SearchResult {
    let provider = match item.tracker.to_ascii_lowercase().as_str() {
        t if t.contains("rutracker") => SearchProvider::RuTracker,
        t if t.contains("jacred") => SearchProvider::JacRed,
        _ => SearchProvider::RuTor,
    };
    let magnet = if item.magnet_uri.trim().starts_with("magnet:?") {
        item.magnet_uri.clone()
    } else {
        build_magnet_with_trackers(&item.infohash, &item.title)
    };
    let title = if item.is_verified {
        item.title
    } else {
        format!("{} [Непроверено]", item.title)
    };
    let published_label = if item.is_verified {
        format!("Офлайн-индекс • {}", item.tracker)
    } else {
        format!("Офлайн-индекс • Непроверено ({})", item.tracker)
    };
    let quality_tags = parse_quality_tags(&title);
    SearchResult {
        id: format!("offline:{}", item.infohash),
        infohash: item.infohash,
        title,
        magnet,
        topic_url: String::new(),
        provider,
        size_bytes: item.size,
        // Verified offline index items get a nominal seed count of 1 so Simple/Wave filters accept them.
        seeds: u32::from(item.is_verified),
        leeches: 0,
        published_at: item.added_at,
        published_label,
        quality_tags,
        poster_url: String::new(),
        kp_id: None,
        imdb_id: String::new(),
        rating_kp: None,
        rating_imdb: None,
    }
}

#[cfg(feature = "p2p-community")]
fn clear_dir_files(dir: &std::path::Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut freed = 0u64;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            let sz = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if std::fs::remove_file(&p).is_ok() {
                freed = freed.saturating_add(sz);
            }
        }
    }
    freed
}
