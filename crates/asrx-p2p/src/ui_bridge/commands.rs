use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::error::P2pResult;
use crate::network::{
    DevicePowerSnapshot, MandatorySeedAssetKind, VoteKind,
};
use crate::storage::{
    IndexDb, IndexSearchQuery, PeerPrefRecord, RetentionPolicy, TorrentIndexStorage,
};
use crate::types::{
    BookmarkRecord, CatalogItem, ChatMessage, IndexDbStats, IndexedTorrent, MessageStatus,
    RoomType, TorrentCategory,
};
use crate::updater::DynamicConfig;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlobalSearchKind {
    Message,
    Catalog,
    Bookmark,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalSearchHit {
    pub kind: GlobalSearchKind,
    pub room_id: String,
    pub item_id: String,
    pub title: String,
    pub subtitle: String,
}

/// Compact status snapshot rendered in Settings & the single "Сообщество" sidebar view.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct P2pStatusView {
    pub enabled: bool,
    pub running: bool,
    pub paused_reason: String,
    pub endpoint_id_short: String,
    pub endpoint_id_full: String,
    pub connected_peers: u32,
    pub relay_only: bool,
    pub active_relays: Vec<String>,
    pub base_index_records: u64,
    pub pending_index_records: u64,
    pub index_epoch: u64,
    pub chat_db_bytes: u64,
    pub index_db_bytes: u64,
    pub blobs_bytes: u64,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomViewItem {
    pub room_id: String,
    pub display_name: String,
    pub room_type: RoomType,
    pub member_hint: String,
    pub unread_count: u32,
    pub muted: bool,
    /// 0 = catalog, 1 = geo, 2 = chat/channel/dm
    pub group_kind: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityExportMode {
    Bip39Words24,
    EncryptedFile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum IdentityImportSource {
    Bip39Phrase(String),
    EncryptedFile(PathBuf),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", content = "data", rename_all = "snake_case")]
pub enum P2pUiCommand {
    SetEnabled(bool),
    SetRelayOnly(bool),
    UpdateRelays(Vec<String>),
    UpdateRetentionPolicy(RetentionPolicy),
    UpdatePowerState(DevicePowerSnapshot),
    SelectChat {
        chat_id: String,
        limit: usize,
        before_hlc: Option<String>,
    },
    SendMessage {
        chat_id: String,
        text: String,
        recipient_peer_id: Option<String>,
    },
    EditMessage {
        msg_id: String,
        chat_id: String,
        new_content: String,
    },
    DeleteMessage {
        msg_id: String,
        chat_id: String,
    },
    PinMessage {
        room_id: String,
        msg_id: String,
        is_pinned: bool,
    },
    PublishCatalogItem {
        room_id: String,
        category: TorrentCategory,
        title: String,
        version_or_year: String,
        tags: Vec<String>,
        description: String,
        magnet_uri: Option<String>,
        file_ticket: Option<String>,
        content_blake3: String,
    },
    VoteCatalogItem {
        room_id: String,
        item_id: String,
        kind: VoteKind,
    },
    LoadCatalog {
        room_id: Option<String>,
        category: Option<TorrentCategory>,
        query: String,
    },
    SearchMessages {
        request_id: u64,
        chat_id: Option<String>,
        query: String,
    },
    SearchOfflineIndex {
        request_id: u64,
        query: IndexSearchQuery,
    },
    JoinGeoRoom {
        country_code: String,
        city_slug: Option<String>,
    },
    JoinRoom {
        invite_ticket: String,
    },
    CreateRoom {
        room_id: String,
        room_type: RoomType,
    },
    CreateRoomInvite {
        room_id: String,
    },
    LeaveRoom {
        room_id: String,
    },
    KickPeer {
        room_id: String,
        target_peer_id: String,
        reason: String,
    },
    RequestFile {
        hash: String,
        seeder_peer: Option<String>,
        dest_path: Option<PathBuf>,
    },
    CreateFileTicket {
        path: PathBuf,
        mandatory_kind: Option<MandatorySeedAssetKind>,
    },
    DownloadByTicket {
        ticket: String,
        dest_dir: Option<PathBuf>,
    },
    ListBookmarks {
        query: Option<String>,
    },
    ExportIdentity {
        mode: IdentityExportMode,
        out_path: Option<PathBuf>,
        passphrase: Option<String>,
    },
    ImportIdentity {
        source: IdentityImportSource,
        passphrase: Option<String>,
    },
    ApplyAppUpdate,
    RunMaintenanceNow,
    ExportHistoryJsonl {
        chat_id: Option<String>,
        out_path: PathBuf,
        prune_after: bool,
    },
    RunImportantBackup,
    ResolveDeviceConflictRegenerate,
    UpdateDisplayName {
        display_name: String,
    },
    SetPeerPref {
        peer_id: String,
        petname: String,
        wot_trusted: bool,
        ignored: bool,
    },
    ListPeerPrefs,
    SetRoomMuted {
        room_id: String,
        muted: bool,
    },
    MarkRoomRead {
        room_id: String,
    },
    GlobalSearch {
        request_id: u64,
        query: String,
    },
    CreateContactTicket,
    AddContactTicket {
        ticket: String,
    },
    SendTyping {
        chat_id: String,
        is_typing: bool,
    },
    SendVoiceNote {
        chat_id: String,
        file_path: PathBuf,
        duration_secs: u32,
    },
    SetChatExtrasEnabled {
        typing_enabled: bool,
        voice_enabled: bool,
    },
    Shutdown,
}

pub type UiCommand = P2pUiCommand;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum P2pUiEvent {
    StatusChanged(P2pStatusView),
    RoomsUpdated(Vec<RoomViewItem>),
    MessageReceived {
        chat_id: String,
        message: ChatMessage,
    },
    MessagesUpdated {
        chat_id: String,
        items: Vec<ChatMessage>,
    },
    MessageEdited {
        chat_id: String,
        msg_id: String,
        new_content: String,
        edited_at: i64,
    },
    MessageDeleted {
        chat_id: String,
        msg_id: String,
    },
    MessageStatusUpdated {
        chat_id: String,
        msg_id: String,
        status: MessageStatus,
    },
    CatalogUpdated {
        items: Vec<CatalogItem>,
    },
    CatalogItemUpdated(CatalogItem),
    BookmarksUpdated(Vec<BookmarkRecord>),
    SearchResults {
        request_id: u64,
        items: Vec<ChatMessage>,
    },
    OfflineSearchResults {
        request_id: u64,
        items: Vec<IndexedTorrent>,
    },
    OfflineIndexUpdated(IndexDbStats),
    PeerOnline {
        peer_id: String,
        via_relay: bool,
    },
    PeerOffline {
        peer_id: String,
    },
    SyncProgress {
        room_id: String,
        synced_items: usize,
    },
    FileDownloadProgress {
        file_blake3: String,
        file_name: String,
        received_chunks: u32,
        total_chunks: u32,
        local_path: String,
        completed: bool,
    },
    FileTicketCreated {
        ticket: String,
        file_blake3: String,
        file_name: String,
    },
    RoomInviteCreated {
        room_id: String,
        ticket: String,
    },
    StorageStatsUpdated {
        chat_db_bytes: u64,
        index_db_bytes: u64,
        blobs_bytes: u64,
    },
    UpdateAvailable {
        version: String,
        blake3: String,
        notes: String,
        source: String,
    },
    DynamicConfigUpdated(DynamicConfig),
    GeoGuidance {
        room_key: String,
        display_name: String,
        hint: Option<String>,
        privacy_warning: Option<String>,
    },
    IdentityExported {
        summary: String,
        path: Option<String>,
    },
    IdentityImported {
        endpoint_id_short: String,
        conflict_warning: Option<String>,
    },
    DeviceIdentityConflict {
        endpoint_id_short: String,
    },
    Toast {
        message: String,
        is_error: bool,
    },
    PeerPrefsUpdated(Vec<PeerPrefRecord>),
    ProfileUpdated {
        display_name: String,
    },
    GlobalSearchResults {
        request_id: u64,
        items: Vec<GlobalSearchHit>,
    },
    TotalUnreadUpdated(u32),
    ContactTicketCreated {
        ticket: String,
    },
    TypingChanged {
        chat_id: String,
        peer_id: String,
        is_typing: bool,
    },
    VoiceNoteReceived {
        chat_id: String,
        msg_id: String,
        local_path: String,
        duration_secs: u32,
    },
    ReactionReceived {
        chat_id: String,
        target_msg_id: String,
        sender_id: String,
        emoji: String,
    },
}

pub type NetEvent = P2pUiEvent;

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

    pub async fn send(
        &self,
        cmd: P2pUiCommand,
    ) -> Result<(), mpsc::error::SendError<P2pUiCommand>> {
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
