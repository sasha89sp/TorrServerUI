//! Priority peer discovery:
//! 1. Known contacts (`EndpointId` / manual `IP:port`) via `MemoryLookup`,
//! 2. Offline LAN multicast / mDNS-style discovery (works with zero internet),
//! 3. `iroh` DHT / Pkarr & relay fallback.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use iroh::{EndpointAddr, EndpointId};
use serde::{Deserialize, Serialize};
use tokio::net::UdpSocket;
use tokio::sync::watch;

use crate::error::{P2pError, P2pResult};
use crate::hlc::current_wall_ms;
use crate::network::endpoint::AsrxEndpoint;
use crate::network::identity::{verify_peer_signature, IdentityVault};

/// Multicast group & UDP port for offline LAN peer announcements.
pub const LAN_MULTICAST_IPV4: Ipv4Addr = Ipv4Addr::new(239, 255, 77, 77);
pub const LAN_DISCOVERY_PORT: u16 = 41955;
const LAN_BEACON_MAX_BYTES: usize = 2048;
const LAN_BEACON_TTL_MS: u64 = 120_000;

/// Strict discovery resolution priority order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DiscoveryTier {
    /// Priority 1: Explicitly known contacts (`EndpointId` + optional `IP:port`).
    KnownContact = 1,
    /// Priority 2: Local Area Network (mDNS / UDP multicast) — works 100% offline.
    LanMdns = 2,
    /// Priority 3: Global `iroh` DHT / Pkarr / relay resolution.
    IrohDhtRelay = 3,
}

/// Candidate address resolved by [`DiscoveryManager`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredPeer {
    pub endpoint_id: EndpointId,
    pub tier: DiscoveryTier,
    pub direct_addrs: Vec<SocketAddr>,
    pub relay_url: Option<String>,
    pub last_seen_ms: u64,
}

impl DiscoveredPeer {
    pub fn to_endpoint_addr(&self) -> EndpointAddr {
        let mut addr = EndpointAddr::new(self.endpoint_id);
        for sock in &self.direct_addrs {
            addr = addr.with_ip_addr(*sock);
        }
        if let Some(raw_relay) = &self.relay_url {
            if let Ok(parsed) = raw_relay.parse() {
                addr = addr.with_relay_url(parsed);
            }
        }
        addr
    }
}

/// Signed LAN beacon broadcast over UDP multicast for zero-internet local discovery.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanBeaconPacket {
    pub version: u8,
    pub endpoint_id_hex: String,
    pub iroh_endpoint_id: String,
    pub direct_addrs: Vec<SocketAddr>,
    pub timestamp_ms: u64,
    pub signature: Vec<u8>,
}

impl LanBeaconPacket {
    pub fn create_signed(identity: &IdentityVault, direct_addrs: Vec<SocketAddr>) -> Self {
        let endpoint_id_hex = identity.endpoint_id_hex();
        let iroh_endpoint_id = identity.endpoint_id().to_string();
        let timestamp_ms = current_wall_ms();
        let sign_payload = beacon_signing_bytes(&endpoint_id_hex, &direct_addrs, timestamp_ms);
        let signature = identity.sign_bytes(&sign_payload);
        Self {
            version: 1,
            endpoint_id_hex,
            iroh_endpoint_id,
            direct_addrs,
            timestamp_ms,
            signature,
        }
    }

    pub fn verify_and_extract(&self, now_ms: u64) -> P2pResult<EndpointAddr> {
        if self.version != 1 {
            return Err(P2pError::InvalidInput("unsupported LAN beacon version".into()));
        }
        let skew = now_ms.abs_diff(self.timestamp_ms);
        if skew > LAN_BEACON_TTL_MS {
            return Err(P2pError::PolicyBlocked("stale LAN beacon dropped".into()));
        }
        let sign_payload =
            beacon_signing_bytes(&self.endpoint_id_hex, &self.direct_addrs, self.timestamp_ms);
        verify_peer_signature(&self.endpoint_id_hex, &sign_payload, &self.signature)?;
        let eid: EndpointId = self
            .iroh_endpoint_id
            .parse()
            .map_err(|e| P2pError::InvalidInput(format!("invalid beacon EndpointId: {e}")))?;
        let mut addr = EndpointAddr::new(eid);
        for sock in &self.direct_addrs {
            addr = addr.with_ip_addr(*sock);
        }
        Ok(addr)
    }
}

/// Manages 3-tier peer discovery (Known Contacts -> LAN Multicast/mDNS -> `iroh` DHT/Relay)
/// and automatically feeds verified addresses into `AsrxEndpoint`'s `MemoryLookup`.
#[derive(Clone)]
pub struct DiscoveryManager {
    endpoint: AsrxEndpoint,
    known_contacts: Arc<RwLock<HashMap<EndpointId, DiscoveredPeer>>>,
    lan_peers: Arc<RwLock<HashMap<EndpointId, DiscoveredPeer>>>,
    dht_peers: Arc<RwLock<HashMap<EndpointId, DiscoveredPeer>>>,
}

impl DiscoveryManager {
    pub fn new(endpoint: AsrxEndpoint) -> Self {
        Self {
            endpoint,
            known_contacts: Arc::new(RwLock::new(HashMap::new())),
            lan_peers: Arc::new(RwLock::new(HashMap::new())),
            dht_peers: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Tier 1: Registers a known contact (`EndpointId` + optional `IP:port` + optional relay URL).
    pub fn add_known_contact(
        &self,
        endpoint_id: EndpointId,
        direct_addrs: Vec<SocketAddr>,
        relay_url: Option<String>,
    ) {
        let entry = DiscoveredPeer {
            endpoint_id,
            tier: DiscoveryTier::KnownContact,
            direct_addrs,
            relay_url,
            last_seen_ms: current_wall_ms(),
        };
        let ep_addr = entry.to_endpoint_addr();
        self.endpoint.register_endpoint_addr(ep_addr);
        let mut guard = self.known_contacts.write().unwrap_or_else(|e| e.into_inner());
        guard.insert(endpoint_id, entry);
    }

    /// Tier 2: Records a verified LAN-discovered peer into local cache and `MemoryLookup`.
    pub fn ingest_lan_beacon(&self, beacon: &LanBeaconPacket) -> P2pResult<Option<EndpointAddr>> {
        let now_ms = current_wall_ms();
        let ep_addr = beacon.verify_and_extract(now_ms)?;
        if ep_addr.id == self.endpoint.id() {
            return Ok(None);
        }
        let entry = DiscoveredPeer {
            endpoint_id: ep_addr.id,
            tier: DiscoveryTier::LanMdns,
            direct_addrs: beacon.direct_addrs.clone(),
            relay_url: None,
            last_seen_ms: now_ms,
        };
        if !self.endpoint.is_relay_only() {
            self.endpoint.register_endpoint_addr(ep_addr.clone());
        }
        let mut guard = self.lan_peers.write().unwrap_or_else(|e| e.into_inner());
        guard.insert(ep_addr.id, entry);
        Ok(Some(ep_addr))
    }

    /// Tier 3: Registers a peer discovered via `iroh` DHT/Pkarr/bootstrap relay hints.
    pub fn register_dht_relay_hint(&self, endpoint_id: EndpointId, relay_url: Option<String>) {
        let entry = DiscoveredPeer {
            endpoint_id,
            tier: DiscoveryTier::IrohDhtRelay,
            direct_addrs: Vec::new(),
            relay_url,
            last_seen_ms: current_wall_ms(),
        };
        self.endpoint.register_endpoint_addr(entry.to_endpoint_addr());
        let mut guard = self.dht_peers.write().unwrap_or_else(|e| e.into_inner());
        guard.insert(endpoint_id, entry);
    }

    /// Resolves candidate routes for a target peer strictly in priority order:
    /// `KnownContact` -> `LanMdns` -> `IrohDhtRelay`.
    pub fn resolve_peer_candidates(&self, endpoint_id: EndpointId) -> Vec<DiscoveredPeer> {
        let mut candidates = Vec::new();
        if let Some(c) = self
            .known_contacts
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&endpoint_id)
            .cloned()
        {
            candidates.push(c);
        }
        if !self.endpoint.is_relay_only() {
            if let Some(c) = self
                .lan_peers
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .get(&endpoint_id)
                .cloned()
            {
                candidates.push(c);
            }
        }
        if let Some(c) = self
            .dht_peers
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&endpoint_id)
            .cloned()
        {
            candidates.push(c);
        } else {
            candidates.push(DiscoveredPeer {
                endpoint_id,
                tier: DiscoveryTier::IrohDhtRelay,
                direct_addrs: Vec::new(),
                relay_url: None,
                last_seen_ms: current_wall_ms(),
            });
        }
        candidates.sort_by_key(|c| c.tier);
        candidates
    }

    /// Lists all currently discovered offline LAN peers (excluding stale beacons).
    pub fn list_lan_peers(&self) -> Vec<DiscoveredPeer> {
        let now_ms = current_wall_ms();
        let guard = self.lan_peers.read().unwrap_or_else(|e| e.into_inner());
        guard
            .values()
            .filter(|p| now_ms.saturating_sub(p.last_seen_ms) <= LAN_BEACON_TTL_MS)
            .cloned()
            .collect()
    }

    /// Spawns background offline LAN UDP multicast discovery (disabled automatically in `relay-only` mode).
    /// Returns a `watch::Sender<bool>` handle; sending `true` stops the LAN task cleanly.
    pub fn spawn_lan_multicast_task(
        &self,
        identity: IdentityVault,
        announce_interval: Duration,
    ) -> P2pResult<watch::Sender<bool>> {
        let (stop_tx, mut stop_rx) = watch::channel(false);
        if self.endpoint.is_relay_only() {
            return Ok(stop_tx);
        }

        let mgr = self.clone();
        tokio::spawn(async move {
            let bind_addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, LAN_DISCOVERY_PORT);
            let socket = match UdpSocket::bind(bind_addr).await {
                Ok(s) => {
                    let _ = s.join_multicast_v4(LAN_MULTICAST_IPV4, Ipv4Addr::UNSPECIFIED);
                    let _ = s.set_multicast_loop_v4(true);
                    s
                }
                Err(_) => {
                    // Fallback to ephemeral port (e.g., second instance on same host) so beacons still broadcast.
                    let Ok(s) = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)).await else {
                        return;
                    };
                    let _ = s.set_multicast_loop_v4(true);
                    s
                }
            };

            let multicast_dest = SocketAddr::V4(SocketAddrV4::new(LAN_MULTICAST_IPV4, LAN_DISCOVERY_PORT));
            let mut recv_buf = vec![0u8; LAN_BEACON_MAX_BYTES];
            let mut ticker = tokio::time::interval(announce_interval.max(Duration::from_secs(2)));
            let mut last_unicast_reply: HashMap<SocketAddr, u64> = HashMap::new();

            loop {
                tokio::select! {
                    _ = stop_rx.changed() => {
                        if *stop_rx.borrow() {
                            break;
                        }
                    }
                    _ = ticker.tick() => {
                        let direct_addrs: Vec<SocketAddr> = mgr
                            .endpoint
                            .addr()
                            .ip_addrs()
                            .copied()
                            .collect();
                        if !direct_addrs.is_empty() {
                            let beacon = LanBeaconPacket::create_signed(&identity, direct_addrs);
                            if let Ok(bytes) = postcard::to_allocvec(&beacon) {
                                let _ = socket.send_to(&bytes, multicast_dest).await;
                            }
                        }
                    }
                    recv_res = socket.recv_from(&mut recv_buf) => {
                        if let Ok((len, src)) = recv_res {
                            if let Ok(beacon) = postcard::from_bytes::<LanBeaconPacket>(&recv_buf[..len]) {
                                if let Ok(Some(_)) = mgr.ingest_lan_beacon(&beacon) {
                                    // If sender is bound to an ephemeral port (e.g. second copy on same PC),
                                    // it cannot join multicast on LAN_DISCOVERY_PORT, so reply directly to `src`.
                                    let now_ms = current_wall_ms();
                                    let prev = last_unicast_reply.get(&src).copied().unwrap_or(0);
                                    if src.port() != LAN_DISCOVERY_PORT && now_ms.saturating_sub(prev) >= 5_000 {
                                        last_unicast_reply.insert(src, now_ms);
                                        if last_unicast_reply.len() > 128 {
                                            last_unicast_reply.retain(|_, ts| now_ms.saturating_sub(*ts) < 60_000);
                                        }
                                        let direct_addrs: Vec<SocketAddr> = mgr
                                            .endpoint
                                            .addr()
                                            .ip_addrs()
                                            .copied()
                                            .collect();
                                        if !direct_addrs.is_empty() {
                                            let reply = LanBeaconPacket::create_signed(&identity, direct_addrs);
                                            if let Ok(bytes) = postcard::to_allocvec(&reply) {
                                                let _ = socket.send_to(&bytes, src).await;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });

        Ok(stop_tx)
    }
}

fn beacon_signing_bytes(endpoint_id_hex: &str, addrs: &[SocketAddr], ts_ms: u64) -> Vec<u8> {
    let mut out = format!("asrx-lan-beacon-v1:{endpoint_id_hex}:{ts_ms}:").into_bytes();
    for addr in addrs {
        out.extend_from_slice(addr.to_string().as_bytes());
        out.push(b',');
    }
    out
}
