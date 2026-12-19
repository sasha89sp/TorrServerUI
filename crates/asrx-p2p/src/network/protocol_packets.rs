//! Concrete typed wire packet structures carried inside [`crate::network::protocol::PacketBody`].

use serde::{Deserialize, Serialize};

use crate::crypto::GuardianSignature;
use crate::hlc::HlcTimestamp;
use crate::network::protocol::{AckKind, CatalogCategory, VersionedPacket, VoteKind};

/// Lightweight attachment metadata transmitted inside `Message` packets.
/// Full binary payloads are NEVER sent over gossip — only fetched lazily via direct QUIC streams.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentMeta {
    pub blake3_hash: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub mime_type: String,
    pub chunk_size: u32,
    /// Optional inline preview thumbnail strictly bounded to `<= 5 KB`.
    pub thumbnail_bytes: Option<Vec<u8>>,
    pub file_ticket: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogSummaryItem {
    pub item_id: String,
    pub category: CatalogCategory,
    pub title: String,
    pub content_blake3_hash: String,
    pub approve_score: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncInventoryItem {
    pub item_id: String,
    pub hlc_timestamp: HlcTimestamp,
    pub payload_blake3: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessagePacket {
    pub id: String,
    pub chat_id: String,
    pub sender_id: String,
    pub hlc_timestamp: HlcTimestamp,
    pub key_epoch: u64,
    pub content: String,
    pub pow_nonce: Option<u64>,
    pub signature: Vec<u8>,
    pub attachments_meta: Vec<AttachmentMeta>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogItemPacket {
    pub id: String,
    pub category: CatalogCategory,
    pub title: String,
    pub version_or_year: String,
    pub tags: Vec<String>,
    pub description: String,
    /// Optional inline cover thumbnail strictly bounded to `<= 8 KB`.
    pub thumb_bytes: Option<Vec<u8>>,
    pub magnet_uri: Option<String>,
    pub file_ticket: Option<String>,
    pub content_blake3_hash: String,
    pub sender_id: String,
    pub hlc_timestamp: HlcTimestamp,
    pub pow_nonce: u64,
    pub signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogSnapshotPacket {
    pub room_id: String,
    pub snapshot_hlc: HlcTimestamp,
    pub items_summary: Vec<CatalogSummaryItem>,
    pub blake3_hash: String,
    pub signatures: Vec<GuardianSignature>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreshTorrentMetaPacket {
    pub title: String,
    pub year: Option<u16>,
    pub category: CatalogCategory,
    pub size: u64,
    pub tracker: String,
    pub magnet_uri: String,
    pub sender_id: String,
    pub hlc_timestamp: HlcTimestamp,
    pub pow_nonce: u64,
    pub signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoteEventPacket {
    pub item_id: String,
    pub voter_id: String,
    pub kind: VoteKind,
    pub hlc_timestamp: HlcTimestamp,
    pub pow_nonce: u64,
    pub signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkChallengePacket {
    pub challenge_id: String,
    pub asset_blake3_hash: String,
    pub chunk_index: u32,
    pub nonce: [u8; 16],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkProofPacket {
    pub challenge_id: String,
    pub asset_blake3_hash: String,
    pub chunk_index: u32,
    pub chunk_blake3_hash: String,
    pub responder_id: String,
    pub signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditEventPacket {
    pub target_message_id: String,
    pub sender_id: String,
    pub new_content: String,
    pub hlc_timestamp: HlcTimestamp,
    pub signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteTombstonePacket {
    pub target_message_id: String,
    pub sender_id: String,
    pub hlc_timestamp: HlcTimestamp,
    pub signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomPinPacket {
    pub room_id: String,
    pub target_message_id: String,
    pub is_pinned: bool,
    pub admin_id: String,
    pub admin_signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AckPacket {
    pub message_id: String,
    pub sender_id: String,
    pub kind: AckKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncRequestPacket {
    pub room_id: String,
    pub since_hlc: Option<HlcTimestamp>,
    pub known_hashes: Vec<String>,
    pub max_items: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncResponsePacket {
    pub room_id: String,
    pub inventory: Vec<SyncInventoryItem>,
    pub missing_packets: Vec<VersionedPacket>,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyRotationPacket {
    pub room_id: String,
    pub new_epoch: u64,
    pub encrypted_key: Vec<u8>,
    pub admin_id: String,
    pub admin_signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyRequestPacket {
    pub room_id: String,
    pub requester_id: String,
    pub requester_signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyGrantPacket {
    pub room_id: String,
    pub target_peer_id: String,
    pub epoch: u64,
    pub encrypted_key: Vec<u8>,
    pub admin_id: String,
    pub admin_signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BanEventPacket {
    pub room_id: String,
    pub target_peer_id: String,
    pub reason: String,
    pub admin_id: String,
    pub admin_signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminUpdatePacket {
    pub room_id: String,
    pub target_peer_id: String,
    pub is_admin: bool,
    pub admin_id: String,
    pub admin_signature: Vec<u8>,
}

/// Broadcast display nickname update signed by the peer's EndpointId key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileUpdatePacket {
    pub sender_id: String,
    pub display_name: String,
    pub hlc_timestamp: HlcTimestamp,
    pub signature: Vec<u8>,
}

/// Ephemeral typing indicator strictly for small private/DM rooms (never stored in SQLite).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypingPacket {
    pub chat_id: String,
    pub sender_id: String,
    pub is_typing: bool,
    pub hlc_timestamp: HlcTimestamp,
}

/// Short voice note strictly for small private/DM rooms.
/// Payloads <= 28 KB may ride inline; longer notes fetch lazily via `file_ticket` (ALPN_FILES).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceNotePacket {
    pub id: String,
    pub chat_id: String,
    pub sender_id: String,
    pub duration_secs: u32,
    pub mime_type: String,
    pub blake3_hash: String,
    pub file_ticket: Option<String>,
    pub inline_bytes: Option<Vec<u8>>,
    pub hlc_timestamp: HlcTimestamp,
    pub key_epoch: u64,
    pub signature: Vec<u8>,
}
