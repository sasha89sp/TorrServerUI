//! GitHub Releases checker, full self-updater (download + SHA-256 + Windows ZIP/EXE hot-swap), and About bundle.

use std::path::Path;
use std::time::Duration;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use torrserver_core::{
    is_newer_version, normalize_update_repo, DEFAULT_UPDATE_REPO,
    OPEN_SOURCE_CREDITS,
};

use crate::backend::updater_net::{
    default_os_asset_name, fetch_releases_atom_fallback, github_get_with_proxy_fallback,
};

const CHANGELOG_EMBEDDED: &str = include_str!("../../../CHANGELOG.md");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUpdateCheckResult {
    pub current_version: String,
    pub current_build_number: Option<u64>,
    pub latest_version: String,
    pub latest_build_number: Option<u64>,
    pub has_update: bool,
    pub prerelease: bool,
    pub release_url: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size_bytes: u64,
    pub checksums_url: Option<String>,
    pub install_supported: bool,
    pub notes_preview: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateProgressEvent {
    pub stage: String, // "checking" | "downloading" | "verifying" | "backup" | "applying" | "done" | "error"
    pub progress_pct: u8,
    pub downloaded_mb: f64,
    pub total_mb: f64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenSourceCreditItem {
    pub name: String,
    pub author: String,
    pub role: String,
    pub license: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AboutBundlePayload {
    pub version: String,
    pub build_number: Option<u64>,
    pub changelog: String,
    pub credits: Vec<OpenSourceCreditItem>,
}

pub fn current_build_number() -> Option<u64> {
    option_env!("ASRX_BUILD_NUMBER")
        .and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|n| *n > 0)
}

fn select_os_asset(assets: &[Value]) -> (String, String, u64) {
    let keywords: &[&str] = if cfg!(target_os = "windows") {
        &[
            "tauri-windows-x64-portable.zip",
            "tauri-windows-x64.exe",
            "asrx-tauri-windows",
        ]
    } else if cfg!(target_os = "macos") {
        &["tauri-macos", "macos", "darwin", ".dmg"]
    } else if cfg!(target_os = "android") {
        &["tauri-android", ".apk"]
    } else {
        &["tauri-linux", ".appimage", "linux"]
    };

    for kw in keywords {
        for asset in assets {
            let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let lower = name.to_ascii_lowercase();
            if lower.contains(kw) {
                let url = asset
                    .get("browser_download_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let size = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                if !url.is_empty() {
                    return (name.to_string(), url, size);
                }
            }
        }
    }
    (String::new(), String::new(), 0)
}

fn extract_tauri_build_number(tag: &str) -> Option<u64> {
    let lower = tag.to_ascii_lowercase();
    for marker in ["-tauri.", "-tauri-", "tauri-rc-", "tauri-build."] {
        if let Some(idx) = lower.rfind(marker) {
            let rest = &lower[idx + marker.len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u64>() {
                return Some(n);
            }
        }
    }
    None
}

fn is_install_supported(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if cfg!(target_os = "windows") {
        lower.ends_with(".zip") || lower.ends_with(".exe")
    } else if cfg!(target_os = "macos") {
        lower.ends_with(".dmg")
    } else if cfg!(target_os = "android") {
        lower.ends_with(".apk")
    } else {
        false
    }
}

pub fn get_about_bundle() -> AboutBundlePayload {
    let mut credits: Vec<OpenSourceCreditItem> = OPEN_SOURCE_CREDITS
        .iter()
        .map(|c| OpenSourceCreditItem {
            name: c.name.to_string(),
            author: c.author.to_string(),
            role: c.role_ru.to_string(),
            license: c.license.to_string(),
            url: c.url.to_string(),
        })
        .collect();
    credits.push(OpenSourceCreditItem {
        name: "Hum (YouTube Music Player)".to_string(),
        author: "Melih Gürlek (melihgurlek)".to_string(),
        role: "Архитектура лёгкого музыкального плеера Hum: InnerTube (Поиск/Обзор/Радио), prefetching, оффлайн-очередь и синхронизированные тексты".to_string(),
        license: "GPL-3.0-or-later".to_string(),
        url: "https://github.com/melihgurlek/hum".to_string(),
    });
    credits.push(OpenSourceCreditItem {
        name: "LRCLIB".to_string(),
        author: "tranxuanthang & LRCLIB Contributors".to_string(),
        role: "Открытый каталог синхронизированных по таймкодам (LRC) и обычных текстов песен".to_string(),
        license: "MIT".to_string(),
        url: "https://lrclib.net".to_string(),
    });
    credits.push(OpenSourceCreditItem {
        name: "LibreGet".to_string(),
        author: "OpenSelena".to_string(),
        role: "Архитектура универсального загрузчика (yt-dlp/gallery-dl, мост браузера, cookies, архив дедупликации)".to_string(),
        license: "GPL-3.0-or-later".to_string(),
        url: "https://github.com/OpenSelena/libreget".to_string(),
    });
    credits.push(OpenSourceCreditItem {
        name: "gallery-dl".to_string(),
        author: "mikf".to_string(),
        role: "Скачивание фото- и арт-галерей с 100+ площадок (Pixiv, ArtStation, DeviantArt, Reddit и др.)".to_string(),
        license: "GPL-2.0".to_string(),
        url: "https://codeberg.org/mikf/gallery-dl".to_string(),
    });
    credits.push(OpenSourceCreditItem {
        name: "amnezia-box (sing-box + AWG)".to_string(),
        author: "AmneziaVPN & SagerNet".to_string(),
        role: "Универсальный мультипротокольный VPN-движок (AmneziaWG, WireGuard, VLESS/Reality, VMess, Trojan, Shadowsocks, Hysteria2, маршрутизация и DNS)".to_string(),
        license: "GPL-3.0-or-later".to_string(),
        url: "https://github.com/amnezia-vpn/amnezia-box".to_string(),
    });
    AboutBundlePayload {
        version: env!("CARGO_PKG_VERSION").to_string(),
        build_number: current_build_number(),
        changelog: CHANGELOG_EMBEDDED.to_string(),
        credits,
    }
}

pub async fn check_github_update(
    http: &Client,
    userdata_dir: Option<&Path>,
    repo: Option<&str>,
    include_prereleases: bool,
) -> AppUpdateCheckResult {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let cur_bn = current_build_number();
    let slug = repo
        .and_then(|r| normalize_update_repo(r).ok())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_UPDATE_REPO.to_string());
    let api_url = format!("https://api.github.com/repos/{slug}/releases?per_page=50");
    let fallback_page = format!("https://github.com/{slug}/releases");

    let fail = |msg: String| AppUpdateCheckResult {
        current_version: current.clone(),
        current_build_number: cur_bn,
        latest_version: current.clone(),
        latest_build_number: cur_bn,
        has_update: false,
        prerelease: false,
        release_url: fallback_page.clone(),
        asset_name: String::new(),
        asset_url: String::new(),
        asset_size_bytes: 0,
        checksums_url: None,
        install_supported: false,
        notes_preview: String::new(),
        error: Some(msg),
    };

    let api_result: Result<Vec<Value>, String> = match github_get_with_proxy_fallback(
        http,
        userdata_dir,
        &api_url,
        Some("application/vnd.github+json"),
        Duration::from_secs(12),
    )
    .await
    {
        Ok(resp) => {
            let status = resp.status().as_u16();
            if !resp.status().is_success() {
                let msg = match status {
                    403 => "GitHub API HTTP 403 (превышен лимит запросов или блокировка). Включите VPN/Tor и повторите.".to_string(),
                    404 => format!("Репозиторий {slug} не найден или приватный (HTTP 404)."),
                    _ => format!("GitHub API HTTP {status}"),
                };
                Err(msg)
            } else {
                resp.json::<Vec<Value>>()
                    .await
                    .map_err(|_| "GitHub API вернул некорректный ответ (не JSON). Проверьте сеть или VPN.".to_string())
            }
        }
        Err(err) => Err(format!("Ошибка подключения к api.github.com: {err}")),
    };

    let list: Vec<Value> = match api_result {
        Ok(items) => items,
        Err(api_err) => match fetch_releases_atom_fallback(http, userdata_dir, &slug).await {
            Ok(atoms) if !atoms.is_empty() => {
                if let Some(best) = atoms.iter().max_by_key(|a| extract_tauri_build_number(&a.tag).unwrap_or(0)) {
                    let latest_bn = extract_tauri_build_number(&best.tag);
                    let has_update = match (latest_bn, cur_bn) {
                        (Some(r), Some(l)) => r > l,
                        (Some(_), None) => true,
                        _ => is_newer_version(&current, &best.tag),
                    };
                    let asset_name = default_os_asset_name().unwrap_or("").to_string();
                    let asset_url = if !asset_name.is_empty() {
                        format!("https://github.com/{slug}/releases/download/{}/{asset_name}", best.tag)
                    } else {
                        String::new()
                    };
                    let checksums_url = Some(format!(
                        "https://github.com/{slug}/releases/download/{}/checksums.txt",
                        best.tag
                    ));
                    return AppUpdateCheckResult {
                        current_version: current,
                        current_build_number: cur_bn,
                        latest_version: best.tag.clone(),
                        latest_build_number: latest_bn,
                        has_update,
                        prerelease: best.tag.to_ascii_lowercase().contains("-tauri."),
                        release_url: if best.release_url.is_empty() { fallback_page } else { best.release_url.clone() },
                        install_supported: !asset_url.is_empty() && is_install_supported(&asset_name),
                        asset_name,
                        asset_url,
                        asset_size_bytes: 0,
                        checksums_url,
                        notes_preview: format!(
                            "Получено через резервный канал releases.atom ({}).\nПричина переключения: {api_err}",
                            best.title
                        ),
                        error: None,
                    };
                }
                return fail(api_err);
            }
            _ => return fail(api_err),
        },
    };
    let valid: Vec<&Value> = list
        .iter()
        .filter(|r| !r.get("draft").and_then(|v| v.as_bool()).unwrap_or(false))
        .filter(|r| {
            !r.get("tag_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .is_empty()
        })
        // On Windows/Android/macOS strictly ignore releases without a matching Tauri asset.
        .filter(|r| {
            if !cfg!(target_os = "windows") && !cfg!(target_os = "android") && !cfg!(target_os = "macos") {
                return true;
            }
            let assets = r
                .get("assets")
                .and_then(|v| v.as_array())
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            !select_os_asset(assets).1.is_empty()
        })
        .collect();

    let pick_best = |allow_pre: bool| -> Option<&Value> {
        let mut best: Option<&Value> = None;
        for cand in &valid {
            let is_pre = cand.get("prerelease").and_then(|v| v.as_bool()).unwrap_or(false);
            if !allow_pre && is_pre {
                continue;
            }
            let tag = cand.get("tag_name").and_then(|v| v.as_str()).unwrap_or("");
            let pub_at = cand.get("published_at").and_then(|v| v.as_str()).unwrap_or("");
            match best {
                None => best = Some(*cand),
                Some(cur) => {
                    let cur_tag = cur.get("tag_name").and_then(|v| v.as_str()).unwrap_or("");
                    let cur_pub = cur.get("published_at").and_then(|v| v.as_str()).unwrap_or("");
                    let cand_bn = extract_tauri_build_number(tag);
                    let cur_bn = extract_tauri_build_number(cur_tag);
                    if let (Some(a), Some(b)) = (cand_bn, cur_bn) {
                        if a > b {
                            best = Some(*cand);
                        }
                    } else if is_newer_version(cur_tag, tag) || (!is_newer_version(tag, cur_tag) && pub_at > cur_pub) {
                        best = Some(*cand);
                    }
                }
            }
        }
        best
    };

    let chosen = pick_best(include_prereleases).or_else(|| pick_best(true));
    let Some(rel) = chosen else {
        return AppUpdateCheckResult {
            current_version: current.clone(),
            current_build_number: cur_bn,
            latest_version: current,
            latest_build_number: cur_bn,
            has_update: false,
            prerelease: false,
            release_url: fallback_page,
            asset_name: String::new(),
            asset_url: String::new(),
            asset_size_bytes: 0,
            checksums_url: None,
            install_supported: false,
            notes_preview: "Опубликованных релизов Tauri v2 для вашей ОС пока нет.".to_string(),
            error: None,
        };
    };

    let tag = rel
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or(&current)
        .trim()
        .to_string();
    let prerelease = rel.get("prerelease").and_then(|v| v.as_bool()).unwrap_or(false);
    let latest_bn = extract_tauri_build_number(&tag);
    let has_update = if let Some(remote_bn) = latest_bn {
        if let Some(local_bn) = cur_bn {
            remote_bn > local_bn
        } else {
            true
        }
    } else {
        is_newer_version(&current, &tag)
    };
    let release_url = rel
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or(&fallback_page)
        .to_string();
    let body = rel
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .chars()
        .take(1600)
        .collect::<String>();
    let assets = rel
        .get("assets")
        .and_then(|v| v.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let (asset_name, asset_url, asset_size_bytes) = select_os_asset(assets);
    let checksums_url = assets
        .iter()
        .find(|a| {
            a.get("name")
                .and_then(|v| v.as_str())
                .map(|n| n.eq_ignore_ascii_case("checksums.txt"))
                .unwrap_or(false)
        })
        .and_then(|a| a.get("browser_download_url").and_then(|v| v.as_str()))
        .map(ToString::to_string);
    let install_supported = !asset_url.is_empty() && is_install_supported(&asset_name);

    AppUpdateCheckResult {
        current_version: current,
        current_build_number: cur_bn,
        latest_version: tag,
        latest_build_number: latest_bn,
        has_update,
        prerelease,
        release_url,
        asset_name,
        asset_url,
        asset_size_bytes,
        checksums_url,
        install_supported,
        notes_preview: body,
        error: None,
    }
}

pub use crate::backend::updater_apply::{
    cancel_current_update, cleanup_after_update, download_and_install_update, is_update_cancelled,
    updates_folder_path,
};
