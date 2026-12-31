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
use crate::platform::webview_trim::{
    measure_asrx_working_set_mb, measure_pid_working_set_mb, trim_asrx_working_set,
    trim_pid_working_set, TrimStats,
};

#[cfg(desktop)]
const SLEEP_DELAY_SECS: u64 = 20;
#[cfg(desktop)]
const RETRIM_INTERVAL_SECS: u64 = 60;
#[cfg(desktop)]
const RETRIM_THRESHOLD_MB: f64 = 36.0;
#[cfg(desktop)]
const MATRIX_RETRIM_THRESHOLD_MB: f64 = 48.0;
#[cfg(desktop)]
const RETRIM_LOG_MIN_FREED_MB: f64 = 5.0;

#[cfg(desktop)]
fn spawn_idle_matrix_trim(app: AppHandle, trigger: &'static str, is_retrim: bool) {
    let Some(backend_state) = app.try_state::<std::sync::Arc<BackendState>>() else {
        return;
    };
    let backend = std::sync::Arc::clone(&*backend_state);
    let Some(mtx_pid) = backend
        .process_mgr
        .list_running(&backend.userdata_dir)
        .into_iter()
        .find(|p| p.id == "matrix")
        .map(|p| p.pid)
    else {
        return;
    };
    if is_retrim && measure_pid_working_set_mb(mtx_pid) <= MATRIX_RETRIM_THRESHOLD_MB {
        return;
    }
    tauri::async_runtime::spawn(async move {
        if crate::backend::player_tracker::query_tracked_player_status().connected {
            if !is_retrim {
                crate::backend::activity::emit_activity(
                    &app,
                    &backend.userdata_dir,
                    "Система",
                    "skip",
                    "Сжатие RAM TorrServer пропущено",
                    &format!("trigger={trigger} | pid={mtx_pid} | reason=player_active"),
                    "WebViewSleep",
                    0,
                    None,
                );
            }
            return;
        }
        let matrix_url = backend.matrix_url.read().await.clone();
        if !crate::backend::matrix::is_matrix_idle(&backend.http, &matrix_url).await {
            if !is_retrim {
                crate::backend::activity::emit_activity(
                    &app,
                    &backend.userdata_dir,
                    "Система",
                    "skip",
                    "Сжатие RAM TorrServer пропущено",
                    &format!("trigger={trigger} | pid={mtx_pid} | reason=matrix_busy"),
                    "WebViewSleep",
                    0,
                    None,
                );
            }
            return;
        }
        if let Some((before, after)) = trim_pid_working_set(mtx_pid) {
            let freed = ((before - after).max(0.0) * 10.0).round() / 10.0;
            if !is_retrim || freed >= RETRIM_LOG_MIN_FREED_MB {
                let mode = if is_retrim { "retrim" } else { "sleep" };
                crate::backend::activity::emit_activity(
                    &app,
                    &backend.userdata_dir,
                    "Система",
                    "ok",
                    "Сжатие RAM TorrServer (простой)",
                    &format!(
                        "mode={mode} | trigger={trigger} | pid={mtx_pid} | matrix={before:.1}->{after:.1} MB | freed={freed:.1} MB"
                    ),
                    "WebViewSleep",
                    0,
                    None,
                );
            }
        }
    });
}

#[cfg(desktop)]
fn startup_ready_for_sleep(app: &AppHandle, boot_ready: bool) -> bool {
    static START_AT: OnceLock<Instant> = OnceLock::new();
    let started = START_AT.get_or_init(Instant::now);
    if app.get_webview_window("splash").is_some() {
        return false;
    }
    boot_ready || started.elapsed() >= Duration::from_secs(4)
}

#[derive(Debug)]
struct SleepRuntime {
    enabled: bool,
    boot_ready: bool,
    audio_active: bool,
    hidden_since: Option<Instant>,
    hidden_kind: &'static str,
    arm_logged: bool,
    sleeping: bool,
    slept_at: Option<Instant>,
    last_trim_at: Option<Instant>,
    trimmed_for_audio: bool,
}

impl Default for SleepRuntime {
    fn default() -> Self {
        Self {
            enabled: true,
            boot_ready: false,
            audio_active: false,
            hidden_since: None,
            hidden_kind: "tray",
            arm_logged: false,
            sleeping: false,
            slept_at: None,
            last_trim_at: None,
            trimmed_for_audio: false,
        }
    }
}

static RUNTIME: OnceLock<Mutex<SleepRuntime>> = OnceLock::new();

fn runtime() -> &'static Mutex<SleepRuntime> {
    RUNTIME.get_or_init(|| Mutex::new(SleepRuntime::default()))
}

#[cfg(desktop)]
fn format_trim_stats(prefix: &str, stats: &TrimStats) -> String {
    format!(
        "{prefix} | procs={} (asrx=1, webview={}) | asrx={:.1}->{:.1} MB | webview={:.1}->{:.1} MB | before={:.1} MB | after={:.1} MB | freed={:.1} MB",
        stats.procs_trimmed,
        stats.webview_procs,
        stats.self_before_mb,
        stats.self_after_mb,
        stats.webview_before_mb,
        stats.webview_after_mb,
        stats.before_mb,
        stats.after_mb,
        stats.freed_mb()
    )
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
            rt.arm_logged = false;
            rt.last_trim_at = None;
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
            rt.last_trim_at = None;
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
        rt.boot_ready = true;
        if !rt.enabled {
            return;
        }
        if rt.hidden_since.is_none() {
            rt.hidden_since = Some(Instant::now());
            rt.arm_logged = false;
        }
        rt.hidden_kind = kind;
    }
}

pub fn on_main_window_activity(app: &AppHandle) {
    #[cfg(desktop)]
    {
        if app.get_webview_window("splash").is_some() {
            return;
        }
        if let Some(win) = app.get_webview_window("main") {
            if let Some(kind) = classify_hidden_kind(&win) {
                let boot_ready = runtime().lock().map(|rt| rt.boot_ready).unwrap_or(false);
                if startup_ready_for_sleep(app, boot_ready) {
                    on_main_window_hidden(kind);
                }
                return;
            }
        }
    }
    let wake_secs = if let Ok(mut rt) = runtime().lock() {
        rt.boot_ready = true;
        rt.hidden_since = None;
        rt.arm_logged = false;
        rt.last_trim_at = None;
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
        let boot_ready = runtime().lock().map(|rt| rt.boot_ready).unwrap_or(false);
        if !startup_ready_for_sleep(app, boot_ready) {
            return;
        }
        let hidden_kind = app
            .get_webview_window("main")
            .and_then(|w| classify_hidden_kind(&w));

        let Some(kind) = hidden_kind else {
            on_main_window_activity(app);
            return;
        };

        enum PendingAction {
            None,
            ArmWait(&'static str, bool),
            TrimAudioOnly(&'static str),
            SleepAndTrim(&'static str),
            PeriodicRetrim(&'static str),
        }

        let action = if let Ok(mut rt) = runtime().lock() {
            if !rt.enabled {
                rt.hidden_since = None;
                rt.arm_logged = false;
                rt.last_trim_at = None;
                rt.trimmed_for_audio = false;
                PendingAction::None
            } else {
                let since = *rt.hidden_since.get_or_insert_with(Instant::now);
                rt.hidden_kind = kind;
                if since.elapsed() < Duration::from_secs(SLEEP_DELAY_SECS) {
                    if !rt.arm_logged {
                        rt.arm_logged = true;
                        PendingAction::ArmWait(rt.hidden_kind, rt.audio_active)
                    } else {
                        PendingAction::None
                    }
                } else if rt.audio_active {
                    rt.arm_logged = true;
                    if !rt.trimmed_for_audio {
                        rt.trimmed_for_audio = true;
                        rt.last_trim_at = Some(Instant::now());
                        PendingAction::TrimAudioOnly(rt.hidden_kind)
                    } else {
                        PendingAction::None
                    }
                } else if !rt.sleeping {
                    rt.arm_logged = true;
                    rt.sleeping = true;
                    rt.slept_at = Some(Instant::now());
                    rt.last_trim_at = Some(Instant::now());
                    PendingAction::SleepAndTrim(rt.hidden_kind)
                } else if rt
                    .last_trim_at
                    .map(|t| t.elapsed() >= Duration::from_secs(RETRIM_INTERVAL_SECS))
                    .unwrap_or(true)
                {
                    rt.last_trim_at = Some(Instant::now());
                    PendingAction::PeriodicRetrim(rt.hidden_kind)
                } else {
                    PendingAction::None
                }
            }
        } else {
            PendingAction::None
        };

        match action {
            PendingAction::None => {}
            PendingAction::ArmWait(trigger, audio_active) => {
                crate::backend::activity::emit_activity(
                    app,
                    &backend.userdata_dir,
                    "Система",
                    "ok",
                    "Ожидание сна WebView2",
                    &format!("trigger={trigger} | delay={SLEEP_DELAY_SECS}s | audio_active={audio_active}"),
                    "WebViewSleep",
                    0,
                    None,
                );
            }
            PendingAction::TrimAudioOnly(trigger) => {
                let stats = trim_asrx_working_set(&backend.userdata_dir);
                let msg = format_trim_stats(
                    &format!("mode=trim_only | trigger={trigger} | reason=audio_playing"),
                    &stats,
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
                let stats = trim_asrx_working_set(&backend.userdata_dir);
                let msg = format_trim_stats(
                    &format!("mode=sleep+trim | trigger={trigger}"),
                    &stats,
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
                spawn_idle_matrix_trim(app.clone(), trigger, false);
            }
            PendingAction::PeriodicRetrim(trigger) => {
                let cur_ws = measure_asrx_working_set_mb(&backend.userdata_dir);
                if cur_ws > RETRIM_THRESHOLD_MB {
                    let stats = trim_asrx_working_set(&backend.userdata_dir);
                    if stats.freed_mb() >= RETRIM_LOG_MIN_FREED_MB {
                        let msg = format_trim_stats(
                            &format!("mode=retrim | trigger={trigger}"),
                            &stats,
                        );
                        crate::backend::activity::emit_activity(
                            app,
                            &backend.userdata_dir,
                            "Система",
                            "ok",
                            "Повторное сжатие RAM WebView2",
                            &msg,
                            "WebViewSleep",
                            0,
                            None,
                        );
                    }
                }
                spawn_idle_matrix_trim(app.clone(), trigger, true);
            }
        }
    }
}
