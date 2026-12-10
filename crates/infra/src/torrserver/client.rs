use reqwest::multipart::{Form, Part};
use reqwest::{Client, RequestBuilder, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, Instant};
use thiserror::Error;
use torrserver_core::{percent_encode_basic, EngineHealth, EngineSettings, TorrentItem};

use crate::torrserver::details::parse_torrents_list_value;

#[derive(Debug, Error)]
pub enum TorrServerError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("TorrServer returned HTTP {0}: {1}")]
    Status(u16, String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid JSON response: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone)]
pub struct EngineProbe {
    pub health: EngineHealth,
    pub version: String,
    pub ping_ms: u32,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TorrServerRemoteSettings {
    pub cache_size_mb: u32,
    pub preload_pct: u8,
    pub readahead_pct: u8,
    pub connections_limit: u32,
    pub use_disk_cache: bool,
    pub ipv6: bool,
    pub dlna: bool,
    pub rutor_search: bool,
}

#[derive(Clone)]
pub struct TorrServerClient {
    pub(crate) http: Client,
    pub(crate) base_url: String,
    basic_auth: Option<(String, String)>,
}

impl TorrServerClient {
    pub fn new(base_url: impl Into<String>, basic_auth: Option<(String, String)>) -> Self {
        let normalized_base = base_url.into().trim().trim_end_matches('/').to_string();
        let lower = normalized_base.to_ascii_lowercase();
        let is_loopback = lower.starts_with("http://127.0.0.1")
            || lower.starts_with("http://localhost")
            || lower.starts_with("http://[::1]")
            || lower.starts_with("https://127.0.0.1")
            || lower.starts_with("https://localhost");

        let mut builder = Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(10))
            .user_agent("TorrServerUI");
        if is_loopback {
            builder = builder.no_proxy();
        }
        let http = builder.build().unwrap_or_else(|_| Client::new());

        Self {
            http,
            base_url: normalized_base,
            basic_auth: basic_auth.filter(|(u, _)| !u.trim().is_empty()),
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub(crate) fn with_auth(&self, req: RequestBuilder) -> RequestBuilder {
        match &self.basic_auth {
            Some((user, pass)) => req.basic_auth(user, Some(pass)),
            None => req,
        }
    }

    /// Probes `/echo`, measures ping, and detects incompatible TorrServer Silo branch.
    pub async fn probe_echo(&self) -> EngineProbe {
        let start = Instant::now();
        let url = format!("{}/echo", self.base_url);
        let resp = match self.with_auth(self.http.get(&url)).send().await {
            Ok(r) => r,
            Err(_) => {
                return EngineProbe {
                    health: EngineHealth::Offline,
                    version: String::new(),
                    ping_ms: 0,
                    hint: None,
                };
            }
        };

        let ping_ms = start.elapsed().as_millis().min(u32::MAX as u128) as u32;
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        let trimmed = body.trim();

        if status == StatusCode::NOT_FOUND {
            let root_ok = self
                .with_auth(self.http.get(format!("{}/", self.base_url)))
                .send()
                .await
                .map(|r| r.status().is_success())
                .unwrap_or(false);
            if root_ok {
                return EngineProbe {
                    health: EngineHealth::SiloIncompatible,
                    version: "Silo".to_string(),
                    ping_ms,
                    hint: Some(
                        "Detected incompatible TorrServer Silo (404 on /echo). Install MatriX release."
                            .to_string(),
                    ),
                };
            }
            return EngineProbe {
                health: EngineHealth::Offline,
                version: String::new(),
                ping_ms,
                hint: None,
            };
        }

        if status.is_success() {
            if is_silo_yaml_response(trimmed) {
                return EngineProbe {
                    health: EngineHealth::SiloIncompatible,
                    version: "Silo".to_string(),
                    ping_ms,
                    hint: Some(
                        "Detected incompatible TorrServer Silo (YAML /echo). Install MatriX release."
                            .to_string(),
                    ),
                };
            }
            return EngineProbe {
                health: EngineHealth::Online,
                version: trimmed.to_string(),
                ping_ms,
                hint: None,
            };
        }

        EngineProbe {
            health: EngineHealth::Offline,
            version: format!("HTTP {}", status.as_u16()),
            ping_ms,
            hint: None,
        }
    }

    pub async fn list_torrents(&self) -> Result<Vec<TorrentItem>, TorrServerError> {
        let url = format!("{}/torrents", self.base_url);
        let resp = self
            .with_auth(self.http.post(&url).json(&json!({ "action": "list" })))
            .send()
            .await?;
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(TorrServerError::Status(status.as_u16(), body));
        }
        let trimmed = body.trim();
        if trimmed.is_empty() || trimmed == "null" {
            return Ok(Vec::new());
        }
        let val: Value = serde_json::from_str(trimmed)?;
        Ok(parse_torrents_list_value(&val))
    }

    pub async fn add_magnet(
        &self,
        link: &str,
        title: Option<&str>,
        poster: Option<&str>,
    ) -> Result<String, TorrServerError> {
        let url = format!("{}/torrents", self.base_url);
        let payload = json!({
            "action": "add",
            "link": link,
            "title": title.unwrap_or(""),
            "poster": poster.unwrap_or(""),
            "save_to_db": true
        });
        let resp = self
            .with_auth(self.http.post(&url).json(&payload))
            .send()
            .await?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(TorrServerError::Status(status.as_u16(), text));
        }
        let hash = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v.get("hash").and_then(Value::as_str).map(String::from))
            .unwrap_or_default();
        Ok(hash)
    }

    pub async fn upload_torrent_file(&self, path: &Path) -> Result<String, TorrServerError> {
        let path_owned = path.to_path_buf();
        let bytes = tokio::task::spawn_blocking(move || std::fs::read(&path_owned))
            .await
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))??;

        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("upload.torrent")
            .to_string();

        let part = Part::bytes(bytes)
            .file_name(file_name)
            .mime_str("application/x-bittorrent")?;
        let form = Form::new().text("save", "true").part("file", part);

        let url = format!("{}/torrent/upload", self.base_url);
        let resp = self
            .with_auth(self.http.post(&url).multipart(form))
            .send()
            .await?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(TorrServerError::Status(status.as_u16(), text));
        }
        let hash = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v.get("hash").and_then(Value::as_str).map(String::from))
            .unwrap_or_default();
        Ok(hash)
    }

    pub async fn drop_torrent(&self, hash: &str) -> Result<(), TorrServerError> {
        self.torrent_hash_action("drop", hash).await
    }

    pub async fn remove_torrent(&self, hash: &str) -> Result<(), TorrServerError> {
        self.torrent_hash_action("rem", hash).await
    }

    async fn torrent_hash_action(&self, action: &str, hash: &str) -> Result<(), TorrServerError> {
        let url = format!("{}/torrents", self.base_url);
        let resp = self
            .with_auth(
                self.http
                    .post(&url)
                    .json(&json!({ "action": action, "hash": hash })),
            )
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let msg = resp.text().await.unwrap_or_default();
            return Err(TorrServerError::Status(status.as_u16(), msg));
        }
        Ok(())
    }

    pub(crate) async fn post_torrents_raw(&self, payload: Value) -> Result<Value, TorrServerError> {
        let url = format!("{}/torrents", self.base_url);
        let resp = self
            .with_auth(self.http.post(&url).json(&payload))
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let msg = resp.text().await.unwrap_or_default();
            return Err(TorrServerError::Status(status.as_u16(), msg));
        }
        Ok(resp.json::<Value>().await?)
    }

    pub async fn get_settings(&self) -> Result<TorrServerRemoteSettings, TorrServerError> {
        let url = format!("{}/settings", self.base_url);
        let resp = self
            .with_auth(self.http.post(&url).json(&json!({ "action": "get" })))
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let msg = resp.text().await.unwrap_or_default();
            return Err(TorrServerError::Status(status.as_u16(), msg));
        }
        let val: Value = resp.json().await?;
        let cache_bytes = val.get("CacheSize").and_then(Value::as_u64).unwrap_or(67_108_864);
        Ok(TorrServerRemoteSettings {
            cache_size_mb: ((cache_bytes / (1024 * 1024)) as u32).max(16),
            preload_pct: val.get("PreloadCache").and_then(Value::as_u64).unwrap_or(50).min(100) as u8,
            readahead_pct: val.get("ReaderReadAHead").and_then(Value::as_u64).unwrap_or(95).min(100) as u8,
            connections_limit: val.get("ConnectionsLimit").and_then(Value::as_u64).unwrap_or(25).max(5) as u32,
            use_disk_cache: val.get("UseDisk").and_then(Value::as_bool).unwrap_or(false),
            ipv6: val.get("EnableIPv6").and_then(Value::as_bool).unwrap_or(false),
            dlna: val.get("EnableDLNA").and_then(Value::as_bool).unwrap_or(true),
            rutor_search: val.get("EnableRutorSearch").and_then(Value::as_bool).unwrap_or(false),
        })
    }

    pub async fn push_settings(&self, cfg: &EngineSettings) -> Result<(), TorrServerError> {
        let norm = cfg.clone().normalized();
        let url = format!("{}/settings", self.base_url);
        let mut sets_obj = match self
            .with_auth(self.http.post(&url).json(&json!({ "action": "get" })))
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => resp
                .json::<Value>()
                .await
                .ok()
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default(),
            _ => serde_json::Map::new(),
        };
        sets_obj.insert("CacheSize".to_string(), json!((norm.cache_size_mb as u64) * 1024 * 1024));
        sets_obj.insert("PreloadCache".to_string(), json!(norm.preload_pct));
        sets_obj.insert("ReaderReadAHead".to_string(), json!(norm.readahead_pct));
        sets_obj.insert("ConnectionsLimit".to_string(), json!(norm.connections_limit));
        sets_obj.insert("UseDisk".to_string(), json!(norm.use_disk_cache));
        sets_obj.insert("EnableIPv6".to_string(), json!(norm.ipv6));
        sets_obj.insert("EnableDLNA".to_string(), json!(norm.dlna));
        sets_obj.insert("EnableRutorSearch".to_string(), json!(norm.rutor_search));

        let payload = json!({
            "action": "set",
            "sets": Value::Object(sets_obj)
        });
        let resp = self
            .with_auth(self.http.post(&url).json(&payload))
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let msg = resp.text().await.unwrap_or_default();
            return Err(TorrServerError::Status(status.as_u16(), msg));
        }
        Ok(())
    }

    pub async fn fetch_playlist_m3u(&self, hash: Option<&str>) -> Result<String, TorrServerError> {
        let url = match hash {
            Some(h) => format!("{}/playlist?hash={}", self.base_url, percent_encode_basic(h)),
            None => format!("{}/playlistall/all.m3u", self.base_url),
        };
        let resp = self.with_auth(self.http.get(&url)).send().await?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(TorrServerError::Status(status.as_u16(), text));
        }
        Ok(text)
    }

    /// Returns true only when `.m3u` body actually contains at least one playable HTTP(S) stream URL.
    pub fn m3u_has_valid_streams(m3u: &str) -> bool {
        m3u.lines().any(|line| {
            let trimmed = line.trim();
            !trimmed.is_empty()
                && !trimmed.starts_with('#')
                && (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        })
    }

    /// Triggers a short non-blocking preload request so MatriX begins fetching torrent metadata & buffer.
    pub async fn preload_torrent(&self, hash: &str, file_id: i32) {
        let url = format!(
            "{}/stream/video.mkv?link={}&index={}&preload",
            self.base_url,
            percent_encode_basic(hash),
            file_id.max(1)
        );
        let _ = self
            .with_auth(self.http.get(&url).timeout(Duration::from_secs(2)))
            .send()
            .await;
    }

    /// Builds a direct `/stream/...` URL embedding HTTP Basic Auth when configured.
    pub fn build_stream_url(&self, hash: &str, file_id: i32, file_name: &str) -> String {
        let base_with_auth = match &self.basic_auth {
            Some((user, pass)) => {
                let u = percent_encode_basic(user);
                let p = percent_encode_basic(pass);
                if let Some(rest) = self.base_url.strip_prefix("http://") {
                    format!("http://{u}:{p}@{rest}")
                } else if let Some(rest) = self.base_url.strip_prefix("https://") {
                    format!("https://{u}:{p}@{rest}")
                } else {
                    self.base_url.clone()
                }
            }
            None => self.base_url.clone(),
        };
        let clean_name = sanitize_stream_filename(file_name);
        let safe_name = percent_encode_basic(&clean_name);
        format!(
            "{base_with_auth}/stream/{safe_name}?link={}&index={}&play",
            percent_encode_basic(hash),
            file_id.max(1)
        )
    }
}

/// Sanitizes a media filename or torrent title into a safe single-segment URL filename
/// without `/` or special characters that break TorrServer `/stream/{name}` routing.
pub fn sanitize_stream_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
    let mut cleaned = String::with_capacity(base.len().min(80));
    let mut prev_space = false;
    for ch in base.chars() {
        let mapped = match ch {
            '/' | '\\' | '?' | '#' | '%' | ':' | '"' | '<' | '>' | '|' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        };
        if mapped.is_whitespace() {
            if !prev_space && !cleaned.is_empty() {
                cleaned.push('_');
                prev_space = true;
            }
        } else {
            cleaned.push(mapped);
            prev_space = false;
        }
        if cleaned.len() >= 72 {
            break;
        }
    }
    let trimmed = cleaned.trim_matches(['_', '.', '-']).to_string();
    if trimmed.is_empty() {
        return "video.mkv".to_string();
    }
    let lower = trimmed.to_ascii_lowercase();
    let has_media_ext = [
        ".mkv", ".mp4", ".avi", ".ts", ".m4v", ".mov", ".webm", ".wmv", ".mpg", ".mpeg", ".m2ts",
        ".flac", ".mp3", ".aac", ".ogg",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext));
    if has_media_ext {
        trimmed
    } else {
        format!("{trimmed}.mkv")
    }
}

fn is_silo_yaml_response(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.starts_with("---") || lower.contains("version:") || lower.contains("silo")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_slash_and_colons_in_stream_filename() {
        let name = sanitize_stream_filename("Человек-паук / Spider-Man: Brand New Day (2026)");
        assert!(!name.contains('/'));
        assert!(!name.contains(':'));
        assert!(name.ends_with(".mkv"));
        assert_eq!(sanitize_stream_filename("Season 1/Episode 02.mp4"), "Episode_02.mp4");
        assert_eq!(sanitize_stream_filename("///"), "video.mkv");
    }

    #[test]
    fn detects_empty_vs_valid_m3u_playlists() {
        assert!(!TorrServerClient::m3u_has_valid_streams("#EXTM3U\n#EXTINF:0,Empty\n"));
        assert!(TorrServerClient::m3u_has_valid_streams(
            "#EXTM3U\n#EXTINF:0,Movie\nhttp://127.0.0.1:8090/stream/movie.mkv?link=abc&index=1&play\n"
        ));
    }
}
