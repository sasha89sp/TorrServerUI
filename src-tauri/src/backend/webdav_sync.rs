//! Real WebDAV upload/download sync for portable AsrX files (`settings.json`, `design.json`, `layout.json`, `app_data.db`).

use std::fs;
use std::path::Path;
use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use serde::Serialize;
use serde_json::json;

const SYNC_FILES: &[&str] = &["settings.json", "design.json", "layout.json", "table_v2_tabs.json", "header_config.json"];
const SYNC_LOCK_NAME: &str = ".sync.lock";
const SYNC_MANIFEST_NAME: &str = "sync_manifest.json";

#[derive(Debug, Clone, Serialize)]
pub struct WebDavSyncReport {
    pub files_synced: usize,
    pub bytes_transferred: u64,
    pub errors: Vec<String>,
}

fn join_remote(base_url: &str, name: &str) -> String {
    format!("{}/{name}", base_url.trim().trim_end_matches('/'))
}

pub async fn webdav_upload_profile(
    http: &Client,
    userdata_dir: &Path,
    base_url: &str,
    user: &str,
    pass: &str,
) -> Result<WebDavSyncReport, String> {
    let base = base_url.trim().trim_end_matches('/');
    if !base.starts_with("http://") && !base.starts_with("https://") {
        return Err("Некорректный URL WebDAV".to_string());
    }
    // Best-effort MKCOL for remote folder.
    let mut mk = http.request(reqwest::Method::from_bytes(b"MKCOL").unwrap(), base);
    if !user.trim().is_empty() {
        mk = mk.basic_auth(user.trim(), Some(pass));
    }
    let _ = mk.timeout(Duration::from_secs(6)).send().await;

    // Acquire best-effort `.sync.lock` (TTL 120s metadata).
    let lock_body = json!({ "app": "AsrX-Tauri", "ts": Utc::now().timestamp() }).to_string();
    let mut lock_req = http.put(join_remote(base, SYNC_LOCK_NAME)).body(lock_body).timeout(Duration::from_secs(6));
    if !user.trim().is_empty() {
        lock_req = lock_req.basic_auth(user.trim(), Some(pass));
    }
    let _ = lock_req.send().await;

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
        let mut req = http.put(join_remote(base, name)).body(bytes).timeout(Duration::from_secs(20));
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

    // Write sync manifest + release `.sync.lock`.
    let manifest = json!({
        "updated_at": Utc::now().timestamp(),
        "files_synced": files_synced,
        "bytes_transferred": bytes_transferred,
        "version": env!("CARGO_PKG_VERSION"),
    })
    .to_string();
    let mut mf_req = http.put(join_remote(base, SYNC_MANIFEST_NAME)).body(manifest).timeout(Duration::from_secs(6));
    if !user.trim().is_empty() {
        mf_req = mf_req.basic_auth(user.trim(), Some(pass));
    }
    let _ = mf_req.send().await;

    let mut del_req = http.delete(join_remote(base, SYNC_LOCK_NAME)).timeout(Duration::from_secs(6));
    if !user.trim().is_empty() {
        del_req = del_req.basic_auth(user.trim(), Some(pass));
    }
    let _ = del_req.send().await;

    Ok(WebDavSyncReport {
        files_synced,
        bytes_transferred,
        errors,
    })
}

pub async fn webdav_download_profile(
    http: &Client,
    userdata_dir: &Path,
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
    let mut errors = Vec::new();

    for name in SYNC_FILES {
        let mut req = http.get(join_remote(base, name)).timeout(Duration::from_secs(20));
        if !user.trim().is_empty() {
            req = req.basic_auth(user.trim(), Some(pass));
        }
        match req.send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(bytes) = resp.bytes().await {
                    let target = userdata_dir.join(name);
                    let tmp = target.with_extension("json.tmp");
                    if fs::write(&tmp, &bytes).is_ok() {
                        if target.exists() {
                            let _ = fs::remove_file(&target);
                        }
                        if fs::rename(&tmp, &target).is_ok() {
                            files_synced += 1;
                            bytes_transferred += bytes.len() as u64;
                        } else {
                            errors.push(format!("{name}: rename failed"));
                        }
                    } else {
                        errors.push(format!("{name}: write failed"));
                    }
                }
            }
            Ok(resp) if resp.status().as_u16() == 404 => {}
            Ok(resp) => errors.push(format!("{name}: HTTP {}", resp.status())),
            Err(e) => errors.push(format!("{name}: {e}")),
        }
    }

    Ok(WebDavSyncReport {
        files_synced,
        bytes_transferred,
        errors,
    })
}
