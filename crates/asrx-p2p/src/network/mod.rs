//! Isolated P2P network layer for `asrx-p2p` (zero dependency on Slint UI).

pub mod antispam;
pub mod discovery;
pub mod e2ee_envelope;
pub mod endpoint;
pub mod files;
pub mod files_tft;
pub mod geo;
pub mod geo_data;
pub mod gossip;
pub mod identity;
pub mod policy;
pub mod protocol;
pub mod protocol_packets;
pub mod security;
pub mod sync;
pub mod voting;

use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};

use crate::error::P2pResult;
use crate::hlc::HlcTimestamp;
use crate::types::{CatalogItem, FreshTorrentMeta};
use crate::updater::BootstrapConfig;

pub use discovery::{DiscoveredPeer, DiscoveryManager, DiscoveryTier, LanBeaconPacket};
pub use endpoint::{
    send_direct_packet, AsrxEndpoint, DirectMessageHandler, EndpointConfig, EndpointPresetMode,
    IncomingDirectPacket, ALPN_DIRECT_MSG, ALPN_FILES, ALPN_SYNC,
};
pub use files::{
    build_chunk_challenge, download_file_with_resume, evaluate_seeding_permission,
    read_file_chunk, send_chunk_challenge_rpc, verify_chunk_proof, ChunkBitmap, FileSeedRegistry,
    FileStreamRequest, FileStreamResponse, FileTicket, FileTransferHandler, MandatorySeedAssetKind,
    PeerSeedingStats, SeededFileEntry, TitForTatScheduler, UploadPriority, UploadQueueTicket,
    DEFAULT_FILE_CHUNK_SIZE, FREERIDER_UPLOAD_CAP_KIB_S,
};
pub use geo::{
    city_topic, country_general_topic, directory_stats, evaluate_geo_guidance, find_city,
    find_country, resolve_sharded_geo_room, search_geo_directory, GeoRoomDescriptor,
    GeoRoomGuidance, GeoTier, ShardDescriptor, ShardPolicy, MIN_CITY_PEERS_BEFORE_COUNTRY_HINT,
};
pub use gossip::{
    next_gossip_event, next_gossip_packet, select_sparse_peers, GossipFeedItem, GossipService,
    IncomingGossipPacket, RoomTopicInfo, ALPN_GOSSIP, SPARSE_MESH_MAX_DEGREE,
    SPARSE_MESH_MIN_DEGREE,
};
pub use identity::{
    decode_peer_public_key, generate_session_nonce, verify_peer_signature, IdentityVault,
    IdentityWarning, MnemonicStrength, RestoredIdentity, StoredRoomKey,
};
pub use policy::{DevicePowerSnapshot, LocalDeviceIdentity, P2pRuntimePolicy, PolicyDecision};
pub use protocol::{
    compute_catalog_snapshot_hash, decode_packet, encode_gossip_packet, encode_packet, AckKind,
    AckPacket, AdminUpdatePacket, AttachmentMeta, BanEventPacket, CatalogCategory,
    CatalogItemPacket, CatalogSnapshotPacket, CatalogSummaryItem, ChunkChallengePacket,
    ChunkProofPacket, DeleteTombstonePacket, EditEventPacket, FreshTorrentMetaPacket,
    KeyGrantPacket, KeyRequestPacket, KeyRotationPacket, MessagePacket, NetRoomType, PacketBody,
    ProfileUpdatePacket, RoomPinPacket, SyncInventoryItem, SyncRequestPacket, SyncResponsePacket,
    TypingPacket, VersionedPacket, VoiceNotePacket, VoteEventPacket, VoteKind, GROUP_ROOM_TTL_DAYS,
    MAX_ATTACHMENT_THUMB_BYTES, MAX_CATALOG_THUMB_BYTES, MAX_GOSSIP_PACKET_BYTES,
    WIRE_PROTOCOL_VERSION,
};
pub use e2ee_envelope::{
    decrypt_text_envelope, derive_key_from_invite_secret, encrypt_text_envelope,
    is_small_private_room, ContactTicket, InviteTicketV2, CONTACT_PREFIX, E2EE_ENVELOPE_PREFIX,
    INVITE_V2_PREFIX, SMALL_PRIVATE_MAX_PEERS,
};
pub use security::{
    decrypt_room_payload, encrypt_room_payload, message_micro_pow_input, solve_blake3_pow,
    validate_hlc_not_future, verify_blake3_pow, AntiSpamPolicy, EncryptedRoomPayload, InviteTicket,
    RoomAntiSpamGuard, RoomSecurityState, DEFAULT_NEWCOMER_MICRO_POW_BITS, MAX_FUTURE_HLC_DRIFT_MS,
    NEWCOMER_WINDOW_SECS,
};
pub use sync::{
    request_room_delta, run_group_anti_entropy_round, AcceptedCatalogSnapshot,
    CatalogSnapshotVerifier, SnapshotAcceptanceReason, StoredSyncEntry, SyncProtocolHandler,
    SyncStore, ANTI_ENTROPY_MAX_NEIGHBORS, ANTI_ENTROPY_MIN_NEIGHBORS, DEFAULT_SNAPSHOT_MIN_PEERS,
};
pub use voting::{
    attach_catalog_item_pow, attach_fresh_torrent_pow, attach_vote_pow, catalog_item_pow_input,
    evaluate_catalog_votes, fresh_torrent_pow_input, verify_catalog_item_admission,
    verify_fresh_torrent_pow, verify_vote_packet_pow, vote_pow_input, CatalogModerationStatus,
    CatalogVoteSummary, PeerTrustCircle, TrustGraph, VotingConfig, DEFAULT_CATALOG_POW_BITS,
    YOUNG_ACCOUNT_AGE_SECS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GossipTopicKind {
    PublicRoom,
    CatalogFeed,
    FreshTorrentsFeed,
    IndexDeltaAnnounce,
}

/// Signed wire envelope exchanged across `iroh` direct streams and `iroh-gossip` topics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WireEnvelope {
    pub protocol_version: u16,
    pub message_id: String,
    pub sender_endpoint_id: String,
    /// Ephemeral random nonce per launch to detect duplicate `device_secret_key` across copied folders.
    pub session_nonce: u64,
    pub hlc: HlcTimestamp,
    pub payload: WirePayload,
    pub signature: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WirePayload {
    DirectMessage {
        ciphertext: Vec<u8>,
        nonce: [u8; 24],
    },
    DeliveryAck {
        message_id: String,
    },
    RoomCiphertext {
        room_id: String,
        epoch: u64,
        ciphertext: Vec<u8>,
        nonce: [u8; 24],
    },
    CatalogItemPost(CatalogItem),
    FreshTorrentAnnounce(FreshTorrentMeta),
    IndexDeltaOffer {
        delta_id: String,
        blake3: String,
        size: u64,
    },
}

#[derive(Debug, Clone)]
pub enum NetworkCommand {
    Start,
    Stop,
    UpdatePolicy(P2pRuntimePolicy),
    UpdatePowerState(DevicePowerSnapshot),
    JoinTopic {
        topic: [u8; 32],
        kind: GossipTopicKind,
        bootstrap_peers: Vec<String>,
    },
    LeaveTopic {
        topic: [u8; 32],
    },
    BroadcastTopic {
        topic: [u8; 32],
        envelope: WireEnvelope,
    },
    SendDirect {
        peer_id: String,
        envelope: WireEnvelope,
    },
    RegenerateDeviceIdentity,
}

#[derive(Debug, Clone)]
pub enum NetworkEvent {
    Started {
        endpoint_id: String,
    },
    Stopped,
    PausedByPowerPolicy {
        reason: String,
    },
    PeerConnected {
        peer_id: String,
        via_relay: bool,
    },
    EnvelopeReceived {
        from: String,
        envelope: WireEnvelope,
    },
    DeliveryConfirmed {
        message_id: String,
        peer_id: String,
    },
    DeviceIdentityConflict {
        endpoint_id: String,
        remote_nonce: u64,
    },
    Error(String),
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Public transport contract for the `network` layer (zero knowledge of Slint UI).
pub trait P2pNetwork: Send + Sync {
    fn start<'a>(&'a self, bootstrap: &'a BootstrapConfig) -> BoxFuture<'a, P2pResult<String>>;
    fn stop<'a>(&'a self) -> BoxFuture<'a, P2pResult<()>>;
    fn send_command<'a>(&'a self, cmd: NetworkCommand) -> BoxFuture<'a, P2pResult<()>>;
    fn is_running(&self) -> bool;
}
