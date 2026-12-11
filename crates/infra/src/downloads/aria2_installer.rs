#[cfg(target_os = "windows")]
use reqwest::Client;
#[cfg(target_os = "windows")]
use serde_json::Value;
#[cfg(target_os = "windows")]
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(target_os = "windows")]
use std::process::Command;
#[cfg(target_os = "windows")]
use std::time::Duration;

#[cfg(target_os = "windows")]
use crate::torrserver::validate_pe_binary;

#[cfg(target_os = "windows")]
const ARIA2_FALLBACK_WIN_ZIP: &str =
    "https://github.com/aria2/aria2/releases/download/release-1.37.0/aria2-1.37.0-win-64bit-build1.zip";

/// Downloads the official `aria2c.exe` x64 Windows release from GitHub Releases into `aria2_dir/aria2c.exe`,
/// extracting it cleanly without flashing a console window and validating the PE binary header.
pub async fn download_aria2_binary_with_proxy(
    aria2_dir: &Path,
    vpn_socks5h_proxy: Option<&str>,
) -> Result<PathBuf, String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (aria2_dir, vpn_socks5h_proxy);
        return Err(
            "Автоскачивание aria2c сейчас поддерживается на Windows x64. На Linux/macOS установите пакет aria2 через пакетный менеджер."
                .to_string(),
        );
    }

    #[cfg(target_os = "windows")]
    {
        let client = build_installer_client(vpn_socks5h_proxy)?;
        let zip_url = resolve_latest_win64_zip_url(&client)
            .await
            .unwrap_or_else(|| ARIA2_FALLBACK_WIN_ZIP.to_string());

        let resp = client
            .get(&zip_url)
            .send()
            .await
            .map_err(|e| format!("Не удалось скачать архив aria2c: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "GitHub вернул HTTP {} при загрузке aria2c",
                resp.status().as_u16()
            ));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Ошибка чтения архива aria2c: {e}"))?;
        if bytes.len() < 100_000 {
            return Err("Скачанный архив aria2c повреждён или слишком мал".to_string());
        }

        let dir_owned = aria2_dir.to_path_buf();
        let payload = bytes.to_vec();
        tokio::task::spawn_blocking(move || extract_aria2_zip_win(&dir_owned, &payload))
            .await
            .map_err(|e| format!("Ошибка распаковки aria2c: {e}"))?
    }
}

#[cfg(target_os = "windows")]
fn build_installer_client(vpn_socks5h_proxy: Option<&str>) -> Result<Client, String> {
    let mut b = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(180))
        .user_agent("TorrServerUI/1.1");
    if let Some(p) = vpn_socks5h_proxy.filter(|s| !s.trim().is_empty()) {
        if let Ok(proxy) = reqwest::Proxy::all(p) {
            b = b.proxy(proxy);
        }
    }
    b.build().map_err(|e| format!("HTTP client error: {e}"))
}

#[cfg(target_os = "windows")]
async fn resolve_latest_win64_zip_url(client: &Client) -> Option<String> {
    let resp = client
        .get("https://api.github.com/repos/aria2/aria2/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let assets = val.get("assets")?.as_array()?;
    for asset in assets {
        let name = asset
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        if name.contains("win-64bit") && name.ends_with(".zip") {
            if let Some(url) = asset.get("browser_download_url").and_then(Value::as_str) {
                if url.starts_with("https://") {
                    return Some(url.to_string());
                }
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn extract_aria2_zip_win(aria2_dir: &Path, zip_bytes: &[u8]) -> Result<PathBuf, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fs::create_dir_all(aria2_dir)
        .map_err(|e| format!("Не удалось создать папку aria2: {e}"))?;
    let zip_path = aria2_dir.join("aria2_download.zip");
    let extract_dir = aria2_dir.join("_extract_tmp");
    let _ = fs::remove_dir_all(&extract_dir);
    fs::create_dir_all(&extract_dir)
        .map_err(|e| format!("Не удалось создать временную папку: {e}"))?;
    fs::write(&zip_path, zip_bytes).map_err(|e| format!("Ошибка записи архива: {e}"))?;

    // Prefer Windows 10/11 built-in tar.exe (fast, native), fallback to PowerShell Expand-Archive.
    let tar_ok = Command::new("tar.exe")
        .args([
            "-xf",
            &zip_path.display().to_string(),
            "-C",
            &extract_dir.display().to_string(),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    if !tar_ok {
        let ps_cmd = format!(
            "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
            zip_path.display().to_string().replace('\'', "''"),
            extract_dir.display().to_string().replace('\'', "''")
        );
        let ps_ok = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps_cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ps_ok {
            let _ = fs::remove_file(&zip_path);
            let _ = fs::remove_dir_all(&extract_dir);
            return Err("Не удалось распаковать ZIP-архив aria2c".to_string());
        }
    }

    let found_exe = find_file_recursive(&extract_dir, "aria2c.exe");
    let target = aria2_dir.join("aria2c.exe");
    let res = match found_exe {
        Some(src) => {
            if let Err(err) = fs::copy(&src, &target) {
                Err(format!("Не удалось скопировать aria2c.exe: {err}"))
            } else if let Err(err) = validate_pe_binary(&target, 200_000) {
                let _ = fs::remove_file(&target);
                Err(format!("Файл aria2c.exe не прошёл проверку PE: {err}"))
            } else {
                Ok(target)
            }
        }
        None => Err("В скачанном архиве не найден файл aria2c.exe".to_string()),
    };

    let _ = fs::remove_file(&zip_path);
    let _ = fs::remove_dir_all(&extract_dir);
    res
}

#[cfg(target_os = "windows")]
fn find_file_recursive(dir: &Path, filename_lower: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(found) = find_file_recursive(&p, filename_lower) {
                return Some(found);
            }
        } else if p
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.eq_ignore_ascii_case(filename_lower))
            .unwrap_or(false)
        {
            return Some(p);
        }
    }
    None
}
