//! Compact E2EE text envelope (`XChaCha20Poly1305`), rich `ContactTicket` (`asrx-contact://v1/`),
//! and `InviteTicketV2` (`asrx-invite://v2/` carrying room key + relay URL hints) for family chat.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::error::{P2pError, P2pResult};
use crate::network::protocol::NetRoomType;
use crate::types::RoomType;
use crate::network::security::{
    decrypt_room_payload, encrypt_room_payload, EncryptedRoomPayload, InviteTicket,
};

pub const E2EE_ENVELOPE_PREFIX: &str = "asrx-e2ee:v1:";
pub const INVITE_V2_PREFIX: &str = "asrx-invite://v2/";
pub const CONTACT_PREFIX: &str = "asrx-contact://v1/";
pub const SMALL_PRIVATE_MAX_PEERS: usize = 12;

/// Strict policy helper: typing indicator and voice notes are allowed ONLY inside
/// 1-on-1 DMs or small private invite rooms (never in geo, catalog, or public channels).
pub fn is_small_private_room(room_id: &str, room_type: RoomType, member_count: usize) -> bool {
    let lower = room_id.trim().to_ascii_lowercase();
    if lower.starts_with("geo:") || lower.starts_with("catalog:") || lower.starts_with("pub:") {
        return false;
    }
    match room_type {
        RoomType::Direct1to1 => true,
        RoomType::PrivateGroup => member_count <= SMALL_PRIVATE_MAX_PEERS,
        RoomType::PublicChannel | RoomType::CatalogRoom => false,
    }
}

pub fn encrypt_text_envelope(
    room_key: &[u8; 32],
    room_id: &str,
    key_epoch: u64,
    plaintext: &str,
) -> P2pResult<String> {
    if plaintext.starts_with(E2EE_ENVELOPE_PREFIX) {
        return Ok(plaintext.to_string());
    }
    let payload = encrypt_room_payload(room_key, room_id, key_epoch, plaintext.as_bytes())?;
    let raw = postcard::to_allocvec(&payload)
        .map_err(|e| P2pError::Codec(format!("e2ee envelope encode: {e}")))?;
    Ok(format!("{E2EE_ENVELOPE_PREFIX}{}", URL_SAFE_NO_PAD.encode(raw)))
}

pub fn decrypt_text_envelope(
    room_key: &[u8; 32],
    room_id: &str,
    content: &str,
) -> P2pResult<String> {
    let Some(b64) = content.strip_prefix(E2EE_ENVELOPE_PREFIX) else {
        return Ok(content.to_string());
    };
    let bytes = URL_SAFE_NO_PAD
        .decode(b64.trim())
        .map_err(|e| P2pError::Codec(format!("e2ee base64: {e}")))?;
    let payload: EncryptedRoomPayload = postcard::from_bytes(&bytes)
        .map_err(|e| P2pError::Codec(format!("e2ee envelope decode: {e}")))?;
    let plain = decrypt_room_payload(room_key, room_id, &payload)?;
    String::from_utf8(plain).map_err(|e| P2pError::Codec(format!("e2ee utf8: {e}")))
}

pub fn derive_key_from_invite_secret(secret: &[u8; 32], room_id: &str) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(b"asrx-room-key-from-invite-v1:");
    h.update(room_id.as_bytes());
    h.update(secret);
    *h.finalize().as_bytes()
}

/// Shareable 1-click family contact link (`asrx-contact://v1/...`) with relay hint & shared DM key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactTicket {
    pub endpoint_id: String,
    pub display_name: String,
    pub relay_url: Option<String>,
    pub direct_addrs: Vec<String>,
    pub shared_dm_secret: [u8; 32],
}

impl ContactTicket {
    pub fn generate(
        endpoint_id: impl Into<String>,
        display_name: impl Into<String>,
        relay_url: Option<String>,
        direct_addrs: Vec<String>,
    ) -> P2pResult<Self> {
        let mut shared_dm_secret = [0u8; 32];
        getrandom::getrandom(&mut shared_dm_secret)
            .map_err(|e| P2pError::Crypto(format!("contact secret CSPRNG failed: {e}")))?;
        Ok(Self {
            endpoint_id: endpoint_id.into(),
            display_name: display_name.into().chars().take(40).collect(),
            relay_url: relay_url.filter(|s| !s.trim().is_empty()),
            direct_addrs,
            shared_dm_secret,
        })
    }

    pub fn encode_string(&self) -> P2pResult<String> {
        let raw = postcard::to_allocvec(self)
            .map_err(|e| P2pError::Codec(format!("contact encode: {e}")))?;
        Ok(format!("{CONTACT_PREFIX}{}", URL_SAFE_NO_PAD.encode(raw)))
    }

    pub fn decode_string(raw: &str) -> P2pResult<Self> {
        let b64 = raw
            .trim()
            .strip_prefix(CONTACT_PREFIX)
            .ok_or_else(|| P2pError::InvalidInput("missing asrx-contact://v1/ prefix".into()))?;
        let bytes = URL_SAFE_NO_PAD
            .decode(b64)
            .map_err(|e| P2pError::InvalidInput(format!("invalid contact base64: {e}")))?;
        let ticket: Self = postcard::from_bytes(&bytes)
            .map_err(|e| P2pError::Codec(format!("invalid contact payload: {e}")))?;
        if ticket.endpoint_id.trim().is_empty() {
            return Err(P2pError::InvalidInput("empty endpoint_id in contact ticket".into()));
        }
        Ok(ticket)
    }
}

/// Upgraded invite ticket (`asrx-invite://v2/...`) carrying exact room key + relay URL hints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteTicketV2 {
    pub room_id: String,
    pub room_type: NetRoomType,
    pub bootstrap_peers: Vec<String>,
    pub relay_urls: Vec<String>,
    pub direct_addrs: Vec<String>,
    pub room_key: [u8; 32],
    pub key_epoch: u64,
    pub admin_ids: Vec<String>,
}

impl InviteTicketV2 {
    pub fn encode_string(&self) -> P2pResult<String> {
        let raw = postcard::to_allocvec(self)
            .map_err(|e| P2pError::Codec(format!("invite v2 encode: {e}")))?;
        Ok(format!("{INVITE_V2_PREFIX}{}", URL_SAFE_NO_PAD.encode(raw)))
    }

    pub fn decode_any(raw: &str) -> P2pResult<Self> {
        let trimmed = raw.trim();
        if let Some(b64) = trimmed.strip_prefix(INVITE_V2_PREFIX) {
            let bytes = URL_SAFE_NO_PAD
                .decode(b64)
                .map_err(|e| P2pError::InvalidInput(format!("invalid invite v2 base64: {e}")))?;
            return postcard::from_bytes(&bytes)
                .map_err(|e| P2pError::Codec(format!("invalid invite v2 payload: {e}")));
        }
        let legacy = InviteTicket::decode_string(trimmed)?;
        let derived_key = derive_key_from_invite_secret(&legacy.invite_secret, &legacy.room_id);
        Ok(Self {
            room_id: legacy.room_id,
            room_type: legacy.room_type,
            bootstrap_peers: legacy.bootstrap_peers,
            relay_urls: Vec::new(),
            direct_addrs: Vec::new(),
            room_key: derived_key,
            key_epoch: legacy.key_epoch.max(1),
            admin_ids: legacy.admin_ids,
        })
    }
}
