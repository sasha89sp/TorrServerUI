//! Tauri v2 IPC commands for AsrX Stage 1.
//! All disk I/O uses atomic temp-file writes inside the resolved portable `UserData/` folder.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Manager, State, Url, WebviewUrl, WebviewWindowBuilder};
use torrserver_core::design_config::DesignConfig;
use torrserver_core::layout_config::LayoutConfig;
use torrserver_core::settings::AppSettings;
use torrserver_core::settings_split::{settings_from_json_compat, settings_to_split_json};

use crate::platform::os_icon::apply_window_and_tray_icon;
use crate::ui::asrx_icon_engine::{parse_icon_style, render_cached_icon};
use crate::AppState;

const RUTRACKER_AUTH_LABEL: &str = "rutracker-auth";
const RUTRACKER_LOGIN_URL: &str = "https://rutracker.org/forum/login.php";

#[derive(Debug, Clone, Serialize)]
pub struct RuntimeInfo {
    pub is_tauri: bool,
    pub os: String,
    pub arch: String,
    pub version: String,
    pub userdata_path: String,
    pub portable_mode: bool,
}

fn atomic_write_json(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Cannot create directory {}: {err}", parent.display()))?;
    }
    let tmp_path = path.with_extension("json.tmp");
    let encoded = serde_json::to_string_pretty(value)
        .map_err(|err| format!("JSON serialization error: {err}"))?;
    fs::write(&tmp_path, encoded.as_bytes())
        .map_err(|err| format!("Failed writing temp file {}: {err}", tmp_path.display()))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp_path, path)
        .map_err(|err| format!("Failed finalizing {}: {err}", path.display()))
}

fn read_json_or_default(path: &Path, fallback: Value) -> Result<Value, String> {
    if !path.exists() {
        return Ok(fallback);
    }
    let raw = fs::read_to_string(path)
        .map_err(|err| format!("Failed reading {}: {err}", path.display()))?;
    serde_json::from_str(&raw)
        .map_err(|err| format!("Invalid JSON in {}: {err}", path.display()))
}

fn userdata_file(state: &AppState, name: &str) -> PathBuf {
    state.userdata_dir.join(name)
}

#[tauri::command]
pub fn get_runtime_info(state: State<'_, AppState>) -> RuntimeInfo {
    RuntimeInfo {
        is_tauri: true,
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        userdata_path: state.userdata_dir.to_string_lossy().to_string(),
        portable_mode: state.portable_mode,
    }
}

#[tauri::command]
pub async fn load_design_config(state: State<'_, AppState>) -> Result<Value, String> {
    let path = userdata_file(&state, "design.json");
    let fallback = serde_json::to_value(DesignConfig::default())
        .map_err(|err| format!("Default design serialization error: {err}"))?;
    tokio::task::spawn_blocking(move || read_json_or_default(&path, fallback))
        .await
        .map_err(|err| format!("Task join error: {err}"))?
}

#[tauri::command]
pub async fn save_design_config(
    state: State<'_, AppState>,
    design: Value,
) -> Result<(), String> {
    if !design.is_object() {
        return Err("design payload must be a JSON object".to_string());
    }
    let path = userdata_file(&state, "design.json");
    tokio::task::spawn_blocking(move || atomic_write_json(&path, &design))
        .await
        .map_err(|err| format!("Task join error: {err}"))?
}

#[tauri::command]
pub async fn load_layout_config(state: State<'_, AppState>) -> Result<Value, String> {
    let path = userdata_file(&state, "layout.json");
    let fallback = serde_json::to_value(LayoutConfig::default())
        .map_err(|err| format!("Default layout serialization error: {err}"))?;
    tokio::task::spawn_blocking(move || read_json_or_default(&path, fallback))
        .await
        .map_err(|err| format!("Task join error: {err}"))?
}

#[tauri::command]
pub async fn save_layout_config(
    state: State<'_, AppState>,
    layout: Value,
) -> Result<(), String> {
    if !layout.is_object() {
        return Err("layout payload must be a JSON object".to_string());
    }
    let path = userdata_file(&state, "layout.json");
    tokio::task::spawn_blocking(move || atomic_write_json(&path, &layout))
        .await
        .map_err(|err| format!("Task join error: {err}"))?
}

#[tauri::command]
pub async fn load_settings_split(state: State<'_, AppState>) -> Result<Value, String> {
    let path = userdata_file(&state, "settings.json");
    let fallback = settings_to_split_json(&AppSettings::default())
        .map_err(|err| format!("Default settings serialization error: {err}"))?;
    tokio::task::spawn_blocking(move || {
        let raw = read_json_or_default(&path, fallback)?;
        if raw.get("portable").is_some() || raw.get("device_local").is_some() {
            return Ok(raw);
        }
        let parsed = settings_from_json_compat(raw)
            .map_err(|err| format!("Settings compatibility migration failed: {err}"))?;
        settings_to_split_json(&parsed)
            .map_err(|err| format!("Split settings serialization error: {err}"))
    })
    .await
    .map_err(|err| format!("Task join error: {err}"))?
}

#[tauri::command]
pub async fn save_settings_split(
    state: State<'_, AppState>,
    settings: Value,
) -> Result<(), String> {
    if !settings.is_object() {
        return Err("settings payload must be a JSON object".to_string());
    }
    let path = userdata_file(&state, "settings.json");
    tokio::task::spawn_blocking(move || atomic_write_json(&path, &settings))
        .await
        .map_err(|err| format!("Task join error: {err}"))?
}

#[tauri::command]
pub fn apply_os_icon(
    app: AppHandle,
    taskbar_style: String,
    tray_style: String,
    grid_size: u16,
    seam_opacity_pct: u8,
) -> Result<(), String> {
    let tb_style = parse_icon_style(&taskbar_style);
    let tr_style = parse_icon_style(&tray_style);
    let tb_rgba = render_cached_icon(64, tb_style, grid_size, seam_opacity_pct);
    let tr_rgba = render_cached_icon(32, tr_style, grid_size, seam_opacity_pct);
    apply_window_and_tray_icon(&app, &tb_rgba, 64, &tr_rgba, 32)
}

#[tauri::command]
pub async fn open_rutracker_auth_window(app: AppHandle) -> Result<(), String> {
    if let Some(existing) = app.get_webview_window(RUTRACKER_AUTH_LABEL) {
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }
    let url = Url::parse(RUTRACKER_LOGIN_URL)
        .map_err(|err| format!("Invalid RuTracker URL: {err}"))?;
    WebviewWindowBuilder::new(&app, RUTRACKER_AUTH_LABEL, WebviewUrl::External(url))
        .title("RuTracker — Авторизация (AsrX)")
        .inner_size(1024.0, 740.0)
        .resizable(true)
        .center()
        .build()
        .map_err(|err| format!("Failed to open RuTracker auth window: {err}"))?;
    Ok(())
}

#[tauri::command]
pub async fn load_table_tabs(state: State<'_, AppState>) -> Result<Value, String> {
    let path = userdata_file(&state, "table_v2_tabs.json");
    let fallback = Value::Null;
    tokio::task::spawn_blocking(move || read_json_or_default(&path, fallback))
        .await
        .map_err(|err| format!("Task join error: {err}"))?
}

#[tauri::command]
pub async fn save_table_tabs(
    state: State<'_, AppState>,
    store: Value,
) -> Result<(), String> {
    if !store.is_object() {
        return Err("table tabs store must be a JSON object".to_string());
    }
    let path = userdata_file(&state, "table_v2_tabs.json");
    tokio::task::spawn_blocking(move || atomic_write_json(&path, &store))
        .await
        .map_err(|err| format!("Task join error: {err}"))?
}

#[tauri::command]
pub async fn load_header_config(state: State<'_, AppState>) -> Result<Value, String> {
    let path = userdata_file(&state, "header_config.json");
    let fallback = Value::Null;
    tokio::task::spawn_blocking(move || read_json_or_default(&path, fallback))
        .await
        .map_err(|err| format!("Task join error: {err}"))?
}

#[tauri::command]
pub async fn save_header_config(
    state: State<'_, AppState>,
    config: Value,
) -> Result<(), String> {
    if !config.is_object() {
        return Err("header config must be a JSON object".to_string());
    }
    let path = userdata_file(&state, "header_config.json");
    tokio::task::spawn_blocking(move || atomic_write_json(&path, &config))
        .await
        .map_err(|err| format!("Task join error: {err}"))?
}
