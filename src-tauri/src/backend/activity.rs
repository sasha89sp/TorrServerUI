//! Activity trace bridge connecting `torrserver-core` ring buffer to `UserData/Logs/` and Tauri events.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use chrono::Local;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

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
    append_log_line(userdata_dir, &ev);
    let _ = app.emit("asrx://activity", &ev);
    ev
}
