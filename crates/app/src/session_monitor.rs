//! Interactive Online Monitor and F9 screenshot capture wired to DiagnosticsState.
//! Mirrors every `AppLogger` entry (INFO/WARN/ERROR) plus UI tab/key events into
//! `UserData/Logs/session_monitor.log` and the live monitor timeline when recording is enabled.

use chrono::Local;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use torrserver_core::LogLevel;
use torrserver_infra::{append_monitor_line, save_rgba_png, set_log_mirror_hook};
use torrserver_platform::{capture_window_rgba, open_directory_in_file_manager, set_clipboard_text};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{DiagnosticsState, MainWindow};

use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

const MAX_TIMELINE_LINES: usize = 500;
const UI_REFRESH_MIN_GAP: Duration = Duration::from_millis(120);

struct MonitorInner {
    active: bool,
    lines: VecDeque<String>,
    shots_count: i32,
    last_shot_path: String,
    log_path: PathBuf,
    shots_dir: PathBuf,
    last_ui_refresh: Instant,
    pending_refresh: bool,
}

impl MonitorInner {
    fn new(log_path: PathBuf, shots_dir: PathBuf) -> Self {
        Self {
            active: false,
            lines: VecDeque::with_capacity(MAX_TIMELINE_LINES),
            shots_count: 0,
            last_shot_path: String::new(),
            log_path,
            shots_dir,
            last_ui_refresh: Instant::now() - UI_REFRESH_MIN_GAP,
            pending_refresh: false,
        }
    }

    fn push_line(&mut self, line: String) {
        if self.lines.len() >= MAX_TIMELINE_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }

    fn text(&self) -> String {
        self.lines.iter().cloned().collect::<Vec<_>>().join("\n")
    }
}

static MONITOR_STATE: OnceLock<Mutex<MonitorInner>> = OnceLock::new();
static HOOK_REGISTERED: AtomicBool = AtomicBool::new(false);

fn monitor_paths(ctrl: &Arc<AppController>) -> (PathBuf, PathBuf) {
    let log_path = ctrl.storage.paths.logs_dir.join("session_monitor.log");
    let shots_dir = ctrl.storage.paths.root.join("Screenshots");
    (log_path, shots_dir)
}

fn state_for(ctrl: &Arc<AppController>) -> &'static Mutex<MonitorInner> {
    MONITOR_STATE.get_or_init(|| {
        let (log_path, shots_dir) = monitor_paths(ctrl);
        Mutex::new(MonitorInner::new(log_path, shots_dir))
    })
}

fn tab_label(idx: i32) -> &'static str {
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

fn sync_monitor_to_ui(ui: &MainWindow, inner: &MonitorInner) {
    let ds = ui.global::<DiagnosticsState>();
    ds.set_monitor_active(inner.active);
    ds.set_monitor_shots_count(inner.shots_count);
    let status = if inner.active {
        if inner.shots_count > 0 {
            format!("ЗАПИСЬ • Событий: {} • Скриншотов F9: {}", inner.lines.len(), inner.shots_count)
        } else {
            format!("ЗАПИСЬ • Событий: {} • Пишутся действия, клавиши и все логи • F9 — снимок", inner.lines.len())
        }
    } else if !inner.lines.is_empty() {
        format!("Остановлен • В ленте: {} • Скриншотов F9: {}", inner.lines.len(), inner.shots_count)
    } else {
        "Выключен — включите запись для подробного лога действий, ошибок и снимков по F9".to_string()
    };
    ds.set_monitor_status(SharedString::from(status));
    ds.set_monitor_log_text(SharedString::from(inner.text()));
}

fn schedule_ui_refresh(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, force: bool) {
    let should_dispatch = if let Ok(mut inner) = state_for(ctrl).lock() {
        if force || inner.last_ui_refresh.elapsed() >= UI_REFRESH_MIN_GAP {
            inner.last_ui_refresh = Instant::now();
            inner.pending_refresh = false;
            true
        } else if !inner.pending_refresh {
            inner.pending_refresh = true;
            let c_delay = Arc::clone(ctrl);
            let w_delay = weak.clone();
            ctrl.runtime.spawn(async move {
                tokio::time::sleep(UI_REFRESH_MIN_GAP).await;
                if let Ok(mut g) = state_for(&c_delay).lock() {
                    g.pending_refresh = false;
                    g.last_ui_refresh = Instant::now();
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_delay.upgrade() {
                        if let Ok(inner) = state_for(&c_delay).lock() {
                            sync_monitor_to_ui(&win, &inner);
                        }
                    }
                });
            });
            false
        } else {
            false
        }
    } else {
        false
    };
    if should_dispatch {
        let w = weak.clone();
        let c = Arc::clone(ctrl);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w.upgrade() {
                if let Ok(inner) = state_for(&c).lock() {
                    sync_monitor_to_ui(&win, &inner);
                }
            }
        });
    }
}

fn push_monitor_entry(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    kind: &str,
    detail: &str,
    force_refresh: bool,
) {
    let clean = detail.trim();
    if clean.is_empty() {
        return;
    }
    let (line, log_path) = {
        let Ok(mut inner) = state_for(ctrl).lock() else {
            return;
        };
        if !inner.active {
            return;
        }
        let ts = Local::now().format("%H:%M:%S%.3f").to_string();
        let entry = format!("[{ts}] [{kind}] {clean}");
        inner.push_line(entry.clone());
        (entry, inner.log_path.clone())
    };
    if !ctrl.storage.read_only {
        ctrl.runtime.spawn_blocking(move || {
            let _ = append_monitor_line(&log_path, &line);
        });
    }
    schedule_ui_refresh(ctrl, weak, force_refresh);
}

/// Records an action/key/tab event into the Online Monitor when recording is active.
pub fn record_monitor_event(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    kind: &str,
    detail: &str,
) {
    push_monitor_entry(ctrl, weak, kind, detail, true);
}

fn build_snapshot_header(ctrl: &Arc<AppController>, ui_opt: Option<&MainWindow>) -> String {
    let version = ui_opt.map(|u| u.get_app_version().to_string()).unwrap_or_default();
    let tab = ui_opt.map(|u| {
        let idx = u.get_active_tab();
        format!("{} (#{idx})", tab_label(idx))
    }).unwrap_or_else(|| "?".to_string());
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
        "=== AsrX Online Monitor Report ({now}) ===\nВерсия: {version} • Вкладка: {tab} • Подвкладка настроек: {settings_tab}\nОшибки/предупреждения в сессии: {errs}/{warns} • Скриншоты F9: {shots}\nФайл лога: {log_path}"
    );
    if !last_shot.is_empty() {
        header.push_str(&format!("\nПоследний скриншот: {last_shot}"));
    }
    header.push_str("\n========================================\n");
    header
}

/// Captures the main window screenshot (F9) and links it in the Online Monitor log.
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
        let ts_ui = Local::now().format("%H:%M:%S%.3f").to_string();
        let filename = format!("asrx_f9_{ts_file}.png");
        let target_path = shots_dir.join(&filename);
        let result = capture_window_rgba(hwnd).and_then(|(w, h, rgba)| {
            save_rgba_png(&target_path, w, h, &rgba)?;
            Ok((w, h))
        });
        match result {
            Ok((w, h)) => {
                let entry = format!("[{ts_ui}] [F9_SHOT] {filename} ({w}×{h}) -> {}", target_path.display());
                let _ = append_monitor_line(&log_path, &entry);
                if let Ok(mut inner) = state_for(&c_bg).lock() {
                    inner.shots_count += 1;
                    inner.last_shot_path = target_path.display().to_string();
                    inner.push_line(entry);
                }
                schedule_ui_refresh(&c_bg, &w_bg, true);
                c_bg.logger.info(format!("Online Monitor F9 screenshot saved: {}", target_path.display()));
                show_toast(&c_bg.runtime, &w_bg, format!("Скриншот F9 сохранён: {filename}"));
            }
            Err(err) => {
                c_bg.logger.warn(format!("F9 screenshot failed: {err}"));
                show_toast(&c_bg.runtime, &w_bg, format!("Ошибка скриншота F9: {err}"));
            }
        }
    });
}

pub fn wire_session_monitor(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let state = state_for(ctrl);
    if let Ok(inner) = state.lock() {
        sync_monitor_to_ui(ui, &inner);
    }
    if !HOOK_REGISTERED.swap(true, Ordering::SeqCst) {
        let c_hook = Arc::clone(ctrl);
        let w_hook = ui.as_weak();
        set_log_mirror_hook(Arc::new(move |level, msg| {
            if msg.starts_with("Online Monitor ") {
                return;
            }
            let kind = match level {
                LogLevel::Info => "INFO",
                LogLevel::Warn => "WARN",
                LogLevel::Error => "ERROR",
            };
            push_monitor_entry(&c_hook, &w_hook, kind, msg, false);
        }));
    }

    let ds = ui.global::<DiagnosticsState>();
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_toggle_monitor(move || {
            let (active_now, log_path, entry) = {
                let Ok(mut inner) = state_for(&c).lock() else {
                    return;
                };
                inner.active = !inner.active;
                let ts = Local::now().format("%H:%M:%S%.3f").to_string();
                let entry = if inner.active {
                    format!("[{ts}] [MONITOR] Запись включена (действия, клавиши, ВСЕ логи INFO/WARN/ERROR, F9 — скриншот)")
                } else {
                    format!("[{ts}] [MONITOR] Запись остановлена")
                };
                inner.push_line(entry.clone());
                (inner.active, inner.log_path.clone(), entry)
            };
            if !c.storage.read_only {
                c.runtime.spawn_blocking(move || {
                    let _ = append_monitor_line(&log_path, &entry);
                });
            }
            if active_now {
                if let Some(win) = w.upgrade() {
                    let snap = build_snapshot_header(&c, Some(&win));
                    push_monitor_entry(&c, &w, "STATE", &snap.replace('\n', " | "), true);
                }
            } else {
                schedule_ui_refresh(&c, &w, true);
            }
            let msg = if active_now {
                "Онлайн-монитор включён: пишутся все логи, действия и клавиши; F9 — скриншот окна."
            } else {
                "Онлайн-монитор остановлен."
            };
            show_toast(&c.runtime, &w, msg);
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
                inner.lines.clear();
                inner.shots_count = 0;
            }
            schedule_ui_refresh(&c, &w, true);
            show_toast(&c.runtime, &w, "Лента онлайн-монитора очищена.");
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_copy_monitor_log(move || {
            let body = state_for(&c).lock().map(|g| g.text()).unwrap_or_default();
            if body.trim().is_empty() {
                show_toast(&c.runtime, &w, "Лента онлайн-монитора пока пуста.");
                return;
            }
            let header = build_snapshot_header(&c, w.upgrade().as_ref());
            let full = format!("{header}{body}");
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let note = match set_clipboard_text(&full) {
                    Ok(()) => "Подробный лог онлайн-монитора скопирован в буфер.".to_string(),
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
            record_monitor_event(&c, &w, &k.to_ascii_uppercase(), &formatted);
        });
    }
}
