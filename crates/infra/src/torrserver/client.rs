use reqwest::multipart::{Form, Part};
use reqwest::{Client, RequestBuilder, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, Instant};
use thiserror::Error;
use torrserver_core::{
    detect_is_series, parse_quality_tags, percent_encode_basic, EngineHealth, EngineSettings,
    TorrentItem, TorrentStatus,
};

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
    http: Client,
    base_url: String,
    basic_auth: Option<(String, String)>,
}

impl TorrServerClient {
    pub fn new(base_url: impl Into<String>, basic_auth: Option<(String, String)>) -> Self {
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(10))
            .user_agent("TorrServerUI")
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            http,
            base_url: base_url.into().trim().trim_end_matches('/').to_string(),
            basic_auth: basic_auth.filter(|(u, _)| !u.trim().is_empty()),
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    fn with_auth(&self, req: RequestBuilder) -> RequestBuilder {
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
        if !status.is_success() {
            let msg = resp.text().await.unwrap_or_default();
            return Err(TorrServerError::Status(status.as_u16(), msg));
        }

        let raw: Vec<RawTorrent> = resp.json().await.unwrap_or_default();
        Ok(raw.into_iter().map(RawTorrent::into_domain).collect())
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
            rutor_search: val.get("EnableRutorSearch").and_then(Value::as_bool).unwrap_or(true),
        })
    }

    pub async fn push_settings(&self, cfg: &EngineSettings) -> Result<(), TorrServerError> {
        let norm = cfg.clone().normalized();
        let url = format!("{}/settings", self.base_url);
        let payload = json!({
            "action": "set",
            "sets": {
                "CacheSize": (norm.cache_size_mb as u64) * 1024 * 1024,
                "PreloadCache": norm.preload_pct,
                "ReaderReadAHead": norm.readahead_pct,
                "ConnectionsLimit": norm.connections_limit,
                "UseDisk": norm.use_disk_cache,
                "EnableIPv6": norm.ipv6,
                "EnableDLNA": norm.dlna,
                "EnableRutorSearch": norm.rutor_search
            }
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
        let safe_name = if file_name.trim().is_empty() {
            "video.mkv".to_string()
        } else {
            percent_encode_basic(file_name.trim())
        };
        format!(
            "{base_with_auth}/stream/{safe_name}?link={}&index={file_id}&play",
            percent_encode_basic(hash)
        )
    }
}

fn is_silo_yaml_response(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.starts_with("---") || lower.contains("version:") || lower.contains("silo")
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct RawTorrent {
    hash: String,
    title: String,
    name: String,
    torrent_size: u64,
    download_speed: f64,
    upload_speed: f64,
    connected_seeders: u32,
    active_peers: u32,
    total_peers: u32,
    loaded_size: u64,
    preload_size: u64,
    preloaded_bytes: u64,
    stat: i32,
    timestamp: i64,
    file_stats: Vec<RawFileStat>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct RawFileStat {
    path: String,
}

impl RawTorrent {
    fn into_domain(self) -> TorrentItem {
        let title = if !self.title.trim().is_empty() {
            self.title
        } else if !self.name.trim().is_empty() {
            self.name
        } else {
            self.hash.clone()
        };

        let video_count = self
            .file_stats
            .iter()
            .filter(|f| is_video_path(&f.path))
            .count();

        let status = match self.stat {
            2 | 3 => TorrentStatus::Active,
            1 => TorrentStatus::Buffering,
            4 => TorrentStatus::Done,
            _ => TorrentStatus::Paused,
        };

        let preload_pct = if self.preload_size > 0 {
            ((self.preloaded_bytes.saturating_mul(100)) / self.preload_size).min(100) as u8
        } else if self.torrent_size > 0 {
            ((self.loaded_size.saturating_mul(100)) / self.torrent_size).min(100) as u8
        } else {
            0
        };

        let tags = parse_quality_tags(&title);
        let is_series = detect_is_series(&title, video_count);

        TorrentItem {
            hash: self.hash,
            title,
            tracker: "TorrServer".to_string(),
            is_series,
            size_bytes: self.torrent_size,
            down_speed_bps: self.download_speed.max(0.0) as u64,
            up_speed_bps: self.upload_speed.max(0.0) as u64,
            seeds: self.connected_seeders,
            peers: self.active_peers.max(self.total_peers),
            cache_bytes: self.loaded_size.max(self.preloaded_bytes),
            preload_pct,
            status,
            added_at: self.timestamp,
            tags,
        }
    }
}

fn is_video_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [
        ".mkv", ".mp4", ".avi", ".mov", ".wmv", ".ts", ".m2ts", ".flv", ".webm", ".m4v", ".mpg",
        ".mpeg",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}
