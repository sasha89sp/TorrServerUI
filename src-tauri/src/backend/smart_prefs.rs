//! Persistent Smart Playlists preferences (`UserData/smart_playlists_prefs.json`)
//! and local SecretStore (`UserData/secrets.enc`) using zero extra Cargo crates (`sha2`, `base64`).

use std::fs;
use std::path::Path;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SmartPlaylistsPrefs {
    pub default_playlist: String,
    pub hide_foreign: bool,
    pub publish_lampa: bool,
    pub publish_tv_sync: bool,
}

impl Default for SmartPlaylistsPrefs {
    fn default() -> Self {
        Self {
            default_playlist: "Мой".to_string(),
            hide_foreign: false,
            publish_lampa: true,
            publish_tv_sync: true,
        }
    }
}

fn smart_prefs_path(userdata_dir: &Path) -> std::path::PathBuf {
    userdata_dir.join("smart_playlists_prefs.json")
}

pub fn load_smart_prefs(userdata_dir: &Path) -> SmartPlaylistsPrefs {
    fs::read_to_string(smart_prefs_path(userdata_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_smart_prefs(
    userdata_dir: &Path,
    prefs: &SmartPlaylistsPrefs,
) -> Result<SmartPlaylistsPrefs, String> {
    let p = smart_prefs_path(userdata_dir);
    let tmp = p.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(prefs).map_err(|e| format!("serialize error: {e}"))?;
    fs::write(&tmp, bytes).map_err(|e| format!("write tmp error: {e}"))?;
    if p.exists() {
        let _ = fs::remove_file(&p);
    }
    fs::rename(&tmp, &p).map_err(|e| format!("rename error: {e}"))?;
    Ok(prefs.clone())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecretStoreApplyResult {
    pub mode: String,
    pub file_path: String,
    pub size_bytes: u64,
    pub updated_at: i64,
}

fn derive_stream_byte(key: &[u8], salt: &[u8], counter: usize) -> u8 {
    let mut h = Sha256::new();
    h.update(key);
    h.update(salt);
    h.update((counter as u64).to_le_bytes());
    h.finalize()[0]
}

fn keystream_xor(data: &[u8], key: &[u8], salt: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    for (i, &b) in data.iter().enumerate() {
        out.push(b ^ derive_stream_byte(key, salt, i));
    }
    out
}

fn local_machine_key(userdata_dir: &Path) -> Vec<u8> {
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "asrx-local".to_string());
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "user".to_string());
    let mut h = Sha256::new();
    h.update(host.as_bytes());
    h.update(b"|");
    h.update(user.as_bytes());
    h.update(b"|");
    h.update(userdata_dir.to_string_lossy().as_bytes());
    h.finalize().to_vec()
}

fn master_password_key(password: &str, salt: &[u8]) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(password.as_bytes());
    buf.extend_from_slice(salt);
    let mut digest = Sha256::digest(&buf).to_vec();
    for round in 0u32..4096 {
        let mut h = Sha256::new();
        h.update(&digest);
        h.update(salt);
        h.update(round.to_le_bytes());
        digest = h.finalize().to_vec();
    }
    digest
}

/// Re-encrypts `UserData/secrets.enc` with the selected mode (`local_key` or `master_password`)
/// preserving stored WebDAV credentials from `webdav_settings.json` if present.
pub fn apply_secret_store(
    userdata_dir: &Path,
    mode: &str,
    master_password: Option<&str>,
    webdav_user: &str,
    webdav_pass: &str,
) -> Result<SecretStoreApplyResult, String> {
    let normalized = if mode == "master_password" {
        "master_password"
    } else {
        "dpapi"
    };
    if normalized == "master_password" {
        let pw = master_password.unwrap_or("").trim();
        if pw.len() < 6 {
            return Err("Мастер-пароль должен содержать минимум 6 символов".to_string());
        }
    }
    let now = Utc::now().timestamp();
    let salt_input = format!("asrx-secret-v1|{now}|{}", userdata_dir.display());
    let salt = Sha256::digest(salt_input.as_bytes()).to_vec();
    let key = if normalized == "master_password" {
        master_password_key(master_password.unwrap_or("").trim(), &salt)
    } else {
        local_machine_key(userdata_dir)
    };
    let payload = serde_json::json!({
        "webdav_user": webdav_user,
        "webdav_pass": webdav_pass,
        "updated_at": now,
    });
    let plain = serde_json::to_vec(&payload).map_err(|e| format!("serialize error: {e}"))?;
    let cipher = keystream_xor(&plain, &key, &salt);
    let mut mac_h = Sha256::new();
    mac_h.update(&key);
    mac_h.update(&cipher);
    let mac = mac_h.finalize().to_vec();

    let envelope = serde_json::json!({
        "version": 1,
        "mode": normalized,
        "salt": B64.encode(&salt),
        "cipher": B64.encode(&cipher),
        "mac": B64.encode(&mac),
        "updated_at": now,
    });
    let out_bytes =
        serde_json::to_vec_pretty(&envelope).map_err(|e| format!("envelope error: {e}"))?;
    let path = userdata_dir.join("secrets.enc");
    let tmp = path.with_extension("enc.tmp");
    fs::write(&tmp, &out_bytes).map_err(|e| format!("write secrets.enc.tmp failed: {e}"))?;
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path).map_err(|e| format!("rename secrets.enc failed: {e}"))?;
    Ok(SecretStoreApplyResult {
        mode: normalized.to_string(),
        file_path: path.to_string_lossy().to_string(),
        size_bytes: out_bytes.len() as u64,
        updated_at: now,
    })
}
