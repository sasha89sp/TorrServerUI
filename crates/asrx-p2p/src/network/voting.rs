//! Decentralized `Catalog` community voting: mandatory BLAKE3 PoW (~2-5s CPU),
//! Web of Trust weights with cold-start anchor nodes & unknown-peer cap,
//! account-age penalty (<7 days), elevated `Software` thresholds, and emergency `ReportMalware` block.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::error::{P2pError, P2pResult};
use crate::network::protocol::{
    CatalogCategory, CatalogItemPacket, FreshTorrentMetaPacket, VoteEventPacket, VoteKind,
};
use crate::network::security::{solve_blake3_pow, verify_blake3_pow};

/// Default BLAKE3 leading-zero-bit difficulty for `VoteEvent` / `CatalogItem` / `FreshTorrentMeta`
/// (~2-5 s CPU on commodity desktop/mobile hardware).
pub const DEFAULT_CATALOG_POW_BITS: u8 = 21;

/// Accounts younger than 7 days receive a reduced voting weight to deter Sybil flooding.
pub const YOUNG_ACCOUNT_AGE_SECS: i64 = 7 * 24 * 60 * 60;

/// Tunable Web of Trust and threshold parameters for catalog moderation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VotingConfig {
    /// Required BLAKE3 PoW leading zero bits (production default = 21).
    pub pow_difficulty_bits: u8,
    /// Weight for a direct contact (1st circle).
    pub direct_contact_weight: f32,
    /// Weight for a 2nd-circle peer (friend of a direct contact).
    pub second_circle_weight: f32,
    /// Weight for an anchor node published in signed `DynamicConfig` (cold start).
    pub anchor_node_weight: f32,
    /// Weight for an unknown peer (strictly capped by `unknown_peer_total_cap`).
    pub unknown_peer_weight: f32,
    /// Maximum cumulative weight that ALL unknown peers combined may contribute to one item.
    pub unknown_peer_total_cap: f32,
    /// Weight multiplier applied to peers whose `first_seen` is `< 7 days` ago.
    pub young_account_multiplier: f32,
    /// `Approve` threshold for Movie / Music / Other items.
    pub standard_approve_threshold: f32,
    /// Elevated `Approve` threshold for `CatalogCategory::Software`.
    pub software_approve_threshold: f32,
    /// `ReportSpam` score at which an item is hidden from catalog listings.
    pub spam_hide_threshold: f32,
    /// Trusted `ReportMalware` threshold triggering immediate emergency block.
    pub emergency_malware_threshold: f32,
}

impl Default for VotingConfig {
    fn default() -> Self {
        Self {
            pow_difficulty_bits: DEFAULT_CATALOG_POW_BITS,
            direct_contact_weight: 1.0,
            second_circle_weight: 0.5,
            anchor_node_weight: 0.3,
            unknown_peer_weight: 0.1,
            unknown_peer_total_cap: 0.5,
            young_account_multiplier: 0.25,
            standard_approve_threshold: 2.0,
            software_approve_threshold: 4.0,
            spam_hide_threshold: 2.0,
            emergency_malware_threshold: 1.0,
        }
    }
}

/// Trust circle classification of a voter relative to the local node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeerTrustCircle {
    DirectContact,
    SecondCircle,
    AnchorNode,
    Unknown,
}

/// Local Web of Trust graph combining contacts, 2nd circle, signed `DynamicConfig` anchors,
/// and peer `first_seen` timestamps.
#[derive(Debug, Clone, Default)]
pub struct TrustGraph {
    pub direct_contacts: HashSet<String>,
    pub second_circle: HashSet<String>,
    pub anchor_nodes: HashSet<String>,
    pub peer_first_seen: HashMap<String, i64>,
}

impl TrustGraph {
    pub fn add_direct_contact(&mut self, peer_id: &str, first_seen: i64) {
        let id = peer_id.to_ascii_lowercase();
        self.direct_contacts.insert(id.clone());
        self.peer_first_seen.insert(id, first_seen);
    }

    pub fn add_second_circle(&mut self, peer_id: &str, first_seen: i64) {
        let id = peer_id.to_ascii_lowercase();
        self.second_circle.insert(id.clone());
        self.peer_first_seen.insert(id, first_seen);
    }

    pub fn add_anchor_node(&mut self, peer_id: &str, first_seen: i64) {
        let id = peer_id.to_ascii_lowercase();
        self.anchor_nodes.insert(id.clone());
        self.peer_first_seen.insert(id, first_seen);
    }

    pub fn record_unknown_peer(&mut self, peer_id: &str, first_seen: i64) {
        let id = peer_id.to_ascii_lowercase();
        self.peer_first_seen.entry(id).or_insert(first_seen);
    }

    pub fn classify(&self, peer_id: &str) -> PeerTrustCircle {
        let id = peer_id.to_ascii_lowercase();
        if self.direct_contacts.contains(&id) {
            PeerTrustCircle::DirectContact
        } else if self.second_circle.contains(&id) {
            PeerTrustCircle::SecondCircle
        } else if self.anchor_nodes.contains(&id) {
            PeerTrustCircle::AnchorNode
        } else {
            PeerTrustCircle::Unknown
        }
    }

    /// Computes effective vote weight for a peer, applying the `< 7 days` account-age penalty.
    pub fn vote_weight(&self, peer_id: &str, now_secs: i64, cfg: &VotingConfig) -> (PeerTrustCircle, f32) {
        let circle = self.classify(peer_id);
        let base = match circle {
            PeerTrustCircle::DirectContact => cfg.direct_contact_weight,
            PeerTrustCircle::SecondCircle => cfg.second_circle_weight,
            PeerTrustCircle::AnchorNode => cfg.anchor_node_weight,
            PeerTrustCircle::Unknown => cfg.unknown_peer_weight,
        };
        let id = peer_id.to_ascii_lowercase();
        let is_young = match self.peer_first_seen.get(&id) {
            Some(first) => now_secs.saturating_sub(*first) < YOUNG_ACCOUNT_AGE_SECS,
            None => true,
        };
        let effective = if is_young {
            base * cfg.young_account_multiplier
        } else {
            base
        };
        (circle, effective)
    }
}

/// Resulting moderation verdict for a `CatalogItem`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CatalogModerationStatus {
    PendingReview,
    Approved,
    HiddenSpam,
    EmergencyBlockedMalware,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogVoteSummary {
    pub item_id: String,
    pub category: CatalogCategory,
    pub approve_score: f32,
    pub spam_score: f32,
    pub malware_score: f32,
    pub trusted_malware_score: f32,
    pub status: CatalogModerationStatus,
}

/// Canonical BLAKE3 PoW challenge bytes for a `VoteEventPacket`.
pub fn vote_pow_input(vote: &VoteEventPacket) -> Vec<u8> {
    format!(
        "asrx-vote-pow-v1:{}:{}:{:?}:{}",
        vote.item_id,
        vote.voter_id.to_ascii_lowercase(),
        vote.kind,
        vote.hlc_timestamp.to_canonical()
    )
    .into_bytes()
}

/// Canonical BLAKE3 PoW challenge bytes for a `CatalogItemPacket`.
pub fn catalog_item_pow_input(item: &CatalogItemPacket) -> Vec<u8> {
    format!(
        "asrx-cat-pow-v1:{}:{:?}:{}:{}:{}",
        item.id,
        item.category,
        item.sender_id.to_ascii_lowercase(),
        item.content_blake3_hash,
        item.hlc_timestamp.to_canonical()
    )
    .into_bytes()
}

/// Canonical BLAKE3 PoW challenge bytes for a `FreshTorrentMetaPacket`.
pub fn fresh_torrent_pow_input(meta: &FreshTorrentMetaPacket) -> Vec<u8> {
    format!(
        "asrx-fresh-pow-v1:{}:{}:{}:{}",
        meta.sender_id.to_ascii_lowercase(),
        meta.magnet_uri,
        meta.size,
        meta.hlc_timestamp.to_canonical()
    )
    .into_bytes()
}

/// Solves PoW for a `VoteEventPacket` in place.
pub fn attach_vote_pow(vote: &mut VoteEventPacket, difficulty_bits: u8) -> P2pResult<u64> {
    let input = vote_pow_input(vote);
    let nonce = solve_blake3_pow(&input, difficulty_bits)?;
    vote.pow_nonce = nonce;
    Ok(nonce)
}

/// Solves PoW for a `CatalogItemPacket` in place.
pub fn attach_catalog_item_pow(item: &mut CatalogItemPacket, difficulty_bits: u8) -> P2pResult<u64> {
    let input = catalog_item_pow_input(item);
    let nonce = solve_blake3_pow(&input, difficulty_bits)?;
    item.pow_nonce = nonce;
    Ok(nonce)
}

/// Solves PoW for a `FreshTorrentMetaPacket` in place.
pub fn attach_fresh_torrent_pow(
    meta: &mut FreshTorrentMetaPacket,
    difficulty_bits: u8,
) -> P2pResult<u64> {
    let input = fresh_torrent_pow_input(meta);
    let nonce = solve_blake3_pow(&input, difficulty_bits)?;
    meta.pow_nonce = nonce;
    Ok(nonce)
}

/// Network-layer PoW gate: drops `VoteEventPacket` immediately if PoW is missing/invalid.
pub fn verify_vote_packet_pow(vote: &VoteEventPacket, cfg: &VotingConfig) -> P2pResult<()> {
    let input = vote_pow_input(vote);
    if !verify_blake3_pow(&input, vote.pow_nonce, cfg.pow_difficulty_bits) {
        return Err(P2pError::PolicyBlocked(
            "VoteEvent dropped: invalid or missing BLAKE3 PoW".into(),
        ));
    }
    Ok(())
}

/// Network-layer PoW + Software-hash gate for incoming `CatalogItemPacket`.
pub fn verify_catalog_item_admission(item: &CatalogItemPacket, cfg: &VotingConfig) -> P2pResult<()> {
    if item.category == CatalogCategory::Software && item.content_blake3_hash.trim().len() != 64 {
        return Err(P2pError::PolicyBlocked(
            "Software CatalogItem dropped: mandatory 64-hex content_blake3_hash missing".into(),
        ));
    }
    let input = catalog_item_pow_input(item);
    if !verify_blake3_pow(&input, item.pow_nonce, cfg.pow_difficulty_bits) {
        return Err(P2pError::PolicyBlocked(
            "CatalogItem dropped: invalid or missing BLAKE3 PoW".into(),
        ));
    }
    Ok(())
}

/// Network-layer PoW gate for incoming `FreshTorrentMetaPacket`.
pub fn verify_fresh_torrent_pow(meta: &FreshTorrentMetaPacket, cfg: &VotingConfig) -> P2pResult<()> {
    let input = fresh_torrent_pow_input(meta);
    if !verify_blake3_pow(&input, meta.pow_nonce, cfg.pow_difficulty_bits) {
        return Err(P2pError::PolicyBlocked(
            "FreshTorrentMeta dropped: invalid or missing BLAKE3 PoW".into(),
        ));
    }
    Ok(())
}

/// Evaluates all valid deduplicated votes for a `CatalogItem` against the local `TrustGraph`.
pub fn evaluate_catalog_votes(
    item_id: &str,
    category: CatalogCategory,
    content_blake3_hash: &str,
    votes: &[VoteEventPacket],
    trust: &TrustGraph,
    now_secs: i64,
    cfg: &VotingConfig,
) -> P2pResult<CatalogVoteSummary> {
    if category == CatalogCategory::Software && content_blake3_hash.trim().len() != 64 {
        return Err(P2pError::PolicyBlocked(
            "Software catalog item cannot be approved without valid content_blake3_hash".into(),
        ));
    }

    let mut latest_by_voter: HashMap<String, &VoteEventPacket> = HashMap::new();
    for vote in votes {
        if vote.item_id != item_id {
            continue;
        }
        if verify_vote_packet_pow(vote, cfg).is_err() {
            continue;
        }
        let voter_key = vote.voter_id.to_ascii_lowercase();
        latest_by_voter
            .entry(voter_key)
            .and_modify(|existing| {
                if vote.hlc_timestamp > existing.hlc_timestamp {
                    *existing = vote;
                }
            })
            .or_insert(vote);
    }

    let mut approve_score = 0.0f32;
    let mut spam_score = 0.0f32;
    let mut malware_score = 0.0f32;
    let mut trusted_malware_score = 0.0f32;
    let mut unknown_approve_used = 0.0f32;
    let mut unknown_spam_used = 0.0f32;
    let mut unknown_malware_used = 0.0f32;

    for vote in latest_by_voter.values() {
        let (circle, raw_weight) = trust.vote_weight(&vote.voter_id, now_secs, cfg);
        let is_unknown = circle == PeerTrustCircle::Unknown;
        let is_trusted_source = matches!(
            circle,
            PeerTrustCircle::DirectContact | PeerTrustCircle::SecondCircle
        );

        match vote.kind {
            VoteKind::Approve => {
                let w = if is_unknown {
                    let rem = (cfg.unknown_peer_total_cap - unknown_approve_used).max(0.0);
                    let take = raw_weight.min(rem);
                    unknown_approve_used += take;
                    take
                } else {
                    raw_weight
                };
                approve_score += w;
            }
            VoteKind::ReportSpam => {
                let w = if is_unknown {
                    let rem = (cfg.unknown_peer_total_cap - unknown_spam_used).max(0.0);
                    let take = raw_weight.min(rem);
                    unknown_spam_used += take;
                    take
                } else {
                    raw_weight
                };
                spam_score += w;
            }
            VoteKind::ReportMalware => {
                let w = if is_unknown {
                    let rem = (cfg.unknown_peer_total_cap - unknown_malware_used).max(0.0);
                    let take = raw_weight.min(rem);
                    unknown_malware_used += take;
                    take
                } else {
                    raw_weight
                };
                malware_score += w;
                if is_trusted_source {
                    trusted_malware_score += raw_weight;
                }
            }
        }
    }

    let approve_threshold = match category {
        CatalogCategory::Software => cfg.software_approve_threshold,
        _ => cfg.standard_approve_threshold,
    };

    let status = if trusted_malware_score >= cfg.emergency_malware_threshold
        || malware_score >= cfg.emergency_malware_threshold * 2.0
    {
        CatalogModerationStatus::EmergencyBlockedMalware
    } else if spam_score >= cfg.spam_hide_threshold {
        CatalogModerationStatus::HiddenSpam
    } else if approve_score >= approve_threshold {
        CatalogModerationStatus::Approved
    } else {
        CatalogModerationStatus::PendingReview
    };

    Ok(CatalogVoteSummary {
        item_id: item_id.to_string(),
        category,
        approve_score,
        spam_score,
        malware_score,
        trusted_malware_score,
        status,
    })
}
