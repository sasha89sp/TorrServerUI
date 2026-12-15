//! `iroh-gossip` wrapper enforcing a per-room topic hierarchy (never a single global topic),
//! 64 KiB packet cap, and sparse mesh neighbor degree (`D = 6..=8`).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use bytes::Bytes;
use iroh::{Endpoint, EndpointId};
use iroh_gossip::{
    Event as GossipEvent, Gossip, GossipReceiver, GossipSender, TopicId, ALPN as GOSSIP_ALPN,
};
use n0_future::StreamExt;

use crate::error::{P2pError, P2pResult};
use crate::network::protocol::{
    decode_packet, encode_gossip_packet, NetRoomType, VersionedPacket, MAX_GOSSIP_PACKET_BYTES,
};

/// Minimum target neighbor degree for sparse room mesh.
pub const SPARSE_MESH_MIN_DEGREE: usize = 6;

/// Maximum target neighbor degree for sparse room mesh (`D = 6..=8`).
pub const SPARSE_MESH_MAX_DEGREE: usize = 8;

/// Re-exported `iroh-gossip` ALPN for `iroh::protocol::Router` registration.
pub const ALPN_GOSSIP: &[u8] = GOSSIP_ALPN;

/// Metadata tracked per active room/shard topic subscription.
#[derive(Debug, Clone)]
pub struct RoomTopicInfo {
    pub topic_id: TopicId,
    pub room_id: String,
    pub room_type: NetRoomType,
    pub mesh_peers: HashSet<EndpointId>,
}

/// Incoming decoded gossip packet with the forwarding neighbor's `EndpointId`.
#[derive(Debug, Clone)]
pub struct IncomingGossipPacket {
    pub delivered_from: EndpointId,
    pub raw_len: usize,
    pub packet: VersionedPacket,
}

/// Room-scoped wrapper over `iroh_gossip::Gossip` enforcing sparse mesh degree `D = 6..=8`
/// and strict per-room topic isolation.
#[derive(Clone)]
pub struct GossipService {
    gossip: Gossip,
    local_id: EndpointId,
    topics: Arc<RwLock<HashMap<TopicId, RoomTopicInfo>>>,
}

impl GossipService {
    /// Spawns an `iroh-gossip` instance bound to `endpoint` with the 64 KiB max message size cap.
    pub fn spawn(endpoint: &Endpoint) -> Self {
        let gossip = Gossip::builder()
            .max_message_size(MAX_GOSSIP_PACKET_BYTES)
            .spawn(endpoint.clone());
        Self {
            gossip,
            local_id: endpoint.id(),
            topics: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Returns the underlying `Gossip` protocol handler for `Router::builder(ep).accept(ALPN_GOSSIP, ...)`.
    pub fn protocol_handler(&self) -> Gossip {
        self.gossip.clone()
    }

    /// Derives a deterministic `TopicId` for a room ID + room class (never a single global topic).
    pub fn derive_room_topic(room_type: NetRoomType, room_id: &str) -> P2pResult<TopicId> {
        let trimmed = room_id.trim();
        if trimmed.is_empty() {
            return Err(P2pError::InvalidInput(
                "room_id must not be empty when deriving topic".into(),
            ));
        }
        let prefix = match room_type {
            NetRoomType::Direct => "direct",
            NetRoomType::Group => "group",
            NetRoomType::Channel => "channel",
            NetRoomType::Catalog => "catalog",
        };
        let key = format!("asrx-room-v1:{prefix}:{trimmed}");
        Ok(TopicId::from_bytes(*blake3::hash(key.as_bytes()).as_bytes()))
    }

    /// Subscribes to a specific room/shard `TopicId` with up to `SPARSE_MESH_MAX_DEGREE` (8)
    /// bootstrap peers and returns `(GossipSender, GossipReceiver)`.
    pub async fn subscribe(
        &self,
        topic_id: TopicId,
        room_id: impl Into<String>,
        room_type: NetRoomType,
        bootstrap_peers: Vec<EndpointId>,
    ) -> P2pResult<(GossipSender, GossipReceiver)> {
        let selected = select_sparse_peers(self.local_id, &HashSet::new(), bootstrap_peers);
        let topic = self
            .gossip
            .subscribe(topic_id, selected.clone())
            .await
            .map_err(|e| P2pError::NetworkUnavailable(format!("gossip subscribe failed: {e}")))?;

        let (sender, receiver) = topic.split();
        let mut guard = self.topics.write().unwrap_or_else(|e| e.into_inner());
        guard.insert(
            topic_id,
            RoomTopicInfo {
                topic_id,
                room_id: room_id.into(),
                room_type,
                mesh_peers: selected.into_iter().collect(),
            },
        );
        Ok((sender, receiver))
    }

    /// Broadcasts raw bytes over a subscribed topic after verifying the 64 KiB anti-spam limit.
    pub async fn broadcast(&self, sender: &GossipSender, bytes: Vec<u8>) -> P2pResult<()> {
        if bytes.len() > MAX_GOSSIP_PACKET_BYTES {
            return Err(P2pError::PolicyBlocked(format!(
                "gossip broadcast exceeds {} bytes ({} bytes)",
                MAX_GOSSIP_PACKET_BYTES,
                bytes.len()
            )));
        }
        sender
            .broadcast(Bytes::from(bytes))
            .await
            .map_err(|e| P2pError::NetworkUnavailable(format!("gossip broadcast failed: {e}")))
    }

    /// Encodes a [`VersionedPacket`] with the 64 KiB cap and broadcasts it to the topic.
    pub async fn broadcast_packet(
        &self,
        sender: &GossipSender,
        packet: &VersionedPacket,
    ) -> P2pResult<()> {
        let bytes = encode_gossip_packet(packet)?;
        self.broadcast(sender, bytes).await
    }

    /// Incrementally grafts additional peers into an active topic while maintaining sparse mesh
    /// degree `D = 6..=8` (skips already-joined peers and caps total active peers per topic).
    pub async fn join_peers(
        &self,
        topic_id: TopicId,
        peer_ids: Vec<EndpointId>,
    ) -> P2pResult<usize> {
        let to_join = {
            let guard = self.topics.read().unwrap_or_else(|e| e.into_inner());
            let info = guard
                .get(&topic_id)
                .ok_or_else(|| P2pError::NotFound("topic is not currently subscribed".into()))?;
            select_sparse_peers(self.local_id, &info.mesh_peers, peer_ids)
        };
        if to_join.is_empty() {
            return Ok(0);
        }

        // `iroh_gossip::Gossip::subscribe` on an existing topic merges new peers cleanly.
        let _ = self
            .gossip
            .subscribe(topic_id, to_join.clone())
            .await
            .map_err(|e| P2pError::NetworkUnavailable(format!("gossip join_peers failed: {e}")))?;

        let added = to_join.len();
        let mut guard = self.topics.write().unwrap_or_else(|e| e.into_inner());
        if let Some(info) = guard.get_mut(&topic_id) {
            for p in to_join {
                info.mesh_peers.insert(p);
            }
        }
        Ok(added)
    }

    /// Unregisters local tracking for a topic (dropping its handles leaves the swarm).
    pub fn forget_topic(&self, topic_id: TopicId) {
        let mut guard = self.topics.write().unwrap_or_else(|e| e.into_inner());
        guard.remove(&topic_id);
    }

    pub fn active_topics(&self) -> Vec<TopicId> {
        let guard = self.topics.read().unwrap_or_else(|e| e.into_inner());
        guard.keys().copied().collect()
    }

    pub fn topic_info(&self, topic_id: TopicId) -> Option<RoomTopicInfo> {
        let guard = self.topics.read().unwrap_or_else(|e| e.into_inner());
        guard.get(&topic_id).cloned()
    }

    pub fn needs_more_neighbors(&self, topic_id: TopicId) -> bool {
        let guard = self.topics.read().unwrap_or_else(|e| e.into_inner());
        guard
            .get(&topic_id)
            .map(|info| info.mesh_peers.len() < SPARSE_MESH_MIN_DEGREE)
            .unwrap_or(false)
    }
}

/// Event yielded by a subscribed room gossip receiver.
#[derive(Debug, Clone)]
pub enum GossipFeedItem {
    Received(IncomingGossipPacket),
    NeighborUp(EndpointId),
    NeighborDown(EndpointId),
}

/// Reads the next gossip event (`Received`, `NeighborUp`, `NeighborDown`) from a [`GossipReceiver`].
pub async fn next_gossip_event(
    receiver: &mut GossipReceiver,
) -> P2pResult<Option<GossipFeedItem>> {
    while let Some(item) = receiver.next().await {
        let evt = item
            .map_err(|e| P2pError::NetworkUnavailable(format!("gossip receiver error: {e}")))?;
        match evt {
            GossipEvent::Received(msg) => {
                let raw_len = msg.content.len();
                let packet = decode_packet(&msg.content, MAX_GOSSIP_PACKET_BYTES)?;
                return Ok(Some(GossipFeedItem::Received(IncomingGossipPacket {
                    delivered_from: msg.delivered_from,
                    raw_len,
                    packet,
                })));
            }
            GossipEvent::NeighborUp(peer) => return Ok(Some(GossipFeedItem::NeighborUp(peer))),
            GossipEvent::NeighborDown(peer) => return Ok(Some(GossipFeedItem::NeighborDown(peer))),
            GossipEvent::Lagged => continue,
            _ => continue,
        }
    }
    Ok(None)
}

/// Reads the next valid [`VersionedPacket`] from a [`GossipReceiver`], skipping non-data events
/// and rejecting malformed or oversized (> 64 KiB) frames cleanly.
pub async fn next_gossip_packet(
    receiver: &mut GossipReceiver,
) -> P2pResult<Option<IncomingGossipPacket>> {
    while let Some(evt) = next_gossip_event(receiver).await? {
        if let GossipFeedItem::Received(pkt) = evt {
            return Ok(Some(pkt));
        }
    }
    Ok(None)
}

/// Selects distinct non-local peers without exceeding [`SPARSE_MESH_MAX_DEGREE`] (`D = 6..=8`).
pub fn select_sparse_peers(
    local_id: EndpointId,
    existing: &HashSet<EndpointId>,
    candidates: Vec<EndpointId>,
) -> Vec<EndpointId> {
    let remaining_slots = SPARSE_MESH_MAX_DEGREE.saturating_sub(existing.len());
    if remaining_slots == 0 {
        return Vec::new();
    }
    let mut seen = existing.clone();
    seen.insert(local_id);
    let mut out = Vec::with_capacity(remaining_slots.min(candidates.len()));
    for peer in candidates {
        if out.len() >= remaining_slots {
            break;
        }
        if seen.insert(peer) {
            out.push(peer);
        }
    }
    out
}
