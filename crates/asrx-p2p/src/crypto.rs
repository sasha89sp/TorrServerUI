use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::marker::PhantomData;
use std::path::Path;

use argon2::Argon2;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::error::{P2pError, P2pResult};

const CIPHER_VERSION_V1: u8 = 1;
const XNONCE_LEN: usize = 24;
const PORTABLE_MAGIC: &[u8; 4] = b"AXP2";

/// 32-byte symmetric master key kept in memory and wiped on drop.
/// Never touches Windows DPAPI or OS registry — 100% portable.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct MasterStorageKey([u8; 32]);

impl MasterStorageKey {
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn generate_random() -> P2pResult<Self> {
        let mut bytes = [0u8; 32];
        getrandom::getrandom(&mut bytes)
            .map_err(|e| P2pError::Crypto(format!("CSPRNG failed: {e}")))?;
        Ok(Self(bytes))
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// Pure-Rust XChaCha20Poly1305 cipher for `rooms.encrypted_room_key` and portable backups.
pub struct RoomKeyCipher;

impl RoomKeyCipher {
    /// Derives a 32-byte `MasterStorageKey` using Argon2id (portable across all OSes).
    pub fn derive_key_argon2id(passphrase: &[u8], salt: &[u8; 16]) -> P2pResult<MasterStorageKey> {
        let mut out = [0u8; 32];
        Argon2::default()
            .hash_password_into(passphrase, salt, &mut out)
            .map_err(|e| P2pError::Crypto(format!("Argon2id derivation failed: {e}")))?;
        Ok(MasterStorageKey(out))
    }

    /// Encrypts a 32-byte room key with XChaCha20Poly1305 bound to `(room_id, epoch)` as AAD.
    pub fn encrypt_room_key(
        master: &MasterStorageKey,
        room_id: &str,
        epoch: u64,
        plain_room_key: &[u8; 32],
    ) -> P2pResult<Vec<u8>> {
        let aad = build_room_aad(room_id, epoch);
        encrypt_xchacha(master, plain_room_key, &aad)
    }

    /// Decrypts a 32-byte room key verifying `(room_id, epoch)` AAD.
    pub fn decrypt_room_key(
        master: &MasterStorageKey,
        room_id: &str,
        epoch: u64,
        blob: &[u8],
    ) -> P2pResult<[u8; 32]> {
        let aad = build_room_aad(room_id, epoch);
        let plain = decrypt_xchacha(master, blob, &aad)?;
        if plain.len() != 32 {
            return Err(P2pError::Crypto(format!(
                "invalid decrypted room key length: {}",
                plain.len()
            )));
        }
        let mut key = [0u8; 32];
        key.copy_from_slice(&plain);
        Ok(key)
    }

    /// Encrypts an arbitrary portable blob (e.g. important auto-backup or device identity).
    pub fn encrypt_portable_blob(
        master: &MasterStorageKey,
        domain_aad: &[u8],
        plaintext: &[u8],
    ) -> P2pResult<Vec<u8>> {
        let enc = encrypt_xchacha(master, plaintext, domain_aad)?;
        let mut out = Vec::with_capacity(PORTABLE_MAGIC.len() + enc.len());
        out.extend_from_slice(PORTABLE_MAGIC);
        out.extend_from_slice(&enc);
        Ok(out)
    }

    /// Decrypts an arbitrary portable blob encrypted by `encrypt_portable_blob`.
    pub fn decrypt_portable_blob(
        master: &MasterStorageKey,
        domain_aad: &[u8],
        data: &[u8],
    ) -> P2pResult<Vec<u8>> {
        if data.len() < PORTABLE_MAGIC.len() || &data[..PORTABLE_MAGIC.len()] != PORTABLE_MAGIC {
            return Err(P2pError::Crypto(
                "invalid portable encrypted blob magic".into(),
            ));
        }
        decrypt_xchacha(master, &data[PORTABLE_MAGIC.len()..], domain_aad)
    }
}

fn build_room_aad(room_id: &str, epoch: u64) -> Vec<u8> {
    let mut aad = Vec::with_capacity(room_id.len() + 16);
    aad.extend_from_slice(b"asrx-room-v1:");
    aad.extend_from_slice(room_id.as_bytes());
    aad.push(b':');
    aad.extend_from_slice(&epoch.to_le_bytes());
    aad
}

fn encrypt_xchacha(
    master: &MasterStorageKey,
    plaintext: &[u8],
    aad: &[u8],
) -> P2pResult<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new(master.as_bytes().into());
    let mut nonce_bytes = [0u8; XNONCE_LEN];
    getrandom::getrandom(&mut nonce_bytes)
        .map_err(|e| P2pError::Crypto(format!("nonce CSPRNG failed: {e}")))?;
    let nonce = XNonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, Payload { msg: plaintext, aad })
        .map_err(|e| P2pError::Crypto(format!("XChaCha20Poly1305 encrypt failed: {e}")))?;
    let mut out = Vec::with_capacity(1 + XNONCE_LEN + ciphertext.len());
    out.push(CIPHER_VERSION_V1);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

fn decrypt_xchacha(master: &MasterStorageKey, blob: &[u8], aad: &[u8]) -> P2pResult<Vec<u8>> {
    if blob.len() < 1 + XNONCE_LEN + 16 {
        return Err(P2pError::Crypto("encrypted payload is truncated".into()));
    }
    if blob[0] != CIPHER_VERSION_V1 {
        return Err(P2pError::Crypto(format!(
            "unsupported cipher version {}",
            blob[0]
        )));
    }
    let cipher = XChaCha20Poly1305::new(master.as_bytes().into());
    let nonce = XNonce::from_slice(&blob[1..1 + XNONCE_LEN]);
    let ciphertext = &blob[1 + XNONCE_LEN..];
    cipher
        .decrypt(nonce, Payload { msg: ciphertext, aad })
        .map_err(|_| P2pError::Crypto("XChaCha20Poly1305 authentication failed".into()))
}

/// Computes lowercase hex BLAKE3 digest of a byte slice.
pub fn blake3_hex(data: &[u8]) -> String {
    blake3::hash(data).to_hex().to_string()
}

/// Computes lowercase hex BLAKE3 digest of a file using streaming 64 KiB reads.
pub fn blake3_file_hex(path: &Path) -> P2pResult<String> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

/// Public Ed25519 key of a single quorum guardian (No SPOF governance).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardianKey {
    pub id: String,
    pub public_key_ed25519: [u8; 32],
}

/// M-of-N guardian key set (e.g., 2-of-3 or 3-of-5) governing configs, bootstrap, and index snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuorumKeySet {
    pub epoch: u64,
    pub threshold_m: u8,
    pub guardians: Vec<GuardianKey>,
}

/// Single Ed25519 signature over canonical payload bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardianSignature {
    pub guardian_id: String,
    pub signature_ed25519: Vec<u8>,
}

/// Envelope carrying canonical payload bytes + M-of-N Ed25519 guardian signatures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuorumSigned<T> {
    pub payload_bytes: Vec<u8>,
    pub signatures: Vec<GuardianSignature>,
    #[serde(skip)]
    pub _marker: PhantomData<T>,
}

impl<T> QuorumSigned<T> {
    pub fn from_signed_bytes(
        payload_bytes: Vec<u8>,
        signatures: Vec<GuardianSignature>,
    ) -> Self {
        Self {
            payload_bytes,
            signatures,
            _marker: PhantomData,
        }
    }

    /// Signs a JSON-serializable payload with a slice of `(guardian_id, &SigningKey)`.
    pub fn sign_json(payload: &T, signers: &[(&str, &SigningKey)]) -> P2pResult<Self>
    where
        T: Serialize,
    {
        let payload_bytes =
            serde_json::to_vec(payload).map_err(|e| P2pError::Codec(e.to_string()))?;
        let signatures = signers
            .iter()
            .map(|(id, sk)| {
                let sig = sk.sign(&payload_bytes);
                GuardianSignature {
                    guardian_id: (*id).to_string(),
                    signature_ed25519: sig.to_bytes().to_vec(),
                }
            })
            .collect();
        Ok(Self::from_signed_bytes(payload_bytes, signatures))
    }

    /// Verifies that at least `key_set.threshold_m` distinct authorized guardians signed `payload_bytes`
    /// using strict Ed25519 verification, and deserializes the JSON payload.
    pub fn verify_json(&self, key_set: &QuorumKeySet) -> P2pResult<T>
    where
        T: DeserializeOwned,
    {
        verify_quorum_bytes(&self.payload_bytes, &self.signatures, key_set)?;
        serde_json::from_slice(&self.payload_bytes).map_err(|e| P2pError::Codec(e.to_string()))
    }
}

/// Verifies M-of-N Ed25519 quorum signatures over raw canonical bytes.
pub fn verify_quorum_bytes(
    payload_bytes: &[u8],
    signatures: &[GuardianSignature],
    key_set: &QuorumKeySet,
) -> P2pResult<usize> {
    if key_set.threshold_m == 0 || (key_set.threshold_m as usize) > key_set.guardians.len() {
        return Err(P2pError::QuorumFailed(format!(
            "invalid quorum threshold {}/{}",
            key_set.threshold_m,
            key_set.guardians.len()
        )));
    }
    let mut valid_guardians: HashSet<&str> = HashSet::new();
    for sig_entry in signatures {
        let Some(guardian) = key_set
            .guardians
            .iter()
            .find(|g| g.id == sig_entry.guardian_id)
        else {
            continue;
        };
        if valid_guardians.contains(guardian.id.as_str()) {
            continue;
        }
        if sig_entry.signature_ed25519.len() != 64 {
            continue;
        }
        let mut raw_sig = [0u8; 64];
        raw_sig.copy_from_slice(&sig_entry.signature_ed25519);
        let Ok(vk) = VerifyingKey::from_bytes(&guardian.public_key_ed25519) else {
            continue;
        };
        let sig = Signature::from_bytes(&raw_sig);
        if vk.verify_strict(payload_bytes, &sig).is_ok() {
            valid_guardians.insert(guardian.id.as_str());
        }
    }
    let count = valid_guardians.len();
    if count < key_set.threshold_m as usize {
        return Err(P2pError::QuorumFailed(format!(
            "insufficient valid signatures: got {count}, required {}",
            key_set.threshold_m
        )));
    }
    Ok(count)
}
