//! Persistent configuration for `UnifiedTableV2` (138 columns, multi-sort, pins,
//! grouping, filters, `Auto` priority-4->3 hiding, custom presets, and 26 summary metrics).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::summary_registry::{default_enabled_summary_keys, SUMMARY_METRICS};
use crate::table_catalog_actions::{
    find_column_spec, is_default_visible_column, master_column_catalog,
};
use crate::table_catalog_types::{
    CheckboxShowMode, ColumnPin, ColumnRuntimeState, DateFormatKind, SortKey,
};
use crate::table_types::TableWidthMode;

pub const TABLE_V2_SCHEMA_VERSION: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TableV2PresetSnapshot {
    pub columns: Vec<ColumnRuntimeState>,
    pub width_mode: TableWidthMode,
    pub date_format: DateFormatKind,
    pub checkbox_mode: CheckboxShowMode,
    pub enabled_summaries: Vec<String>,
    pub heat_tints: bool,
    pub show_progress_bar: bool,
    pub show_sparklines: bool,
    pub hover_freeze: bool,
}

impl Default for TableV2PresetSnapshot {
    fn default() -> Self {
        Self {
            columns: Vec::new(),
            width_mode: TableWidthMode::Auto,
            date_format: DateFormatKind::DdMmYy,
            checkbox_mode: CheckboxShowMode::Hover,
            enabled_summaries: default_enabled_summary_keys(),
            heat_tints: true,
            show_progress_bar: true,
            show_sparklines: false,
            hover_freeze: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TableV2Config {
    pub schema_version: u32,
    pub revision: u64,
    pub columns: Vec<ColumnRuntimeState>,
    /// Multi-level sort stack (`Shift+Click` pushes 2nd, 3rd keys with badges `1`, `2`, `3`).
    pub sort_stack: Vec<SortKey>,
    /// Column filter strings keyed by column `id`.
    pub column_filters: BTreeMap<String, String>,
    /// Optional `Group By` column id.
    pub group_by: Option<String>,
    pub width_mode: TableWidthMode,
    pub date_format: DateFormatKind,
    pub checkbox_mode: CheckboxShowMode,
    pub show_summary: bool,
    pub enabled_summaries: Vec<String>,
    pub heat_tints: bool,
    pub show_progress_bar: bool,
    pub show_sparklines: bool,
    pub hover_freeze: bool,
    pub active_preset: String,
    pub custom_presets: BTreeMap<String, TableV2PresetSnapshot>,
}

impl Default for TableV2Config {
    fn default() -> Self {
        Self::for_preset("basic")
    }
}

impl TableV2Config {
    pub fn for_preset(preset: &str) -> Self {
        let columns = master_column_catalog()
            .iter()
            .map(|spec| {
                let visible = match preset {
                    "minimal" => matches!(
                        spec.id,
                        "select_cb"
                            | "title"
                            | "quality"
                            | "size"
                            | "seeds"
                            | "kp"
                            | "act_play"
                            | "act_download"
                            | "act_favorite"
                    ),
                    "extended" => {
                        !spec.is_action()
                            || matches!(
                                spec.id,
                                "act_play"
                                    | "act_pause"
                                    | "act_tv"
                                    | "act_download"
                                    | "act_favorite"
                                    | "act_versions"
                                    | "act_share"
                                    | "act_watched"
                                    | "act_export_m3u"
                                    | "act_delete_disk"
                            )
                    }
                    _ => is_default_visible_column(spec.id),
                };
                ColumnRuntimeState {
                    id: spec.id.to_string(),
                    visible,
                    width_px: spec.default_width,
                    pin: spec.pin_default,
                }
            })
            .collect();
        Self {
            schema_version: TABLE_V2_SCHEMA_VERSION,
            revision: 1,
            columns,
            sort_stack: vec![SortKey {
                col_id: "seeds".to_string(),
                desc: true,
            }],
            column_filters: BTreeMap::new(),
            group_by: None,
            width_mode: TableWidthMode::Auto,
            date_format: DateFormatKind::DdMmYy,
            checkbox_mode: CheckboxShowMode::Hover,
            show_summary: true,
            enabled_summaries: default_enabled_summary_keys(),
            heat_tints: true,
            show_progress_bar: true,
            show_sparklines: false,
            hover_freeze: true,
            active_preset: preset.to_string(),
            custom_presets: BTreeMap::new(),
        }
        .normalized()
    }

    pub fn normalized(mut self) -> Self {
        let legacy_action_pins = self.schema_version < 3;
        self.schema_version = TABLE_V2_SCHEMA_VERSION;
        let mut seen = Vec::with_capacity(master_column_catalog().len());
        let mut out = Vec::with_capacity(master_column_catalog().len());
        for mut c in self.columns {
            if let Some(spec) = find_column_spec(&c.id) {
                if !seen.contains(&c.id) {
                    c.width_px = c.width_px.clamp(spec.min_width, 900);
                    if legacy_action_pins && spec.is_action() && c.pin == ColumnPin::Right {
                        c.pin = ColumnPin::None;
                    }
                    if spec.is_locked_left() {
                        c.visible = true;
                        c.pin = ColumnPin::Left;
                    }
                    seen.push(c.id.clone());
                    out.push(c);
                }
            }
        }
        for spec in master_column_catalog() {
            if !seen.iter().any(|s| s == spec.id) {
                out.push(ColumnRuntimeState {
                    id: spec.id.to_string(),
                    visible: is_default_visible_column(spec.id),
                    width_px: spec.default_width,
                    pin: spec.pin_default,
                });
            }
        }
        // Guarantee `title` is locked left and visible.
        if let Some(t) = out.iter_mut().find(|c| c.id == "title") {
            t.visible = true;
            t.pin = ColumnPin::Left;
        }
        self.columns = out;
        self.enabled_summaries
            .retain(|k| SUMMARY_METRICS.iter().any(|m| m.key == k));
        self.sort_stack.retain(|s| find_column_spec(&s.col_id).is_some());
        if self.sort_stack.len() > 3 {
            self.sort_stack.truncate(3);
        }
        self
    }

    pub fn set_visible(&mut self, id: &str, visible: bool) {
        if id == "title" {
            return;
        }
        if let Some(col) = self.columns.iter_mut().find(|c| c.id == id) {
            col.visible = visible;
            self.bump();
        }
    }

    pub fn set_width(&mut self, id: &str, width_px: i32) {
        let Some(spec) = find_column_spec(id) else {
            return;
        };
        if let Some(col) = self.columns.iter_mut().find(|c| c.id == id) {
            col.width_px = width_px.clamp(spec.min_width, 900);
            self.bump();
        }
    }

    pub fn set_pin(&mut self, id: &str, pin: ColumnPin) {
        if id == "title" {
            return;
        }
        if let Some(col) = self.columns.iter_mut().find(|c| c.id == id) {
            col.pin = pin;
            self.bump();
        }
    }

    pub fn toggle_sort(&mut self, id: &str, multi: bool) {
        let Some(spec) = find_column_spec(id) else {
            return;
        };
        if !spec.sortable {
            return;
        }
        if multi {
            if let Some(existing) = self.sort_stack.iter_mut().find(|s| s.col_id == id) {
                existing.desc = !existing.desc;
            } else {
                if self.sort_stack.len() >= 3 {
                    self.sort_stack.pop();
                }
                self.sort_stack.push(SortKey {
                    col_id: id.to_string(),
                    desc: !matches!(id, "title" | "tracker" | "artist"),
                });
            }
        } else if self.sort_stack.len() == 1 && self.sort_stack[0].col_id == id {
            self.sort_stack[0].desc = !self.sort_stack[0].desc;
        } else {
            self.sort_stack = vec![SortKey {
                col_id: id.to_string(),
                desc: !matches!(id, "title" | "tracker" | "artist"),
            }];
        }
        self.bump();
    }

    pub fn set_sort_dir(&mut self, id: &str, desc: bool) {
        if find_column_spec(id).is_some_and(|s| s.sortable) {
            self.sort_stack = vec![SortKey {
                col_id: id.to_string(),
                desc,
            }];
            self.bump();
        }
    }

    pub fn sort_rank(&self, id: &str) -> (i32, bool) {
        for (idx, s) in self.sort_stack.iter().enumerate() {
            if s.col_id == id {
                return ((idx + 1) as i32, s.desc);
            }
        }
        (0, false)
    }

    pub fn set_filter(&mut self, id: &str, query: &str) {
        let q = query.trim();
        if q.is_empty() {
            self.column_filters.remove(id);
        } else {
            self.column_filters.insert(id.to_string(), q.to_string());
        }
        self.bump();
    }

    pub fn set_group_by(&mut self, id: Option<&str>) {
        self.group_by = match id {
            Some(col_id) if find_column_spec(col_id).is_some_and(|s| s.groupable) => {
                Some(col_id.to_string())
            }
            _ => None,
        };
        self.bump();
    }

    pub fn reorder_column(&mut self, src: &str, dst: &str) {
        if src == "title" || dst == "title" || src == dst {
            return;
        }
        let Some(s_idx) = self.columns.iter().position(|c| c.id == src) else {
            return;
        };
        let Some(orig_d_idx) = self.columns.iter().position(|c| c.id == dst) else {
            return;
        };
        let item = self.columns.remove(s_idx);
        let insert_at = orig_d_idx.min(self.columns.len());
        self.columns.insert(insert_at, item);
        self.bump();
    }

    pub fn toggle_summary(&mut self, key: &str) {
        if !SUMMARY_METRICS.iter().any(|m| m.key == key) {
            return;
        }
        if let Some(pos) = self.enabled_summaries.iter().position(|k| k == key) {
            self.enabled_summaries.remove(pos);
        } else {
            self.enabled_summaries.push(key.to_string());
        }
        self.bump();
    }

    pub fn save_custom_preset(&mut self, name: &str) -> bool {
        let clean = name.trim();
        if clean.is_empty() {
            return false;
        }
        self.custom_presets.insert(
            clean.to_string(),
            TableV2PresetSnapshot {
                columns: self.columns.clone(),
                width_mode: self.width_mode,
                date_format: self.date_format,
                checkbox_mode: self.checkbox_mode,
                enabled_summaries: self.enabled_summaries.clone(),
                heat_tints: self.heat_tints,
                show_progress_bar: self.show_progress_bar,
                show_sparklines: self.show_sparklines,
                hover_freeze: self.hover_freeze,
            },
        );
        self.active_preset = clean.to_string();
        self.bump();
        true
    }

    pub fn apply_preset_by_name(&mut self, name: &str) {
        if matches!(name, "minimal" | "basic" | "extended") {
            let saved = self.custom_presets.clone();
            let mut next = Self::for_preset(name);
            next.custom_presets = saved;
            next.revision = self.revision.saturating_add(1);
            *self = next;
        } else if let Some(snap) = self.custom_presets.get(name).cloned() {
            self.columns = snap.columns;
            self.width_mode = snap.width_mode;
            self.date_format = snap.date_format;
            self.checkbox_mode = snap.checkbox_mode;
            self.enabled_summaries = snap.enabled_summaries;
            self.heat_tints = snap.heat_tints;
            self.show_progress_bar = snap.show_progress_bar;
            self.show_sparklines = snap.show_sparklines;
            self.hover_freeze = snap.hover_freeze;
            self.active_preset = name.to_string();
            *self = self.clone().normalized();
            self.bump();
        }
    }

    /// Computes effective visible columns in `Auto` width mode by hiding priority 4 -> 3 -> 2
    /// columns when `available_px` is narrow, keeping `title` at >= 180px.
    pub fn effective_visible_columns(&self, available_px: i32) -> Vec<ColumnRuntimeState> {
        let mut vis: Vec<ColumnRuntimeState> =
            self.columns.iter().filter(|c| c.visible).cloned().collect();
        if self.width_mode == TableWidthMode::Full || available_px <= 0 {
            return vis;
        }
        let sum_w = |list: &[ColumnRuntimeState]| -> i32 {
            list.iter()
                .map(|c| {
                    if c.id == "title" {
                        180
                    } else {
                        c.width_px
                    }
                })
                .sum()
        };
        for max_prio in [4u8, 3u8, 2u8] {
            while sum_w(&vis) > available_px {
                let drop_idx = vis.iter().rposition(|c| {
                    let prio = find_column_spec(&c.id).map(|s| s.priority).unwrap_or(4);
                    prio >= max_prio && !matches!(c.id.as_str(), "title" | "act_play")
                });
                match drop_idx {
                    Some(idx) => {
                        vis.remove(idx);
                    }
                    None => break,
                }
            }
            if sum_w(&vis) <= available_px {
                break;
            }
        }
        vis
    }

    fn bump(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_cannot_be_hidden_and_multisort_caps_at_three() {
        let mut cfg = TableV2Config::default();
        cfg.set_visible("title", false);
        cfg.set_pin("title", ColumnPin::Right);
        let t = cfg.columns.iter().find(|c| c.id == "title").unwrap();
        assert!(t.visible);
        assert_eq!(t.pin, ColumnPin::Left);

        cfg.toggle_sort("seeds", false);
        cfg.toggle_sort("size", true);
        cfg.toggle_sort("kp", true);
        cfg.toggle_sort("date", true);
        assert_eq!(cfg.sort_stack.len(), 3);
        assert_eq!(cfg.sort_rank("seeds").0, 1);
        assert_eq!(cfg.sort_rank("size").0, 2);
        assert_eq!(cfg.sort_rank("date").0, 3);
    }

    #[test]
    fn auto_mode_hides_low_priority_on_narrow_viewport() {
        let cfg = TableV2Config::for_preset("extended");
        let wide = cfg.effective_visible_columns(2600);
        let narrow = cfg.effective_visible_columns(560);
        assert!(narrow.len() < wide.len());
        assert!(narrow.iter().any(|c| c.id == "title"));
    }

    #[test]
    fn reorder_column_moves_forward_and_backward_cleanly() {
        let mut cfg = TableV2Config::for_preset("basic");
        let idx_of = |c: &TableV2Config, id: &str| c.columns.iter().position(|x| x.id == id).unwrap();
        let a_idx = idx_of(&cfg, "quality");
        let b_id = cfg.columns[a_idx + 1].id.clone();
        cfg.reorder_column("quality", &b_id);
        assert_eq!(idx_of(&cfg, "quality"), a_idx + 1);
        assert_eq!(idx_of(&cfg, &b_id), a_idx);

        cfg.reorder_column("quality", &b_id);
        assert_eq!(idx_of(&cfg, "quality"), a_idx);
        assert_eq!(idx_of(&cfg, &b_id), a_idx + 1);
    }
}
