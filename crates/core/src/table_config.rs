use serde::{Deserialize, Serialize};
pub use crate::table_types::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TableConfig {
    pub columns: Vec<TableColumnState>,
    pub actions: Vec<TableActionState>,
    pub sort_col: TableColumnId,
    pub sort_desc: bool,
    pub width_mode: TableWidthMode,
    pub density: TableDensity,
    pub show_summary: bool,
    pub heat_tints: bool,
    pub preset: TablePreset,
}

impl Default for TableConfig {
    fn default() -> Self {
        Self::for_preset(TablePreset::Basic)
    }
}

impl TableConfig {
    pub fn for_preset(preset: TablePreset) -> Self {
        let columns = TableColumnId::ALL
            .into_iter()
            .map(|id| TableColumnState {
                id,
                visible: match preset {
                    TablePreset::Minimal => id.default_visible_minimal(),
                    TablePreset::Basic => id.default_visible_basic(),
                    TablePreset::Extended => true,
                },
                width_px: id.default_width(),
            })
            .collect();
        let actions = TableActionId::ALL
            .into_iter()
            .map(|id| TableActionState {
                id,
                visible: id.default_visible(),
            })
            .collect();
        Self {
            columns,
            actions,
            sort_col: TableColumnId::Seeds,
            sort_desc: true,
            width_mode: TableWidthMode::Auto,
            density: TableDensity::Normal,
            show_summary: true,
            heat_tints: true,
            preset,
        }
    }

    pub fn normalized(mut self) -> Self {
        let mut seen = Vec::with_capacity(TableColumnId::ALL.len());
        let mut cols = Vec::with_capacity(TableColumnId::ALL.len());
        for mut col in self.columns {
            if !seen.contains(&col.id) {
                col.width_px = col.width_px.clamp(col.id.min_width(), 900);
                if col.id.is_pinned() {
                    col.visible = true;
                }
                seen.push(col.id);
                cols.push(col);
            }
        }
        for id in TableColumnId::ALL {
            if !seen.contains(&id) {
                cols.push(TableColumnState {
                    id,
                    visible: id.default_visible_basic(),
                    width_px: id.default_width(),
                });
            }
        }
        if let Some(pos) = cols.iter().position(|c| c.id == TableColumnId::Title) {
            if pos != 0 {
                let item = cols.remove(pos);
                cols.insert(0, item);
            }
        }
        cols[0].visible = true;

        let mut seen_act = Vec::with_capacity(TableActionId::ALL.len());
        let mut acts = Vec::with_capacity(TableActionId::ALL.len());
        for act in self.actions {
            if !seen_act.contains(&act.id) {
                seen_act.push(act.id);
                acts.push(act);
            }
        }
        for id in TableActionId::ALL {
            if !seen_act.contains(&id) {
                acts.push(TableActionState {
                    id,
                    visible: id.default_visible(),
                });
            }
        }

        self.columns = cols;
        self.actions = acts;
        self
    }

    pub fn apply_preset(&mut self, preset: TablePreset) {
        self.preset = preset;
        for col in &mut self.columns {
            col.visible = match preset {
                TablePreset::Minimal => col.id.default_visible_minimal(),
                TablePreset::Basic => col.id.default_visible_basic(),
                TablePreset::Extended => true,
            };
        }
        if let Some(first) = self.columns.first_mut() {
            first.visible = true;
        }
    }

    pub fn set_visible(&mut self, id: TableColumnId, visible: bool) {
        if id.is_pinned() {
            return;
        }
        if let Some(col) = self.columns.iter_mut().find(|c| c.id == id) {
            col.visible = visible;
        }
    }

    pub fn set_width(&mut self, id: TableColumnId, width_px: i32) {
        if let Some(col) = self.columns.iter_mut().find(|c| c.id == id) {
            col.width_px = width_px.clamp(id.min_width(), 900);
        }
    }

    pub fn move_column(&mut self, id: TableColumnId, delta: i32) {
        if id.is_pinned() || delta == 0 {
            return;
        }
        let Some(idx) = self.columns.iter().position(|c| c.id == id) else {
            return;
        };
        let target = if delta < 0 {
            idx.saturating_sub(1).max(1)
        } else {
            (idx + 1).min(self.columns.len().saturating_sub(1))
        };
        if target != idx {
            self.columns.swap(idx, target);
        }
    }

    pub fn reorder_column(&mut self, src: TableColumnId, dst: TableColumnId) {
        if src.is_pinned() || dst.is_pinned() || src == dst {
            return;
        }
        let Some(s_idx) = self.columns.iter().position(|c| c.id == src) else {
            return;
        };
        let item = self.columns.remove(s_idx);
        let Some(d_idx) = self.columns.iter().position(|c| c.id == dst) else {
            self.columns.push(item);
            return;
        };
        let insert_at = if s_idx < d_idx { d_idx + 1 } else { d_idx };
        let clamped = insert_at.clamp(1, self.columns.len());
        self.columns.insert(clamped, item);
    }

    pub fn is_action_visible(&self, id: TableActionId) -> bool {
        self.actions
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.visible)
            .unwrap_or_else(|| id.default_visible())
    }

    pub fn set_action_visible(&mut self, id: TableActionId, visible: bool) {
        if let Some(act) = self.actions.iter_mut().find(|a| a.id == id) {
            act.visible = visible;
        }
    }

    pub fn toggle_sort(&mut self, id: TableColumnId) {
        if self.sort_col == id {
            self.sort_desc = !self.sort_desc;
        } else {
            self.sort_col = id;
            self.sort_desc = !matches!(id, TableColumnId::Title | TableColumnId::Tracker);
        }
    }
}

pub fn split_clean_title_and_release(
    raw_title: &str,
    cleaned_title: Option<&str>,
    year: Option<u16>,
) -> (String, String) {
    let base = cleaned_title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| crate::title_clean::clean_torrent_title(raw_title));
    let title_with_year = if let Some(y) = year {
        let ys = y.to_string();
        if base.contains(&ys) {
            base.clone()
        } else {
            format!("{base} ({ys})")
        }
    } else {
        base.clone()
    };

    let mut release_parts: Vec<String> = Vec::new();
    let lower = raw_title.to_ascii_lowercase();
    for (needle, tag) in [
        ("web-dl", "WEB-DL"),
        ("webdl", "WEB-DL"),
        ("webrip", "WEBRip"),
        ("bdrip", "BDRip"),
        ("bdremux", "BDRemux"),
        ("bluray", "Blu-Ray"),
        ("blu-ray", "Blu-Ray"),
        ("remux", "Remux"),
        ("hdtv", "HDTV"),
        ("lostfilm", "LostFilm"),
        ("newstudio", "NewStudio"),
        ("new-team", "New-Team"),
        ("hdrezka", "HDRezka"),
        ("kubik", "Кубик в кубе"),
        ("jaskier", "Jaskier"),
        ("anilibria", "AniLibria"),
        ("anidub", "AniDUB"),
        ("rhs", "RHS"),
        ("fhd", "FHD"),
        ("director's cut", "Director's Cut"),
        ("extended", "Extended"),
    ] {
        if lower.contains(needle) && !release_parts.iter().any(|p| p == tag) {
            release_parts.push(tag.to_string());
        }
    }

    if let Some(ep) = extract_season_episode_badge(raw_title) {
        release_parts.insert(0, ep);
    }

    if release_parts.is_empty() {
        let trimmed = raw_title.trim();
        let after = trimmed
            .strip_prefix(&base)
            .map(str::trim)
            .unwrap_or("")
            .trim_start_matches(['/', '|', '-', '['])
            .trim_end_matches(']')
            .trim();
        if !after.is_empty() && after.chars().count() <= 48 {
            return (title_with_year, after.to_string());
        }
    }

    let release = if release_parts.is_empty() {
        "—".to_string()
    } else {
        release_parts.into_iter().take(3).collect::<Vec<_>>().join(" · ")
    };
    (title_with_year, release)
}

fn extract_season_episode_badge(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if (b == b'S' || b == b's') && i + 2 < bytes.len() && bytes[i + 1].is_ascii_digit() {
            let mut end = i + 2;
            while end < bytes.len()
                && (bytes[end].is_ascii_digit()
                    || bytes[end] == b'E'
                    || bytes[end] == b'e'
                    || bytes[end] == b'-')
            {
                end += 1;
            }
            let slice = &raw[i..end];
            if slice.len() >= 3 && slice.len() <= 12 {
                return Some(slice.to_ascii_uppercase());
            }
        }
    }
    None
}

pub fn compute_seeds_heat(seeds: u32) -> f32 {
    if seeds == 0 {
        0.0
    } else {
        ((seeds as f32 + 1.0).ln() / 7.5).clamp(0.08, 0.34)
    }
}

pub fn compute_size_heat(bytes: u64) -> f32 {
    const EIGHT_GB: f32 = 8.0 * 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f32;
    if b < EIGHT_GB {
        0.0
    } else {
        ((b / EIGHT_GB).ln() * 0.08 + 0.08).clamp(0.08, 0.24)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalized_pins_title_first_and_keeps_all_columns() {
        let mut cfg = TableConfig::for_preset(TablePreset::Minimal);
        cfg.columns.reverse();
        if let Some(t) = cfg.columns.iter_mut().find(|c| c.id == TableColumnId::Title) {
            t.visible = false;
        }
        let norm = cfg.normalized();
        assert_eq!(norm.columns.len(), 20);
        assert_eq!(norm.columns[0].id, TableColumnId::Title);
        assert!(norm.columns[0].visible);
        assert_eq!(norm.actions.len(), 10);
    }

    #[test]
    fn heat_functions_respect_zero_thresholds() {
        assert_eq!(compute_seeds_heat(0), 0.0);
        assert!(compute_seeds_heat(50) > 0.1);
        assert_eq!(compute_size_heat(2 * 1024 * 1024 * 1024), 0.0);
        assert!(compute_size_heat(25 * 1024 * 1024 * 1024) > 0.1);
    }

    #[test]
    fn clean_title_splits_release_info() {
        let (t, r) = split_clean_title_and_release(
            "Dune Part Two (2024) WEB-DL 2160p LostFilm",
            Some("Dune Part Two"),
            Some(2024),
        );
        assert_eq!(t, "Dune Part Two (2024)");
        assert!(r.contains("WEB-DL"));
        assert!(r.contains("LostFilm"));
    }
}
