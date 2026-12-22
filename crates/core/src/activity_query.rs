//! Read/projection queries on `ActivityStore` (status bar pill, popover, filtered table).

use crate::activity_log::ActivityStore;
use crate::activity_types::{
    format_duration_compact_ru, format_event_disk_line, ActivityEvent, ActivityFilter,
    ActivityStatus, ActivityStatusBarSummary, ActivityTraceSummary, TraceMeta,
};

impl ActivityStore {
    pub fn snapshot_status_bar(&self) -> ActivityStatusBarSummary {
        let Ok(g) = self.inner.lock() else {
            return ActivityStatusBarSummary::default();
        };
        let running: Vec<&TraceMeta> = g.traces.iter().filter(|t| !t.finished).collect();
        if let Some(latest) = running.last() {
            let elapsed_ms = latest.started_instant.elapsed().as_millis() as u64;
            let text_src = if latest.current_source.is_empty() {
                latest.module.as_str()
            } else {
                latest.current_source.as_str()
            };
            return ActivityStatusBarSummary {
                has_activity: true,
                active_count: running.len(),
                status: ActivityStatus::Running,
                label: format!("{text_src}: {}", latest.current_step),
                step_counter: format!("ш.{}", latest.total_steps),
                elapsed_text: format_duration_compact_ru(elapsed_ms),
                current_trace_id: latest.trace_id,
                pulse_active: true,
            };
        }
        if let Some(last_tr) = g.traces.back() {
            let recent_finish = last_tr
                .finished_at_instant
                .map(|t| t.elapsed().as_secs() <= 12)
                .unwrap_or(false);
            let label = if last_tr.status == ActivityStatus::Error {
                format!("Ошибка: {}", last_tr.current_step)
            } else {
                format!("{} • {}", last_tr.action, last_tr.current_step)
            };
            return ActivityStatusBarSummary {
                has_activity: true,
                active_count: 0,
                status: last_tr.status,
                label,
                step_counter: format!("{} ш.", last_tr.total_steps),
                elapsed_text: format_duration_compact_ru(last_tr.last_elapsed_ms),
                current_trace_id: last_tr.trace_id,
                pulse_active: recent_finish && last_tr.status == ActivityStatus::Error,
            };
        }
        if let Some(last_ev) = g.events.back() {
            return ActivityStatusBarSummary {
                has_activity: true,
                active_count: 0,
                status: last_ev.status,
                label: format!("{}: {}", last_ev.module, last_ev.step),
                step_counter: format!("{} соб.", g.events.len()),
                elapsed_text: String::new(),
                current_trace_id: last_ev.trace_id,
                pulse_active: false,
            };
        }
        ActivityStatusBarSummary::default()
    }

    pub fn snapshot_popup(&self, show_recent: bool) -> (Option<ActivityTraceSummary>, Vec<ActivityEvent>) {
        let Ok(g) = self.inner.lock() else {
            return (None, Vec::new());
        };
        if show_recent {
            let recent: Vec<ActivityEvent> = g.events.iter().rev().take(60).cloned().collect();
            let tr = g.traces.back().map(TraceMeta::to_summary);
            return (tr, recent);
        }
        let target = g
            .traces
            .iter()
            .rev()
            .find(|t| !t.finished)
            .or_else(|| g.traces.back());
        if let Some(tr) = target {
            let tid = tr.trace_id;
            let evs: Vec<ActivityEvent> = g
                .events
                .iter()
                .filter(|e| e.trace_id == tid)
                .cloned()
                .collect();
            return (Some(tr.to_summary()), evs);
        }
        let evs: Vec<ActivityEvent> = g.events.iter().rev().take(40).cloned().collect();
        (None, evs)
    }

    pub fn snapshot_filtered(
        &self,
        filter: &ActivityFilter,
    ) -> (Vec<ActivityTraceSummary>, Vec<ActivityEvent>) {
        let Ok(g) = self.inner.lock() else {
            return (Vec::new(), Vec::new());
        };
        let q = filter.search.trim().to_lowercase();
        let mod_f = filter.module_filter.trim();
        let filter_mod = !mod_f.is_empty() && mod_f != "Все";

        let events: Vec<ActivityEvent> = g
            .events
            .iter()
            .filter(|ev| {
                if let Some(tid) = filter.trace_id_focus {
                    if ev.trace_id != tid {
                        return false;
                    }
                }
                match filter.status_filter {
                    1 if ev.status != ActivityStatus::Running => return false,
                    2 if !matches!(
                        ev.status,
                        ActivityStatus::Retry | ActivityStatus::Skipped | ActivityStatus::Warn
                    ) => {
                        return false
                    }
                    3 if ev.status != ActivityStatus::Error => return false,
                    4 if ev.status != ActivityStatus::Success => return false,
                    _ => {}
                }
                if filter_mod && ev.module != mod_f {
                    return false;
                }
                if !q.is_empty() {
                    let tid_str = format!("#{}", ev.trace_id);
                    let hay = format!(
                        "{} {} {} {} {} {}",
                        tid_str, ev.action, ev.module, ev.step, ev.source, ev.detail
                    )
                    .to_lowercase();
                    if !hay.contains(&q) {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect();

        let traces: Vec<ActivityTraceSummary> = g
            .traces
            .iter()
            .rev()
            .filter(|tr| {
                if let Some(tid) = filter.trace_id_focus {
                    if tr.trace_id != tid {
                        return false;
                    }
                }
                if filter_mod && tr.module != mod_f {
                    return false;
                }
                true
            })
            .map(TraceMeta::to_summary)
            .collect();

        (traces, events)
    }

    pub fn get_trace_events_text(&self, trace_id: Option<u64>) -> String {
        let Ok(g) = self.inner.lock() else {
            return String::new();
        };
        g.events
            .iter()
            .filter(|e| trace_id.map(|id| e.trace_id == id).unwrap_or(true))
            .map(format_event_disk_line)
            .collect::<Vec<_>>()
            .join("\n")
    }
}
