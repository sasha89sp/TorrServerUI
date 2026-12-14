use serde::{Deserialize, Serialize};

use crate::crypto::{blake3_hex, GuardianKey, GuardianSignature, QuorumKeySet};
use crate::error::{P2pError, P2pResult};

/// System gossip topic carrying verified update manifests (`AppRelease`, `IndexSnapshot`, `DynamicConfig`, `MaintainerRotation`).
pub fn system_updates_topic() -> [u8; 32] {
    *blake3::hash(b"asrx:system:updates:v1").as_bytes()
}

/// Built-in bootstrap maintainer pool (N=3, M=2 default) compiled into AsrX.
/// Can be cleanly rotated at runtime via M-of-N signed `MaintainerRotation` manifests.
pub const DEFAULT_MAINTAINER_KEY_IDS: &[&str] = &[
    "maintainer-alpha",
    "maintainer-beta",
    "maintainer-gamma",
];

pub const DEFAULT_MAINTAINER_HEX_PUBKEYS: &[&str] = &[
    "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a",
    "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c",
    "fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025",
];

pub const DEFAULT_MAINTAINER_THRESHOLD: u8 = 2;

/// Constructs the built-in maintainer `QuorumKeySet` without panicking.
pub fn default_maintainer_keyset() -> P2pResult<QuorumKeySet> {
    let mut guardians = Vec::with_capacity(DEFAULT_MAINTAINER_HEX_PUBKEYS.len());
    for (idx, hex_pk) in DEFAULT_MAINTAINER_HEX_PUBKEYS.iter().enumerate() {
        let pk = decode_hex_32(hex_pk)?;
        let id = DEFAULT_MAINTAINER_KEY_IDS
            .get(idx)
            .copied()
            .unwrap_or("maintainer")
            .to_string();
        guardians.push(GuardianKey {
            id,
            public_key_ed25519: pk,
        });
    }
    Ok(QuorumKeySet {
        epoch: 1,
        threshold_m: DEFAULT_MAINTAINER_THRESHOLD,
        guardians,
    })
}

pub fn decode_hex_32(raw: &str) -> P2pResult<[u8; 32]> {
    let clean = raw.trim();
    if clean.len() != 64 {
        return Err(P2pError::QuorumFailed(format!(
            "expected 64 hex chars for Ed25519 pubkey, got {}",
            clean.len()
        )));
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        let byte = u8::from_str_radix(&clean[i * 2..i * 2 + 2], 16)
            .map_err(|_| P2pError::QuorumFailed("invalid hex in maintainer pubkey".into()))?;
        out[i] = byte;
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootstrapPeer {
    pub endpoint_id: String,
    pub relay_url: Option<String>,
    pub region: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexSnapshotManifest {
    pub snapshot_id: String,
    pub epoch: u64,
    /// `"base"` = mandatory RuTor + Music offline fallback; other values = optional tracker packs.
    pub pack_id: String,
    pub zst_blake3: String,
    pub zst_size_bytes: u64,
    pub record_count: u64,
    pub mirrors: Vec<String>,
    pub p2p_blob_hash: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexDeltaManifest {
    pub delta_id: String,
    pub from_epoch: u64,
    pub to_epoch: u64,
    pub zst_blake3: String,
    pub zst_size_bytes: u64,
    pub mirrors: Vec<String>,
    pub p2p_blob_hash: Option<String>,
}

/// Cold-start manifest (`bootstrap.json`) signed by an M-of-N guardian quorum.
/// Retrieved from an editable GitHub Releases repo, backup mirrors, or DNS TXT (via `VpnBackend` if needed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootstrapConfig {
    pub schema_version: u16,
    pub epoch: u64,
    pub issued_at: i64,
    pub peers: Vec<BootstrapPeer>,
    pub relays: Vec<String>,
    pub base_index: IndexSnapshotManifest,
    pub optional_indexes: Vec<IndexSnapshotManifest>,
    pub latest_deltas: Vec<IndexDeltaManifest>,
    pub tracker_mirrors_override: Vec<(String, Vec<String>)>,
}

impl Default for BootstrapConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            epoch: 0,
            issued_at: 0,
            peers: Vec::new(),
            relays: Vec::new(),
            base_index: IndexSnapshotManifest::default(),
            optional_indexes: Vec::new(),
            latest_deltas: Vec::new(),
            tracker_mirrors_override: Vec::new(),
        }
    }
}

/// Signed dynamic configuration distributed over gossip/bootstrap with anti-rollback epoch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DynamicConfig {
    pub epoch: u64,
    pub issued_at: i64,
    pub min_supported_protocol: u16,
    pub relay_urls: Vec<String>,
    pub quarantine_min_peers: u32,
    pub tracker_mirrors_override: Vec<(String, Vec<String>)>,
}

/// Signed application binary release delivered via GitHub Releases or `files.rs` P2P wave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRelease {
    pub version: String,
    pub changelog: String,
    pub blake3_hash: String,
    pub file_size: u64,
    pub platform: String,
    pub rotation_epoch: u64,
    pub download_urls: Vec<String>,
    pub signatures: Vec<GuardianSignature>,
}

impl AppRelease {
    pub fn canonical_bytes(&self) -> P2pResult<Vec<u8>> {
        let view = (
            "asrx-app-release-v1",
            &self.version,
            &self.changelog,
            &self.blake3_hash,
            self.file_size,
            &self.platform,
            self.rotation_epoch,
            &self.download_urls,
        );
        serde_json::to_vec(&view).map_err(|e| P2pError::Codec(e.to_string()))
    }
}

/// Signed offline torrent index snapshot or delta metadata (`IndexSnapshot`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexSnapshot {
    pub index_version: u64,
    pub is_delta: bool,
    pub base_version: u64,
    pub blake3_hash: String,
    pub file_size: u64,
    pub download_urls: Vec<String>,
    pub signatures: Vec<GuardianSignature>,
}

impl IndexSnapshot {
    pub fn canonical_bytes(&self) -> P2pResult<Vec<u8>> {
        let view = (
            "asrx-index-snapshot-v1",
            self.index_version,
            self.is_delta,
            self.base_version,
            &self.blake3_hash,
            self.file_size,
            &self.download_urls,
        );
        serde_json::to_vec(&view).map_err(|e| P2pError::Codec(e.to_string()))
    }
}

/// Signed dynamic community configuration synchronized with AsrX's mirror/relay lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DynamicConfigManifest {
    pub config_version: u64,
    pub jacred_urls: Vec<String>,
    pub rutor_mirrors: Vec<String>,
    pub custom_relays: Vec<String>,
    pub official_rooms: Vec<String>,
    pub trust_anchors: Vec<GuardianKey>,
    pub signatures: Vec<GuardianSignature>,
}

impl DynamicConfigManifest {
    pub fn canonical_bytes(&self) -> P2pResult<Vec<u8>> {
        let view = (
            "asrx-dynamic-config-v1",
            self.config_version,
            &self.jacred_urls,
            &self.rutor_mirrors,
            &self.custom_relays,
            &self.official_rooms,
            &self.trust_anchors,
        );
        serde_json::to_vec(&view).map_err(|e| P2pError::Codec(e.to_string()))
    }

    /// Converts into `DynamicConfig` so network/mirror layers consume both schemas seamlessly.
    pub fn to_dynamic_config(&self, issued_at: i64) -> DynamicConfig {
        let mut overrides = Vec::new();
        if !self.rutor_mirrors.is_empty() {
            overrides.push(("rutor".to_string(), self.rutor_mirrors.clone()));
        }
        if !self.jacred_urls.is_empty() {
            overrides.push(("jacred".to_string(), self.jacred_urls.clone()));
        }
        DynamicConfig {
            epoch: self.config_version,
            issued_at,
            min_supported_protocol: crate::PROTOCOL_VERSION,
            relay_urls: self.custom_relays.clone(),
            quarantine_min_peers: 3,
            tracker_mirrors_override: overrides,
        }
    }
}

/// Signed maintainer pool rotation manifest (`MaintainerRotation`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaintainerRotation {
    pub rotation_epoch: u64,
    pub new_pubkeys: Vec<GuardianKey>,
    pub new_threshold: u8,
    pub signatures: Vec<GuardianSignature>,
}

impl MaintainerRotation {
    pub fn canonical_bytes(&self) -> P2pResult<Vec<u8>> {
        let view = (
            "asrx-maintainer-rotation-v1",
            self.rotation_epoch,
            &self.new_pubkeys,
            self.new_threshold,
        );
        serde_json::to_vec(&view).map_err(|e| P2pError::Codec(e.to_string()))
    }
}

/// Envelope circulated on the system updates gossip topic (`system_updates_topic()`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignedUpdateAnnouncement {
    AppRelease(AppRelease),
    IndexSnapshot(IndexSnapshot),
    DynamicConfig(DynamicConfigManifest),
    MaintainerRotation(MaintainerRotation),
}

pub fn normalize_blake3_hex(raw: &str) -> P2pResult<String> {
    let clean = raw.trim().to_ascii_lowercase();
    if clean.len() != 64 || !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(P2pError::Validation(format!(
            "invalid blake3 hex digest: expected 64 hex chars, got {}",
            clean.len()
        )));
    }
    Ok(clean)
}

pub fn announcement_digest_id(item: &SignedUpdateAnnouncement) -> P2pResult<String> {
    let raw = match item {
        SignedUpdateAnnouncement::AppRelease(r) => r.canonical_bytes()?,
        SignedUpdateAnnouncement::IndexSnapshot(s) => s.canonical_bytes()?,
        SignedUpdateAnnouncement::DynamicConfig(d) => d.canonical_bytes()?,
        SignedUpdateAnnouncement::MaintainerRotation(m) => m.canonical_bytes()?,
    };
    Ok(blake3_hex(&raw))
}
