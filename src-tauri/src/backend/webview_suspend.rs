//! Automatic WebView2 sleep & RAM working-set trimming when main window is
//! minimized to the taskbar or hidden to the system tray (default: enabled).
//! Protects active built-in WebAudio (`Hum` / `Музыка` / `LibreGet`) playback
//! from visual/DOM freezing while still allowing safe working-set trimming.

use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};

use crate::backend::BackendState;

#[cfg(desktop)]
const SLEEP_DELAY_SECS: u64 = 20;

#[derive(Debug)]
struct SleepRuntime {
    enabled: bool,
    audio_active: bool,
    hidden_since: Option<Instant>,
    hidden_kind: &'static str,
    sleeping: bool,
    slept_at: Option<Instant>,
    trimmed_for_audio: bool,
}

impl Default for SleepRuntime {
    fn default() -> Self {
        Self {
            enabled: true,
            audio_active: false,
            hidden_since: None,
            hidden_kind: "tray",
            sleeping: false,
            slept_at: None,
            trimmed_for_audio: false,
        }
    }
}

static RUNTIME: OnceLock<Mutex<SleepRuntime>> = OnceLock::new();

fn runtime() -> &'static Mutex<SleepRuntime> {
    RUNTIME.get_or_init(|| Mutex::new(SleepRuntime::default()))
}

#[cfg(desktop)]
#[derive(Debug, Clone, Copy, Default)]
struct TrimStats {
    procs_trimmed: usize,
    webview_procs: usize,
    before_mb: f64,
    after_mb: f64,
}

#[cfg(desktop)]
impl TrimStats {
    fn freed_mb(&self) -> f64 {
        let delta = self.before_mb - self.after_mb;
        if delta > 0.0 {
            (delta * 10.0).round() / 10.0
        } else {
            0.0
        }
    }
}

#[cfg(target_os = "windows")]
fn bytes_to_mb(bytes: u64) -> f64 {
    ((bytes as f64) / (1024.0 * 1024.0) * 10.0).round() / 10.0
}

#[cfg(target_os = "windows")]
fn trim_webview2_working_set() -> TrimStats {
    use std::collections::{HashMap, HashSet, VecDeque};
    use windows_sys::Win32::Foundation::{CloseHandle, FALSE, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        K32EmptyWorkingSet, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
    };

    unsafe fn query_ws_bytes(handle: HANDLE) -> u64 {
        let mut pmc: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        if K32GetProcessMemoryInfo(handle, &mut pmc as *mut _ as *mut _, pmc.cb) != 0 {
            pmc.WorkingSetSize as u64
        } else {
            0
        }
    }

    let my_pid = std::process::id();
    let mut children: HashMap<u32, Vec<(u32, String)>> = HashMap::new();

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap != INVALID_HANDLE_VALUE {
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    let nul = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let exe_low = String::from_utf16_lossy(&entry.szExeFile[..nul])
                        .to_ascii_lowercase();
                    children
                        .entry(entry.th32ParentProcessID)
                        .or_default()
                        .push((entry.th32ProcessID, exe_low));
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
    }

    let mut visited = HashSet::new();
    visited.insert(my_pid);
    let mut queue = VecDeque::new();
    queue.push_back((my_pid, 0usize));
    let mut webview_pids = Vec::new();

    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= 6 {
            continue;
        }
        if let Some(kids) = children.get(&cur) {
            for (kid_pid, exe_low) in kids {
                if visited.insert(*kid_pid) {
                    if exe_low.contains("webview") {
                        webview_pids.push(*kid_pid);
                    }
                    queue.push_back((*kid_pid, depth + 1));
                }
            }
        }
    }

    let mut before_bytes: u64 = 0;
    let mut after_bytes: u64 = 0;
    let mut procs_trimmed: usize = 0;

    unsafe {
        let self_handle = GetCurrentProcess();
        before_bytes = before_bytes.saturating_add(query_ws_bytes(self_handle));
        if K32EmptyWorkingSet(self_handle) != 0 {
            procs_trimmed += 1;
        }
        after_bytes = after_bytes.saturating_add(query_ws_bytes(self_handle));

        for pid in &webview_pids {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, FALSE, *pid);
            if h.is_null() {
                continue;
            }
            before_bytes = before_bytes.saturating_add(query_ws_bytes(h));
            if K32EmptyWorkingSet(h) != 0 {
                procs_trimmed += 1;
            }
            after_bytes = after_bytes.saturating_add(query_ws_bytes(h));
            CloseHandle(h);
        }
    }

    TrimStats {
        procs_trimmed,
        webview_procs: webview_pids.len(),
        before_mb: bytes_to_mb(before_bytes),
        after_mb: bytes_to_mb(after_bytes),
    }
}

#[cfg(all(desktop, not(target_os = "windows")))]
fn trim_webview2_working_set() -> TrimStats {
    TrimStats::default()
}

pub fn read_webview_sleep_enabled(userdata_dir: &Path) -> bool {
    let Ok(raw) = std::fs::read_to_string(userdata_dir.join("settings.json")) else {
        return true;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return true;
    };
    val.get("portable")
        .and_then(|p| p.get("webview_sleep_on_minimize"))
        .and_then(|v| v.as_bool())
        .or_else(|| {
            val.get("webview_sleep_on_minimize")
                .and_then(|v| v.as_bool())
        })
        .unwrap_or(true)
}

pub fn init_from_userdata(userdata_dir: &Path) {
    let enabled = read_webview_sleep_enabled(userdata_dir);
    if let Ok(mut rt) = runtime().lock() {
        rt.enabled = enabled;
    }
}

fn wake_with_reason(app: &AppHandle, userdata_dir: &Path, reason: &str, slept_s: u64) {
    let _ = app.emit("asrx://webview-sleep", false);
    crate::backend::activity::emit_activity(
        app,
        userdata_dir,
        "Система",
        "ok",
        "Пробуждение WebView2",
        &format!("Интерфейс восстановлен ({reason}, во сне {slept_s} с)"),
        "WebViewSleep",
        0,
        None,
    );
}

pub fn set_enabled(app: &AppHandle, userdata_dir: &Path, enabled: bool) {
    let mut wake_secs: Option<u64> = None;
    let mut changed = false;
    if let Ok(mut rt) = runtime().lock() {
        if rt.enabled != enabled {
            rt.enabled = enabled;
            changed = true;
        }
        if !enabled {
            rt.hidden_since = None;
            rt.trimmed_for_audio = false;
            if rt.sleeping {
                wake_secs = Some(rt.slept_at.map(|t| t.elapsed().as_secs()).unwrap_or(0));
                rt.sleeping = false;
                rt.slept_at = None;
            }
        }
    }
    if let Some(slept_s) = wake_secs {
        wake_with_reason(app, userdata_dir, "reason=setting_disabled", slept_s);
        return;
    }
    if changed {
        crate::backend::activity::emit_activity(
            app,
            userdata_dir,
            "Система",
            "ok",
            if enabled {
                "Усыпление WebView2 включено"
            } else {
                "Усыпление WebView2 выключено"
            },
            if enabled {
                "enabled=true, delay=20s (трей и сворачивание в панель задач)"
            } else {
                "enabled=false (работа в фоне без очистки RAM и заморозки UI)"
            },
            "WebViewSleep",
            0,
            None,
        );
    }
}

pub fn set_audio_active(app: &AppHandle, userdata_dir: &Path, active: bool) {
    let mut wake_secs: Option<u64> = None;
    if let Ok(mut rt) = runtime().lock() {
        if rt.audio_active == active {
            return;
        }
        rt.audio_active = active;
        if active && rt.sleeping {
            wake_secs = Some(rt.slept_at.map(|t| t.elapsed().as_secs()).unwrap_or(0));
            rt.sleeping = false;
            rt.slept_at = None;
            rt.trimmed_for_audio = false;
        }
    }
    if let Some(slept_s) = wake_secs {
        wake_with_reason(app, userdata_dir, "reason=audio_started", slept_s);
    }
}

#[cfg(desktop)]
fn classify_hidden_kind(win: &tauri::WebviewWindow) -> Option<&'static str> {
    if !win.is_visible().unwrap_or(true) {
        Some("tray")
    } else if win.is_minimized().unwrap_or(false) {
        Some("minimized")
    } else {
        None
    }
}

pub fn on_main_window_hidden(kind: &'static str) {
    if let Ok(mut rt) = runtime().lock() {
        if !rt.enabled {
            return;
        }
        if rt.hidden_since.is_none() {
            rt.hidden_since = Some(Instant::now());
        }
        rt.hidden_kind = kind;
    }
}

pub fn on_main_window_activity(app: &AppHandle) {
    #[cfg(desktop)]
    {
        if let Some(win) = app.get_webview_window("main") {
            if let Some(kind) = classify_hidden_kind(&win) {
                on_main_window_hidden(kind);
                return;
            }
        }
    }
    let wake_secs = if let Ok(mut rt) = runtime().lock() {
        rt.hidden_since = None;
        rt.trimmed_for_audio = false;
        if rt.sleeping {
            let secs = rt.slept_at.map(|t| t.elapsed().as_secs()).unwrap_or(0);
            rt.sleeping = false;
            rt.slept_at = None;
            Some(secs)
        } else {
            None
        }
    } else {
        None
    };
    if let Some(slept_s) = wake_secs {
        if let Some(backend) = app.try_state::<std::sync::Arc<BackendState>>() {
            wake_with_reason(app, &backend.userdata_dir, "reason=window_restored", slept_s);
        } else {
            let _ = app.emit("asrx://webview-sleep", false);
        }
    }
}

pub fn tick_webview_sleep(app: &AppHandle, backend: &BackendState) {
    #[cfg(not(desktop))]
    {
        let _ = (app, backend);
    }
    #[cfg(desktop)]
    {
        let hidden_kind = app
            .get_webview_window("main")
            .and_then(|w| classify_hidden_kind(&w));

        let Some(kind) = hidden_kind else {
            on_main_window_activity(app);
            return;
        };

        enum PendingAction {
            None,
            TrimAudioOnly(&'static str),
            SleepAndTrim(&'static str),
        }

        let action = if let Ok(mut rt) = runtime().lock() {
            if !rt.enabled {
                rt.hidden_since = None;
                rt.trimmed_for_audio = false;
                PendingAction::None
            } else {
                let since = *rt.hidden_since.get_or_insert_with(Instant::now);
                rt.hidden_kind = kind;
                if since.elapsed() < Duration::from_secs(SLEEP_DELAY_SECS) {
                    PendingAction::None
                } else if rt.audio_active {
                    if !rt.trimmed_for_audio {
                        rt.trimmed_for_audio = true;
                        PendingAction::TrimAudioOnly(rt.hidden_kind)
                    } else {
                        PendingAction::None
                    }
                } else if !rt.sleeping {
                    rt.sleeping = true;
                    rt.slept_at = Some(Instant::now());
                    PendingAction::SleepAndTrim(rt.hidden_kind)
                } else {
                    PendingAction::None
                }
            }
        } else {
            PendingAction::None
        };

        match action {
            PendingAction::None => {}
            PendingAction::TrimAudioOnly(trigger) => {
                let stats = trim_webview2_working_set();
                let msg = format!(
                    "mode=trim_only | trigger={trigger} | reason=audio_playing | procs={} (webview={}) | before={:.1} MB | after={:.1} MB | freed={:.1} MB",
                    stats.procs_trimmed,
                    stats.webview_procs,
                    stats.before_mb,
                    stats.after_mb,
                    stats.freed_mb()
                );
                crate::backend::activity::emit_activity(
                    app,
                    &backend.userdata_dir,
                    "Система",
                    "skip",
                    "Очистка RAM WebView2 (аудио играет)",
                    &msg,
                    "WebViewSleep",
                    0,
                    None,
                );
            }
            PendingAction::SleepAndTrim(trigger) => {
                let _ = app.emit("asrx://webview-sleep", true);
                let stats = trim_webview2_working_set();
                let msg = format!(
                    "mode=sleep+trim | trigger={trigger} | procs={} (webview={}) | before={:.1} MB | after={:.1} MB | freed={:.1} MB",
                    stats.procs_trimmed,
                    stats.webview_procs,
                    stats.before_mb,
                    stats.after_mb,
                    stats.freed_mb()
                );
                crate::backend::activity::emit_activity(
                    app,
                    &backend.userdata_dir,
                    "Система",
                    "ok",
                    "Усыпление WebView2",
                    &msg,
                    "WebViewSleep",
                    0,
                    None,
                );
            }
        }
    }
}
