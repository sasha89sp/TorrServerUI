//! Tauri v2 IPC commands for AsrX Stage 1.
//! All disk I/O uses atomic temp-file writes inside the resolved portable `UserData/` folder.

use std::fs;
use std::path::{Path, PathBuf};

use std::sync::atomic::Ordering;
use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};
#[cfg(desktop)]
use tauri::{Url, WebviewUrl, WebviewWindowBuilder};
use torrserver_core::settings_split::{settings_from_json_compat, settings_to_split_json};

use crate::backend::BackendState;
use crate::platform::os_icon::apply_window_and_tray_icon;
use crate::ui::asrx_icon_engine::{parse_icon_style, render_cached_icon};
use crate::AppState;

#[cfg(desktop)]
const RUTRACKER_AUTH_LABEL: &str = "rutracker-auth";
#[cfg(desktop)]
const IN_APP_BROWSER_LABEL: &str = "asrx-browser";
const RUTRACKER_LOGIN_URL: &str = "https://rutracker.org/forum/login.php";

#[derive(Debug, Clone, Serialize)]
pub struct RuntimeInfo {
    pub is_tauri: bool,
    pub os: String,
    pub arch: String,
    pub version: String,
    pub build_number: Option<u64>,
    pub userdata_path: String,
    pub portable_mode: bool,
    pub started_minimized: bool,
    pub db_in_memory: bool,
    pub db_error: Option<String>,
    pub db_path: String,
    pub engines_booted: bool,
    pub matrix_expected_at_boot: bool,
}

fn atomic_write_json(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Cannot create directory {}: {err}", parent.display()))?;
    }
    static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("config.json");
    let tmp_path = path.with_file_name(format!(".{file_name}.{}.{seq}.tmp", std::process::id()));
    let encoded = serde_json::to_string_pretty(value)
        .map_err(|err| format!("JSON serialization error: {err}"))?;
    fs::write(&tmp_path, encoded.as_bytes())
        .map_err(|err| format!("Failed writing temp file {}: {err}", tmp_path.display()))?;
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed finalizing {}: {err}", path.display()));
    }
    Ok(())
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
pub fn get_runtime_info(
    state: State<'_, AppState>,
    backend: State<'_, Arc<BackendState>>,
) -> RuntimeInfo {
    let (db_in_memory, db_error) = backend.db.storage_status();
    let db_path = backend
        .userdata_dir
        .join("app_data.db")
        .to_string_lossy()
        .to_string();
    let engines_booted = backend.engines_booted.load(Ordering::Acquire);
    let matrix_expected_at_boot = if backend.matrix_skipped_at_boot.load(Ordering::Acquire) {
        false
    } else if backend.process_mgr.is_running("matrix") {
        true
    } else {
        let restore_mode = crate::backend::engine_restore::load_engine_restore_mode(&backend.userdata_dir);
        if restore_mode == crate::backend::engine_restore::ENGINE_RESTORE_MODE_LAST {
            crate::backend::engine_restore::load_running_engines_snapshot(&backend.userdata_dir)
                .map(|s| s.engines.iter().any(|e| e == "matrix"))
                .unwrap_or(true)
        } else {
            true
        }
    };
    RuntimeInfo {
        is_tauri: true,
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        build_number: crate::backend::updater::current_build_number(),
        userdata_path: state.userdata_dir.to_string_lossy().to_string(),
        portable_mode: state.portable_mode,
        started_minimized: state.started_minimized,
        db_in_memory,
        db_error,
        db_path,
        engines_booted,
        matrix_expected_at_boot,
    }
}

#[tauri::command]
pub async fn load_design_config(state: State<'_, AppState>) -> Result<Value, String> {
    let path = userdata_file(&state, "design.json");
    tokio::task::spawn_blocking(move || read_json_or_default(&path, Value::Null))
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
    tokio::task::spawn_blocking(move || read_json_or_default(&path, Value::Null))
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
    tokio::task::spawn_blocking(move || {
        let raw = read_json_or_default(&path, Value::Null)?;
        if raw.is_null() || raw.get("portable").is_some() || raw.get("device_local").is_some() {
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
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Value,
) -> Result<(), String> {
    if !settings.is_object() {
        return Err("settings payload must be a JSON object".to_string());
    }
    let sleep_enabled = settings
        .get("portable")
        .and_then(|p| p.get("webview_sleep_on_minimize"))
        .and_then(|v| v.as_bool())
        .or_else(|| {
            settings
                .get("webview_sleep_on_minimize")
                .and_then(|v| v.as_bool())
        })
        .unwrap_or(true);
    let userdata_dir = state.userdata_dir.clone();
    let path = userdata_file(&state, "settings.json");
    tokio::task::spawn_blocking(move || atomic_write_json(&path, &settings))
        .await
        .map_err(|err| format!("Task join error: {err}"))??;
    crate::backend::webview_suspend::set_enabled(&app, &userdata_dir, sleep_enabled);
    Ok(())
}

#[tauri::command]
pub fn set_webview_audio_active(app: AppHandle, state: State<'_, AppState>, active: bool) {
    crate::backend::webview_suspend::set_audio_active(&app, &state.userdata_dir, active);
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

#[cfg(desktop)]
fn build_browser_window_safe(
    app: &AppHandle,
    userdata_dir: &std::path::Path,
    label: &str,
    title: &str,
    url: Url,
    libreget_port: u16,
    px_mode: &str,
    px_opt: Option<&str>,
    px_label: &str,
) -> Result<(), String> {
    let route_slug: String = px_label
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect::<String>()
        .split('_')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    let profile_dir = userdata_dir.join(format!("WebView2Browser_{route_slug}"));
    let _ = std::fs::create_dir_all(&profile_dir);
    let alt_profile_dir = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("AsrX")
        .join(format!("WebView2Browser_{route_slug}"));
    let proxied_script = crate::backend::browser_bar::build_browser_toolbar_script(libreget_port, px_mode, px_label);
    let try_build = |use_dir: Option<std::path::PathBuf>, use_px: Option<&str>, script_str: &str| -> Result<(), String> {
        let app_c = app.clone();
        let nav_app = app.clone();
        let nav_ud = userdata_dir.to_path_buf();
        let lbl = label.to_string();
        let lbl_nav = lbl.clone();
        let ttl = title.to_string();
        let url_c = url.clone();
        let px_owned = use_px.map(|s| s.to_string());
        let scr_owned = script_str.to_string();
        let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
        app.run_on_main_thread(move || {
            let mut b = WebviewWindowBuilder::new(&app_c, &lbl, WebviewUrl::External(url_c))
                .title(&ttl)
                .inner_size(1180.0, 760.0)
                .resizable(true)
                .center()
                .initialization_script(&scr_owned)
                .on_navigation(move |u| crate::backend::browser_bar::handle_browser_nav_action(&nav_app, &lbl_nav, &nav_ud, u));
            if let Some(dir) = use_dir {
                let _ = std::fs::create_dir_all(&dir);
                b = b.data_directory(dir);
            }
            if let Some(p) = px_owned.as_deref().and_then(|s| Url::parse(s).ok()) {
                b = b.proxy_url(p);
            }
            let _ = tx.send(b.build().map(|_| ()).map_err(|e| e.to_string()));
        })
        .map_err(|e| format!("run_on_main_thread: {e}"))?;
        rx.recv_timeout(std::time::Duration::from_secs(12))
            .map_err(|_| "WebView2 init timeout (12s)".to_string())?
    };
    let log = |lvl: &str, ttl: &str, msg: &str| {
        crate::backend::activity::emit_activity(app, userdata_dir, "Браузер", lvl, ttl, msg, "BrowserProxy", 0, None);
    };
    match try_build(Some(profile_dir.clone()), px_opt, &proxied_script) {
        Ok(()) => {
            crate::backend::browser_bar::set_browser_direct_fallback(false);
            log("ok", "Открыт встроенный браузер", &format!("Маршрут: {px_label} (профиль WebView2Browser_{route_slug})"));
            Ok(())
        }
        Err(e1) => {
            log("warn", "Откат профиля WebView2 браузера", &format!("{px_label} ({}): {e1}", profile_dir.display()));
            if px_opt.is_some() {
                match try_build(Some(alt_profile_dir.clone()), px_opt, &proxied_script) {
                    Ok(()) => {
                        crate::backend::browser_bar::set_browser_direct_fallback(false);
                        log("ok", "Открыт встроенный браузер", &format!("Маршрут: {px_label} (ASCII-профиль {})", alt_profile_dir.display()));
                        return Ok(());
                    }
                    Err(e2) => {
                        let direct_script = crate::backend::browser_bar::build_browser_toolbar_script(
                            libreget_port,
                            "direct",
                            "Прямое (без VPN)",
                        );
                        let res = try_build(None, None, &direct_script);
                        if res.is_ok() {
                            crate::backend::browser_bar::set_browser_direct_fallback(true);
                            let warn_msg = format!("Браузер открыт напрямую (без {px_label}) из-за ограничения WebView2: main={e1} | alt={e2}");
                            log("warn", "Открыт встроенный браузер (Direct, без VPN)", &warn_msg);
                            let _ = app.emit("asrx://browser-proxy-fallback", serde_json::json!({
                                "intended": px_label,
                                "reason": format!("{e2}"),
                                "message": format!("Встроенный браузер открыт напрямую (без {px_label})"),
                            }));
                        }
                        return res.map_err(|e3| format!("Не удалось открыть встроенный браузер: {e3}"));
                    }
                }
            }
            match try_build(None, None, &proxied_script) {
                Ok(()) => {
                    crate::backend::browser_bar::set_browser_direct_fallback(false);
                    log("ok", "Открыт встроенный браузер", &format!("Маршрут: {px_label} (общий профиль)"));
                    Ok(())
                }
                Err(e2) => Err(format!("Не удалось открыть встроенный браузер: {e2}")),
            }
        }
    }
}

#[cfg(not(desktop))]
fn open_android_browser(app: &AppHandle, backend: &BackendState, url: &str, title: &str) -> Result<(), String> {
    let port = crate::backend::libreget_types::load_libreget_config(&backend.userdata_dir).bridge_port;
    let (px_opt, _, px_label) = crate::backend::vpn_split::resolve_browser_proxy(&backend.userdata_dir);
    crate::platform::android_bridge::open_webview_browser(url, title, px_opt.as_deref(), port, &backend.userdata_dir)?;
    crate::backend::activity::emit_activity(app, &backend.userdata_dir, "Браузер", "ok", "Открыт встроенный браузер (Android)", &format!("{title} · маршрут: {px_label}"), "Android WebView", 0, None);
    Ok(())
}

#[tauri::command]
pub async fn open_rutracker_auth_window(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<(), String> {
    #[cfg(not(desktop))]
    {
        return open_android_browser(&app, &backend, RUTRACKER_LOGIN_URL, "RuTracker — Вход (AWG/Tor)");
    }
    #[cfg(desktop)]
    {
        let port = crate::backend::libreget_types::load_libreget_config(&backend.userdata_dir).bridge_port;
        let (px_opt, px_mode, px_label) = crate::backend::vpn_split::resolve_browser_proxy(&backend.userdata_dir);
        let script = crate::backend::browser_bar::build_browser_toolbar_script(port, px_mode, &px_label);
        if let Some(existing) = app.get_webview_window(RUTRACKER_AUTH_LABEL) {
            let _ = existing.show();
            let _ = existing.unminimize();
            let _ = existing.set_focus();
            let _ = existing.eval(&script);
            return Ok(());
        }
        let url = Url::parse(RUTRACKER_LOGIN_URL)
            .map_err(|err| format!("Invalid RuTracker URL: {err}"))?;
        build_browser_window_safe(&app, &backend.userdata_dir, RUTRACKER_AUTH_LABEL, "Браузер AsrX (AWG/Tor)", url, port, px_mode, px_opt.as_deref(), &px_label)
    }
}

#[cfg(desktop)]
fn build_libreget_browser_script(port: u16) -> String {
    format!(
        r#"(function(){{
  if (window.__ASRX_LIBREGET_INIT__) return;
  window.__ASRX_LIBREGET_INIT__ = true;
  const API = 'http://127.0.0.1:{port}';
  function mountBar() {{
    if (!document.body || document.getElementById('__asrx_lg_pill')) return;
    const host = document.createElement('div');
    host.id = '__asrx_lg_pill';
    host.style.cssText = 'position:fixed;right:14px;bottom:14px;z-index:2147483647;display:flex;align-items:center;gap:6px;padding:6px 10px;border-radius:999px;background:rgba(19,21,26,0.92);border:1px solid rgba(34,211,238,0.55);color:#e6eaf0;font:600 12px/1.2 system-ui,sans-serif;box-shadow:0 8px 24px rgba(0,0,0,0.45);backdrop-filter:blur(8px);';
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.textContent = '⬇ В LibreGet';
    btn.style.cssText = 'border:none;background:transparent;color:#22d3ee;font:inherit;cursor:pointer;padding:2px 4px;';
    const closeBtn = document.createElement('button');
    closeBtn.type = 'button';
    closeBtn.textContent = '×';
    closeBtn.style.cssText = 'border:none;background:transparent;color:#949ba8;font:700 14px/1 system-ui;cursor:pointer;padding:0 3px;';
    closeBtn.onclick = () => host.remove();
    btn.onclick = async () => {{
      const prevTxt = btn.textContent;
      btn.textContent = 'Отправка…';
      let streamUrl = '';
      try {{
        const vid = document.querySelector('video[src],video source[src]');
        if (vid && vid.src && vid.src.startsWith('http')) streamUrl = vid.src;
        if (!streamUrl && window.performance && performance.getEntriesByType) {{
          const res = performance.getEntriesByType('resource').map(e => e.name).reverse();
          const hit = res.find(u => /\.(m3u8|mpd)(\?|$)/i.test(u));
          if (hit) streamUrl = hit;
        }}
      }} catch {{}}
      try {{
        const resp = await fetch(API + '/api/download', {{
          method: 'POST',
          headers: {{ 'Content-Type': 'application/json' }},
          body: JSON.stringify({{
            url: location.href,
            stream_url: streamUrl || undefined,
            title: document.title || '',
            referer: location.href,
            cookies: document.cookie || ''
          }})
        }});
        if (resp.ok) {{
          btn.textContent = '✓ Добавлено';
        }} else {{
          btn.textContent = 'Ошибка';
        }}
      }} catch {{
        try {{ await navigator.clipboard.writeText(streamUrl || location.href); }} catch {{}}
        btn.textContent = 'URL скопирован (CSP)';
      }}
      setTimeout(() => {{ btn.textContent = prevTxt; }}, 2400);
    }};
    host.appendChild(btn);
    host.appendChild(closeBtn);
    document.body.appendChild(host);
  }}
  if (document.readyState === 'loading') {{
    document.addEventListener('DOMContentLoaded', mountBar);
  }} else {{
    mountBar();
  }}
}})();"#
    )
}

#[tauri::command]
pub async fn open_in_app_browser(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    url: String,
    title: Option<String>,
) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err("Разрешены только http:// и https:// ссылки".to_string());
    }
    #[cfg(not(desktop))]
    {
        let win_title = title.as_deref().map(str::trim).filter(|t| !t.is_empty()).unwrap_or("Браузер AsrX");
        return open_android_browser(&app, &backend, trimmed, win_title);
    }
    #[cfg(desktop)]
    {
        let parsed = Url::parse(trimmed)
            .map_err(|err| format!("Некорректный URL для встроенного браузера: {err}"))?;
        let win_title = title
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "Браузер AsrX".to_string());
        let port = crate::backend::libreget_types::load_libreget_config(&backend.userdata_dir).bridge_port;
        let (px_opt, px_mode, px_label) = crate::backend::vpn_split::resolve_browser_proxy(&backend.userdata_dir);
        let script = crate::backend::browser_bar::build_browser_toolbar_script(port, px_mode, &px_label);
        if let Some(existing) = app.get_webview_window(IN_APP_BROWSER_LABEL) {
            let _ = existing.navigate(parsed);
            let _ = existing.set_title(&win_title);
            let _ = existing.show();
            let _ = existing.unminimize();
            let _ = existing.set_focus();
            let _ = existing.eval(&script);
            return Ok(());
        }
        build_browser_window_safe(&app, &backend.userdata_dir, IN_APP_BROWSER_LABEL, &win_title, parsed, port, px_mode, px_opt.as_deref(), &px_label)
    }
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

#[tauri::command]
pub fn get_boot_progress(state: State<'_, AppState>) -> u8 {
    state.boot_progress.load(Ordering::Relaxed)
}

#[tauri::command]
pub fn report_boot_progress(app: AppHandle, state: State<'_, AppState>, progress: u8) {
    let clamped = progress.min(100);
    let prev = state.boot_progress.load(Ordering::Relaxed);
    if clamped > prev {
        state.boot_progress.store(clamped, Ordering::Relaxed);
    }
    let _ = app.emit("asrx://boot-progress", clamped);
}

#[tauri::command]
pub fn finish_splash_transition(app: AppHandle, state: State<'_, AppState>) {
    state.boot_progress.store(100, Ordering::Relaxed);
    if !state.started_minimized {
        if let Some(main_win) = app.get_webview_window("main") {
            #[cfg(desktop)]
            if !main_win.is_visible().unwrap_or(false) {
                crate::backend::window_state::apply_window_maximize_if_needed(
                    &main_win,
                    &state.userdata_dir,
                );
            }
            let _ = main_win.show();
            #[cfg(desktop)]
            let _ = main_win.unminimize();
            let _ = main_win.set_focus();
            crate::backend::window_state::mark_splash_transition_done(
                &app,
                &state.userdata_dir,
                "Stage1Ready",
            );
        }
    }
    if let Some(splash_win) = app.get_webview_window("splash") {
        let _ = splash_win.close();
    }
}
