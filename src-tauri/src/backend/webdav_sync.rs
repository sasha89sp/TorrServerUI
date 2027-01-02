//! Real WebDAV upload/download sync for portable AsrX files with cross-platform SQLite merge
//! and device-local path isolation (Windows x64, Android, Linux, macOS).

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::backend::db::AppDb;
use crate::backend::webdav_db::{export_sync_payload, import_sync_payload};

const SYNC_FILES: &[&str] = &[
    "settings.json",
    "design.json",
    "layout.json",
    "table_v2_tabs.json",
    "header_config.json",
    "downloads_settings.json",
    "playlists_sync.json",
];
const SYNC_LOCK_NAME: &str = ".sync.lock";
const SYNC_MANIFEST_NAME: &str = "sync_manifest.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDavSyncReport {
    pub files_synced: usize,
    pub bytes_transferred: u64,
    pub playlists_merged: usize,
    pub links_merged: usize,
    pub notes_merged: usize,
    #[serde(default)]
    pub episode_progress_merged: usize,
    pub current_revision: u64,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDavRevisionCheck {
    pub remote_found: bool,
    pub remote_rev: u64,
    pub remote_updated_at: i64,
    pub local_rev: u64,
    pub needs_download: bool,
    pub needs_upload: bool,
}

fn join_remote(base_url: &str, name: &str) -> String {
    format!("{}/{name}", base_url.trim().trim_end_matches('/'))
}

pub fn read_local_revision(userdata_dir: &Path) -> u64 {
    let manifest_path = userdata_dir.join(SYNC_MANIFEST_NAME);
    if let Ok(raw) = fs::read_to_string(&manifest_path) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            if let Some(rev) = val.get("revision").and_then(|v| v.as_u64()) {
                return rev;
            }
        }
    }
    0
}

fn write_local_manifest(userdata_dir: &Path, val: &Value) {
    let target = userdata_dir.join(SYNC_MANIFEST_NAME);
    if let Ok(raw) = serde_json::to_string_pretty(val) {
        let _ = fs::write(target, raw);
    }
}

/// Checks if a file path is foreign to the current operating system (e.g. Windows drive on Unix or Unix root on Windows).
fn is_path_foreign_to_os(p: &str) -> bool {
    let trimmed = p.trim();
    if trimmed.is_empty() {
        return false;
    }
    let is_win_drive = trimmed.len() >= 2
        && trimmed.as_bytes()[0].is_ascii_alphabetic()
        && (trimmed.as_bytes()[1] == b':' || trimmed.starts_with("\\\\"));

    #[cfg(target_os = "windows")]
    {
        // On Windows, paths starting with /storage, /data, /home, /var are foreign
        trimmed.starts_with('/') && !is_win_drive
    }
    #[cfg(not(target_os = "windows"))]
    {
        // On Android / Linux / macOS, Windows drive letters (C:\, D:\) are foreign
        is_win_drive || trimmed.contains('\\')
    }
}

/// Sanitizes incoming JSON files to prevent overwriting device-local storage directories
/// across different operating systems (Windows D:\Downloads vs Android /storage/...).
fn sanitize_device_settings(name: &str, incoming_bytes: &[u8], local_file: &Path) -> Vec<u8> {
    if name != "settings.json" && name != "downloads_settings.json" {
        return incoming_bytes.to_vec();
    }
    let Ok(mut incoming_val) = serde_json::from_slice::<Value>(incoming_bytes) else {
        return incoming_bytes.to_vec();
    };

    let existing_val = fs::read_to_string(local_file)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok());

    if name == "downloads_settings.json" {
        if let Some(inc_dir) = incoming_val.get("custom_downloads_dir").and_then(|v| v.as_str()) {
            if is_path_foreign_to_os(inc_dir) {
                if let Some(loc_dir) = existing_val.as_ref().and_then(|e| e.get("custom_downloads_dir")) {
                    incoming_val["custom_downloads_dir"] = loc_dir.clone();
                } else {
                    incoming_val["custom_downloads_dir"] = Value::String(String::new());
                }
            }
        }
    } else if name == "settings.json" {
        // Preserve local device_local block if available
        if let Some(loc_dev) = existing_val.as_ref().and_then(|e| e.get("device_local")) {
            incoming_val["device_local"] = loc_dev.clone();
        }
        if let Some(inc_dl) = incoming_val.get("downloads_dir").and_then(|v| v.as_str()) {
            if is_path_foreign_to_os(inc_dl) {
                if let Some(loc_dl) = existing_val.as_ref().and_then(|e| e.get("downloads_dir")) {
                    incoming_val["downloads_dir"] = loc_dl.clone();
                }
            }
        }
    }

    serde_json::to_vec_pretty(&incoming_val).unwrap_or_else(|_| incoming_bytes.to_vec())
}

pub async fn webdav_check_remote_revision(
    http: &Client,
    base_url: &str,
    user: &str,
    pass: &str,
    local_manifest_path: &Path,
) -> Result<WebDavRevisionCheck, String> {
    let base = base_url.trim().trim_end_matches('/');
    if !base.starts_with("http://") && !base.starts_with("https://") {
        return Err("Некорректный URL WebDAV".to_string());
    }

    let local_rev = if let Ok(raw) = fs::read_to_string(local_manifest_path) {
        serde_json::from_str::<Value>(&raw)
            .ok()
            .and_then(|v| v.get("revision").and_then(|r| r.as_u64()))
            .unwrap_or(0)
    } else {
        0
    };

    let mut req = http.get(join_remote(base, SYNC_MANIFEST_NAME)).timeout(Duration::from_secs(8));
    if !user.trim().is_empty() {
        req = req.basic_auth(user.trim(), Some(pass));
    }

    match req.send().await {
        Ok(resp) if resp.status().is_success() => {
            let val = resp.json::<Value>().await.unwrap_or_default();
            let remote_rev = val.get("revision").and_then(|v| v.as_u64()).unwrap_or(0);
            let remote_updated_at = val.get("updated_at").and_then(|v| v.as_i64()).unwrap_or(0);
            Ok(WebDavRevisionCheck {
                remote_found: true,
                remote_rev,
                remote_updated_at,
                local_rev,
                needs_download: remote_rev > local_rev,
                needs_upload: local_rev > remote_rev,
            })
        }
        Ok(resp) if resp.status().as_u16() == 404 => Ok(WebDavRevisionCheck {
            remote_found: false,
            remote_rev: 0,
            remote_updated_at: 0,
            local_rev,
            needs_download: false,
            needs_upload: true,
        }),
        Ok(resp) => Err(format!("WebDAV manifest: HTTP {}", resp.status())),
        Err(e) => Err(format!("WebDAV manifest error: {e}")),
    }
}

pub async fn webdav_upload_profile(
    http: &Client,
    userdata_dir: &Path,
    db: &Arc<AppDb>,
    base_url: &str,
    user: &str,
    pass: &str,
) -> Result<WebDavSyncReport, String> {
    let base = base_url.trim().trim_end_matches('/');
    if !base.starts_with("http://") && !base.starts_with("https://") {
        return Err("Некорректный URL WebDAV".to_string());
    }

    // Export SQLite state to UserData/playlists_sync.json prior to upload
    let sync_payload = export_sync_payload(db)?;
    let playlists_sync_file = userdata_dir.join("playlists_sync.json");
    let encoded_sync = serde_json::to_string_pretty(&sync_payload).map_err(|e| e.to_string())?;
    fs::write(&playlists_sync_file, encoded_sync.as_bytes()).map_err(|e| e.to_string())?;

    // Best-effort MKCOL for remote folder.
    let mkcol = reqwest::Method::from_bytes(b"MKCOL").map_err(|e| format!("MKCOL method error: {e}"))?;
    let mut mk = http.request(mkcol, base);
    if !user.trim().is_empty() {
        mk = mk.basic_auth(user.trim(), Some(pass));
    }
    let _ = mk.timeout(Duration::from_secs(6)).send().await;

    // Respect active remote `.sync.lock` (TTL 120s) before overwriting.
    let mut lock_get = http.get(join_remote(base, SYNC_LOCK_NAME)).timeout(Duration::from_secs(6));
    if !user.trim().is_empty() {
        lock_get = lock_get.basic_auth(user.trim(), Some(pass));
    }
    if let Ok(resp) = lock_get.send().await {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<Value>().await {
                let lock_ts = val.get("ts").and_then(|v| v.as_i64()).unwrap_or(0);
                let lock_plat = val.get("platform").and_then(|v| v.as_str()).unwrap_or("");
                let age = Utc::now().timestamp().saturating_sub(lock_ts);
                if lock_ts > 0 && age < 120 && lock_plat != std::env::consts::OS {
                    return Err(format!("WebDAV занят другим устройством ({lock_plat}, {age}с назад)"));
                }
            }
        }
    }

    // Acquire best-effort `.sync.lock` (TTL 120s metadata).
    let lock_body = json!({ "app": "AsrX-Tauri", "ts": Utc::now().timestamp(), "platform": std::env::consts::OS }).to_string();
    let mut lock_req = http.put(join_remote(base, SYNC_LOCK_NAME)).body(lock_body).timeout(Duration::from_secs(6));
    if !user.trim().is_empty() {
        lock_req = lock_req.basic_auth(user.trim(), Some(pass));
    }
    let _ = lock_req.send().await;

    // Check remote revision to advance monotonically
    let local_rev = read_local_revision(userdata_dir);
    let mut remote_rev = 0u64;
    let mut check_req = http.get(join_remote(base, SYNC_MANIFEST_NAME)).timeout(Duration::from_secs(6));
    if !user.trim().is_empty() {
        check_req = check_req.basic_auth(user.trim(), Some(pass));
    }
    if let Ok(resp) = check_req.send().await {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<Value>().await {
                remote_rev = val.get("revision").and_then(|v| v.as_u64()).unwrap_or(0);
            }
        }
    }
    let next_rev = local_rev.max(remote_rev) + 1;

    let mut files_synced = 0usize;
    let mut bytes_transferred = 0u64;
    let mut errors = Vec::new();

    for name in SYNC_FILES {
        let local = userdata_dir.join(name);
        if !local.is_file() {
            continue;
        }
        let Ok(bytes) = fs::read(&local) else {
            errors.push(format!("Не удалось прочитать {name}"));
            continue;
        };
        let len = bytes.len() as u64;
        let mut req = http.put(join_remote(base, name)).body(bytes).timeout(Duration::from_secs(25));
        if !user.trim().is_empty() {
            req = req.basic_auth(user.trim(), Some(pass));
        }
        match req.send().await {
            Ok(resp) if resp.status().is_success() => {
                files_synced += 1;
                bytes_transferred += len;
            }
            Ok(resp) => errors.push(format!("{name}: HTTP {}", resp.status())),
            Err(e) => errors.push(format!("{name}: {e}")),
        }
    }

    // Write sync manifest ONLY when all files uploaded cleanly, then release `.sync.lock`.
    if errors.is_empty() && files_synced > 0 {
        let manifest = json!({
            "revision": next_rev,
            "updated_at": Utc::now().timestamp(),
            "files_synced": files_synced,
            "bytes_transferred": bytes_transferred,
            "version": env!("CARGO_PKG_VERSION"),
            "platform": std::env::consts::OS,
        });
        let manifest_str = manifest.to_string();
        let mut mf_req = http.put(join_remote(base, SYNC_MANIFEST_NAME)).body(manifest_str).timeout(Duration::from_secs(6));
        if !user.trim().is_empty() {
            mf_req = mf_req.basic_auth(user.trim(), Some(pass));
        }
        match mf_req.send().await {
            Ok(resp) if resp.status().is_success() => {
                write_local_manifest(userdata_dir, &manifest);
            }
            Ok(resp) => errors.push(format!("{SYNC_MANIFEST_NAME}: HTTP {}", resp.status())),
            Err(e) => errors.push(format!("{SYNC_MANIFEST_NAME}: {e}")),
        }
    }

    let mut del_req = http.delete(join_remote(base, SYNC_LOCK_NAME)).timeout(Duration::from_secs(6));
    if !user.trim().is_empty() {
        del_req = del_req.basic_auth(user.trim(), Some(pass));
    }
    let _ = del_req.send().await;

    Ok(WebDavSyncReport {
        files_synced,
        bytes_transferred,
        playlists_merged: 0,
        links_merged: 0,
        notes_merged: 0,
        episode_progress_merged: 0,
        current_revision: next_rev,
        errors,
    })
}

pub async fn webdav_download_profile(
    http: &Client,
    userdata_dir: &Path,
    db: &Arc<AppDb>,
    base_url: &str,
    user: &str,
    pass: &str,
) -> Result<WebDavSyncReport, String> {
    let base = base_url.trim().trim_end_matches('/');
    if !base.starts_with("http://") && !base.starts_with("https://") {
        return Err("Некорректный URL WebDAV".to_string());
    }

    let mut files_synced = 0usize;
    let mut bytes_transferred = 0u64;
    let mut playlists_merged = 0usize;
    let mut links_merged = 0usize;
    let mut notes_merged = 0usize;
    let mut episode_progress_merged = 0usize;
    let mut errors = Vec::new();

    for name in SYNC_FILES {
        let mut req = http.get(join_remote(base, name)).timeout(Duration::from_secs(25));
        if !user.trim().is_empty() {
            req = req.basic_auth(user.trim(), Some(pass));
        }
        match req.send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(bytes) = resp.bytes().await {
                    let target = userdata_dir.join(name);
                    let sanitized = sanitize_device_settings(name, &bytes, &target);
                    let tmp = target.with_extension("sync.tmp");

                    if fs::write(&tmp, &sanitized).is_ok() {
                        if target.exists() {
                            let _ = fs::remove_file(&target);
                        }
                        if fs::rename(&tmp, &target).is_ok() {
                            files_synced += 1;
                            bytes_transferred += bytes.len() as u64;

                            // If this was playlists_sync.json, merge into SQLite transactionally
                            if *name == "playlists_sync.json" {
                                if let Ok(val) = serde_json::from_slice::<Value>(&sanitized) {
                                    match import_sync_payload(db, &val) {
                                        Ok(counts) => {
                                            playlists_merged += counts.playlists;
                                            links_merged += counts.links;
                                            notes_merged += counts.media_notes;
                                            episode_progress_merged += counts.episode_progress;
                                        }
                                        Err(err) => errors.push(format!("SQLite sync merge: {err}")),
                                    }
                                }
                            }
                        } else {
                            errors.push(format!("{name}: переименование не удалось"));
                        }
                    } else {
                        errors.push(format!("{name}: запись не удалась"));
                    }
                }
            }
            Ok(resp) if resp.status().as_u16() == 404 => {}
            Ok(resp) => errors.push(format!("{name}: HTTP {}", resp.status())),
            Err(e) => errors.push(format!("{name}: {e}")),
        }
    }

    // Download remote manifest and commit local revision ONLY if all files merged without errors.
    let mut current_revision = read_local_revision(userdata_dir);
    if errors.is_empty() {
        let mut mf_req = http.get(join_remote(base, SYNC_MANIFEST_NAME)).timeout(Duration::from_secs(6));
        if !user.trim().is_empty() {
            mf_req = mf_req.basic_auth(user.trim(), Some(pass));
        }
        if let Ok(resp) = mf_req.send().await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    if let Some(rev) = val.get("revision").and_then(|v| v.as_u64()) {
                        current_revision = rev;
                    }
                    write_local_manifest(userdata_dir, &val);
                }
            }
        }
    }

    Ok(WebDavSyncReport {
        files_synced,
        bytes_transferred,
        playlists_merged,
        links_merged,
        notes_merged,
        episode_progress_merged,
        current_revision,
        errors,
    })
}
