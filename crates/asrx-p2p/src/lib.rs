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
    AsrxEndpoint, CatalogModerationStatus, CatalogSnapshotVerifier, ChunkBitmap, ContactTicket,
    DevicePowerSnapshot, DiscoveryManager, DiscoveryTier, EndpointConfig, FileSeedRegistry,
    FileTicket, GeoRoomDescriptor, GeoTier, GossipService, GossipTopicKind, IdentityVault,
    IdentityWarning, InviteTicket, InviteTicketV2, LocalDeviceIdentity, MandatorySeedAssetKind,
    MnemonicStrength, NetRoomType, NetworkCommand, NetworkEvent, P2pNetwork, P2pRuntimePolicy,
    PacketBody, PolicyDecision, RoomAntiSpamGuard, RoomSecurityState, ShardPolicy,
    SyncProtocolHandler, SyncStore, TitForTatScheduler, TrustGraph, VersionedPacket, VoteKind,
    VotingConfig, WireEnvelope, WirePayload, is_small_private_room, SMALL_PRIVATE_MAX_PEERS,
};
pub use storage::{
    checkpoint_truncate_both, clear_evictable_blobs_safe, contains_magnet_or_ticket,
    default_ttl_days_for_room, enforce_attachment_lru_cache, prune_blobs_to_limit,
    run_chat_retention, run_daily_vacuum_if_due, run_full_maintenance, CachePruneReport,
    ChatDb, ChatDbStorageProvider, ChatRetentionReport, ExportService, FullMaintenanceReport,
    HistoryStore, ImportantAutoBackup, IndexBuildReport, IndexDb, IndexDeltaBatch,
    IndexSearchQuery, OutgoingQueueEntry, OutgoingQueueStore, P2pBlobsStorageProvider,
    PeerPrefRecord, QuarantinePolicy, RetentionPolicy, RoomPrefRecord, StoragePaths,
    TorrentIndexStorage, TorrentIndexStorageProvider, UntouchableSet, DEFAULT_ATTACHMENT_CACHE_BYTES,
    DEFAULT_GROUP_TTL_DAYS, DEFAULT_VACUUM_INTERVAL_SECS, MIN_ATTACHMENT_CACHE_BYTES,
};
pub use types::{
    extract_infohash_lossy, AttachmentRecord, BookmarkRecord, CatalogItem, ChatMessage,
    FreshTorrentMeta, IndexDbStats, IndexedTorrent, MessageStatus, PeerRecord, RoomRecord,
    RoomType, TorrentCategory, TrustLevel,
};
pub use ui_bridge::{
    encode_p2p_image_marker, encode_p2p_reaction_marker, parse_p2p_image_display,
    parse_p2p_reaction_marker, spawn_p2p_worker_thread, FallbackSearchBridge, GlobalSearchHit,
    GlobalSearchKind, IdentityExportMode, IdentityImportSource, NetEvent, P2pBridgeHandle,
    P2pStatusView, P2pUiCommand, P2pUiEvent, P2pUiSink, P2pWorkerConfig, RoomViewItem, UiCommand,
    IMG_DISPLAY_PREFIX, IMG_MARKER_PREFIX, MAX_INLINE_IMAGE_BYTES, REACT_MARKER_PREFIX,
};
pub use updater::{
    announcement_digest_id, build_bootstrap_urls, default_maintainer_keyset, normalize_blake3_hex,
    resolve_cold_start_bootstrap, sign_canonical_bytes, stage_verified_app_release,
    stage_verified_index_snapshot, system_updates_topic, verify_file_blake3_and_size, AppRelease,
    BootstrapConfig, BootstrapFetcher, BootstrapPeer, DynamicConfig, DynamicConfigManifest,
    IndexDeltaManifest, IndexSnapshot, IndexSnapshotManifest, IndexSyncService,
    MaintainerRotation, P2pUpdateWaveSource, QuorumVerifier, RotationEpochConsensus,
    SignedUpdateAnnouncement, StagedArtifact, UpdaterRollbackState, VerifiedSourceKind,
    DEFAULT_MAINTAINER_HEX_PUBKEYS, DEFAULT_MAINTAINER_KEY_IDS, DEFAULT_MAINTAINER_THRESHOLD,
};
