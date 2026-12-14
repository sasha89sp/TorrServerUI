//! `asrx-p2p` — decentralized, portable, No-SPOF P2P community & offline torrent index crate for AsrX.
//!
//! Strict layer isolation:
//! - `storage` has zero dependency on `network` or `Slint`.
//! - `network` has zero dependency on `Slint`.
//! - `updater` verifies M-of-N Ed25519 quorum manifests (`bootstrap.json`, `DynamicConfig`, snapshots/deltas).
//! - `ui_bridge` communicates via `tokio::sync::mpsc` and typed DTOs without importing `torrserver-ui`.

pub mod crypto;
pub mod error;
pub mod hlc;
pub mod network;
pub mod storage;
pub mod types;
pub mod ui_bridge;
pub mod updater;

pub const PROTOCOL_VERSION: u16 = 1;

pub use crypto::{
    blake3_file_hex, blake3_hex, verify_quorum_bytes, GuardianKey, GuardianSignature,
    MasterStorageKey, QuorumKeySet, QuorumSigned, RoomKeyCipher,
};
pub use error::{P2pError, P2pResult};
pub use hlc::{HlcClock, HlcTimestamp};
pub use network::{
    AsrxEndpoint, CatalogModerationStatus, CatalogSnapshotVerifier, ChunkBitmap,
    DevicePowerSnapshot, DiscoveryManager, DiscoveryTier, EndpointConfig, FileSeedRegistry,
    FileTicket, GeoRoomDescriptor, GeoTier, GossipService, GossipTopicKind, IdentityVault,
    IdentityWarning, InviteTicket, LocalDeviceIdentity, MandatorySeedAssetKind, MnemonicStrength,
    NetRoomType, NetworkCommand, NetworkEvent, P2pNetwork, P2pRuntimePolicy, PacketBody,
    PolicyDecision, RoomAntiSpamGuard, RoomSecurityState, ShardPolicy, SyncProtocolHandler,
    SyncStore, TitForTatScheduler, TrustGraph, VersionedPacket, VotingConfig, WireEnvelope,
    WirePayload,
};
pub use storage::{
    ChatDb, ChatDbStorageProvider, ExportService, HistoryStore, ImportantAutoBackup,
    IndexBuildReport, IndexDb, IndexDeltaBatch, IndexSearchQuery, OutgoingQueueEntry,
    OutgoingQueueStore, P2pBlobsStorageProvider, QuarantinePolicy, StoragePaths,
    TorrentIndexStorage, TorrentIndexStorageProvider,
};
pub use types::{
    AttachmentRecord, BookmarkRecord, CatalogItem, ChatMessage, FreshTorrentMeta, IndexDbStats,
    IndexedTorrent, MessageStatus, PeerRecord, RoomRecord, RoomType, TorrentCategory, TrustLevel,
};
pub use ui_bridge::{
    FallbackSearchBridge, P2pBridgeHandle, P2pStatusView, P2pUiCommand, P2pUiEvent, P2pUiSink,
};
pub use updater::{
    BootstrapConfig, BootstrapFetcher, BootstrapPeer, DynamicConfig, IndexDeltaManifest,
    IndexSnapshotManifest, IndexSyncService, QuorumVerifier,
};
