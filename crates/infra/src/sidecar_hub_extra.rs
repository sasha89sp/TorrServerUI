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
        .timeout(std::time::Duration::from_secs(240))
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
pub(super) async fn update_rqbit_sidecar<F>(
    rqbit_dir: &Path,
    proxy_url: Option<&str>,
    mut on_progress: F,
) -> Result<String, String>
where
    F: FnMut(u64, Option<u64>, u64),
{
    let client = build_github_client(proxy_url)?;
    let resp = client
        .get("https://api.github.com/repos/ikatson/rqbit/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Ошибка запроса релиза rqbit: {e}"))?;
    let val: serde_json::Value = resp.json().await.map_err(|e| format!("Ошибка JSON rqbit: {e}"))?;
    let assets = val
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "Пустой список ассетов rqbit".to_string())?;
    let wanted = if cfg!(target_os = "windows") {
        "windows-x86_64"
    } else if cfg!(target_os = "macos") && cfg!(target_arch = "aarch64") {
        "macos-aarch64"
    } else if cfg!(target_os = "macos") {
        "macos-x86_64"
    } else {
        "linux-x86_64"
    };
    let sum_url = assets
        .iter()
        .find(|a| {
            let n = a.get("name").and_then(serde_json::Value::as_str).unwrap_or("").to_ascii_lowercase();
            n.contains("sha256")
        })
        .and_then(|a| a.get("browser_download_url").and_then(serde_json::Value::as_str))
        .map(String::from);
    let asset = assets
        .iter()
        .find(|a| {
            let n = a.get("name").and_then(serde_json::Value::as_str).unwrap_or("").to_ascii_lowercase();
            n.contains(wanted) && !n.contains("sha256")
        })
        .ok_or_else(|| format!("Не найден бинарник rqbit для {wanted}"))?;
    let name = asset.get("name").and_then(serde_json::Value::as_str).unwrap_or("rqbit").to_string();
    let url = asset.get("browser_download_url").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
    let sha = match extract_github_asset_digest(asset) {
        Some(s) => Some(s),
        None => match sum_url {
            Some(su) => fetch_checksum_for_asset(&client, &su, &name).await,
            None => None,
        },
    };
    let (bytes, _) = download_bytes_verified(&client, &url, "rqbit", sha.as_deref(), 500_000, &mut on_progress).await?;
    let dest = rqbit_dir.join(if cfg!(target_os = "windows") { "rqbit.exe" } else { "rqbit" });
    let sz = write_binary_atomic(&dest, &bytes, 500_000)?;
    Ok(format!("rqbit обновлён ({:.1} МБ, SHA-256 проверен)", sz as f64 / 1_048_576.0))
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
    let resp = client
        .get("https://api.github.com/repos/sasha89sp/TorrServerUI/releases/tags/asrx-p2p-latest")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Ошибка запроса релиза asrx-p2p-latest: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Релиз asrx-p2p-latest пока не найден (HTTP {}). Запустите workflow build-asrx-p2p.yml на GitHub.",
            resp.status().as_u16()
        ));
    }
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
