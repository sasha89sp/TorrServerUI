//! Anti-Entropy synchronization for `Group` rooms (2-3 online neighbors + delta fetch)
//! and verifiable `CatalogSnapshot` bootstrap (anchor/quorum signature OR >= 3-5 independent
//! online peers matching `blake3_hash`, followed by delta sync after `snapshot_hlc`).

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use iroh::endpoint::Connection;
use iroh::protocol::{AcceptError, ProtocolHandler};
use iroh::EndpointAddr;

use crate::crypto::{blake3_hex, verify_quorum_bytes, QuorumKeySet};
use crate::error::{P2pError, P2pResult};
use crate::hlc::{current_wall_ms, HlcTimestamp};
use crate::network::endpoint::{AsrxEndpoint, ALPN_SYNC};
use crate::network::protocol::{
    compute_catalog_snapshot_hash, decode_packet, encode_packet, CatalogSnapshotPacket,
    PacketBody, SyncInventoryItem, SyncRequestPacket, SyncResponsePacket, VersionedPacket,
};
use crate::network::security::validate_hlc_not_future;

/// Recommended neighbor fanout per Anti-Entropy sync round (2-3 online neighbors).
pub const ANTI_ENTROPY_MIN_NEIGHBORS: usize = 2;
pub const ANTI_ENTROPY_MAX_NEIGHBORS: usize = 3;

/// Default minimum independent online peers agreeing on a `CatalogSnapshot` BLAKE3 hash
/// when quorum anchor signatures are unavailable (spec range: 3..=5).
pub const DEFAULT_SNAPSHOT_MIN_PEERS: usize = 3;

/// Maximum serialized `SyncResponsePacket` frame accepted over direct QUIC stream (4 MiB).
pub const MAX_SYNC_FRAME_BYTES: usize = 4 * 1024 * 1024;

/// Stored packet entry indexed for Anti-Entropy inventory and delta lookups.
#[derive(Debug, Clone)]
pub struct StoredSyncEntry {
    pub room_id: String,
    pub item_id: String,
    pub hlc_timestamp: HlcTimestamp,
    pub payload_blake3: String,
    pub packet: VersionedPacket,
}

/// Thread-safe room packet store used by [`SyncProtocolHandler`] and Anti-Entropy delta fetchers.
#[derive(Debug, Default, Clone)]
pub struct SyncStore {
    entries: Arc<RwLock<HashMap<String, Vec<StoredSyncEntry>>>>,
}

impl SyncStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a packet into the room's Anti-Entropy index (deduplicated by `payload_blake3`).
    pub fn record_packet(
        &self,
        room_id: impl Into<String>,
        item_id: impl Into<String>,
        hlc_timestamp: HlcTimestamp,
        packet: VersionedPacket,
    ) -> P2pResult<String> {
        let encoded = encode_packet(&packet)?;
        let hash = blake3_hex(&encoded);
        let rid = room_id.into();
        let entry = StoredSyncEntry {
            room_id: rid.clone(),
            item_id: item_id.into(),
            hlc_timestamp,
            payload_blake3: hash.clone(),
            packet,
        };
        let mut guard = self.entries.write().unwrap_or_else(|e| e.into_inner());
        let list = guard.entry(rid).or_default();
        if !list.iter().any(|e| e.payload_blake3 == hash) {
            list.push(entry);
            list.sort_by(|a, b| a.hlc_timestamp.cmp(&b.hlc_timestamp));
        }
        Ok(hash)
    }

    pub fn known_hashes(&self, room_id: &str) -> Vec<String> {
        let guard = self.entries.read().unwrap_or_else(|e| e.into_inner());
        guard
            .get(room_id)
            .map(|list| list.iter().map(|e| e.payload_blake3.clone()).collect())
            .unwrap_or_default()
    }

    pub fn count(&self, room_id: &str) -> usize {
        let guard = self.entries.read().unwrap_or_else(|e| e.into_inner());
        guard.get(room_id).map(|l| l.len()).unwrap_or(0)
    }

    /// Builds a `SyncResponsePacket` containing inventory and packets missing from `req.known_hashes`
    /// with `hlc_timestamp > req.since_hlc`.
    pub fn build_sync_response(&self, req: &SyncRequestPacket) -> SyncResponsePacket {
        let known: HashSet<&str> = req.known_hashes.iter().map(String::as_str).collect();
        let limit = req.max_items.max(1) as usize;
        let guard = self.entries.read().unwrap_or_else(|e| e.into_inner());

        let Some(list) = guard.get(&req.room_id) else {
            return SyncResponsePacket {
                room_id: req.room_id.clone(),
                inventory: Vec::new(),
                missing_packets: Vec::new(),
                has_more: false,
            };
        };

        let mut inventory = Vec::new();
        let mut missing_packets = Vec::new();
        let mut has_more = false;

        for entry in list {
            if let Some(since) = &req.since_hlc {
                if &entry.hlc_timestamp <= since {
                    continue;
                }
            }
            inventory.push(SyncInventoryItem {
                item_id: entry.item_id.clone(),
                hlc_timestamp: entry.hlc_timestamp.clone(),
                payload_blake3: entry.payload_blake3.clone(),
            });
            if !known.contains(entry.payload_blake3.as_str()) {
                if missing_packets.len() < limit {
                    missing_packets.push(entry.packet.clone());
                } else {
                    has_more = true;
                }
            }
        }

        SyncResponsePacket {
            room_id: req.room_id.clone(),
            inventory,
            missing_packets,
            has_more,
        }
    }
}

/// `iroh` [`ProtocolHandler`] for [`ALPN_SYNC`] serving Anti-Entropy delta requests.
#[derive(Debug, Clone)]
pub struct SyncProtocolHandler {
    store: SyncStore,
    session_nonce: u64,
}

impl SyncProtocolHandler {
    pub fn new(store: SyncStore, session_nonce: u64) -> Self {
        Self {
            store,
            session_nonce,
        }
    }
}

impl ProtocolHandler for SyncProtocolHandler {
    fn accept(
        &self,
        connection: Connection,
    ) -> impl Future<Output = Result<(), AcceptError>> + Send {
        let store = self.store.clone();
        let nonce = self.session_nonce;
        async move {
            let (mut send, mut recv) = connection.accept_bi().await?;
            let raw = recv
                .read_to_end(MAX_SYNC_FRAME_BYTES)
                .await
                .map_err(AcceptError::from_err)?;
            let pkt = decode_packet(&raw, MAX_SYNC_FRAME_BYTES).map_err(AcceptError::from_err)?;
            if let PacketBody::SyncRequest(req) = pkt.body {
                let resp = store.build_sync_response(&req);
                let out_pkt = VersionedPacket::new(nonce, PacketBody::SyncResponse(resp));
                let out_bytes = encode_packet(&out_pkt).map_err(AcceptError::from_err)?;
                send.write_all(&out_bytes)
                    .await
                    .map_err(AcceptError::from_err)?;
            }
            let _ = send.finish();
            let _ = send.stopped().await;
            Ok(())
        }
    }
}

/// Fetches missing delta packets from a single neighbor peer over direct `iroh` [`ALPN_SYNC`].
pub async fn request_room_delta(
    endpoint: &AsrxEndpoint,
    neighbor: impl Into<EndpointAddr>,
    session_nonce: u64,
    req: SyncRequestPacket,
) -> P2pResult<SyncResponsePacket> {
    let pkt = VersionedPacket::new(session_nonce, PacketBody::SyncRequest(req));
    let raw_req = encode_packet(&pkt)?;
    let conn = endpoint.connect_peer(neighbor, ALPN_SYNC).await?;
    let (mut send, mut recv) = conn
        .open_bi()
        .await
        .map_err(|e| P2pError::NetworkUnavailable(format!("sync open_bi failed: {e}")))?;
    send.write_all(&raw_req)
        .await
        .map_err(|e| P2pError::NetworkUnavailable(format!("sync write failed: {e}")))?;
    send.finish()
        .map_err(|e| P2pError::NetworkUnavailable(format!("sync finish failed: {e}")))?;

    let raw_resp = tokio::time::timeout(
        Duration::from_secs(10),
        recv.read_to_end(MAX_SYNC_FRAME_BYTES),
    )
    .await
    .map_err(|_| P2pError::NetworkUnavailable("sync response timed out".into()))?
    .map_err(|e| P2pError::NetworkUnavailable(format!("sync read failed: {e}")))?;

    let decoded = decode_packet(&raw_resp, MAX_SYNC_FRAME_BYTES)?;
    match decoded.body {
        PacketBody::SyncResponse(resp) => Ok(resp),
        _ => Err(P2pError::InvalidInput(
            "unexpected packet type on ALPN_SYNC response".into(),
        )),
    }
}

/// Executes a Group Anti-Entropy round against up to 3 online neighbors, deduplicates received
/// packets, rejects packets with future HLC drift > 5 minutes, and merges them into `local_store`.
pub async fn run_group_anti_entropy_round(
    endpoint: &AsrxEndpoint,
    local_store: &SyncStore,
    online_neighbors: &[EndpointAddr],
    session_nonce: u64,
    room_id: &str,
    since_hlc: Option<HlcTimestamp>,
    max_items_per_peer: u16,
) -> P2pResult<Vec<VersionedPacket>> {
    let mut merged = Vec::new();
    let mut seen_hashes: HashSet<String> = local_store.known_hashes(room_id).into_iter().collect();
    let now_ms = current_wall_ms();

    for neighbor in online_neighbors.iter().take(ANTI_ENTROPY_MAX_NEIGHBORS) {
        let req = SyncRequestPacket {
            room_id: room_id.to_string(),
            since_hlc: since_hlc.clone(),
            known_hashes: seen_hashes.iter().cloned().collect(),
            max_items: max_items_per_peer,
        };
        let Ok(resp) = request_room_delta(endpoint, neighbor.clone(), session_nonce, req).await
        else {
            continue;
        };
        for pkt in resp.missing_packets {
            if let Some(hlc) = pkt.hlc_timestamp() {
                if validate_hlc_not_future(hlc, now_ms).is_err() {
                    continue;
                }
            }
            let Ok(raw) = encode_packet(&pkt) else {
                continue;
            };
            let hash = blake3_hex(&raw);
            if seen_hashes.insert(hash) {
                if let Some(hlc) = pkt.hlc_timestamp().cloned() {
                    let item_id = extract_packet_item_id(&pkt);
                    let _ = local_store.record_packet(room_id, item_id, hlc, pkt.clone());
                }
                merged.push(pkt);
            }
        }
    }

    Ok(merged)
}

/// Acceptance provenance for a verified `CatalogSnapshot`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotAcceptanceReason {
    QuorumAnchorSignatures { valid_signatures: usize },
    IndependentPeerConsensus { confirming_peers: usize },
}

/// Result of accepting a `CatalogSnapshot`, paired with the follow-up delta request starting at `snapshot_hlc`.
#[derive(Debug, Clone)]
pub struct AcceptedCatalogSnapshot {
    pub snapshot: CatalogSnapshotPacket,
    pub reason: SnapshotAcceptanceReason,
    pub followup_delta_request: SyncRequestPacket,
}

/// Verifies `CatalogSnapshotPacket` authenticity before applying it to local catalog state:
/// accepts ONLY if signed by the trusted M-of-N guardian/anchor quorum OR confirmed by
/// `>= min_independent_peers` (clamped to `3..=5`) distinct online peers with identical `blake3_hash`.
#[derive(Debug, Clone)]
pub struct CatalogSnapshotVerifier {
    pub quorum_key_set: Option<QuorumKeySet>,
    pub min_independent_peers: usize,
    peer_hash_votes: HashMap<String, HashSet<String>>,
}

impl CatalogSnapshotVerifier {
    pub fn new(quorum_key_set: Option<QuorumKeySet>, min_independent_peers: usize) -> Self {
        Self {
            quorum_key_set,
            min_independent_peers: min_independent_peers.clamp(3, 5),
            peer_hash_votes: HashMap::new(),
        }
    }

    /// Registers an independent online peer's reported snapshot `blake3_hash` for a room.
    pub fn record_peer_snapshot_claim(
        &mut self,
        room_id: &str,
        peer_id: &str,
        snapshot_blake3_hash: &str,
    ) -> usize {
        let key = format!("{room_id}:{snapshot_blake3_hash}");
        let set = self.peer_hash_votes.entry(key).or_default();
        set.insert(peer_id.to_ascii_lowercase());
        set.len()
    }

    /// Validates snapshot integrity + quorum/multi-peer consensus and constructs the subsequent
    /// delta sync request starting strictly after `snapshot.snapshot_hlc`.
    pub fn verify_snapshot(
        &self,
        snapshot: &CatalogSnapshotPacket,
        known_hashes: Vec<String>,
    ) -> P2pResult<AcceptedCatalogSnapshot> {
        let computed = compute_catalog_snapshot_hash(
            &snapshot.room_id,
            &snapshot.snapshot_hlc,
            &snapshot.items_summary,
        )?;
        if computed != snapshot.blake3_hash {
            return Err(P2pError::Crypto(format!(
                "CatalogSnapshot BLAKE3 mismatch: expected {}, got {}",
                computed, snapshot.blake3_hash
            )));
        }

        let reason = if let Some(quorum) = &self.quorum_key_set {
            if let Ok(valid_sigs) = verify_quorum_bytes(
                snapshot.blake3_hash.as_bytes(),
                &snapshot.signatures,
                quorum,
            ) {
                Some(SnapshotAcceptanceReason::QuorumAnchorSignatures {
                    valid_signatures: valid_sigs,
                })
            } else {
                None
            }
        } else {
            None
        };

        let accepted_reason = match reason {
            Some(r) => r,
            None => {
                let key = format!("{}:{}", snapshot.room_id, snapshot.blake3_hash);
                let confirming_peers = self
                    .peer_hash_votes
                    .get(&key)
                    .map(HashSet::len)
                    .unwrap_or(0);
                if confirming_peers < self.min_independent_peers {
                    return Err(P2pError::QuorumFailed(format!(
                        "CatalogSnapshot rejected: no valid anchor quorum and only {confirming_peers}/{} independent peers confirm hash",
                        self.min_independent_peers
                    )));
                }
                SnapshotAcceptanceReason::IndependentPeerConsensus { confirming_peers }
            }
        };

        let followup_delta_request = SyncRequestPacket {
            room_id: snapshot.room_id.clone(),
            since_hlc: Some(snapshot.snapshot_hlc.clone()),
            known_hashes,
            max_items: 256,
        };

        Ok(AcceptedCatalogSnapshot {
            snapshot: snapshot.clone(),
            reason: accepted_reason,
            followup_delta_request,
        })
    }
}

fn extract_packet_item_id(pkt: &VersionedPacket) -> String {
    match &pkt.body {
        PacketBody::Message(m) => m.id.clone(),
        PacketBody::CatalogItem(c) => c.id.clone(),
        PacketBody::VoteEvent(v) => format!("vote:{}:{}", v.item_id, v.voter_id),
        PacketBody::EditEvent(e) => format!("edit:{}", e.target_message_id),
        PacketBody::DeleteTombstone(d) => format!("del:{}", d.target_message_id),
        _ => "pkt".to_string(),
    }
}
