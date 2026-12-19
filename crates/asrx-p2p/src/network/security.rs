//! Room payload encryption (XChaCha20Poly1305 + key_epoch AAD), shareable invite tickets,
//! and multi-admin cryptographic membership (key rotation on ban, `KeyRequest`/`KeyGrant`, `AdminUpdate`).

use std::collections::HashSet;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};

use crate::error::{P2pError, P2pResult};
use crate::network::identity::{verify_peer_signature, IdentityVault};
use crate::network::protocol::{
    AdminUpdatePacket, BanEventPacket, KeyGrantPacket, KeyRequestPacket, KeyRotationPacket,
    NetRoomType,
};

pub use crate::network::antispam::{
    message_micro_pow_input, solve_blake3_pow, validate_hlc_not_future, verify_blake3_pow,
    AntiSpamPolicy, RoomAntiSpamGuard, DEFAULT_NEWCOMER_MICRO_POW_BITS, MAX_FUTURE_HLC_DRIFT_MS,
    NEWCOMER_WINDOW_SECS,
};

const INVITE_PREFIX: &str = "asrx-invite://v1/";

/// Encrypted message payload bundle using random 24-byte nonce and `(room_id, key_epoch)` AAD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedRoomPayload {
    pub key_epoch: u64,
    pub nonce: [u8; 24],
    pub ciphertext: Vec<u8>,
}

/// Encrypts room message bytes with `XChaCha20Poly1305` (random 24-byte nonce + `key_epoch` AAD).
pub fn encrypt_room_payload(
    room_key: &[u8; 32],
    room_id: &str,
    key_epoch: u64,
    plaintext: &[u8],
) -> P2pResult<EncryptedRoomPayload> {
    let mut nonce_bytes = [0u8; 24];
    getrandom::getrandom(&mut nonce_bytes)
        .map_err(|e| P2pError::Crypto(format!("XChaCha nonce CSPRNG failed: {e}")))?;
    let cipher = XChaCha20Poly1305::new(room_key.into());
    let aad = payload_aad(room_id, key_epoch);
    let ciphertext = cipher
        .encrypt(
            XNonce::from_slice(&nonce_bytes),
            Payload {
                msg: plaintext,
                aad: &aad,
            },
        )
        .map_err(|e| P2pError::Crypto(format!("room payload encrypt failed: {e}")))?;
    Ok(EncryptedRoomPayload {
        key_epoch,
        nonce: nonce_bytes,
        ciphertext,
    })
}

/// Decrypts room message bytes verifying `(room_id, key_epoch)` AAD.
pub fn decrypt_room_payload(
    room_key: &[u8; 32],
    room_id: &str,
    payload: &EncryptedRoomPayload,
) -> P2pResult<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new(room_key.into());
    let aad = payload_aad(room_id, payload.key_epoch);
    cipher
        .decrypt(
            XNonce::from_slice(&payload.nonce),
            Payload {
                msg: &payload.ciphertext,
                aad: &aad,
            },
        )
        .map_err(|_| P2pError::Crypto("room payload authentication failed".into()))
}

/// Shareable room invitation ticket (`room_id + bootstrap_peers + invite_secret`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteTicket {
    pub room_id: String,
    pub room_type: NetRoomType,
    pub bootstrap_peers: Vec<String>,
    pub invite_secret: [u8; 32],
    pub key_epoch: u64,
    pub admin_ids: Vec<String>,
}

impl InviteTicket {
    pub fn generate(
        room_id: impl Into<String>,
        room_type: NetRoomType,
        bootstrap_peers: Vec<String>,
        key_epoch: u64,
        admin_ids: Vec<String>,
    ) -> P2pResult<Self> {
        let mut invite_secret = [0u8; 32];
        getrandom::getrandom(&mut invite_secret)
            .map_err(|e| P2pError::Crypto(format!("invite secret CSPRNG failed: {e}")))?;
        Ok(Self {
            room_id: room_id.into(),
            room_type,
            bootstrap_peers,
            invite_secret,
            key_epoch,
            admin_ids,
        })
    }

    pub fn encode_string(&self) -> P2pResult<String> {
        let raw = postcard::to_allocvec(self)
            .map_err(|e| P2pError::Codec(format!("invite encode: {e}")))?;
        Ok(format!("{INVITE_PREFIX}{}", URL_SAFE_NO_PAD.encode(raw)))
    }

    pub fn decode_string(raw: &str) -> P2pResult<Self> {
        let b64 = raw
            .trim()
            .strip_prefix(INVITE_PREFIX)
            .ok_or_else(|| P2pError::InvalidInput("missing asrx-invite://v1/ prefix".into()))?;
        let bytes = URL_SAFE_NO_PAD
            .decode(b64)
            .map_err(|e| P2pError::InvalidInput(format!("invalid invite base64: {e}")))?;
        postcard::from_bytes(&bytes)
            .map_err(|e| P2pError::Codec(format!("invalid invite payload: {e}")))
    }
}

/// Multi-admin room cryptographic membership, ban enforcement, and epoch key-rotation manager.
#[derive(Debug, Clone)]
pub struct RoomSecurityState {
    pub room_id: String,
    pub room_type: NetRoomType,
    pub current_epoch: u64,
    pub current_room_key: [u8; 32],
    pub invite_secret: [u8; 32],
    pub admin_ids: Vec<String>,
    pub ban_list: HashSet<String>,
}

impl RoomSecurityState {
    pub fn new(
        room_id: impl Into<String>,
        room_type: NetRoomType,
        initial_admins: Vec<String>,
    ) -> P2pResult<Self> {
        if initial_admins.is_empty() {
            return Err(P2pError::InvalidInput(
                "room requires at least one initial admin".into(),
            ));
        }
        let mut current_room_key = [0u8; 32];
        let mut invite_secret = [0u8; 32];
        getrandom::getrandom(&mut current_room_key)
            .map_err(|e| P2pError::Crypto(format!("room key CSPRNG failed: {e}")))?;
        getrandom::getrandom(&mut invite_secret)
            .map_err(|e| P2pError::Crypto(format!("invite secret CSPRNG failed: {e}")))?;
        Ok(Self {
            room_id: room_id.into(),
            room_type,
            current_epoch: 1,
            current_room_key,
            invite_secret,
            admin_ids: initial_admins,
            ban_list: HashSet::new(),
        })
    }

    pub fn is_admin(&self, peer_id: &str) -> bool {
        self.admin_ids
            .iter()
            .any(|id| id.eq_ignore_ascii_case(peer_id))
    }

    pub fn is_banned(&self, peer_id: &str) -> bool {
        self.ban_list.contains(&peer_id.to_ascii_lowercase())
    }

    /// Bans a peer, rotates the room key to `current_epoch + 1`, and returns signed
    /// `BanEventPacket` + `KeyRotationPacket`.
    pub fn ban_and_rotate_key(
        &mut self,
        admin: &IdentityVault,
        target_peer_id: &str,
        reason: impl Into<String>,
    ) -> P2pResult<(BanEventPacket, KeyRotationPacket)> {
        let admin_id = admin.endpoint_id_hex();
        if !self.is_admin(&admin_id) {
            return Err(P2pError::PolicyBlocked(
                "only room admins may ban peers and rotate keys".into(),
            ));
        }
        let target_norm = target_peer_id.trim().to_ascii_lowercase();
        self.ban_list.insert(target_norm.clone());
        self.admin_ids.retain(|id| !id.eq_ignore_ascii_case(&target_norm));

        let mut next_key = [0u8; 32];
        getrandom::getrandom(&mut next_key)
            .map_err(|e| P2pError::Crypto(format!("rotation key CSPRNG failed: {e}")))?;
        let next_epoch = self.current_epoch.saturating_add(1);
        let reason_str = reason.into();

        let ban_sign_bytes = ban_signing_payload(&self.room_id, &target_norm, &reason_str);
        let ban_pkt = BanEventPacket {
            room_id: self.room_id.clone(),
            target_peer_id: target_norm,
            reason: reason_str,
            admin_id: admin_id.clone(),
            admin_signature: admin.sign_bytes(&ban_sign_bytes),
        };

        let wrapped = wrap_key_with_secret(&self.invite_secret, &self.room_id, next_epoch, &next_key)?;
        let rot_sign_bytes = rotation_signing_payload(&self.room_id, next_epoch, &wrapped);
        let rot_pkt = KeyRotationPacket {
            room_id: self.room_id.clone(),
            new_epoch: next_epoch,
            encrypted_key: wrapped,
            admin_id,
            admin_signature: admin.sign_bytes(&rot_sign_bytes),
        };

        self.current_epoch = next_epoch;
        self.current_room_key = next_key;
        Ok((ban_pkt, rot_pkt))
    }

    pub fn build_key_request(room_id: &str, requester: &IdentityVault) -> KeyRequestPacket {
        let requester_id = requester.endpoint_id_hex();
        let msg = key_request_signing_payload(room_id, &requester_id);
        KeyRequestPacket {
            room_id: room_id.to_string(),
            requester_id,
            requester_signature: requester.sign_bytes(&msg),
        }
    }

    /// Any online admin validates `KeyRequestPacket`, checks `!is_banned`, and issues `KeyGrantPacket`.
    pub fn process_key_request(
        &self,
        admin: &IdentityVault,
        req: &KeyRequestPacket,
    ) -> P2pResult<KeyGrantPacket> {
        if req.room_id != self.room_id {
            return Err(P2pError::InvalidInput("key request room_id mismatch".into()));
        }
        let admin_id = admin.endpoint_id_hex();
        if !self.is_admin(&admin_id) {
            return Err(P2pError::PolicyBlocked(
                "local peer is not an admin of this room".into(),
            ));
        }
        let req_msg = key_request_signing_payload(&req.room_id, &req.requester_id);
        verify_peer_signature(&req.requester_id, &req_msg, &req.requester_signature)?;
        if self.is_banned(&req.requester_id) {
            return Err(P2pError::PolicyBlocked("banned peer denied KeyGrant".into()));
        }
        let pairwise_wrap = derive_grant_wrap_key(&self.invite_secret, &req.requester_id);
        let encrypted_key = wrap_key_with_secret(
            &pairwise_wrap,
            &self.room_id,
            self.current_epoch,
            &self.current_room_key,
        )?;
        let grant_msg = grant_signing_payload(
            &self.room_id,
            &req.requester_id,
            self.current_epoch,
            &encrypted_key,
        );
        Ok(KeyGrantPacket {
            room_id: self.room_id.clone(),
            target_peer_id: req.requester_id.clone(),
            epoch: self.current_epoch,
            encrypted_key,
            admin_id,
            admin_signature: admin.sign_bytes(&grant_msg),
        })
    }

    /// Member verifies an admin-signed `KeyGrantPacket` and installs the latest room epoch key.
    pub fn apply_key_grant(
        &mut self,
        local_peer_id: &str,
        grant: &KeyGrantPacket,
    ) -> P2pResult<[u8; 32]> {
        if grant.room_id != self.room_id {
            return Err(P2pError::InvalidInput("key grant room_id mismatch".into()));
        }
        if !grant.target_peer_id.eq_ignore_ascii_case(local_peer_id) {
            return Err(P2pError::PolicyBlocked(
                "key grant addressed to a different peer".into(),
            ));
        }
        if !self.is_admin(&grant.admin_id) {
            return Err(P2pError::PolicyBlocked(
                "key grant signer is not an authorized room admin".into(),
            ));
        }
        let grant_msg = grant_signing_payload(
            &grant.room_id,
            &grant.target_peer_id,
            grant.epoch,
            &grant.encrypted_key,
        );
        verify_peer_signature(&grant.admin_id, &grant_msg, &grant.admin_signature)?;
        if grant.epoch < self.current_epoch {
            return Err(P2pError::PolicyBlocked("stale key grant epoch rejected".into()));
        }
        let pairwise_wrap = derive_grant_wrap_key(&self.invite_secret, &grant.target_peer_id);
        let plain = unwrap_key_with_secret(
            &pairwise_wrap,
            &self.room_id,
            grant.epoch,
            &grant.encrypted_key,
        )?;
        self.current_epoch = grant.epoch;
        self.current_room_key = plain;
        Ok(plain)
    }

    pub fn apply_admin_update(&mut self, upd: &AdminUpdatePacket) -> P2pResult<()> {
        if upd.room_id != self.room_id {
            return Err(P2pError::InvalidInput("admin update room_id mismatch".into()));
        }
        if !self.is_admin(&upd.admin_id) {
            return Err(P2pError::PolicyBlocked(
                "admin update signer is not a room admin".into(),
            ));
        }
        let msg = admin_update_signing_payload(&upd.room_id, &upd.target_peer_id, upd.is_admin);
        verify_peer_signature(&upd.admin_id, &msg, &upd.admin_signature)?;
        if upd.is_admin {
            if !self.is_admin(&upd.target_peer_id) {
                self.admin_ids.push(upd.target_peer_id.to_ascii_lowercase());
            }
        } else {
            if self.admin_ids.len() <= 1 && self.is_admin(&upd.target_peer_id) {
                return Err(P2pError::PolicyBlocked(
                    "cannot remove the last remaining room admin".into(),
                ));
            }
            self.admin_ids
                .retain(|id| !id.eq_ignore_ascii_case(&upd.target_peer_id));
        }
        Ok(())
    }

    pub fn sign_admin_update(
        &self,
        admin: &IdentityVault,
        target_peer_id: &str,
        is_admin: bool,
    ) -> P2pResult<AdminUpdatePacket> {
        let admin_id = admin.endpoint_id_hex();
        if !self.is_admin(&admin_id) {
            return Err(P2pError::PolicyBlocked("caller is not a room admin".into()));
        }
        let target = target_peer_id.to_ascii_lowercase();
        let msg = admin_update_signing_payload(&self.room_id, &target, is_admin);
        Ok(AdminUpdatePacket {
            room_id: self.room_id.clone(),
            target_peer_id: target,
            is_admin,
            admin_id,
            admin_signature: admin.sign_bytes(&msg),
        })
    }
}

fn payload_aad(room_id: &str, key_epoch: u64) -> Vec<u8> {
    let mut aad = Vec::with_capacity(room_id.len() + 24);
    aad.extend_from_slice(b"asrx-msg-v1:");
    aad.extend_from_slice(room_id.as_bytes());
    aad.push(b':');
    aad.extend_from_slice(&key_epoch.to_le_bytes());
    aad
}

fn derive_grant_wrap_key(invite_secret: &[u8; 32], requester_id: &str) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new_keyed(invite_secret);
    hasher.update(b"asrx-key-grant-v1:");
    hasher.update(requester_id.to_ascii_lowercase().as_bytes());
    *hasher.finalize().as_bytes()
}

fn wrap_key_with_secret(
    wrap_secret: &[u8; 32],
    room_id: &str,
    epoch: u64,
    room_key: &[u8; 32],
) -> P2pResult<Vec<u8>> {
    let enc = encrypt_room_payload(wrap_secret, room_id, epoch, room_key)?;
    postcard::to_allocvec(&enc).map_err(|e| P2pError::Codec(format!("key wrap encode: {e}")))
}

pub(crate) fn unwrap_key_with_secret(
    wrap_secret: &[u8; 32],
    room_id: &str,
    expected_epoch: u64,
    wrapped: &[u8],
) -> P2pResult<[u8; 32]> {
    let enc: EncryptedRoomPayload =
        postcard::from_bytes(wrapped).map_err(|e| P2pError::Codec(format!("key wrap decode: {e}")))?;
    if enc.key_epoch != expected_epoch {
        return Err(P2pError::Crypto("wrapped key epoch mismatch".into()));
    }
    let plain = decrypt_room_payload(wrap_secret, room_id, &enc)?;
    if plain.len() != 32 {
        return Err(P2pError::Crypto("unwrapped room key length != 32".into()));
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&plain);
    Ok(out)
}

pub(crate) fn ban_signing_payload(room_id: &str, target: &str, reason: &str) -> Vec<u8> {
    format!("asrx-ban-v1:{room_id}:{target}:{reason}").into_bytes()
}

pub(crate) fn rotation_signing_payload(room_id: &str, epoch: u64, wrapped: &[u8]) -> Vec<u8> {
    let mut out = format!("asrx-keyrot-v1:{room_id}:{epoch}:").into_bytes();
    out.extend_from_slice(wrapped);
    out
}

fn key_request_signing_payload(room_id: &str, requester: &str) -> Vec<u8> {
    format!("asrx-keyreq-v1:{room_id}:{}", requester.to_ascii_lowercase()).into_bytes()
}

fn grant_signing_payload(room_id: &str, target: &str, epoch: u64, wrapped: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "asrx-keygrant-v1:{room_id}:{}:{epoch}:",
        target.to_ascii_lowercase()
    )
    .into_bytes();
    out.extend_from_slice(wrapped);
    out
}

fn admin_update_signing_payload(room_id: &str, target: &str, is_admin: bool) -> Vec<u8> {
    format!(
        "asrx-admin-v1:{room_id}:{}:{is_admin}",
        target.to_ascii_lowercase()
    )
    .into_bytes()
}
