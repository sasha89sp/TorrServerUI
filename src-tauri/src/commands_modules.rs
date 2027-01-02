//! IPC commands for Modules 2-4: Search & Trackers, Engine MatriX & Players, Downloads & Lampa.

use std::sync::Arc;

use tauri::{AppHandle, State};
use torrserver_core::downloads::{DownloadBackendKind, DownloadSettings};
use torrserver_core::settings::EngineMode;

use crate::backend::activity::emit_activity;
use crate::backend::matrix_sync::{
    check_matrix_latest_release as check_mtx_release, fetch_matrix_settings, MatrixReleaseInfo,
};
use crate::backend::settings_modules::{
    drop_matrix_cache, get_search_secrets_status, load_section, probe_jacred_mirrors,
    push_matrix_settings, save_search_secrets, save_section, EngineSettingsExt,
    JacRedProbeResult, PlayerSettingsExt, SearchSecretsStatus, SearchSettingsExt,
};
use crate::backend::BackendState;

#[tauri::command]
pub fn load_search_config(backend: State<'_, Arc<BackendState>>) -> SearchSettingsExt {
    load_section(&backend.userdata_dir, "search_settings.json", "search")
}

#[tauri::command]
pub fn save_search_config(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    config: SearchSettingsExt,
) -> Result<(), String> {
    save_section(&backend.userdata_dir, "search_settings.json", "search", &config)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Поиск",
        "ok",
        "Сохранены настройки поиска",
        &format!(
            "JacRed: {} · RuTor: {} · SmartInput: {} · TopPlay: {}/{}",
            config.base.jacred_url,
            config.base.enable_rutor,
            config.smart_omnibox_enabled,
            config.top_play_mode,
            config.top_release_profile
        ),
        "search_settings.json",
        6,
        None,
    );
    Ok(())
}

#[tauri::command]
pub fn get_search_secrets_info(backend: State<'_, Arc<BackendState>>) -> SearchSecretsStatus {
    get_search_secrets_status(&backend.userdata_dir)
}

#[tauri::command]
pub fn save_search_secrets_config(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    jacred_api_key: Option<String>,
    rutracker_cookie: Option<String>,
) -> Result<SearchSecretsStatus, String> {
    let status = save_search_secrets(&backend.userdata_dir, jacred_api_key, rutracker_cookie)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Поиск",
        "ok",
        "Обновлены локальные ключи поиска",
        &format!(
            "JacRed API: {} · Cookie RuTracker: {}",
            if status.has_jacred_api_key { "задан" } else { "нет" },
            if status.has_rutracker_cookie { "задан" } else { "нет" }
        ),
        "search_keys.local.json",
        5,
        None,
    );
    Ok(status)
}

#[tauri::command]
pub async fn test_jacred_mirror(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    url: String,
    api_key: Option<String>,
) -> Result<JacRedProbeResult, String> {
    let res = probe_jacred_mirrors(&backend.http, &url, api_key.as_deref()).await;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Поиск",
        if res.ok { "ok" } else { "warn" },
        "Проверка зеркала JacRed",
        &res.message,
        "JacRed",
        res.latency_ms,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub fn load_engine_config(backend: State<'_, Arc<BackendState>>) -> EngineSettingsExt {
    load_section(&backend.userdata_dir, "engine_settings.json", "engine")
}

#[tauri::command]
pub async fn save_engine_config(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    config: EngineSettingsExt,
) -> Result<(), String> {
    let normalized = config.normalized();
    save_section(&backend.userdata_dir, "engine_settings.json", "engine", &normalized)?;
    crate::backend::matrix_lifecycle::apply_engine_lifecycle_prefs(&normalized);
    let next_url = match normalized.base.mode {
        EngineMode::Local => format!("http://127.0.0.1:{}", normalized.base.port),
        EngineMode::Remote => normalized.base.remote_url.trim().trim_end_matches('/').to_string(),
    };
    if next_url.starts_with("http://") || next_url.starts_with("https://") {
        *backend.matrix_url.write().await = next_url;
    }
    emit_activity(
        &app,
        &backend.userdata_dir,
        "MatriX",
        "ok",
        "Сохранены настройки движка",
        &format!(
            "Кеш {} МБ · Preload {}% · Соед. {} · idle_stop={}m · wake_lan={} · drop_cache={}",
            normalized.base.cache_size_mb,
            normalized.base.preload_pct,
            normalized.base.connections_limit,
            normalized.idle_autostop_mins,
            normalized.wake_on_lan_request,
            normalized.auto_drop_cache_after_stream
        ),
        "engine_settings.json",
        6,
        None,
    );
    Ok(())
}

#[tauri::command]
pub fn load_player_config(backend: State<'_, Arc<BackendState>>) -> PlayerSettingsExt {
    load_section(&backend.userdata_dir, "player_settings.json", "player")
}

#[tauri::command]
pub fn save_player_config(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    config: PlayerSettingsExt,
) -> Result<(), String> {
    save_section(&backend.userdata_dir, "player_settings.json", "player", &config)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Плеер",
        "ok",
        "Сохранены настройки плеера",
        &format!(
            "{} · рендер: {} · fallback: {}/{} · single={} · hints={}",
            if config.base.use_embedded_player { "MPV встроенный" } else { "Внешний" },
            config.base.render_mode,
            config.player_fallback_mode,
            config.builtin_player_engine,
            config.auto_pick_single_file,
            config.startup_status_hints
        ),
        "player_settings.json",
        5,
        None,
    );
    Ok(())
}

#[tauri::command]
pub async fn push_engine_settings_to_matrix(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    config: EngineSettingsExt,
) -> Result<String, String> {
    let url = backend.matrix_url.read().await.clone();
    let msg = push_matrix_settings(&backend.http, &url, &config.normalized().base).await?;
    emit_activity(&app, &backend.userdata_dir, "MatriX", "ok", "Применение настроек MatriX", &msg, &url, 40, None);
    Ok(msg)
}

#[tauri::command]
pub async fn drop_matrix_ram_cache(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<String, String> {
    let url = backend.matrix_url.read().await.clone();
    let msg = drop_matrix_cache(&backend.http, &url).await?;
    emit_activity(&app, &backend.userdata_dir, "MatriX", "ok", "Сброс кеша MatriX", &msg, &url, 25, None);
    Ok(msg)
}

#[tauri::command]
pub async fn pull_engine_settings_from_matrix(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<EngineSettingsExt, String> {
    let url = backend.matrix_url.read().await.clone();
    let mut current: EngineSettingsExt = load_section(&backend.userdata_dir, "engine_settings.json", "engine");
    current.base = fetch_matrix_settings(&backend.http, &url, current.base).await?;
    let normalized = current.normalized();
    save_section(&backend.userdata_dir, "engine_settings.json", "engine", &normalized)?;
    crate::backend::matrix_lifecycle::apply_engine_lifecycle_prefs(&normalized);
    emit_activity(
        &app,
        &backend.userdata_dir,
        "MatriX",
        "ok",
        "Настройки считаны с сервера",
        &format!("Кеш {} МБ · Preload {}% · Соед. {}", normalized.base.cache_size_mb, normalized.base.preload_pct, normalized.base.connections_limit),
        &url,
        30,
        None,
    );
    Ok(normalized)
}

#[tauri::command]
pub async fn check_matrix_latest_release(
    backend: State<'_, Arc<BackendState>>,
) -> Result<MatrixReleaseInfo, String> {
    Ok(check_mtx_release(&backend.http).await)
}

#[tauri::command]
pub fn load_downloads_config(backend: State<'_, Arc<BackendState>>) -> DownloadSettings {
    let mut cfg: DownloadSettings =
        load_section(&backend.userdata_dir, "downloads_settings.json", "downloads");
    if matches!(
        cfg.backend,
        DownloadBackendKind::Aria2 | DownloadBackendKind::Hybrid
    ) {
        cfg.backend = DownloadBackendKind::Rqbit;
    }
    cfg
}

#[tauri::command]
pub async fn save_downloads_config(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    mut config: DownloadSettings,
) -> Result<(), String> {
    if matches!(
        config.backend,
        DownloadBackendKind::Aria2 | DownloadBackendKind::Hybrid
    ) {
        config.backend = DownloadBackendKind::Rqbit;
    }
    save_section(&backend.userdata_dir, "downloads_settings.json", "downloads", &config)?;
    backend.lan_bridge.set_dlna_enabled(config.dlna_server_enabled);
    if config.lan_bridge_enabled && !backend.lan_bridge.is_running() {
        let _ = backend
            .lan_bridge
            .start(backend.matrix_url.clone(), backend.userdata_dir.clone(), config.dlna_server_enabled)
            .await;
    } else if !config.lan_bridge_enabled && backend.lan_bridge.is_running() {
        backend.lan_bridge.stop().await;
    }
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Загрузки",
        "ok",
        "Сохранены настройки загрузок и Lampa",
        &format!("Движок: {:?} · LAN-мост: :{}", config.backend, config.lan_bridge_port),
        "downloads_settings.json",
        6,
        None,
    );
    Ok(())
}
