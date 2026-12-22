//! Persistent state for all 7 modular Argus zones (Z1..=Z7), responsive breakpoints,
//! layout edit mode, Z6 Inspector block order, and Z4↔Z7 transferable status widgets.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::design_config::{CapsuleStyle, GridMode};

pub const ZONES_STATE_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BreakpointMode {
    /// `>= 1200 px`: full 3-column layout (Z1 + Z5 + Z6).
    #[default]
    Full,
    /// `900..1199 px`: Z6 right inspector becomes overlay drawer above Z5 table.
    Tablet,
    /// `640..899 px`: Z1 collapses to 52 px icon strip, Z2 moves into popover.
    Compact,
    /// `< 640 px`: Z1 icon strip, Z2 popover, optional compact 2-line table rows.
    Phone,
}

impl BreakpointMode {
    pub fn from_width_px(width_px: i32) -> Self {
        if width_px >= 1200 {
            Self::Full
        } else if width_px >= 900 {
            Self::Tablet
        } else if width_px >= 640 {
            Self::Compact
        } else {
            Self::Phone
        }
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::Full => 0,
            Self::Tablet => 1,
            Self::Compact => 2,
            Self::Phone => 3,
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Full => "≥1200 px (Полный)",
            Self::Tablet => "900–1199 px (Z6 оверлей)",
            Self::Compact => "<900 px (Z1 иконки · Z2 поповер)",
            Self::Phone => "<640 px (Компакт)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModularZoneItem {
    pub id: String,
    pub label: String,
    pub visible: bool,
    pub order: i32,
}

impl Default for ModularZoneItem {
    fn default() -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            visible: true,
            order: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SingleZoneSettings {
    pub index: u8,
    pub title: String,
    pub visible: bool,
    pub custom_for_tab: bool,
    pub grid_mode: GridMode,
    pub uniform_capsules: bool,
    pub capsule_style: CapsuleStyle,
    pub row_height_px: u16,
    pub width_px: u16,
    pub items: Vec<ModularZoneItem>,
}

impl Default for SingleZoneSettings {
    fn default() -> Self {
        Self {
            index: 1,
            title: "Зона".into(),
            visible: true,
            custom_for_tab: false,
            grid_mode: GridMode::RowsOnly,
            uniform_capsules: true,
            capsule_style: CapsuleStyle::Pill,
            row_height_px: 30,
            width_px: 220,
            items: Vec::new(),
        }
    }
}

fn default_item(id: &str, label: &str, order: i32) -> ModularZoneItem {
    ModularZoneItem {
        id: id.to_string(),
        label: label.to_string(),
        visible: true,
        order,
    }
}

pub fn default_zone_settings(index: u8) -> SingleZoneSettings {
    match index {
        1 => SingleZoneSettings {
            index: 1,
            title: "Навигация (Зона 1)".into(),
            width_px: 210,
            row_height_px: 32,
            items: vec![
                default_item("search", "Поиск и Топ", 1),
                default_item("torrents", "Раздачи", 2),
                default_item("downloads", "Загрузки (Офлайн)", 3),
                default_item("music", "Моя волна", 4),
                default_item("community", "Сообщество", 5),
                default_item("history", "История и Избранное", 6),
                default_item("workspace", "Конструктор", 7),
                default_item("settings", "Настройки", 8),
            ],
            ..Default::default()
        },
        2 => SingleZoneSettings {
            index: 2,
            title: "Быстрые настройки (Зона 2)".into(),
            width_px: 210,
            row_height_px: 26,
            items: vec![
                default_item("browser", "Браузер (AWG/Tor)", 1),
                default_item("rqbit", "rqbit · Раздач", 2),
                default_item("lampa_ip", "Lampa IP", 3),
                default_item("matrix_ip", "MatriX IP", 4),
                default_item("matrix_ver", "MatriX.xxx", 5),
                default_item("awg", "AmneziaWG", 6),
                default_item("webdav_rev", "WebDAV rev.", 7),
                default_item("power_ram", "Питание / ОЗУ (4/6 вкл)", 8),
            ],
            ..Default::default()
        },
        3 => SingleZoneSettings {
            index: 3,
            title: "Верхняя шапка (Зона 3)".into(),
            width_px: 0,
            row_height_px: 36,
            items: vec![
                default_item("mode_switch", "Переключатель режимов", 1),
                default_item("unified_search", "Умный поиск / Magnet", 2),
                default_item("primary_cta", "Главная кнопка", 3),
                default_item("filters_row2", "Ряд 2 · Фильтры", 4),
                default_item("row3_extra", "Ряд 3 · Magnet / Доп.", 5),
            ],
            ..Default::default()
        },
        4 => SingleZoneSettings {
            index: 4,
            title: "Верхний статус-бар (Зона 4)".into(),
            width_px: 0,
            row_height_px: 26,
            items: vec![
                default_item("config_btns", "Кнопка Шапка", 1),
                default_item("context_line", "Контекст списка", 2),
                default_item("records", "Записей", 3),
                default_item("volume", "Объём", 4),
                default_item("max_seeds", "Макс. сидов", 5),
                default_item("speed_dl_ul", "Скорость ↓/↑", 6),
                default_item("free_disk", "Свободно на диске", 7),
                default_item("eco_mode", "Режим Эко", 8),
                default_item("live_status", "Живой статус", 9),
            ],
            ..Default::default()
        },
        5 => SingleZoneSettings {
            index: 5,
            title: "Таблица данных (Зона 5)".into(),
            width_px: 0,
            row_height_px: 30,
            items: vec![
                default_item("poster_thumbs", "Миниатюры постеров", 1),
                default_item("progress_underline", "Прогресс-полоса 2 px", 2),
                default_item("heat_tints", "Цветовые акценты (сиды/КП)", 3),
                default_item("duplicate_subrows", "Дубликаты (1080p / 2160p)", 4),
            ],
            ..Default::default()
        },
        6 => SingleZoneSettings {
            index: 6,
            title: "Правый инспектор (Зона 6)".into(),
            width_px: 320,
            row_height_px: 28,
            items: vec![
                default_item("overview_poster", "Обзор|Кадры · Постер · КП/IMDb", 1),
                default_item("meta_statuses", "Метаданные и статусы", 2),
                default_item("all_versions", "Все версии / Найти 4K", 3),
                default_item("files_engines", "Файлы / Серии / Движки", 4),
                default_item("notes_infohash", "Описание / Заметка / Infohash / Путь", 5),
                default_item("launch_bar", "Нижняя панель запуска", 6),
            ],
            ..Default::default()
        },
        _ => SingleZoneSettings {
            index: 7,
            title: "Нижняя строка (Зона 7)".into(),
            width_px: 0,
            row_height_px: 26,
            items: vec![
                default_item("online_url", "Online URL", 1),
                default_item("awg_status", "AWG", 2),
                default_item("tor_status", "Tor", 3),
                default_item("webdav_status", "WebDAV rev.", 4),
                default_item("activity_cell", "Ячейка активности", 5),
                default_item("sys_metrics", "CPU / RAM / Ping", 6),
                default_item("sleep_timer", "Сон", 7),
                default_item("device_profiles", "ПК | Планш. | Android | ТВ | Лайт", 8),
                default_item("app_version", "Версия", 9),
            ],
            ..Default::default()
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ZonesWorkspaceConfig {
    pub schema_version: u32,
    pub edit_layout_mode: bool,
    pub header_rows_count: u8,
    pub two_line_compact: bool,
    pub use_v2_tables: bool,
    pub zones: BTreeMap<u8, SingleZoneSettings>,
}

impl Default for ZonesWorkspaceConfig {
    fn default() -> Self {
        let mut zones = BTreeMap::new();
        for idx in 1..=7u8 {
            zones.insert(idx, default_zone_settings(idx));
        }
        Self {
            schema_version: ZONES_STATE_SCHEMA_VERSION,
            edit_layout_mode: false,
            header_rows_count: 2,
            two_line_compact: true,
            use_v2_tables: true,
            zones,
        }
    }
}

impl ZonesWorkspaceConfig {
    pub fn normalized(mut self) -> Self {
        let prev_ver = self.schema_version;
        self.schema_version = ZONES_STATE_SCHEMA_VERSION;
        self.use_v2_tables = true;
        self.header_rows_count = self.header_rows_count.clamp(1, 3);
        for idx in 1..=7u8 {
            let z = self
                .zones
                .entry(idx)
                .or_insert_with(|| default_zone_settings(idx));
            z.index = idx;
            z.row_height_px = z.row_height_px.clamp(22, 64);
            z.items.sort_by_key(|i| i.order);
        }
        if prev_ver < 2 {
            let has_in_z4_or_z7 = |id: &str, zs: &BTreeMap<u8, SingleZoneSettings>| {
                zs.get(&4).is_some_and(|z| z.items.iter().any(|i| i.id == id))
                    || zs.get(&7).is_some_and(|z| z.items.iter().any(|i| i.id == id))
            };
            let add_front = !has_in_z4_or_z7("config_btns", &self.zones);
            let add_ctx = !has_in_z4_or_z7("context_line", &self.zones);
            let add_live = !has_in_z4_or_z7("live_status", &self.zones);
            if let Some(z4) = self.zones.get_mut(&4) {
                z4.title = "Верхний статус-бар (Зона 4)".into();
                if add_ctx {
                    z4.items.insert(0, default_item("context_line", "Контекст списка", 0));
                }
                if add_front {
                    z4.items.insert(0, default_item("config_btns", "Кнопки Шапка / Таблица", 0));
                }
                if add_live {
                    z4.items.push(default_item("live_status", "Живой статус", 99));
                }
                for (i, it) in z4.items.iter_mut().enumerate() {
                    it.order = (i as i32) + 1;
                }
            }
        }
        self
    }

    pub fn zone(&self, index: u8) -> &SingleZoneSettings {
        self.zones
            .get(&index.clamp(1, 7))
            .expect("zone 1..=7 always present after normalized()")
    }

    pub fn zone_mut(&mut self, index: u8) -> &mut SingleZoneSettings {
        let idx = index.clamp(1, 7);
        self.zones
            .entry(idx)
            .or_insert_with(|| default_zone_settings(idx))
    }

    pub fn toggle_zone_item(&mut self, zone_index: u8, item_id: &str) {
        if let Some(it) = self.zone_mut(zone_index).items.iter_mut().find(|i| i.id == item_id) {
            it.visible = !it.visible;
        }
    }

    pub fn move_zone_item(&mut self, zone_index: u8, item_id: &str, delta: i32) {
        let items = &mut self.zone_mut(zone_index).items;
        let Some(pos) = items.iter().position(|i| i.id == item_id) else {
            return;
        };
        let target = (pos as i32 + delta).clamp(0, (items.len().saturating_sub(1)) as i32) as usize;
        if target != pos {
            items.swap(pos, target);
            for (i, it) in items.iter_mut().enumerate() {
                it.order = (i as i32) + 1;
            }
        }
    }

    /// Moves a status/summary widget between Zone 4 (`HeaderStatusBar`) and Zone 7 (`StatusBar`).
    pub fn move_widget_between_z4_and_z7(&mut self, from_zone: u8, item_id: &str) -> bool {
        let to_zone = match from_zone {
            4 => 7,
            7 => 4,
            _ => return false,
        };
        let pos = self.zone(from_zone).items.iter().position(|i| i.id == item_id);
        let Some(pos) = pos else {
            return false;
        };
        let mut item = self.zone_mut(from_zone).items.remove(pos);
        item.order = (self.zone(to_zone).items.len() as i32) + 1;
        item.visible = true;
        self.zone_mut(to_zone).items.push(item);
        true
    }

    pub fn reset_zone(&mut self, zone_index: u8) {
        let idx = zone_index.clamp(1, 7);
        self.zones.insert(idx, default_zone_settings(idx));
    }

    pub fn export_layout_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breakpoints_match_spec_thresholds() {
        assert_eq!(BreakpointMode::from_width_px(1280), BreakpointMode::Full);
        assert_eq!(BreakpointMode::from_width_px(960), BreakpointMode::Tablet);
        assert_eq!(BreakpointMode::from_width_px(720), BreakpointMode::Compact);
        assert_eq!(BreakpointMode::from_width_px(600), BreakpointMode::Phone);
    }

    #[test]
    fn widget_moves_cleanly_between_z4_and_z7() {
        let mut cfg = ZonesWorkspaceConfig::default();
        assert!(cfg.move_widget_between_z4_and_z7(4, "eco_mode"));
        assert!(!cfg.zone(4).items.iter().any(|i| i.id == "eco_mode"));
        assert!(cfg.zone(7).items.iter().any(|i| i.id == "eco_mode"));
        assert!(cfg.move_widget_between_z4_and_z7(7, "eco_mode"));
        assert!(cfg.zone(4).items.iter().any(|i| i.id == "eco_mode"));
    }
}
