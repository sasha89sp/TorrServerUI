use reqwest::Client;
use serde::Deserialize;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

const GITHUB_RELEASES_URL: &str =
    "https://api.github.com/repos/YouROK/TorrServer/releases?per_page=15";
const MIN_MATRIX_BINARY_BYTES: u64 = 5_000_000;
const MIN_LOCAL_BINARY_BYTES: u64 = 1_000_000;
const DOWNLOAD_ATTEMPTS: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatriXRelease {
    pub tag: String,
    pub asset_name: String,
    pub download_url: String,
}

pub fn fallback_matrix_releases() -> Vec<MatriXRelease> {
    ["MatriX.136", "MatriX.135", "MatriX.134", "MatriX.133"]
        .into_iter()
        .map(|tag| MatriXRelease {
            tag: tag.to_string(),
            asset_name: "TorrServer-windows-amd64.exe".to_string(),
            download_url: format!(
                "https://github.com/YouROK/TorrServer/releases/download/{tag}/TorrServer-windows-amd64.exe"
            ),
        })
        .collect()
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    draft: bool,
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

/// Fetches MatriX releases for Windows x64 from GitHub API, falling back to built-in list.
pub async fn fetch_matrix_releases() -> Vec<MatriXRelease> {
    let client = Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("TorrServerUI")
        .build()
        .unwrap_or_else(|_| Client::new());

    let Ok(resp) = client.get(GITHUB_RELEASES_URL).send().await else {
        return fallback_matrix_releases();
    };
    if !resp.status().is_success() {
        return fallback_matrix_releases();
    }
    let Ok(items) = resp.json::<Vec<GhRelease>>().await else {
        return fallback_matrix_releases();
    };

    let mut parsed = Vec::new();
    for rel in items {
        if rel.draft || !rel.tag_name.to_ascii_lowercase().contains("matrix") {
            continue;
        }
        if let Some(asset) = rel
            .assets
            .into_iter()
            .find(|a| a.name.eq_ignore_ascii_case("TorrServer-windows-amd64.exe"))
        {
            parsed.push(MatriXRelease {
                tag: rel.tag_name,
                asset_name: asset.name,
                download_url: asset.browser_download_url,
            });
        }
    }

    if parsed.is_empty() {
        fallback_matrix_releases()
    } else {
        parsed
    }
}

/// Verifies that `path` starts with the PE `MZ` magic header and meets `min_size` bytes.
pub fn validate_pe_binary(path: &Path, min_size: u64) -> Result<u64, String> {
    let meta = fs::metadata(path).map_err(|e| format!("Cannot read binary metadata: {e}"))?;
    if meta.len() < min_size {
        return Err(format!(
            "Binary too small ({} bytes, expected >= {min_size})",
            meta.len()
        ));
    }
    let mut file = File::open(path).map_err(|e| format!("Cannot open binary: {e}"))?;
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic)
        .map_err(|e| format!("Cannot read PE header: {e}"))?;
    if magic != [0x4D, 0x5A] {
        return Err("Invalid executable: missing MZ header".to_string());
    }
    Ok(meta.len())
}

/// Downloads a MatriX binary with up to 3 retry attempts, live progress, and MZ validation.
pub async fn download_matrix_binary<F>(
    release: &MatriXRelease,
    dest_path: &Path,
    mut on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(u64, Option<u64>),
{
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create torrserver dir: {e}"))?;
    }

    let client = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(180))
        .user_agent("TorrServerUI")
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let part_path = dest_path.with_extension("exe.part");
    let mut last_err = String::new();

    for attempt in 1..=DOWNLOAD_ATTEMPTS {
        let _ = fs::remove_file(&part_path);
        match download_once(&client, &release.download_url, &part_path, &mut on_progress).await {
            Ok(_) => match validate_pe_binary(&part_path, MIN_MATRIX_BINARY_BYTES) {
                Ok(size) => {
                    if dest_path.exists() {
                        let _ = fs::remove_file(dest_path);
                    }
                    fs::rename(&part_path, dest_path)
                        .map_err(|e| format!("Failed to finalize binary install: {e}"))?;
                    return Ok(size);
                }
                Err(err) => {
                    let _ = fs::remove_file(&part_path);
                    last_err = format!("Attempt {attempt}/{DOWNLOAD_ATTEMPTS}: {err}");
                }
            },
            Err(err) => {
                let _ = fs::remove_file(&part_path);
                last_err = format!("Attempt {attempt}/{DOWNLOAD_ATTEMPTS}: {err}");
            }
        }
        tokio::time::sleep(Duration::from_millis(800 * attempt as u64)).await;
    }

    Err(last_err)
}

async fn download_once<F>(
    client: &Client,
    url: &str,
    part_path: &Path,
    on_progress: &mut F,
) -> Result<(), String>
where
    F: FnMut(u64, Option<u64>),
{
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Download request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }

    let total = resp.content_length();
    let mut file = File::create(part_path).map_err(|e| format!("File create failed: {e}"))?;
    let mut downloaded = 0u64;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Stream read failed: {e}"))?
    {
        file.write_all(&chunk)
            .map_err(|e| format!("Disk write failed: {e}"))?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        on_progress(downloaded, total);
    }
    file.sync_all()
        .map_err(|e| format!("Disk flush failed: {e}"))?;
    Ok(())
}

/// Validates and copies a user-selected local TorrServer `.exe` into `UserData/torrserver/`.
pub fn install_local_binary(src_path: &Path, dest_path: &Path) -> Result<u64, String> {
    let size = validate_pe_binary(src_path, MIN_LOCAL_BINARY_BYTES)?;
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create directory: {e}"))?;
    }
    if src_path != dest_path {
        fs::copy(src_path, dest_path).map_err(|e| format!("Failed to copy binary: {e}"))?;
    }
    Ok(size)
}
