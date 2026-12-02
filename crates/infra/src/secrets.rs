use argon2::Argon2;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use torrserver_core::{SecretBundle, SecretStoreMode};
use torrserver_platform::{dpapi_protect, dpapi_unprotect};
use zeroize::Zeroizing;

const SECRETS_ENVELOPE_VERSION: u32 = 1;
const MIN_MASTER_PASSWORD_LEN: usize = 6;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SecretEnvelope {
    version: u32,
    mode: SecretStoreMode,
    #[serde(default)]
    salt_b64: String,
    #[serde(default)]
    nonce_b64: String,
    ciphertext_b64: String,
}

/// Inspects an existing `secrets.enc` envelope without decrypting it.
pub fn inspect_secrets_file_mode(path: &Path) -> Option<SecretStoreMode> {
    let raw = fs::read_to_string(path).ok()?;
    let env: SecretEnvelope = serde_json::from_str(&raw).ok()?;
    if env.version == SECRETS_ENVELOPE_VERSION {
        Some(env.mode)
    } else {
        None
    }
}

/// Decrypts `UserData/secrets.enc` using Windows DPAPI. Returns empty bundle if file doesn't exist.
pub fn load_secrets_dpapi(path: &Path) -> Result<SecretBundle, String> {
    if !path.exists() {
        return Ok(SecretBundle::default());
    }
    let env = read_envelope(path)?;
    if env.mode != SecretStoreMode::Dpapi {
        return Err("secrets.enc is locked with a Master Password".to_string());
    }
    let raw_cipher = B64
        .decode(env.ciphertext_b64.trim())
        .map_err(|_| "Corrupted base64 ciphertext in secrets.enc".to_string())?;
    let plain = Zeroizing::new(dpapi_unprotect(&raw_cipher)?);
    serde_json::from_slice::<SecretBundle>(&plain)
        .map_err(|e| format!("Failed to parse decrypted secrets: {e}"))
}

/// Decrypts `UserData/secrets.enc` using Master Password (`Argon2id` + `ChaCha20-Poly1305`).
pub fn load_secrets_master(path: &Path, master_password: &str) -> Result<SecretBundle, String> {
    if !path.exists() {
        return Ok(SecretBundle::default());
    }
    let env = read_envelope(path)?;
    if env.mode != SecretStoreMode::MasterPassword {
        return Err("secrets.enc is protected with Windows DPAPI".to_string());
    }
    let salt = B64
        .decode(env.salt_b64.trim())
        .map_err(|_| "Corrupted salt in secrets.enc".to_string())?;
    let nonce_bytes = B64
        .decode(env.nonce_b64.trim())
        .map_err(|_| "Corrupted nonce in secrets.enc".to_string())?;
    if nonce_bytes.len() != 12 {
        return Err("Invalid ChaCha20-Poly1305 nonce length".to_string());
    }
    let ciphertext = B64
        .decode(env.ciphertext_b64.trim())
        .map_err(|_| "Corrupted ciphertext in secrets.enc".to_string())?;

    let key_bytes = derive_argon2_key(master_password, &salt)?;
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&*key_bytes));
    let nonce = Nonce::from_slice(&nonce_bytes);
    let plain = Zeroizing::new(
        cipher
            .decrypt(nonce, ciphertext.as_slice())
            .map_err(|_| "Invalid Master Password or tampered secrets.enc".to_string())?,
    );
    serde_json::from_slice::<SecretBundle>(&plain)
        .map_err(|e| format!("Failed to parse decrypted secrets: {e}"))
}

/// Encrypts and atomically persists `SecretBundle` using Windows DPAPI.
pub fn save_secrets_dpapi(
    path: &Path,
    bundle: &SecretBundle,
    read_only: bool,
) -> Result<(), String> {
    if read_only {
        return Err("Cannot write secrets.enc in Read-Only mode".to_string());
    }
    let plain = Zeroizing::new(
        serde_json::to_vec(bundle).map_err(|e| format!("Serialize secrets error: {e}"))?,
    );
    let protected = dpapi_protect(&plain)?;
    let env = SecretEnvelope {
        version: SECRETS_ENVELOPE_VERSION,
        mode: SecretStoreMode::Dpapi,
        salt_b64: String::new(),
        nonce_b64: String::new(),
        ciphertext_b64: B64.encode(protected),
    };
    write_envelope_atomic(path, &env)
}

/// Encrypts and atomically persists `SecretBundle` using `Argon2id` + `ChaCha20-Poly1305`.
pub fn save_secrets_master(
    path: &Path,
    bundle: &SecretBundle,
    master_password: &str,
    read_only: bool,
) -> Result<(), String> {
    if read_only {
        return Err("Cannot write secrets.enc in Read-Only mode".to_string());
    }
    if master_password.chars().count() < MIN_MASTER_PASSWORD_LEN {
        return Err(format!(
            "Master password must be at least {MIN_MASTER_PASSWORD_LEN} characters"
        ));
    }

    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    getrandom::getrandom(&mut salt).map_err(|e| format!("OS RNG salt error: {e}"))?;
    getrandom::getrandom(&mut nonce_bytes).map_err(|e| format!("OS RNG nonce error: {e}"))?;

    let key_bytes = derive_argon2_key(master_password, &salt)?;
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&*key_bytes));
    let nonce = Nonce::from_slice(&nonce_bytes);
    let plain = Zeroizing::new(
        serde_json::to_vec(bundle).map_err(|e| format!("Serialize secrets error: {e}"))?,
    );
    let ciphertext = cipher
        .encrypt(nonce, plain.as_slice())
        .map_err(|_| "ChaCha20-Poly1305 encryption failed".to_string())?;

    let env = SecretEnvelope {
        version: SECRETS_ENVELOPE_VERSION,
        mode: SecretStoreMode::MasterPassword,
        salt_b64: B64.encode(salt),
        nonce_b64: B64.encode(nonce_bytes),
        ciphertext_b64: B64.encode(ciphertext),
    };
    write_envelope_atomic(path, &env)
}

fn derive_argon2_key(password: &str, salt: &[u8]) -> Result<Zeroizing<[u8; 32]>, String> {
    let mut out = Zeroizing::new([0u8; 32]);
    Argon2::default()
        .hash_password_into(password.as_bytes(), salt, &mut *out)
        .map_err(|e| format!("Argon2 key derivation failed: {e}"))?;
    Ok(out)
}

fn read_envelope(path: &Path) -> Result<SecretEnvelope, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("Read secrets.enc error: {e}"))?;
    let env: SecretEnvelope =
        serde_json::from_str(&raw).map_err(|e| format!("Parse secrets.enc error: {e}"))?;
    if env.version != SECRETS_ENVELOPE_VERSION {
        return Err(format!("Unsupported secrets.enc version {}", env.version));
    }
    Ok(env)
}

fn write_envelope_atomic(path: &Path, env: &SecretEnvelope) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Create dir error: {e}"))?;
    }
    let tmp = path.with_extension("enc.tmp");
    let json = serde_json::to_string_pretty(env)
        .map_err(|e| format!("Serialize secrets envelope error: {e}"))?;
    fs::write(&tmp, json).map_err(|e| format!("Write temp secrets error: {e}"))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path).map_err(|e| format!("Atomic rename secrets.enc error: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn roundtrips_master_password_argon2_chacha20_secrets() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("tsui_sec_{stamp}.enc"));
        let bundle = SecretBundle {
            engine_auth_pass: "s3cr3t-engine".into(),
            kinopoisk_api_key: "kp-demo-token".into(),
            tmdb_api_key: "tmdb-demo-key".into(),
            rutracker_cookie: "bb_session=xyz".into(),
            jacred_api_key: "jr-demo-key".into(),
            webdav_password: "dav-app-password".into(),
            amnezia_configs_json: "[]".into(),
        };

        save_secrets_master(&path, &bundle, "correct-horse-battery", false).expect("save");
        assert_eq!(
            inspect_secrets_file_mode(&path),
            Some(SecretStoreMode::MasterPassword)
        );

        let loaded = load_secrets_master(&path, "correct-horse-battery").expect("unlock");
        assert_eq!(loaded, bundle);
        assert!(load_secrets_master(&path, "wrong-password").is_err());

        let _ = fs::remove_file(&path);
    }
}
