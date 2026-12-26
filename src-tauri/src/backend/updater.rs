//! GitHub Releases checker, full self-updater (download + SHA-256 + Windows ZIP/EXE hot-swap), and About bundle.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use torrserver_core::{
    is_newer_version, normalize_update_repo, parse_sha256_checksums, DEFAULT_UPDATE_REPO,
    OPEN_SOURCE_CREDITS,
};

use crate::backend::activity::emit_activity;
use crate::backend::sidecars::export_profile_zip;
use crate::backend::updater_net::{
    default_os_asset_name, fetch_releases_atom_fallback, github_get_with_proxy_fallback,
};
use crate::backend::BackendState;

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
            "tauri-windows-x64-lite.zip",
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
        // On Windows/Android strictly ignore releases without a matching Tauri asset.
        .filter(|r| {
            if !cfg!(target_os = "windows") && !cfg!(target_os = "android") {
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

fn emit_upd(app: &AppHandle, stage: &str, pct: u8, dl_mb: f64, total_mb: f64, msg: &str) {
    let _ = app.emit(
        "asrx://update-progress",
        &UpdateProgressEvent {
            stage: stage.to_string(),
            progress_pct: pct.min(100),
            downloaded_mb: (dl_mb * 10.0).round() / 10.0,
            total_mb: (total_mb * 10.0).round() / 10.0,
            message: msg.to_string(),
        },
    );
}

pub async fn download_and_install_update(
    app: &AppHandle,
    backend: &BackendState,
    asset_url: &str,
    asset_name: &str,
    checksums_url: Option<&str>,
) -> Result<String, String> {
    if asset_url.trim().is_empty() || asset_name.trim().is_empty() {
        return Err("В релизе не найден установочный файл для вашей системы".to_string());
    }

    let staging_dir = backend.userdata_dir.join("Updates");
    fs::create_dir_all(&staging_dir)
        .map_err(|e| format!("Не удалось создать папку Updates: {e}"))?;

    let mut expected_sha: Option<String> = None;
    if let Some(csum) = checksums_url.map(str::trim).filter(|s| !s.is_empty()) {
        emit_upd(app, "verifying", 3, 0.0, 0.0, "Проверка контрольной суммы checksums.txt...");
        if let Ok(resp) = github_get_with_proxy_fallback(
            &backend.http,
            Some(&backend.userdata_dir),
            csum,
            None,
            Duration::from_secs(15),
        )
        .await
        {
            if resp.status().is_success() {
                if let Ok(text) = resp.text().await {
                    let map = parse_sha256_checksums(&text);
                    expected_sha = map.get(&asset_name.to_ascii_lowercase()).cloned();
                }
            }
        }
    }

    emit_upd(
        app,
        "downloading",
        6,
        0.0,
        0.0,
        &format!("Скачивание {asset_name}..."),
    );

    let mut resp = github_get_with_proxy_fallback(
        &backend.http,
        Some(&backend.userdata_dir),
        asset_url,
        None,
        Duration::from_secs(300),
    )
    .await
    .map_err(|e| format!("Ошибка сети при скачивании обновления: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub вернул HTTP {} при скачивании обновления",
            resp.status().as_u16()
        ));
    }

    let total_bytes = resp.content_length().unwrap_or(0);
    let total_mb = total_bytes as f64 / (1024.0 * 1024.0);
    let safe_name: String = asset_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    let part_path = staging_dir.join(format!("{safe_name}.part"));
    let final_path = staging_dir.join(&safe_name);
    let _ = fs::remove_file(&part_path);

    let mut file =
        File::create(&part_path).map_err(|e| format!("Не удалось создать файл обновления: {e}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    let mut last_tick = Instant::now();

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Обрыв скачивания обновления: {e}"))?
    {
        file.write_all(&chunk)
            .map_err(|e| format!("Ошибка записи на диск: {e}"))?;
        hasher.update(&chunk);
        downloaded = downloaded.saturating_add(chunk.len() as u64);

        if last_tick.elapsed() >= Duration::from_millis(120) {
            last_tick = Instant::now();
            let dl_mb = downloaded as f64 / (1024.0 * 1024.0);
            let pct = if total_bytes > 0 {
                ((downloaded as f64 / total_bytes as f64) * 76.0).round() as u8 + 6
            } else {
                45
            };
            let msg = if total_bytes > 0 {
                format!("Скачивание: {dl_mb:.1} / {total_mb:.1} МБ")
            } else {
                format!("Скачивание: {dl_mb:.1} МБ")
            };
            emit_upd(app, "downloading", pct.min(82), dl_mb, total_mb, &msg);
        }
    }
    let _ = file.sync_all();
    drop(file);

    if downloaded < 250_000 {
        let _ = fs::remove_file(&part_path);
        return Err("Скачанный файл обновления слишком мал или повреждён".to_string());
    }

    if let Some(exp) = expected_sha {
        let actual = format!("{:x}", hasher.finalize());
        if actual != exp {
            let _ = fs::remove_file(&part_path);
            return Err("SHA-256 контрольная сумма не совпала! Обновление отменено.".to_string());
        }
    }

    let _ = fs::remove_file(&final_path);
    fs::rename(&part_path, &final_path)
        .map_err(|e| format!("Не удалось сохранить пакет обновления: {e}"))?;

    emit_upd(app, "backup", 86, total_mb, total_mb, "Создание резервной копии профиля...");
    let _ = export_profile_zip(&backend.userdata_dir);
    let _ = backend.db.checkpoint_truncate();

    emit_upd(app, "applying", 92, total_mb, total_mb, "Остановка встроенных служб и замена файлов...");
    let saved_engines = crate::backend::engine_restore::save_exit_snapshot_once(
        &backend.userdata_dir,
        &backend.process_mgr,
        backend.lan_bridge.is_running(),
        backend.libreget_bridge.status(&backend.userdata_dir).running,
    );
    backend.process_mgr.stop_all(&backend.userdata_dir);

    emit_activity(
        app,
        &backend.userdata_dir,
        "Обновление",
        "ok",
        "Установка обновления AsrX",
        &format!(
            "Пакет {safe_name} подготовлен ({:.1} МБ) · снимок движков: {} [{}]",
            downloaded as f64 / (1024.0 * 1024.0),
            saved_engines.len(),
            saved_engines.join(", ")
        ),
        "GitHub Releases",
        100,
        None,
    );

    #[cfg(target_os = "windows")]
    {
        let res = apply_windows_package(&final_path)?;
        emit_upd(app, "done", 100, total_mb, total_mb, "Обновление установлено. Перезапуск...");
        let app_clone = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(350)).await;
            app_clone.exit(0);
        });
        return Ok(res);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let dir = staging_dir.to_string_lossy().to_string();
        emit_upd(
            app,
            "done",
            100,
            total_mb,
            total_mb,
            "Файл скачан в UserData/Updates — откройте его для завершения установки.",
        );
        Ok(format!("Пакет скачан: {}", final_path.display().to_string().if_empty(&dir)))
    }
}

#[cfg(target_os = "windows")]
fn validate_pe_header(path: &Path) -> Result<(), String> {
    use std::io::Read;
    let meta = fs::metadata(path).map_err(|e| format!("Файл не найден: {e}"))?;
    if meta.len() < 500_000 {
        return Err("Повреждённый исполняемый файл обновления (размер < 500 КБ)".to_string());
    }
    let mut f = File::open(path).map_err(|e| format!("Ошибка чтения .exe: {e}"))?;
    let mut sig = [0u8; 2];
    f.read_exact(&mut sig).map_err(|e| format!("Ошибка чтения заголовка .exe: {e}"))?;
    if &sig != b"MZ" {
        return Err("Некорректный формат Windows EXE (нет сигнатуры MZ)".to_string());
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn apply_windows_package(pkg_path: &Path) -> Result<String, String> {
    let is_zip = pkg_path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("zip"))
        .unwrap_or(false);

    if !is_zip {
        return swap_windows_exe(pkg_path);
    }

    let staging = pkg_path
        .parent()
        .ok_or_else(|| "Неверный путь к архиву обновления".to_string())?;
    let unpack_dir = staging.join("_unpacked_win");
    let _ = fs::remove_dir_all(&unpack_dir);
    fs::create_dir_all(&unpack_dir)
        .map_err(|e| format!("Ошибка создания папки распаковки: {e}"))?;

    {
        let file = File::open(pkg_path).map_err(|e| format!("Не удалось открыть ZIP: {e}"))?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| format!("Повреждённый ZIP-архив обновления: {e}"))?;
        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| format!("Ошибка чтения архива: {e}"))?;
            let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                continue;
            };
            let target = unpack_dir.join(&rel);
            if entry.is_dir() {
                let _ = fs::create_dir_all(&target);
            } else {
                if let Some(parent) = target.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let mut out = File::create(&target)
                    .map_err(|e| format!("Ошибка распаковки {}: {e}", rel.display()))?;
                std::io::copy(&mut entry, &mut out)
                    .map_err(|e| format!("Ошибка записи {}: {e}", rel.display()))?;
            }
        }
    }

    let direct_exe = unpack_dir.join("AsrX.exe");
    let (bundle_root, new_exe) = if direct_exe.is_file() {
        (unpack_dir.clone(), direct_exe)
    } else {
        let nested = fs::read_dir(&unpack_dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.is_dir() && p.join("AsrX.exe").is_file())
            .ok_or_else(|| "В архиве обновления не найден AsrX.exe".to_string())?;
        let exe_p = nested.join("AsrX.exe");
        (nested, exe_p)
    };

    let current_exe =
        std::env::current_exe().map_err(|e| format!("Не найден путь текущего exe: {e}"))?;
    let install_dir = current_exe
        .parent()
        .ok_or_else(|| "Не найдена папка программы".to_string())?;

    copy_sidecars_skip_userdata(&bundle_root, &bundle_root, install_dir)?;
    let msg = swap_windows_exe(&new_exe)?;
    let _ = fs::remove_dir_all(&unpack_dir);
    let _ = fs::remove_file(pkg_path);
    Ok(msg)
}

#[cfg(target_os = "windows")]
fn copy_sidecars_skip_userdata(
    root: &Path,
    cur: &Path,
    install_dir: &Path,
) -> Result<(), String> {
    let Ok(rd) = fs::read_dir(cur) else {
        return Ok(());
    };
    for entry in rd.flatten() {
        let src = entry.path();
        let Ok(rel) = src.strip_prefix(root) else {
            continue;
        };
        let first = rel
            .components()
            .next()
            .and_then(|c| c.as_os_str().to_str())
            .unwrap_or("");
        if first.eq_ignore_ascii_case("userdata") {
            continue;
        }
        if src.is_dir() {
            copy_sidecars_skip_userdata(root, &src, install_dir)?;
            continue;
        }
        if rel.components().count() == 1 && first.eq_ignore_ascii_case("AsrX.exe") {
            continue;
        }
        let dest = install_dir.join(rel);
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::copy(&src, &dest).is_err() && dest.is_file() {
            let fname = dest.file_name().and_then(|s| s.to_str()).unwrap_or("bin");
            let bak = dest.with_file_name(format!("{fname}.asrx_old"));
            let _ = fs::remove_file(&bak);
            if fs::rename(&dest, &bak).is_ok() {
                if fs::copy(&src, &dest).is_err() {
                    let _ = fs::rename(&bak, &dest);
                }
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn swap_windows_exe(new_exe: &Path) -> Result<String, String> {
    validate_pe_header(new_exe)?;
    let current_exe =
        std::env::current_exe().map_err(|e| format!("Не найден путь текущего exe: {e}"))?;
    let old_exe = current_exe.with_extension("old.exe");
    let _ = fs::remove_file(&old_exe);

    fs::rename(&current_exe, &old_exe).map_err(|e| {
        format!(
            "Нет прав на замену AsrX.exe ({}): {e}",
            current_exe.display()
        )
    })?;

    if let Err(err) = fs::copy(new_exe, &current_exe) {
        let _ = fs::rename(&old_exe, &current_exe);
        return Err(format!("Ошибка записи нового AsrX.exe: {err}"));
    }
    let _ = fs::remove_file(new_exe);

    let pid = std::process::id().to_string();
    std::process::Command::new(&current_exe)
        .args(["--after-update", "--wait-pid", &pid])
        .spawn()
        .map_err(|e| format!("Обновление записано, но перезапуск не удался: {e}"))?;
    Ok("Обновление применено. Программа перезапускается...".to_string())
}

#[cfg(not(target_os = "windows"))]
trait StrFallback {
    fn if_empty(self, fallback: &str) -> String;
}
#[cfg(not(target_os = "windows"))]
impl StrFallback for String {
    fn if_empty(self, fallback: &str) -> String {
        if self.trim().is_empty() {
            fallback.to_string()
        } else {
            self
        }
    }
}

pub fn cleanup_after_update() {
    #[cfg(target_os = "windows")]
    {
        let args: Vec<String> = std::env::args().collect();
        if args.iter().any(|a| a == "--after-update") {
            std::thread::sleep(Duration::from_millis(650));
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                for cand in [exe.with_extension("old.exe"), dir.join("AsrX.old.exe")] {
                    if cand.is_file() {
                        let _ = fs::remove_file(cand);
                    }
                }
                if let Ok(rd) = fs::read_dir(dir) {
                    for e in rd.flatten() {
                        let p = e.path();
                        let name = p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        if name.ends_with(".asrx_old") {
                            let _ = fs::remove_file(p);
                        }
                    }
                }
            }
        }
    }
}

pub fn updates_folder_path(userdata_dir: &Path) -> PathBuf {
    let dir = userdata_dir.join("Updates");
    let _ = fs::create_dir_all(&dir);
    dir
}
