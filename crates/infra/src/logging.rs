use chrono::Local;
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use torrserver_core::{DiagnosticEvent, LogLevel};

const MAX_LOG_FILE_BYTES: u64 = 10 * 1_048_576; // 10 MB rotation threshold
const MAX_LOG_ARCHIVES: usize = 5;
const MAX_MEMORY_EVENTS: usize = 300;

pub type LogMirrorHook = Arc<dyn Fn(LogLevel, &str) + Send + Sync>;

static LOG_MIRROR_HOOK: std::sync::OnceLock<Mutex<Option<LogMirrorHook>>> =
    std::sync::OnceLock::new();

/// Registers a process-wide observer called for every `AppLogger` entry (outside the logger lock).
pub fn set_log_mirror_hook(hook: LogMirrorHook) {
    let slot = LOG_MIRROR_HOOK.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = slot.lock() {
        *guard = Some(hook);
    }
}

struct LoggerInner {
    log_path: PathBuf,
    read_only: bool,
    recent: VecDeque<DiagnosticEvent>,
}

#[derive(Clone)]
pub struct AppLogger {
    inner: Arc<Mutex<LoggerInner>>,
}

impl AppLogger {
    pub fn new(log_path: PathBuf, read_only: bool) -> Self {
        Self {
            inner: Arc::new(Mutex::new(LoggerInner {
                log_path,
                read_only,
                recent: VecDeque::with_capacity(MAX_MEMORY_EVENTS),
            })),
        }
    }

    pub fn info(&self, message: impl Into<String>) {
        self.log(LogLevel::Info, message.into());
    }

    pub fn warn(&self, message: impl Into<String>) {
        self.log(LogLevel::Warn, message.into());
    }

    pub fn error(&self, message: impl Into<String>) {
        self.log(LogLevel::Error, message.into());
    }

    pub fn log(&self, level: LogLevel, message: String) {
        let timestamp = Local::now().format("%H:%M:%S").to_string();
        let event = DiagnosticEvent {
            timestamp: timestamp.clone(),
            level,
            message: message.clone(),
        };

        if let Ok(mut inner) = self.inner.lock() {
            if inner.recent.len() >= MAX_MEMORY_EVENTS {
                inner.recent.pop_back();
            }
            inner.recent.push_front(event);

            if !inner.read_only {
                if let Some(parent) = inner.log_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }

                if let Ok(meta) = fs::metadata(&inner.log_path) {
                    if meta.len() >= MAX_LOG_FILE_BYTES {
                        rotate_log_files(&inner.log_path);
                    }
                }

                if let Ok(mut file) = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&inner.log_path)
                {
                    let full_ts = Local::now().format("%Y-%m-%d %H:%M:%S");
                    let _ = writeln!(file, "{full_ts} [{}] {message}", level.as_str());
                }
            }
        }

        // Mirror every log entry to any attached observer (e.g. Online Monitor) outside our lock.
        if let Some(slot) = LOG_MIRROR_HOOK.get() {
            if let Ok(guard) = slot.lock() {
                if let Some(hook) = guard.as_ref() {
                    hook(level, &message);
                }
            }
        }
    }

    pub fn recent_events(&self) -> Vec<DiagnosticEvent> {
        self.inner
            .lock()
            .map(|inner| inner.recent.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear_recent(&self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.recent.clear();
        }
    }
}

fn rotate_log_files(base_path: &std::path::Path) {
    let ext = base_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("log");
    let archive_path = |idx: usize| base_path.with_extension(format!("{ext}.{idx}"));
    let oldest = archive_path(MAX_LOG_ARCHIVES);
    let _ = fs::remove_file(oldest);
    for idx in (1..MAX_LOG_ARCHIVES).rev() {
        let src = archive_path(idx);
        let dst = archive_path(idx + 1);
        if src.exists() {
            let _ = fs::rename(src, dst);
        }
    }
    let _ = fs::rename(base_path, archive_path(1));
}
