use reqwest::{Client, Proxy};
use serde::Deserialize;
use std::error::Error;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

const GITHUB_RELEASES_URL: &str =
    "https://api.github.com/repos/YouROK/TorrServer/releases?per_page=25";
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
    #[cfg(target_os = "android")]
    {
        "TorrServer-android-arm64"
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos"), not(target_os = "android")))]
    {
        "TorrServer-linux-amd64"
    }
}

/// Direct GitHub `releases/latest/download` URL used when `auto` cannot query the GitHub API.
pub fn latest_direct_release() -> MatriXRelease {
    let asset = platform_matrix_asset_name();
    MatriXRelease {
        tag: "latest".to_string(),
        asset_name: asset.to_string(),
        download_url: format!(
            "https://github.com/YouROK/TorrServer/releases/latest/download/{asset}"
        ),
    }
}

pub fn fallback_matrix_releases() -> Vec<MatriXRelease> {
    let asset = platform_matrix_asset_name();
    [
        "MatriX.141",
        "MatriX.140",
        "MatriX.139",
        "MatriX.138",
        "MatriX.137",
        "MatriX.136",
    ]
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

fn build_http_client(
    connect_secs: u64,
    total_secs: u64,
    proxy_url: Option<&str>,
    http1_only: bool,
) -> Result<Client, String> {
    let mut b = Client::builder()
        .connect_timeout(Duration::from_secs(connect_secs))
        .timeout(Duration::from_secs(total_secs))
        .user_agent("AsrX/1.4");
    if http1_only {
        b = b.http1_only();
    }
    if let Some(p) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        let proxy = Proxy::all(p).map_err(|e| format!("Invalid proxy {p}: {e}"))?;
        b = b.proxy(proxy);
    }
    b.build().map_err(|e| format!("HTTP client error: {e}"))
}

fn format_error_chain(err: &(dyn Error + 'static)) -> String {
    let mut out = err.to_string();
    let mut cur = err.source();
    while let Some(src) = cur {
        let part = src.to_string();
        if !out.contains(&part) {
            out.push_str(" -> ");
            out.push_str(&part);
        }
        cur = src.source();
    }
    out
}

async fn fetch_releases_once(proxy_url: Option<&str>) -> Result<Vec<MatriXRelease>, String> {
    let client = build_http_client(12, 20, proxy_url, false)?;
    let resp = client
        .get(GITHUB_RELEASES_URL)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|e| format_error_chain(&e))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub API HTTP {}", resp.status().as_u16()));
    }
    let items: Vec<GhRelease> = resp
        .json()
        .await
        .map_err(|e| format!("GitHub JSON parse failed: {e}"))?;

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
        Err("GitHub returned no matching MatriX releases".to_string())
    } else {
        Ok(parsed)
    }
}

/// Fetches live MatriX releases from GitHub API (tries direct/system-proxy, then optional AmneziaWG proxy).
pub async fn fetch_matrix_releases_with_proxy(
    proxy_url: Option<&str>,
) -> Result<Vec<MatriXRelease>, String> {
    match fetch_releases_once(None).await {
        Ok(list) => Ok(list),
        Err(direct_err) => {
            if let Some(px) = proxy_url.filter(|s| !s.trim().is_empty()) {
                fetch_releases_once(Some(px))
                    .await
                    .map_err(|px_err| format!("Direct: {direct_err} | Proxy: {px_err}"))
            } else {
                Err(direct_err)
            }
        }
    }
}

/// Fetches MatriX releases from GitHub API, falling back to built-in list on network failure.
pub async fn fetch_matrix_releases() -> Vec<MatriXRelease> {
    fetch_matrix_releases_with_proxy(None)
        .await
        .unwrap_or_else(|_| fallback_matrix_releases())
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

/// Downloads a MatriX binary with up to 3 retry attempts, live progress + speed (B/s), optional SOCKS5 proxy fallback, and MZ validation.
pub async fn download_matrix_binary_with_proxy<F>(
    release: &MatriXRelease,
    dest_path: &Path,
    proxy_url: Option<&str>,
    mut on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(u64, Option<u64>, u64),
{
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create torrserver dir: {e}"))?;
    }

    let part_path = dest_path.with_extension("exe.part");
    let mut last_err = String::new();
    let clean_proxy = proxy_url.map(str::trim).filter(|s| !s.is_empty());

    for attempt in 1..=DOWNLOAD_ATTEMPTS {
        let _ = fs::remove_file(&part_path);
        let (use_proxy, http1_only) = match attempt {
            1 => (None, false),
            2 => (clean_proxy, clean_proxy.is_none()),
            _ => (clean_proxy, true),
        };
        let client = match build_http_client(15, 300, use_proxy, http1_only) {
            Ok(c) => c,
            Err(err) => {
                last_err = format!("Попытка {attempt}/{DOWNLOAD_ATTEMPTS}: {err}");
                continue;
            }
        };

        let checksum_hint = fetch_matrix_expected_sha256(&client, &release.tag, &release.asset_name).await;
        match download_once(&client, &release.download_url, &part_path, &mut on_progress).await {
            Ok(_) => match validate_pe_binary(&part_path, MIN_MATRIX_BINARY_BYTES) {
                Ok(size) => {
                    if let Some(ref exp) = checksum_hint {
                        let bytes = fs::read(&part_path)
                            .map_err(|e| format!("Ошибка чтения файла для SHA-256: {e}"))?;
                        if let Err(err) = crate::sidecar_verify::verify_sha256_bytes(&bytes, exp, "TorrServer MatriX") {
                            let _ = fs::remove_file(&part_path);
                            last_err = format!("Попытка {attempt}/{DOWNLOAD_ATTEMPTS}: {err}");
                            continue;
                        }
                    }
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
                    last_err = format!("Попытка {attempt}/{DOWNLOAD_ATTEMPTS}: {err}");
                }
            },
            Err(err) => {
                let _ = fs::remove_file(&part_path);
                last_err = format!("Попытка {attempt}/{DOWNLOAD_ATTEMPTS}: {err}");
            }
        }
        tokio::time::sleep(Duration::from_millis(700 * attempt as u64)).await;
    }

    Err(last_err)
}

async fn fetch_matrix_expected_sha256(
    client: &Client,
    tag: &str,
    asset_name: &str,
) -> Option<String> {
    let api_url = if tag == "latest" {
        "https://api.github.com/repos/YouROK/TorrServer/releases/latest".to_string()
    } else {
        format!("https://api.github.com/repos/YouROK/TorrServer/releases/tags/{tag}")
    };
    let resp = client
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: serde_json::Value = resp.json().await.ok()?;
    let assets = val.get("assets")?.as_array()?;
    let mut sum_url = None;
    for a in assets {
        let name = a.get("name").and_then(serde_json::Value::as_str).unwrap_or("");
        if name.eq_ignore_ascii_case(asset_name) {
            if let Some(d) = crate::sidecar_verify::extract_github_asset_digest(a) {
                return Some(d);
            }
        }
        let low = name.to_ascii_lowercase();
        if low.contains("sha256") || low.contains("checksum") {
            sum_url = a.get("browser_download_url").and_then(serde_json::Value::as_str).map(String::from);
        }
    }
    if let Some(url) = sum_url {
        return crate::sidecar_verify::fetch_checksum_for_asset(client, &url, asset_name).await;
    }
    None
}

/// Backwards-compatible wrapper without explicit proxy or speed argument.
pub async fn download_matrix_binary<F>(
    release: &MatriXRelease,
    dest_path: &Path,
    mut on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(u64, Option<u64>),
{
    download_matrix_binary_with_proxy(release, dest_path, None, |done, total, _speed| {
        on_progress(done, total);
    })
    .await
}

async fn download_once<F>(
    client: &Client,
    url: &str,
    part_path: &Path,
    on_progress: &mut F,
) -> Result<(), String>
where
    F: FnMut(u64, Option<u64>, u64),
{
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Ошибка сети: {}", format_error_chain(&e)))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }

    let total = resp.content_length();
    let mut file = File::create(part_path).map_err(|e| format!("Ошибка создания файла: {e}"))?;
    let mut downloaded = 0u64;
    let started = Instant::now();
    let mut sample_at = started;
    let mut sample_bytes = 0u64;
    let mut speed_bps = 0u64;

    on_progress(0, total, 0);

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Обрыв загрузки: {}", format_error_chain(&e)))?
    {
        file.write_all(&chunk)
            .map_err(|e| format!("Ошибка записи на диск: {e}"))?;
        let n = chunk.len() as u64;
        downloaded = downloaded.saturating_add(n);
        sample_bytes = sample_bytes.saturating_add(n);

        let dt = sample_at.elapsed().as_secs_f64();
        if dt >= 0.25 {
            speed_bps = (sample_bytes as f64 / dt) as u64;
            sample_at = Instant::now();
            sample_bytes = 0;
        } else if speed_bps == 0 {
            let total_dt = started.elapsed().as_secs_f64().max(0.05);
            speed_bps = (downloaded as f64 / total_dt) as u64;
        }
        on_progress(downloaded, total, speed_bps);
    }
    file.sync_all()
        .map_err(|e| format!("Ошибка синхронизации диска: {e}"))?;
    on_progress(downloaded, total.or(Some(downloaded)), speed_bps);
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
