//! Types, constants, formatting helpers, and logger classification for the unified activity store.

use std::sync::Arc;
use std::time::Instant;

use crate::LogLevel;

pub const MAX_ACTIVITY_EVENTS: usize = 1000;
pub const MAX_ACTIVITY_TRACES: usize = 200;
pub const MAX_DETAIL_CHARS: usize = 600;
pub const MAX_TITLE_CHARS: usize = 180;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ActivityStatus {
    Running = 0,
    Retry = 1,
    Skipped = 2,
    Success = 3,
    Error = 4,
    Warn = 5,
}

impl ActivityStatus {
    pub fn as_i32(self) -> i32 {
        self as i32
    }

    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Running,
            1 => Self::Retry,
            2 => Self::Skipped,
            3 => Self::Success,
            4 => Self::Error,
            5 => Self::Warn,
            _ => Self::Success,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Retry => "retry",
            Self::Skipped => "skip",
            Self::Success => "ok",
            Self::Error => "error",
            Self::Warn => "warn",
        }
    }

    pub fn from_str_loose(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "running" => Self::Running,
            "retry" => Self::Retry,
            "skip" | "skipped" => Self::Skipped,
            "ok" | "success" => Self::Success,
            "warn" | "warning" => Self::Warn,
            "error" | "err" => Self::Error,
            _ => Self::Success,
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Running => "В работе",
            Self::Retry => "Перебор",
            Self::Skipped => "Пропущено",
            Self::Success => "Успешно",
            Self::Error => "Ошибка",
            Self::Warn => "Предупр.",
        }
    }

    pub fn short_icon(self) -> &'static str {
        match self {
            Self::Running => "●",
            Self::Retry => "↻",
            Self::Skipped => "○",
            Self::Success => "✓",
            Self::Error => "✕",
            Self::Warn => "!",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ActivityEvent {
    pub id: u64,
    pub trace_id: u64,
    pub action: String,
    pub timestamp: String,
    pub timestamp_ms: i64,
    pub module: String,
    pub status: ActivityStatus,
    pub step: String,
    pub source: String,
    pub duration_ms: Option<u64>,
    pub detail: String,
    pub update_key: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ActivityTraceSummary {
    pub trace_id: u64,
    pub action: String,
    pub module: String,
    pub started_at: String,
    pub status: ActivityStatus,
    pub total_steps: u32,
    pub retries_count: u32,
    pub errors_count: u32,
    pub current_step: String,
    pub current_source: String,
    pub elapsed_ms: u64,
    pub finished: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct TraceMeta {
    pub trace_id: u64,
    pub action: String,
    pub module: String,
    pub started_at: String,
    pub started_instant: Instant,
    pub finished_at_instant: Option<Instant>,
    pub status: ActivityStatus,
    pub total_steps: u32,
    pub retries_count: u32,
    pub errors_count: u32,
    pub current_step: String,
    pub current_source: String,
    pub last_elapsed_ms: u64,
    pub finished: bool,
}

impl TraceMeta {
    pub(crate) fn to_summary(&self) -> ActivityTraceSummary {
        let elapsed_ms = if self.finished {
            self.last_elapsed_ms
        } else {
            self.started_instant.elapsed().as_millis() as u64
        };
        ActivityTraceSummary {
            trace_id: self.trace_id,
            action: self.action.clone(),
            module: self.module.clone(),
            started_at: self.started_at.clone(),
            status: self.status,
            total_steps: self.total_steps,
            retries_count: self.retries_count,
            errors_count: self.errors_count,
            current_step: self.current_step.clone(),
            current_source: self.current_source.clone(),
            elapsed_ms,
            finished: self.finished,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ActivityStatusBarSummary {
    pub has_activity: bool,
    pub active_count: usize,
    pub status: ActivityStatus,
    pub label: String,
    pub step_counter: String,
    pub elapsed_text: String,
    pub current_trace_id: u64,
    pub pulse_active: bool,
}

impl Default for ActivityStatusBarSummary {
    fn default() -> Self {
        Self {
            has_activity: false,
            active_count: 0,
            status: ActivityStatus::Skipped,
            label: "Готово • Ожидание".to_string(),
            step_counter: String::new(),
            elapsed_text: String::new(),
            current_trace_id: 0,
            pulse_active: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ActivityFilter {
    pub search: String,
    pub status_filter: i32, // 0=Все, 1=В работе, 2=Перебор/Предупр., 3=Ошибки, 4=Успех
    pub module_filter: String,
    pub trace_id_focus: Option<u64>,
}

pub type ActivityDiskHook = Arc<dyn Fn(&str) + Send + Sync>;

pub(crate) fn clamp_chars(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    let count = trimmed.chars().count();
    if count <= max_chars {
        trimmed.to_string()
    } else {
        let head: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

pub fn format_duration_compact_ru(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms} мс")
    } else if ms < 60_000 {
        format!("{:.1} с", (ms as f64) / 1000.0)
    } else {
        let secs = ms / 1000;
        format!("{}м {:02}с", secs / 60, secs % 60)
    }
}

pub fn format_event_disk_line(ev: &ActivityEvent) -> String {
    let dur = ev
        .duration_ms
        .map(|d| format!(" (+{})", format_duration_compact_ru(d)))
        .unwrap_or_default();
    let tr = if ev.trace_id > 0 {
        format!(" #{}", ev.trace_id)
    } else {
        String::new()
    };
    let src = if ev.source.is_empty() {
        String::new()
    } else {
        format!(" [{}]", ev.source)
    };
    let det = if ev.detail.is_empty() {
        String::new()
    } else {
        format!(" — {}", ev.detail)
    };
    format!(
        "[{}] [{}]{} [{}]{} {}{}{}",
        ev.timestamp,
        ev.status.label_ru(),
        tr,
        ev.module,
        src,
        ev.step,
        dur,
        det
    )
}

pub fn classify_logger_message(level: LogLevel, msg: &str) -> (&'static str, ActivityStatus) {
    let low = msg.to_ascii_lowercase();
    let module = if low.contains("music")
        || low.contains("wave")
        || low.contains("волна")
        || low.contains("музык")
        || low.contains("yt-dlp")
        || low.contains("audius")
        || low.contains("soundcloud")
        || low.contains("hitmotop")
        || low.contains("sefon")
        || low.contains("drivemusic")
    {
        "Музыка"
    } else if low.contains("search")
        || low.contains("jacred")
        || low.contains("rutor")
        || low.contains("rutracker")
        || low.contains("поиск")
    {
        "Поиск"
    } else if low.contains("webdav") || low.contains("sync") || low.contains("backup") {
        "WebDAV"
    } else if low.contains("vpn")
        || low.contains("tor ")
        || low.contains("tor:")
        || low.contains("amnezia")
        || low.contains("wireproxy")
        || low.contains("proxy")
        || low.contains("bridge")
    {
        "Сеть"
    } else if low.contains("matrix") || low.contains("torrserver") || low.contains("engine") {
        "Сервер"
    } else if low.contains("dlna") || low.contains("smart tv") || low.contains("renderer") {
        "Smart TV"
    } else if low.contains("rqbit")
        || low.contains("aria2")
        || low.contains("download")
        || low.contains("загруз")
    {
        "Загрузчик"
    } else if low.contains("mpv") || low.contains("player") || low.contains("плеер") {
        "Плеер"
    } else {
        "Система"
    };

    let status = match level {
        LogLevel::Error => ActivityStatus::Error,
        LogLevel::Warn => ActivityStatus::Warn,
        LogLevel::Info => {
            if low.contains("skip") || low.contains("не найден") || low.contains("пуст") {
                ActivityStatus::Skipped
            } else {
                ActivityStatus::Success
            }
        }
    };
    (module, status)
}
