//! Activity trace bridge connecting backend actions to `UserData/Logs/`, in-memory ring buffer, and Tauri events.

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use chrono::Local;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

const MAX_ACTIVITY_RING: usize = 300;

static ACTIVITY_RING: OnceLock<Mutex<VecDeque<TauriActivityEvent>>> = OnceLock::new();

fn ring() -> &'static Mutex<VecDeque<TauriActivityEvent>> {
    ACTIVITY_RING.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_ACTIVITY_RING)))
}

#[derive(Debug, Clone, Serialize)]
pub struct TauriActivityEvent {
    pub id: u64,
    pub trace_id: String,
    pub action_title: String,
    pub module: String,
    pub status: String,
    pub message: String,
    pub source: String,
    pub timestamp_ms: i64,
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_key: Option<String>,
}

fn append_log_line(userdata_dir: &Path, ev: &TauriActivityEvent) {
    let logs_dir = userdata_dir.join("Logs");
    if fs::create_dir_all(&logs_dir).is_err() {
        return;
    }
    let log_path = logs_dir.join("torrserver-ui.log");
    let ts = Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
    let line = format!(
        "[{ts}] [{}] [{}] [{}] {} ({} ms) | {}\n",
        ev.status.to_uppercase(),
        ev.module,
        ev.source,
        ev.message,
        ev.duration_ms,
        ev.trace_id
    );
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = file.write_all(line.as_bytes());
    }
}

pub fn emit_activity(
    app: &AppHandle,
    userdata_dir: &Path,
    module: &str,
    status: &str,
    action_title: &str,
    message: &str,
    source: &str,
    duration_ms: u64,
    trace_id: Option<String>,
) -> TauriActivityEvent {
    let now_ms = chrono::Utc::now().timestamp_millis();
    let tid = trace_id.unwrap_or_else(|| format!("tr-{}-{now_ms}", module.to_lowercase()));
    let ev = TauriActivityEvent {
        id: now_ms as u64,
        trace_id: tid,
        action_title: action_title.to_string(),
        module: module.to_string(),
        status: status.to_string(),
        message: message.to_string(),
        source: source.to_string(),
        timestamp_ms: now_ms,
        duration_ms,
        details: None,
        update_key: None,
    };
    if let Ok(mut guard) = ring().lock() {
        if guard.len() >= MAX_ACTIVITY_RING {
            guard.pop_front();
        }
        guard.push_back(ev.clone());
    }
    append_log_line(userdata_dir, &ev);
    let _ = app.emit("asrx://activity", &ev);
    ev
}

pub fn get_activity_ring() -> Vec<TauriActivityEvent> {
    ring()
        .lock()
        .map(|g| g.iter().cloned().collect())
        .unwrap_or_default()
}

pub fn clear_activity_ring() {
    if let Ok(mut guard) = ring().lock() {
        guard.clear();
    }
}

pub fn read_app_log_tail(userdata_dir: &Path, max_lines: usize) -> Vec<String> {
    let log_path = userdata_dir.join("Logs").join("torrserver-ui.log");
    let Ok(raw) = fs::read_to_string(&log_path) else {
        return Vec::new();
    };
    let all: Vec<String> = raw.lines().map(ToString::to_string).collect();
    if all.len() <= max_lines {
        all
    } else {
        all[all.len() - max_lines..].to_vec()
    }
}

pub fn read_crash_log(userdata_dir: &Path) -> (bool, String) {
    let candidates = [
        userdata_dir.join("Logs").join("crash.log"),
        userdata_dir.join("crash.log"),
    ];
    for p in candidates {
        if let Ok(raw) = fs::read_to_string(&p) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                let tail: Vec<&str> = trimmed.lines().rev().take(40).collect();
                let ordered: Vec<&str> = tail.into_iter().rev().collect();
                return (true, ordered.join("\n"));
            }
        }
    }
    (false, String::new())
}

pub fn clear_crash_log_files(userdata_dir: &Path) -> bool {
    let mut removed = false;
    for p in [
        userdata_dir.join("Logs").join("crash.log"),
        userdata_dir.join("crash.log"),
    ] {
        if p.is_file() && fs::remove_file(&p).is_ok() {
            removed = true;
        }
    }
    removed
}
