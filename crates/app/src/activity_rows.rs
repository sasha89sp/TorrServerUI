//! Row mapping, UI state, and StatusBar/Popover/Monitor table projection for unified activity tracking.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use torrserver_core::{
    format_duration_compact_ru, global_activity_store, ActivityEvent, ActivityFilter,
    ActivityStatus, ActivityTraceSummary,
};
use torrserver_ui::slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    ActivityMonitorRow, ActivityPopupRow, ActivityState, MainWindow, MiniConsoleState,
};

pub(crate) const MODULE_OPTIONS: &[&str] = &[
    "Все",
    "Музыка",
    "Поиск",
    "Раздачи",
    "Загрузчик",
    "Плеер",
    "Smart TV",
    "Сеть",
    "Сервер",
    "WebDAV",
    "Система",
];

pub(crate) const DEFAULT_COL_WIDTHS: [i32; 7] = [86, 172, 92, 96, 300, 144, 84];
pub(crate) const MIN_COL_WIDTHS: [i32; 7] = [66, 110, 70, 82, 160, 96, 68];

pub(crate) struct ActivityUiState {
    pub filter: ActivityFilter,
    pub grouped: bool,
    pub paused: bool,
    pub auto_scroll: bool,
    pub popup_open: bool,
    pub popup_pinned: bool,
    pub popup_recent_tab: bool,
    pub popup_expanded_id: i32,
    pub selected_id: u64,
    pub selected_trace_id: u64,
    pub collapsed_traces: HashSet<u64>,
    pub col_widths: [i32; 7],
}

impl Default for ActivityUiState {
    fn default() -> Self {
        Self {
            filter: ActivityFilter::default(),
            grouped: true,
            paused: false,
            auto_scroll: true,
            popup_open: false,
            popup_pinned: false,
            popup_recent_tab: false,
            popup_expanded_id: 0,
            selected_id: 0,
            selected_trace_id: 0,
            collapsed_traces: HashSet::new(),
            col_widths: DEFAULT_COL_WIDTHS,
        }
    }
}

static UI_STATE: OnceLock<Mutex<ActivityUiState>> = OnceLock::new();

pub(crate) fn state() -> &'static Mutex<ActivityUiState> {
    UI_STATE.get_or_init(|| Mutex::new(ActivityUiState::default()))
}

fn slow_level_for(dur_ms: Option<u64>) -> i32 {
    match dur_ms {
        Some(ms) if ms > 2000 => 2,
        Some(ms) if ms > 500 => 1,
        _ => 0,
    }
}

fn trace_id_label(tid: u64) -> SharedString {
    if tid == 0 {
        SharedString::from("Фон")
    } else {
        SharedString::from(format!("#{tid}"))
    }
}

fn event_to_monitor_row(ev: &ActivityEvent, selected_id: u64) -> ActivityMonitorRow {
    let dur_str = ev
        .duration_ms
        .map(format_duration_compact_ru)
        .unwrap_or_else(|| "—".to_string());
    ActivityMonitorRow {
        raw_id: ev.id as i32,
        raw_trace_id: ev.trace_id as i32,
        trace_id: trace_id_label(ev.trace_id),
        time: SharedString::from(ev.timestamp.as_str()),
        action: SharedString::from(ev.action.as_str()),
        module: SharedString::from(ev.module.as_str()),
        status: ev.status.as_i32(),
        step: SharedString::from(ev.step.as_str()),
        source: SharedString::from(if ev.source.is_empty() { "—" } else { ev.source.as_str() }),
        duration_text: SharedString::from(dur_str),
        slow_level: slow_level_for(ev.duration_ms),
        detail: SharedString::from(ev.detail.as_str()),
        is_group_header: false,
        group_collapsed: false,
        group_meta: SharedString::from(""),
        selected: ev.id == selected_id && selected_id > 0,
    }
}

fn build_monitor_rows(
    traces: &[ActivityTraceSummary],
    events: &[ActivityEvent],
    grouped: bool,
    collapsed: &HashSet<u64>,
    selected_id: u64,
    selected_trace_id: u64,
) -> Vec<ActivityMonitorRow> {
    if !grouped {
        let start = events.len().saturating_sub(350);
        return events[start..]
            .iter()
            .map(|ev| event_to_monitor_row(ev, selected_id))
            .collect();
    }

    let trace_map: HashMap<u64, &ActivityTraceSummary> =
        traces.iter().map(|t| (t.trace_id, t)).collect();
    let mut by_trace: HashMap<u64, Vec<&ActivityEvent>> = HashMap::new();
    let mut order: Vec<(u64, u64)> = Vec::new();

    for ev in events {
        by_trace.entry(ev.trace_id).or_default().push(ev);
    }
    for (&tid, evs) in &by_trace {
        let max_id = evs.last().map(|e| e.id).unwrap_or(0);
        order.push((max_id, tid));
    }
    order.sort_by_key(|(max_id, _)| *max_id);

    let mut out = Vec::with_capacity(events.len() + order.len());
    for (_, tid) in order {
        let Some(evs) = by_trace.get(&tid) else {
            continue;
        };
        let is_collapsed = collapsed.contains(&tid);
        if tid == 0 {
            let last_ev = evs.last().copied();
            let err_cnt = evs.iter().filter(|e| e.status == ActivityStatus::Error).count();
            let status = if err_cnt > 0 {
                ActivityStatus::Retry
            } else {
                ActivityStatus::Success
            };
            out.push(ActivityMonitorRow {
                raw_id: 0,
                raw_trace_id: 0,
                trace_id: SharedString::from("Фон"),
                time: SharedString::from(last_ev.map(|e| e.timestamp.as_str()).unwrap_or("")),
                action: SharedString::from("Фоновые события, запуск и интерфейс"),
                module: SharedString::from("Система"),
                status: status.as_i32(),
                step: SharedString::from(last_ev.map(|e| e.step.as_str()).unwrap_or("")),
                source: SharedString::from(format!("{} соб.", evs.len())),
                duration_text: SharedString::from("—"),
                slow_level: 0,
                detail: SharedString::from(""),
                is_group_header: true,
                group_collapsed: is_collapsed,
                group_meta: SharedString::from(if err_cnt > 0 {
                    format!("{} соб. • {} ош.", evs.len(), err_cnt)
                } else {
                    format!("{} соб.", evs.len())
                }),
                selected: false,
            });
            if !is_collapsed {
                let start = evs.len().saturating_sub(250);
                for ev in &evs[start..] {
                    out.push(event_to_monitor_row(ev, selected_id));
                }
            }
            continue;
        }

        if let Some(tr) = trace_map.get(&tid) {
            let dur_str = format_duration_compact_ru(tr.elapsed_ms);
            let mut meta = format!("{} ш.", tr.total_steps);
            if tr.retries_count > 0 {
                meta.push_str(&format!(" • ↻{}", tr.retries_count));
            }
            if tr.errors_count > 0 {
                meta.push_str(&format!(" • ✕{}", tr.errors_count));
            }
            out.push(ActivityMonitorRow {
                raw_id: 0,
                raw_trace_id: tid as i32,
                trace_id: trace_id_label(tid),
                time: SharedString::from(tr.started_at.as_str()),
                action: SharedString::from(tr.action.as_str()),
                module: SharedString::from(tr.module.as_str()),
                status: tr.status.as_i32(),
                step: SharedString::from(tr.current_step.as_str()),
                source: SharedString::from(if tr.current_source.is_empty() { "—" } else { tr.current_source.as_str() }),
                duration_text: SharedString::from(dur_str),
                slow_level: slow_level_for(Some(tr.elapsed_ms)),
                detail: SharedString::from(""),
                is_group_header: true,
                group_collapsed: is_collapsed,
                group_meta: SharedString::from(meta),
                selected: selected_id == 0 && selected_trace_id == tid,
            });
        }
        if !is_collapsed {
            for ev in evs {
                out.push(event_to_monitor_row(ev, selected_id));
            }
        }
    }
    out
}

pub fn sync_activity_to_ui(ui: &MainWindow, force_lists: bool) {
    let store = global_activity_store();
    let sb = store.snapshot_status_bar();
    let act = ui.global::<ActivityState>();

    act.set_sb_has_activity(sb.has_activity);
    act.set_sb_status(sb.status.as_i32());
    act.set_sb_active_count(sb.active_count as i32);
    act.set_sb_label(SharedString::from(sb.label.as_str()));
    act.set_sb_step_counter(SharedString::from(sb.step_counter.as_str()));
    act.set_sb_elapsed(SharedString::from(sb.elapsed_text.as_str()));
    act.set_sb_pulse(sb.pulse_active);
    act.set_active_traces_count(sb.active_count as i32);

    let (
        popup_open,
        popup_recent_tab,
        paused,
        grouped,
        filter,
        collapsed,
        selected_id,
        selected_trace_id,
        col_widths,
    ) = {
        let Ok(g) = state().lock() else {
            return;
        };
        (
            g.popup_open,
            g.popup_recent_tab,
            g.paused,
            g.grouped,
            g.filter.clone(),
            g.collapsed_traces.clone(),
            g.selected_id,
            g.selected_trace_id,
            g.col_widths,
        )
    };

    if popup_open {
        let (tr_opt, p_evs) = store.snapshot_popup(popup_recent_tab);
        if popup_recent_tab {
            act.set_popup_title(SharedString::from("Недавние события"));
            act.set_popup_elapsed(SharedString::from(format!("{} шт.", p_evs.len())));
            act.set_popup_trace_id(tr_opt.as_ref().map(|t| t.trace_id as i32).unwrap_or(0));
        } else if let Some(tr) = &tr_opt {
            act.set_popup_title(SharedString::from(format!("#{} • {}", tr.trace_id, tr.action)));
            act.set_popup_elapsed(SharedString::from(format_duration_compact_ru(tr.elapsed_ms)));
            act.set_popup_trace_id(tr.trace_id as i32);
        } else {
            act.set_popup_title(SharedString::from("Журнал сессии"));
            act.set_popup_elapsed(SharedString::from(""));
            act.set_popup_trace_id(0);
        }
        let rows: Vec<ActivityPopupRow> = p_evs
            .iter()
            .map(|ev| ActivityPopupRow {
                raw_id: ev.id as i32,
                raw_trace_id: ev.trace_id as i32,
                trace_id: trace_id_label(ev.trace_id),
                time: SharedString::from(ev.timestamp.as_str()),
                status: ev.status.as_i32(),
                module: SharedString::from(ev.module.as_str()),
                step: SharedString::from(ev.step.as_str()),
                source: SharedString::from(ev.source.as_str()),
                duration_text: SharedString::from(
                    ev.duration_ms.map(format_duration_compact_ru).unwrap_or_default(),
                ),
                detail: SharedString::from(ev.detail.as_str()),
            })
            .collect();
        act.set_popup_rows(ModelRc::new(VecModel::from(rows)));
    }

    let active_tab = ui.get_active_tab();
    let settings_subtab = ui.global::<MiniConsoleState>().get_settings_subtab();
    let monitor_visible = active_tab == 5 || (active_tab == 6 && settings_subtab == 12);

    if force_lists || (monitor_visible && !paused) {
        let (traces, events) = store.snapshot_filtered(&filter);
        act.set_total_events_count(events.len() as i32);
        let m_rows = build_monitor_rows(
            &traces,
            &events,
            grouped,
            &collapsed,
            selected_id,
            selected_trace_id,
        );
        act.set_rows(ModelRc::new(VecModel::from(m_rows)));

        if let Some(ev) = events.iter().find(|e| e.id == selected_id) {
            act.set_selected_header(SharedString::from(format!(
                "[{}] {} • {} • {}",
                ev.timestamp,
                ev.module,
                ev.status.label_ru(),
                ev.step
            )));
            let det = if ev.detail.is_empty() {
                format!(
                    "Действие: {}\nИсточник: {}\nЦепочка: {}",
                    ev.action,
                    if ev.source.is_empty() { "—" } else { ev.source.as_str() },
                    trace_id_label(ev.trace_id)
                )
            } else {
                ev.detail.clone()
            };
            act.set_selected_detail(SharedString::from(det));
        }
    }

    if force_lists {
        act.set_col_widths(ModelRc::new(VecModel::from(col_widths.to_vec())));
    }
}
