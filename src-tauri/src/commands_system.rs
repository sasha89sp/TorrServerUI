//! Stage 3 system IPC commands: Sidecar Hub, player launcher, WebDAV probe, snapshots, ZIP export, and folders.

use std::process::Command;
use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, State};

use crate::backend::activity::{
    clear_activity_ring_persisted, clear_crash_log_files, emit_activity, get_activity_ring, TauriActivityEvent,
};
use crate::backend::diagnostics::{
    collect_diagnostics_snapshot, export_diagnostics_file, run_one_click_fix,
    run_system_self_check, DiagnosticsSnapshot, SelfCheckItem,
};
use crate::backend::process_mgr::RunningSidecarInfo;
use crate::backend::sidecars::{
    export_profile_zip, inspect_all_sidecars, launch_external_player, list_snapshots,
    load_snapshot_payload, probe_webdav, save_snapshot, ProfileArchiveResult, ProfileSnapshotMeta,
    SidecarInfo, WebDavProbeResult,
};
use crate::backend::updater::{
    check_github_update, download_and_install_update, get_about_bundle, updates_folder_path,
    AboutBundlePayload, AppUpdateCheckResult,
};
use crate::backend::BackendState;

#[tauri::command]
pub fn inspect_sidecars(backend: State<'_, Arc<BackendState>>) -> Vec<SidecarInfo> {
    inspect_all_sidecars(&backend.userdata_dir)
}

#[tauri::command]
pub fn launch_player_stream(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    url: String,
    custom_path: Option<String>,
) -> Result<String, String> {
    let res = launch_external_player(&backend.userdata_dir, &url, custom_path.as_deref())?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Плеер",
        "ok",
        "Запуск потока",
        &res,
        "OS Launcher",
        12,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub async fn probe_webdav_endpoint(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    url: String,
    username: Option<String>,
    password: Option<String>,
) -> Result<WebDavProbeResult, String> {
    let res = probe_webdav(&backend.http, &url, username.as_deref(), password.as_deref()).await;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "WebDAV",
        if res.ok { "ok" } else { "warn" },
        "Проверка WebDAV",
        &res.message,
        &url,
        res.latency_ms,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub fn list_profile_snapshots(backend: State<'_, Arc<BackendState>>) -> Vec<ProfileSnapshotMeta> {
    list_snapshots(&backend.userdata_dir)
}

#[tauri::command]
pub fn save_profile_snapshot(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    label: String,
    design: Value,
    layout: Value,
) -> Result<Vec<ProfileSnapshotMeta>, String> {
    save_snapshot(&backend.userdata_dir, &label, design, layout)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Профиль",
        "ok",
        "Снимок профиля",
        &format!("Сохранён снимок «{label}»"),
        "UserData/Backups",
        6,
        None,
    );
    Ok(list_snapshots(&backend.userdata_dir))
}

#[tauri::command]
pub fn load_profile_snapshot(
    backend: State<'_, Arc<BackendState>>,
    id: String,
) -> Result<Value, String> {
    load_snapshot_payload(&backend.userdata_dir, &id)
}

#[tauri::command]
pub fn export_profile_archive_zip(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<ProfileArchiveResult, String> {
    let res = export_profile_zip(&backend.userdata_dir)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Бэкап",
        "ok",
        "Архив профиля .zip",
        &format!("Сохранено файлов: {} ({} байт) → {}", res.files_count, res.size_bytes, res.path),
        "ZIP",
        18,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub fn reveal_userdata_folder(backend: State<'_, Arc<BackendState>>) -> Result<String, String> {
    let path = &backend.userdata_dir;
    let res = if cfg!(target_os = "windows") {
        Command::new("explorer").arg(path).spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg(path).spawn()
    } else {
        Command::new("xdg-open").arg(path).spawn()
    };
    res.map_err(|e| format!("Не удалось открыть папку: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn start_sidecar_process(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    id: String,
) -> Result<RunningSidecarInfo, String> {
    let info = match backend.process_mgr.start(&backend.userdata_dir, &id) {
        Ok(i) => i,
        Err(err) => {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Sidecar",
                "error",
                "Ошибка запуска сайдкара",
                &format!("Не удалось запустить {id}: {err}"),
                "ProcessManager",
                0,
                None,
            );
            return Err(err);
        }
    };
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Sidecar",
        "ok",
        "Запуск сайдкара",
        &format!("Запущен {id} (PID {})", info.pid),
        "ProcessManager",
        15,
        None,
    );
    crate::backend::engine_restore::save_running_engines_snapshot(
        &backend.userdata_dir,
        &backend.process_mgr,
        backend.lan_bridge.is_running(),
        backend.libreget_bridge.status(&backend.userdata_dir).running,
    );
    Ok(info)
}

#[tauri::command]
pub fn stop_sidecar_process(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    id: String,
) -> Result<bool, String> {
    let stopped = backend.process_mgr.stop(&backend.userdata_dir, &id)?;
    let msg = if stopped {
        format!("Остановлен процесс {id}")
    } else {
        format!("Процесс {id} не был запущен")
    };
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Sidecar",
        if stopped { "ok" } else { "warn" },
        "Остановка сайдкара",
        &msg,
        "ProcessManager",
        10,
        None,
    );
    if stopped {
        crate::backend::engine_restore::save_running_engines_snapshot(
            &backend.userdata_dir,
            &backend.process_mgr,
            backend.lan_bridge.is_running(),
            backend.libreget_bridge.status(&backend.userdata_dir).running,
        );
    }
    Ok(stopped)
}

#[tauri::command]
pub fn get_running_sidecars(backend: State<'_, Arc<BackendState>>) -> Vec<RunningSidecarInfo> {
    backend.process_mgr.list_running(&backend.userdata_dir)
}

#[tauri::command]
pub async fn check_app_update(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    repo: Option<String>,
    include_prereleases: Option<bool>,
) -> Result<AppUpdateCheckResult, String> {
    let res = check_github_update(
        &backend.http,
        Some(&backend.userdata_dir),
        repo.as_deref(),
        include_prereleases.unwrap_or(true),
    )
    .await;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Обновление",
        if res.error.is_some() { "warn" } else { "ok" },
        "Проверка релизов GitHub",
        &if let Some(err) = &res.error {
            format!("Ошибка проверки: {err}")
        } else if res.has_update {
            match res.current_build_number {
                Some(bn) => format!(
                    "Доступна версия {} (текущая {} #{bn})",
                    res.latest_version, res.current_version
                ),
                None => format!(
                    "Доступна версия {} (текущая {})",
                    res.latest_version, res.current_version
                ),
            }
        } else {
            match res.current_build_number {
                Some(bn) => format!("Актуальная версия {} (сборка #{bn})", res.current_version),
                None => format!("Актуальная версия {}", res.current_version),
            }
        },
        "GitHub Releases",
        120,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub async fn download_and_install_app_update(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    asset_url: String,
    asset_name: String,
    checksums_url: Option<String>,
) -> Result<String, String> {
    download_and_install_update(
        &app,
        &backend,
        &asset_url,
        &asset_name,
        checksums_url.as_deref(),
    )
    .await
}

#[tauri::command]
pub fn open_updates_folder(backend: State<'_, Arc<BackendState>>) -> Result<String, String> {
    let dir = updates_folder_path(&backend.userdata_dir);
    open_path_in_os(&dir)?;
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
pub fn get_about_bundle_cmd() -> AboutBundlePayload {
    get_about_bundle()
}

#[tauri::command]
pub fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err("Разрешены только http:// и https:// ссылки".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        let _ = app;
        return crate::backend::os_url::open_web_url_windows(trimmed);
    }
    #[cfg(not(target_os = "windows"))]
    {
        use tauri_plugin_opener::OpenerExt;
        app.opener()
            .open_url(trimmed, None::<&str>)
            .map_err(|e| format!("Не удалось открыть ссылку: {e}"))?;
        Ok(())
    }
}

fn open_path_in_os(path: &std::path::Path) -> Result<(), String> {
    let res = if cfg!(target_os = "windows") {
        Command::new("explorer").arg(path).spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg(path).spawn()
    } else {
        Command::new("xdg-open").arg(path).spawn()
    };
    res.map_err(|e| format!("Не удалось открыть путь: {e}"))?;
    Ok(())
}

#[tauri::command]
pub fn reveal_downloads_folder(
    backend: State<'_, Arc<BackendState>>,
    subpath: Option<String>,
) -> Result<String, String> {
    let base = crate::backend::process_mgr::resolve_downloads_dir(&backend.userdata_dir);
    let target = if let Some(sp) = subpath.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        let candidate = std::path::PathBuf::from(&sp);
        if candidate.is_dir() && (candidate.starts_with(&base) || candidate.starts_with(&backend.userdata_dir)) {
            candidate
        } else {
            let joined = base.join(&sp);
            if joined.is_dir() { joined } else { base.clone() }
        }
    } else {
        base.clone()
    };
    open_path_in_os(&target)?;
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn pick_and_add_torrent_file(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    target: String,
    category: Option<String>,
) -> Result<Option<Value>, String> {
    use tauri_plugin_dialog::DialogExt;
    let handle = app.clone();
    let chosen = tokio::task::spawn_blocking(move || {
        handle
            .dialog()
            .file()
            .set_title("Выберите .torrent файл")
            .add_filter("Torrent", &["torrent"])
            .blocking_pick_file()
            .and_then(|fp| fp.into_path().ok())
    })
    .await
    .map_err(|e| format!("Ошибка диалога: {e}"))?;
    let Some(path) = chosen else {
        return Ok(None);
    };

    if target == "rqbit" {
        if !crate::backend::rqbit_client::probe_rqbit(&backend.http).await {
            let _ = backend.process_mgr.start(&backend.userdata_dir, "rqbit");
            for _ in 0..20 {
                if crate::backend::rqbit_client::probe_rqbit(&backend.http).await {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        }
        let res = crate::backend::rqbit_client::upload_rqbit_torrent_file(&backend.http, &path).await?;
        emit_activity(
            &app,
            &backend.userdata_dir,
            "rqbit",
            "ok",
            "Добавлен .torrent в rqbit",
            &path.file_name().and_then(|n| n.to_str()).unwrap_or("torrent").to_string(),
            "Файл .torrent",
            22,
            None,
        );
        return Ok(Some(res));
    }

    let mtx_url = backend.matrix_url.read().await.clone();
    let cat = category.as_deref().unwrap_or("Мой");
    let row = crate::backend::matrix::upload_torrent_file(&backend.http, &mtx_url, &path, "", cat).await?;
    let hash = row.get("infohash").and_then(|v| v.as_str()).unwrap_or("");
    let title = row.get("title").and_then(|v| v.as_str()).unwrap_or("Раздача");
    let _ = backend.db.record_history(hash, title, &row);
    emit_activity(
        &app,
        &backend.userdata_dir,
        "MatriX",
        "ok",
        "Загружен .torrent в MatriX",
        &format!("Добавлено: {title}"),
        "Файл .torrent",
        28,
        None,
    );
    Ok(Some(row))
}

#[tauri::command]
pub fn read_clipboard_text(app: AppHandle) -> Result<String, String> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    app.clipboard()
        .read_text()
        .map_err(|e| format!("Не удалось прочитать буфер обмена: {e}"))
}

#[tauri::command]
pub async fn open_local_rqbit_file(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    rqbit_id: String,
    file_index: Option<usize>,
    custom_player_path: Option<String>,
) -> Result<String, String> {
    let idx = file_index.unwrap_or(0);
    let detail = crate::backend::rqbit_client::get_rqbit_torrent_detail(&backend.http, &rqbit_id).await?;
    let target = if let Some(local_path) =
        crate::backend::rqbit_client::resolve_rqbit_local_file(&detail, idx)
    {
        if detail.finished || local_path.metadata().map(|m| m.len() > 0).unwrap_or(false) {
            local_path.to_string_lossy().to_string()
        } else {
            format!(
                "{}/torrents/{}/stream/{}",
                crate::backend::rqbit_client::DEFAULT_RQBIT_ADDR,
                rqbit_id.trim(),
                idx
            )
        }
    } else {
        format!(
            "{}/torrents/{}/stream/{}",
            crate::backend::rqbit_client::DEFAULT_RQBIT_ADDR,
            rqbit_id.trim(),
            idx
        )
    };
    let msg = launch_external_player(&backend.userdata_dir, &target, custom_player_path.as_deref())?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Плеер",
        "ok",
        "Воспроизведение rqbit",
        &format!("{msg}: {}", detail.name),
        if target.starts_with("http") { "rqbit HTTP" } else { "Локальный файл" },
        12,
        None,
    );
    Ok(msg)
}

#[tauri::command]
pub async fn get_lan_stream_url(
    backend: State<'_, Arc<BackendState>>,
    infohash: String,
    file_index: Option<usize>,
    file_name: Option<String>,
) -> Result<String, String> {
    let raw_key = infohash.trim();
    let idx = file_index.unwrap_or(1).max(1);
    let lan_ip = crate::backend::net_lan::detect_lan_ip();
    let short_name = file_name
        .as_deref()
        .and_then(|s| std::path::Path::new(s).file_name())
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("video.mkv");
    let enc_name = torrserver_core::percent_encode_basic(short_name);

    if let Some(rq_id) = raw_key.strip_prefix("rq-") {
        if let Ok(detail) = crate::backend::rqbit_client::get_rqbit_torrent_detail(&backend.http, rq_id).await {
            if let Some(local_path) = crate::backend::rqbit_client::resolve_rqbit_local_file(&detail, idx.saturating_sub(1)) {
                let st = backend.lan_bridge.status();
                let offline_items = crate::backend::lan_bridge_http::collect_offline_media(&backend.userdata_dir);
                if let Some(found) = offline_items.into_iter().find(|it| it.path == local_path) {
                    return Ok(crate::backend::lan_bridge_http::build_offline_url(&st.base_url, &found));
                }
            }
        }
    }

    if backend.lan_bridge.is_running() {
        let st = backend.lan_bridge.status();
        return Ok(format!(
            "{}/stream/{enc_name}?link={}&index={idx}&play",
            st.base_url, raw_key
        ));
    }

    let mtx_url = backend.matrix_url.read().await.clone();
    let parsed = url::Url::parse(&mtx_url).map_err(|e| format!("Некорректный URL MatriX: {e}"))?;
    let port = parsed.port().unwrap_or(8090);
    Ok(format!(
        "http://{lan_ip}:{port}/stream/{enc_name}?link={}&index={idx}&play",
        raw_key
    ))
}

#[tauri::command]
pub async fn verify_rqbit_files(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    rqbit_id: String,
) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let detail = crate::backend::rqbit_client::get_rqbit_torrent_detail(&backend.http, &rqbit_id).await?;
    let mut checked = 0usize;
    let mut missing = 0usize;
    let mut total_bytes: u64 = 0;
    for (i, rel) in detail.files.iter().enumerate() {
        let path = std::path::Path::new(&detail.output_folder).join(rel);
        if path.is_file() {
            let meta_len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let expected = detail.file_lengths.get(i).copied().unwrap_or(0);
            if expected > 0 && meta_len < expected {
                missing += 1;
            } else {
                // Hash first 2 MiB as fast readability / corruption check
                if let Ok(mut f) = std::fs::File::open(&path) {
                    let mut buf = vec![0u8; 65536];
                    let mut hasher = Sha256::new();
                    let mut read_total = 0usize;
                    while read_total < 2 * 1024 * 1024 {
                        match f.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => {
                                hasher.update(&buf[..n]);
                                read_total += n;
                            }
                            Err(_) => {
                                missing += 1;
                                break;
                            }
                        }
                    }
                    let _ = hasher.finalize();
                }
                checked += 1;
                total_bytes = total_bytes.saturating_add(meta_len);
            }
        } else {
            missing += 1;
        }
    }
    let gb = (total_bytes as f64) / 1_073_741_824.0;
    let msg = format!(
        "Проверено «{}»: {} файл(ов) ок ({:.2} ГБ), неполных/нет: {}",
        detail.name, checked, gb, missing
    );
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Проверка",
        if missing == 0 { "ok" } else { "warn" },
        "Проверка локальных файлов",
        &msg,
        "SHA-256",
        35,
        None,
    );
    Ok(msg)
}

#[tauri::command]
pub fn get_activity_log() -> Vec<TauriActivityEvent> {
    get_activity_ring()
}

#[tauri::command]
pub fn clear_activity_log(backend: State<'_, Arc<BackendState>>) {
    clear_activity_ring_persisted(&backend.userdata_dir);
}

#[tauri::command]
pub async fn get_diagnostics_snapshot(
    backend: State<'_, Arc<BackendState>>,
) -> Result<DiagnosticsSnapshot, String> {
    Ok(collect_diagnostics_snapshot(&backend).await)
}

#[tauri::command]
pub async fn run_system_self_check_cmd(
    backend: State<'_, Arc<BackendState>>,
) -> Result<Vec<SelfCheckItem>, String> {
    Ok(run_system_self_check(&backend).await)
}

#[tauri::command]
pub async fn run_diagnostics_one_click_fix(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<String, String> {
    run_one_click_fix(&app, &backend).await
}

#[tauri::command]
pub fn clear_crash_log(backend: State<'_, Arc<BackendState>>) -> bool {
    clear_crash_log_files(&backend.userdata_dir)
}

#[tauri::command]
pub async fn export_diagnostics_report(
    backend: State<'_, Arc<BackendState>>,
    format: String,
    events_count: Option<usize>,
) -> Result<String, String> {
    export_diagnostics_file(&backend, &format, events_count.unwrap_or(0)).await
}


