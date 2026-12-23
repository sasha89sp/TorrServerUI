//! GitHub Releases self-update checker for AsrX Tauri v2 (Stage 4).

use std::time::Duration;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const DEFAULT_REPO: &str = "sasha89sp/TorrServerUI";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_url: String,
    pub asset_name: String,
    pub asset_url: String,
    pub notes_preview: String,
    pub error: Option<String>,
}

fn parse_ver_tuple(raw: &str) -> (u64, u64, u64) {
    let cleaned = raw.trim().trim_start_matches(['v', 'V']);
    let mut parts = cleaned.split('.').map(|p| {
        p.chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse::<u64>()
            .unwrap_or(0)
    });
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn select_os_asset(assets: &[Value]) -> (String, String) {
    let keywords: &[&str] = if cfg!(target_os = "windows") {
        &["windows", "win", ".zip", ".exe"]
    } else if cfg!(target_os = "macos") {
        &["macos", "darwin", ".dmg"]
    } else {
        &["linux", ".appimage", ".deb"]
    };

    for kw in keywords {
        for asset in assets {
            let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let lower = name.to_lowercase();
            if lower.contains(kw) {
                let url = asset
                    .get("browser_download_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                return (name.to_string(), url);
            }
        }
    }
    (String::new(), String::new())
}

pub async fn check_github_update(http: &Client, repo: Option<&str>) -> AppUpdateCheckResult {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let slug = repo
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.contains('/'))
        .unwrap_or(DEFAULT_REPO);
    let api_url = format!("https://api.github.com/repos/{slug}/releases?per_page=1");
    let fallback_page = format!("https://github.com/{slug}/releases");

    match http
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(8))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let list: Vec<Value> = resp.json().await.unwrap_or_default();
            let Some(rel) = list.first() else {
                return AppUpdateCheckResult {
                    current_version: current.clone(),
                    latest_version: current,
                    has_update: false,
                    release_url: fallback_page,
                    asset_name: String::new(),
                    asset_url: String::new(),
                    notes_preview: "Опубликованных релизов пока нет.".to_string(),
                    error: None,
                };
            };
            let tag = rel
                .get("tag_name")
                .and_then(|v| v.as_str())
                .unwrap_or(&current)
                .to_string();
            let has_update = parse_ver_tuple(&tag) > parse_ver_tuple(&current);
            let release_url = rel
                .get("html_url")
                .and_then(|v| v.as_str())
                .unwrap_or(&fallback_page)
                .to_string();
            let body = rel
                .get("body")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .chars()
                .take(480)
                .collect::<String>();
            let assets = rel
                .get("assets")
                .and_then(|v| v.as_array())
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let (asset_name, asset_url) = select_os_asset(assets);

            AppUpdateCheckResult {
                current_version: current,
                latest_version: tag,
                has_update,
                release_url,
                asset_name,
                asset_url,
                notes_preview: body,
                error: None,
            }
        }
        Ok(resp) => AppUpdateCheckResult {
            current_version: current.clone(),
            latest_version: current,
            has_update: false,
            release_url: fallback_page,
            asset_name: String::new(),
            asset_url: String::new(),
            notes_preview: String::new(),
            error: Some(format!("GitHub API HTTP {}", resp.status())),
        },
        Err(err) => AppUpdateCheckResult {
            current_version: current.clone(),
            latest_version: current,
            has_update: false,
            release_url: fallback_page,
            asset_name: String::new(),
            asset_url: String::new(),
            notes_preview: String::new(),
            error: Some(err.to_string()),
        },
    }
}
