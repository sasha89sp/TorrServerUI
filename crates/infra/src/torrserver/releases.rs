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

fn platform_matrix_asset_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "TorrServer-windows-amd64.exe"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "TorrServer-darwin-arm64"
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        "TorrServer-darwin-amd64"
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        "TorrServer-linux-amd64"
    }
}

pub fn fallback_matrix_releases() -> Vec<MatriXRelease> {
    let asset = platform_matrix_asset_name();
    ["MatriX.136", "MatriX.135", "MatriX.134", "MatriX.133"]
        .into_iter()
        .map(|tag| MatriXRelease {
            tag: tag.to_string(),
            asset_name: asset.to_string(),
            download_url: format!(
                "https://github.com/YouROK/TorrServer/releases/download/{tag}/{asset}"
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

    let target_asset = platform_matrix_asset_name();
    let mut parsed = Vec::new();
    for rel in items {
        if rel.draft || !rel.tag_name.to_ascii_lowercase().contains("matrix") {
            continue;
        }
        if let Some(asset) = rel
            .assets
            .into_iter()
            .find(|a| a.name.eq_ignore_ascii_case(target_asset))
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

/// Verifies executable header magic per target OS (PE `MZ` strictly on Windows, Mach-O on macOS, ELF on Linux).
pub fn validate_pe_binary(path: &Path, min_size: u64) -> Result<u64, String> {
    let meta = fs::metadata(path).map_err(|e| format!("Cannot read binary metadata: {e}"))?;
    if meta.len() < min_size {
        return Err(format!(
            "Binary too small ({} bytes, expected >= {min_size})",
            meta.len()
        ));
    }
    let mut file = File::open(path).map_err(|e| format!("Cannot open binary: {e}"))?;
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic)
        .map_err(|e| format!("Cannot read binary header: {e}"))?;

    #[cfg(target_os = "windows")]
    if &magic[0..2] != b"MZ" {
        return Err("Invalid Windows executable: missing PE MZ header".to_string());
    }

    #[cfg(target_os = "macos")]
    {
        let valid_macho = matches!(
            magic,
            [0xCF, 0xFA, 0xED, 0xFE]
                | [0xFE, 0xED, 0xFA, 0xCF]
                | [0xCE, 0xFA, 0xED, 0xFE]
                | [0xCA, 0xFE, 0xBA, 0xBE]
                | [0xBE, 0xBA, 0xFE, 0xCA]
        );
        if !valid_macho {
            return Err("Invalid macOS executable: missing Mach-O header".to_string());
        }
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    if &magic[0..4] != b"\x7FELF" {
        return Err("Invalid Unix executable: missing ELF header".to_string());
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
                    torrserver_platform::set_executable_permission(dest_path)?;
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
    torrserver_platform::set_executable_permission(dest_path)?;
    Ok(size)
}
