//! Unified single in-memory ring-buffer activity & trace store (Argus Real Monitor + StatusBar).
//! Strictly bounded to avoid RAM growth (`MAX_ACTIVITY_EVENTS`, `MAX_ACTIVITY_TRACES`) and
//! supports in-place upserts via `update_key` so progress updates (`12% -> 13%`) never flood the buffer.

use chrono::Local;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

pub use crate::activity_types::{
    classify_logger_message, format_duration_compact_ru, format_event_disk_line,
    ActivityDiskHook, ActivityEvent, ActivityFilter, ActivityStatus, ActivityStatusBarSummary,
    ActivityTraceSummary, MAX_ACTIVITY_EVENTS, MAX_ACTIVITY_TRACES,
};
use crate::activity_types::{
    clamp_chars, TraceMeta, MAX_DETAIL_CHARS, MAX_TITLE_CHARS,
};

pub(crate) struct StoreInner {
    pub(crate) next_trace_id: u64,
    pub(crate) next_event_id: u64,
    pub(crate) events: VecDeque<ActivityEvent>,
    pub(crate) traces: VecDeque<TraceMeta>,
    pub(crate) trace_index: HashMap<u64, usize>,
    pub(crate) disk_hook: Option<ActivityDiskHook>,
}

impl StoreInner {
    fn new() -> Self {
        Self {
            next_trace_id: 1,
            next_event_id: 1,
            events: VecDeque::with_capacity(MAX_ACTIVITY_EVENTS),
            traces: VecDeque::with_capacity(MAX_ACTIVITY_TRACES),
            trace_index: HashMap::new(),
            disk_hook: None,
        }
    }

    fn rebuild_trace_index(&mut self) {
        self.trace_index.clear();
        for (idx, tr) in self.traces.iter().enumerate() {
            self.trace_index.insert(tr.trace_id, idx);
        }
    }

    fn push_trace_meta(&mut self, meta: TraceMeta) {
        if self.traces.len() >= MAX_ACTIVITY_TRACES {
            self.traces.pop_front();
            self.rebuild_trace_index();
        }
        let idx = self.traces.len();
        self.trace_index.insert(meta.trace_id, idx);
        self.traces.push_back(meta);
    }

    fn find_trace_mut(&mut self, trace_id: u64) -> Option<&mut TraceMeta> {
        let idx = *self.trace_index.get(&trace_id)?;
        self.traces.get_mut(idx)
    }
}

pub struct ActivityStore {
    pub(crate) inner: Mutex<StoreInner>,
    revision: AtomicU64,
}

impl Default for ActivityStore {
    fn default() -> Self {
        Self::new()
    }
}

pub fn global_activity_store() -> &'static ActivityStore {
    static STORE: OnceLock<ActivityStore> = OnceLock::new();
    STORE.get_or_init(ActivityStore::new)
}

impl ActivityStore {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(StoreInner::new()),
            revision: AtomicU64::new(1),
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    fn bump(&self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    pub fn set_disk_hook(&self, hook: Option<ActivityDiskHook>) {
        if let Ok(mut g) = self.inner.lock() {
            g.disk_hook = hook;
        }
    }

    pub fn start_trace(&self, module: &str, action: &str, source: &str) -> u64 {
        let now_dt = Local::now();
        let now_str = now_dt.format("%H:%M:%S%.3f").to_string();
        let now_ms = now_dt.timestamp_millis();
        let mod_clean = clamp_chars(module, 36);
        let act_clean = clamp_chars(action, MAX_TITLE_CHARS);
        let src_clean = clamp_chars(source, 64);

        let (trace_id, disk_line, hook) = {
            let Ok(mut g) = self.inner.lock() else {
                return 0;
            };
            let tid = g.next_trace_id;
            g.next_trace_id = g.next_trace_id.saturating_add(1);
            let eid = g.next_event_id;
            g.next_event_id = g.next_event_id.saturating_add(1);

            g.push_trace_meta(TraceMeta {
                trace_id: tid,
                action: act_clean.clone(),
                module: mod_clean.clone(),
                started_at: now_str.clone(),
                started_instant: Instant::now(),
                finished_at_instant: None,
                status: ActivityStatus::Running,
                total_steps: 1,
                retries_count: 0,
                errors_count: 0,
                current_step: "Старт операции".to_string(),
                current_source: src_clean.clone(),
                last_elapsed_ms: 0,
                finished: false,
            });

            let ev = ActivityEvent {
                id: eid,
                trace_id: tid,
                action: act_clean,
                timestamp: now_str,
                timestamp_ms: now_ms,
                module: mod_clean,
                status: ActivityStatus::Running,
                step: "Старт операции".to_string(),
                source: src_clean,
                duration_ms: Some(0),
                detail: String::new(),
                update_key: Some(format!("__start_{tid}")),
            };
            if g.events.len() >= MAX_ACTIVITY_EVENTS {
                g.events.pop_front();
            }
            let line = format_event_disk_line(&ev);
            g.events.push_back(ev);
            (tid, line, g.disk_hook.clone())
        };
        self.bump();
        if let Some(cb) = hook {
            cb(&disk_line);
        }
        trace_id
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_step(
        &self,
        trace_id: u64,
        module: &str,
        status: ActivityStatus,
        step: &str,
        source: &str,
        duration_ms: Option<u64>,
        detail: &str,
        update_key: Option<&str>,
    ) {
        let step_clean = clamp_chars(step, MAX_TITLE_CHARS);
        if step_clean.is_empty() {
            return;
        }
        let mod_clean = clamp_chars(module, 36);
        let src_clean = clamp_chars(source, 64);
        let det_clean = clamp_chars(detail, MAX_DETAIL_CHARS);
        let now_dt = Local::now();
        let now_str = now_dt.format("%H:%M:%S%.3f").to_string();
        let now_ms = now_dt.timestamp_millis();

        let (disk_line, hook) = {
            let Ok(mut g) = self.inner.lock() else {
                return;
            };
            let action_label = if trace_id > 0 {
                g.find_trace_mut(trace_id)
                    .map(|tr| tr.action.clone())
                    .unwrap_or_else(|| mod_clean.clone())
            } else {
                "Фоновый поток / Сессия".to_string()
            };

            let mut updated_existing = false;
            let mut emitted_line = String::new();

            if let Some(ukey) = update_key.filter(|k| !k.trim().is_empty()) {
                for ev in g.events.iter_mut().rev() {
                    if ev.trace_id == trace_id && ev.update_key.as_deref() == Some(ukey) {
                        ev.timestamp = now_str.clone();
                        ev.timestamp_ms = now_ms;
                        ev.status = status;
                        ev.step = step_clean.clone();
                        if !src_clean.is_empty() {
                            ev.source = src_clean.clone();
                        }
                        if duration_ms.is_some() {
                            ev.duration_ms = duration_ms;
                        }
                        if !det_clean.is_empty() {
                            ev.detail = det_clean.clone();
                        }
                        updated_existing = true;
                        emitted_line = format_event_disk_line(ev);
                        break;
                    }
                }
            }

            if let Some(tr) = g.find_trace_mut(trace_id) {
                if !updated_existing {
                    tr.total_steps = tr.total_steps.saturating_add(1);
                }
                if status == ActivityStatus::Retry {
                    tr.retries_count = tr.retries_count.saturating_add(1);
                } else if status == ActivityStatus::Error {
                    tr.errors_count = tr.errors_count.saturating_add(1);
                }
                tr.current_step = step_clean.clone();
                if !src_clean.is_empty() {
                    tr.current_source = src_clean.clone();
                }
                tr.last_elapsed_ms = tr.started_instant.elapsed().as_millis() as u64;
                if !tr.finished && matches!(status, ActivityStatus::Retry | ActivityStatus::Running) {
                    tr.status = ActivityStatus::Running;
                }
            }

            if !updated_existing {
                let eid = g.next_event_id;
                g.next_event_id = g.next_event_id.saturating_add(1);
                let ev = ActivityEvent {
                    id: eid,
                    trace_id,
                    action: action_label,
                    timestamp: now_str,
                    timestamp_ms: now_ms,
                    module: mod_clean,
                    status,
                    step: step_clean,
                    source: src_clean,
                    duration_ms,
                    detail: det_clean,
                    update_key: update_key.map(|s| s.to_string()),
                };
                if g.events.len() >= MAX_ACTIVITY_EVENTS {
                    g.events.pop_front();
                }
                emitted_line = format_event_disk_line(&ev);
                g.events.push_back(ev);
            }
            (emitted_line, if updated_existing { None } else { g.disk_hook.clone() })
        };

        self.bump();
        if let Some(cb) = hook {
            cb(&disk_line);
        }
    }

    pub fn finish_trace(
        &self,
        trace_id: u64,
        status: ActivityStatus,
        step: &str,
        source: &str,
        detail: &str,
    ) {
        if trace_id == 0 {
            return;
        }
        let now_dt = Local::now();
        let now_str = now_dt.format("%H:%M:%S%.3f").to_string();
        let now_ms = now_dt.timestamp_millis();
        let step_clean = clamp_chars(step, MAX_TITLE_CHARS);
        let src_clean = clamp_chars(source, 64);
        let det_clean = clamp_chars(detail, MAX_DETAIL_CHARS);

        let (disk_line, hook) = {
            let Ok(mut g) = self.inner.lock() else {
                return;
            };
            let Some(tr) = g.find_trace_mut(trace_id) else {
                return;
            };
            if tr.finished {
                return;
            }
            let elapsed = tr.started_instant.elapsed().as_millis() as u64;
            tr.finished = true;
            tr.finished_at_instant = Some(Instant::now());
            tr.last_elapsed_ms = elapsed;
            tr.status = status;
            if status == ActivityStatus::Error {
                tr.errors_count = tr.errors_count.saturating_add(1);
            }
            let mod_name = tr.module.clone();
            let act_name = tr.action.clone();
            let final_step = if step_clean.is_empty() {
                status.label_ru().to_string()
            } else {
                step_clean
            };
            let final_src = if src_clean.is_empty() {
                tr.current_source.clone()
            } else {
                src_clean
            };
            tr.current_step = final_step.clone();
            tr.current_source = final_src.clone();
            tr.total_steps = tr.total_steps.saturating_add(1);

            let eid = g.next_event_id;
            g.next_event_id = g.next_event_id.saturating_add(1);
            let ev = ActivityEvent {
                id: eid,
                trace_id,
                action: act_name,
                timestamp: now_str,
                timestamp_ms: now_ms,
                module: mod_name,
                status,
                step: final_step,
                source: final_src,
                duration_ms: Some(elapsed),
                detail: det_clean,
                update_key: None,
            };
            if g.events.len() >= MAX_ACTIVITY_EVENTS {
                g.events.pop_front();
            }
            let line = format_event_disk_line(&ev);
            g.events.push_back(ev);
            (line, g.disk_hook.clone())
        };
        self.bump();
        if let Some(cb) = hook {
            cb(&disk_line);
        }
    }

    pub fn clear(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.events.clear();
            g.traces.clear();
            g.trace_index.clear();
        }
        self.bump();
    }
}

#[cfg(test)]
#[path = "activity_tests.rs"]
mod tests;
