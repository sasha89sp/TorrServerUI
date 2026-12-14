use std::fs;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::crypto::{QuorumKeySet, QuorumSigned};
use crate::error::{P2pError, P2pResult};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootstrapPeer {
    pub endpoint_id: String,
    pub relay_url: Option<String>,
    pub region: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// Verifies M-of-N Ed25519 quorum signatures and monotonic anti-rollback epoch.
#[derive(Debug, Clone)]
pub struct QuorumVerifier {
    pub key_set: QuorumKeySet,
    pub min_accepted_epoch: u64,
}

impl QuorumVerifier {
    pub fn new(key_set: QuorumKeySet, min_accepted_epoch: u64) -> Self {
        Self {
            key_set,
            min_accepted_epoch,
        }
    }

    pub fn verify_bootstrap(
        &self,
        signed: &QuorumSigned<BootstrapConfig>,
    ) -> P2pResult<BootstrapConfig> {
        let cfg: BootstrapConfig = signed.verify_json(&self.key_set)?;
        if cfg.epoch < self.min_accepted_epoch {
            return Err(P2pError::QuorumFailed(format!(
                "bootstrap rollback rejected: epoch {} < min {}",
                cfg.epoch, self.min_accepted_epoch
            )));
        }
        Ok(cfg)
    }

    pub fn verify_dynamic_config(
        &self,
        signed: &QuorumSigned<DynamicConfig>,
    ) -> P2pResult<DynamicConfig> {
        let cfg: DynamicConfig = signed.verify_json(&self.key_set)?;
        if cfg.epoch < self.min_accepted_epoch {
            return Err(P2pError::QuorumFailed(format!(
                "dynamic config rollback rejected: epoch {} < min {}",
                cfg.epoch, self.min_accepted_epoch
            )));
        }
        Ok(cfg)
    }

    pub fn verify_generic<T: DeserializeOwned>(&self, signed: &QuorumSigned<T>) -> P2pResult<T> {
        signed.verify_json(&self.key_set)
    }

    /// Loads and re-verifies a cached `bootstrap_cache.json` from disk.
    pub fn load_verified_bootstrap_cache(&self, path: &Path) -> P2pResult<BootstrapConfig> {
        let raw = fs::read(path)?;
        let signed: QuorumSigned<BootstrapConfig> =
            serde_json::from_slice(&raw).map_err(|e| P2pError::Codec(e.to_string()))?;
        self.verify_bootstrap(&signed)
    }

    /// Saves a verified signed bootstrap envelope atomically to `bootstrap_cache.json`.
    pub fn save_verified_bootstrap_cache(
        &self,
        path: &Path,
        signed: &QuorumSigned<BootstrapConfig>,
    ) -> P2pResult<BootstrapConfig> {
        let verified = self.verify_bootstrap(signed)?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let json = serde_json::to_vec_pretty(signed).map_err(|e| P2pError::Codec(e.to_string()))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path)?;
        Ok(verified)
    }
}

pub type UpdaterFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Transport abstraction supplied by `crates/app` using `VpnBackend` (Direct -> AmneziaWG -> Tor).
pub trait BootstrapFetcher: Send + Sync {
    fn fetch_bytes<'a>(&'a self, urls: &'a [String]) -> UpdaterFuture<'a, P2pResult<Vec<u8>>>;
    fn fetch_dns_txt<'a>(&'a self, domain: &'a str) -> UpdaterFuture<'a, P2pResult<Vec<String>>>;
}

/// High-level index & bootstrap synchronization contract.
pub trait IndexSyncService: Send + Sync {
    fn refresh_bootstrap<'a>(
        &'a self,
        repo_and_mirrors: &'a [String],
    ) -> UpdaterFuture<'a, P2pResult<BootstrapConfig>>;

    fn sync_base_index<'a>(
        &'a self,
        manifest: &'a IndexSnapshotManifest,
    ) -> UpdaterFuture<'a, P2pResult<u64>>;

    fn apply_deltas<'a>(
        &'a self,
        deltas: &'a [IndexDeltaManifest],
    ) -> UpdaterFuture<'a, P2pResult<usize>>;
}
