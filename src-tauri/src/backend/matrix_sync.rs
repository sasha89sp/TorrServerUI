//! MatriX `/settings` pull and GitHub Releases version check (`YouROK/TorrServer`).

use std::time::Duration;

use reqwest::Client;
use serde::Serialize;
use serde_json::{json, Value};
use torrserver_core::settings::EngineSettings;

#[derive(Debug, Clone, Serialize)]
pub struct MatrixReleaseInfo {
    pub tag_name: String,
    pub html_url: String,
    pub published_at: String,
    pub error: Option<String>,
}

/// Reads active configuration from a running TorrServer MatriX (`POST /settings { action: "get" }`).
pub async fn fetch_matrix_settings(
    http: &Client,
    base_url: &str,
    mut base: EngineSettings,
) -> Result<EngineSettings, String> {
    let endpoint = format!("{}/settings", base_url.trim_end_matches('/'));
    let resp = http
        .post(&endpoint)
        .json(&json!({ "action": "get" }))
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .map_err(|e| format!("Не удалось считать /settings из MatriX: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("MatriX /settings HTTP {}", resp.status()));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("Некорректный JSON настроек MatriX: {e}"))?;
    if let Some(bytes) = val.get("CacheSize").and_then(Value::as_u64) {
        let mb = (bytes / (1024 * 1024)).max(16) as u32;
        base.cache_size_mb = mb;
    }
    if let Some(v) = val.get("PreloadCache").and_then(Value::as_u64) {
        base.preload_pct = v.min(100) as u8;
    }
    if let Some(v) = val.get("ReaderReadAHead").and_then(Value::as_u64) {
        base.readahead_pct = v.min(100) as u8;
    }
    if let Some(v) = val.get("ConnectionsLimit").and_then(Value::as_u64) {
        base.connections_limit = v.max(5) as u32;
    }
    if let Some(v) = val.get("UseDisk").and_then(Value::as_bool) {
        base.use_disk_cache = v;
    }
    if let Some(v) = val.get("EnableDLNA").and_then(Value::as_bool) {
        base.dlna = v;
    }
    if let Some(v) = val.get("EnableRutorSearch").and_then(Value::as_bool) {
        base.rutor_search = v;
    }
    if let Some(v) = val.get("EnableIPv6").and_then(Value::as_bool) {
        base.ipv6 = v;
    }
    Ok(base.normalized())
}

/// Checks the latest release tag on `YouROK/TorrServer`.
pub async fn check_matrix_latest_release(http: &Client) -> MatrixReleaseInfo {
    let url = "https://api.github.com/repos/YouROK/TorrServer/releases/latest";
    let fallback = "https://github.com/YouROK/TorrServer/releases/latest".to_string();
    let fail = |msg: String| MatrixReleaseInfo {
        tag_name: String::new(),
        html_url: fallback.clone(),
        published_at: String::new(),
        error: Some(msg),
    };
    let resp = match http
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(8))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return fail(e.to_string()),
    };
    if !resp.status().is_success() {
        return fail(format!("GitHub API HTTP {}", resp.status().as_u16()));
    }
    let val: Value = match resp.json().await {
        Ok(v) => v,
        Err(e) => return fail(e.to_string()),
    };
    MatrixReleaseInfo {
        tag_name: val.get("tag_name").and_then(Value::as_str).unwrap_or("").to_string(),
        html_url: val
            .get("html_url")
            .and_then(Value::as_str)
            .unwrap_or(&fallback)
            .to_string(),
        published_at: val
            .get("published_at")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        error: None,
    }
}
