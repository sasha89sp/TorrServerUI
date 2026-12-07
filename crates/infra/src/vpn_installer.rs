use reqwest::Client;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::torrserver::validate_pe_binary;

/// Ordered list of GitHub repositories providing unprivileged WireGuard / AmneziaWG SOCKS5 proxy binaries.
/// AmneziaWG-aware forks are checked first (supporting Jc/Jmin/Jmax/S1/S2/H1..H4 obfuscation),
/// followed by upstream `pufferffish/wireproxy` as a reliable fallback for standard WireGuard configs.
const VPN_PROXY_REPOS: &[(&str, &str)] = &[
    ("artem-russkikh/wireproxy-awg", "wireproxy-awg"),
    ("octeep/wireproxy", "wireproxy"),
    ("pufferffish/wireproxy", "wireproxy"),
];

#[cfg(target_os = "windows")]
const FALLBACK_WIN64_ARCHIVE: &str =
    "https://github.com/pufferffish/wireproxy/releases/latest/download/wireproxy_windows_amd64.tar.gz";

#[cfg(target_os = "windows")]
pub fn proxy_binary_names() -> &'static [&'static str] {
    &["awg-proxy.exe", "wireproxy.exe", "amneziawg-proxy.exe"]
}

#[cfg(not(target_os = "windows"))]
pub fn proxy_binary_names() -> &'static [&'static str] {
    &["awg-proxy", "wireproxy", "amneziawg-proxy"]
}

pub fn find_installed_vpn_proxy(vpn_dir: &Path) -> Option<PathBuf> {
    for name in proxy_binary_names() {
        let p = vpn_dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Copies a user-selected local proxy binary into `UserData/vpn/awg-proxy(.exe)`.
pub fn install_local_vpn_proxy_binary(vpn_dir: &Path, src: &Path) -> Result<PathBuf, String> {
    if !src.is_file() {
        return Err("Выбранный файл прокси-модуля не найден.".to_string());
    }
    fs::create_dir_all(vpn_dir)
        .map_err(|e| format!("Не удалось создать папку vpn: {e}"))?;
    #[cfg(target_os = "windows")]
    let target = vpn_dir.join("awg-proxy.exe");
    #[cfg(not(target_os = "windows"))]
    let target = vpn_dir.join("awg-proxy");

    if src != target {
        fs::copy(src, &target)
            .map_err(|e| format!("Не удалось скопировать прокси-модуль: {e}"))?;
    }
    #[cfg(target_os = "windows")]
    if let Err(err) = validate_pe_binary(&target, 150_000) {
        let _ = fs::remove_file(&target);
        return Err(format!("Файл прокси не прошёл проверку PE (MZ): {err}"));
    }
    #[cfg(unix)]
    set_unix_exec_bit(&target)?;
    Ok(target)
}

/// Downloads a ready-to-run AmneziaWG / WireGuard SOCKS5 proxy binary from GitHub Releases into `vpn_dir`.
pub async fn download_vpn_proxy_binary(
    vpn_dir: &Path,
    proxy_url: Option<&str>,
) -> Result<(PathBuf, String), String> {
    let client = build_client(proxy_url)?;
    let (asset_url, source_label) = resolve_best_release_asset(&client).await?;

    let resp = client
        .get(&asset_url)
        .send()
        .await
        .map_err(|e| format!("Ошибка загрузки прокси-модуля ({source_label}): {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub вернул HTTP {} при загрузке {source_label}",
            resp.status().as_u16()
        ));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Ошибка чтения архива прокси-модуля: {e}"))?;
    if bytes.len() < 150_000 {
        return Err("Скачанный файл прокси-модуля повреждён или слишком мал.".to_string());
    }

    let dir_owned = vpn_dir.to_path_buf();
    let payload = bytes.to_vec();
    let url_lower = asset_url.to_ascii_lowercase();
    let installed = tokio::task::spawn_blocking(move || {
        extract_or_install_asset(&dir_owned, &payload, &url_lower)
    })
    .await
    .map_err(|e| format!("Ошибка установки прокси-модуля: {e}"))??;

    Ok((installed, source_label))
}

fn build_client(proxy_url: Option<&str>) -> Result<Client, String> {
    let mut b = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(180))
        .user_agent("TorrServerUI/1.1");
    if let Some(p) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(proxy) = reqwest::Proxy::all(p) {
            b = b.proxy(proxy);
        }
    }
    b.build().map_err(|e| format!("HTTP client error: {e}"))
}

async fn resolve_best_release_asset(client: &Client) -> Result<(String, String), String> {
    for (repo, label) in VPN_PROXY_REPOS {
        let api_url = format!("https://api.github.com/repos/{repo}/releases/latest");
        let Ok(resp) = client
            .get(&api_url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(val) = resp.json::<Value>().await else {
            continue;
        };
        let tag = val
            .get("tag_name")
            .and_then(Value::as_str)
            .unwrap_or("latest");
        if let Some(url) = pick_matching_platform_asset(&val) {
            return Ok((url, format!("{label} {tag}")));
        }
    }

    #[cfg(target_os = "windows")]
    {
        Ok((
            FALLBACK_WIN64_ARCHIVE.to_string(),
            "wireproxy (fallback)".to_string(),
        ))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err(
            "Не удалось найти готовый релиз awg-proxy/wireproxy для этой ОС. Выберите бинарник вручную."
                .to_string(),
        )
    }
}

fn pick_matching_platform_asset(release_json: &Value) -> Option<String> {
    let assets = release_json.get("assets")?.as_array()?;
    let (os_tokens, arch_tokens): (&[&str], &[&str]) = target_os_arch_tokens();

    let mut best: Option<(u8, String)> = None;
    for asset in assets {
        let name = asset
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let url = asset
            .get("browser_download_url")
            .and_then(Value::as_str)
            .unwrap_or("");
        if !url.starts_with("https://") || name.ends_with(".sha256") || name.ends_with(".txt") || name.ends_with(".sig") {
            continue;
        }
        let os_ok = os_tokens.iter().any(|t| name.contains(t));
        let arch_ok = arch_tokens.iter().any(|t| name.contains(t));
        if !os_ok || !arch_ok {
            continue;
        }
        let score = if name.ends_with(".exe") {
            3
        } else if name.ends_with(".zip") {
            2
        } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            2
        } else {
            1
        };
        if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
            best = Some((score, url.to_string()));
        }
    }
    best.map(|(_, u)| u)
}

fn target_os_arch_tokens() -> (&'static [&'static str], &'static [&'static str]) {
    #[cfg(target_os = "windows")]
    let os: &[&str] = &["windows", "win64", "win"];
    #[cfg(target_os = "macos")]
    let os: &[&str] = &["darwin", "macos", "osx"];
    #[cfg(target_os = "android")]
    let os: &[&str] = &["android", "linux"];
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
    let os: &[&str] = &["linux"];

    #[cfg(target_arch = "aarch64")]
    let arch: &[&str] = &["arm64", "aarch64"];
    #[cfg(not(target_arch = "aarch64"))]
    let arch: &[&str] = &["amd64", "x86_64", "x64"];

    (os, arch)
}

fn extract_or_install_asset(
    vpn_dir: &Path,
    bytes: &[u8],
    url_lower: &str,
) -> Result<PathBuf, String> {
    fs::create_dir_all(vpn_dir).map_err(|e| format!("Не удалось создать папку vpn: {e}"))?;
    #[cfg(target_os = "windows")]
    let target = vpn_dir.join("awg-proxy.exe");
    #[cfg(not(target_os = "windows"))]
    let target = vpn_dir.join("awg-proxy");

    let is_archive = url_lower.ends_with(".zip")
        || url_lower.ends_with(".tar.gz")
        || url_lower.ends_with(".tgz");

    if !is_archive {
        fs::write(&target, bytes).map_err(|e| format!("Ошибка записи прокси-модуля: {e}"))?;
        finalize_installed_binary(&target)?;
        return Ok(target);
    }

    let archive_name = if url_lower.ends_with(".zip") {
        "vpn_proxy_download.zip"
    } else {
        "vpn_proxy_download.tar.gz"
    };
    let archive_path = vpn_dir.join(archive_name);
    let extract_dir = vpn_dir.join("_vpn_extract_tmp");
    let _ = fs::remove_dir_all(&extract_dir);
    fs::create_dir_all(&extract_dir)
        .map_err(|e| format!("Не удалось создать временную папку распаковки: {e}"))?;
    fs::write(&archive_path, bytes).map_err(|e| format!("Ошибка записи архива: {e}"))?;

    let extracted_ok = run_archive_extract(&archive_path, &extract_dir, url_lower.ends_with(".zip"));
    let result = if !extracted_ok {
        Err("Не удалось распаковать архив прокси-модуля.".to_string())
    } else if let Some(found) = find_extracted_proxy_binary(&extract_dir) {
        fs::copy(&found, &target)
            .map_err(|e| format!("Не удалось скопировать прокси-модуль: {e}"))
            .and_then(|_| finalize_installed_binary(&target))
            .map(|_| target.clone())
    } else {
        Err("В архиве не найден исполняемый файл awg-proxy / wireproxy.".to_string())
    };

    let _ = fs::remove_file(&archive_path);
    let _ = fs::remove_dir_all(&extract_dir);
    result
}

fn finalize_installed_binary(target: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    if let Err(err) = validate_pe_binary(target, 150_000) {
        let _ = fs::remove_file(target);
        return Err(format!("Прокси-модуль не прошёл проверку PE: {err}"));
    }
    #[cfg(unix)]
    set_unix_exec_bit(target)?;
    Ok(())
}

#[cfg(unix)]
fn set_unix_exec_bit(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = fs::metadata(path)
        .map_err(|e| format!("Не удалось прочитать права файла: {e}"))?
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms)
        .map_err(|e| format!("Не удалось выставить chmod +x: {e}"))
}

fn run_archive_extract(archive: &Path, extract_dir: &Path, is_zip: bool) -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let tar_ok = Command::new("tar.exe")
            .args([
                "-xf",
                &archive.display().to_string(),
                "-C",
                &extract_dir.display().to_string(),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if tar_ok {
            return true;
        }
        if is_zip {
            let ps_cmd = format!(
                "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                archive.display().to_string().replace('\'', "''"),
                extract_dir.display().to_string().replace('\'', "''")
            );
            return Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &ps_cmd])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
        }
        false
    }
    #[cfg(not(target_os = "windows"))]
    {
        if is_zip {
            Command::new("unzip")
                .args(["-o", &archive.display().to_string(), "-d", &extract_dir.display().to_string()])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        } else {
            Command::new("tar")
                .args(["-xzf", &archive.display().to_string(), "-C", &extract_dir.display().to_string()])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        }
    }
}

fn find_extracted_proxy_binary(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(found) = find_extracted_proxy_binary(&p) {
                return Some(found);
            }
        } else if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
            let lower = name.to_ascii_lowercase();
            let is_match = lower.contains("wireproxy") || lower.contains("awg-proxy");
            #[cfg(target_os = "windows")]
            let ext_ok = lower.ends_with(".exe");
            #[cfg(not(target_os = "windows"))]
            let ext_ok = !lower.ends_with(".md")
                && !lower.ends_with(".txt")
                && !lower.ends_with(".conf")
                && !lower.ends_with(".json");
            if is_match && ext_ok {
                return Some(p);
            }
        }
    }
    None
}
