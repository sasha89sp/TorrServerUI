use chrono::Utc;
use reqwest::{Client, Method, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;
use torrserver_core::WebDavSettings;

pub const SYNC_LOCK_TTL_SECS: i64 = 120;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDavLock {
    pub device_id: String,
    pub acquired_at: i64,
    pub expires_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteDbMeta {
    pub sha256: String,
    pub device_id: String,
    pub updated_at: i64,
}

pub struct WebDavClient {
    http: Client,
    base_url: String,
    folder: String,
    username: String,
    password: String,
}

impl WebDavClient {
    pub fn from_settings(cfg: &WebDavSettings, password: &str) -> Result<Self, String> {
        let base_url = cfg.effective_base_url();
        if !base_url.starts_with("https://") && !base_url.starts_with("http://") {
            return Err("WebDAV URL must start with https:// or http://".to_string());
        }
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(20))
            .user_agent("TorrServerUI-WebDAV/1.0")
            .build()
            .map_err(|e| format!("WebDAV HTTP client error: {e}"))?;

        Ok(Self {
            http,
            base_url,
            folder: cfg.sanitized_folder(),
            username: cfg.username.trim().to_string(),
            password: password.to_string(),
        })
    }

    fn folder_url(&self) -> String {
        format!("{}/{}", self.base_url, self.folder)
    }

    fn file_url(&self, name: &str) -> Result<String, String> {
        let allowed = matches!(
            name,
            "settings.json"
                | "app_data.db"
                | "db_meta.json"
                | ".sync.lock"
                | "vpn_secrets.enc"
                | "music_sync.json"
        );
        if !allowed {
            return Err(format!("Disallowed WebDAV filename: {name}"));
        }
        Ok(format!("{}/{}/{}", self.base_url, self.folder, name))
    }

    fn apply_auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if self.username.is_empty() && self.password.is_empty() {
            req
        } else {
            req.basic_auth(&self.username, Some(&self.password))
        }
    }

    /// Tests WebDAV credentials and reachability with `PROPFIND` (Depth: 0).
    pub async fn test_connection(&self) -> Result<String, String> {
        let propfind = Method::from_bytes(b"PROPFIND")
            .map_err(|_| "Failed to construct PROPFIND method".to_string())?;
        let resp = self
            .apply_auth(
                self.http
                    .request(propfind, format!("{}/", self.base_url))
                    .header("Depth", "0"),
            )
            .send()
            .await
            .map_err(|e| format!("WebDAV network error: {e}"))?;

        let status = resp.status();
        if status.is_success() || status.as_u16() == 207 {
            Ok(format!("WebDAV PROPFIND OK ({})", status.as_u16()))
        } else if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            Err(format!("WebDAV auth rejected (HTTP {})", status.as_u16()))
        } else {
            Err(format!("WebDAV unexpected status HTTP {}", status.as_u16()))
        }
    }

    /// Ensures the remote sync folder exists (`MKCOL`).
    pub async fn ensure_folder(&self) -> Result<(), String> {
        let mkcol = Method::from_bytes(b"MKCOL")
            .map_err(|_| "Failed to construct MKCOL method".to_string())?;
        let resp = self
            .apply_auth(self.http.request(mkcol, self.folder_url()))
            .send()
            .await
            .map_err(|e| format!("WebDAV MKCOL error: {e}"))?;
        let code = resp.status().as_u16();
        // 201 Created, 405 Method Not Allowed (already exists), 301/200 OK
        if matches!(code, 200 | 201 | 204 | 301 | 405) {
            Ok(())
        } else {
            Err(format!("WebDAV MKCOL failed (HTTP {code})"))
        }
    }

    pub async fn get_bytes(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        let url = self.file_url(name)?;
        let resp = self
            .apply_auth(self.http.get(&url))
            .send()
            .await
            .map_err(|e| format!("WebDAV GET {name} failed: {e}"))?;
        if resp.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(format!(
                "WebDAV GET {name} returned HTTP {}",
                resp.status().as_u16()
            ));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("WebDAV read {name} failed: {e}"))?;
        Ok(Some(bytes.to_vec()))
    }

    pub async fn put_bytes(&self, name: &str, data: Vec<u8>) -> Result<(), String> {
        let url = self.file_url(name)?;
        let resp = self
            .apply_auth(self.http.put(&url).body(data))
            .send()
            .await
            .map_err(|e| format!("WebDAV PUT {name} failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "WebDAV PUT {name} returned HTTP {}",
                resp.status().as_u16()
            ));
        }
        Ok(())
    }

    pub async fn delete_file(&self, name: &str) -> Result<(), String> {
        let url = self.file_url(name)?;
        let resp = self
            .apply_auth(self.http.delete(&url))
            .send()
            .await
            .map_err(|e| format!("WebDAV DELETE {name} failed: {e}"))?;
        let status = resp.status();
        if status.is_success() || status == StatusCode::NOT_FOUND {
            Ok(())
        } else {
            Err(format!(
                "WebDAV DELETE {name} returned HTTP {}",
                status.as_u16()
            ))
        }
    }

    /// Acquires `.sync.lock` with a 120-second TTL, failing if another active device holds it.
    pub async fn acquire_lock(&self, device_id: &str) -> Result<(), String> {
        self.ensure_folder().await?;
        let now = Utc::now().timestamp();
        if let Some(raw) = self.get_bytes(".sync.lock").await? {
            if let Ok(existing) = serde_json::from_slice::<WebDavLock>(&raw) {
                if existing.device_id != device_id && existing.expires_at > now {
                    let rem = existing.expires_at - now;
                    return Err(format!(
                        "WebDAV locked by {} ({}s remaining)",
                        existing.device_id, rem
                    ));
                }
            }
        }
        let lock = WebDavLock {
            device_id: device_id.to_string(),
            acquired_at: now,
            expires_at: now + SYNC_LOCK_TTL_SECS,
        };
        let payload =
            serde_json::to_vec(&lock).map_err(|e| format!("Serialize .sync.lock error: {e}"))?;
        self.put_bytes(".sync.lock", payload).await
    }

    pub async fn release_lock(&self) {
        let _ = self.delete_file(".sync.lock").await;
    }

    fn validate_subpath(subpath: &str) -> Result<&str, String> {
        let clean = subpath.trim().trim_matches('/');
        if clean.is_empty() || clean.contains("..") {
            return Err(format!("Invalid WebDAV subpath: {subpath}"));
        }
        if !clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/'))
        {
            return Err(format!("Unsafe characters in WebDAV subpath: {subpath}"));
        }
        Ok(clean)
    }

    async fn ensure_subpath(&self, subpath: &str) -> Result<(), String> {
        let clean = Self::validate_subpath(subpath)?;
        let mkcol = Method::from_bytes(b"MKCOL")
            .map_err(|_| "Failed to construct MKCOL method".to_string())?;
        let url = format!("{}/{}/{}", self.base_url, self.folder, clean);
        let resp = self
            .apply_auth(self.http.request(mkcol, &url))
            .send()
            .await
            .map_err(|e| format!("WebDAV MKCOL {clean} error: {e}"))?;
        let code = resp.status().as_u16();
        if matches!(code, 200 | 201 | 204 | 301 | 405) {
            Ok(())
        } else {
            Err(format!("WebDAV MKCOL {clean} failed (HTTP {code})"))
        }
    }

    async fn put_subpath_bytes(&self, subpath: &str, data: Vec<u8>) -> Result<(), String> {
        let clean = Self::validate_subpath(subpath)?;
        let url = format!("{}/{}/{}", self.base_url, self.folder, clean);
        let timeout_secs = if data.len() > 256 * 1024 { 180 } else { 30 };
        let resp = self
            .apply_auth(
                self.http
                    .put(&url)
                    .timeout(Duration::from_secs(timeout_secs))
                    .body(data),
            )
            .send()
            .await
            .map_err(|e| format!("WebDAV PUT {clean} failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "WebDAV PUT {clean} returned HTTP {}",
                resp.status().as_u16()
            ));
        }
        Ok(())
    }

    async fn get_subpath_bytes(&self, subpath: &str) -> Result<Option<Vec<u8>>, String> {
        let clean = Self::validate_subpath(subpath)?;
        let url = format!("{}/{}/{}", self.base_url, self.folder, clean);
        let resp = self
            .apply_auth(self.http.get(&url))
            .send()
            .await
            .map_err(|e| format!("WebDAV GET {clean} failed: {e}"))?;
        if resp.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(format!(
                "WebDAV GET {clean} returned HTTP {}",
                resp.status().as_u16()
            ));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("WebDAV read {clean} failed: {e}"))?;
        Ok(Some(bytes.to_vec()))
    }

    async fn delete_subpath(&self, subpath: &str) -> Result<(), String> {
        let clean = Self::validate_subpath(subpath)?;
        let url = format!("{}/{}/{}", self.base_url, self.folder, clean);
        let resp = self
            .apply_auth(self.http.delete(&url))
            .send()
            .await
            .map_err(|e| format!("WebDAV DELETE {clean} failed: {e}"))?;
        let status = resp.status();
        if status.is_success() || status == StatusCode::NOT_FOUND {
            Ok(())
        } else {
            Err(format!(
                "WebDAV DELETE {clean} returned HTTP {}",
                status.as_u16()
            ))
        }
    }

    /// Uploads a full local backup snapshot folder to `<folder>/backups/<backup_name>/`
    /// and rotates remote copies keeping the latest `max_keep` snapshots.
    pub async fn upload_backup_folder(
        &self,
        backup_name: &str,
        files: &[(String, Vec<u8>)],
        max_keep: usize,
    ) -> Result<usize, String> {
        if !backup_name.starts_with("full_backup_") || backup_name.contains('/') {
            return Err(format!("Invalid backup folder name: {backup_name}"));
        }
        self.ensure_folder().await?;
        self.ensure_subpath("backups").await?;
        let remote_dir = format!("backups/{backup_name}");
        self.ensure_subpath(&remote_dir).await?;

        let mut uploaded = 0usize;
        for (name, bytes) in files {
            let allowed = matches!(
                name.as_str(),
                "manifest.json"
                    | "app_data.db"
                    | "settings.json"
                    | "torrents_saved.json"
                    | "history.json"
                    | "secrets.enc"
                    | "asrx_source.zip"
            );
            if !allowed {
                continue;
            }
            self.put_subpath_bytes(&format!("{remote_dir}/{name}"), bytes.clone())
                .await?;
            uploaded += 1;
        }

        // Track and rotate remote backups via `backups/index.json`.
        let mut index: Vec<String> = self
            .get_subpath_bytes("backups/index.json")
            .await
            .ok()
            .flatten()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if !index.iter().any(|x| x == backup_name) {
            index.push(backup_name.to_string());
        }
        index.sort();
        let keep = max_keep.max(1);
        while index.len() > keep {
            let stale = index.remove(0);
            if stale.starts_with("full_backup_") && !stale.contains('/') {
                let _ = self.delete_subpath(&format!("backups/{stale}")).await;
            }
        }
        if let Ok(idx_bytes) = serde_json::to_vec_pretty(&index) {
            let _ = self.put_subpath_bytes("backups/index.json", idx_bytes).await;
        }
        Ok(uploaded)
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_sha256_and_validates_webdav_filenames() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let cfg = WebDavSettings::default();
        let client = WebDavClient::from_settings(&cfg, "").expect("client");
        assert!(client.file_url("settings.json").is_ok());
        assert!(client.file_url("../secret.txt").is_err());
    }
}
