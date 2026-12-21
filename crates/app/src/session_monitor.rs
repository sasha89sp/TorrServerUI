//! F9 screenshot capture + optional `UserData/Logs/session_monitor.log` disk hook.
//! All events, tabs, hotkeys, and screenshots go directly into the single shared
//! `ActivityStore` without registering a duplicate `set_log_mirror_hook`.

use chrono::Local;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use torrserver_core::{global_activity_store, ActivityDiskHook, ActivityStatus, LogLevel};
use torrserver_infra::{append_monitor_line, save_rgba_png};
use torrserver_platform::{capture_window_rgba, open_directory_in_file_manager, set_clipboard_text};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{ActivityState, DiagnosticsState, MainWindow};

use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

struct MonitorDiskState {
    disk_active: bool,
    shots_count: i32,
    last_shot_path: String,
    log_path: PathBuf,
    shots_dir: PathBuf,
}

impl MonitorDiskState {
    fn new(log_path: PathBuf, shots_dir: PathBuf) -> Self {
        Self {
            disk_active: false,
            shots_count: 0,
            last_shot_path: String::new(),
            log_path,
            shots_dir,
        }
    }
}

static DISK_STATE: OnceLock<Mutex<MonitorDiskState>> = OnceLock::new();

fn monitor_paths(ctrl: &Arc<AppController>) -> (PathBuf, PathBuf) {
    let log_path = ctrl.storage.paths.logs_dir.join("session_monitor.log");
    let shots_dir = ctrl.storage.paths.root.join("Screenshots");
    (log_path, shots_dir)
}

fn state_for(ctrl: &Arc<AppController>) -> &'static Mutex<MonitorDiskState> {
    DISK_STATE.get_or_init(|| {
        let (log_path, shots_dir) = monitor_paths(ctrl);
        Mutex::new(MonitorDiskState::new(log_path, shots_dir))
    })
}

pub fn tab_label(idx: i32) -> &'static str {
    match idx {
        0 => "Раздачи",
        1 => "Поиск и Топ",
        2 => "Загрузки (Офлайн)",
        3 => "История и Избранное",
        4 => "Конструктор",
        5 => "Диагностика",
        6 => "Настройки",
        7 => "О программе",
        8 => "Моя волна (музыка)",
        9 => "Сообщество",
        _ => "Неизвестно",
    }
}

pub fn sync_monitor_disk_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let (active, shots) = state_for(ctrl)
        .lock()
        .map(|g| (g.disk_active, g.shots_count))
        .unwrap_or((false, 0));
    let ds = ui.global::<DiagnosticsState>();
    ds.set_monitor_active(active);
    ds.set_monitor_shots_count(shots);
    let act = ui.global::<ActivityState>();
    act.set_disk_active(active);
    act.set_shots_count(shots);
}

/// Records a UI navigation / hotkey event directly into the shared `ActivityStore`.
pub fn record_monitor_event(
    _ctrl: &Arc<AppController>,
    _weak: &slint::Weak<MainWindow>,
    kind: &str,
    detail: &str,
) {
    let clean = detail.trim();
    if clean.is_empty() {
        return;
    }
    let (module, status, step, source) = match kind {
        "TAB" | "tab" => (
            "Система",
            ActivityStatus::Success,
            clean.to_string(),
            "Навигация".to_string(),
        ),
        "KEY" | "key" => (
            "Система",
            ActivityStatus::Success,
            format!("Клавиша: {clean}"),
            "Горячие клавиши".to_string(),
        ),
        _ => (
            "Система",
            ActivityStatus::Success,
            clean.to_string(),
            kind.to_string(),
        ),
    };
    global_activity_store().record_step(0, module, status, &step, &source, None, "", None);
    crate::activity_bridge::mark_activity_dirty();
}

pub fn build_snapshot_header(ctrl: &Arc<AppController>, ui_opt: Option<&MainWindow>) -> String {
    let version = ui_opt.map(|u| u.get_app_version().to_string()).unwrap_or_default();
    let tab = ui_opt
        .map(|u| {
            let idx = u.get_active_tab();
            format!("{} (#{idx})", tab_label(idx))
        })
        .unwrap_or_else(|| "?".to_string());
    let settings_tab = ui_opt
        .map(|u| u.global::<torrserver_ui::MiniConsoleState>().get_settings_subtab())
        .unwrap_or(-1);
    let recent = ctrl.logger.recent_events();
    let errs = recent.iter().filter(|e| e.level == LogLevel::Error).count();
    let warns = recent.iter().filter(|e| e.level == LogLevel::Warn).count();
    let (shots, last_shot, log_path) = state_for(ctrl)
        .lock()
        .map(|g| (g.shots_count, g.last_shot_path.clone(), g.log_path.display().to_string()))
        .unwrap_or_default();
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mut header = format!(
        "=== AsrX Real Monitor Report ({now}) ===\nВерсия: {version} • Вкладка: {tab} • Подвкладка настроек: {settings_tab}\nОшибки/предупреждения в сессии: {errs}/{warns} • Скриншоты F9: {shots}\nФайл лога: {log_path}"
    );
    if !last_shot.is_empty() {
        header.push_str(&format!("\nПоследний скриншот: {last_shot}"));
    }
    header.push_str("\n========================================\n");
    header
}

/// Captures the main window screenshot (F9) and records it in the shared ActivityStore.
pub fn capture_f9_screenshot(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let hwnd = ctrl.os_ctx.hwnd();
    if ctrl.storage.read_only {
        show_toast(&ctrl.runtime, weak, "Режим только чтения: нельзя сохранить скриншот.");
        return;
    }
    let (log_path, shots_dir) = monitor_paths(ctrl);
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak.clone();
    ctrl.runtime.spawn_blocking(move || {
        let ts_file = Local::now().format("%Y%m%d_%H%M%S").to_string();
        let filename = format!("asrx_f9_{ts_file}.png");
        let target_path = shots_dir.join(&filename);
        let result = capture_window_rgba(hwnd).and_then(|(w, h, rgba)| {
            save_rgba_png(&target_path, w, h, &rgba)?;
            Ok((w, h))
        });
        match result {
            Ok((w, h)) => {
                let path_str = target_path.display().to_string();
                let disk_active = if let Ok(mut inner) = state_for(&c_bg).lock() {
                    inner.shots_count += 1;
                    inner.last_shot_path = path_str.clone();
                    inner.disk_active
                } else {
                    false
                };
                let step = format!("Скриншот F9: {filename} ({w}×{h})");
                global_activity_store().record_step(
                    0,
                    "Система",
                    ActivityStatus::Success,
                    &step,
                    "F9 Снимок",
                    None,
                    &path_str,
                    None,
                );
                if disk_active {
                    let line = format!("[{}] [F9_SHOT] {step} -> {path_str}", Local::now().format("%H:%M:%S%.3f"));
                    let _ = append_monitor_line(&log_path, &line);
                }
                let w_sync = w_bg.clone();
                let c_sync = Arc::clone(&c_bg);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_sync.upgrade() {
                        sync_monitor_disk_to_ui(&c_sync, &win);
                    }
                });
                crate::activity_bridge::mark_activity_dirty();
                show_toast(&c_bg.runtime, &w_bg, format!("Скриншот F9 сохранён: {filename}"));
            }
            Err(err) => {
                global_activity_store().record_step(
                    0,
                    "Система",
                    ActivityStatus::Error,
                    "Ошибка скриншота F9",
                    "F9 Снимок",
                    None,
                    &err,
                    None,
                );
                crate::activity_bridge::mark_activity_dirty();
                show_toast(&c_bg.runtime, &w_bg, format!("Ошибка скриншота F9: {err}"));
            }
        }
    });
}

fn attach_or_clear_disk_hook(ctrl: &Arc<AppController>, active: bool, log_path: PathBuf) {
    if !active || ctrl.storage.read_only {
        global_activity_store().set_disk_hook(None);
        return;
    }
    let handle = ctrl.runtime.clone();
    let hook: ActivityDiskHook = Arc::new(move |line: &str| {
        let p = log_path.clone();
        let txt = line.to_string();
        handle.spawn_blocking(move || {
            let _ = append_monitor_line(&p, &txt);
        });
    });
    global_activity_store().set_disk_hook(Some(hook));
}

pub fn wire_session_monitor(ctrl: &Arc<AppController>, ui: &MainWindow) {
    sync_monitor_disk_to_ui(ctrl, ui);

    let ds = ui.global::<DiagnosticsState>();
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_toggle_monitor(move || {
            let (active_now, log_path) = {
                let Ok(mut inner) = state_for(&c).lock() else {
                    return;
                };
                inner.disk_active = !inner.disk_active;
                (inner.disk_active, inner.log_path.clone())
            };
            attach_or_clear_disk_hook(&c, active_now, log_path.clone());
            if active_now && !c.storage.read_only {
                let header = build_snapshot_header(&c, w.upgrade().as_ref());
                let p = log_path.clone();
                c.runtime.spawn_blocking(move || {
                    let _ = append_monitor_line(&p, &header);
                });
            }
            global_activity_store().record_step(
                0,
                "Система",
                ActivityStatus::Success,
                if active_now {
                    "Включена зеркальная запись в session_monitor.log"
                } else {
                    "Запись в session_monitor.log остановлена (память активна)"
                },
                "Монитор",
                None,
                "",
                None,
            );
            if let Some(win) = w.upgrade() {
                sync_monitor_disk_to_ui(&c, &win);
            }
            crate::activity_bridge::mark_activity_dirty();
            show_toast(
                &c.runtime,
                &w,
                if active_now {
                    "Запись в UserData/Logs/session_monitor.log включена."
                } else {
                    "Запись в файл остановлена (живой монитор в памяти продолжает работу)."
                },
            );
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_capture_monitor_screenshot(move || capture_f9_screenshot(&c, &w));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_clear_monitor_log(move || {
            if let Ok(mut inner) = state_for(&c).lock() {
                inner.shots_count = 0;
            }
            global_activity_store().clear();
            if let Some(win) = w.upgrade() {
                sync_monitor_disk_to_ui(&c, &win);
            }
            crate::activity_bridge::mark_activity_dirty();
            show_toast(&c.runtime, &w, "Лента реального монитора очищена.");
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_copy_monitor_log(move || {
            let body = global_activity_store().get_trace_events_text(None);
            if body.trim().is_empty() {
                show_toast(&c.runtime, &w, "Лента реального монитора пока пуста.");
                return;
            }
            let header = build_snapshot_header(&c, w.upgrade().as_ref());
            let full = format!("{header}{body}");
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let note = match set_clipboard_text(&full) {
                    Ok(()) => "Подробный лог реального монитора скопирован.".to_string(),
                    Err(err) => format!("Не удалось скопировать: {err}"),
                };
                show_toast(&c_bg.runtime, &w_bg, note);
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_open_screenshots_folder(move || {
            let (_, shots_dir) = monitor_paths(&c);
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let _ = std::fs::create_dir_all(&shots_dir);
                match open_directory_in_file_manager(&shots_dir) {
                    Ok(()) => show_toast(&c_bg.runtime, &w_bg, "Открыта папка UserData/Screenshots"),
                    Err(err) => show_toast(&c_bg.runtime, &w_bg, err),
                }
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_log_monitor_event(move |kind, detail| {
            let k = kind.to_string();
            let d = detail.to_string();
            let formatted = if k == "tab" {
                d.parse::<i32>()
                    .map(|idx| format!("Открыта вкладка: {} (#{idx})", tab_label(idx)))
                    .unwrap_or(d)
            } else {
                d
            };
            record_monitor_event(&c, &w, &k, &formatted);
        });
    }
}

pub fn reset_shots_count(ctrl: &Arc<AppController>) {
    if let Ok(mut inner) = state_for(ctrl).lock() {
        inner.shots_count = 0;
    }
}
