//! Local version inspection (`--version`) and GitHub Releases check for hot-updatable CLI sidecars
//! (`yt-dlp`, `gallery-dl`) stored in `UserData/Bin/`.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;
#[cfg(not(target_os = "android"))]
use serde_json::Value;

#[cfg(not(target_os = "android"))]
use crate::backend::sidecars::find_binary_on_disk;
use crate::backend::BackendState;

#[derive(Debug, Clone, Serialize)]
pub struct ToolUpdateInfo {
    pub tool_id: String,
    pub found: bool,
    pub path: String,
    pub source: String,
    pub local_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub note: String,
}

fn read_tool_version_sync(path: &Path) -> Option<String> {
    let mut cmd = Command::new(path);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().ok()?;
    let stdout = child.stdout.take();
    let reader = std::thread::spawn(move || -> String {
        use std::io::Read;
        let mut buf = Vec::new();
        if let Some(mut out) = stdout {
            let _ = out.read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).trim().to_string()
    });
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        match child.try_wait() {
            Ok(Some(st)) if st.success() => break,
            Ok(Some(_)) => return None,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(35)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let raw = reader.join().ok()?;
    let first = raw.lines().next()?.trim();
    if first.is_empty() { None } else { Some(first.chars().take(48).collect()) }
}

fn norm_ver(s: &str) -> String {
    s.trim()
        .trim_start_matches(['v', 'V'])
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_string()
}

#[cfg(not(target_os = "android"))]
pub async fn resolve_gallerydl_download(
    http: &reqwest::Client,
) -> Result<(String, &'static str, usize), String> {
    let (primary, alt, fname, min_bytes): (&str, &str, &'static str, usize) =
        if cfg!(target_os = "windows") {
            ("gallery-dl.exe", "gallery-dl_windows.exe", "gallery-dl.exe", 2_000_000)
        } else if cfg!(target_os = "macos") {
            ("gallery-dl", "gallery-dl", "gallery-dl", 200_000)
        } else {
            ("gallery-dl.bin", "gallery-dl_linux", "gallery-dl", 1_000_000)
        };

    for api_url in [
        "https://codeberg.org/api/v1/repos/mikf/gallery-dl/releases/latest",
        "https://api.github.com/repos/gdl-org/builds/releases/latest",
    ] {
        if let Ok(resp) = http
            .get(api_url)
            .header("Accept", "application/json")
            .timeout(Duration::from_secs(12))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(json) = resp.json::<Value>().await {
                    if let Some(assets) = json.get("assets").and_then(Value::as_array) {
                        for wanted in [primary, alt, "gallery-dl"] {
                            if cfg!(target_os = "windows") && wanted == "gallery-dl" {
                                continue;
                            }
                            if let Some(url) = assets.iter().find_map(|a| {
                                let name = a.get("name").and_then(Value::as_str)?;
                                if name.eq_ignore_ascii_case(wanted) {
                                    a.get("browser_download_url")
                                        .and_then(Value::as_str)
                                        .map(ToString::to_string)
                                } else {
                                    None
                                }
                            }) {
                                let min = if wanted == "gallery-dl" { 200_000 } else { min_bytes };
                                return Ok((url, fname, min));
                            }
                        }
                    }
                }
            }
        }
    }
    Err("Не удалось найти релиз gallery-dl на Codeberg и GitHub (gdl-org/builds)".to_string())
}

pub async fn check_tool_update(backend: &BackendState, tool_id: &str) -> Result<ToolUpdateInfo, String> {
    let (names, api_candidates): (&[&str], Vec<&str>) = match tool_id {
        "ytdlp" => (
            if cfg!(target_os = "windows") { &["yt-dlp.exe"] } else { &["yt-dlp"] },
            vec!["https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest"],
        ),
        "gallerydl" => (
            if cfg!(target_os = "windows") { &["gallery-dl.exe"] } else { &["gallery-dl"] },
            vec![
                "https://codeberg.org/api/v1/repos/mikf/gallery-dl/releases/latest",
                "https://api.github.com/repos/gdl-org/builds/releases/latest",
            ],
        ),
        _ => return Err(format!("Неизвестный инструмент для проверки обновлений: {tool_id}")),
    };

    #[cfg(target_os = "android")]
    {
        let _ = (backend, names, api_candidates);
        return Ok(ToolUpdateInfo {
            tool_id: tool_id.to_string(),
            found: false,
            path: String::new(),
            source: "Android".to_string(),
            local_version: String::new(),
            latest_version: String::new(),
            update_available: false,
            note: "На Android CLI-инструменты yt-dlp/gallery-dl требуют отдельный Python-рантайм".to_string(),
        });
    }

    #[cfg(not(target_os = "android"))]
    {
        let found_bin = find_binary_on_disk(&backend.userdata_dir, names);
        let (found, path_str, source, local_ver) = match found_bin {
            Some((p, src)) => {
                let path_clone = p.clone();
                let ver = tokio::task::spawn_blocking(move || read_tool_version_sync(&path_clone))
                    .await
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                (true, p.to_string_lossy().to_string(), src.to_string(), ver)
            }
            None => (false, String::new(), String::new(), String::new()),
        };

        let mut latest_ver = String::new();
        for api_url in api_candidates {
            if let Ok(resp) = backend
                .http
                .get(api_url)
                .header("Accept", "application/json")
                .timeout(Duration::from_secs(8))
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Some(tag) = resp
                        .json::<Value>()
                        .await
                        .ok()
                        .and_then(|v| v.get("tag_name").and_then(Value::as_str).map(ToString::to_string))
                    {
                        if !tag.is_empty() {
                            latest_ver = tag;
                            break;
                        }
                    }
                }
            }
        }

        let lv = norm_ver(&local_ver);
        let rv = norm_ver(&latest_ver);
        let update_available = found && !rv.is_empty() && !lv.is_empty() && lv != rv;
        let note = if !found {
            "Инструмент не найден — нажмите «Установить»".to_string()
        } else if rv.is_empty() {
            "Локальная версия определена; сервер обновлений временно недоступен".to_string()
        } else if update_available {
            format!("Доступно обновление: {local_ver} → {latest_ver} (в UserData/Bin)")
        } else {
            format!("Актуальная версия ({})", if local_ver.is_empty() { &latest_ver } else { &local_ver })
        };

        Ok(ToolUpdateInfo {
            tool_id: tool_id.to_string(),
            found,
            path: path_str,
            source,
            local_version: local_ver,
            latest_version: latest_ver,
            update_available,
            note,
        })
    }
}
