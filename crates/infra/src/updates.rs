use chrono::{DateTime, Local, Utc};
use reqwest::Client;
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use torrserver_core::{is_newer_version, AppUpdateInfo, CrashLogStatus};

#[derive(Debug, Deserialize)]
struct GithubReleaseAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GithubLatestRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<GithubReleaseAsset>,
}

fn select_os_release_asset(assets: &[GithubReleaseAsset]) -> Option<&GithubReleaseAsset> {
    let pick = |predicate: fn(&str) -> bool| {
        assets
            .iter()
            .find(|a| !a.browser_download_url.is_empty() && predicate(&a.name.to_ascii_lowercase()))
    };
    #[cfg(target_os = "windows")]
    {
        return pick(|n| n.ends_with(".zip") && (n.contains("win") || n.contains("x64")))
            .or_else(|| pick(|n| n.ends_with(".exe")));
    }
    #[cfg(target_os = "macos")]
    {
        return pick(|n| n.ends_with(".dmg") && n.contains("universal"))
            .or_else(|| pick(|n| n.ends_with(".dmg")))
            .or_else(|| pick(|n| n.ends_with(".zip") && n.contains("macos")));
    }
    #[cfg(target_os = "android")]
    {
        return pick(|n| n.ends_with(".apk"));
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
    {
        return pick(|n| n.contains("linux") || n.ends_with(".appimage") || n.ends_with(".tar.gz"));
    }
}

/// Checks GitHub Releases API for the newest version of the application.
pub async fn check_github_app_update(
    repo_slug: &str,
    current_version: &str,
) -> Result<AppUpdateInfo, String> {
    let slug = repo_slug.trim().trim_matches('/');
    let valid_slug = slug.split('/').count() == 2
        && slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'));
    if !valid_slug {
        return Err("Invalid GitHub repository slug (expected owner/repo)".to_string());
    }

    let url = format!("https://api.github.com/repos/{slug}/releases/latest");
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(12))
        .user_agent("TorrServerUI-Updater/1.3")
        .build()
        .map_err(|e| format!("Update HTTP client error: {e}"))?;

    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("GitHub update check failed: {e}"))?;

    let rel: GithubLatestRelease = if resp.status().as_u16() == 404 {
        let list_url = format!("https://api.github.com/repos/{slug}/releases?per_page=1");
        let list_resp = client
            .get(&list_url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .map_err(|e| format!("GitHub update check failed: {e}"))?;
        if !list_resp.status().is_success() {
            return Err(format!("GitHub API HTTP {}", list_resp.status().as_u16()));
        }
        let items: Vec<GithubLatestRelease> = list_resp
            .json()
            .await
            .map_err(|e| format!("GitHub release JSON error: {e}"))?;
        items
            .into_iter()
            .next()
            .ok_or_else(|| "В репозитории пока нет опубликованных релизов GitHub.".to_string())?
    } else if !resp.status().is_success() {
        return Err(format!("GitHub API HTTP {}", resp.status().as_u16()));
    } else {
        resp.json()
            .await
            .map_err(|e| format!("GitHub release JSON error: {e}"))?
    };

    let latest = rel.tag_name.trim().to_string();
    let update_available = is_newer_version(current_version, &latest);
    let matched_asset = select_os_release_asset(&rel.assets);
    let release_url = matched_asset
        .map(|a| a.browser_download_url.clone())
        .unwrap_or(rel.html_url);
    let body_notes = rel
        .body
        .lines()
        .take(36)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    let notes = match matched_asset {
        Some(asset) if !body_notes.is_empty() => {
            format!("Файл для вашей ОС: {}\n\n{}", asset.name, body_notes)
        }
        Some(asset) => format!("Файл для вашей ОС: {}", asset.name),
        None => body_notes,
    };

    Ok(AppUpdateInfo {
        current_version: current_version.to_string(),
        latest_version: latest,
        update_available,
        release_url,
        notes,
    })
}

/// Reads `UserData/crash.log` status and tail preview without failing on missing files.
pub fn inspect_crash_log(crash_path: &Path) -> CrashLogStatus {
    let Ok(meta) = fs::metadata(crash_path) else {
        return CrashLogStatus::default();
    };
    let modified_label = meta
        .modified()
        .ok()
        .map(|st| {
            let dt: DateTime<Local> = st.into();
            dt.format("%Y-%m-%d %H:%M").to_string()
        })
        .unwrap_or_else(|| "unknown".to_string());
    let content = fs::read_to_string(crash_path).unwrap_or_default();
    let preview = content
        .lines()
        .rev()
        .take(10)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n");

    CrashLogStatus {
        exists: true,
        size_bytes: meta.len(),
        modified_label,
        preview,
    }
}

pub fn clear_crash_log(crash_path: &Path, read_only: bool) -> Result<(), String> {
    if read_only {
        return Err("Cannot clear crash.log in Read-Only mode".to_string());
    }
    if crash_path.exists() {
        fs::remove_file(crash_path).map_err(|e| format!("Failed to clear crash.log: {e}"))?;
    }
    Ok(())
}

/// Atomically writes a diagnostic or profiler export artifact inside `UserData/Exports/`.
pub fn export_text_artifact(
    exports_dir: &Path,
    prefix: &str,
    ext: &str,
    content: &str,
    read_only: bool,
) -> Result<PathBuf, String> {
    if read_only {
        return Err("Cannot export file in Read-Only mode".to_string());
    }
    fs::create_dir_all(exports_dir).map_err(|e| format!("Create Exports dir failed: {e}"))?;
    let safe_prefix: String = prefix
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let safe_ext: String = ext.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let stamp = Utc::now().format("%Y%m%d_%H%M%S");
    let dest = exports_dir.join(format!("{safe_prefix}_{stamp}.{safe_ext}"));
    let tmp = dest.with_extension("tmp");
    fs::write(&tmp, content).map_err(|e| format!("Write export temp file failed: {e}"))?;
    fs::rename(&tmp, &dest).map_err(|e| format!("Finalize export file failed: {e}"))?;
    Ok(dest)
}

/// Queries VLC's local ephemeral HTTP status endpoint (`127.0.0.1:<port>/requests/status.json`)
/// for `(position_secs, duration_secs)`.
pub async fn poll_vlc_http_position(port: u16, password: &str) -> Option<(u64, u64)> {
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(3))
        .no_proxy()
        .build()
        .ok()?;
    let url = format!("http://127.0.0.1:{port}/requests/status.json");
    let resp = client
        .get(&url)
        .basic_auth("", Some(password))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: serde_json::Value = resp.json().await.ok()?;
    let time = val
        .get("time")
        .and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64)))?;
    let length = val
        .get("length")
        .and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64)))
        .unwrap_or(0);
    Some((time, length))
}

