//! 1-click installer for the official `lyrebird` pluggable transport binary (`obfs4` / `Snowflake` / `WebTunnel`)
//! extracted from the official Tor Project Expert Bundle into `UserData/tor/`.
//! Uses existing workspace crates (`reqwest`, `flate2`, `tar`) with strict magic-byte validation.

use std::path::{Path, PathBuf};

#[cfg(not(target_os = "android"))]
use flate2::read::GzDecoder;
#[cfg(not(target_os = "android"))]
use reqwest::Client;
#[cfg(not(target_os = "android"))]
use std::fs;
#[cfg(not(target_os = "android"))]
use std::io::{Cursor, Read};
#[cfg(not(target_os = "android"))]
use std::time::Duration;
#[cfg(not(target_os = "android"))]
use tar::Archive;

#[cfg(not(target_os = "android"))]
const MAX_BUNDLE_BYTES: usize = 120 * 1024 * 1024;
#[cfg(not(target_os = "android"))]
const MAX_LYREBIRD_BYTES: u64 = 64 * 1024 * 1024;

pub fn lyrebird_file_name() -> &'static str {
    if cfg!(windows) {
        "lyrebird.exe"
    } else {
        "lyrebird"
    }
}

/// Returns the installed `lyrebird` path inside `UserData/tor/`, next to the executable, or in `PATH`.
pub fn find_lyrebird_binary(tor_dir: &Path) -> Option<PathBuf> {
    let fname = lyrebird_file_name();
    let local = tor_dir.join(fname);
    if local.is_file() {
        return Some(local);
    }
    #[cfg(target_os = "android")]
    if let Some(native_dir) = torrserver_platform::android_native_library_dir() {
        let bundled = native_dir.join("liblyrebird.so");
        if bundled.is_file() {
            return Some(bundled);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let beside = dir.join(fname);
            if beside.is_file() {
                return Some(beside);
            }
            #[cfg(target_os = "macos")]
            if let Some(contents) = dir.parent() {
                let res = contents.join("Resources").join(fname);
                if res.is_file() {
                    return Some(res);
                }
            }
        }
    }
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let cand = dir.join(fname);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

pub fn is_lyrebird_installed(tor_dir: &Path) -> bool {
    find_lyrebird_binary(tor_dir).is_some()
}

pub fn tor_file_name() -> &'static str {
    if cfg!(windows) {
        "tor.exe"
    } else {
        "tor"
    }
}

/// Downloads and extracts `lyrebird` from the official Tor Expert Bundle into `tor_dir`.
/// Optionally uses `proxy_url` (e.g. active AmneziaWG SOCKS5h proxy) when Tor Project is blocked directly.
pub async fn download_lyrebird_binary(
    tor_dir: &Path,
    proxy_url: Option<&str>,
) -> Result<(PathBuf, String), String> {
    download_tor_bundle_inner(tor_dir, proxy_url, false).await
}

/// Downloads and extracts the full Tor Expert Bundle (`tor`, `lyrebird`, `geoip`, `geoip6`) into `tor_dir`.
pub async fn download_tor_bundle_binaries(
    tor_dir: &Path,
    proxy_url: Option<&str>,
) -> Result<(PathBuf, String), String> {
    download_tor_bundle_inner(tor_dir, proxy_url, true).await
}

async fn download_tor_bundle_inner(
    tor_dir: &Path,
    proxy_url: Option<&str>,
    include_tor: bool,
) -> Result<(PathBuf, String), String> {
    #[cfg(target_os = "android")]
    {
        let _ = (tor_dir, proxy_url, include_tor);
        return Err(
            "Автоустановка Tor/lyrebird на Android не поддерживается (ограничение W^X на исполняемые файлы в UserData). Используйте прямые узлы Tor или AmneziaWG."
                .to_string(),
        );
    }

    #[cfg(not(target_os = "android"))]
    {
        let platform_slug = target_bundle_platform()?;
        let client = build_client(proxy_url)?;
        let versions = resolve_candidate_tor_bundle_versions(&client).await;

        let mut last_err = String::new();
        let mut downloaded: Option<(String, Vec<u8>)> = None;
        for version in &versions {
            let file_name = format!("tor-expert-bundle-{platform_slug}-{version}.tar.gz");
            let urls = [
                format!("https://dist.torproject.org/torbrowser/{version}/{file_name}"),
                format!(
                    "https://archive.torproject.org/tor-package-archive/torbrowser/{version}/{file_name}"
                ),
            ];
            for url in &urls {
                match download_bytes_limited(&client, url, MAX_BUNDLE_BYTES).await {
                    Ok(bytes) => {
                        downloaded = Some((version.clone(), bytes));
                        break;
                    }
                    Err(err) => last_err = format!("{url}: {err}"),
                }
            }
            if downloaded.is_some() {
                break;
            }
        }
        let Some((version, bytes)) = downloaded else {
            return Err(format!(
                "Не удалось скачать Tor Expert Bundle: {last_err}. Включите AmneziaWG и повторите или положите {} / {} вручную в {}.",
                tor_file_name(),
                lyrebird_file_name(),
                tor_dir.display()
            ));
        };

        let target_dir = tor_dir.to_path_buf();
        let extracted = tokio::task::spawn_blocking(move || {
            extract_tor_bundle_from_targz(&bytes, &target_dir, include_tor)
        })
        .await
        .map_err(|e| format!("Ошибка потока распаковки Tor Expert Bundle: {e}"))??;

        let label = if include_tor {
            format!("tor + lyrebird (Tor Expert Bundle {version})")
        } else {
            format!("lyrebird (Tor Expert Bundle {version})")
        };
        Ok((extracted, label))
    }
}

#[cfg(not(target_os = "android"))]
fn target_bundle_platform() -> Result<&'static str, String> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Ok("windows-x86_64")
    } else if cfg!(all(target_os = "windows", target_arch = "x86")) {
        Ok("windows-i686")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Ok("macos-aarch64")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Ok("macos-x86_64")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Ok("linux-x86_64")
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Ok("linux-aarch64")
    } else {
        Err("Неподдерживаемая архитектура ОС для автозагрузки Tor Expert Bundle.".to_string())
    }
}

#[cfg(not(target_os = "android"))]
fn build_client(proxy_url: Option<&str>) -> Result<Client, String> {
    let mut builder = Client::builder()
        .timeout(Duration::from_secs(120))
        .connect_timeout(Duration::from_secs(12))
        .user_agent("AsrX/1.5 (tor-bundle-installer)");
    if let Some(p) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        let proxy = reqwest::Proxy::all(p)
            .map_err(|e| format!("Некорректный адрес прокси для загрузки Tor: {e}"))?;
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|e| format!("Ошибка инициализации HTTP-клиента: {e}"))
}

#[cfg(not(target_os = "android"))]
async fn resolve_candidate_tor_bundle_versions(client: &Client) -> Vec<String> {
    let mut versions = Vec::new();
    let meta_url = "https://aus1.torproject.org/torbrowser/update_3/release/downloads.json";
    if let Ok(resp) = client.get(meta_url).send().await {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                if let Some(ver) = val.get("version").and_then(|v| v.as_str()) {
                    let clean = ver.trim();
                    if is_valid_version_token(clean) && !versions.contains(&clean.to_string()) {
                        versions.push(clean.to_string());
                    }
                }
            }
        }
    }
    if let Ok(resp) = client
        .get("https://dist.torproject.org/torbrowser/")
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(html) = resp.text().await {
                let mut found: Vec<String> = Vec::new();
                for chunk in html.split("href=\"").skip(1) {
                    if let Some((ver, _)) = chunk.split_once("/\"") {
                        let clean = ver.trim();
                        if is_valid_version_token(clean)
                            && clean.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                            && !found.contains(&clean.to_string())
                        {
                            found.push(clean.to_string());
                        }
                    }
                }
                found.sort_by(|a, b| compare_dotted_versions(b, a));
                for v in found.into_iter().take(3) {
                    if !versions.contains(&v) {
                        versions.push(v);
                    }
                }
            }
        }
    }
    let fallback = "16.0.4".to_string();
    if !versions.contains(&fallback) {
        versions.push(fallback);
    }
    versions
}

#[cfg(not(target_os = "android"))]
fn compare_dotted_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |s: &str| -> Vec<u32> {
        s.split('.').filter_map(|p| p.parse::<u32>().ok()).collect()
    };
    parse(a).cmp(&parse(b))
}

#[cfg(not(target_os = "android"))]
fn is_valid_version_token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 24
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && s.contains('.')
}

#[cfg(not(target_os = "android"))]
async fn download_bytes_limited(
    client: &Client,
    url: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("ошибка сети: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    if let Some(len) = resp.content_length() {
        if len as usize > max_bytes {
            return Err("архив превышает допустимый размер (120 МБ)".to_string());
        }
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("ошибка чтения потока: {e}"))?;
    if bytes.len() > max_bytes {
        return Err("загруженный архив превышает 120 МБ".to_string());
    }
    Ok(bytes.to_vec())
}

#[cfg(not(target_os = "android"))]
fn extract_tor_bundle_from_targz(
    archive_bytes: &[u8],
    tor_dir: &Path,
    include_tor: bool,
) -> Result<PathBuf, String> {
    fs::create_dir_all(tor_dir)
        .map_err(|e| format!("Не удалось создать папку {}: {e}", tor_dir.display()))?;

    let tor_name = tor_file_name();
    let lyre_name = lyrebird_file_name();
    let mut tor_path: Option<PathBuf> = None;
    let mut lyre_path: Option<PathBuf> = None;

    let decoder = GzDecoder::new(Cursor::new(archive_bytes));
    let mut archive = Archive::new(decoder);
    let entries = archive
        .entries()
        .map_err(|e| format!("Повреждённый архив Tor Expert Bundle: {e}"))?;

    for entry_res in entries {
        let mut entry = entry_res.map_err(|e| format!("Ошибка чтения записи архива: {e}"))?;
        let file_name = match entry.path() {
            Ok(p) => match p.file_name().and_then(|n| n.to_str()) {
                Some(name) => name.to_string(),
                None => continue,
            },
            Err(_) => continue,
        };
        let is_tor = include_tor && file_name.eq_ignore_ascii_case(tor_name);
        let is_lyre = file_name.eq_ignore_ascii_case(lyre_name);
        let is_geo = include_tor
            && (file_name.eq_ignore_ascii_case("geoip")
                || file_name.eq_ignore_ascii_case("geoip6"));
        if !is_tor && !is_lyre && !is_geo {
            continue;
        }
        if entry.size() == 0 || entry.size() > MAX_LYREBIRD_BYTES {
            if is_geo {
                continue;
            }
            return Err(format!(
                "Некорректный размер файла {file_name} в архиве ({} Б).",
                entry.size()
            ));
        }

        let mut bin = Vec::with_capacity(entry.size() as usize);
        entry
            .by_ref()
            .take(MAX_LYREBIRD_BYTES + 1)
            .read_to_end(&mut bin)
            .map_err(|e| format!("Ошибка распаковки {file_name}: {e}"))?;
        if bin.len() as u64 > MAX_LYREBIRD_BYTES {
            if is_geo {
                continue;
            }
            return Err(format!("Распакованный файл {file_name} превышает лимит 64 МБ."));
        }
        if is_geo {
            let data_dir = tor_dir.join("data");
            let _ = fs::create_dir_all(&data_dir);
            let _ = fs::write(data_dir.join(file_name.to_ascii_lowercase()), &bin);
            continue;
        }
        validate_executable_magic(&bin, &file_name)?;
        let out_name = if is_tor { tor_name } else { lyre_name };
        let final_path = write_atomic_exec(tor_dir, out_name, &bin)?;
        if is_tor {
            tor_path = Some(final_path);
        } else {
            lyre_path = Some(final_path);
        }
    }

    if include_tor {
        if let Some(tp) = tor_path {
            return Ok(tp);
        }
        return Err(format!(
            "В архиве Tor Expert Bundle не найден модуль {tor_name}."
        ));
    }
    lyre_path.ok_or_else(|| format!("В архиве Tor Expert Bundle не найден модуль {lyre_name}."))
}

#[cfg(not(target_os = "android"))]
fn write_atomic_exec(tor_dir: &Path, target_name: &str, bin: &[u8]) -> Result<PathBuf, String> {
    let tmp_path = tor_dir.join(format!("{target_name}.tmp"));
    let final_path = tor_dir.join(target_name);
    fs::write(&tmp_path, bin)
        .map_err(|e| format!("Ошибка записи {}: {e}", tmp_path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&tmp_path)
            .map_err(|e| format!("Ошибка чтения прав: {e}"))?
            .permissions();
        perms.set_mode(0o755);
        let _ = fs::set_permissions(&tmp_path, perms);
    }
    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    fs::rename(&tmp_path, &final_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Ошибка сохранения {}: {e}", final_path.display())
    })?;
    Ok(final_path)
}

#[cfg(not(target_os = "android"))]
fn validate_executable_magic(bytes: &[u8], label: &str) -> Result<(), String> {
    if bytes.len() < 4 {
        return Err(format!("Скачанный {label} слишком мал или повреждён."));
    }
    #[cfg(windows)]
    {
        if &bytes[0..2] != b"MZ" {
            return Err(format!(
                "Файл {label} не является корректным PE-бинарником Windows."
            ));
        }
    }
    #[cfg(target_os = "linux")]
    {
        if &bytes[0..4] != b"\x7fELF" {
            return Err(format!(
                "Файл {label} не является корректным ELF-бинарником Linux."
            ));
        }
    }
    #[cfg(target_os = "macos")]
    {
        let magic = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let valid = matches!(
            magic,
            0xFEED_FACE | 0xFEED_FACF | 0xCEFA_EDFE | 0xCFFA_EDFE | 0xCAFE_BABE
        );
        if !valid {
            return Err(format!(
                "Файл {label} не является корректным Mach-O бинарником macOS."
            ));
        }
    }
    Ok(())
}
