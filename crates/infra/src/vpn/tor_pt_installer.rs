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

/// Downloads and extracts `lyrebird` from the official Tor Expert Bundle into `tor_dir`.
/// Optionally uses `proxy_url` (e.g. active AmneziaWG SOCKS5h proxy) when Tor Project is blocked directly.
pub async fn download_lyrebird_binary(
    tor_dir: &Path,
    proxy_url: Option<&str>,
) -> Result<(PathBuf, String), String> {
    #[cfg(target_os = "android")]
    {
        let _ = (tor_dir, proxy_url);
        return Err(
            "Автоустановка lyrebird на Android не поддерживается (ограничение W^X на исполняемые файлы в UserData). Используйте прямые узлы Tor или AmneziaWG."
                .to_string(),
        );
    }

    #[cfg(not(target_os = "android"))]
    {
        let platform_slug = target_bundle_platform()?;
        let client = build_client(proxy_url)?;
        let version = resolve_latest_tor_bundle_version(&client).await?;
        let file_name = format!("tor-expert-bundle-{platform_slug}-{version}.tar.gz");
        let urls = [
            format!("https://dist.torproject.org/torbrowser/{version}/{file_name}"),
            format!(
                "https://archive.torproject.org/tor-package-archive/torbrowser/{version}/{file_name}"
            ),
        ];

        let mut last_err = String::new();
        let mut archive_bytes: Option<Vec<u8>> = None;
        for url in &urls {
            match download_bytes_limited(&client, url, MAX_BUNDLE_BYTES).await {
                Ok(bytes) => {
                    archive_bytes = Some(bytes);
                    break;
                }
                Err(err) => last_err = format!("{url}: {err}"),
            }
        }
        let Some(bytes) = archive_bytes else {
            return Err(format!(
                "Не удалось скачать Tor Expert Bundle ({version}): {last_err}. Включите AmneziaWG и повторите или положите {} вручную в {}.",
                lyrebird_file_name(),
                tor_dir.display()
            ));
        };

        let target_dir = tor_dir.to_path_buf();
        let target_name = lyrebird_file_name();
        let extracted = tokio::task::spawn_blocking(move || {
            extract_lyrebird_from_targz(&bytes, &target_dir, target_name)
        })
        .await
        .map_err(|e| format!("Ошибка потока распаковки lyrebird: {e}"))??;

        Ok((extracted, format!("lyrebird (Tor Expert Bundle {version})")))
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
        Err("Неподдерживаемая архитектура ОС для автозагрузки lyrebird.".to_string())
    }
}

#[cfg(not(target_os = "android"))]
fn build_client(proxy_url: Option<&str>) -> Result<Client, String> {
    let mut builder = Client::builder()
        .timeout(Duration::from_secs(90))
        .connect_timeout(Duration::from_secs(12))
        .user_agent("AsrX/1.5 (lyrebird-installer)");
    if let Some(p) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        let proxy = reqwest::Proxy::all(p)
            .map_err(|e| format!("Некорректный адрес прокси для загрузки lyrebird: {e}"))?;
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|e| format!("Ошибка инициализации HTTP-клиента: {e}"))
}

#[cfg(not(target_os = "android"))]
async fn resolve_latest_tor_bundle_version(client: &Client) -> Result<String, String> {
    let meta_url = "https://aus1.torproject.org/torbrowser/update_3/release/downloads.json";
    if let Ok(resp) = client.get(meta_url).send().await {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                if let Some(ver) = val.get("version").and_then(|v| v.as_str()) {
                    let clean = ver.trim();
                    if is_valid_version_token(clean) {
                        return Ok(clean.to_string());
                    }
                }
            }
        }
    }
    Err(
        "Не удалось получить актуальную версию Tor Expert Bundle (aus1.torproject.org недоступен). Включите AmneziaWG и повторите."
            .to_string(),
    )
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
fn extract_lyrebird_from_targz(
    archive_bytes: &[u8],
    tor_dir: &Path,
    target_name: &str,
) -> Result<PathBuf, String> {
    fs::create_dir_all(tor_dir)
        .map_err(|e| format!("Не удалось создать папку {}: {e}", tor_dir.display()))?;

    let decoder = GzDecoder::new(Cursor::new(archive_bytes));
    let mut archive = Archive::new(decoder);
    let entries = archive
        .entries()
        .map_err(|e| format!("Повреждённый архив Tor Expert Bundle: {e}"))?;

    for entry_res in entries {
        let mut entry = entry_res.map_err(|e| format!("Ошибка чтения записи архива: {e}"))?;
        let Ok(path) = entry.path() else {
            continue;
        };
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !file_name.eq_ignore_ascii_case(target_name) {
            continue;
        }
        if entry.size() == 0 || entry.size() > MAX_LYREBIRD_BYTES {
            return Err(format!(
                "Некорректный размер файла {target_name} в архиве ({} Б).",
                entry.size()
            ));
        }

        let mut bin = Vec::with_capacity(entry.size() as usize);
        entry
            .by_ref()
            .take(MAX_LYREBIRD_BYTES + 1)
            .read_to_end(&mut bin)
            .map_err(|e| format!("Ошибка распаковки {target_name}: {e}"))?;
        if bin.len() as u64 > MAX_LYREBIRD_BYTES {
            return Err("Распакованный файл lyrebird превышает лимит 64 МБ.".to_string());
        }
        validate_executable_magic(&bin)?;

        let tmp_path = tor_dir.join(format!("{target_name}.tmp"));
        let final_path = tor_dir.join(target_name);
        fs::write(&tmp_path, &bin)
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
        return Ok(final_path);
    }

    Err(format!(
        "В архиве Tor Expert Bundle не найден модуль {target_name}."
    ))
}

#[cfg(not(target_os = "android"))]
fn validate_executable_magic(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < 4 {
        return Err("Скачанный lyrebird слишком мал или повреждён.".to_string());
    }
    #[cfg(windows)]
    {
        if &bytes[0..2] != b"MZ" {
            return Err("Файл lyrebird.exe не является корректным PE-бинарником Windows.".to_string());
        }
    }
    #[cfg(target_os = "linux")]
    {
        if &bytes[0..4] != b"\x7fELF" {
            return Err("Файл lyrebird не является корректным ELF-бинарником Linux.".to_string());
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
            return Err("Файл lyrebird не является корректным Mach-O бинарником macOS.".to_string());
        }
    }
    Ok(())
}
