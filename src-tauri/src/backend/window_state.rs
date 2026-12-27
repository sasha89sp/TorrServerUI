//! Portable main-window geometry persistence (`UserData/window_state.json`).
//! Remembers normal size/position + maximized state (no extra Cargo crates required).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

use serde::{Deserialize, Serialize};
#[cfg(desktop)]
use tauri::{Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const MIN_W: u32 = 480;
const MIN_H: u32 = 420;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowStateFile {
    pub remember: bool,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub maximized: bool,
    pub has_bounds: bool,
}

impl Default for WindowStateFile {
    fn default() -> Self {
        Self {
            remember: true,
            width: 1280,
            height: 800,
            x: 0,
            y: 0,
            maximized: false,
            has_bounds: false,
        }
    }
}

fn state_path(userdata_dir: &Path) -> PathBuf {
    userdata_dir.join("window_state.json")
}

pub fn load_window_state(userdata_dir: &Path) -> WindowStateFile {
    fs::read_to_string(state_path(userdata_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_window_state(userdata_dir: &Path, state: &WindowStateFile) -> Result<(), String> {
    let p = state_path(userdata_dir);
    let tmp = p.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(state).map_err(|e| format!("serialize error: {e}"))?;
    fs::write(&tmp, bytes).map_err(|e| format!("write tmp error: {e}"))?;
    if p.exists() {
        let _ = fs::remove_file(&p);
    }
    fs::rename(&tmp, &p).map_err(|e| format!("rename error: {e}"))
}

pub fn set_remember_window_state(userdata_dir: &Path, remember: bool) -> Result<bool, String> {
    let mut cur = load_window_state(userdata_dir);
    cur.remember = remember;
    save_window_state(userdata_dir, &cur)?;
    Ok(remember)
}

pub struct SplashStartupDecision {
    pub show: bool,
    pub mode: String,
    pub style: String,
    pub reason: &'static str,
}

pub fn inspect_startup_splash(userdata_dir: &Path) -> SplashStartupDecision {
    let Ok(raw) = fs::read_to_string(userdata_dir.join("design.json")) else {
        return SplashStartupDecision {
            show: true,
            mode: "tetris".to_string(),
            style: "nobg_white_x".to_string(),
            reason: "default_no_design_file",
        };
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return SplashStartupDecision {
            show: true,
            mode: "tetris".to_string(),
            style: "nobg_white_x".to_string(),
            reason: "default_invalid_json",
        };
    };
    let mode = val
        .get("icon_system")
        .and_then(|i| i.get("splash"))
        .and_then(|s| s.get("mode"))
        .and_then(|v| v.as_str())
        .unwrap_or("tetris")
        .to_string();
    let style = val
        .get("icon_system")
        .and_then(|i| i.get("splash"))
        .and_then(|s| s.get("style"))
        .and_then(|v| v.as_str())
        .unwrap_or("nobg_white_x")
        .to_string();
    if val
        .get("decorators")
        .and_then(|d| d.get("motion_level"))
        .and_then(|v| v.as_str())
        == Some("off")
    {
        return SplashStartupDecision {
            show: false,
            mode,
            style,
            reason: "motion_level=off",
        };
    }
    if val
        .get("icon_system")
        .and_then(|i| i.get("enabled"))
        .and_then(|v| v.as_bool())
        == Some(false)
    {
        return SplashStartupDecision {
            show: false,
            mode,
            style,
            reason: "icon_system.enabled=false",
        };
    }
    if mode == "off" {
        return SplashStartupDecision {
            show: false,
            mode,
            style,
            reason: "splash.mode=off",
        };
    }
    SplashStartupDecision {
        show: true,
        mode,
        style,
        reason: "enabled",
    }
}

pub fn should_show_startup_splash(userdata_dir: &Path) -> bool {
    inspect_startup_splash(userdata_dir).show
}

#[cfg(desktop)]
fn is_rect_visible_on_any_monitor(win: &WebviewWindow, x: i32, y: i32, w: u32, h: u32) -> bool {
    let Ok(monitors) = win.available_monitors() else {
        return false;
    };
    let cx = x.saturating_add((w / 2) as i32);
    let cy = y.saturating_add((h.min(120) / 2) as i32);
    monitors.iter().any(|m| {
        let mp = m.position();
        let ms = m.size();
        cx >= mp.x && cx < mp.x + ms.width as i32 && cy >= mp.y && cy < mp.y + ms.height as i32
    })
}

#[cfg(desktop)]
pub fn apply_window_bounds(win: &WebviewWindow, userdata_dir: &Path) {
    let st = load_window_state(userdata_dir);
    if !st.remember {
        return;
    }
    if st.has_bounds && st.width >= MIN_W && st.height >= MIN_H {
        if is_rect_visible_on_any_monitor(win, st.x, st.y, st.width, st.height) {
            let _ = win.set_size(PhysicalSize::new(st.width, st.height));
            let _ = win.set_position(PhysicalPosition::new(st.x, st.y));
        } else {
            let _ = win.set_size(PhysicalSize::new(st.width, st.height));
            let _ = win.center();
        }
    }
}

#[cfg(desktop)]
pub fn apply_window_maximize_if_needed(win: &WebviewWindow, userdata_dir: &Path) {
    let st = load_window_state(userdata_dir);
    if st.remember && st.maximized {
        let _ = win.maximize();
    }
}

#[cfg(desktop)]
pub fn apply_window_state(win: &WebviewWindow, userdata_dir: &Path) {
    apply_window_bounds(win, userdata_dir);
    apply_window_maximize_if_needed(win, userdata_dir);
}

static SPLASH_START_INSTANT: OnceLock<Instant> = OnceLock::new();
static SPLASH_TRANSITION_LOGGED: AtomicBool = AtomicBool::new(false);

pub fn mark_splash_transition_done(app: &tauri::AppHandle, userdata_dir: &Path, trigger: &str) {
    if SPLASH_TRANSITION_LOGGED.swap(true, Ordering::SeqCst) {
        return;
    }
    let elapsed_ms = SPLASH_START_INSTANT
        .get()
        .map(|t| t.elapsed().as_millis() as u64)
        .unwrap_or(0);
    let decision = inspect_startup_splash(userdata_dir);
    crate::backend::activity::emit_activity_detailed(
        app,
        userdata_dir,
        "Заставка",
        if trigger == "WatchdogTimeout" && decision.show {
            "warn"
        } else {
            "ok"
        },
        "Главное окно показано",
        &format!(
            "Переход к главному окну через {elapsed_ms} мс ({trigger}, splash_show={}, mode={})",
            decision.show, decision.mode
        ),
        "StartupSplash",
        elapsed_ms,
        None,
        Some(format!(
            "trigger={trigger} · splash_show={} · mode={} · reason={}",
            decision.show, decision.mode, decision.reason
        )),
        None,
    );
}

#[cfg(desktop)]
pub fn setup_startup_windows(app: &tauri::AppHandle, userdata_dir: &Path, started_minimized: bool) {
    let _ = SPLASH_START_INSTANT.set(Instant::now());
    if let Some(main_win) = app.get_webview_window("main") {
        apply_window_bounds(&main_win, userdata_dir);
    }
    if started_minimized {
        crate::backend::activity::emit_activity(
            app,
            userdata_dir,
            "Заставка",
            "ok",
            "Заставка пропущена при старте",
            "Запуск в свёрнутом режиме (--minimized / трей)",
            "StartupSplash",
            0,
            None,
        );
        return;
    }
    let decision = inspect_startup_splash(userdata_dir);
    let show_splash = decision.show;
    let mut splash_created = false;
    if show_splash && app.get_webview_window("splash").is_none() {
        splash_created = WebviewWindowBuilder::new(
            app,
            "splash",
            WebviewUrl::App("index.html?splash=1".into()),
        )
        .title("AsrX")
        .inner_size(240.0, 240.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .skip_taskbar(true)
        .resizable(false)
        .always_on_top(true)
        .center()
        .visible(true)
        .build()
        .is_ok();
    }
    if show_splash {
        crate::backend::activity::emit_activity_detailed(
            app,
            userdata_dir,
            "Заставка",
            if splash_created { "ok" } else { "warn" },
            "Заставка запуска (Splash)",
            &format!(
                "Бесрамочное окно splash={} · mode={} · style={}",
                splash_created, decision.mode, decision.style
            ),
            "StartupSplash",
            0,
            None,
            Some(format!(
                "created={splash_created} · mode={} · style={} · reason={} · watchdog=4500ms",
                decision.mode, decision.style, decision.reason
            )),
            None,
        );
    } else {
        crate::backend::activity::emit_activity_detailed(
            app,
            userdata_dir,
            "Заставка",
            "ok",
            "Заставка отключена (мгновенный старт)",
            &format!("Окно splash не создавалось ({})", decision.reason),
            "StartupSplash",
            0,
            None,
            Some(format!(
                "created=false · mode={} · reason={} · main_watchdog=2200ms",
                decision.mode, decision.reason
            )),
            None,
        );
    }
    let app_handle = app.clone();
    let ud = userdata_dir.to_path_buf();
    let timeout_ms = if show_splash { 4500 } else { 2200 };
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(timeout_ms)).await;
        if let Some(main_win) = app_handle.get_webview_window("main") {
            if !main_win.is_visible().unwrap_or(false) {
                apply_window_maximize_if_needed(&main_win, &ud);
                let _ = main_win.show();
                let _ = main_win.unminimize();
                let _ = main_win.set_focus();
                mark_splash_transition_done(&app_handle, &ud, "WatchdogTimeout");
            }
        }
        if let Some(splash_win) = app_handle.get_webview_window("splash") {
            let _ = splash_win.close();
        }
    });
}

#[cfg(desktop)]
pub fn capture_and_save_window_state(win: &WebviewWindow, userdata_dir: &Path) {
    let mut cur = load_window_state(userdata_dir);
    if !cur.remember {
        return;
    }
    if win.is_minimized().unwrap_or(false) {
        return;
    }
    let is_max = win.is_maximized().unwrap_or(false);
    if is_max {
        cur.maximized = true;
    } else {
        cur.maximized = false;
        if let Ok(sz) = win.inner_size() {
            if sz.width >= MIN_W && sz.height >= MIN_H {
                cur.width = sz.width;
                cur.height = sz.height;
                cur.has_bounds = true;
            }
        }
        if let Ok(pos) = win.outer_position() {
            cur.x = pos.x;
            cur.y = pos.y;
        }
    }
    let _ = save_window_state(userdata_dir, &cur);
}

#[cfg(desktop)]
static WIN_SAVE_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(desktop)]
pub fn schedule_save_window_state(app: tauri::AppHandle, userdata_dir: PathBuf) {
    use std::sync::atomic::Ordering;
    use tauri::Manager;
    let gen = WIN_SAVE_GEN.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        if WIN_SAVE_GEN.load(Ordering::SeqCst) != gen {
            return;
        }
        if let Some(w) = app.get_webview_window("main") {
            capture_and_save_window_state(&w, &userdata_dir);
        }
    });
}

#[cfg(not(desktop))]
pub fn apply_window_state(_win: &(), _userdata_dir: &Path) {}

#[cfg(not(desktop))]
pub fn capture_and_save_window_state(_win: &(), _userdata_dir: &Path) {}
