use std::path::PathBuf;
#[cfg(feature = "p2p-community")]
use std::sync::{Arc, Mutex};

use torrserver_core::{AppSettings, SearchResult, StorageCategoryStats};

#[cfg(feature = "p2p-community")]
use asrx_p2p::{
    clear_evictable_blobs_safe, default_maintainer_keyset, dir_size_and_count,
    spawn_p2p_worker_thread, sqlite_family_size, BootstrapConfig, ChatDb, DevicePowerSnapshot,
    FallbackSearchBridge, IndexDb, IndexedTorrent, P2pBridgeHandle, P2pRuntimePolicy, P2pUiCommand,
    P2pUiSink, P2pWorkerConfig, QuorumKeySet, RetentionPolicy, StoragePaths, UntouchableSet,
};
#[cfg(feature = "p2p-community")]
use torrserver_core::{build_magnet_with_trackers, parse_quality_tags, SearchProvider};

/// Host context bridging `asrx-p2p` into `AppController`.
/// Respects Eco-mode (`enabled = false` by default): starts zero `iroh` sockets until enabled.
pub struct P2pContext {
    #[cfg(feature = "p2p-community")]
    paths: StoragePaths,
    #[cfg(feature = "p2p-community")]
    index_db: Mutex<Option<Arc<IndexDb>>>,
    #[cfg(feature = "p2p-community")]
    worker_handle: Mutex<Option<P2pBridgeHandle>>,
    #[cfg(feature = "p2p-community")]
    worker_join: Mutex<Option<std::thread::JoinHandle<()>>>,
    #[cfg(feature = "p2p-community")]
    bootstrapped: Mutex<Option<BootstrapConfig>>,
    #[cfg(feature = "p2p-community")]
    current_room: Mutex<String>,
    #[cfg(feature = "p2p-community")]
    pub(crate) ui_cache: Mutex<crate::p2p_ui_prefs::P2pUiCache>,
    #[cfg(not(feature = "p2p-community"))]
    sidecar: crate::p2p_sidecar::P2pSidecarClient,
}

impl P2pContext {
    pub fn new(p2p_root: PathBuf) -> Self {
        #[cfg(feature = "p2p-community")]
        {
            Self {
                paths: StoragePaths::from_root(p2p_root),
                index_db: Mutex::new(None),
                worker_handle: Mutex::new(None),
                worker_join: Mutex::new(None),
                bootstrapped: Mutex::new(None),
                current_room: Mutex::new("community-ru".to_string()),
                ui_cache: Mutex::new(crate::p2p_ui_prefs::P2pUiCache::default()),
            }
        }
        #[cfg(not(feature = "p2p-community"))]
        {
            Self {
                sidecar: crate::p2p_sidecar::P2pSidecarClient::new(p2p_root),
            }
        }
    }

    #[cfg(feature = "p2p-community")]
    pub fn paths(&self) -> &StoragePaths {
        &self.paths
    }

    #[cfg(feature = "p2p-community")]
    pub fn current_room(&self) -> String {
        self.current_room
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "community-ru".to_string())
    }

    #[cfg(feature = "p2p-community")]
    pub fn set_current_room(&self, room_id: &str) {
        if let Ok(mut g) = self.current_room.lock() {
            *g = room_id.trim().to_string();
        }
    }

    #[cfg(feature = "p2p-community")]
    pub fn set_bootstrapped(&self, cfg: BootstrapConfig) {
        if let Ok(mut g) = self.bootstrapped.lock() {
            *g = Some(cfg);
        }
    }

    #[cfg(feature = "p2p-community")]
    pub fn start_worker(&self, settings: &AppSettings, sink: Arc<dyn P2pUiSink>) -> Result<(), String> {
        if let Ok(g) = self.worker_handle.lock() {
            if g.is_some() {
                return Ok(());
            }
        }
        let mut cfg = P2pWorkerConfig::portable_default(self.paths.clone());
        if let Ok(keys) = default_maintainer_keyset() {
            cfg.quorum_keys = keys;
        } else {
            cfg.quorum_keys = QuorumKeySet {
                epoch: 1,
                threshold_m: 1,
                guardians: Vec::new(),
            };
        }
        cfg.runtime_policy = P2pRuntimePolicy {
            enabled: settings.p2p.enabled,
            relay_only: settings.p2p.relay_only,
            ..P2pRuntimePolicy::default()
        };
        cfg.retention_policy = RetentionPolicy::from_settings(
            settings.p2p.group_ttl_days.max(7),
            settings.p2p.blobs_limit_gb.max(1),
            settings.p2p.preserve_magnet_and_tickets,
            settings.p2p.last_vacuum_at,
        );
        if let Ok(g) = self.bootstrapped.lock() {
            if let Some(cached) = g.as_ref() {
                cfg.bootstrap = cached.clone();
            }
        }
        if !settings.p2p.custom_relays.is_empty() {
            for r in &settings.p2p.custom_relays {
                if !cfg.bootstrap.relays.iter().any(|x| x == r) {
                    cfg.bootstrap.relays.push(r.clone());
                }
            }
        }

        let (handle, join) = spawn_p2p_worker_thread(cfg, sink, DevicePowerSnapshot::default())
            .map_err(|e| e.to_string())?;
        if let Ok(mut g) = self.worker_handle.lock() {
            *g = Some(handle);
        }
        if let Ok(mut j) = self.worker_join.lock() {
            *j = Some(join);
        }
        Ok(())
    }

    #[cfg(not(feature = "p2p-community"))]
    pub fn ensure_started(&self, enabled: bool, relay_only: bool) -> Result<(), String> {
        self.sidecar.ensure_started(enabled, relay_only)
    }

    #[cfg(not(feature = "p2p-community"))]
    pub fn is_running(&self) -> bool { self.sidecar.is_running() }

    #[cfg(not(feature = "p2p-community"))]
    pub fn has_binary(&self) -> bool { self.sidecar.has_binary() }

    #[cfg(not(feature = "p2p-community"))]
    pub fn claim_poll_loop(&self) -> bool { self.sidecar.claim_poll_loop() }

    #[cfg(not(feature = "p2p-community"))]
    pub fn release_poll_loop(&self) { self.sidecar.release_poll_loop() }

    #[cfg(not(feature = "p2p-community"))]
    pub fn poll_events(&self) -> Result<Vec<(u64, serde_json::Value)>, String> { self.sidecar.poll_events() }

    #[cfg(not(feature = "p2p-community"))]
    pub fn send_command_json(&self, payload: &serde_json::Value) -> Result<bool, String> { self.sidecar.send_command_json(payload) }

    #[cfg(not(feature = "p2p-community"))]
    pub fn send_set_enabled(&self, enabled: bool) -> Result<bool, String> { self.sidecar.send_set_enabled(enabled) }

    #[cfg(not(feature = "p2p-community"))]
    pub fn current_room(&self) -> String { self.sidecar.current_room() }

    #[cfg(not(feature = "p2p-community"))]
    pub fn set_current_room(&self, room_id: &str) { self.sidecar.set_current_room(room_id); }

    #[cfg(not(feature = "p2p-community"))]
    pub(crate) fn ui_cache(&self) -> &std::sync::Mutex<crate::p2p_sidecar_cache::SidecarUiCache> {
        &self.sidecar.ui_cache
    }

    #[cfg(not(feature = "p2p-community"))]
    pub(crate) fn p2p_root(&self) -> &std::path::Path {
        self.sidecar.p2p_root()
    }

    #[cfg(feature = "p2p-community")]
    pub fn send_cmd(&self, cmd: P2pUiCommand) -> bool {
        let handle = self.worker_handle.lock().ok().and_then(|g| g.clone());
        match handle {
            Some(h) => h.try_send(cmd),
            None => false,
        }
    }

    /// Gracefully stops `iroh`, joins `p2p-worker`, and flushes SQLite WALs.
    pub fn shutdown(&self) {
        #[cfg(feature = "p2p-community")]
        {
            let handle = self.worker_handle.lock().ok().and_then(|mut g| g.take());
            if let Some(h) = handle {
                let _ = h.try_send(P2pUiCommand::Shutdown);
            }
            let join = self.worker_join.lock().ok().and_then(|mut g| g.take());
            if let Some(j) = join {
                let _ = j.join();
            }
        }
        #[cfg(not(feature = "p2p-community"))]
        {
            self.sidecar.shutdown();
        }
    }

    pub fn active_sidecar_port(&self) -> Option<u16> {
        #[cfg(feature = "p2p-community")]
        {
            None
        }
        #[cfg(not(feature = "p2p-community"))]
        {
            self.sidecar.active_port()
        }
    }

    pub fn is_embedded_compiled(&self) -> bool {
        cfg!(feature = "p2p-community")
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
            FallbackSearchBridge::new(db)
                .search_general_fallback(query, include_unverified, limit)
                .unwrap_or_default()
                .into_iter()
                .map(indexed_to_search_result)
                .collect()
        }
        #[cfg(not(feature = "p2p-community"))]
        {
            self.sidecar
                .search_offline(query, false, include_unverified, limit)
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
            FallbackSearchBridge::new(db)
                .search_music_fallback(query, include_unverified, limit)
                .unwrap_or_default()
                .into_iter()
                .map(indexed_to_search_result)
                .collect()
        }
        #[cfg(not(feature = "p2p-community"))]
        {
            self.sidecar
                .search_offline(query, true, include_unverified, limit)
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

            let idx_bytes = sqlite_family_size(&self.paths.torrents_index_db);
            if idx_bytes > 0 || index_count > 0 {
                out.push(StorageCategoryStats {
                    id: "p2p_torrent_index".to_string(),
                    title: "Офлайн-индекс торрентов (torrents_index.db)".to_string(),
                    description: if index_count > 0 {
                        format!("Записей в офлайн-поиске: {index_count}")
                    } else {
                        "Локальный офлайн-индекс (RuTor + музыка)".to_string()
                    },
                    bytes: idx_bytes,
                    item_count: index_count,
                    can_clear: false,
                    clear_label: String::new(),
                    tone: 1,
                });
            }

            let chat_bytes = sqlite_family_size(&self.paths.chat_db);
            if chat_bytes > 0 {
                out.push(StorageCategoryStats {
                    id: "p2p_chat_db".to_string(),
                    title: "P2P-чаты и закладки (chat.db)".to_string(),
                    description: "Локальная история чатов, комнат и закладок".to_string(),
                    bytes: chat_bytes,
                    item_count: 1,
                    can_clear: false,
                    clear_label: String::new(),
                    tone: 0,
                });
            }

            let (blobs_bytes, blobs_count) = dir_size_and_count(&self.paths.blobs_dir);
            if blobs_bytes > 0 {
                out.push(StorageCategoryStats {
                    id: "p2p_blobs".to_string(),
                    title: "Кэш вложений P2P (blobs)".to_string(),
                    description: format!(
                        "Файлов в кэше: {blobs_count} (закреплённое и каталог защищены)"
                    ),
                    bytes: blobs_bytes,
                    item_count: blobs_count,
                    can_clear: true,
                    clear_label: "Очистить кэш P2P".to_string(),
                    tone: 0,
                });
            }
            out
        }
        #[cfg(not(feature = "p2p-community"))]
        {
            self.sidecar.collect_storage_categories()
        }
    }

    /// Clears non-pinned cached P2P attachment blobs and returns freed bytes.
    /// Untouchable assets (pinned attachments, catalog items, latest app update) are never deleted.
    pub fn clear_p2p_blobs(&self) -> u64 {
        #[cfg(feature = "p2p-community")]
        {
            let untouchable = UntouchableSet::with_defaults(&self.paths);
            let chat_db = if self.paths.chat_db.is_file() {
                ChatDb::open(&self.paths.chat_db).ok()
            } else {
                None
            };
            clear_evictable_blobs_safe(chat_db.as_ref(), &self.paths.blobs_dir, &untouchable)
                .unwrap_or(0)
        }
        #[cfg(not(feature = "p2p-community"))]
        {
            self.sidecar.clear_p2p_blobs()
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
