//! Activity trace bridge connecting backend & frontend actions to `UserData/Logs/`,
//! persistent 10,000-event ring buffer (`activity-ring.jsonl`), and Tauri events.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

pub use crate::backend::activity_store::{
    read_log_source_lines, sanitize_log_text, write_unified_log_bundle, MAX_ACTIVITY_RING,
};
use crate::backend::activity_store::{clear_persisted_ring, load_persisted_ring};
use crate::backend::activity_writer::enqueue_activity_write;

static ACTIVITY_RING: OnceLock<Mutex<VecDeque<TauriActivityEvent>>> = OnceLock::new();
static NEXT_EVENT_ID: AtomicU64 = AtomicU64::new(0);

fn ring() -> &'static Mutex<VecDeque<TauriActivityEvent>> {
    ACTIVITY_RING.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_ACTIVITY_RING.min(1024))))
}

fn next_unique_id(now_ms: i64) -> u64 {
    let base = (now_ms.max(0) as u64).saturating_mul(1000);
    loop {
        let cur = NEXT_EVENT_ID.load(Ordering::Relaxed);
        let candidate = if base > cur { base } else { cur.saturating_add(1) };
        if NEXT_EVENT_ID
            .compare_exchange_weak(cur, candidate, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            return candidate;
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshot_path: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClientActivityPayload {
    pub module: String,
    pub status: String,
    pub action_title: String,
    pub message: String,
    pub source: Option<String>,
    pub duration_ms: Option<u64>,
    pub trace_id: Option<String>,
    pub details: Option<String>,
    pub update_key: Option<String>,
}

/// Loads up to 10,000 persisted events from `UserData/Logs/activity-ring.jsonl` on app startup.
pub fn init_activity_store(userdata_dir: &Path) {
    let loaded = load_persisted_ring(userdata_dir);
    let max_id = loaded.iter().map(|e| e.id).max().unwrap_or(0);
    if max_id > NEXT_EVENT_ID.load(Ordering::Relaxed) {
        NEXT_EVENT_ID.store(max_id, Ordering::Relaxed);
    }
    if let Ok(mut guard) = ring().lock() {
        *guard = loaded;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn emit_activity_detailed(
    app: &AppHandle,
    userdata_dir: &Path,
    module: &str,
    status: &str,
    action_title: &str,
    message: &str,
    source: &str,
    duration_ms: u64,
    trace_id: Option<String>,
    details: Option<String>,
    update_key: Option<String>,
) -> TauriActivityEvent {
    emit_activity_with_screenshot(
        app,
        userdata_dir,
        module,
        status,
        action_title,
        message,
        source,
        duration_ms,
        trace_id,
        details,
        update_key,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn emit_activity_with_screenshot(
    app: &AppHandle,
    userdata_dir: &Path,
    module: &str,
    status: &str,
    action_title: &str,
    message: &str,
    source: &str,
    duration_ms: u64,
    trace_id: Option<String>,
    details: Option<String>,
    update_key: Option<String>,
    screenshot_path: Option<String>,
) -> TauriActivityEvent {
    let now_ms = chrono::Utc::now().timestamp_millis();
    let id = next_unique_id(now_ms);
    let sanitize_tid = |s: &str| -> String {
        let mut out = String::with_capacity(s.len());
        let mut prev_dash = false;
        for ch in s.trim().to_lowercase().chars() {
            if ch.is_alphanumeric() || ch == '_' {
                out.push(ch);
                prev_dash = false;
            } else if !prev_dash && !out.is_empty() {
                out.push('-');
                prev_dash = true;
            }
        }
        out.trim_matches('-').to_string()
    };
    let tid = trace_id
        .map(|s| sanitize_tid(&s))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("tr-{}-{id}", sanitize_tid(module)));
    let ev = TauriActivityEvent {
        id,
        trace_id: tid,
        action_title: sanitize_log_text(action_title),
        module: module.trim().to_string(),
        status: status.trim().to_lowercase(),
        message: sanitize_log_text(message),
        source: sanitize_log_text(source),
        timestamp_ms: now_ms,
        duration_ms,
        details: details
            .map(|d| sanitize_log_text(&d))
            .filter(|d| !d.trim().is_empty()),
        update_key: update_key.filter(|k| !k.trim().is_empty()),
        screenshot_path: screenshot_path.filter(|p| !p.trim().is_empty()),
    };

    if let Ok(mut guard) = ring().lock() {
        let updated = if let Some(ref ukey) = ev.update_key {
            if let Some(existing) = guard
                .iter_mut()
                .rev()
                .find(|x| x.update_key.as_deref() == Some(ukey.as_str()) && x.trace_id == ev.trace_id)
            {
                *existing = ev.clone();
                true
            } else {
                false
            }
        } else {
            false
        };
        if !updated {
            if guard.len() >= MAX_ACTIVITY_RING {
                guard.pop_front();
            }
            guard.push_back(ev.clone());
        }
    }

    let urgent = ev.status == "error";
    enqueue_activity_write(userdata_dir.to_path_buf(), ev.clone(), urgent);
    let _ = app.emit("asrx://activity", &ev);
    ev
}

#[allow(clippy::too_many_arguments)]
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
    emit_activity_detailed(
        app,
        userdata_dir,
        module,
        status,
        action_title,
        message,
        source,
        duration_ms,
        trace_id,
        None,
        None,
    )
}

pub fn emit_client_activity(
    app: &AppHandle,
    userdata_dir: &Path,
    payload: ClientActivityPayload,
) -> TauriActivityEvent {
    emit_activity_detailed(
        app,
        userdata_dir,
        &payload.module,
        &payload.status,
        &payload.action_title,
        &payload.message,
        payload.source.as_deref().unwrap_or("UI"),
        payload.duration_ms.unwrap_or(0),
        payload.trace_id,
        payload.details,
        payload.update_key,
    )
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

pub fn clear_activity_ring_persisted(userdata_dir: &Path) {
    crate::backend::activity_writer::flush_activity_writer();
    clear_activity_ring();
    clear_persisted_ring(userdata_dir);
}

pub fn read_app_log_tail(userdata_dir: &Path, max_lines: usize) -> Vec<String> {
    read_log_source_lines(userdata_dir, "app", max_lines)
}

pub fn read_crash_log(userdata_dir: &Path) -> (bool, String) {
    let lines = read_log_source_lines(userdata_dir, "crash", 40);
    if lines.is_empty() {
        (false, String::new())
    } else {
        (true, lines.join("\n"))
    }
}

pub fn clear_crash_log_files(userdata_dir: &Path) -> bool {
    let mut removed = false;
    for p in [
        userdata_dir.join("Logs").join("crash.log"),
        userdata_dir.join("crash.log"),
    ] {
        if p.is_file() && std::fs::remove_file(&p).is_ok() {
            removed = true;
        }
    }
    removed
}
