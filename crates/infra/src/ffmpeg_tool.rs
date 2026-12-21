//! Optional minimal `ffmpeg` sidecar locator, version probe, preview-frame extractor,
//! TV audio-transcoding helper, and GitHub static-build installer with SHA-256 verification.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(not(target_os = "android"))]
use crate::sidecar_verify::{
    download_bytes_verified, extract_github_asset_digest, fetch_checksum_for_asset,
    write_binary_atomic,
};
#[cfg(not(target_os = "android"))]
use flate2::read::GzDecoder;
#[cfg(not(target_os = "android"))]
use reqwest::Client;
#[cfg(not(target_os = "android"))]
use serde_json::Value;
#[cfg(not(target_os = "android"))]
use std::fs;
#[cfg(not(target_os = "android"))]
use std::io::{Cursor, Read};
#[cfg(not(target_os = "android"))]
use std::time::Duration;
#[cfg(not(target_os = "android"))]
use tar::Archive;
#[cfg(not(target_os = "android"))]
use zip::ZipArchive;

pub fn ffmpeg_binary_filename() -> &'static str {
    if cfg!(target_os = "windows") {
        "ffmpeg.exe"
    } else if cfg!(target_os = "android") {
        "libffmpeg.so"
    } else {
        "ffmpeg"
    }
}

/// Discovers `ffmpeg`: `UserData/modules/ffmpeg/` → Android `nativeLibraryDir` → beside exe → macOS `Resources/` → `PATH`.
pub fn find_ffmpeg_binary(ffmpeg_dir: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let names: &[&str] = &["ffmpeg.exe"];
    #[cfg(target_os = "android")]
    let names: &[&str] = &["libffmpeg.so", "ffmpeg"];
    #[cfg(all(not(target_os = "windows"), not(target_os = "android")))]
    let names: &[&str] = &["ffmpeg"];

    for name in names {
        let user_copy = ffmpeg_dir.join(name);
        if user_copy.is_file() {
            return Some(user_copy);
        }
    }
    if let Some(native_dir) = torrserver_platform::android_native_library_dir() {
        for name in names {
            let p = native_dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in names {
                let p = dir.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
            if let Some(contents) = dir.parent() {
                let res = contents.join("Resources");
                for name in names {
                    let p = res.join(name);
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }
    }
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            for name in names {
                let p = dir.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Probes `ffmpeg -version` and returns a compact version token (e.g. `"n7.1"`).
pub fn probe_ffmpeg_version(exe: &Path) -> Option<String> {
    let mut cmd = Command::new(exe);
    cmd.arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let first = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .to_string();
    let ver = first.split_whitespace().nth(2).unwrap_or("ok");
    Some(ver.to_string())
}

/// Builds ffmpeg CLI arguments to remux video while transcoding unsupported TV audio (DTS/EAC3) to AAC.
pub fn audio_transcode_args_for_tv(input_path: &Path, output_path: &Path) -> Vec<String> {
    vec![
        "-y".to_string(),
        "-i".to_string(),
        input_path.display().to_string(),
        "-c:v".to_string(),
        "copy".to_string(),
        "-c:a".to_string(),
        "aac".to_string(),
        "-b:a".to_string(),
        "192k".to_string(),
        "-ac".to_string(),
        "2".to_string(),
        "-movflags".to_string(),
        "+faststart".to_string(),
        output_path.display().to_string(),
    ]
}

/// Extracts a single JPEG preview frame at `timestamp_secs` using the optional `ffmpeg` sidecar.
pub fn extract_video_preview_frame(
    ffmpeg_exe: &Path,
    input: &str,
    timestamp_secs: u64,
    out_jpg: &Path,
) -> Result<(), String> {
    let mut cmd = Command::new(ffmpeg_exe);
    cmd.args([
        "-y",
        "-ss",
        &timestamp_secs.to_string(),
        "-i",
        input,
        "-frames:v",
        "1",
        "-q:v",
        "4",
        &out_jpg.display().to_string(),
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить ffmpeg: {e}"))?;
    torrserver_platform::register_sidecar_child("ffmpeg", &child, true);
    let status = child
        .wait_with_output()
        .map_err(|e| format!("Ошибка ожидания ffmpeg: {e}"))?
        .status;
    torrserver_platform::unregister_sidecar_pid("ffmpeg");
    if status.success() && out_jpg.is_file() {
        Ok(())
    } else {
        Err(format!("ffmpeg завершился с кодом {status}"))
    }
}

/// Downloads a compact static `ffmpeg` release from GitHub (`BtbN/FFmpeg-Builds` on Windows/Linux,
/// `eugeneware/ffmpeg-static` on macOS) into `UserData/modules/ffmpeg/` with SHA-256 verification.
pub async fn download_ffmpeg_binary<F>(
    ffmpeg_dir: &Path,
    proxy_url: Option<&str>,
    mut on_progress: F,
) -> Result<(PathBuf, String), String>
where
    F: FnMut(u64, Option<u64>, u64),
{
    #[cfg(target_os = "android")]
    {
        let _ = (ffmpeg_dir, proxy_url, &mut on_progress);
        Err("На Android используется встроенный libmpv; загрузка настольного ffmpeg не требуется.".to_string())
    }
    #[cfg(not(target_os = "android"))]
    {
        let mut b = Client::builder()
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(300))
            .user_agent("AsrX/1.5");
        if let Some(p) = proxy_url.filter(|s| !s.trim().is_empty()) {
            if let Ok(pr) = reqwest::Proxy::all(p) {
                b = b.proxy(pr);
            }
        }
        let client = b.build().map_err(|e| format!("HTTP client error: {e}"))?;

        let candidates = resolve_ffmpeg_candidates(&client).await?;
        let mut last_err = String::new();
        let mut downloaded: Option<(Vec<u8>, String)> = None;
        for (asset_url, asset_name, expected_sha, checksum_url) in candidates {
            let sha_final = match expected_sha {
                Some(s) => Some(s),
                None => match checksum_url {
                    Some(cu) => fetch_checksum_for_asset(&client, &cu, &asset_name).await,
                    None => None,
                },
            };
            match download_bytes_verified(
                &client,
                &asset_url,
                "ffmpeg",
                sha_final.as_deref(),
                1_000_000,
                &mut on_progress,
            )
            .await
            {
                Ok((payload, _hash)) => {
                    downloaded = Some((payload, asset_name));
                    break;
                }
                Err(e) => last_err = e,
            }
        }
        let Some((payload, name_owned)) = downloaded else {
            return Err(format!("Не удалось скачать ffmpeg: {last_err}"));
        };

        let dir_owned = ffmpeg_dir.to_path_buf();
        let installed = tokio::task::spawn_blocking(move || {
            extract_and_install_ffmpeg(&dir_owned, &name_owned, &payload)
        })
        .await
        .map_err(|e| format!("Ошибка распаковки ffmpeg: {e}"))??;
        let ver = probe_ffmpeg_version(&installed).unwrap_or_else(|| "установлен".to_string());
        Ok((installed, ver))
    }
}

#[cfg(not(target_os = "android"))]
type FfmpegCandidate = (String, String, Option<String>, Option<String>);

#[cfg(not(target_os = "android"))]
async fn resolve_ffmpeg_candidates(client: &Client) -> Result<Vec<FfmpegCandidate>, String> {
    if cfg!(target_os = "macos") || cfg!(target_os = "linux") {
        let wanted_name = if cfg!(target_os = "macos") {
            if cfg!(target_arch = "aarch64") {
                "ffmpeg-darwin-arm64"
            } else {
                "ffmpeg-darwin-x64"
            }
        } else if cfg!(target_arch = "aarch64") {
            "ffmpeg-linux-arm64"
        } else {
            "ffmpeg-linux-x64"
        };
        let resp = client
            .get("https://api.github.com/repos/eugeneware/ffmpeg-static/releases/latest")
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .map_err(|e| format!("Ошибка запроса релиза ffmpeg: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("GitHub API ffmpeg-static вернул HTTP {}", resp.status().as_u16()));
        }
        let val: Value = resp
            .json()
            .await
            .map_err(|e| format!("Ошибка JSON релиза ffmpeg: {e}"))?;
        if let Some(assets) = val.get("assets").and_then(Value::as_array) {
            let mut sum_url = None;
            for a in assets {
                let n = a.get("name").and_then(Value::as_str).unwrap_or("");
                if n.to_ascii_lowercase().contains("sha256") {
                    sum_url = a.get("browser_download_url").and_then(Value::as_str).map(String::from);
                }
            }
            for a in assets {
                let n = a.get("name").and_then(Value::as_str).unwrap_or("");
                if n == wanted_name {
                    if let Some(url) = a.get("browser_download_url").and_then(Value::as_str) {
                        return Ok(vec![(url.to_string(), n.to_string(), extract_github_asset_digest(a), sum_url)]);
                    }
                }
            }
        }
        return Err(format!("Не найден бинарник {wanted_name} в релизе ffmpeg-static"));
    }

    let mut candidates: Vec<FfmpegCandidate> = Vec::new();
    if let Ok(resp) = client
        .get("https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<Value>().await {
                if let Some(assets) = val.get("assets").and_then(Value::as_array) {
                    let sum_url = assets
                        .iter()
                        .find(|a| {
                            a.get("name")
                                .and_then(Value::as_str)
                                .map(|n| n.eq_ignore_ascii_case("checksums.sha256"))
                                .unwrap_or(false)
                        })
                        .and_then(|a| a.get("browser_download_url").and_then(Value::as_str))
                        .map(String::from);
                    for a in assets {
                        let name = a.get("name").and_then(Value::as_str).unwrap_or("");
                        let lower = name.to_ascii_lowercase();
                        if lower.contains("win64-gpl") && lower.ends_with(".zip") && !lower.contains("shared") {
                            if let Some(url) = a.get("browser_download_url").and_then(Value::as_str) {
                                candidates.push((
                                    url.to_string(),
                                    name.to_string(),
                                    extract_github_asset_digest(a),
                                    sum_url.clone(),
                                ));
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
    candidates.push((
        "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip".to_string(),
        "ffmpeg-master-latest-win64-gpl.zip".to_string(),
        None,
        None,
    ));
    candidates.push((
        "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip".to_string(),
        "ffmpeg-release-essentials.zip".to_string(),
        None,
        Some("https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip.sha256".to_string()),
    ));
    Ok(candidates)
}

#[cfg(not(target_os = "android"))]
fn extract_and_install_ffmpeg(
    ffmpeg_dir: &Path,
    asset_name: &str,
    payload: &[u8],
) -> Result<PathBuf, String> {
    fs::create_dir_all(ffmpeg_dir)
        .map_err(|e| format!("Не удалось создать папку ffmpeg: {e}"))?;
    let target = ffmpeg_dir.join(ffmpeg_binary_filename());
    let lower = asset_name.to_ascii_lowercase();
    let bin_bytes: Vec<u8> = if lower.ends_with(".zip") {
        let mut zip = ZipArchive::new(Cursor::new(payload))
            .map_err(|e| format!("Ошибка открытия ZIP ffmpeg: {e}"))?;
        let mut found = None;
        for i in 0..zip.len() {
            let mut file = zip.by_index(i).map_err(|e| format!("Ошибка чтения ZIP: {e}"))?;
            let nm = file.name().to_ascii_lowercase();
            if nm.ends_with("/ffmpeg.exe") || nm == "ffmpeg.exe" {
                let mut out = Vec::new();
                file.read_to_end(&mut out)
                    .map_err(|e| format!("Ошибка извлечения ffmpeg.exe: {e}"))?;
                found = Some(out);
                break;
            }
        }
        found.ok_or_else(|| "В архиве не найден ffmpeg.exe".to_string())?
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        let gz = GzDecoder::new(Cursor::new(payload));
        let mut archive = Archive::new(gz);
        let mut found = None;
        for entry in archive.entries().map_err(|e| format!("Ошибка tar ffmpeg: {e}"))?.flatten() {
            let p = entry.path().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            if p.ends_with("/ffmpeg") || p == "ffmpeg" {
                let mut e = entry;
                let mut out = Vec::new();
                e.read_to_end(&mut out).map_err(|e| format!("Ошибка чтения ffmpeg: {e}"))?;
                found = Some(out);
                break;
            }
        }
        found.ok_or_else(|| "В архиве не найден ffmpeg".to_string())?
    } else {
        payload.to_vec()
    };
    write_binary_atomic(&target, &bin_bytes, 1_000_000)?;
    Ok(target)
}
