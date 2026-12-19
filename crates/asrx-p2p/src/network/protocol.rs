//! Versioned wire protocol for `asrx-p2p` (`network/` layer — strictly isolated from Slint).

use serde::{Deserialize, Serialize};

use crate::error::{P2pError, P2pResult};
use crate::hlc::HlcTimestamp;
use crate::types::{RoomType, TorrentCategory};

pub use crate::network::protocol_packets::{
    AckPacket, AdminUpdatePacket, AttachmentMeta, BanEventPacket, CatalogItemPacket,
    CatalogSnapshotPacket, CatalogSummaryItem, ChunkChallengePacket, ChunkProofPacket,
    DeleteTombstonePacket, EditEventPacket, FreshTorrentMetaPacket, KeyGrantPacket,
    KeyRequestPacket, KeyRotationPacket, MessagePacket, ProfileUpdatePacket, RoomPinPacket,
    SyncInventoryItem, SyncRequestPacket, SyncResponsePacket, TypingPacket, VoiceNotePacket,
    VoteEventPacket,
};

/// Current wire protocol version byte prefixed/validated on every packet.
pub const WIRE_PROTOCOL_VERSION: u8 = 1;

/// Hard upper bound for any gossip broadcast packet (64 KiB).
pub const MAX_GOSSIP_PACKET_BYTES: usize = 64 * 1024;

/// Maximum inline preview thumbnail bytes inside chat `AttachmentMeta` (5 KiB).
pub const MAX_ATTACHMENT_THUMB_BYTES: usize = 5 * 1024;

/// Maximum inline cover thumbnail bytes inside `CatalogItemPacket` (8 KiB).
pub const MAX_CATALOG_THUMB_BYTES: usize = 8 * 1024;

/// Default history retention for public/group geo chats (90 days).
pub const GROUP_ROOM_TTL_DAYS: u32 = 90;

/// Logical room classes with distinct retention, moderation, and sharding rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetRoomType {
    /// 1-to-1 private direct conversation (TTL: forever).
    Direct,
    /// Multi-peer group or geo-chat (TTL: 90 days, slow_mode, auto-sharding).
    Group,
    /// Read-only broadcast channel (write by admins or M-of-N quorum, TTL: forever).
    Channel,
    /// Eternal verified community catalog (TTL: forever, Web of Trust voting).
    Catalog,
}

impl NetRoomType {
    pub fn default_ttl_days(self) -> Option<u32> {
        match self {
            Self::Direct | Self::Channel | Self::Catalog => None,
            Self::Group => Some(GROUP_ROOM_TTL_DAYS),
        }
    }

    pub fn supports_sharding(self) -> bool {
        matches!(self, Self::Group)
    }

    pub fn requires_relay_privacy_by_default(self) -> bool {
        matches!(self, Self::Group | Self::Catalog)
    }

    pub fn is_read_only_for_members(self) -> bool {
        matches!(self, Self::Channel)
    }
}

impl From<RoomType> for NetRoomType {
    fn from(value: RoomType) -> Self {
        match value {
            RoomType::Direct1to1 => Self::Direct,
            RoomType::PrivateGroup => Self::Group,
            RoomType::PublicChannel => Self::Channel,
            RoomType::CatalogRoom => Self::Catalog,
        }
    }
}

impl From<NetRoomType> for RoomType {
    fn from(value: NetRoomType) -> Self {
        match value {
            NetRoomType::Direct => Self::Direct1to1,
            NetRoomType::Group => Self::PrivateGroup,
            NetRoomType::Channel => Self::PublicChannel,
            NetRoomType::Catalog => Self::CatalogRoom,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogCategory {
    Movie,
    Music,
    Software,
    Other,
}

impl From<TorrentCategory> for CatalogCategory {
    fn from(cat: TorrentCategory) -> Self {
        match cat {
            TorrentCategory::Movie | TorrentCategory::Series => Self::Movie,
            TorrentCategory::Music => Self::Music,
            TorrentCategory::Software | TorrentCategory::Game => Self::Software,
            TorrentCategory::Book | TorrentCategory::Other => Self::Other,
        }
    }
}

impl From<CatalogCategory> for TorrentCategory {
    fn from(cat: CatalogCategory) -> Self {
        match cat {
            CatalogCategory::Movie => Self::Movie,
            CatalogCategory::Music => Self::Music,
            CatalogCategory::Software => Self::Software,
            CatalogCategory::Other => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoteKind {
    Approve,
    ReportSpam,
    ReportMalware,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AckKind {
    Delivered,
    Read,
}

/// Complete typed wire packet enumeration for `asrx-p2p`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PacketBody {
    Message(MessagePacket),
    CatalogItem(CatalogItemPacket),
    CatalogSnapshot(CatalogSnapshotPacket),
    FreshTorrentMeta(FreshTorrentMetaPacket),
    VoteEvent(VoteEventPacket),
    ChunkChallenge(ChunkChallengePacket),
    ChunkProof(ChunkProofPacket),
    EditEvent(EditEventPacket),
    DeleteTombstone(DeleteTombstonePacket),
    RoomPin(RoomPinPacket),
    Ack(AckPacket),
    SyncRequest(SyncRequestPacket),
    SyncResponse(SyncResponsePacket),
    KeyRotation(KeyRotationPacket),
    KeyRequest(KeyRequestPacket),
    KeyGrant(KeyGrantPacket),
    BanEvent(BanEventPacket),
    AdminUpdate(AdminUpdatePacket),
    ProfileUpdate(ProfileUpdatePacket),
    Typing(TypingPacket),
    VoiceNote(VoiceNotePacket),
}

/// Top-level versioned wire frame serialized with `postcard`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VersionedPacket {
    pub version: u8,
    pub session_nonce: u64,
    pub body: PacketBody,
}

impl VersionedPacket {
    pub fn new(session_nonce: u64, body: PacketBody) -> Self {
        Self {
            version: WIRE_PROTOCOL_VERSION,
            session_nonce,
            body,
        }
    }

    pub fn validate(&self) -> P2pResult<()> {
        if self.version != WIRE_PROTOCOL_VERSION {
            return Err(P2pError::InvalidInput(format!(
                "unsupported wire protocol version: {} (expected {})",
                self.version, WIRE_PROTOCOL_VERSION
            )));
        }
        match &self.body {
            PacketBody::Message(msg) => {
                if msg.id.trim().is_empty() || msg.chat_id.trim().is_empty() {
                    return Err(P2pError::InvalidInput(
                        "message packet requires non-empty id and chat_id".into(),
                    ));
                }
                for att in &msg.attachments_meta {
                    if let Some(thumb) = &att.thumbnail_bytes {
                        if thumb.len() > MAX_ATTACHMENT_THUMB_BYTES {
                            return Err(P2pError::PolicyBlocked(format!(
                                "attachment thumbnail exceeds {} bytes ({} bytes)",
                                MAX_ATTACHMENT_THUMB_BYTES,
                                thumb.len()
                            )));
                        }
                    }
                }
            }
            PacketBody::CatalogItem(item) => {
                if let Some(thumb) = &item.thumb_bytes {
                    if thumb.len() > MAX_CATALOG_THUMB_BYTES {
                        return Err(P2pError::PolicyBlocked(format!(
                            "catalog thumbnail exceeds {} bytes ({} bytes)",
                            MAX_CATALOG_THUMB_BYTES,
                            thumb.len()
                        )));
                    }
                }
                if item.category == CatalogCategory::Software
                    && item.content_blake3_hash.trim().len() != 64
                {
                    return Err(P2pError::PolicyBlocked(
                        "Software catalog item requires a valid 64-hex BLAKE3 content hash".into(),
                    ));
                }
            }
            PacketBody::ProfileUpdate(p) => {
                if p.sender_id.trim().is_empty() || p.display_name.chars().count() > 40 {
                    return Err(P2pError::InvalidInput(
                        "profile update requires non-empty sender_id and display_name <= 40 chars"
                            .into(),
                    ));
                }
            }
            PacketBody::VoiceNote(v) => {
                if v.id.trim().is_empty() || v.chat_id.trim().is_empty() {
                    return Err(P2pError::InvalidInput(
                        "voice note requires non-empty id and chat_id".into(),
                    ));
                }
                if let Some(inline) = &v.inline_bytes {
                    if inline.len() > 28 * 1024 {
                        return Err(P2pError::PolicyBlocked(
                            "inline voice note exceeds 28 KB gossip limit; use file_ticket".into(),
                        ));
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn hlc_timestamp(&self) -> Option<&HlcTimestamp> {
        match &self.body {
            PacketBody::Message(p) => Some(&p.hlc_timestamp),
            PacketBody::CatalogItem(p) => Some(&p.hlc_timestamp),
            PacketBody::CatalogSnapshot(p) => Some(&p.snapshot_hlc),
            PacketBody::FreshTorrentMeta(p) => Some(&p.hlc_timestamp),
            PacketBody::VoteEvent(p) => Some(&p.hlc_timestamp),
            PacketBody::EditEvent(p) => Some(&p.hlc_timestamp),
            PacketBody::DeleteTombstone(p) => Some(&p.hlc_timestamp),
            PacketBody::ProfileUpdate(p) => Some(&p.hlc_timestamp),
            PacketBody::Typing(p) => Some(&p.hlc_timestamp),
            PacketBody::VoiceNote(p) => Some(&p.hlc_timestamp),
            _ => None,
        }
    }

    pub fn sender_id(&self) -> Option<&str> {
        match &self.body {
            PacketBody::Message(p) => Some(p.sender_id.as_str()),
            PacketBody::CatalogItem(p) => Some(p.sender_id.as_str()),
            PacketBody::FreshTorrentMeta(p) => Some(p.sender_id.as_str()),
            PacketBody::VoteEvent(p) => Some(p.voter_id.as_str()),
            PacketBody::ChunkProof(p) => Some(p.responder_id.as_str()),
            PacketBody::EditEvent(p) => Some(p.sender_id.as_str()),
            PacketBody::DeleteTombstone(p) => Some(p.sender_id.as_str()),
            PacketBody::RoomPin(p) => Some(p.admin_id.as_str()),
            PacketBody::Ack(p) => Some(p.sender_id.as_str()),
            PacketBody::KeyRotation(p) => Some(p.admin_id.as_str()),
            PacketBody::KeyRequest(p) => Some(p.requester_id.as_str()),
            PacketBody::KeyGrant(p) => Some(p.admin_id.as_str()),
            PacketBody::BanEvent(p) => Some(p.admin_id.as_str()),
            PacketBody::AdminUpdate(p) => Some(p.admin_id.as_str()),
            PacketBody::ProfileUpdate(p) => Some(p.sender_id.as_str()),
            PacketBody::Typing(p) => Some(p.sender_id.as_str()),
            PacketBody::VoiceNote(p) => Some(p.sender_id.as_str()),
            _ => None,
        }
    }
}

pub fn encode_packet(packet: &VersionedPacket) -> P2pResult<Vec<u8>> {
    packet.validate()?;
    postcard::to_allocvec(packet).map_err(|e| P2pError::Codec(format!("postcard encode: {e}")))
}

pub fn encode_gossip_packet(packet: &VersionedPacket) -> P2pResult<Vec<u8>> {
    let bytes = encode_packet(packet)?;
    if bytes.len() > MAX_GOSSIP_PACKET_BYTES {
        return Err(P2pError::PolicyBlocked(format!(
            "gossip packet exceeds {} byte limit ({} bytes)",
            MAX_GOSSIP_PACKET_BYTES,
            bytes.len()
        )));
    }
    Ok(bytes)
}

pub fn decode_packet(raw: &[u8], max_bytes: usize) -> P2pResult<VersionedPacket> {
    if raw.len() > max_bytes {
        return Err(P2pError::PolicyBlocked(format!(
            "incoming packet exceeds {} byte limit ({} bytes)",
            max_bytes,
            raw.len()
        )));
    }
    let packet: VersionedPacket =
        postcard::from_bytes(raw).map_err(|e| P2pError::Codec(format!("postcard decode: {e}")))?;
    packet.validate()?;
    Ok(packet)
}

pub fn compute_catalog_snapshot_hash(
    room_id: &str,
    snapshot_hlc: &HlcTimestamp,
    items: &[CatalogSummaryItem],
) -> P2pResult<String> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"asrx-catalog-snapshot-v1:");
    hasher.update(room_id.as_bytes());
    hasher.update(b":");
    hasher.update(snapshot_hlc.to_canonical().as_bytes());
    let encoded =
        postcard::to_allocvec(items).map_err(|e| P2pError::Codec(format!("snapshot hash: {e}")))?;
    hasher.update(&encoded);
    Ok(hasher.finalize().to_hex().to_string())
}
