//! `FileTicket`, resumable `ChunkBitmap`, Tit-for-Tat upload queue prioritization,
//! and `ChunkChallenge` / `ChunkProof` verification.

use std::collections::{HashMap, VecDeque};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::crypto::blake3_hex;
use crate::error::{P2pError, P2pResult};
use crate::network::identity::verify_peer_signature;
use crate::network::protocol::{
    ChunkChallengePacket, ChunkProofPacket, MAX_ATTACHMENT_THUMB_BYTES,
};

/// Default chunk size for direct BLAKE3 chunked QUIC transfers (256 KiB).
pub const DEFAULT_FILE_CHUNK_SIZE: u32 = 256 * 1024;

/// Throttled upload cap (KiB/s) applied to freeriders pushed to the back of the upload queue.
pub const FREERIDER_UPLOAD_CAP_KIB_S: u32 = 32;

const FILE_TICKET_PREFIX: &str = "asrx-file://v1/";

/// Mandatory community assets automatically seeded by every eligible node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MandatorySeedAssetKind {
    TorrentsIndexDbZst,
    OfficialCatalogMetadata,
    LatestAppRelease,
}

/// Shareable direct-exchange file ticket carrying BLAKE3 root hash, chunk size, seeders,
/// and optional preview thumbnail strictly bounded to `<= 5 KB`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileTicket {
    pub file_blake3: String,
    pub file_name: String,
    pub total_size: u64,
    pub chunk_size: u32,
    pub seeder_peers: Vec<String>,
    pub thumbnail_bytes: Option<Vec<u8>>,
}

impl FileTicket {
    pub fn validate(&self) -> P2pResult<()> {
        if self.file_blake3.len() != 64 {
            return Err(P2pError::InvalidInput(
                "FileTicket requires 64-hex BLAKE3 hash".into(),
            ));
        }
        if self.chunk_size == 0 || self.chunk_size > DEFAULT_FILE_CHUNK_SIZE * 2 {
            return Err(P2pError::InvalidInput("invalid FileTicket chunk_size".into()));
        }
        if let Some(thumb) = &self.thumbnail_bytes {
            if thumb.len() > MAX_ATTACHMENT_THUMB_BYTES {
                return Err(P2pError::PolicyBlocked(format!(
                    "FileTicket preview thumbnail exceeds {} bytes ({} bytes)",
                    MAX_ATTACHMENT_THUMB_BYTES,
                    thumb.len()
                )));
            }
        }
        Ok(())
    }

    pub fn total_chunks(&self) -> u32 {
        if self.total_size == 0 {
            return 0;
        }
        self.total_size.div_ceil(self.chunk_size as u64) as u32
    }

    pub fn encode_string(&self) -> P2pResult<String> {
        self.validate()?;
        let raw = postcard::to_allocvec(self)
            .map_err(|e| P2pError::Codec(format!("FileTicket encode: {e}")))?;
        Ok(format!("{FILE_TICKET_PREFIX}{}", URL_SAFE_NO_PAD.encode(raw)))
    }

    pub fn decode_string(raw: &str) -> P2pResult<Self> {
        let b64 = raw
            .trim()
            .strip_prefix(FILE_TICKET_PREFIX)
            .ok_or_else(|| P2pError::InvalidInput("missing asrx-file://v1/ prefix".into()))?;
        let bytes = URL_SAFE_NO_PAD
            .decode(b64)
            .map_err(|e| P2pError::InvalidInput(format!("invalid FileTicket base64: {e}")))?;
        let ticket: Self = postcard::from_bytes(&bytes)
            .map_err(|e| P2pError::Codec(format!("invalid FileTicket payload: {e}")))?;
        ticket.validate()?;
        Ok(ticket)
    }
}

/// Compact chunk completion bitmap persisted in `attachments.chunk_bitmap` for resumable downloads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkBitmap {
    pub total_chunks: u32,
    pub bytes: Vec<u8>,
}

impl ChunkBitmap {
    pub fn new(total_chunks: u32) -> Self {
        let len = (total_chunks as usize).div_ceil(8);
        Self {
            total_chunks,
            bytes: vec![0u8; len],
        }
    }

    pub fn from_bytes(total_chunks: u32, mut bytes: Vec<u8>) -> Self {
        let expected_len = (total_chunks as usize).div_ceil(8);
        bytes.resize(expected_len, 0);
        Self {
            total_chunks,
            bytes,
        }
    }

    pub fn mark_received(&mut self, chunk_index: u32) {
        if chunk_index >= self.total_chunks {
            return;
        }
        let byte_idx = (chunk_index / 8) as usize;
        let bit_idx = chunk_index % 8;
        if let Some(slot) = self.bytes.get_mut(byte_idx) {
            *slot |= 1u8 << bit_idx;
        }
    }

    pub fn has_chunk(&self, chunk_index: u32) -> bool {
        if chunk_index >= self.total_chunks {
            return false;
        }
        let byte_idx = (chunk_index / 8) as usize;
        let bit_idx = chunk_index % 8;
        self.bytes
            .get(byte_idx)
            .map(|b| (b & (1u8 << bit_idx)) != 0)
            .unwrap_or(false)
    }

    pub fn missing_chunks(&self) -> Vec<u32> {
        (0..self.total_chunks)
            .filter(|&idx| !self.has_chunk(idx))
            .collect()
    }

    pub fn received_count(&self) -> u32 {
        (0..self.total_chunks)
            .filter(|&idx| self.has_chunk(idx))
            .count() as u32
    }

    pub fn is_complete(&self) -> bool {
        self.received_count() == self.total_chunks
    }
}

/// Upload priority assigned by [`TitForTatScheduler`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum UploadPriority {
    ContributorHigh = 0,
    NeutralNormal = 1,
    FreeriderLow = 2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerSeedingStats {
    pub proofs_passed: u32,
    pub proofs_failed: u32,
    pub bytes_uploaded_by_peer: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadQueueTicket {
    pub peer_id: String,
    pub file_blake3: String,
    pub chunk_index: u32,
    pub priority: UploadPriority,
    pub rate_limit_kib_s: u32,
}

/// Tit-for-Tat upload queue prioritizer & `ChunkChallenge` reputation tracker.
#[derive(Debug, Default, Clone)]
pub struct TitForTatScheduler {
    stats: HashMap<String, PeerSeedingStats>,
    high_queue: VecDeque<UploadQueueTicket>,
    normal_queue: VecDeque<UploadQueueTicket>,
    freerider_queue: VecDeque<UploadQueueTicket>,
}

impl TitForTatScheduler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_proof_passed(&mut self, peer_id: &str) {
        let entry = self
            .stats
            .entry(peer_id.to_ascii_lowercase())
            .or_insert(PeerSeedingStats {
                proofs_passed: 0,
                proofs_failed: 0,
                bytes_uploaded_by_peer: 0,
            });
        entry.proofs_passed = entry.proofs_passed.saturating_add(1);
    }

    pub fn record_proof_failed(&mut self, peer_id: &str) {
        let entry = self
            .stats
            .entry(peer_id.to_ascii_lowercase())
            .or_insert(PeerSeedingStats {
                proofs_passed: 0,
                proofs_failed: 0,
                bytes_uploaded_by_peer: 0,
            });
        entry.proofs_failed = entry.proofs_failed.saturating_add(1);
    }

    pub fn classify_peer(&self, peer_id: &str) -> UploadPriority {
        match self.stats.get(&peer_id.to_ascii_lowercase()) {
            Some(s) if s.proofs_passed > s.proofs_failed => UploadPriority::ContributorHigh,
            Some(s) if s.proofs_failed > s.proofs_passed => UploadPriority::FreeriderLow,
            _ => UploadPriority::NeutralNormal,
        }
    }

    pub fn enqueue_upload(
        &mut self,
        peer_id: &str,
        file_blake3: impl Into<String>,
        chunk_index: u32,
        normal_cap_kib_s: u32,
    ) -> UploadQueueTicket {
        let priority = self.classify_peer(peer_id);
        let rate_limit_kib_s = match priority {
            UploadPriority::FreeriderLow => {
                if normal_cap_kib_s == 0 {
                    FREERIDER_UPLOAD_CAP_KIB_S
                } else {
                    normal_cap_kib_s.min(FREERIDER_UPLOAD_CAP_KIB_S)
                }
            }
            _ => normal_cap_kib_s,
        };
        let ticket = UploadQueueTicket {
            peer_id: peer_id.to_ascii_lowercase(),
            file_blake3: file_blake3.into(),
            chunk_index,
            priority,
            rate_limit_kib_s,
        };
        match priority {
            UploadPriority::ContributorHigh => self.high_queue.push_back(ticket.clone()),
            UploadPriority::NeutralNormal => self.normal_queue.push_back(ticket.clone()),
            UploadPriority::FreeriderLow => self.freerider_queue.push_back(ticket.clone()),
        }
        ticket
    }

    pub fn next_upload(&mut self) -> Option<UploadQueueTicket> {
        self.high_queue
            .pop_front()
            .or_else(|| self.normal_queue.pop_front())
            .or_else(|| self.freerider_queue.pop_front())
    }
}

pub fn build_chunk_challenge(
    asset_blake3_hash: impl Into<String>,
    chunk_index: u32,
) -> P2pResult<ChunkChallengePacket> {
    let mut nonce = [0u8; 16];
    getrandom::getrandom(&mut nonce)
        .map_err(|e| P2pError::Crypto(format!("challenge nonce CSPRNG failed: {e}")))?;
    let challenge_id = blake3_hex(&nonce)[..24].to_string();
    Ok(ChunkChallengePacket {
        challenge_id,
        asset_blake3_hash: asset_blake3_hash.into(),
        chunk_index,
        nonce,
    })
}

pub fn verify_chunk_proof(
    challenge: &ChunkChallengePacket,
    proof: &ChunkProofPacket,
    expected_chunk_blake3: &str,
) -> P2pResult<()> {
    if proof.challenge_id != challenge.challenge_id
        || proof.asset_blake3_hash != challenge.asset_blake3_hash
        || proof.chunk_index != challenge.chunk_index
    {
        return Err(P2pError::InvalidInput("ChunkProof does not match challenge".into()));
    }
    if !proof.chunk_blake3_hash.eq_ignore_ascii_case(expected_chunk_blake3) {
        return Err(P2pError::Crypto("ChunkProof chunk BLAKE3 hash mismatch".into()));
    }
    let sign_payload = chunk_proof_signing_bytes(
        &challenge.challenge_id,
        &challenge.asset_blake3_hash,
        challenge.chunk_index,
        &proof.chunk_blake3_hash,
        &challenge.nonce,
    );
    verify_peer_signature(&proof.responder_id, &sign_payload, &proof.signature)
}

pub(crate) fn chunk_proof_signing_bytes(
    challenge_id: &str,
    asset_blake3: &str,
    chunk_index: u32,
    chunk_blake3: &str,
    nonce: &[u8; 16],
) -> Vec<u8> {
    let mut out = format!(
        "asrx-chunk-proof-v1:{challenge_id}:{asset_blake3}:{chunk_index}:{chunk_blake3}:"
    )
    .into_bytes();
    out.extend_from_slice(nonce);
    out
}
