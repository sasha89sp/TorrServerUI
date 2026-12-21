//! Tokio task-local trace context and RAII scope helpers wrapping `ActivityStore`.
//! Any async fallback loop inside `torrserver-infra` automatically inherits the active
//! `trace_id` via `with_trace(...)` without changing existing function signatures.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use torrserver_core::{
    classify_logger_message, global_activity_store, ActivityStatus,
};

use crate::logging::set_log_mirror_hook;

tokio::task_local! {
    static TASK_TRACE_ID: u64;
}

static HOOK_ATTACHED: AtomicBool = AtomicBool::new(false);

pub fn current_trace_id() -> Option<u64> {
    TASK_TRACE_ID.try_with(|id| *id).ok().filter(|&id| id > 0)
}

pub async fn with_trace<F: Future>(trace_id: u64, fut: F) -> F::Output {
    if trace_id == 0 {
        fut.await
    } else {
        TASK_TRACE_ID.scope(trace_id, fut).await
    }
}

pub fn trace_step(
    module: &str,
    status: ActivityStatus,
    step: impl AsRef<str>,
    source: impl AsRef<str>,
    detail: impl AsRef<str>,
) {
    let tid = current_trace_id().unwrap_or(0);
    global_activity_store().record_step(
        tid,
        module,
        status,
        step.as_ref(),
        source.as_ref(),
        None,
        detail.as_ref(),
        None,
    );
}

pub fn trace_step_timed(
    module: &str,
    status: ActivityStatus,
    step: impl AsRef<str>,
    source: impl AsRef<str>,
    duration_ms: u64,
    detail: impl AsRef<str>,
) {
    let tid = current_trace_id().unwrap_or(0);
    global_activity_store().record_step(
        tid,
        module,
        status,
        step.as_ref(),
        source.as_ref(),
        Some(duration_ms),
        detail.as_ref(),
        None,
    );
}

pub fn trace_upsert(
    update_key: &str,
    module: &str,
    status: ActivityStatus,
    step: impl AsRef<str>,
    source: impl AsRef<str>,
    detail: impl AsRef<str>,
) {
    let tid = current_trace_id().unwrap_or(0);
    global_activity_store().record_step(
        tid,
        module,
        status,
        step.as_ref(),
        source.as_ref(),
        None,
        detail.as_ref(),
        Some(update_key),
    );
}

#[derive(Clone)]
pub struct TraceHandle {
    pub trace_id: u64,
    pub module: &'static str,
    started_at: Instant,
}

impl TraceHandle {
    pub fn start(module: &'static str, action: impl AsRef<str>, source: impl AsRef<str>) -> Self {
        let trace_id = global_activity_store().start_trace(module, action.as_ref(), source.as_ref());
        Self {
            trace_id,
            module,
            started_at: Instant::now(),
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.started_at.elapsed().as_millis() as u64
    }

    pub fn step(
        &self,
        status: ActivityStatus,
        step: impl AsRef<str>,
        source: impl AsRef<str>,
        detail: impl AsRef<str>,
    ) {
        global_activity_store().record_step(
            self.trace_id,
            self.module,
            status,
            step.as_ref(),
            source.as_ref(),
            Some(self.elapsed_ms()),
            detail.as_ref(),
            None,
        );
    }

    pub fn upsert(
        &self,
        update_key: &str,
        status: ActivityStatus,
        step: impl AsRef<str>,
        source: impl AsRef<str>,
        detail: impl AsRef<str>,
    ) {
        global_activity_store().record_step(
            self.trace_id,
            self.module,
            status,
            step.as_ref(),
            source.as_ref(),
            Some(self.elapsed_ms()),
            detail.as_ref(),
            Some(update_key),
        );
    }

    pub fn finish(
        &self,
        status: ActivityStatus,
        step: impl AsRef<str>,
        source: impl AsRef<str>,
        detail: impl AsRef<str>,
    ) {
        global_activity_store().finish_trace(
            self.trace_id,
            status,
            step.as_ref(),
            source.as_ref(),
            detail.as_ref(),
        );
    }
}

/// RAII wrapper ensuring early returns/cancellations never leave a trace stuck in `Running`.
pub struct TraceScope {
    handle: TraceHandle,
    finished: bool,
}

impl TraceScope {
    pub fn start(module: &'static str, action: impl AsRef<str>, source: impl AsRef<str>) -> Self {
        Self {
            handle: TraceHandle::start(module, action, source),
            finished: false,
        }
    }

    pub fn id(&self) -> u64 {
        self.handle.trace_id
    }

    pub fn handle(&self) -> TraceHandle {
        self.handle.clone()
    }

    pub fn step(
        &self,
        status: ActivityStatus,
        step: impl AsRef<str>,
        source: impl AsRef<str>,
        detail: impl AsRef<str>,
    ) {
        self.handle.step(status, step, source, detail);
    }

    pub fn upsert(
        &self,
        update_key: &str,
        status: ActivityStatus,
        step: impl AsRef<str>,
        source: impl AsRef<str>,
        detail: impl AsRef<str>,
    ) {
        self.handle.upsert(update_key, status, step, source, detail);
    }

    pub fn finish(
        mut self,
        status: ActivityStatus,
        step: impl AsRef<str>,
        source: impl AsRef<str>,
        detail: impl AsRef<str>,
    ) {
        self.finished = true;
        self.handle.finish(status, step, source, detail);
    }
}

impl Drop for TraceScope {
    fn drop(&mut self) {
        if !self.finished {
            self.handle.finish(ActivityStatus::Success, "Завершено", "", "");
        }
    }
}

/// Attaches `AppLogger` directly to the shared `ActivityStore` right at startup so pre-UI
/// events and all `INFO`/`WARN`/`ERROR` entries are captured automatically in one place.
pub fn attach_logger_to_activity_store() {
    if HOOK_ATTACHED.swap(true, Ordering::SeqCst) {
        return;
    }
    set_log_mirror_hook(std::sync::Arc::new(|level, msg| {
        if msg.starts_with("Online Monitor ") || msg.starts_with("ActivityStore ") {
            return;
        }
        let tid = current_trace_id().unwrap_or(0);
        let (module, status) = classify_logger_message(level, msg);
        global_activity_store().record_step(tid, module, status, msg, "Лог", None, "", None);
    }));
}
