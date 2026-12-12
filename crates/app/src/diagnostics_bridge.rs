use chrono::Local;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use torrserver_core::{
    filter_diagnostic_logs, format_bytes, BottleneckReport, CrashLogStatus, ProfilerSample,
    SelfCheckItem, SlowOpRecord,
};
use torrserver_infra::{clear_crash_log, export_text_artifact, inspect_crash_log};
use torrserver_platform::{open_url_in_browser, set_clipboard_text};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{DiagnosticLogRow, DiagnosticsState, MainWindow};

use crate::diagnostics_tasks::{
    check_app_updates_action, check_matrix_updates_action, compose_markdown_snapshot,
    format_self_checks_text, run_self_check_action,
};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub struct DiagnosticsContext {
    pub log_level_filter: Mutex<i32>,
    pub log_search_query: Mutex<String>,
    pub last_checks: Mutex<Vec<SelfCheckItem>>,
    pub last_profiler: Mutex<ProfilerSample>,
    pub last_bottleneck: Mutex<Option<BottleneckReport>>,
    pub slow_ops: Mutex<VecDeque<SlowOpRecord>>,
    pub peak_cpu: Mutex<f32>,
    pub peak_ui_ram: Mutex<u64>,
    pub peak_matrix_ram: Mutex<u64>,
    pub last_crash: Mutex<CrashLogStatus>,
    pub last_update_url: Mutex<String>,
    pub last_matrix_update_url: Mutex<String>,
}

impl Default for DiagnosticsContext {
    fn default() -> Self {
        Self {
            log_level_filter: Mutex::new(0),
            log_search_query: Mutex::new(String::new()),
            last_checks: Mutex::new(Vec::new()),
            last_profiler: Mutex::new(ProfilerSample::default()),
            last_bottleneck: Mutex::new(None),
            slow_ops: Mutex::new(VecDeque::with_capacity(32)),
            peak_cpu: Mutex::new(0.0),
            peak_ui_ram: Mutex::new(0),
            peak_matrix_ram: Mutex::new(0),
            last_crash: Mutex::new(CrashLogStatus::default()),
            last_update_url: Mutex::new(String::new()),
            last_matrix_update_url: Mutex::new(String::new()),
        }
    }
}

impl DiagnosticsContext {
    /// Records any operation slower than 100ms into the diagnostics bottleneck ring buffer.
    pub fn record_slow_op(&self, operation: impl Into<String>, duration_ms: u64) {
        if duration_ms < 100 {
            return;
        }
        let rec = SlowOpRecord {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            operation: operation.into(),
            duration_ms,
        };
        if let Ok(mut guard) = self.slow_ops.lock() {
            guard.push_front(rec);
            while guard.len() > 30 {
                guard.pop_back();
            }
        }
    }

    pub fn snapshot_slow_ops(&self) -> Vec<SlowOpRecord> {
        self.slow_ops
            .lock()
            .map(|g| g.iter().cloned().collect())
            .unwrap_or_default()
    }
}

pub fn push_filtered_logs_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let level = ctrl.diag.log_level_filter.lock().map(|g| *g).unwrap_or(0);
    let query = ctrl
        .diag
        .log_search_query
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let all = ctrl.logger.recent_events();
    let err_cnt = all
        .iter()
        .filter(|e| e.level == torrserver_core::LogLevel::Error)
        .count() as i32;
    let warn_cnt = all
        .iter()
        .filter(|e| e.level == torrserver_core::LogLevel::Warn)
        .count() as i32;
    let filtered = filter_diagnostic_logs(&all, level, &query);
    let rows: Vec<DiagnosticLogRow> = filtered
        .iter()
        .map(|ev| DiagnosticLogRow {
            timestamp: SharedString::from(ev.timestamp.as_str()),
            level: SharedString::from(ev.level.as_str()),
            message: SharedString::from(ev.message.as_str()),
        })
        .collect();
    let filtered_text: String = filtered
        .iter()
        .map(|ev| format!("{} [{}] {}", ev.timestamp, ev.level.as_str(), ev.message))
        .collect::<Vec<_>>()
        .join("\n");
    let ds = ui.global::<DiagnosticsState>();
    ds.set_error_count(err_cnt);
    ds.set_warn_count(warn_cnt);
    ds.set_filtered_logs(ModelRc::new(VecModel::from(rows)));
    ds.set_filtered_logs_text(SharedString::from(filtered_text));
}

pub fn refresh_crash_status_async(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let path = ctrl.storage.paths.crash_log.clone();
    let c_bg = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let status = inspect_crash_log(&path);
        if let Ok(mut g) = c_bg.diag.last_crash.lock() {
            *g = status.clone();
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                apply_crash_status_to_ui(&win, &status);
            }
        });
    });
}

pub fn apply_crash_status_to_ui(ui: &MainWindow, status: &CrashLogStatus) {
    let ds = ui.global::<DiagnosticsState>();
    ds.set_crash_exists(status.exists);
    if status.exists {
        ds.set_crash_summary(SharedString::from(format!(
            "Found ({}, {})",
            format_bytes(status.size_bytes),
            status.modified_label
        )));
        ds.set_crash_preview(SharedString::from(status.preview.as_str()));
    } else {
        ds.set_crash_summary(SharedString::from("Clean (no crash.log)"));
        ds.set_crash_preview(SharedString::from(""));
    }
}

pub fn wire_diagnostics_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ds = ui.global::<DiagnosticsState>();
    let (app_repo, matrix_repo) = ctrl
        .settings
        .lock()
        .map(|s| {
            let saved = s.update_repo.trim();
            // Migrate legacy default "YouROK/TorrServer" in About -> TorrServerUI repo.
            let app = if saved.is_empty() || saved.eq_ignore_ascii_case("YouROK/TorrServer") {
                "sasha89sp/TorrServerUI".to_string()
            } else {
                saved.to_string()
            };
            let matrix = s
                .extra
                .get("matrix_update_repo")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .unwrap_or("YouROK/TorrServer")
                .to_string();
            (app, matrix)
        })
        .unwrap_or_else(|_| {
            (
                "sasha89sp/TorrServerUI".to_string(),
                "YouROK/TorrServer".to_string(),
            )
        });
    ds.set_update_repo(SharedString::from(app_repo));
    ds.set_matrix_update_repo(SharedString::from(matrix_repo));

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_run_self_check(move || run_self_check_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_copy_self_check(move || {
            let checks = c
                .diag
                .last_checks
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            let payload = format_self_checks_text(&checks);
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let note = if payload.is_empty() {
                    "Отчёт автопроверки пока пуст.".to_string()
                } else {
                    match set_clipboard_text(&payload) {
                        Ok(()) => "Отчёт автопроверки скопирован в буфер обмена.".to_string(),
                        Err(err) => format!("Не удалось скопировать: {err}"),
                    }
                };
                show_toast(&c_bg.runtime, &w_bg, note);
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_copy_plain_text(move |text, label| {
            let payload = text.to_string();
            let lbl = label.to_string();
            if payload.trim().is_empty() {
                show_toast(&c.runtime, &w, "Нечего копировать.");
                return;
            }
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let note = match set_clipboard_text(&payload) {
                    Ok(()) => {
                        if lbl.trim().is_empty() {
                            "Текст скопирован в буфер обмена.".to_string()
                        } else {
                            format!("{lbl} скопировано в буфер обмена.")
                        }
                    }
                    Err(err) => format!("Не удалось скопировать: {err}"),
                };
                show_toast(&c_bg.runtime, &w_bg, note);
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_set_log_level_filter(move |lvl| {
            if let Ok(mut g) = c.diag.log_level_filter.lock() {
                *g = lvl;
            }
            if let Some(win) = w.upgrade() {
                win.global::<DiagnosticsState>().set_log_level_filter(lvl);
                push_filtered_logs_to_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_set_log_search_query(move |q| {
            if let Ok(mut g) = c.diag.log_search_query.lock() {
                *g = q.to_string();
            }
            if let Some(win) = w.upgrade() {
                push_filtered_logs_to_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_copy_log_line(move |line| {
            let text = line.to_string();
            if text.trim().is_empty() {
                return;
            }
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let note = match set_clipboard_text(&text) {
                    Ok(()) => "Строка журнала скопирована в буфер обмена.".to_string(),
                    Err(err) => format!("Не удалось скопировать строку: {err}"),
                };
                show_toast(&c_bg.runtime, &w_bg, note.clone());
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        win.global::<DiagnosticsState>()
                            .set_status_note(SharedString::from(note));
                    }
                });
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_copy_filtered_logs(move || {
            let level = c.diag.log_level_filter.lock().map(|g| *g).unwrap_or(0);
            let query = c
                .diag
                .log_search_query
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            let all = c.logger.recent_events();
            let filtered = filter_diagnostic_logs(&all, level, &query);
            let count = filtered.len();
            let payload: String = filtered
                .iter()
                .map(|ev| format!("{} [{}] {}", ev.timestamp, ev.level.as_str(), ev.message))
                .collect::<Vec<_>>()
                .join("\n");
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let note = if payload.is_empty() {
                    "Журнал пуст — нечего копировать.".to_string()
                } else {
                    match set_clipboard_text(&payload) {
                        Ok(()) => format!("Скопировано строк журнала: {count}"),
                        Err(err) => format!("Не удалось скопировать журнал: {err}"),
                    }
                };
                show_toast(&c_bg.runtime, &w_bg, note.clone());
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        win.global::<DiagnosticsState>()
                            .set_status_note(SharedString::from(note));
                    }
                });
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_copy_ai_snapshot(move || {
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let md = compose_markdown_snapshot(&c_bg);
                let note = match set_clipboard_text(&md) {
                    Ok(()) => {
                        c_bg.logger
                            .info("Copied AI Markdown diagnostic snapshot to clipboard");
                        "AI Markdown diagnostic snapshot copied to clipboard.".to_string()
                    }
                    Err(err) => format!("Clipboard copy failed: {err}"),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        win.global::<DiagnosticsState>()
                            .set_status_note(SharedString::from(note));
                        push_filtered_logs_to_ui(&c_bg, &win);
                    }
                });
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_export_ai_snapshot(move || {
            let dir = c.storage.paths.exports_dir.clone();
            let ro = c.storage.read_only;
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let md = compose_markdown_snapshot(&c_bg);
                let note = match export_text_artifact(&dir, "diagnostic_snapshot", "md", &md, ro) {
                    Ok(path) => {
                        let msg = format!("Exported Markdown snapshot: {}", path.display());
                        c_bg.logger.info(msg.clone());
                        msg
                    }
                    Err(err) => err,
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        win.global::<DiagnosticsState>()
                            .set_status_note(SharedString::from(note));
                        push_filtered_logs_to_ui(&c_bg, &win);
                    }
                });
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_export_profiler(move || {
            let sample = c
                .diag
                .last_profiler
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            let json = serde_json::to_string_pretty(&sample).unwrap_or_else(|_| "{}".to_string());
            let dir = c.storage.paths.exports_dir.clone();
            let ro = c.storage.read_only;
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let note = match export_text_artifact(&dir, "profiler_sample", "json", &json, ro) {
                    Ok(path) => {
                        let msg = format!("Exported profiler sample: {}", path.display());
                        c_bg.logger.info(msg.clone());
                        msg
                    }
                    Err(err) => err,
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        win.global::<DiagnosticsState>()
                            .set_status_note(SharedString::from(note));
                        push_filtered_logs_to_ui(&c_bg, &win);
                    }
                });
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_clear_crash_log(move || {
            let path = c.storage.paths.crash_log.clone();
            let ro = c.storage.read_only;
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let note = match clear_crash_log(&path, ro) {
                    Ok(()) => {
                        c_bg.logger.info("Cleared UserData/crash.log");
                        "crash.log cleared.".to_string()
                    }
                    Err(err) => err,
                };
                let status = inspect_crash_log(&path);
                if let Ok(mut g) = c_bg.diag.last_crash.lock() {
                    *g = status.clone();
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        apply_crash_status_to_ui(&win, &status);
                        win.global::<DiagnosticsState>()
                            .set_status_note(SharedString::from(note));
                        push_filtered_logs_to_ui(&c_bg, &win);
                    }
                });
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_check_app_updates(move |repo_slug| {
            check_app_updates_action(&c, w.clone(), repo_slug.to_string());
        });
    }
    {
        let c = Arc::clone(ctrl);
        ds.on_open_update_release(move || {
            let url = c
                .diag
                .last_update_url
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            if url.starts_with("https://") || url.starts_with("http://") {
                c.runtime.spawn_blocking(move || {
                    let _ = open_url_in_browser(&url);
                });
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_check_matrix_updates(move |repo_slug| {
            check_matrix_updates_action(&c, w.clone(), repo_slug.to_string());
        });
    }
    {
        let c = Arc::clone(ctrl);
        ds.on_open_matrix_update_release(move || {
            let url = c
                .diag
                .last_matrix_update_url
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            if url.starts_with("https://") || url.starts_with("http://") {
                c.runtime.spawn_blocking(move || {
                    let _ = open_url_in_browser(&url);
                });
            }
        });
    }
}

