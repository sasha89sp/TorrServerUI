use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::mpsc;

use crate::error::P2pResult;
use crate::storage::{IndexDb, IndexSearchQuery, TorrentIndexStorage};
use crate::types::{BookmarkRecord, ChatMessage, IndexDbStats, IndexedTorrent, TorrentCategory};

/// Compact status snapshot rendered in Settings & the single "Сообщество" sidebar view.
#[derive(Debug, Clone, Default)]
pub struct P2pStatusView {
    pub enabled: bool,
    pub running: bool,
    pub paused_reason: String,
    pub endpoint_id_short: String,
    pub connected_peers: u32,
    pub relay_only: bool,
    pub base_index_records: u64,
    pub pending_index_records: u64,
    pub index_epoch: u64,
}

#[derive(Debug, Clone)]
pub enum P2pUiCommand {
    SetEnabled(bool),
    SetRelayOnly(bool),
    SendMessage {
        chat_id: String,
        text: String,
    },
    SearchOfflineIndex {
        request_id: u64,
        query: IndexSearchQuery,
    },
    ExportHistoryJsonl {
        chat_id: Option<String>,
        out_path: PathBuf,
        prune_after: bool,
    },
    RunImportantBackup,
    ResolveDeviceConflictRegenerate,
}

#[derive(Debug, Clone)]
pub enum P2pUiEvent {
    StatusChanged(P2pStatusView),
    MessagesUpdated {
        chat_id: String,
        items: Vec<ChatMessage>,
    },
    BookmarksUpdated(Vec<BookmarkRecord>),
    OfflineSearchResults {
        request_id: u64,
        items: Vec<IndexedTorrent>,
    },
    DeviceIdentityConflict {
        endpoint_id_short: String,
    },
    Toast {
        message: String,
        is_error: bool,
    },
}

/// Implemented in `crates/app` via `slint::invoke_from_event_loop` so `asrx-p2p` stays 100% UI-framework agnostic.
pub trait P2pUiSink: Send + Sync {
    fn emit(&self, event: P2pUiEvent);
}

/// Async command sender handle held by `crates/app` for non-blocking UI -> P2P communication.
#[derive(Clone)]
pub struct P2pBridgeHandle {
    tx: mpsc::Sender<P2pUiCommand>,
}

impl P2pBridgeHandle {
    pub fn new(buffer: usize) -> (Self, mpsc::Receiver<P2pUiCommand>) {
        let (tx, rx) = mpsc::channel(buffer.max(16));
        (Self { tx }, rx)
    }

    pub fn try_send(&self, cmd: P2pUiCommand) -> bool {
        self.tx.try_send(cmd).is_ok()
    }

    pub async fn send(&self, cmd: P2pUiCommand) -> Result<(), mpsc::error::SendError<P2pUiCommand>> {
        self.tx.send(cmd).await
    }
}

/// Lightweight fallback search adapter queried by AsrX (`search_bridge` + `music_discovery`)
/// whenever online RuTor/RuTracker/JacRed are unreachable or offline.
/// Works even in Eco-mode when P2P networking is disabled.
#[derive(Clone)]
pub struct FallbackSearchBridge {
    index_db: Arc<IndexDb>,
}

impl FallbackSearchBridge {
    pub fn new(index_db: Arc<IndexDb>) -> Self {
        Self { index_db }
    }

    pub fn stats(&self) -> P2pResult<IndexDbStats> {
        self.index_db.stats()
    }

    /// Searches verified (and optionally quarantined «Непроверено») video/general releases in `torrents_index.db`.
    pub fn search_general_fallback(
        &self,
        query: &str,
        include_unverified: bool,
        limit: usize,
    ) -> P2pResult<Vec<IndexedTorrent>> {
        self.index_db.search_fts(&IndexSearchQuery {
            text: query.trim().to_string(),
            category: None,
            tracker: None,
            include_unverified,
            limit: limit.clamp(1, 120),
            offset: 0,
        })
    }

    /// Searches music releases in `torrents_index.db` as an offline reserve for "Моя волна (музыка)".
    pub fn search_music_fallback(
        &self,
        query: &str,
        include_unverified: bool,
        limit: usize,
    ) -> P2pResult<Vec<IndexedTorrent>> {
        self.index_db.search_fts(&IndexSearchQuery {
            text: query.trim().to_string(),
            category: Some(TorrentCategory::Music),
            tracker: None,
            include_unverified,
            limit: limit.clamp(1, 80),
            offset: 0,
        })
    }
}
