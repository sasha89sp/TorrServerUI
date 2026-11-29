use chrono::Local;
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use torrserver_core::{DiagnosticEvent, LogLevel};

const MAX_LOG_FILE_BYTES: u64 = 1_048_576; // 1 MB rotation threshold
const MAX_MEMORY_EVENTS: usize = 300;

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

        let Ok(mut inner) = self.inner.lock() else {
            return;
        };

        if inner.recent.len() >= MAX_MEMORY_EVENTS {
            inner.recent.pop_back();
        }
        inner.recent.push_front(event);

        if inner.read_only {
            return;
        }

        if let Some(parent) = inner.log_path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        if let Ok(meta) = fs::metadata(&inner.log_path) {
            if meta.len() >= MAX_LOG_FILE_BYTES {
                let rotated = inner.log_path.with_extension("log.1");
                let _ = fs::remove_file(&rotated);
                let _ = fs::rename(&inner.log_path, &rotated);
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
