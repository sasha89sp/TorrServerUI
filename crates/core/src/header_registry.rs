//! Unified declarative registry for Zone 3 (`UnifiedHeader`) widgets.
//! Every tab uses the exact same 3-zone geometry (Row 1 L/C/R, auto-hiding Row 2 L/R,
//! optional Row 3, and `Ещё ▾` overflow menu) driven by `header_widgets`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WidgetPlacement {
    #[default]
    Row1Left,
    Row1Center,
    Row1Right,
    Row2Left,
    Row2Right,
    Row3,
    MoreMenu,
    Popover,
}

impl WidgetPlacement {
    pub const ALL: [Self; 8] = [
        Self::Row1Left,
        Self::Row1Center,
        Self::Row1Right,
        Self::Row2Left,
        Self::Row2Right,
        Self::Row3,
        Self::MoreMenu,
        Self::Popover,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Row1Left => "row1_left",
            Self::Row1Center => "row1_center",
            Self::Row1Right => "row1_right",
            Self::Row2Left => "row2_left",
            Self::Row2Right => "row2_right",
            Self::Row3 => "row3",
            Self::MoreMenu => "more_menu",
            Self::Popover => "popover",
        }
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::Row1Left => 0,
            Self::Row1Center => 1,
            Self::Row1Right => 2,
            Self::Row2Left => 3,
            Self::Row2Right => 4,
            Self::Row3 => 5,
            Self::MoreMenu => 6,
            Self::Popover => 7,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Row1Center,
            2 => Self::Row1Right,
            3 => Self::Row2Left,
            4 => Self::Row2Right,
            5 => Self::Row3,
            6 => Self::MoreMenu,
            7 => Self::Popover,
            _ => Self::Row1Left,
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Row1Left => "Ряд 1 · Слева",
            Self::Row1Center => "Ряд 1 · Центр",
            Self::Row1Right => "Ряд 1 · Справа",
            Self::Row2Left => "Ряд 2 · Слева",
            Self::Row2Right => "Ряд 2 · Справа",
            Self::Row3 => "Ряд 3",
            Self::MoreMenu => "Меню «Ещё ▾»",
            Self::Popover => "Поповер",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeaderWidgetSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    /// Tab ids where this widget is directly relevant; empty slice means all tabs.
    pub relevant_tabs: &'static [&'static str],
    pub default_visible: bool,
    pub default_placement: WidgetPlacement,
    pub default_order: i32,
    pub primary_accent: bool,
    pub est_width_px: i32,
}

const ALL_TABS: &[&str] = &[];
const MEDIA_TABS: &[&str] = &["search", "torrents", "downloads", "history"];

pub const HEADER_WIDGET_CATALOG: &[HeaderWidgetSpec] = &[
    HeaderWidgetSpec {
        id: "mode_switch",
        label: "Режимы (Поиск / Топ)",
        group: "Навигация",
        relevant_tabs: &["search", "music"],
        default_visible: true,
        default_placement: WidgetPlacement::Row1Left,
        default_order: 10,
        primary_accent: false,
        est_width_px: 132,
    },
    HeaderWidgetSpec {
        id: "playlist_chip",
        label: "Плейлист («Мой» / «Общее»)",
        group: "Навигация",
        relevant_tabs: &["torrents", "music"],
        default_visible: true,
        default_placement: WidgetPlacement::Row1Left,
        default_order: 20,
        primary_accent: false,
        est_width_px: 118,
    },
    HeaderWidgetSpec {
        id: "engine_disk_eco",
        label: "Движок / Диск / Эко",
        group: "Статус",
        relevant_tabs: &["downloads", "torrents"],
        default_visible: true,
        default_placement: WidgetPlacement::Row1Left,
        default_order: 30,
        primary_accent: false,
        est_width_px: 146,
    },
    HeaderWidgetSpec {
        id: "unified_search",
        label: "Единое поле поиска / magnet:",
        group: "Поиск",
        relevant_tabs: ALL_TABS,
        default_visible: true,
        default_placement: WidgetPlacement::Row1Center,
        default_order: 10,
        primary_accent: false,
        est_width_px: 420,
    },
    HeaderWidgetSpec {
        id: "primary_cta",
        label: "Главная кнопка действия",
        group: "Действия",
        relevant_tabs: ALL_TABS,
        default_visible: true,
        default_placement: WidgetPlacement::Row1Right,
        default_order: 10,
        primary_accent: true,
        est_width_px: 112,
    },
    HeaderWidgetSpec {
        id: "inspector_toggle",
        label: "Обзор / Инспектор",
        group: "Действия",
        relevant_tabs: MEDIA_TABS,
        default_visible: true,
        default_placement: WidgetPlacement::Row1Right,
        default_order: 20,
        primary_accent: false,
        est_width_px: 92,
    },
    HeaderWidgetSpec {
        id: "vpn_quick",
        label: "VPN / Авто",
        group: "Сеть",
        relevant_tabs: ALL_TABS,
        default_visible: true,
        default_placement: WidgetPlacement::Row1Right,
        default_order: 30,
        primary_accent: false,
        est_width_px: 88,
    },
    HeaderWidgetSpec {
        id: "browser_btn",
        label: "Встроенный браузер",
        group: "Сеть",
        relevant_tabs: &["search", "torrents", "community"],
        default_visible: true,
        default_placement: WidgetPlacement::MoreMenu,
        default_order: 40,
        primary_accent: false,
        est_width_px: 130,
    },
    HeaderWidgetSpec {
        id: "sources_btn",
        label: "Источники / Зеркала",
        group: "Утилиты",
        relevant_tabs: &["search", "music"],
        default_visible: true,
        default_placement: WidgetPlacement::MoreMenu,
        default_order: 50,
        primary_accent: false,
        est_width_px: 120,
    },
    HeaderWidgetSpec {
        id: "import_export",
        label: "Импорт / Экспорт",
        group: "Утилиты",
        relevant_tabs: &["torrents", "downloads", "history"],
        default_visible: true,
        default_placement: WidgetPlacement::MoreMenu,
        default_order: 60,
        primary_accent: false,
        est_width_px: 120,
    },
    HeaderWidgetSpec {
        id: "filters_chips",
        label: "Фильтры и чипы",
        group: "Фильтры",
        relevant_tabs: MEDIA_TABS,
        default_visible: true,
        default_placement: WidgetPlacement::Row2Left,
        default_order: 10,
        primary_accent: false,
        est_width_px: 260,
    },
    HeaderWidgetSpec {
        id: "period_select",
        label: "Период (24ч / Месяц / Год)",
        group: "Фильтры",
        relevant_tabs: &["search", "music"],
        default_visible: true,
        default_placement: WidgetPlacement::Row2Right,
        default_order: 10,
        primary_accent: false,
        est_width_px: 112,
    },
    HeaderWidgetSpec {
        id: "sort_select",
        label: "Сортировка",
        group: "Фильтры",
        relevant_tabs: MEDIA_TABS,
        default_visible: true,
        default_placement: WidgetPlacement::Row2Right,
        default_order: 20,
        primary_accent: false,
        est_width_px: 116,
    },
    HeaderWidgetSpec {
        id: "refresh_btn",
        label: "Обновить (↻)",
        group: "Действия",
        relevant_tabs: ALL_TABS,
        default_visible: true,
        default_placement: WidgetPlacement::Row2Right,
        default_order: 30,
        primary_accent: false,
        est_width_px: 34,
    },
    HeaderWidgetSpec {
        id: "row3_quick_bar",
        label: "Доп. панель (Ряд 3)",
        group: "Расширения",
        relevant_tabs: ALL_TABS,
        default_visible: false,
        default_placement: WidgetPlacement::Row3,
        default_order: 10,
        primary_accent: false,
        est_width_px: 200,
    },
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeaderWidgetState {
    pub id: String,
    pub visible: bool,
    pub placement: WidgetPlacement,
    pub order: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HeaderPresetKind {
    Compact,
    #[default]
    Standard,
    Power,
}

impl HeaderPresetKind {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Compact => 0,
            Self::Standard => 1,
            Self::Power => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            0 => Self::Compact,
            2 => Self::Power,
            _ => Self::Standard,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeaderConfig {
    pub preset: HeaderPresetKind,
    pub search_width_px: u16,
    pub sync_search_position: bool,
    pub show_row3: bool,
    pub show_mini_player_slot: bool,
    pub widgets: Vec<HeaderWidgetState>,
}

impl Default for HeaderConfig {
    fn default() -> Self {
        Self::for_preset(HeaderPresetKind::Standard)
    }
}

impl HeaderConfig {
    pub fn for_preset(preset: HeaderPresetKind) -> Self {
        let widgets = HEADER_WIDGET_CATALOG
            .iter()
            .map(|spec| {
                let (visible, placement) = match preset {
                    HeaderPresetKind::Compact => {
                        let vis = matches!(
                            spec.id,
                            "unified_search" | "primary_cta" | "refresh_btn" | "vpn_quick"
                        );
                        let plc = if spec.id == "vpn_quick" {
                            WidgetPlacement::MoreMenu
                        } else {
                            spec.default_placement
                        };
                        (vis, plc)
                    }
                    HeaderPresetKind::Standard => (spec.default_visible, spec.default_placement),
                    HeaderPresetKind::Power => {
                        let plc = match spec.id {
                            "browser_btn" | "sources_btn" => WidgetPlacement::Row1Right,
                            "row3_quick_bar" => WidgetPlacement::Row3,
                            _ => spec.default_placement,
                        };
                        (true, plc)
                    }
                };
                HeaderWidgetState {
                    id: spec.id.to_string(),
                    visible,
                    placement,
                    order: spec.default_order,
                }
            })
            .collect();
        Self {
            preset,
            search_width_px: 420,
            sync_search_position: true,
            show_row3: preset == HeaderPresetKind::Power,
            show_mini_player_slot: true,
            widgets,
        }
    }

    pub fn normalized(mut self) -> Self {
        self.search_width_px = self.search_width_px.clamp(180, 760);
        for spec in HEADER_WIDGET_CATALOG {
            if !self.widgets.iter().any(|w| w.id == spec.id) {
                self.widgets.push(HeaderWidgetState {
                    id: spec.id.to_string(),
                    visible: spec.default_visible,
                    placement: spec.default_placement,
                    order: spec.default_order,
                });
            }
        }
        self.widgets.sort_by_key(|w| w.order);
        self
    }

    pub fn set_widget_visible(&mut self, id: &str, visible: bool) {
        if let Some(w) = self.widgets.iter_mut().find(|w| w.id == id) {
            w.visible = visible;
        }
    }

    pub fn set_widget_placement(&mut self, id: &str, placement: WidgetPlacement) {
        if let Some(w) = self.widgets.iter_mut().find(|w| w.id == id) {
            w.placement = placement;
        }
    }

    pub fn is_widget_relevant_for_tab(id: &str, tab_id: &str) -> bool {
        HEADER_WIDGET_CATALOG
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.relevant_tabs.is_empty() || s.relevant_tabs.contains(&tab_id))
            .unwrap_or(false)
    }

    /// Computes Row 1 right widgets vs overflow (`Ещё ▾`) widgets for the given header width.
    pub fn split_row1_right_overflow(
        &self,
        tab_id: &str,
        available_width_px: i32,
    ) -> (Vec<String>, Vec<String>) {
        let mut right_items: Vec<&HeaderWidgetState> = self
            .widgets
            .iter()
            .filter(|w| {
                w.visible
                    && w.placement == WidgetPlacement::Row1Right
                    && Self::is_widget_relevant_for_tab(&w.id, tab_id)
            })
            .collect();
        right_items.sort_by_key(|w| w.order);

        let mut more: Vec<String> = self
            .widgets
            .iter()
            .filter(|w| {
                w.visible
                    && w.placement == WidgetPlacement::MoreMenu
                    && Self::is_widget_relevant_for_tab(&w.id, tab_id)
            })
            .map(|w| w.id.clone())
            .collect();

        // Reserve at least 180px for center search + ~130px for left slot + 68px for «Ещё ▾».
        let budget = (available_width_px - 390).max(100);
        let mut used = 0i32;
        let mut shown = Vec::new();
        for w in right_items {
            let spec = HEADER_WIDGET_CATALOG.iter().find(|s| s.id == w.id);
            let ew = spec.map(|s| s.est_width_px).unwrap_or(96);
            let is_primary = spec.is_some_and(|s| s.primary_accent);
            if is_primary || (shown.len() < 3 && used + ew <= budget) {
                used += ew;
                shown.push(w.id.clone());
            } else {
                more.push(w.id.clone());
            }
        }
        (shown, more)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_header_overflows_extra_buttons_into_more_menu() {
        let cfg = HeaderConfig::for_preset(HeaderPresetKind::Power);
        let (shown_wide, _more_wide) = cfg.split_row1_right_overflow("search", 1400);
        let (shown_narrow, more_narrow) = cfg.split_row1_right_overflow("search", 520);
        assert!(shown_narrow.len() <= shown_wide.len());
        assert!(shown_narrow.iter().any(|id| id == "primary_cta"));
        assert!(!more_narrow.is_empty());
    }
}
