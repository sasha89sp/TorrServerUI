//! Portable main-window geometry persistence (`UserData/window_state.json`).
//! Remembers normal size/position + maximized state (no extra Cargo crates required).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
#[cfg(desktop)]
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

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
pub fn apply_window_state(win: &WebviewWindow, userdata_dir: &Path) {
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
    if st.maximized {
        let _ = win.maximize();
    }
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
