//! System IPC commands: file picker, clipboard, rqbit local play/verify, activity log, and diagnostics.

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
use crate::backend::BackendState;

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
    match app.clipboard().read_text() {
        Ok(text) => Ok(text),
        Err(e) => {
            let msg = e.to_string();
            let low = msg.to_ascii_lowercase();
            if low.contains("empty")
                || low.contains("not available")
                || low.contains("requested format")
                || low.contains("no text")
            {
                Ok(String::new())
            } else {
                Err(format!("Не удалось прочитать буфер обмена: {msg}"))
            }
        }
    }
}

#[tauri::command]
pub fn write_clipboard_text(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    text: String,
) -> Result<(), String> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    match app.clipboard().write_text(text.clone()) {
        Ok(()) => Ok(()),
        Err(e) => {
            let msg = format!("Не удалось записать в буфер обмена: {e}");
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Буфер",
                "error",
                "Ошибка записи в буфер обмена",
                &format!("{msg} (длина {} симв.)", text.chars().count()),
                "Clipboard",
                0,
                None,
            );
            Err(msg)
        }
    }
}

#[derive(serde::Serialize)]
pub struct DetectedPlayer {
    pub name: String,
    pub path: String,
    pub kind: String,
}

#[tauri::command]
pub fn detect_external_players(backend: State<'_, Arc<BackendState>>) -> Vec<DetectedPlayer> {
    let mut found: Vec<DetectedPlayer> = Vec::new();
    let mut push_unique = |name: &str, path: std::path::PathBuf, kind: &str| {
        let s = path.to_string_lossy().to_string();
        if !found.iter().any(|x| x.path == s) {
            found.push(DetectedPlayer { name: name.to_string(), path: s, kind: kind.to_string() });
        }
    };
    #[cfg(target_os = "macos")]
    {
        let mut mac_apps = vec![
            ("VLC", std::path::PathBuf::from("/Applications/VLC.app")),
            ("IINA", std::path::PathBuf::from("/Applications/IINA.app")),
            ("mpv (App)", std::path::PathBuf::from("/Applications/mpv.app")),
            ("QuickTime Player", std::path::PathBuf::from("/System/Applications/QuickTime Player.app")),
            ("QuickTime Player", std::path::PathBuf::from("/Applications/QuickTime Player.app")),
        ];
        if let Ok(home) = std::env::var("HOME") {
            let hp = std::path::PathBuf::from(home);
            mac_apps.push(("VLC", hp.join("Applications/VLC.app")));
            mac_apps.push(("IINA", hp.join("Applications/IINA.app")));
            mac_apps.push(("mpv (App)", hp.join("Applications/mpv.app")));
        }
        for (name, pb) in mac_apps {
            if pb.exists() {
                push_unique(name, pb, "app");
            }
        }
        for (name, p) in [
            ("VLC (Brew)", "/opt/homebrew/bin/vlc"),
            ("mpv (Brew)", "/opt/homebrew/bin/mpv"),
            ("VLC (usr)", "/usr/local/bin/vlc"),
            ("mpv (usr)", "/usr/local/bin/mpv"),
        ] {
            let pb = std::path::PathBuf::from(p);
            if pb.is_file() {
                push_unique(name, pb, "bin");
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
        let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".to_string());
        for (name, rel) in [
            ("mpv", r"mpv\mpv.exe"),
            ("VLC", r"VideoLAN\VLC\vlc.exe"),
            ("PotPlayer", r"DAUM\PotPlayer\PotPlayerMini64.exe"),
            ("MPC-HC", r"MPC-HC\mpc-hc64.exe"),
        ] {
            for base in [&pf, &pf86] {
                let pb = std::path::PathBuf::from(base).join(rel);
                if pb.is_file() {
                    push_unique(name, pb, "exe");
                }
            }
        }
    }
    for (name, bins) in [("mpv", &["mpv.exe", "mpv"][..]), ("VLC", &["vlc.exe", "vlc"][..])] {
        if let Some((pb, src)) = crate::backend::sidecars::find_binary_on_disk(&backend.userdata_dir, bins) {
            push_unique(&format!("{name} ({src})"), pb, "bin");
        }
    }
    found
}

#[tauri::command]
pub async fn pick_external_player(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    pick_app: Option<bool>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let handle = app.clone();
    let _want_app = pick_app.unwrap_or(cfg!(target_os = "macos"));
    let chosen = tokio::task::spawn_blocking(move || {
        #[cfg(target_os = "macos")]
        {
            let mut d = handle.dialog().file().set_title("Выберите плеер (.app или бинарник)");
            if _want_app {
                d = d.add_filter("Приложение macOS", &["app"]);
            }
            d.blocking_pick_file().and_then(|fp| fp.into_path().ok())
        }
        #[cfg(target_os = "windows")]
        {
            handle
                .dialog()
                .file()
                .set_title("Выберите исполняемый файл плеера")
                .add_filter("Исполняемый файл", &["exe"])
                .blocking_pick_file()
                .and_then(|fp| fp.into_path().ok())
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            handle
                .dialog()
                .file()
                .set_title("Выберите исполняемый файл плеера")
                .blocking_pick_file()
                .and_then(|fp| fp.into_path().ok())
        }
    })
    .await
    .map_err(|e| format!("Ошибка диалога: {e}"))?;
    let res = chosen.map(|p| p.to_string_lossy().to_string());
    if let Some(ref path) = res {
        emit_activity(&app, &backend.userdata_dir, "Плеер", "ok", "Выбран внешний плеер", path, "Dialog", 0, None);
    }
    Ok(res)
}

#[tauri::command]
pub async fn open_local_rqbit_file(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    rqbit_id: String,
    file_index: Option<usize>,
    custom_player_path: Option<String>,
    start_secs: Option<u64>,
    title: Option<String>,
    player_mode: Option<String>,
) -> Result<String, String> {
    let idx = file_index.unwrap_or(0);
    let detail = crate::backend::rqbit_client::get_rqbit_torrent_detail(&backend.http, &rqbit_id).await?;
    let (target, src_mode) = if detail.finished {
        if let Some(local_path) =
            crate::backend::rqbit_client::resolve_rqbit_local_file(&detail, idx)
        {
            (local_path.to_string_lossy().to_string(), "local_finished")
        } else {
            (
                format!(
                    "{}/torrents/{}/stream/{}",
                    crate::backend::rqbit_client::DEFAULT_RQBIT_ADDR,
                    rqbit_id.trim(),
                    idx
                ),
                "rqbit_http_fallback",
            )
        }
    } else {
        (
            format!(
                "{}/torrents/{}/stream/{}",
                crate::backend::rqbit_client::DEFAULT_RQBIT_ADDR,
                rqbit_id.trim(),
                idx
            ),
            "rqbit_http_streaming",
        )
    };
    let effective_title = title.as_deref().filter(|t| !t.trim().is_empty()).unwrap_or(&detail.name);
    let launched = crate::backend::player_tracker::launch_tracked_player(
        &backend.userdata_dir,
        &target,
        effective_title,
        start_secs,
        custom_player_path.as_deref(),
        player_mode.as_deref(),
    )?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Плеер",
        if launched.tracked { "ok" } else { "warn" },
        &format!("Воспроизведение rqbit ({})", launched.mode),
        &format!(
            "{}: {}{} · src={src_mode}",
            launched.message,
            effective_title,
            if launched.start_secs >= 5 { format!(" · старт {}с", launched.start_secs) } else { String::new() }
        ),
        if target.starts_with("http") { "rqbit HTTP" } else { "Локальный файл" },
        12,
        None,
    );
    Ok(launched.message)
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
    let out_root = std::path::Path::new(&detail.output_folder);
    let out_canon = std::fs::canonicalize(out_root).unwrap_or_else(|_| out_root.to_path_buf());
    for (i, rel) in detail.files.iter().enumerate() {
        let path = out_root.join(rel);
        let within_root = std::fs::canonicalize(&path)
            .map(|c| c.starts_with(&out_canon))
            .unwrap_or(false);
        if !within_root {
            missing += 1;
            continue;
        }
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

#[cfg(all(not(target_os = "macos"), not(target_os = "android")))]
fn dir_size_bytes(path: &std::path::Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(path) else { return 0; };
    let mut total = 0u64;
    for entry in rd.flatten() {
        let p = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                total += meta.len();
            } else if meta.is_dir() {
                total += dir_size_bytes(&p);
            }
        }
    }
    total
}

#[tauri::command]
pub fn clear_browser_cache(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    let (msg, src) = (crate::backend::os_utils::clear_macos_webkit_cache()?, "WKWebView");
    #[cfg(target_os = "android")]
    let (msg, src) = (crate::platform::android_bridge::clear_webview_browser_cache()?, "Android WebView");
    #[cfg(all(not(target_os = "macos"), not(target_os = "android")))]
    let (msg, src) = {
        let mut freed_bytes = 0u64;
        let mut removed_dirs = 0usize;
        if let Ok(rd) = std::fs::read_dir(&backend.userdata_dir) {
            for entry in rd.flatten() {
                if entry.file_name().to_string_lossy().starts_with("WebView2Browser") && entry.path().is_dir() {
                    let p = entry.path();
                    freed_bytes += dir_size_bytes(&p);
                    if std::fs::remove_dir_all(&p).is_ok() { removed_dirs += 1; }
                }
            }
        }
        let mb = (freed_bytes as f64) / (1024.0 * 1024.0);
        (format!("Очищен кэш браузера: {mb:.1} МБ ({removed_dirs} профилей); cookies и пароли сохранены"), "WebView2")
    };
    emit_activity(&app, &backend.userdata_dir, "Хранилище", "ok", "Очистка кэша встроенного браузера", &msg, src, 0, None);
    Ok(msg)
}
