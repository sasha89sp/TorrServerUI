use std::fs;
use std::path::Path;

use ed25519_dalek::SigningKey;
use serde::{Deserialize, Serialize};

use crate::crypto::{blake3_hex, MasterStorageKey, RoomKeyCipher};
use crate::error::{P2pError, P2pResult};

const DEVICE_IDENTITY_AAD: &[u8] = b"asrx-p2p-device-identity-v1";

/// User and platform runtime policy controlling Eco-mode, privacy relay-only mode, and Android constraints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P2pRuntimePolicy {
    /// Master toggle "Включить P2P-сообщество (asrx-p2p)". Default: `false` (Eco-mode: 0 RAM/CPU).
    pub enabled: bool,
    /// When `true`, all P2P traffic goes strictly through `iroh` relays without direct IP exposure.
    pub relay_only: bool,
    /// On Android, background gossip / minimum seeding / index sync are restricted to unmetered Wi-Fi.
    pub android_wifi_only: bool,
    /// On Android, disallow background sync on battery when app is not foreground.
    pub allow_background_on_battery: bool,
    /// Upload cap in KiB/s for community seeding/blobs (0 = unlimited).
    pub max_upload_kib_s: u32,
}

impl Default for P2pRuntimePolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            relay_only: false,
            android_wifi_only: true,
            allow_background_on_battery: false,
            max_upload_kib_s: 512,
        }
    }
}

/// Live platform state fed from `PlatformCapabilities` / Android JNI into `P2pRuntimePolicy`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicePowerSnapshot {
    pub is_android: bool,
    pub is_unmetered_wifi: bool,
    pub is_foreground: bool,
    pub is_charging: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyDecision {
    Allow,
    Pause(&'static str),
}

impl P2pRuntimePolicy {
    /// Evaluates whether active P2P networking (iroh-gossip / seeding / index sync) may run right now.
    pub fn evaluate(&self, power: DevicePowerSnapshot) -> PolicyDecision {
        if !self.enabled {
            return PolicyDecision::Pause("P2P-сообщество выключено (Эко-режим)");
        }
        if power.is_android {
            if self.android_wifi_only && !power.is_unmetered_wifi {
                return PolicyDecision::Pause("Android: ожидание Wi-Fi (мобильная сеть)");
            }
            if !power.is_foreground && !power.is_charging && !self.allow_background_on_battery {
                return PolicyDecision::Pause(
                    "Android: пауза в фоне от батареи (работает открытым или на зарядке)",
                );
            }
        }
        PolicyDecision::Allow
    }
}

/// Per-device secret key persisted ONLY locally in `UserData/p2p/device_identity.enc`.
/// NEVER synced over WebDAV so concurrent PC / macOS / Android instances never collide on `EndpointId`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalDeviceIdentity {
    pub device_uuid: String,
    pub secret_key_bytes: [u8; 32],
    pub public_endpoint_id_hex: String,
    pub created_at: i64,
}

impl LocalDeviceIdentity {
    pub fn generate_new(now_ts: i64) -> P2pResult<Self> {
        let mut sk_bytes = [0u8; 32];
        let mut uuid_bytes = [0u8; 16];
        getrandom::getrandom(&mut sk_bytes)
            .map_err(|e| P2pError::Crypto(format!("device key CSPRNG failed: {e}")))?;
        getrandom::getrandom(&mut uuid_bytes)
            .map_err(|e| P2pError::Crypto(format!("device uuid CSPRNG failed: {e}")))?;
        let signing = SigningKey::from_bytes(&sk_bytes);
        let pub_hex = hex_encode(signing.verifying_key().as_bytes());
        let uuid_hex = blake3_hex(&uuid_bytes)[..32].to_string();
        Ok(Self {
            device_uuid: uuid_hex,
            secret_key_bytes: sk_bytes,
            public_endpoint_id_hex: pub_hex,
            created_at: now_ts,
        })
    }

    pub fn short_id(&self) -> String {
        self.public_endpoint_id_hex.chars().take(12).collect()
    }

    pub fn save_encrypted(&self, path: &Path, master: &MasterStorageKey) -> P2pResult<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let raw = postcard::to_allocvec(self).map_err(|e| P2pError::Codec(e.to_string()))?;
        let enc = RoomKeyCipher::encrypt_portable_blob(master, DEVICE_IDENTITY_AAD, &raw)?;
        let tmp = path.with_extension("enc.tmp");
        fs::write(&tmp, enc)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn load_or_create(
        path: &Path,
        master: &MasterStorageKey,
        now_ts: i64,
    ) -> P2pResult<Self> {
        if path.is_file() {
            let enc = fs::read(path)?;
            let raw = RoomKeyCipher::decrypt_portable_blob(master, DEVICE_IDENTITY_AAD, &enc)?;
            let parsed: Self =
                postcard::from_bytes(&raw).map_err(|e| P2pError::Codec(e.to_string()))?;
            return Ok(parsed);
        }
        let fresh = Self::generate_new(now_ts)?;
        fresh.save_encrypted(path, master)?;
        Ok(fresh)
    }

    /// Detects if another running device copied `UserData/` and is announcing our own `EndpointId`
    /// with a different ephemeral `session_nonce`.
    pub fn is_session_conflict(
        &self,
        local_session_nonce: u64,
        remote_endpoint_id: &str,
        remote_session_nonce: u64,
    ) -> bool {
        remote_endpoint_id.eq_ignore_ascii_case(&self.public_endpoint_id_hex)
            && remote_session_nonce != local_session_nonce
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}
