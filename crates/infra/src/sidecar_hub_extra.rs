//! Extracted Sidecar Hub GitHub updaters (`rqbit` and standalone `asrx-p2p`)
//! with mandatory HTTPS + SHA-256 verification and atomic executable replacement.

use std::path::Path;

#[cfg(not(target_os = "android"))]
use crate::sidecar_verify::{
    download_bytes_verified, extract_github_asset_digest, fetch_checksum_for_asset,
    write_binary_atomic,
};

#[cfg(not(target_os = "android"))]
fn build_github_client(proxy_url: Option<&str>) -> Result<reqwest::Client, String> {
    let mut b = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(12))
        .read_timeout(std::time::Duration::from_secs(35))
        .user_agent("AsrX/1.5");
    if let Some(p) = proxy_url.filter(|s| !s.trim().is_empty()) {
        if let Ok(pr) = reqwest::Proxy::all(p) {
            b = b.proxy(pr);
        }
    }
    b.build().map_err(|e| format!("HTTP client error: {e}"))
}

#[cfg(target_os = "android")]
pub(super) async fn update_rqbit_sidecar<F>(
    _dir: &Path,
    _proxy_url: Option<&str>,
    _on_progress: F,
) -> Result<String, String>
where
    F: FnMut(u64, Option<u64>, u64),
{
    Err("На Android rqbit встроен в APK (W^X).".to_string())
}

#[cfg(not(target_os = "android"))]
fn match_rqbit_asset_name(name_lower: &str) -> bool {
    if name_lower.contains("sha256")
        || name_lower.ends_with(".msi")
        || name_lower.ends_with(".sig")
        || name_lower.ends_with(".asc")
        || name_lower.ends_with(".deb")
        || name_lower.ends_with(".rpm")
        || name_lower.ends_with(".dmg")
        || name_lower.ends_with(".appimage")
    {
        return false;
    }
    if cfg!(target_os = "windows") {
        if name_lower.starts_with("rqbit") && name_lower.ends_with(".exe") {
            return true;
        }
        let has_win = name_lower.contains("windows") || name_lower.contains("win64");
        let has_x64 = name_lower.contains("x86_64")
            || name_lower.contains("amd64")
            || name_lower.contains("x64")
            || name_lower.contains("win64");
        let has_ok_ext = name_lower.ends_with(".exe")
            || name_lower.ends_with(".zip")
            || name_lower.ends_with(".tar.gz")
            || name_lower.ends_with(".tgz");
        has_win && has_x64 && has_ok_ext
    } else if cfg!(target_os = "macos") && cfg!(target_arch = "aarch64") {
        (name_lower.contains("macos") || name_lower.contains("darwin"))
            && name_lower.contains("aarch64")
    } else if cfg!(target_os = "macos") {
        (name_lower.contains("macos") || name_lower.contains("darwin"))
            && name_lower.contains("x86_64")
    } else {
        name_lower.contains("linux") && name_lower.contains("x86_64")
    }
}

#[cfg(not(target_os = "android"))]
fn extract_exe_from_archive(asset_name: &str, payload: &[u8], target_exe: &str) -> Result<Vec<u8>, String> {
    use std::io::{Cursor, Read};
    let lower = asset_name.to_ascii_lowercase();
    if lower.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(Cursor::new(payload))
            .map_err(|e| format!("Ошибка открытия ZIP rqbit: {e}"))?;
        let mut fallback = None;
        for i in 0..zip.len() {
            let mut file = zip.by_index(i).map_err(|e| format!("Ошибка чтения ZIP: {e}"))?;
            if file.is_dir() {
                continue;
            }
            let base = file
                .name()
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if base == target_exe || (base.contains("rqbit") && base.ends_with(".exe")) {
                let mut out = Vec::new();
                file.read_to_end(&mut out)
                    .map_err(|e| format!("Ошибка извлечения {target_exe}: {e}"))?;
                if base == target_exe {
                    return Ok(out);
                }
                fallback = Some(out);
            }
        }
        fallback.ok_or_else(|| format!("В архиве {asset_name} не найден {target_exe}"))
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        let gz = flate2::read::GzDecoder::new(Cursor::new(payload));
        let mut archive = tar::Archive::new(gz);
        for entry in archive.entries().map_err(|e| format!("Ошибка tar rqbit: {e}"))?.flatten() {
            let base = entry
                .path()
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()))
                .unwrap_or_default();
            if base == target_exe || (base.contains("rqbit") && base.ends_with(".exe")) {
                let mut e = entry;
                let mut out = Vec::new();
                e.read_to_end(&mut out)
                    .map_err(|e| format!("Ошибка извлечения {target_exe}: {e}"))?;
                return Ok(out);
            }
        }
        Err(format!("В архиве {asset_name} не найден {target_exe}"))
    } else {
        Ok(payload.to_vec())
    }
}

#[cfg(not(target_os = "android"))]
pub(super) async fn update_rqbit_sidecar<F>(
    rqbit_dir: &Path,
    proxy_url: Option<&str>,
    mut on_progress: F,
) -> Result<String, String>
where
    F: FnMut(u64, Option<u64>, u64),
{
    let client = build_github_client(proxy_url)?;
    let local_name = if cfg!(target_os = "windows") { "rqbit.exe" } else { "rqbit" };
    let mut picked: Option<(String, String, Option<String>)> = None;
    let mut api_note = String::new();

    match client
        .get("https://api.github.com/repos/ikatson/rqbit/releases?per_page=10")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                if let Some(releases) = val.as_array() {
                    'outer: for rel in releases {
                        let Some(assets) = rel.get("assets").and_then(serde_json::Value::as_array) else {
                            continue;
                        };
                        let sum_url = assets
                            .iter()
                            .find(|a| {
                                a.get("name")
                                    .and_then(serde_json::Value::as_str)
                                    .map(|s| s.to_ascii_lowercase().contains("sha256"))
                                    .unwrap_or(false)
                            })
                            .and_then(|a| a.get("browser_download_url").and_then(serde_json::Value::as_str))
                            .map(String::from);
                        // Prefer non-desktop CLI asset first, then any matching asset.
                        for pass in 0..2 {
                            if let Some(asset) = assets.iter().find(|a| {
                                let n = a.get("name").and_then(serde_json::Value::as_str).unwrap_or("").to_ascii_lowercase();
                                match_rqbit_asset_name(&n) && (pass == 1 || !n.contains("desktop"))
                            }) {
                                let name = asset.get("name").and_then(serde_json::Value::as_str).unwrap_or(local_name).to_string();
                                let url = asset.get("browser_download_url").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                                if !url.is_empty() {
                                    let sha = match extract_github_asset_digest(asset) {
                                        Some(s) => Some(s),
                                        None => match sum_url.as_deref() {
                                            Some(su) => fetch_checksum_for_asset(&client, su, &name).await,
                                            None => None,
                                        },
                                    };
                                    picked = Some((name, url, sha));
                                    break 'outer;
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(resp) => {
            api_note = format!("GitHub API HTTP {}", resp.status().as_u16());
        }
        Err(e) => {
            api_note = format!("ошибка сети GitHub API: {e}");
        }
    }

    let (asset_name, url, sha) = if let Some(p) = picked {
        p
    } else if cfg!(target_os = "windows") {
        (
            "rqbit.exe".to_string(),
            "https://github.com/ikatson/rqbit/releases/latest/download/rqbit.exe".to_string(),
            None,
        )
    } else {
        return Err(format!("Не найден бинарник rqbit ({api_note})"));
    };

    let (raw_bytes, _) = download_bytes_verified(
        &client,
        &url,
        "rqbit",
        sha.as_deref(),
        500_000,
        &mut on_progress,
    )
    .await
    .map_err(|e| {
        if api_note.is_empty() {
            e
        } else {
            format!("{e} ({api_note})")
        }
    })?;

    let name_owned = asset_name.clone();
    let bin_bytes = tokio::task::spawn_blocking(move || {
        extract_exe_from_archive(&name_owned, &raw_bytes, local_name)
    })
    .await
    .map_err(|e| format!("Ошибка потока распаковки rqbit: {e}"))??;

    let dest = rqbit_dir.join(local_name);
    let sz = write_binary_atomic(&dest, &bin_bytes, 500_000)?;
    let check_note = if sha.is_some() {
        "SHA-256 проверен"
    } else {
        "PE/ELF проверен"
    };
    Ok(format!("rqbit обновлён ({:.1} МБ, {check_note})", sz as f64 / 1_048_576.0))
}

#[cfg(target_os = "android")]
pub(super) async fn update_asrx_p2p_sidecar<F>(
    _dir: &Path,
    _proxy_url: Option<&str>,
    _on_progress: F,
) -> Result<String, String>
where
    F: FnMut(u64, Option<u64>, u64),
{
    Err("На Android libasrx_p2p.so встроен в APK (W^X).".to_string())
}

#[cfg(not(target_os = "android"))]
pub(super) async fn update_asrx_p2p_sidecar<F>(
    p2p_bin_dir: &Path,
    proxy_url: Option<&str>,
    mut on_progress: F,
) -> Result<String, String>
where
    F: FnMut(u64, Option<u64>, u64),
{
    let (asset_name, local_name) = if cfg!(target_os = "windows") {
        ("asrx-p2p-windows-x64.exe", "asrx-p2p.exe")
    } else if cfg!(target_os = "macos") {
        ("asrx-p2p-macos-universal", "asrx-p2p")
    } else {
        return Err(
            "Готовый бинарник asrx-p2p для Linux пока не публикуется в релизе asrx-p2p-latest."
                .to_string(),
        );
    };

    let client = build_github_client(proxy_url)?;
    let direct_url = format!(
        "https://github.com/sasha89sp/TorrServerUI/releases/download/asrx-p2p-latest/{asset_name}"
    );
    let direct_sum_url =
        "https://github.com/sasha89sp/TorrServerUI/releases/download/asrx-p2p-latest/checksums.txt";

    let (url, sha) = match client
        .get("https://api.github.com/repos/sasha89sp/TorrServerUI/releases/tags/asrx-p2p-latest")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let val: serde_json::Value = resp
                .json()
                .await
                .map_err(|e| format!("Ошибка JSON asrx-p2p-latest: {e}"))?;
            let assets = val
                .get("assets")
                .and_then(serde_json::Value::as_array)
                .ok_or_else(|| "Пустой список файлов в релизе asrx-p2p-latest".to_string())?;
            let sum_url = assets
                .iter()
                .find(|a| {
                    let n = a
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    n == "checksums.txt" || n.contains("sha256")
                })
                .and_then(|a| a.get("browser_download_url").and_then(serde_json::Value::as_str))
                .map(String::from);
            let asset = assets
                .iter()
                .find(|a| {
                    a.get("name")
                        .and_then(serde_json::Value::as_str)
                        .map(|n| n.eq_ignore_ascii_case(asset_name))
                        .unwrap_or(false)
                })
                .ok_or_else(|| format!("Файл {asset_name} не найден в релизе asrx-p2p-latest"))?;
            let url = asset
                .get("browser_download_url")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string();
            let sha = match extract_github_asset_digest(asset) {
                Some(s) => Some(s),
                None => match sum_url {
                    Some(su) => fetch_checksum_for_asset(&client, &su, asset_name).await,
                    None => None,
                },
            };
            (url, sha)
        }
        Ok(resp) if resp.status().as_u16() == 403 || resp.status().as_u16() == 429 => {
            let sha = fetch_checksum_for_asset(&client, direct_sum_url, asset_name).await;
            (direct_url, sha)
        }
        Ok(resp) => {
            return Err(format!(
                "Релиз asrx-p2p-latest пока не найден (HTTP {}). Запустите workflow build-asrx-p2p.yml на GitHub.",
                resp.status().as_u16()
            ));
        }
        Err(e) => {
            return Err(format!("Ошибка запроса релиза asrx-p2p-latest: {e}"));
        }
    };

    let (bytes, _) =
        download_bytes_verified(&client, &url, "asrx-p2p", sha.as_deref(), 500_000, &mut on_progress)
            .await?;
    let dest = p2p_bin_dir.join(local_name);
    let sz = write_binary_atomic(&dest, &bytes, 500_000)?;
    let check_note = if sha.is_some() {
        "SHA-256 проверен"
    } else {
        "checksums.txt не найден"
    };
    Ok(format!(
        "asrx-p2p обновлён ({:.1} МБ, {check_note})",
        sz as f64 / 1_048_576.0
    ))
}
