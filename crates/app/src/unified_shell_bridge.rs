//! App-layer bridge for Step 2:
//! - `UnifiedTableState` (138-column master catalog, pins, multi-sort, undo stack)
//! - `UnifiedHeaderState` (3-zone header geometry, `header_widgets`, overflow `Ещё ▾`)
//! - `HeaderStatusState` (26 configurable summary metrics, live status mini-log)

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use torrserver_core::{
    compute_summary_chips, find_column_spec, master_column_catalog, preset_id_for_tab,
    ColumnGroup, ColumnPin, HeaderConfig, SummaryComputeInput, TableV2Config, WidgetPlacement,
    HEADER_WIDGET_CATALOG, MASTER_COLUMN_COUNT, SUMMARY_METRICS,
};
use torrserver_infra::{
    header_config_path, load_header_config, load_table_v2_config, save_header_config_atomic,
    save_table_v2_config_atomic, table_v2_config_path,
};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    ArgusColMeta, ArgusHeaderWidgetItem, ArgusMenuItem, ArgusSummaryItem, HeaderStatusState,
    MainWindow, UnifiedHeaderState, UnifiedTableState,
};

use crate::design_bridge::tab_index_to_id;
use crate::viewmodel::AppController;

pub struct UndoEntry {
    pub label: String,
    pub table_snapshot: TableV2Config,
}

pub struct UnifiedShellContext {
    pub table: Mutex<TableV2Config>,
    pub header: Mutex<HeaderConfig>,
    pub undo_entry: Mutex<Option<UndoEntry>>,
    pub undo_seq: Mutex<u64>,
    pub selected_rows: Mutex<HashSet<String>>,
    pub last_viewport_width: Mutex<i32>,
    pub last_header_width: Mutex<i32>,
    pub last_summary_input: Mutex<SummaryComputeInput>,
}

impl UnifiedShellContext {
    pub fn bootstrap(data_root: &std::path::Path, logger: &torrserver_infra::AppLogger) -> Self {
        let (table, t_warn) = load_table_v2_config(&table_v2_config_path(data_root));
        let (header, h_warn) = load_header_config(&header_config_path(data_root));
        if let Some(w) = t_warn {
            logger.warn(w);
        }
        if let Some(w) = h_warn {
            logger.warn(w);
        }
        Self {
            table: Mutex::new(table),
            header: Mutex::new(header),
            undo_entry: Mutex::new(None),
            undo_seq: Mutex::new(0),
            selected_rows: Mutex::new(HashSet::new()),
            last_viewport_width: Mutex::new(1120),
            last_header_width: Mutex::new(1024),
            last_summary_input: Mutex::new(SummaryComputeInput::default()),
        }
    }
}

pub fn persist_table_v2_async(ctrl: &Arc<AppController>, snapshot: TableV2Config) {
    let path = table_v2_config_path(&ctrl.storage.paths.root);
    let ro = ctrl.storage.read_only || ctrl.settings_write_locked;
    let logger = ctrl.logger.clone();
    ctrl.runtime.spawn_blocking(move || {
        if let Err(err) = save_table_v2_config_atomic(&path, &snapshot, ro) {
            if !ro {
                logger.error(format!("Failed to save table_v2_config.json: {err}"));
            }
        }
    });
}

pub fn persist_header_async(ctrl: &Arc<AppController>, snapshot: HeaderConfig) {
    let path = header_config_path(&ctrl.storage.paths.root);
    let ro = ctrl.storage.read_only || ctrl.settings_write_locked;
    let logger = ctrl.logger.clone();
    ctrl.runtime.spawn_blocking(move || {
        if let Err(err) = save_header_config_atomic(&path, &snapshot, ro) {
            if !ro {
                logger.error(format!("Failed to save header_config.json: {err}"));
            }
        }
    });
}

pub fn push_undo(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    label: &str,
    snapshot: TableV2Config,
) {
    let seq = {
        let mut s = ctrl.shell.undo_seq.lock().unwrap_or_else(|e| e.into_inner());
        *s = s.saturating_add(1);
        *s
    };
    if let Ok(mut g) = ctrl.shell.undo_entry.lock() {
        *g = Some(UndoEntry {
            label: label.to_string(),
            table_snapshot: snapshot,
        });
    }
    if let Some(win) = weak.upgrade() {
        let ut = win.global::<UnifiedTableState>();
        ut.set_undo_label(SharedString::from(label));
        ut.set_undo_visible(true);
    }
    let ctrl_t = Arc::clone(ctrl);
    let weak_t = weak.clone();
    ctrl.runtime.spawn(async move {
        tokio::time::sleep(Duration::from_secs(6)).await;
        let still_same = ctrl_t.shell.undo_seq.lock().map(|s| *s == seq).unwrap_or(false);
        if still_same {
            if let Ok(mut g) = ctrl_t.shell.undo_entry.lock() {
                *g = None;
            }
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = weak_t.upgrade() {
                    win.global::<UnifiedTableState>().set_undo_visible(false);
                }
            });
        }
    });
}

fn col_to_meta(
    cfg: &TableV2Config,
    col_id: &str,
    visible: bool,
    width_px: i32,
    pin: ColumnPin,
) -> Option<ArgusColMeta> {
    let spec = find_column_spec(col_id)?;
    let (sort_rank, sort_desc) = cfg.sort_rank(col_id);
    let has_filter = cfg.column_filters.contains_key(col_id);
    Some(ArgusColMeta {
        id: SharedString::from(spec.id),
        group_index: spec.group.as_index(),
        group_label: SharedString::from(spec.group.label_ru()),
        label: SharedString::from(spec.label),
        width_px,
        min_width_px: spec.min_width,
        priority: spec.priority as i32,
        pin_mode: pin.as_index(),
        visible,
        sortable: spec.sortable,
        filterable: spec.filterable,
        groupable: spec.groupable,
        editable: spec.editable,
        locked_left: spec.is_locked_left(),
        is_action: spec.is_action(),
        action_glyph: SharedString::from(spec.action_glyph),
        right_align: spec.right_align,
        mono: spec.mono,
        sort_rank,
        sort_desc,
        has_filter,
    })
}

pub fn sync_table_v2_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let cfg = ctrl.shell.table.lock().map(|g| g.clone()).unwrap_or_default();
    let vp_w = ctrl.shell.last_viewport_width.lock().map(|w| *w).unwrap_or(1120);
    let effective = cfg.effective_visible_columns(vp_w);

    let mut left_cols = Vec::new();
    let mut mid_cols = Vec::new();
    let mut right_cols = Vec::new();
    let (mut left_w, mut mid_w, mut right_w) = (0i32, 0i32, 0i32);

    for c in &effective {
        if let Some(meta) = col_to_meta(&cfg, &c.id, true, c.width_px, c.pin) {
            match c.pin {
                ColumnPin::Left => {
                    left_w += c.width_px;
                    left_cols.push(meta);
                }
                ColumnPin::Right => {
                    right_w += c.width_px;
                    right_cols.push(meta);
                }
                ColumnPin::None => {
                    mid_w += c.width_px;
                    mid_cols.push(meta);
                }
            }
        }
    }

    let ut = ui.global::<UnifiedTableState>();
    ut.set_total_catalog_count(MASTER_COLUMN_COUNT as i32);
    ut.set_pinned_left_columns(ModelRc::new(VecModel::from(left_cols)));
    ut.set_middle_columns(ModelRc::new(VecModel::from(mid_cols)));
    ut.set_pinned_right_columns(ModelRc::new(VecModel::from(right_cols)));
    ut.set_pinned_left_width_px(left_w);
    ut.set_middle_total_width_px(mid_w.max(200));
    ut.set_pinned_right_width_px(right_w);

    ut.set_width_mode(match cfg.width_mode {
        torrserver_core::TableWidthMode::Full => 1,
        torrserver_core::TableWidthMode::Auto => 0,
    });
    ut.set_date_format(cfg.date_format.as_index());
    ut.set_checkbox_mode(cfg.checkbox_mode.as_index());
    ut.set_heat_tints(cfg.heat_tints);
    ut.set_show_progress_bar(cfg.show_progress_bar);
    ut.set_show_sparklines(cfg.show_sparklines);
    ut.set_hover_freeze_enabled(cfg.hover_freeze);
    ut.set_active_preset(SharedString::from(cfg.active_preset.as_str()));
    ut.set_group_by_col(SharedString::from(cfg.group_by.as_deref().unwrap_or("")));

    let cur_tab = ctrl.zones.current_tab_id();
    let tab_def = preset_id_for_tab(&cur_tab);
    let mut preset_ids = vec![
        tab_def,
        "minimal",
        "basic_search_top",
        "releases",
        "offline_downloads",
        "history_favorites",
        "all_playlists",
        "music_wave_chart",
        "music_top_trackers",
        "my_tracks",
        "music_queue",
        "extended",
    ];
    let mut seen_p = HashSet::new();
    let mut presets: Vec<SharedString> = Vec::new();
    for id in preset_ids.drain(..) {
        if seen_p.insert(id.to_string()) {
            presets.push(SharedString::from(id));
        }
    }
    for name in cfg.custom_presets.keys() {
        if seen_p.insert(name.clone()) {
            presets.push(SharedString::from(name.as_str()));
        }
    }
    ut.set_preset_names(ModelRc::new(VecModel::from(presets)));

    let sel_count = ctrl.shell.selected_rows.lock().map(|s| s.len()).unwrap_or(0);
    ut.set_selected_count(sel_count as i32);
    ut.set_selected_summary_text(SharedString::from(if sel_count > 0 {
        format!("Выбрано: {sel_count}")
    } else {
        String::new()
    }));

    sync_table_modal_columns(&cfg, &ut);
}

pub fn sync_table_modal_columns(cfg: &TableV2Config, ut: &UnifiedTableState<'_>) {
    let cat_filter = ColumnGroup::from_filter_index(ut.get_modal_cat_filter());
    let query = ut.get_modal_search_text().trim().to_lowercase();
    let mut rows = Vec::with_capacity(MASTER_COLUMN_COUNT);

    for c in &cfg.columns {
        let Some(spec) = find_column_spec(&c.id) else {
            continue;
        };
        if let Some(group) = cat_filter {
            if spec.group != group {
                continue;
            }
        }
        if !query.is_empty()
            && !spec.label.to_lowercase().contains(&query)
            && !spec.id.to_lowercase().contains(&query)
        {
            continue;
        }
        if let Some(meta) = col_to_meta(cfg, &c.id, c.visible, c.width_px, c.pin) {
            rows.push(meta);
        }
    }
    ut.set_modal_columns(ModelRc::new(VecModel::from(rows)));
}

fn widget_to_item(
    id: &str,
    tab_id: &str,
    visible: bool,
    placement: WidgetPlacement,
) -> Option<ArgusHeaderWidgetItem> {
    let spec = HEADER_WIDGET_CATALOG.iter().find(|s| s.id == id)?;
    let relevant = HeaderConfig::is_widget_relevant_for_tab(id, tab_id);
    Some(ArgusHeaderWidgetItem {
        id: SharedString::from(spec.id),
        label: SharedString::from(spec.label),
        group: SharedString::from(spec.group),
        visible,
        relevant,
        placement: placement.as_index(),
        placement_label: SharedString::from(placement.label_ru()),
        primary_accent: spec.primary_accent,
    })
}

pub fn sync_header_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let hcfg = ctrl.shell.header.lock().map(|g| g.clone()).unwrap_or_default();
    let tab_id = tab_index_to_id(ui.get_active_tab());
    let hdr_w = ctrl.shell.last_header_width.lock().map(|w| *w).unwrap_or(1024);

    let (r1r_ids, more_ids) = hcfg.split_row1_right_overflow(tab_id, hdr_w);
    let collect_slot = |slot: WidgetPlacement| -> Vec<ArgusHeaderWidgetItem> {
        hcfg.widgets
            .iter()
            .filter(|w| {
                w.visible
                    && w.placement == slot
                    && HeaderConfig::is_widget_relevant_for_tab(&w.id, tab_id)
            })
            .filter_map(|w| widget_to_item(&w.id, tab_id, w.visible, w.placement))
            .collect()
    };
    let collect_ids = |ids: &[String], plc: WidgetPlacement| -> Vec<ArgusHeaderWidgetItem> {
        ids.iter()
            .filter_map(|id| widget_to_item(id, tab_id, true, plc))
            .collect()
    };

    let uh = ui.global::<UnifiedHeaderState>();
    uh.set_preset(hcfg.preset.as_index());
    uh.set_active_tab_id(SharedString::from(tab_id));
    uh.set_search_width_px(hcfg.search_width_px as f32);
    uh.set_sync_search_position(hcfg.sync_search_position);
    uh.set_show_row3(hcfg.show_row3);
    uh.set_show_mini_player_slot(hcfg.show_mini_player_slot);

    uh.set_row1_left_widgets(ModelRc::new(VecModel::from(collect_slot(WidgetPlacement::Row1Left))));
    uh.set_row1_right_widgets(ModelRc::new(VecModel::from(collect_ids(
        &r1r_ids,
        WidgetPlacement::Row1Right,
    ))));
    uh.set_more_menu_widgets(ModelRc::new(VecModel::from(collect_ids(
        &more_ids,
        WidgetPlacement::MoreMenu,
    ))));
    uh.set_row2_left_widgets(ModelRc::new(VecModel::from(collect_slot(WidgetPlacement::Row2Left))));
    uh.set_row2_right_widgets(ModelRc::new(VecModel::from(collect_slot(WidgetPlacement::Row2Right))));
    uh.set_row3_widgets(ModelRc::new(VecModel::from(collect_slot(WidgetPlacement::Row3))));

    let relevant_only = uh.get_modal_filter_mode() == 0;
    let modal_items: Vec<ArgusHeaderWidgetItem> = hcfg
        .widgets
        .iter()
        .filter(|w| !relevant_only || HeaderConfig::is_widget_relevant_for_tab(&w.id, tab_id))
        .filter_map(|w| widget_to_item(&w.id, tab_id, w.visible, w.placement))
        .collect();
    uh.set_modal_widgets(ModelRc::new(VecModel::from(modal_items)));
}

pub fn sync_summary_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let tcfg = ctrl.shell.table.lock().map(|g| g.clone()).unwrap_or_default();
    let input = ctrl
        .shell
        .last_summary_input
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    let all_keys: Vec<String> = SUMMARY_METRICS.iter().map(|m| m.key.to_string()).collect();
    let all_computed = compute_summary_chips(&input, &all_keys);
    let active_computed = compute_summary_chips(&input, &tcfg.enabled_summaries);

    let active_chips: Vec<ArgusSummaryItem> = active_computed
        .into_iter()
        .map(|c| ArgusSummaryItem {
            key: SharedString::from(c.key),
            label: SharedString::from(c.label),
            value: SharedString::from(c.value),
            enabled: true,
            semantic: c.semantic,
        })
        .collect();

    let all_26: Vec<ArgusSummaryItem> = SUMMARY_METRICS
        .iter()
        .map(|spec| {
            let enabled = tcfg.enabled_summaries.iter().any(|k| k == spec.key);
            let computed = all_computed.iter().find(|c| c.key == spec.key);
            ArgusSummaryItem {
                key: SharedString::from(spec.key),
                label: SharedString::from(spec.label),
                value: SharedString::from(computed.map(|c| c.value.as_str()).unwrap_or("—")),
                enabled,
                semantic: computed.map(|c| c.semantic).unwrap_or(0),
            }
        })
        .collect();

    let hs = ui.global::<HeaderStatusState>();
    hs.set_show_summary(tcfg.show_summary);
    hs.set_active_chips(ModelRc::new(VecModel::from(active_chips)));
    hs.set_all_26_metrics(ModelRc::new(VecModel::from(all_26)));
}

pub fn build_row_menu_items_from_catalog(cfg: &TableV2Config) -> Vec<ArgusMenuItem> {
    let mut items = Vec::new();
    let mut added_sep = false;
    for spec in master_column_catalog().iter().filter(|s| s.is_action() && s.id != "act_more") {
        let is_hidden = cfg
            .columns
            .iter()
            .find(|c| c.id == spec.id)
            .is_some_and(|c| !c.visible);
        let sep = is_hidden && !added_sep;
        if sep {
            added_sep = true;
        }
        items.push(ArgusMenuItem {
            id: SharedString::from(spec.id),
            label: SharedString::from(format!("{} {}", spec.action_glyph, spec.label)),
            group: SharedString::from(if is_hidden { "Скрытые действия" } else { "Действия" }),
            enabled: true,
            danger: matches!(spec.id, "act_delete_disk" | "act_remove_list"),
            checked: false,
            separator_before: sep,
        });
    }
    items
}

pub fn sync_unified_shell_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    sync_table_v2_to_ui(ctrl, ui);
    sync_header_to_ui(ctrl, ui);
    sync_summary_to_ui(ctrl, ui);
}
