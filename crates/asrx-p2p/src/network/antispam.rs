//! Anti-spam guard (64 KiB cap, slow_mode rate limiter, char cap, local ban list,
//! newcomer <24h BLAKE3 micro-PoW) and shared BLAKE3 PoW solver/verifier.

use std::collections::{HashMap, HashSet};

use crate::error::{P2pError, P2pResult};
use crate::hlc::HlcTimestamp;
use crate::network::protocol::{MessagePacket, NetRoomType, MAX_GOSSIP_PACKET_BYTES};

/// Maximum clock skew allowed into the future before dropping a packet (5 minutes).
pub const MAX_FUTURE_HLC_DRIFT_MS: u64 = 5 * 60 * 1000;

/// Duration during which a peer in a public `Group` room is considered a newcomer (24 hours).
pub const NEWCOMER_WINDOW_SECS: i64 = 24 * 60 * 60;

/// Default BLAKE3 leading-zero-bit difficulty for newcomer micro-PoW (~0.3-0.5s CPU on desktop).
pub const DEFAULT_NEWCOMER_MICRO_POW_BITS: u8 = 18;

/// Drops any packet whose HLC wall clock lies more than 5 minutes in the future.
pub fn validate_hlc_not_future(hlc: &HlcTimestamp, now_ms: u64) -> P2pResult<()> {
    if hlc.wall_ms > now_ms.saturating_add(MAX_FUTURE_HLC_DRIFT_MS) {
        return Err(P2pError::PolicyBlocked(format!(
            "packet HLC {} exceeds +5 min future drift limit (now={now_ms})",
            hlc.wall_ms
        )));
    }
    Ok(())
}

/// Configurable anti-spam policy enforced BEFORE database write and gossip relay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AntiSpamPolicy {
    pub room_type: NetRoomType,
    pub slow_mode_sec: u32,
    pub max_msg_chars: usize,
    pub newcomer_micro_pow_bits: u8,
    pub max_packet_bytes: usize,
}

impl AntiSpamPolicy {
    pub fn public_group_default() -> Self {
        Self {
            room_type: NetRoomType::Group,
            slow_mode_sec: 600,
            max_msg_chars: 500,
            newcomer_micro_pow_bits: DEFAULT_NEWCOMER_MICRO_POW_BITS,
            max_packet_bytes: MAX_GOSSIP_PACKET_BYTES,
        }
    }
}

/// Stateful per-room anti-spam enforcer (packet cap, local ban list, slow_mode, char cap, newcomer micro-PoW).
#[derive(Debug, Clone)]
pub struct RoomAntiSpamGuard {
    pub policy: AntiSpamPolicy,
    pub local_ban_list: HashSet<String>,
    peer_first_seen: HashMap<String, i64>,
    peer_last_message: HashMap<String, i64>,
}

impl RoomAntiSpamGuard {
    pub fn new(policy: AntiSpamPolicy) -> Self {
        Self {
            policy,
            local_ban_list: HashSet::new(),
            peer_first_seen: HashMap::new(),
            peer_last_message: HashMap::new(),
        }
    }

    pub fn ban_local(&mut self, peer_id: &str) {
        self.local_ban_list.insert(peer_id.to_ascii_lowercase());
    }

    pub fn record_peer_first_seen(&mut self, peer_id: &str, seen_ts: i64) {
        let key = peer_id.to_ascii_lowercase();
        self.peer_first_seen
            .entry(key)
            .and_modify(|ts| {
                if seen_ts < *ts {
                    *ts = seen_ts;
                }
            })
            .or_insert(seen_ts);
    }

    pub fn is_newcomer(&self, peer_id: &str, now_secs: i64) -> bool {
        match self.peer_first_seen.get(&peer_id.to_ascii_lowercase()) {
            Some(first) => now_secs.saturating_sub(*first) < NEWCOMER_WINDOW_SECS,
            None => true,
        }
    }

    /// Validates an incoming `MessagePacket` BEFORE DB write or gossip relay.
    pub fn check_incoming_message(
        &mut self,
        msg: &MessagePacket,
        raw_packet_bytes: usize,
        now_ms: u64,
    ) -> P2pResult<()> {
        if raw_packet_bytes > self.policy.max_packet_bytes {
            return Err(P2pError::PolicyBlocked(format!(
                "gossip packet {} exceeds {} byte cap",
                raw_packet_bytes, self.policy.max_packet_bytes
            )));
        }
        validate_hlc_not_future(&msg.hlc_timestamp, now_ms)?;

        let peer = msg.sender_id.to_ascii_lowercase();
        if self.local_ban_list.contains(&peer) {
            return Err(P2pError::PolicyBlocked("sender is in local ban_list".into()));
        }
        if self.policy.max_msg_chars > 0 && msg.content.chars().count() > self.policy.max_msg_chars {
            return Err(P2pError::PolicyBlocked(format!(
                "message exceeds slow_mode char limit ({} > {})",
                msg.content.chars().count(),
                self.policy.max_msg_chars
            )));
        }

        let now_secs = (now_ms / 1000) as i64;
        if self.policy.slow_mode_sec > 0 {
            if let Some(&last_ts) = self.peer_last_message.get(&peer) {
                let elapsed = now_secs.saturating_sub(last_ts);
                if elapsed < self.policy.slow_mode_sec as i64 {
                    return Err(P2pError::PolicyBlocked(format!(
                        "slow_mode rate limit hit ({elapsed}s < {}s)",
                        self.policy.slow_mode_sec
                    )));
                }
            }
        }

        if self.policy.room_type == NetRoomType::Group
            && self.policy.newcomer_micro_pow_bits > 0
            && self.is_newcomer(&peer, now_secs)
        {
            let nonce = msg.pow_nonce.ok_or_else(|| {
                P2pError::PolicyBlocked(
                    "newcomer (<24h) message in public Group requires micro-PoW".into(),
                )
            })?;
            let challenge = message_micro_pow_input(msg);
            if !verify_blake3_pow(&challenge, nonce, self.policy.newcomer_micro_pow_bits) {
                return Err(P2pError::PolicyBlocked(
                    "invalid newcomer micro-PoW nonce".into(),
                ));
            }
        }

        self.record_peer_first_seen(&peer, now_secs);
        self.peer_last_message.insert(peer, now_secs);
        Ok(())
    }
}

/// Computes canonical BLAKE3 PoW challenge input for a public `Group` message.
pub fn message_micro_pow_input(msg: &MessagePacket) -> Vec<u8> {
    let mut buf = Vec::with_capacity(msg.id.len() + msg.chat_id.len() + msg.sender_id.len() + 64);
    buf.extend_from_slice(b"asrx-micro-pow-v1:");
    buf.extend_from_slice(msg.chat_id.as_bytes());
    buf.push(b':');
    buf.extend_from_slice(msg.sender_id.as_bytes());
    buf.push(b':');
    buf.extend_from_slice(msg.id.as_bytes());
    buf.push(b':');
    buf.extend_from_slice(msg.content.as_bytes());
    buf
}

/// Solves a BLAKE3 leading-zero-bit Proof-of-Work challenge deterministically.
pub fn solve_blake3_pow(input: &[u8], difficulty_bits: u8) -> P2pResult<u64> {
    if difficulty_bits > 40 {
        return Err(P2pError::InvalidInput(format!(
            "PoW difficulty {difficulty_bits} exceeds safe cap (40)"
        )));
    }
    for nonce in 0..u64::MAX {
        if verify_blake3_pow(input, nonce, difficulty_bits) {
            return Ok(nonce);
        }
    }
    Err(P2pError::Crypto("PoW search exhausted".into()))
}

/// Verifies that `BLAKE3(input || nonce_le)` has at least `difficulty_bits` leading zero bits.
pub fn verify_blake3_pow(input: &[u8], nonce: u64, difficulty_bits: u8) -> bool {
    let mut hasher = blake3::Hasher::new();
    hasher.update(input);
    hasher.update(&nonce.to_le_bytes());
    let digest = hasher.finalize();
    leading_zero_bits(digest.as_bytes()) >= difficulty_bits as u32
}

fn leading_zero_bits(bytes: &[u8]) -> u32 {
    let mut total = 0u32;
    for &b in bytes {
        if b == 0 {
            total += 8;
        } else {
            total += b.leading_zeros();
            break;
        }
    }
    total
}
