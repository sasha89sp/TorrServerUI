//! IPC commands for unified playback position/episode tracking (`asrx_media_state`)
//! and built-in browser bookmarks / network route indicator.

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::db_media_pos::{
    emit_media_position_updated, BrowserBookmark, EpisodeSavedPosition, SaveMediaPositionInput,
    SaveMediaPositionResult,
};
use crate::backend::player_tracker::{
    launch_tracked_player, load_auto_resume_enabled, query_tracked_player_status,
    save_auto_resume_enabled, TrackedPlayerLaunch, TrackedPlayerStatus,
};
use crate::backend::BackendState;

#[derive(Debug, Clone, Serialize)]
pub struct BrowserNetworkStatus {
    pub mode: String,
    pub label: String,
    pub proxy_addr: String,
}

#[tauri::command]
pub fn save_media_position(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    input: SaveMediaPositionInput,
) -> Result<SaveMediaPositionResult, String> {
    let res = backend.db.save_media_position(&input)?;
    let src = if input.source.is_empty() { "player" } else { input.source.as_str() };
    emit_media_position_updated(Some(&app), src, &res);

    let title_label = if input.title.trim().is_empty() {
        res.infohash.chars().take(10).collect::<String>()
    } else {
        input.title.trim().to_string()
    };
    if res.stale_ignored || res.approx_blocked {
        emit_activity(
            &app,
            &backend.userdata_dir,
            "Плеер",
            "info",
            if res.approx_blocked {
                "Позиция защищена (приблизит. оценка не перезаписала точную)"
            } else {
                "Устаревшая позиция отклонена (LWW)"
            },
            &format!(
                "{title_label} · сохранёно {} (ts={}, входящ. src={src})",
                if res.resume_text.is_empty() { "—" } else { res.resume_text.as_str() },
                res.pos_updated_at
            ),
            "SQLite",
            0,
            None,
        );
    } else if res.auto_watched {
        emit_activity(
            &app,
            &backend.userdata_dir,
            "История",
            "ok",
            "Автоотметка «Просмотрено» (≥90%)",
            &format!("{title_label} · {} ({src})", res.resume_text),
            "SQLite",
            0,
            None,
        );
    } else {
        // Log milestone saves without spamming every 3s polling tick.
        static LAST_LOGGED: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, (String, i64)>>> =
            std::sync::OnceLock::new();
        let should_log = LAST_LOGGED
            .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
            .lock()
            .map(|mut map| {
                let key = format!("{}:{src}", res.infohash);
                let prev = map.get(&key).cloned();
                let changed = match prev {
                    None => true,
                    Some((ref prev_txt, prev_pos)) => {
                        (prev_pos < 5 && res.position_secs >= 5)
                            || (prev_txt != &res.resume_text && (res.position_secs - prev_pos).abs() >= 60)
                    }
                };
                if changed {
                    if map.len() > 128 {
                        map.clear();
                    }
                    map.insert(key, (res.resume_text.clone(), res.position_secs));
                }
                changed
            })
            .unwrap_or(false);
        if should_log {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Плеер",
                "ok",
                "Сохранена позиция",
                &format!(
                    "{title_label} → {} (источник: {src}{}{})",
                    if res.resume_text.is_empty() { "—" } else { res.resume_text.as_str() },
                    if res.is_exact { "" } else { ", approx" },
                    if res.canonical_key.is_empty() {
                        String::new()
                    } else {
                        format!(", key={}", res.canonical_key)
                    }
                ),
                "SQLite",
                0,
                None,
            );
        }
    }
    Ok(res)
}

#[tauri::command]
pub fn get_media_episode_position(
    backend: State<'_, Arc<BackendState>>,
    infohash: String,
    file_index: i64,
    canonical_key: Option<String>,
) -> Result<EpisodeSavedPosition, String> {
    backend
        .db
        .get_episode_saved_position_with_canonical(&infohash, file_index, canonical_key.as_deref())
}

#[tauri::command]
pub fn get_player_auto_resume(backend: State<'_, Arc<BackendState>>) -> bool {
    load_auto_resume_enabled(&backend.userdata_dir)
}

#[tauri::command]
pub fn set_player_auto_resume(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    enabled: bool,
) -> Result<bool, String> {
    save_auto_resume_enabled(&backend.userdata_dir, enabled)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Плеер",
        "ok",
        "Автопродолжение с паузы",
        if enabled { "Включено (mpv --start / VLC --start-time / DLNA Seek)" } else { "Отключено (всегда с начала)" },
        "player_settings.json",
        0,
        None,
    );
    Ok(enabled)
}

#[tauri::command]
pub async fn launch_tracked_player_cmd(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    url: String,
    title: String,
    start_secs: Option<u64>,
    custom_path: Option<String>,
    player_mode: Option<String>,
) -> Result<TrackedPlayerLaunch, String> {
    let t0 = std::time::Instant::now();
    let matrix_base = backend.matrix_url.read().await.clone();
    if crate::backend::matrix_ensure::is_local_matrix_url(&url, &matrix_base) {
        if let Err(err) = crate::backend::matrix_ensure::ensure_matrix_running(
            &app,
            &backend,
            &format!("play:{title}"),
        )
        .await
        {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Плеер",
                "error",
                "MatriX не готов к запуску видео",
                &format!("{title} | {err}"),
                "MatriX",
                t0.elapsed().as_millis() as u64,
                None,
            );
            return Err(err);
        }
    }
    let ud = backend.userdata_dir.clone();
    let url_c = url.clone();
    let title_c = title.clone();
    let custom_c = custom_path.clone();
    let mode_c = player_mode.clone();
    let launched = tokio::task::spawn_blocking(move || {
        launch_tracked_player(
            &ud,
            &url_c,
            &title_c,
            start_secs,
            custom_c.as_deref(),
            mode_c.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("Ошибка потока запуска плеера: {e}"));
    let res = match launched.and_then(|r| r) {
        Ok(r) => r,
        Err(err) => {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Плеер",
                "error",
                "Ошибка запуска видеоплеера",
                &format!(
                    "{title} | mode={} | custom={} | {err}",
                    player_mode.as_deref().unwrap_or("auto"),
                    custom_path.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("авто")
                ),
                "Player",
                t0.elapsed().as_millis() as u64,
                None,
            );
            return Err(err);
        }
    };
    let status = if res.tracked { "ok" } else { "warn" };
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Плеер",
        status,
        &format!("Запуск ({})", res.mode),
        &format!(
            "{title} · режим={} · {}{}",
            player_mode.as_deref().unwrap_or("auto"),
            res.message,
            if res.start_secs >= 5 { format!(" · старт {}с", res.start_secs) } else { String::new() }
        ),
        if res.mode == "mpv_ipc" { "mpv IPC" } else if res.mode == "vlc_http" { "VLC HTTP" } else { "External" },
        t0.elapsed().as_millis() as u64,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub fn tracked_player_status() -> TrackedPlayerStatus {
    query_tracked_player_status()
}

#[tauri::command]
pub fn list_browser_bookmarks(
    backend: State<'_, Arc<BackendState>>,
) -> Result<Vec<BrowserBookmark>, String> {
    backend.db.list_browser_bookmarks()
}

#[tauri::command]
pub fn add_browser_bookmark(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    url: String,
    title: String,
) -> Result<Vec<BrowserBookmark>, String> {
    let list = backend.db.add_browser_bookmark(&url, &title)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Браузер",
        "ok",
        "Добавлена закладка браузера",
        &format!("{title} ({url})"),
        "SQLite",
        0,
        None,
    );
    Ok(list)
}

#[tauri::command]
pub fn remove_browser_bookmark(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    url: String,
) -> Result<Vec<BrowserBookmark>, String> {
    let list = backend.db.remove_browser_bookmark(&url)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Браузер",
        "ok",
        "Удалена закладка браузера",
        &url,
        "SQLite",
        0,
        None,
    );
    Ok(list)
}

pub fn detect_browser_network_status(userdata_dir: &std::path::Path) -> BrowserNetworkStatus {
    let settings: serde_json::Value = std::fs::read_to_string(userdata_dir.join("amnezia_settings.json"))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    let win_proxy_on = settings
        .get("system_proxy")
        .and_then(|v| v.get("enabled"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let target = settings
        .get("system_proxy")
        .and_then(|v| v.get("target"))
        .and_then(|v| v.as_str())
        .unwrap_or("awg");
    let tor_port = settings
        .get("tor")
        .and_then(|v| v.get("local_socks_port"))
        .and_then(|v| v.as_u64())
        .unwrap_or(10809) as u16;
    let awg_port = settings
        .get("local_socks_port")
        .and_then(|v| v.as_u64())
        .unwrap_or(10808) as u16;

    if win_proxy_on {
        if target == "tor" && crate::backend::awg_config::is_loopback_port_open(tor_port) {
            return BrowserNetworkStatus {
                mode: "tor".to_string(),
                label: format!("Tor :{tor_port}"),
                proxy_addr: format!("127.0.0.1:{tor_port}"),
            };
        }
        if crate::backend::awg_config::is_loopback_port_open(awg_port) {
            return BrowserNetworkStatus {
                mode: "vpn".to_string(),
                label: format!("VPN :{awg_port}"),
                proxy_addr: format!("127.0.0.1:{awg_port}"),
            };
        }
        if crate::backend::awg_config::is_loopback_port_open(10810) {
            return BrowserNetworkStatus {
                mode: "vpn".to_string(),
                label: "VPN :10810".to_string(),
                proxy_addr: "127.0.0.1:10810".to_string(),
            };
        }
    }
    BrowserNetworkStatus {
        mode: "direct".to_string(),
        label: "Прямое".to_string(),
        proxy_addr: String::new(),
    }
}

#[tauri::command]
pub fn get_browser_network_status(
    backend: State<'_, Arc<BackendState>>,
) -> BrowserNetworkStatus {
    detect_browser_network_status(&backend.userdata_dir)
}

#[tauri::command]
pub fn get_engine_restore_mode(backend: State<'_, Arc<BackendState>>) -> String {
    crate::backend::engine_restore::load_engine_restore_mode(&backend.userdata_dir)
}

#[tauri::command]
pub fn set_engine_restore_mode(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    mode: String,
) -> Result<String, String> {
    let saved = crate::backend::engine_restore::save_engine_restore_mode(&backend.userdata_dir, &mode)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Система",
        "ok",
        "Режим восстановления движков изменён",
        &format!(
            "Новое значение: {}",
            if saved == crate::backend::engine_restore::ENGINE_RESTORE_MODE_DEFAULTS {
                "По умолчанию"
            } else {
                "Восстанавливать перед закрытием"
            }
        ),
        "engine_restore_settings.json",
        0,
        None,
    );
    Ok(saved)
}

#[tauri::command]
pub fn load_smart_playlists_prefs(
    backend: State<'_, Arc<BackendState>>,
) -> crate::backend::smart_prefs::SmartPlaylistsPrefs {
    crate::backend::smart_prefs::load_smart_prefs(&backend.userdata_dir)
}

#[tauri::command]
pub fn save_smart_playlists_prefs(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    prefs: crate::backend::smart_prefs::SmartPlaylistsPrefs,
) -> Result<crate::backend::smart_prefs::SmartPlaylistsPrefs, String> {
    let saved = crate::backend::smart_prefs::save_smart_prefs(&backend.userdata_dir, &prefs)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Плейлисты",
        "ok",
        "Сохранены настройки умных плейлистов",
        &format!(
            "по умолчанию={}, скрывать чужие={}, Lampa={}, Smart TV={}",
            saved.default_playlist,
            if saved.hide_foreign { "да" } else { "нет" },
            if saved.publish_lampa { "вкл" } else { "выкл" },
            if saved.publish_tv_sync { "вкл" } else { "выкл" },
        ),
        "smart_playlists_prefs.json",
        0,
        None,
    );
    Ok(saved)
}

#[tauri::command]
pub fn apply_secret_store_mode(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    mode: String,
    master_password: Option<String>,
    webdav_user: Option<String>,
    webdav_pass: Option<String>,
) -> Result<crate::backend::smart_prefs::SecretStoreApplyResult, String> {
    let res = crate::backend::smart_prefs::apply_secret_store(
        &backend.userdata_dir,
        &mode,
        master_password.as_deref(),
        webdav_user.as_deref().unwrap_or(""),
        webdav_pass.as_deref().unwrap_or(""),
    )?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Безопасность",
        "ok",
        "Хранилище secrets.enc перешифровано",
        &format!("Режим: {} · {} байт", res.mode, res.size_bytes),
        "secrets.enc",
        0,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub fn get_window_state_remember(backend: State<'_, Arc<BackendState>>) -> bool {
    crate::backend::window_state::load_window_state(&backend.userdata_dir).remember
}

#[tauri::command]
pub fn set_window_state_remember(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    remember: bool,
) -> Result<bool, String> {
    let saved = crate::backend::window_state::set_remember_window_state(&backend.userdata_dir, remember)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Система",
        "ok",
        "Запоминание размера и положения окна",
        if saved { "Включено" } else { "Выключено (1280×800 по центру)" },
        "window_state.json",
        0,
        None,
    );
    Ok(saved)
}

#[tauri::command]
pub fn get_playlist_meta_cache(
    backend: State<'_, Arc<BackendState>>,
) -> Result<std::collections::HashMap<String, crate::backend::db_playlist_meta::PlaylistMetaRecord>, String> {
    backend.db.get_playlist_meta_map()
}

#[tauri::command]
pub fn save_playlist_meta_cache(
    backend: State<'_, Arc<BackendState>>,
    items: Vec<crate::backend::db_playlist_meta::PlaylistMetaRecord>,
) -> Result<usize, String> {
    backend.db.upsert_playlist_meta_batch(&items)
}

#[tauri::command]
pub fn load_ui_state(
    backend: State<'_, Arc<BackendState>>,
) -> Result<std::collections::HashMap<String, String>, String> {
    let p = backend.userdata_dir.join("ui_state.json");
    let raw = match std::fs::read_to_string(&p) {
        Ok(s) => s,
        Err(_) => return Ok(std::collections::HashMap::new()),
    };
    Ok(serde_json::from_str(&raw).unwrap_or_default())
}

static UI_STATE_CACHE: std::sync::OnceLock<
    std::sync::Mutex<Option<std::collections::HashMap<String, String>>>,
> = std::sync::OnceLock::new();

#[tauri::command]
pub async fn save_ui_state(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    patch: std::collections::HashMap<String, String>,
) -> Result<usize, String> {
    if patch.is_empty() {
        return Ok(0);
    }
    let dir = backend.userdata_dir.clone();
    let app_c = app.clone();
    tokio::task::spawn_blocking(move || {
        let p = dir.join("ui_state.json");
        let cache = UI_STATE_CACHE.get_or_init(|| std::sync::Mutex::new(None));
        let (bytes, len) = {
            let mut guard = cache.lock().map_err(|_| "ui_state lock poisoned".to_string())?;
            let map = guard.get_or_insert_with(|| {
                std::fs::read_to_string(&p)
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_default()
            });
            for (k, v) in patch {
                if map.len() > 64 && !map.contains_key(&k) {
                    continue;
                }
                map.insert(k, v);
            }
            let b = serde_json::to_vec(map).map_err(|e| format!("ui_state serialize: {e}"))?;
            (b, map.len())
        };
        let tmp = p.with_extension("json.tmp");
        if let Err(e) = std::fs::write(&tmp, bytes) {
            emit_activity(
                &app_c,
                &dir,
                "Система",
                "warn",
                "Ошибка записи ui_state.json",
                &e.to_string(),
                "UIState",
                0,
                None,
            );
            return Err(format!("ui_state write: {e}"));
        }
        let _ = std::fs::rename(&tmp, &p).or_else(|_| {
            if p.exists() {
                let _ = std::fs::remove_file(&p);
            }
            std::fs::rename(&tmp, &p)
        }).map_err(|e| format!("ui_state rename: {e}"))?;
        Ok(len)
    })
    .await
    .map_err(|e| format!("ui_state join: {e}"))?
}
