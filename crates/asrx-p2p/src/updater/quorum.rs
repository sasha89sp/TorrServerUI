use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use ed25519_dalek::{Signer, SigningKey};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::crypto::{verify_quorum_bytes, GuardianSignature, QuorumKeySet, QuorumSigned};
use crate::error::{P2pError, P2pResult};
use crate::updater::manifests::{
    normalize_blake3_hex, AppRelease, BootstrapConfig, DynamicConfig, DynamicConfigManifest,
    IndexSnapshot, MaintainerRotation,
};

/// Persisted anti-rollback state for M-of-N verified updates and maintainer key rotation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdaterRollbackState {
    pub config_version: u64,
    pub index_version: u64,
    pub rotation_epoch: u64,
    pub last_app_version: String,
    pub key_set: QuorumKeySet,
}

/// Checks peer-reported `rotation_epoch` consensus before allowing an `AppRelease` to proceed,
/// blocking forked or stale maintainer pools.
#[derive(Debug, Clone, Default)]
pub struct RotationEpochConsensus {
    peer_epochs: HashMap<String, u64>,
}

impl RotationEpochConsensus {
    pub fn record_peer_epoch(&mut self, peer_id: impl Into<String>, epoch: u64) {
        let pid = peer_id.into();
        self.peer_epochs
            .entry(pid)
            .and_modify(|cur| *cur = (*cur).max(epoch))
            .or_insert(epoch);
    }

    pub fn highest_peer_epoch(&self) -> Option<u64> {
        self.peer_epochs.values().copied().max()
    }

    /// Requires at least `min_confirming_peers` (0 when cold-starting offline) and rejects any
    /// `AppRelease` whose `rotation_epoch` is strictly behind peer consensus.
    pub fn verify_release_epoch(
        &self,
        local_rotation_epoch: u64,
        release_rotation_epoch: u64,
        min_confirming_peers: usize,
    ) -> P2pResult<()> {
        if release_rotation_epoch < local_rotation_epoch {
            return Err(P2pError::QuorumFailed(format!(
                "AppRelease rotation_epoch {release_rotation_epoch} < local {local_rotation_epoch}"
            )));
        }
        if min_confirming_peers > 0 {
            let matching_or_newer = self
                .peer_epochs
                .values()
                .filter(|&&e| e >= release_rotation_epoch)
                .count();
            if let Some(max_seen) = self.highest_peer_epoch() {
                if max_seen > release_rotation_epoch {
                    return Err(P2pError::QuorumFailed(format!(
                        "AppRelease rotation_epoch {release_rotation_epoch} stale vs peer consensus {max_seen}"
                    )));
                }
            }
            if matching_or_newer < min_confirming_peers {
                return Err(P2pError::QuorumFailed(format!(
                    "insufficient peers confirming rotation_epoch {release_rotation_epoch}: got {matching_or_newer}, need {min_confirming_peers}"
                )));
            }
        }
        Ok(())
    }
}

/// Verifies M-of-N Ed25519 quorum signatures and strictly monotonic anti-rollback versions.
#[derive(Debug, Clone)]
pub struct QuorumVerifier {
    pub key_set: QuorumKeySet,
    pub min_accepted_epoch: u64,
    pub state: UpdaterRollbackState,
}

impl QuorumVerifier {
    pub fn new(key_set: QuorumKeySet, min_accepted_epoch: u64) -> Self {
        let state = UpdaterRollbackState {
            config_version: min_accepted_epoch,
            index_version: min_accepted_epoch,
            rotation_epoch: key_set.epoch.max(1),
            last_app_version: String::new(),
            key_set: key_set.clone(),
        };
        Self {
            key_set,
            min_accepted_epoch,
            state,
        }
    }

    pub fn from_state(state: UpdaterRollbackState) -> Self {
        let min_ep = state.config_version.min(state.index_version);
        Self {
            key_set: state.key_set.clone(),
            min_accepted_epoch: min_ep,
            state,
        }
    }

    pub fn load_or_init_state(path: &Path, fallback_keys: QuorumKeySet) -> P2pResult<Self> {
        if path.is_file() {
            let raw = fs::read(path)?;
            let state: UpdaterRollbackState =
                serde_json::from_slice(&raw).map_err(|e| P2pError::Codec(e.to_string()))?;
            return Ok(Self::from_state(state));
        }
        Ok(Self::new(fallback_keys, 0))
    }

    pub fn save_state(&self, path: &Path) -> P2pResult<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let json =
            serde_json::to_vec_pretty(&self.state).map_err(|e| P2pError::Codec(e.to_string()))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path)?;
        Ok(())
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

    pub fn verify_dynamic_config_manifest(
        &mut self,
        manifest: &DynamicConfigManifest,
    ) -> P2pResult<()> {
        let bytes = manifest.canonical_bytes()?;
        verify_quorum_bytes(&bytes, &manifest.signatures, &self.key_set)?;
        if manifest.config_version <= self.state.config_version {
            return Err(P2pError::QuorumFailed(format!(
                "DynamicConfig rollback rejected: version {} <= current {}",
                manifest.config_version, self.state.config_version
            )));
        }
        self.state.config_version = manifest.config_version;
        Ok(())
    }

    pub fn verify_index_snapshot(&mut self, snap: &IndexSnapshot) -> P2pResult<()> {
        let _ = normalize_blake3_hex(&snap.blake3_hash)?;
        let bytes = snap.canonical_bytes()?;
        verify_quorum_bytes(&bytes, &snap.signatures, &self.key_set)?;
        if snap.index_version <= self.state.index_version {
            return Err(P2pError::QuorumFailed(format!(
                "IndexSnapshot rollback rejected: index_version {} <= current {}",
                snap.index_version, self.state.index_version
            )));
        }
        if snap.is_delta && snap.base_version != self.state.index_version {
            return Err(P2pError::QuorumFailed(format!(
                "IndexSnapshot delta base_version {} != current {}",
                snap.base_version, self.state.index_version
            )));
        }
        self.state.index_version = snap.index_version;
        Ok(())
    }

    pub fn verify_app_release(
        &self,
        release: &AppRelease,
        consensus: Option<(&RotationEpochConsensus, usize)>,
    ) -> P2pResult<()> {
        let _ = normalize_blake3_hex(&release.blake3_hash)?;
        if release.file_size < 1024 {
            return Err(P2pError::Validation(
                "AppRelease file_size is unexpectedly small".into(),
            ));
        }
        let bytes = release.canonical_bytes()?;
        verify_quorum_bytes(&bytes, &release.signatures, &self.key_set)?;
        if let Some((peers, min_peers)) = consensus {
            peers.verify_release_epoch(
                self.state.rotation_epoch,
                release.rotation_epoch,
                min_peers,
            )?;
        } else if release.rotation_epoch < self.state.rotation_epoch {
            return Err(P2pError::QuorumFailed(format!(
                "AppRelease rotation_epoch {} < local {}",
                release.rotation_epoch, self.state.rotation_epoch
            )));
        }
        Ok(())
    }

    pub fn apply_maintainer_rotation(&mut self, rot: &MaintainerRotation) -> P2pResult<()> {
        if rot.new_pubkeys.is_empty()
            || rot.new_threshold == 0
            || usize::from(rot.new_threshold) > rot.new_pubkeys.len()
        {
            return Err(P2pError::QuorumFailed(
                "invalid MaintainerRotation keyset threshold or empty pubkeys".into(),
            ));
        }
        let unique_ids: HashSet<&str> = rot.new_pubkeys.iter().map(|k| k.id.as_str()).collect();
        if unique_ids.len() != rot.new_pubkeys.len() {
            return Err(P2pError::QuorumFailed(
                "duplicate guardian IDs in MaintainerRotation".into(),
            ));
        }
        if rot.rotation_epoch <= self.state.rotation_epoch {
            return Err(P2pError::QuorumFailed(format!(
                "MaintainerRotation rollback rejected: epoch {} <= current {}",
                rot.rotation_epoch, self.state.rotation_epoch
            )));
        }
        let bytes = rot.canonical_bytes()?;
        verify_quorum_bytes(&bytes, &rot.signatures, &self.key_set)?;

        let next_keys = QuorumKeySet {
            epoch: rot.rotation_epoch,
            threshold_m: rot.new_threshold,
            guardians: rot.new_pubkeys.clone(),
        };
        self.key_set = next_keys.clone();
        self.state.key_set = next_keys;
        self.state.rotation_epoch = rot.rotation_epoch;
        Ok(())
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

/// Utility helper to produce M-of-N Ed25519 signatures over arbitrary canonical manifest bytes.
pub fn sign_canonical_bytes(
    canonical: &[u8],
    signers: &[(&str, &SigningKey)],
) -> Vec<GuardianSignature> {
    signers
        .iter()
        .map(|(id, sk)| GuardianSignature {
            guardian_id: (*id).to_string(),
            signature_ed25519: sk.sign(canonical).to_bytes().to_vec(),
        })
        .collect()
}
