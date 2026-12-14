//! Portable identity, Argon2id + XChaCha20Poly1305 encrypted vault, BIP39 12/24-word backup,
//! encrypted backup file import/export, and multi-device `EndpointId` conflict protection.
//!
//! Zero Windows DPAPI and zero OS registry usage — 100% portable across Windows, macOS, Linux, Android.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use bip39::{Language, Mnemonic};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use iroh::{EndpointId, SecretKey};
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use crate::crypto::{blake3_hex, MasterStorageKey, RoomKeyCipher};
use crate::error::{P2pError, P2pResult};
use crate::network::policy::LocalDeviceIdentity;

const VAULT_FILE_MAGIC: &[u8; 4] = b"AXID";
const VAULT_FORMAT_VERSION: u8 = 1;
const VAULT_AAD: &[u8] = b"asrx-p2p-identity-vault-v1";
const BACKUP_AAD: &[u8] = b"asrx-p2p-encrypted-backup-v1";
const MNEMONIC_12_DERIVE_CONTEXT: &str = "asrx-p2p-bip39-12w-ed25519-v1";

/// BIP39 mnemonic length supported for identity backup & restore.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MnemonicStrength {
    /// 12 English words (128-bit entropy -> deterministic BLAKE3 KDF to 32-byte `SecretKey`).
    Words12,
    /// 24 English words (256-bit entropy -> exact 32-byte `SecretKey`).
    Words24,
}

/// Explicit safety warnings surfaced to the caller after importing an identity backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityWarning {
    MultiDeviceEndpointConflict {
        endpoint_id: String,
        message: String,
    },
}

/// Stored room key entry protected inside the portable encrypted vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredRoomKey {
    pub room_id: String,
    pub epoch: u64,
    pub key_bytes: [u8; 32],
}

/// Complete portable identity vault (per-device key + room keys).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentityVault {
    pub device_uuid: String,
    pub device_secret_key: [u8; 32],
    pub created_at: i64,
    pub room_keys: BTreeMap<String, StoredRoomKey>,
}

/// On-disk envelope for passphrase-encrypted or portable-key-encrypted vaults and backup files.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct EncryptedVaultFile {
    magic: [u8; 4],
    version: u8,
    uses_master_passphrase: bool,
    argon2_salt: [u8; 16],
    ciphertext: Vec<u8>,
}

/// Result of importing a BIP39 seed or encrypted backup file.
#[derive(Debug, Clone)]
pub struct RestoredIdentity {
    pub vault: IdentityVault,
    pub warnings: Vec<IdentityWarning>,
}

impl IdentityVault {
    /// Generates a brand-new unique per-device identity so each PC/macOS/Android has its own `EndpointId`.
    pub fn generate_unique_device(now_ts: i64) -> P2pResult<Self> {
        let local = LocalDeviceIdentity::generate_new(now_ts)?;
        Ok(Self {
            device_uuid: local.device_uuid,
            device_secret_key: local.secret_key_bytes,
            created_at: now_ts,
            room_keys: BTreeMap::new(),
        })
    }

    pub fn from_secret_bytes(secret_key: [u8; 32], now_ts: i64) -> P2pResult<Self> {
        let mut uuid_bytes = [0u8; 16];
        getrandom::getrandom(&mut uuid_bytes)
            .map_err(|e| P2pError::Crypto(format!("device uuid CSPRNG failed: {e}")))?;
        Ok(Self {
            device_uuid: blake3_hex(&uuid_bytes)[..32].to_string(),
            device_secret_key: secret_key,
            created_at: now_ts,
            room_keys: BTreeMap::new(),
        })
    }

    pub fn to_iroh_secret_key(&self) -> SecretKey {
        SecretKey::from_bytes(&self.device_secret_key)
    }

    pub fn endpoint_id(&self) -> EndpointId {
        self.to_iroh_secret_key().public()
    }

    pub fn endpoint_id_hex(&self) -> String {
        let vk = SigningKey::from_bytes(&self.device_secret_key).verifying_key();
        hex_encode(vk.as_bytes())
    }

    pub fn signing_key(&self) -> SigningKey {
        SigningKey::from_bytes(&self.device_secret_key)
    }

    pub fn sign_bytes(&self, payload: &[u8]) -> Vec<u8> {
        self.signing_key().sign(payload).to_bytes().to_vec()
    }

    pub fn to_local_device_identity(&self) -> LocalDeviceIdentity {
        LocalDeviceIdentity {
            device_uuid: self.device_uuid.clone(),
            secret_key_bytes: self.device_secret_key,
            public_endpoint_id_hex: self.endpoint_id_hex(),
            created_at: self.created_at,
        }
    }

    pub fn upsert_room_key(&mut self, room_id: impl Into<String>, epoch: u64, key_bytes: [u8; 32]) {
        let id = room_id.into();
        self.room_keys.insert(
            id.clone(),
            StoredRoomKey {
                room_id: id,
                epoch,
                key_bytes,
            },
        );
    }

    pub fn room_key(&self, room_id: &str) -> Option<&StoredRoomKey> {
        self.room_keys.get(room_id)
    }

    /// Saves the vault atomically to disk using `Argon2id` + `XChaCha20Poly1305` when `master_passphrase`
    /// is provided, or using a caller-supplied portable `MasterStorageKey` otherwise.
    pub fn save_to_disk(
        &self,
        path: &Path,
        master_passphrase: Option<&str>,
        fallback_portable_key: Option<&MasterStorageKey>,
    ) -> P2pResult<()> {
        let bytes = encode_encrypted_vault(
            self,
            VAULT_AAD,
            master_passphrase,
            fallback_portable_key,
        )?;
        atomic_write(path, &bytes)
    }

    /// Loads a portable vault from disk. If `uses_master_passphrase` is true, `master_passphrase` is required.
    pub fn load_from_disk(
        path: &Path,
        master_passphrase: Option<&str>,
        fallback_portable_key: Option<&MasterStorageKey>,
    ) -> P2pResult<Self> {
        let raw = fs::read(path)?;
        decode_encrypted_vault(&raw, VAULT_AAD, master_passphrase, fallback_portable_key)
    }

    /// Exports an encrypted portable backup file protected by an explicit passphrase (`Argon2id` + `XChaCha20Poly1305`).
    pub fn export_encrypted_backup_file(&self, path: &Path, passphrase: &str) -> P2pResult<()> {
        if passphrase.trim().len() < 4 {
            return Err(P2pError::InvalidInput(
                "backup passphrase must be at least 4 characters".into(),
            ));
        }
        let bytes = encode_encrypted_vault(self, BACKUP_AAD, Some(passphrase), None)?;
        atomic_write(path, &bytes)
    }

    /// Imports an encrypted portable backup file and emits a mandatory multi-device `EndpointId` conflict warning.
    pub fn import_encrypted_backup_file(
        path: &Path,
        passphrase: &str,
    ) -> P2pResult<RestoredIdentity> {
        let raw = fs::read(path)?;
        let vault = decode_encrypted_vault(&raw, BACKUP_AAD, Some(passphrase), None)?;
        Ok(with_multi_device_warning(vault))
    }

    /// Exports a BIP39 English mnemonic (12 or 24 words).
    /// - `Words24` encodes the exact 32-byte `device_secret_key` directly (lossless).
    /// - `Words12` derives a 12-word phrase from fresh/stored 128-bit seed entropy and returns both
    ///   the phrase and the deterministically derived 32-byte key (use `generate_bip39_identity` for 12-word creation).
    pub fn export_bip39_24_words(&self) -> P2pResult<String> {
        let mnemonic = Mnemonic::from_entropy_in(Language::English, &self.device_secret_key)
            .map_err(|e| P2pError::Crypto(format!("BIP39 24-word encoding failed: {e}")))?;
        Ok(mnemonic.to_string())
    }

    /// Generates a fresh identity backed by either a 12-word or 24-word BIP39 English seed phrase.
    pub fn generate_with_bip39(
        strength: MnemonicStrength,
        now_ts: i64,
    ) -> P2pResult<(Self, String)> {
        let entropy_len = match strength {
            MnemonicStrength::Words12 => 16,
            MnemonicStrength::Words24 => 32,
        };
        let mut entropy = vec![0u8; entropy_len];
        getrandom::getrandom(&mut entropy)
            .map_err(|e| P2pError::Crypto(format!("BIP39 entropy CSPRNG failed: {e}")))?;
        let mnemonic = Mnemonic::from_entropy_in(Language::English, &entropy)
            .map_err(|e| P2pError::Crypto(format!("BIP39 generation failed: {e}")))?;
        let secret = secret_from_bip39_entropy(&entropy)?;
        entropy.zeroize();
        let vault = Self::from_secret_bytes(secret, now_ts)?;
        Ok((vault, mnemonic.to_string()))
    }

    /// Restores an identity from a 12-word or 24-word BIP39 English mnemonic phrase
    /// and always returns an explicit warning against running two devices simultaneously with the same `EndpointId`.
    pub fn restore_from_bip39(phrase: &str, now_ts: i64) -> P2pResult<RestoredIdentity> {
        let mnemonic = Mnemonic::parse_in_normalized(Language::English, phrase.trim())
            .map_err(|e| P2pError::InvalidInput(format!("invalid BIP39 seed phrase: {e}")))?;
        let word_count = mnemonic.word_count();
        if word_count != 12 && word_count != 24 {
            return Err(P2pError::InvalidInput(format!(
                "expected 12 or 24 BIP39 words, got {word_count}"
            )));
        }
        let mut entropy = mnemonic.to_entropy();
        let secret = secret_from_bip39_entropy(&entropy)?;
        entropy.zeroize();
        let vault = Self::from_secret_bytes(secret, now_ts)?;
        Ok(with_multi_device_warning(vault))
    }

    /// Detects whether a remote peer is announcing our own `EndpointId` with a different launch `session_nonce`.
    pub fn detect_session_conflict(
        &self,
        local_session_nonce: u64,
        remote_endpoint_id: &str,
        remote_session_nonce: u64,
    ) -> bool {
        let local_hex = self.endpoint_id_hex();
        let local_iroh = self.endpoint_id().to_string();
        let same_peer = remote_endpoint_id.eq_ignore_ascii_case(&local_hex)
            || remote_endpoint_id.eq_ignore_ascii_case(&local_iroh);
        same_peer && remote_session_nonce != local_session_nonce
    }
}

/// Verifies a raw 64-byte Ed25519 signature given a hex-encoded 32-byte public key or `iroh::EndpointId`.
pub fn verify_peer_signature(peer_id: &str, payload: &[u8], signature: &[u8]) -> P2pResult<()> {
    if signature.len() != 64 {
        return Err(P2pError::Crypto("invalid Ed25519 signature length".into()));
    }
    let pk_bytes = decode_peer_public_key(peer_id)?;
    let vk = VerifyingKey::from_bytes(&pk_bytes)
        .map_err(|e| P2pError::Crypto(format!("invalid Ed25519 public key: {e}")))?;
    let mut raw_sig = [0u8; 64];
    raw_sig.copy_from_slice(signature);
    let sig = Signature::from_bytes(&raw_sig);
    vk.verify_strict(payload, &sig)
        .map_err(|_| P2pError::Crypto("Ed25519 signature verification failed".into()))
}

/// Parses a peer ID either as 64-char hex or as an `iroh::EndpointId` string.
pub fn decode_peer_public_key(peer_id: &str) -> P2pResult<[u8; 32]> {
    let trimmed = peer_id.trim();
    if let Ok(eid) = trimmed.parse::<EndpointId>() {
        return Ok(*eid.as_bytes());
    }
    hex_decode_32(trimmed)
}

/// Generates a random 64-bit ephemeral `session_nonce` per application launch.
pub fn generate_session_nonce() -> P2pResult<u64> {
    let mut buf = [0u8; 8];
    getrandom::getrandom(&mut buf)
        .map_err(|e| P2pError::Crypto(format!("session nonce CSPRNG failed: {e}")))?;
    Ok(u64::from_le_bytes(buf))
}

fn secret_from_bip39_entropy(entropy: &[u8]) -> P2pResult<[u8; 32]> {
    match entropy.len() {
        32 => {
            let mut key = [0u8; 32];
            key.copy_from_slice(entropy);
            Ok(key)
        }
        16 => Ok(blake3::derive_key(MNEMONIC_12_DERIVE_CONTEXT, entropy)),
        other => Err(P2pError::InvalidInput(format!(
            "unsupported BIP39 entropy length: {other}"
        ))),
    }
}

fn with_multi_device_warning(vault: IdentityVault) -> RestoredIdentity {
    let eid = vault.endpoint_id().to_string();
    let warnings = vec![IdentityWarning::MultiDeviceEndpointConflict {
        endpoint_id: eid.clone(),
        message: format!(
            "Внимание: не запускайте два устройства одновременно с одинаковым EndpointId ({eid}). \
             Если вы переносите аккаунт на второе устройство, закройте старое или сгенерируйте \
             отдельный ключ устройства."
        ),
    }];
    RestoredIdentity { vault, warnings }
}

fn encode_encrypted_vault(
    vault: &IdentityVault,
    aad: &[u8],
    master_passphrase: Option<&str>,
    fallback_portable_key: Option<&MasterStorageKey>,
) -> P2pResult<Vec<u8>> {
    let mut plain =
        postcard::to_allocvec(vault).map_err(|e| P2pError::Codec(format!("vault encode: {e}")))?;
    let mut salt = [0u8; 16];
    getrandom::getrandom(&mut salt)
        .map_err(|e| P2pError::Crypto(format!("salt CSPRNG failed: {e}")))?;

    let (uses_master_passphrase, key) = match (master_passphrase, fallback_portable_key) {
        (Some(pass), _) if !pass.is_empty() => {
            (true, RoomKeyCipher::derive_key_argon2id(pass.as_bytes(), &salt)?)
        }
        (_, Some(k)) => (false, k.clone()),
        _ => {
            plain.zeroize();
            return Err(P2pError::InvalidInput(
                "either master_passphrase or fallback_portable_key must be provided".into(),
            ));
        }
    };

    let ciphertext = RoomKeyCipher::encrypt_portable_blob(&key, aad, &plain)?;
    plain.zeroize();

    let envelope = EncryptedVaultFile {
        magic: *VAULT_FILE_MAGIC,
        version: VAULT_FORMAT_VERSION,
        uses_master_passphrase,
        argon2_salt: salt,
        ciphertext,
    };
    postcard::to_allocvec(&envelope)
        .map_err(|e| P2pError::Codec(format!("vault envelope encode: {e}")))
}

fn decode_encrypted_vault(
    raw: &[u8],
    aad: &[u8],
    master_passphrase: Option<&str>,
    fallback_portable_key: Option<&MasterStorageKey>,
) -> P2pResult<IdentityVault> {
    let envelope: EncryptedVaultFile = postcard::from_bytes(raw)
        .map_err(|e| P2pError::Codec(format!("vault envelope decode: {e}")))?;
    if &envelope.magic != VAULT_FILE_MAGIC {
        return Err(P2pError::Crypto("invalid identity vault magic header".into()));
    }
    if envelope.version != VAULT_FORMAT_VERSION {
        return Err(P2pError::Crypto(format!(
            "unsupported identity vault version: {}",
            envelope.version
        )));
    }
    let key = if envelope.uses_master_passphrase {
        let pass = master_passphrase
            .filter(|p| !p.is_empty())
            .ok_or_else(|| P2pError::Crypto("master passphrase required to unlock vault".into()))?;
        RoomKeyCipher::derive_key_argon2id(pass.as_bytes(), &envelope.argon2_salt)?
    } else {
        fallback_portable_key
            .cloned()
            .ok_or_else(|| P2pError::Crypto("portable storage key required to unlock vault".into()))?
    };

    let mut plain = RoomKeyCipher::decrypt_portable_blob(&key, aad, &envelope.ciphertext)?;
    let vault: IdentityVault = postcard::from_bytes(&plain)
        .map_err(|e| P2pError::Codec(format!("vault payload decode: {e}")))?;
    plain.zeroize();
    Ok(vault)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> P2pResult<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn hex_decode_32(hex: &str) -> P2pResult<[u8; 32]> {
    if hex.len() != 64 {
        return Err(P2pError::InvalidInput(format!(
            "expected 64-char hex or EndpointId, got {} chars",
            hex.len()
        )));
    }
    let mut out = [0u8; 32];
    let bytes = hex.as_bytes();
    for i in 0..32 {
        let hi = hex_nibble(bytes[i * 2])?;
        let lo = hex_nibble(bytes[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_nibble(b: u8) -> P2pResult<u8> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(P2pError::InvalidInput("invalid hex character in peer id".into())),
    }
}
