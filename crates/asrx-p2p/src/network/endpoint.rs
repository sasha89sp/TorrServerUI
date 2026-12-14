//! `iroh::Endpoint` lifecycle, persistent `device_secret_key`, custom community relay URLs
//! from `DynamicConfig`, privacy `relay-only` mode (`.clear_ip_transports()`), manual `IP:port`
//! dialing via `MemoryLookup`, and direct ALPN message handler with `Ack` support.

use std::future::Future;
use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use iroh::address_lookup::memory::MemoryLookup;
use iroh::endpoint::{presets, Connection};
use iroh::protocol::{AcceptError, ProtocolHandler};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMap, RelayMode, RelayUrl, SecretKey};
use tokio::sync::mpsc;

use crate::error::{P2pError, P2pResult};
use crate::network::protocol::{
    decode_packet, encode_packet, AckKind, AckPacket, NetRoomType, PacketBody, VersionedPacket,
    MAX_GOSSIP_PACKET_BYTES,
};
use crate::updater::DynamicConfig;

/// Direct 1-to-1 / control packet ALPN over `iroh` QUIC.
pub const ALPN_DIRECT_MSG: &[u8] = b"/asrx/direct/1";

/// Anti-Entropy & `CatalogSnapshot` sync ALPN over `iroh` QUIC.
pub const ALPN_SYNC: &[u8] = b"/asrx/sync/1";

/// BLAKE3 chunked file transfer & `ChunkChallenge` ALPN over `iroh` QUIC.
pub const ALPN_FILES: &[u8] = b"/asrx/files/1";

/// Maximum framed direct control packet size (256 KiB).
pub const MAX_DIRECT_FRAME_BYTES: usize = 256 * 1024;

/// Default dial timeout for outgoing QUIC connections.
pub const DEFAULT_CONNECT_TIMEOUT_MS: u64 = 12_000;

/// Underlying `iroh` endpoint preset selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointPresetMode {
    /// Production default: `presets::N0` (n0 relay infrastructure + Pkarr/DNS discovery).
    N0Default,
    /// Offline/LAN/CI mode: `presets::Minimal` with `RelayMode::Disabled`.
    LocalMinimal,
}

/// Configuration used to construct [`AsrxEndpoint`].
#[derive(Debug, Clone)]
pub struct EndpointConfig {
    pub preset: EndpointPresetMode,
    /// Optional community relay URLs (e.g. from signed `DynamicConfig.relay_urls`).
    pub custom_relay_urls: Vec<String>,
    /// When `true`, removes direct IP/UDP transports (`.clear_ip_transports()`) so strangers in
    /// public `Group`/`Catalog` rooms never observe the user's real IP address.
    pub relay_only: bool,
    /// Optional manually configured `(EndpointId, IP:port)` peers seeded into `MemoryLookup`.
    pub manual_peers: Vec<(EndpointId, SocketAddr)>,
    pub connect_timeout_ms: u64,
}

impl Default for EndpointConfig {
    fn default() -> Self {
        Self {
            preset: EndpointPresetMode::N0Default,
            custom_relay_urls: Vec::new(),
            relay_only: false,
            manual_peers: Vec::new(),
            connect_timeout_ms: DEFAULT_CONNECT_TIMEOUT_MS,
        }
    }
}

impl EndpointConfig {
    /// Creates a production config initialized from signed `DynamicConfig` community relay URLs.
    pub fn from_dynamic_config(cfg: &DynamicConfig, relay_only: bool) -> Self {
        Self {
            preset: EndpointPresetMode::N0Default,
            custom_relay_urls: cfg.relay_urls.clone(),
            relay_only,
            manual_peers: Vec::new(),
            connect_timeout_ms: DEFAULT_CONNECT_TIMEOUT_MS,
        }
    }

    /// Creates a self-contained local loopback/LAN config with relays disabled (for offline LAN & tests).
    pub fn local_minimal() -> Self {
        Self {
            preset: EndpointPresetMode::LocalMinimal,
            custom_relay_urls: Vec::new(),
            relay_only: false,
            manual_peers: Vec::new(),
            connect_timeout_ms: 5_000,
        }
    }

    /// Determines whether a room should enforce `relay-only` IP hiding.
    pub fn should_hide_ip_for_room(&self, room_type: NetRoomType) -> bool {
        self.relay_only || room_type.requires_relay_privacy_by_default()
    }
}

/// Managed `iroh::Endpoint` wrapper with `MemoryLookup`, custom relays, and manual `IP:port` support.
#[derive(Clone)]
pub struct AsrxEndpoint {
    endpoint: Endpoint,
    memory_lookup: MemoryLookup,
    relay_only: bool,
    configured_relays: Vec<RelayUrl>,
    connect_timeout: Duration,
}

impl AsrxEndpoint {
    /// Binds an `iroh::Endpoint` using the device's persistent `SecretKey` and [`EndpointConfig`].
    pub async fn bind(secret_key: SecretKey, config: EndpointConfig) -> P2pResult<Self> {
        let memory_lookup = MemoryLookup::new();
        for (peer_id, sock) in &config.manual_peers {
            let addr = EndpointAddr::new(*peer_id).with_ip_addr(*sock);
            memory_lookup.add_endpoint_info(addr);
        }

        let mut parsed_relays = Vec::new();
        for raw_url in &config.custom_relay_urls {
            let trimmed = raw_url.trim();
            if trimmed.is_empty() {
                continue;
            }
            let url = RelayUrl::from_str(trimmed).map_err(|e| {
                P2pError::InvalidInput(format!("invalid relay URL '{trimmed}': {e}"))
            })?;
            parsed_relays.push(url);
        }

        let mut builder = match config.preset {
            EndpointPresetMode::N0Default => Endpoint::builder(presets::N0),
            EndpointPresetMode::LocalMinimal => Endpoint::builder(presets::Minimal),
        };

        builder = builder
            .secret_key(secret_key)
            .address_lookup(memory_lookup.clone());

        builder = match config.preset {
            EndpointPresetMode::LocalMinimal => builder.relay_mode(RelayMode::Disabled),
            EndpointPresetMode::N0Default => {
                if parsed_relays.is_empty() {
                    builder.relay_mode(RelayMode::Default)
                } else {
                    let map = RelayMap::from_iter(parsed_relays.clone());
                    builder.relay_mode(RelayMode::Custom(map))
                }
            }
        };

        if config.relay_only && config.preset == EndpointPresetMode::N0Default {
            builder = builder.clear_ip_transports();
        }

        let endpoint = builder
            .bind()
            .await
            .map_err(|e| P2pError::NetworkUnavailable(format!("iroh endpoint bind failed: {e}")))?;

        Ok(Self {
            endpoint,
            memory_lookup,
            relay_only: config.relay_only,
            configured_relays: parsed_relays,
            connect_timeout: Duration::from_millis(config.connect_timeout_ms.max(500)),
        })
    }

    pub fn id(&self) -> EndpointId {
        self.endpoint.id()
    }

    pub fn addr(&self) -> EndpointAddr {
        self.endpoint.addr()
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    pub fn memory_lookup(&self) -> &MemoryLookup {
        &self.memory_lookup
    }

    pub fn is_relay_only(&self) -> bool {
        self.relay_only
    }

    pub fn configured_relays(&self) -> &[RelayUrl] {
        &self.configured_relays
    }

    /// Registers a peer's explicit `IP:port` socket address in `MemoryLookup` for direct dialing.
    pub fn register_manual_peer(&self, peer_id: EndpointId, sock: SocketAddr) -> EndpointAddr {
        let addr = EndpointAddr::new(peer_id).with_ip_addr(sock);
        self.memory_lookup.add_endpoint_info(addr.clone());
        addr
    }

    /// Registers a full `EndpointAddr` (direct IPs and/or relay URL) in `MemoryLookup`.
    pub fn register_endpoint_addr(&self, addr: EndpointAddr) {
        self.memory_lookup.add_endpoint_info(addr);
    }

    /// Connects directly to a peer at a manually specified `IP:port` (disabled in `relay-only` mode).
    pub async fn connect_manual_ip(
        &self,
        peer_id: EndpointId,
        sock: SocketAddr,
        alpn: &[u8],
    ) -> P2pResult<Connection> {
        if self.relay_only {
            return Err(P2pError::PolicyBlocked(
                "direct IP:port dial blocked while relay-only privacy mode is active".into(),
            ));
        }
        let addr = self.register_manual_peer(peer_id, sock);
        self.connect_peer(addr, alpn).await
    }

    /// Opens an `iroh` QUIC connection to a peer with an explicit timeout.
    pub async fn connect_peer(
        &self,
        target: impl Into<EndpointAddr>,
        alpn: &[u8],
    ) -> P2pResult<Connection> {
        let addr: EndpointAddr = target.into();
        let fut = self.endpoint.connect(addr, alpn);
        tokio::time::timeout(self.connect_timeout, fut)
            .await
            .map_err(|_| P2pError::NetworkUnavailable("iroh connect timed out".into()))?
            .map_err(|e| P2pError::NetworkUnavailable(format!("iroh connect failed: {e}")))
    }

    /// Gracefully shuts down the underlying `iroh` endpoint.
    pub async fn close(self) {
        self.endpoint.close().await;
    }
}

/// Incoming direct packet event delivered by [`DirectMessageHandler`].
#[derive(Debug, Clone)]
pub struct IncomingDirectPacket {
    pub remote_peer: EndpointId,
    pub packet: VersionedPacket,
}

/// `iroh` [`ProtocolHandler`] for [`ALPN_DIRECT_MSG`] receiving direct `VersionedPacket`s
/// and automatically returning `AckKind::Delivered` for `PacketBody::Message`.
#[derive(Debug, Clone)]
pub struct DirectMessageHandler {
    local_sender_id: Arc<String>,
    session_nonce: u64,
    inbound_tx: mpsc::Sender<IncomingDirectPacket>,
}

impl DirectMessageHandler {
    pub fn new(
        local_sender_id: impl Into<String>,
        session_nonce: u64,
        inbound_tx: mpsc::Sender<IncomingDirectPacket>,
    ) -> Self {
        Self {
            local_sender_id: Arc::new(local_sender_id.into()),
            session_nonce,
            inbound_tx,
        }
    }
}

impl ProtocolHandler for DirectMessageHandler {
    fn accept(
        &self,
        connection: Connection,
    ) -> impl Future<Output = Result<(), AcceptError>> + Send {
        let tx = self.inbound_tx.clone();
        let local_id = self.local_sender_id.clone();
        let nonce = self.session_nonce;
        async move {
            let remote_peer = connection.remote_id();
            let (mut send, mut recv) = connection.accept_bi().await?;
            let raw = recv
                .read_to_end(MAX_DIRECT_FRAME_BYTES)
                .await
                .map_err(AcceptError::from_err)?;
            let packet =
                decode_packet(&raw, MAX_DIRECT_FRAME_BYTES).map_err(AcceptError::from_err)?;

            let maybe_ack = match &packet.body {
                PacketBody::Message(msg) => Some(VersionedPacket::new(
                    nonce,
                    PacketBody::Ack(AckPacket {
                        message_id: msg.id.clone(),
                        sender_id: (*local_id).clone(),
                        kind: AckKind::Delivered,
                    }),
                )),
                _ => None,
            };

            let _ = tx
                .send(IncomingDirectPacket {
                    remote_peer,
                    packet,
                })
                .await;

            if let Some(ack_pkt) = maybe_ack {
                if let Ok(encoded) = encode_packet(&ack_pkt) {
                    let _ = send.write_all(&encoded).await;
                }
            }
            let _ = send.finish();
            let _ = send.stopped().await;
            Ok(())
        }
    }
}

/// Sends a single `VersionedPacket` over [`ALPN_DIRECT_MSG`] and returns any immediate `Ack` reply.
pub async fn send_direct_packet(
    endpoint: &AsrxEndpoint,
    target: impl Into<EndpointAddr>,
    packet: &VersionedPacket,
) -> P2pResult<Option<VersionedPacket>> {
    let encoded = encode_packet(packet)?;
    if encoded.len() > MAX_GOSSIP_PACKET_BYTES && matches!(packet.body, PacketBody::Message(_)) {
        return Err(P2pError::PolicyBlocked(
            "direct message packet exceeds 64 KiB cap".into(),
        ));
    }
    let conn = endpoint.connect_peer(target, ALPN_DIRECT_MSG).await?;
    let (mut send, mut recv) = conn
        .open_bi()
        .await
        .map_err(|e| P2pError::NetworkUnavailable(format!("open_bi failed: {e}")))?;
    send.write_all(&encoded)
        .await
        .map_err(|e| P2pError::NetworkUnavailable(format!("direct send write failed: {e}")))?;
    send.finish()
        .map_err(|e| P2pError::NetworkUnavailable(format!("direct send finish failed: {e}")))?;

    let reply_raw = tokio::time::timeout(
        Duration::from_secs(5),
        recv.read_to_end(MAX_DIRECT_FRAME_BYTES),
    )
    .await
    .map_err(|_| P2pError::NetworkUnavailable("direct ack timeout".into()))?
    .map_err(|e| P2pError::NetworkUnavailable(format!("direct ack read failed: {e}")))?;

    if reply_raw.is_empty() {
        return Ok(None);
    }
    let reply = decode_packet(&reply_raw, MAX_DIRECT_FRAME_BYTES)?;
    Ok(Some(reply))
}
