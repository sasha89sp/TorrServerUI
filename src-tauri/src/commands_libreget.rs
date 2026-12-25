//! Tauri v2 IPC commands for LibreGet (URL probe, queue control, cookies, TV cast, and browser bridge).

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::lan_bridge_http::{build_offline_url, collect_offline_media};
use crate::backend::libreget_bridge::export_browser_extension;
use crate::backend::libreget_probe::{install_libreget_tool, probe_media_url};
use crate::backend::libreget_runner::spawn_libreget_download;
use crate::backend::libreget_types::{
    inspect_libreget_tools, load_libreget_config, resolve_libreget_save_dir,
    save_libreget_config_file, write_domain_cookies_txt, LibreGetBridgeStatus, LibreGetConfig,
    LibreGetDownloadRequest, LibreGetProbeResult, LibreGetTask, LibreGetToolsStatus,
};
use crate::backend::sidecars::launch_external_player;
use crate::backend::BackendState;

fn open_path_in_os(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let _ = path;
        return Err("Открытие папок недоступно на Android".to_string());
    }
    #[cfg(not(target_os = "android"))]
    {
        let res = if cfg!(target_os = "windows") {
            std::process::Command::new("explorer").arg(path).spawn()
        } else if cfg!(target_os = "macos") {
            std::process::Command::new("open").arg(path).spawn()
        } else {
            std::process::Command::new("xdg-open").arg(path).spawn()
        };
        res.map_err(|e| format!("Не удалось открыть папку {}: {e}", path.display()))?;
        Ok(())
    }
}

#[tauri::command]
pub fn libreget_get_config(backend: State<'_, Arc<BackendState>>) -> LibreGetConfig {
    load_libreget_config(&backend.userdata_dir)
}

#[tauri::command]
pub async fn libreget_save_config(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    config: LibreGetConfig,
) -> Result<LibreGetConfig, String> {
    save_libreget_config_file(&backend.userdata_dir, &config)?;
    if config.bridge_enabled {
        let _ = backend
            .libreget_bridge
            .start(app, backend.inner().clone(), config.bridge_port)
            .await;
    } else {
        backend.libreget_bridge.stop().await;
    }
    Ok(config)
}

#[tauri::command]
pub fn libreget_tools_status(backend: State<'_, Arc<BackendState>>) -> LibreGetToolsStatus {
    inspect_libreget_tools(&backend.userdata_dir)
}

#[tauri::command]
pub async fn libreget_check_tool_update(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    tool_id: String,
) -> Result<crate::backend::sidecars_update::ToolUpdateInfo, String> {
    let t0 = Instant::now();
    let res = crate::backend::sidecars_update::check_tool_update(&backend, &tool_id).await;
    let dur = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(info) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "ok", "Проверка обновления инструмента", &format!("{tool_id}: {}", info.note), "SidecarUpdater", dur, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "error", "Ошибка проверки инструмента", &format!("{tool_id}: {err}"), "SidecarUpdater", dur, None),
    };
    res
}

#[tauri::command]
pub async fn libreget_install_tool(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    tool_id: String,
) -> Result<String, String> {
    let t0 = Instant::now();
    let res = install_libreget_tool(&backend, &tool_id).await;
    let dur = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(msg) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "ok", "Установка/обновление инструмента", &format!("{tool_id}: {msg}"), "Installer", dur, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "error", "Ошибка установки инструмента", &format!("{tool_id}: {err}"), "Installer", dur, None),
    };
    res
}

#[tauri::command]
pub async fn libreget_probe_url(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    url: String,
    preferred_tool: Option<String>,
) -> Result<LibreGetProbeResult, String> {
    let t0 = Instant::now();
    let res = probe_media_url(&backend, &url, preferred_tool.as_deref()).await;
    let dur = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(info) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "ok", "Анализ ссылки LibreGet", &format!("{} ({} · {} вариантов)", info.title, info.tool, info.formats.len()), "Probe", dur, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "error", "Ошибка анализа LibreGet", err, "Probe", dur, None),
    };
    res
}

#[tauri::command]
pub async fn libreget_start_download(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    request: LibreGetDownloadRequest,
) -> Result<LibreGetTask, String> {
    let label = request.title.clone().unwrap_or_else(|| request.url.clone());
    let res = spawn_libreget_download(app.clone(), backend.inner().clone(), request);
    match &res {
        Ok(task) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "running", "Старт загрузки LibreGet", &format!("{} ({})", task.title, task.tool), "Runner", 0, Some(format!("lg-{}", task.id))),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "error", "Ошибка старта LibreGet", &format!("{label}: {err}"), "Runner", 0, None),
    };
    res
}

#[tauri::command]
pub fn libreget_list_tasks(backend: State<'_, Arc<BackendState>>) -> Result<Vec<LibreGetTask>, String> {
    backend.db.libreget_list_tasks()
}

#[tauri::command]
pub fn libreget_pause_task(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    id: String,
) -> Result<bool, String> {
    let killed = backend.libreget_runner.cancel_task(&id);
    if !killed {
        if let Some(mut task) = backend.db.libreget_get_task(&id)? {
            if task.status == "downloading" || task.status == "queued" {
                task.status = "paused".to_string();
                task.speed_text.clear();
                backend.db.libreget_upsert_task(&task)?;
            }
        }
    }
    emit_activity(&app, &backend.userdata_dir, "LibreGet", "ok", "Пауза задачи LibreGet", &format!("id={id}"), "Runner", 0, Some(format!("lg-{id}")));
    Ok(true)
}

#[tauri::command]
pub async fn libreget_retry_task(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    id: String,
) -> Result<LibreGetTask, String> {
    let existing = backend
        .db
        .libreget_get_task(&id)?
        .ok_or_else(|| "Задача LibreGet не найдена".to_string())?;
    let req = LibreGetDownloadRequest {
        url: existing.url,
        title: Some(existing.title.clone()),
        tool: Some(existing.tool),
        quality: Some(existing.quality),
        thumb_url: Some(existing.thumb_url),
        extractor: Some(existing.extractor),
        ..Default::default()
    };
    let _ = backend.db.libreget_delete_task(&id);
    let res = spawn_libreget_download(app.clone(), backend.inner().clone(), req);
    match &res {
        Ok(task) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "running", "Повтор задачи LibreGet", &task.title, "Runner", 0, Some(format!("lg-{}", task.id))),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "error", "Ошибка повтора LibreGet", err, "Runner", 0, None),
    };
    res
}

#[tauri::command]
pub fn libreget_remove_task(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    id: String,
) -> Result<(), String> {
    let _ = backend.libreget_runner.cancel_task(&id);
    let res = backend.db.libreget_delete_task(&id);
    emit_activity(&app, &backend.userdata_dir, "LibreGet", if res.is_ok() { "ok" } else { "error" }, "Удаление задачи LibreGet", &format!("id={id}"), "Runner", 0, None);
    res
}

#[tauri::command]
pub fn libreget_clear_completed(backend: State<'_, Arc<BackendState>>) -> Result<usize, String> {
    backend.db.libreget_clear_finished()
}

#[tauri::command]
pub fn libreget_open_folder(
    backend: State<'_, Arc<BackendState>>,
    path: Option<String>,
) -> Result<String, String> {
    let target = if let Some(p) = path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let p_buf = Path::new(p);
        if p_buf.is_file() {
            p_buf.parent().unwrap_or(p_buf).to_path_buf()
        } else if p_buf.is_dir() {
            p_buf.to_path_buf()
        } else {
            let cfg = load_libreget_config(&backend.userdata_dir);
            resolve_libreget_save_dir(&backend.userdata_dir, &cfg)
        }
    } else {
        let cfg = load_libreget_config(&backend.userdata_dir);
        resolve_libreget_save_dir(&backend.userdata_dir, &cfg)
    };
    let _ = std::fs::create_dir_all(&target);
    open_path_in_os(&target)?;
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn libreget_pick_folder(app: AppHandle) -> Result<Option<String>, String> {
    #[cfg(not(desktop))]
    {
        let _ = app;
        return Err("Выбор папки недоступен на этой платформе".to_string());
    }
    #[cfg(desktop)]
    {
        use tauri_plugin_dialog::DialogExt;
        let picked = tokio::task::spawn_blocking(move || {
            app.dialog().file().blocking_pick_folder()
        })
        .await
        .map_err(|e| format!("Dialog task error: {e}"))?;
        Ok(picked.map(|f| f.to_string()))
    }
}

#[tauri::command]
pub fn libreget_play_file(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    file_path: String,
    custom_player_path: Option<String>,
) -> Result<String, String> {
    let res = launch_external_player(&backend.userdata_dir, &file_path, custom_player_path.as_deref());
    match &res {
        Ok(msg) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "ok", "Воспроизведение файла LibreGet", msg, "Player", 0, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "error", "Ошибка запуска плеера LibreGet", err, "Player", 0, None),
    };
    res
}

#[tauri::command]
pub async fn libreget_get_lan_url(
    backend: State<'_, Arc<BackendState>>,
    file_path: String,
) -> Result<String, String> {
    if !backend.lan_bridge.is_running() {
        let mtx = backend.matrix_url.read().await.clone();
        let dl_cfg: torrserver_core::downloads::DownloadSettings =
            crate::backend::settings_modules::load_section(&backend.userdata_dir, "downloads_settings.json", "downloads");
        let _ = backend
            .lan_bridge
            .start(mtx, backend.userdata_dir.clone(), dl_cfg.dlna_server_enabled)
            .await;
    }
    let st = backend.lan_bridge.status();
    let target = Path::new(file_path.trim());
    let items = collect_offline_media(&backend.userdata_dir);
    let found = items
        .into_iter()
        .find(|it| it.path == target)
        .ok_or_else(|| "Файл не индексируется в Lampa/DLNA (убедитесь, что экспорт включён)".to_string())?;
    Ok(build_offline_url(&st.base_url, &found))
}

#[tauri::command]
pub fn libreget_bridge_status(backend: State<'_, Arc<BackendState>>) -> LibreGetBridgeStatus {
    backend.libreget_bridge.status(&backend.userdata_dir)
}

#[tauri::command]
pub async fn libreget_toggle_bridge(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    enable: bool,
) -> Result<LibreGetBridgeStatus, String> {
    let mut cfg = load_libreget_config(&backend.userdata_dir);
    cfg.bridge_enabled = enable;
    let _ = save_libreget_config_file(&backend.userdata_dir, &cfg);
    let res = if enable {
        backend
            .libreget_bridge
            .start(app.clone(), backend.inner().clone(), cfg.bridge_port)
            .await
    } else {
        backend.libreget_bridge.stop().await;
        Ok(backend.libreget_bridge.status(&backend.userdata_dir))
    };
    match &res {
        Ok(st) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "ok", "Мост браузера LibreGet", &format!("running={} port={}", st.running, st.port), "Bridge", 0, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "error", "Ошибка моста LibreGet", err, "Bridge", 0, None),
    };
    res
}

#[tauri::command]
pub fn libreget_export_extension(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    reveal: Option<bool>,
) -> Result<String, String> {
    let res = export_browser_extension(&backend.userdata_dir);
    match &res {
        Ok(dir) => {
            if reveal.unwrap_or(true) {
                let _ = open_path_in_os(Path::new(dir));
            }
            emit_activity(&app, &backend.userdata_dir, "LibreGet", "ok", "Экспорт расширения браузера", dir, "Bridge", 0, None);
        }
        Err(err) => {
            emit_activity(&app, &backend.userdata_dir, "LibreGet", "error", "Ошибка экспорта расширения", err, "Bridge", 0, None);
        }
    };
    res
}

#[tauri::command]
pub fn libreget_import_cookies(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    domain: String,
    cookies_text: String,
) -> Result<String, String> {
    let trimmed = cookies_text.trim();
    let is_netscape = trimmed.starts_with("# Netscape") || trimmed.contains('\t');
    let res = if is_netscape {
        write_domain_cookies_txt(&backend.userdata_dir, &domain, Some(trimmed), None)
    } else {
        write_domain_cookies_txt(&backend.userdata_dir, &domain, None, Some(trimmed))
    };
    match &res {
        Ok(_) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "ok", "Импорт cookies", &format!("domain={domain} ({} байт, значения скрыты)", trimmed.len()), "Cookies", 0, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "error", "Ошибка импорта cookies", &format!("domain={domain}: {err}"), "Cookies", 0, None),
    };
    res.map(|p| p.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn libreget_search_media(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    query: String,
    provider: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<crate::backend::libreget_search::LibreGetSearchResult>, String> {
    let t0 = Instant::now();
    let prov_label = provider.as_deref().unwrap_or("youtube");
    let res = crate::backend::libreget_search::search_media_via_ytdlp(
        &backend,
        &query,
        provider.as_deref(),
        limit.unwrap_or(20),
    )
    .await;
    let dur = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(items) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "ok", "Поиск медиа LibreGet", &format!("«{query}» ({prov_label}): найдено {}", items.len()), "yt-dlp", dur, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "LibreGet", "error", "Ошибка поиска LibreGet", &format!("«{query}» ({prov_label}): {err}"), "yt-dlp", dur, None),
    };
    res
}

#[tauri::command]
pub async fn libreget_resolve_audio(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    url: String,
    title: Option<String>,
) -> Result<String, String> {
    let t0 = Instant::now();
    let trimmed = url.trim().to_string();
    if trimmed.is_empty() {
        return Err("Пустая ссылка для воспроизведения аудио".to_string());
    }
    let ytdlp_bin = crate::backend::sidecars::find_binary_on_disk(&backend.userdata_dir, &["yt-dlp.exe", "yt-dlp"])
        .map(|(p, _)| p)
        .ok_or_else(|| "yt-dlp не найден — установите его в LibreGet".to_string())?;

    let mut args = vec![
        "--no-playlist".to_string(),
        "--no-warnings".to_string(),
        "-f".to_string(),
        "bestaudio[ext=m4a]/bestaudio[ext=webm]/bestaudio/best".to_string(),
        "-g".to_string(),
    ];
    let cfg = load_libreget_config(&backend.userdata_dir);
    if cfg.prefer_proxy {
        if let Some(proxy_url) = crate::backend::libreget_probe::resolve_libreget_proxy(&backend) {
            args.push("--proxy".to_string());
            args.push(proxy_url);
        }
    }
    args.push(trimmed.clone());

    let mut cmd = tokio::process::Command::new(&ytdlp_bin);
    cmd.args(&args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = tokio::time::timeout(std::time::Duration::from_secs(20), cmd.output())
        .await
        .map_err(|_| "Таймаут извлечения аудиопотока yt-dlp (20с)".to_string())?
        .map_err(|e| format!("Ошибка запуска yt-dlp: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stream_url = stdout
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("http://") || line.starts_with("https://"))
        .map(str::to_string);
    let dur = t0.elapsed().as_millis() as u64;
    let label = title.unwrap_or_else(|| trimmed.clone());

    if let Some(found) = stream_url {
        emit_activity(
            &app,
            &backend.userdata_dir,
            "LibreGet",
            "ok",
            "Аудиопоток LibreGet извлечён",
            &label,
            "yt-dlp",
            dur,
            None,
        );
        Ok(found)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let err_tail = stderr.lines().last().unwrap_or("пустой ответ yt-dlp").to_string();
        emit_activity(
            &app,
            &backend.userdata_dir,
            "LibreGet",
            "error",
            "Не удалось извлечь аудиопоток LibreGet",
            &format!("{label}: {err_tail}"),
            "yt-dlp",
            dur,
            None,
        );
        Err(format!("Не удалось извлечь аудио: {err_tail}"))
    }
}
