pub mod policy;

use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};

use crate::error::P2pResult;
use crate::hlc::HlcTimestamp;
use crate::types::{CatalogItem, FreshTorrentMeta};
use crate::updater::BootstrapConfig;

pub use policy::{DevicePowerSnapshot, LocalDeviceIdentity, P2pRuntimePolicy, PolicyDecision};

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
