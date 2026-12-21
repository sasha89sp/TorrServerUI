//! Ergonomic trace wrappers for app-layer user actions and background operations.
//! Keeps instrumented callsites 1-2 lines compact while populating the unified `ActivityStore`.

use std::future::Future;
use std::sync::Arc;
use torrserver_core::{global_activity_store, ActivityStatus};
use torrserver_infra::{with_trace, TraceHandle, TraceScope};

use crate::viewmodel::AppController;

pub fn spawn_traced<F, Fut>(
    ctrl: &Arc<AppController>,
    module: &'static str,
    action: impl Into<String>,
    source: impl Into<String>,
    build: F,
) where
    F: FnOnce(TraceScope) -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    let scope = TraceScope::start(module, action.into(), source.into());
    let trace_id = scope.id();
    ctrl.runtime.spawn(with_trace(trace_id, build(scope)));
}

pub fn record_quick_action(
    module: &str,
    status: ActivityStatus,
    step: impl AsRef<str>,
    source: impl AsRef<str>,
    detail: impl AsRef<str>,
) {
    global_activity_store().record_step(
        0,
        module,
        status,
        step.as_ref(),
        source.as_ref(),
        None,
        detail.as_ref(),
        None,
    );
}

pub fn current_or_new_trace(
    module: &'static str,
    action: impl AsRef<str>,
    source: impl AsRef<str>,
) -> TraceHandle {
    if let Some(id) = torrserver_infra::current_trace_id() {
        let _ = action.as_ref();
        global_activity_store().record_step(
            id,
            module,
            ActivityStatus::Running,
            action.as_ref(),
            source.as_ref(),
            None,
            "",
            None,
        );
        // Reuse handle pointing to existing active trace
        TraceHandle {
            trace_id: id,
            module,
            started_at: std::time::Instant::now(),
        }
    } else {
        TraceHandle::start(module, action, source)
    }
}
