//! Block 2 of the 4-block profile: `layout.json` (schema_version: 2).
//! Implements 3-level inheritance (`Factory Catalog -> Global Device Profile -> Tab Override`),
//! sparse diff-only tab serialization, safe forward migration with `is_new` flagging,
//! and `rescue_all_hidden()` for `Ctrl+Shift+R`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

use crate::design_config::{DesignConfig, GridMode};

pub const LAYOUT_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceProfileKind {
    Desktop,
    Tablet,
    Android,
    Tv,
    Lite,
}

impl Default for DeviceProfileKind {
    fn default() -> Self {
        Self::Desktop
    }
}

impl DeviceProfileKind {
    pub const ALL: [Self; 5] = [
        Self::Desktop,
        Self::Tablet,
        Self::Android,
        Self::Tv,
        Self::Lite,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Tablet => "tablet",
            Self::Android => "android",
            Self::Tv => "tv",
            Self::Lite => "lite",
        }
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::Desktop => 0,
            Self::Tablet => 1,
            Self::Android => 2,
            Self::Tv => 3,
            Self::Lite => 4,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Tablet,
            2 => Self::Android,
            3 => Self::Tv,
            4 => Self::Lite,
            _ => Self::Desktop,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneId {
    LeftNav,
    QuickSettings,
    Header,
    HeaderStatus,
    Table,
    Inspector,
    BottomStatus,
}

impl ZoneId {
    pub const ALL: [Self; 7] = [
        Self::LeftNav,
        Self::QuickSettings,
        Self::Header,
        Self::HeaderStatus,
        Self::Table,
        Self::Inspector,
        Self::BottomStatus,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::LeftNav => "left_nav",
            Self::QuickSettings => "quick_settings",
            Self::Header => "header",
            Self::HeaderStatus => "header_status",
            Self::Table => "table",
            Self::Inspector => "inspector",
            Self::BottomStatus => "bottom_status",
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::LeftNav => "Левая навигация",
            Self::QuickSettings => "Быстрые настройки",
            Self::Header => "Верхняя шапка",
            Self::HeaderStatus => "Статус-бар шапки",
            Self::Table => "Таблица / список",
            Self::Inspector => "Правый инспектор",
            Self::BottomStatus => "Нижний статус-бар",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FactoryCatalogItem {
    pub id: &'static str,
    pub zone: ZoneId,
    pub label_ru: &'static str,
    pub default_visible: bool,
    pub introduced_in: &'static str,
}

/// Read-only factory catalog of default widgets/controls per zone.
/// New entries added in future releases are automatically flagged `is_new`
/// in `ResolvedView` without resetting existing user configurations.
pub const FACTORY_ZONE_CATALOG: &[FactoryCatalogItem] = &[
    FactoryCatalogItem { id: "nav_search", zone: ZoneId::LeftNav, label_ru: "Поиск и Топ", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "nav_torrents", zone: ZoneId::LeftNav, label_ru: "Раздачи", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "nav_downloads", zone: ZoneId::LeftNav, label_ru: "Загрузки (Офлайн)", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "nav_music", zone: ZoneId::LeftNav, label_ru: "Моя волна", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "nav_community", zone: ZoneId::LeftNav, label_ru: "Сообщество", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "nav_history", zone: ZoneId::LeftNav, label_ru: "История и Избранное", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "nav_workspace", zone: ZoneId::LeftNav, label_ru: "Конструктор", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "nav_settings", zone: ZoneId::LeftNav, label_ru: "Настройки", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "qs_browser", zone: ZoneId::QuickSettings, label_ru: "Браузер", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "qs_power_strip", zone: ZoneId::QuickSettings, label_ru: "Питание / ОЗУ", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "qs_vpn", zone: ZoneId::QuickSettings, label_ru: "AmneziaWG / Tor", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "hdr_search_input", zone: ZoneId::Header, label_ru: "Единый поиск", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "hdr_filters_row", zone: ZoneId::Header, label_ru: "Строка фильтров", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "hdr_status_providers", zone: ZoneId::HeaderStatus, label_ru: "Статус источников", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "tbl_summary_strip", zone: ZoneId::Table, label_ru: "Сводка таблицы", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "insp_overview", zone: ZoneId::Inspector, label_ru: "Обзор и постер", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "insp_actions", zone: ZoneId::Inspector, label_ru: "Кнопки действий", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "sb_engine", zone: ZoneId::BottomStatus, label_ru: "Статус MatriX", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "sb_activity", zone: ZoneId::BottomStatus, label_ru: "Индикатор действий", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "sb_telemetry", zone: ZoneId::BottomStatus, label_ru: "CPU / RAM / Ping", default_visible: true, introduced_in: "1.5.0" },
    FactoryCatalogItem { id: "sb_profiles", zone: ZoneId::BottomStatus, label_ru: "Профили устройств", default_visible: true, introduced_in: "1.5.0" },
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ZoneState {
    pub visible: bool,
    pub width_px: Option<u16>,
    pub height_px: Option<u16>,
    pub grid_mode: Option<GridMode>,
    pub order: Vec<String>,
    pub hidden_items: Vec<String>,
    pub pinned_items: Vec<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for ZoneState {
    fn default() -> Self {
        Self {
            visible: true,
            width_px: None,
            height_px: None,
            grid_mode: None,
            order: Vec::new(),
            hidden_items: Vec::new(),
            pinned_items: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

/// Sparse diff override for a tab zone: ONLY fields differing from the global device profile
/// are populated and serialized to JSON.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ZoneOverride {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_px: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height_px: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid_mode: Option<GridMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_items: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned_items: Option<Vec<String>>,
}

impl ZoneOverride {
    pub fn is_empty(&self) -> bool {
        self.visible.is_none()
            && self.width_px.is_none()
            && self.height_px.is_none()
            && self.grid_mode.is_none()
            && self.order.is_none()
            && self.hidden_items.is_none()
            && self.pinned_items.is_none()
    }

    pub fn diff_from(base: &ZoneState, desired: &ZoneState) -> Self {
        Self {
            visible: (desired.visible != base.visible).then_some(desired.visible),
            width_px: (desired.width_px != base.width_px).then_some(desired.width_px).flatten(),
            height_px: (desired.height_px != base.height_px).then_some(desired.height_px).flatten(),
            grid_mode: (desired.grid_mode != base.grid_mode).then_some(desired.grid_mode).flatten(),
            order: (desired.order != base.order).then(|| desired.order.clone()),
            hidden_items: (desired.hidden_items != base.hidden_items)
                .then(|| desired.hidden_items.clone()),
            pinned_items: (desired.pinned_items != base.pinned_items)
                .then(|| desired.pinned_items.clone()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TabLayoutOverride {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub zone_overrides: BTreeMap<String, ZoneOverride>,
}

impl TabLayoutOverride {
    pub fn prune_empty(&mut self) {
        self.zone_overrides.retain(|_, v| !v.is_empty());
    }

    pub fn is_empty(&self) -> bool {
        self.zone_overrides.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceProfileLayout {
    pub zones: BTreeMap<String, ZoneState>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutCustomPresets {
    pub header: BTreeMap<String, Vec<String>>,
    pub table: BTreeMap<String, Vec<String>>,
    pub zones: BTreeMap<String, BTreeMap<String, ZoneOverride>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedItem {
    pub id: String,
    pub label_ru: String,
    pub visible: bool,
    pub is_new: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedZoneView {
    pub zone: ZoneId,
    pub visible: bool,
    pub width_px: Option<u16>,
    pub height_px: Option<u16>,
    pub grid_mode: GridMode,
    pub items: Vec<ResolvedItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedView {
    pub profile: DeviceProfileKind,
    pub tab_id: String,
    pub revision: u64,
    pub zones: BTreeMap<ZoneId, ResolvedZoneView>,
    pub has_new_items: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutConfig {
    pub schema_version: u32,
    pub revision: u64,
    pub active_device_profile: DeviceProfileKind,
    pub sync_search_position: bool,
    pub custom_presets: LayoutCustomPresets,
    pub device_profiles: BTreeMap<String, DeviceProfileLayout>,
    pub tabs: BTreeMap<String, TabLayoutOverride>,
    pub known_catalog_ids: Vec<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        let known = FACTORY_ZONE_CATALOG.iter().map(|i| i.id.to_string()).collect();
        let mut device_profiles = BTreeMap::new();
        device_profiles.insert(
            DeviceProfileKind::Desktop.as_str().to_string(),
            DeviceProfileLayout::default(),
        );
        Self {
            schema_version: LAYOUT_SCHEMA_VERSION,
            revision: 1,
            active_device_profile: DeviceProfileKind::Desktop,
            sync_search_position: true,
            custom_presets: LayoutCustomPresets::default(),
            device_profiles,
            tabs: BTreeMap::new(),
            known_catalog_ids: known,
            extra: BTreeMap::new(),
        }
    }
}

impl LayoutConfig {
    pub fn normalized(mut self) -> Self {
        self.schema_version = LAYOUT_SCHEMA_VERSION;
        for tab in self.tabs.values_mut() {
            tab.prune_empty();
        }
        self.tabs.retain(|_, tab| !tab.is_empty());
        self
    }

    pub fn set_tab_zone_override_diff(
        &mut self,
        tab_id: &str,
        zone: ZoneId,
        desired: &ZoneState,
    ) {
        let profile_key = self.active_device_profile.as_str();
        let base = self
            .device_profiles
            .get(profile_key)
            .and_then(|p| p.zones.get(zone.as_str()))
            .cloned()
            .unwrap_or_default();
        let diff = ZoneOverride::diff_from(&base, desired);
        if diff.is_empty() {
            if let Some(tab) = self.tabs.get_mut(tab_id) {
                tab.zone_overrides.remove(zone.as_str());
                if tab.is_empty() {
                    self.tabs.remove(tab_id);
                }
            }
        } else {
            self.tabs
                .entry(tab_id.to_string())
                .or_default()
                .zone_overrides
                .insert(zone.as_str().to_string(), diff);
        }
        self.revision = self.revision.saturating_add(1);
    }

    /// Computes the 3-level cascade (`Factory -> Global device profile -> Tab override`).
    /// Call once on tab/settings change; never invoke during list scroll.
    pub fn resolve_for_tab(&self, tab_id: &str, design: &DesignConfig) -> ResolvedView {
        self.resolve_for_tab_with_catalog(tab_id, design, FACTORY_ZONE_CATALOG)
    }

    pub fn resolve_for_tab_with_catalog(
        &self,
        tab_id: &str,
        design: &DesignConfig,
        catalog: &[FactoryCatalogItem],
    ) -> ResolvedView {
        let profile_layout = self
            .device_profiles
            .get(self.active_device_profile.as_str());
        let tab_layout = self.tabs.get(tab_id);
        let known: BTreeSet<&str> = self.known_catalog_ids.iter().map(String::as_str).collect();
        let mut zones = BTreeMap::new();
        let mut has_new_items = false;

        for zone in ZoneId::ALL {
            let zkey = zone.as_str();
            let global_z = profile_layout.and_then(|p| p.zones.get(zkey));
            let tab_z = tab_layout.and_then(|t| t.zone_overrides.get(zkey));

            let visible = tab_z
                .and_then(|o| o.visible)
                .or_else(|| global_z.map(|g| g.visible))
                .unwrap_or(true);
            let width_px = tab_z
                .and_then(|o| o.width_px)
                .or_else(|| global_z.and_then(|g| g.width_px));
            let height_px = tab_z
                .and_then(|o| o.height_px)
                .or_else(|| global_z.and_then(|g| g.height_px));
            let grid_mode = tab_z
                .and_then(|o| o.grid_mode)
                .or_else(|| global_z.and_then(|g| g.grid_mode))
                .unwrap_or_else(|| design.effective_grid_mode(zkey));

            let hidden_slice = tab_z
                .and_then(|o| o.hidden_items.as_deref())
                .or_else(|| global_z.map(|g| g.hidden_items.as_slice()))
                .unwrap_or(&[]);
            let hidden_set: BTreeSet<&str> = hidden_slice.iter().map(String::as_str).collect();

            let order_slice = tab_z
                .and_then(|o| o.order.as_deref())
                .or_else(|| global_z.map(|g| g.order.as_slice()))
                .unwrap_or(&[]);

            let mut zone_items: Vec<ResolvedItem> = catalog
                .iter()
                .filter(|item| item.zone == zone)
                .map(|item| {
                    let is_new = !known.contains(item.id);
                    if is_new {
                        has_new_items = true;
                    }
                    ResolvedItem {
                        id: item.id.to_string(),
                        label_ru: item.label_ru.to_string(),
                        visible: item.default_visible && !hidden_set.contains(item.id),
                        is_new,
                    }
                })
                .collect();

            if !order_slice.is_empty() {
                zone_items.sort_by_key(|it| {
                    order_slice
                        .iter()
                        .position(|id| id == &it.id)
                        .unwrap_or(usize::MAX)
                });
            }

            zones.insert(
                zone,
                ResolvedZoneView {
                    zone,
                    visible,
                    width_px,
                    height_px,
                    grid_mode,
                    items: zone_items,
                },
            );
        }

        ResolvedView {
            profile: self.active_device_profile,
            tab_id: tab_id.to_string(),
            revision: self.revision,
            zones,
            has_new_items,
        }
    }

    pub fn acknowledge_catalog_items(&mut self) {
        let mut set: BTreeSet<String> = self.known_catalog_ids.iter().cloned().collect();
        for item in FACTORY_ZONE_CATALOG {
            set.insert(item.id.to_string());
        }
        self.known_catalog_ids = set.into_iter().collect();
    }

    /// Restores visibility of all zones across every device profile and tab override.
    pub fn rescue_all_hidden(&mut self) {
        for profile in self.device_profiles.values_mut() {
            for z in profile.zones.values_mut() {
                z.visible = true;
            }
        }
        for tab in self.tabs.values_mut() {
            for ov in tab.zone_overrides.values_mut() {
                if ov.visible == Some(false) {
                    ov.visible = None;
                }
            }
            tab.prune_empty();
        }
        self.tabs.retain(|_, t| !t.is_empty());
        self.revision = self.revision.saturating_add(1);
    }
}

#[cfg(test)]
#[path = "layout_config_tests.rs"]
mod tests;

