use flate2::read::GzDecoder;
use reqwest::Client;
use serde_json::Value;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tar::Archive;
use zip::ZipArchive;

#[cfg(target_os = "windows")]
use crate::torrserver::validate_pe_binary;

/// Ordered list of GitHub repositories providing unprivileged AmneziaWG / WireGuard SOCKS5 proxy binaries.
/// `bropines/awg-wireproxy` is checked first (full AmneziaWG 1.0/1.5/2.0 Jc/Jmin/Jmax/S1..S4/H1..H4 & WARP),
/// followed by other AWG forks and upstream `windtf/wireproxy` for standard WireGuard configs.
const VPN_PROXY_REPOS: &[(&str, &str)] = &[
    ("bropines/awg-wireproxy", "awg-wireproxy"),
    ("ageich/wireproxy-awg", "wireproxy-awg"),
    ("artem-russkikh/wireproxy-awg", "wireproxy-awg"),
    ("windtf/wireproxy", "wireproxy"),
];

#[cfg(target_os = "windows")]
const FALLBACK_WIN64_ARCHIVE: &str =
    "https://github.com/windtf/wireproxy/releases/latest/download/wireproxy_windows_amd64.tar.gz";

const MIN_PROXY_BINARY_BYTES: usize = 150_000;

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
    let target = target_binary_path(vpn_dir);
    if src != target {
        fs::copy(src, &target)
            .map_err(|e| format!("Не удалось скопировать прокси-модуль: {e}"))?;
    }
    finalize_installed_binary(&target)?;
    Ok(target)
}

/// Downloads a ready-to-run AmneziaWG / WireGuard SOCKS5 proxy binary from GitHub Releases into `vpn_dir`.
/// Uses pure-Rust in-memory extraction (`flate2`/`tar`/`zip`) so non-ASCII paths (e.g. Cyrillic) and
/// Android environments work reliably without spawning external `tar.exe`/`powershell.exe`.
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
            "GitHub вернул HTTP {} при загрузке {source_label} ({asset_url})",
            resp.status().as_u16()
        ));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Ошибка чтения архива прокси-модуля ({source_label}): {e}"))?;
    if bytes.len() < MIN_PROXY_BINARY_BYTES {
        return Err(format!(
            "Скачанный файл прокси-модуля ({source_label}) слишком мал ({} байт).",
            bytes.len()
        ));
    }

    let dir_owned = vpn_dir.to_path_buf();
    let payload = bytes.to_vec();
    let label_owned = source_label.clone();
    let asset_name = asset_url
        .rsplit('/')
        .next()
        .unwrap_or(&asset_url)
        .to_string();
    let installed = tokio::task::spawn_blocking(move || {
        extract_and_install_in_memory(&dir_owned, &payload, &label_owned, &asset_name)
    })
    .await
    .map_err(|e| format!("Ошибка установки прокси-модуля: {e}"))??;

    Ok((installed, source_label))
}

fn target_binary_path(vpn_dir: &Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        vpn_dir.join("awg-proxy.exe")
    }
    #[cfg(not(target_os = "windows"))]
    {
        vpn_dir.join("awg-proxy")
    }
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
        // Query `/releases?per_page=5` instead of `/releases/latest` so pre-releases are also found.
        let api_url = format!("https://api.github.com/repos/{repo}/releases?per_page=5");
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
        let Some(releases) = val.as_array() else {
            continue;
        };
        for rel in releases {
            if rel.get("draft").and_then(Value::as_bool).unwrap_or(false) {
                continue;
            }
            let tag = rel
                .get("tag_name")
                .and_then(Value::as_str)
                .unwrap_or("latest");
            if let Some(url) = pick_matching_platform_asset(rel) {
                return Ok((url, format!("{label} {tag}")));
            }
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
    let (os_ok_tokens, os_deny_tokens, arch_ok_tokens, arch_deny_tokens) = platform_asset_rules();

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
        if !url.starts_with("https://") || is_non_binary_asset_name(&name) {
            continue;
        }
        if !asset_matches_rules(
            &name,
            os_ok_tokens,
            os_deny_tokens,
            arch_ok_tokens,
            arch_deny_tokens,
        ) {
            continue;
        }
        let score = if name.ends_with(".exe") {
            3
        } else if name.ends_with(".zip") || name.ends_with(".tar.gz") || name.ends_with(".tgz") {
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

fn is_non_binary_asset_name(name: &str) -> bool {
    const BAD_EXTS: &[&str] = &[
        ".sha256", ".sha512", ".md5", ".txt", ".sig", ".asc", ".deb", ".rpm", ".apk", ".msi",
        ".pkg", ".sbom",
    ];
    BAD_EXTS.iter().any(|ext| name.ends_with(ext)) || name.contains("checksum")
}

fn asset_matches_rules(
    name: &str,
    os_ok: &[&str],
    os_deny: &[&str],
    arch_ok: &[&str],
    arch_deny: &[&str],
) -> bool {
    if os_deny.iter().any(|t| name.contains(t)) || arch_deny.iter().any(|t| name.contains(t)) {
        return false;
    }
    os_ok.iter().any(|t| name.contains(t)) && arch_ok.iter().any(|t| name.contains(t))
}

#[allow(clippy::type_complexity)]
fn platform_asset_rules() -> (
    &'static [&'static str],
    &'static [&'static str],
    &'static [&'static str],
    &'static [&'static str],
) {
    // IMPORTANT: Never use bare `"win"` on Windows because `"darwin".contains("win")` is true!
    #[cfg(target_os = "windows")]
    let (os_ok, os_deny): (&[&str], &[&str]) = (
        &["windows", "win64", "win32"],
        &["darwin", "macos", "osx", "linux", "android", "freebsd", "openbsd", "netbsd"],
    );
    #[cfg(target_os = "macos")]
    let (os_ok, os_deny): (&[&str], &[&str]) = (
        &["darwin", "macos", "osx"],
        &["windows", "win64", "win32", "linux", "android", "freebsd"],
    );
    #[cfg(target_os = "android")]
    let (os_ok, os_deny): (&[&str], &[&str]) = (
        &["android", "linux"],
        &["windows", "win64", "win32", "darwin", "macos", "osx", "freebsd"],
    );
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
    let (os_ok, os_deny): (&[&str], &[&str]) = (
        &["linux"],
        &["windows", "win64", "win32", "darwin", "macos", "osx", "android", "freebsd"],
    );

    #[cfg(target_arch = "aarch64")]
    let (arch_ok, arch_deny): (&[&str], &[&str]) = (
        &["arm64", "aarch64"],
        &["amd64", "x86_64", "x64", "386", "i386", "armv7", "mips"],
    );
    #[cfg(not(target_arch = "aarch64"))]
    let (arch_ok, arch_deny): (&[&str], &[&str]) = (
        &["amd64", "x86_64", "x64"],
        &["arm64", "aarch64", "armv7", "armv6", "386", "i386", "mips", "riscv"],
    );

    (os_ok, os_deny, arch_ok, arch_deny)
}

fn extract_and_install_in_memory(
    vpn_dir: &Path,
    bytes: &[u8],
    source_label: &str,
    asset_name: &str,
) -> Result<PathBuf, String> {
    fs::create_dir_all(vpn_dir).map_err(|e| format!("Не удалось создать папку vpn: {e}"))?;
    let target = target_binary_path(vpn_dir);

    let bin_bytes = extract_proxy_binary_bytes(bytes, source_label, asset_name)?;
    let tmp = vpn_dir.join("_awg_proxy_install.tmp");
    fs::write(&tmp, &bin_bytes).map_err(|e| format!("Ошибка записи прокси-модуля: {e}"))?;
    if fs::rename(&tmp, &target).is_err() {
        let _ = fs::remove_file(&target);
        fs::rename(&tmp, &target).map_err(|e| format!("Не удалось обновить awg-proxy: {e}"))?;
    }
    finalize_installed_binary(&target)?;
    Ok(target)
}

fn extract_proxy_binary_bytes(
    bytes: &[u8],
    source_label: &str,
    asset_name: &str,
) -> Result<Vec<u8>, String> {
    // 1) Raw uncompressed executable
    if is_native_executable_bytes(bytes) && bytes.len() >= MIN_PROXY_BINARY_BYTES {
        return Ok(bytes.to_vec());
    }

    let mut seen_entries: Vec<String> = Vec::new();
    let mut best: Option<(u8, Vec<u8>)> = None;

    // 2) ZIP archive (magic: PK\x03\x04)
    if bytes.len() >= 4 && &bytes[0..4] == b"PK\x03\x04" {
        let mut archive = ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| format!("Не удалось открыть ZIP ({source_label} / {asset_name}): {e}"))?;
        for i in 0..archive.len() {
            let Ok(mut file) = archive.by_index(i) else {
                continue;
            };
            if file.is_dir() {
                continue;
            }
            let name = file.name().to_string();
            let mut data = Vec::new();
            if file.read_to_end(&mut data).is_ok() {
                seen_entries.push(format!("{name} ({} KB)", data.len() / 1024));
                consider_candidate(&name, data, &mut best);
            }
        }
    }
    // 3) GZIP / .tar.gz archive (magic: 0x1F 0x8B)
    else if bytes.len() >= 2 && bytes[0] == 0x1F && bytes[1] == 0x8B {
        let mut decoder = GzDecoder::new(Cursor::new(bytes));
        let mut gunzipped = Vec::new();
        decoder
            .read_to_end(&mut gunzipped)
            .map_err(|e| format!("Не удалось распаковать GZIP ({source_label} / {asset_name}): {e}"))?;

        if is_native_executable_bytes(&gunzipped) && gunzipped.len() >= MIN_PROXY_BINARY_BYTES {
            return Ok(gunzipped);
        }

        let mut tar = Archive::new(Cursor::new(&gunzipped));
        if let Ok(entries) = tar.entries() {
            for entry_res in entries {
                let Ok(mut entry) = entry_res else {
                    continue;
                };
                if !entry.header().entry_type().is_file() {
                    continue;
                }
                let name = entry
                    .path()
                    .ok()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                let mut data = Vec::new();
                if entry.read_to_end(&mut data).is_ok() {
                    seen_entries.push(format!("{name} ({} KB)", data.len() / 1024));
                    consider_candidate(&name, data, &mut best);
                }
            }
        }
    }

    if let Some((_, payload)) = best {
        return Ok(payload);
    }

    let entries_preview = if seen_entries.is_empty() {
        "архив пуст или неизвестный формат".to_string()
    } else {
        seen_entries.into_iter().take(6).collect::<Vec<_>>().join(", ")
    };
    Err(format!(
        "В архиве {source_label} ({asset_name}) не найден исполняемый файл для этой ОС. Содержимое: {entries_preview}"
    ))
}

fn consider_candidate(name: &str, data: Vec<u8>, best: &mut Option<(u8, Vec<u8>)>) {
    if data.len() < MIN_PROXY_BINARY_BYTES || !is_native_executable_bytes(&data) {
        return;
    }
    let lower = name.to_ascii_lowercase();
    let name_hit = lower.contains("awg") || lower.contains("wireproxy");
    let score: u8 = if name_hit && lower.ends_with(".exe") {
        3
    } else if name_hit {
        2
    } else {
        1
    };
    let replace = match best {
        Some((b_score, b_data)) => {
            score > *b_score || (score == *b_score && data.len() > b_data.len())
        }
        None => true,
    };
    if replace {
        *best = Some((score, data));
    }
}

fn is_native_executable_bytes(bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        bytes[0] == b'M' && bytes[1] == b'Z'
    }
    #[cfg(not(target_os = "windows"))]
    {
        let magic = &bytes[0..4];
        magic == [0x7F, b'E', b'L', b'F']
            || magic == [0xCF, 0xFA, 0xED, 0xFE]
            || magic == [0xFE, 0xED, 0xFA, 0xCF]
            || magic == [0xCA, 0xFE, 0xBA, 0xBE]
            || magic == [0xCE, 0xFA, 0xED, 0xFE]
    }
}

fn finalize_installed_binary(target: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    if let Err(err) = validate_pe_binary(target, MIN_PROXY_BINARY_BYTES as u64) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn darwin_never_matches_windows_asset_rules() {
        let ok_os = &["windows", "win64", "win32"];
        let no_os = &["darwin", "macos", "osx", "linux", "android", "freebsd"];
        let ok_arch = &["amd64", "x86_64", "x64"];
        let no_arch = &["arm64", "aarch64", "386"];
        assert!(!asset_matches_rules("wireproxy_darwin_amd64.tar.gz", ok_os, no_os, ok_arch, no_arch));
        assert!(asset_matches_rules("awg-wireproxy_windows_amd64.tar.gz", ok_os, no_os, ok_arch, no_arch));
        assert!(asset_matches_rules("awg-wireproxy_1.0.9_windows_x86_64.zip", ok_os, no_os, ok_arch, no_arch));
        assert!(!asset_matches_rules("wireproxy_windows_arm64.tar.gz", ok_os, no_os, ok_arch, no_arch));
    }
}
