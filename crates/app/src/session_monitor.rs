//! Interactive Online Monitor and F9 screenshot capture wired to DiagnosticsState.

use chrono::Local;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use torrserver_infra::{append_monitor_line, save_rgba_png};
use torrserver_platform::{capture_window_rgba, open_directory_in_file_manager, set_clipboard_text};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{DiagnosticsState, MainWindow};

use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

const MAX_TIMELINE_LINES: usize = 250;

struct MonitorInner {
    active: bool,
    lines: VecDeque<String>,
    shots_count: i32,
    last_shot_path: String,
    log_path: PathBuf,
    shots_dir: PathBuf,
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
            format!("ЗАПИСЬ • Событий: {} • Нажмите F9 для снимка окна", inner.lines.len())
        }
    } else if !inner.lines.is_empty() {
        format!("Остановлен • В ленте: {} • Скриншотов F9: {}", inner.lines.len(), inner.shots_count)
    } else {
        "Выключен — включите запись для лога действий, клавиш и снимков по F9".to_string()
    };
    ds.set_monitor_status(SharedString::from(status));
    ds.set_monitor_log_text(SharedString::from(inner.text()));
}

/// Records an action/key/tab event into the Online Monitor when recording is active.
pub fn record_monitor_event(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    kind: &str,
    detail: &str,
) {
    let clean = detail.trim();
    if clean.is_empty() {
        return;
    }
    let state = state_for(ctrl);
    let (line, log_path, should_sync) = {
        let Ok(mut inner) = state.lock() else {
            return;
        };
        if !inner.active {
            return;
        }
        let ts = Local::now().format("%H:%M:%S").to_string();
        let entry = format!("[{ts}] [{kind}] {clean}");
        inner.push_line(entry.clone());
        (entry, inner.log_path.clone(), true)
    };
    if !should_sync {
        return;
    }
    let ro = ctrl.storage.read_only;
    if !ro {
        let p = log_path;
        let l = line;
        ctrl.runtime.spawn_blocking(move || {
            let _ = append_monitor_line(&p, &l);
        });
    }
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

/// Captures the main window screenshot (F9) and links it in the Online Monitor log.
pub fn capture_f9_screenshot(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let hwnd = ctrl.os_ctx.hwnd();
    let ro = ctrl.storage.read_only;
    if ro {
        show_toast(&ctrl.runtime, weak, "Режим только чтения: нельзя сохранить скриншот.");
        return;
    }
    let (log_path, shots_dir) = monitor_paths(ctrl);
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak.clone();
    ctrl.runtime.spawn_blocking(move || {
        let ts_file = Local::now().format("%Y%m%d_%H%M%S").to_string();
        let ts_ui = Local::now().format("%H:%M:%S").to_string();
        let filename = format!("asrx_f9_{ts_file}.png");
        let target_path = shots_dir.join(&filename);
        let result = capture_window_rgba(hwnd).and_then(|(w, h, rgba)| {
            save_rgba_png(&target_path, w, h, &rgba)?;
            Ok((w, h))
        });
        match result {
            Ok((w, h)) => {
                let entry = format!(
                    "[{ts_ui}] [F9_SHOT] {} ({w}×{h}) -> {}",
                    filename,
                    target_path.display()
                );
                let _ = append_monitor_line(&log_path, &entry);
                c_bg.logger.info(format!("Online Monitor F9 screenshot saved: {}", target_path.display()));
                let snapshot = if let Ok(mut inner) = state_for(&c_bg).lock() {
                    inner.shots_count += 1;
                    inner.last_shot_path = target_path.display().to_string();
                    inner.push_line(entry);
                    Some((inner.active, inner.lines.len(), inner.shots_count, inner.text()))
                } else {
                    None
                };
                if snapshot.is_some() {
                    let w_ui = w_bg.clone();
                    let c_ui = Arc::clone(&c_bg);
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = w_ui.upgrade() {
                            if let Ok(inner) = state_for(&c_ui).lock() {
                                sync_monitor_to_ui(&win, &inner);
                            }
                        }
                    });
                }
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
                let ts = Local::now().format("%H:%M:%S").to_string();
                let entry = if inner.active {
                    format!("[{ts}] [MONITOR] Запись онлайн-монитора включена (F9 — скриншот окна)")
                } else {
                    format!("[{ts}] [MONITOR] Запись онлайн-монитора остановлена")
                };
                inner.push_line(entry.clone());
                (inner.active, inner.log_path.clone(), entry)
            };
            if !c.storage.read_only {
                let p = log_path;
                let l = entry;
                c.runtime.spawn_blocking(move || {
                    let _ = append_monitor_line(&p, &l);
                });
            }
            if let Some(win) = w.upgrade() {
                if let Ok(inner) = state_for(&c).lock() {
                    sync_monitor_to_ui(&win, &inner);
                }
            }
            let msg = if active_now {
                "Онлайн-монитор включён: действия и клавиши пишутся в лог, F9 — скриншот окна."
            } else {
                "Онлайн-монитор остановлен."
            };
            show_toast(&c.runtime, &w, msg);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_capture_monitor_screenshot(move || {
            capture_f9_screenshot(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_clear_monitor_log(move || {
            if let Ok(mut inner) = state_for(&c).lock() {
                inner.lines.clear();
                inner.shots_count = 0;
            }
            if let Some(win) = w.upgrade() {
                if let Ok(inner) = state_for(&c).lock() {
                    sync_monitor_to_ui(&win, &inner);
                }
            }
            show_toast(&c.runtime, &w, "Лента онлайн-монитора очищена.");
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_copy_monitor_log(move || {
            let text = state_for(&c)
                .lock()
                .map(|g| g.text())
                .unwrap_or_default();
            if text.trim().is_empty() {
                show_toast(&c.runtime, &w, "Лента онлайн-монитора пока пуста.");
                return;
            }
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let note = match set_clipboard_text(&text) {
                    Ok(()) => "Лог онлайн-монитора скопирован в буфер обмена.".to_string(),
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
