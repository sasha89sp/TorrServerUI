//! Block 1 of the 4-block profile: `design.json` (schema_version: 2).
//! Stores theme, accent, continuous pixel sliders, grid mode, Uniform Alignment Capsules,
//! decorator slots, and clean-screen `hide_gear_buttons` flag.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

use crate::argus_themes::{is_valid_hex_color, ArgusThemeId};
use crate::icon_config::IconSystemConfig;

pub const DESIGN_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GridMode {
    None,
    RowsOnly,
    Full,
}

impl Default for GridMode {
    fn default() -> Self {
        Self::RowsOnly
    }
}

impl GridMode {
    pub fn as_index(self) -> i32 {
        match self {
            Self::None => 0,
            Self::RowsOnly => 1,
            Self::Full => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            0 => Self::None,
            2 => Self::Full,
            _ => Self::RowsOnly,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapsuleStyle {
    Outline,
    Soft,
    Pill,
}

impl Default for CapsuleStyle {
    fn default() -> Self {
        Self::Outline
    }
}

impl CapsuleStyle {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Outline => 0,
            Self::Soft => 1,
            Self::Pill => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Soft,
            2 => Self::Pill,
            _ => Self::Outline,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowStyle {
    Flat,
    Zebra,
}

impl Default for RowStyle { fn default() -> Self { Self::Flat } }
impl RowStyle {
    pub fn as_index(self) -> i32 { match self { Self::Flat => 0, Self::Zebra => 1 } }
    pub fn from_index(idx: i32) -> Self { if idx == 1 { Self::Zebra } else { Self::Flat } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectionStyle {
    LeftBar,
    SoftFill,
    Outline,
}

impl Default for SelectionStyle { fn default() -> Self { Self::LeftBar } }
impl SelectionStyle {
    pub fn as_index(self) -> i32 { match self { Self::LeftBar => 0, Self::SoftFill => 1, Self::Outline => 2 } }
    pub fn from_index(idx: i32) -> Self { match idx { 1 => Self::SoftFill, 2 => Self::Outline, _ => Self::LeftBar } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BadgeStyle {
    Outline,
    Soft,
    Plain,
}

impl Default for BadgeStyle { fn default() -> Self { Self::Outline } }
impl BadgeStyle {
    pub fn as_index(self) -> i32 { match self { Self::Outline => 0, Self::Soft => 1, Self::Plain => 2 } }
    pub fn from_index(idx: i32) -> Self { match idx { 1 => Self::Soft, 2 => Self::Plain, _ => Self::Outline } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionLevel {
    Off,
    Subtle,
    Fluent,
}

impl Default for MotionLevel {
    fn default() -> Self {
        Self::Subtle
    }
}

impl MotionLevel {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Off => 0,
            Self::Subtle => 1,
            Self::Fluent => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            0 => Self::Off,
            2 => Self::Fluent,
            _ => Self::Subtle,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CapsuleConfig {
    pub enabled: bool,
    pub style: CapsuleStyle,
    pub width_px: u16,
    pub height_px: u16,
}

impl Default for CapsuleConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            style: CapsuleStyle::Outline,
            width_px: 220,
            height_px: 30,
        }
    }
}

impl CapsuleConfig {
    pub fn normalized(mut self) -> Self {
        self.width_px = self.width_px.clamp(140, 280);
        self.height_px = self.height_px.clamp(24, 40);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DecoratorConfig {
    // Enabled by default
    pub mica_glow_pct: u8,
    pub heatmaps_enabled: bool,
    pub progress_underline: bool,
    // Future-ready decorator slots (off/basic by default)
    pub row_style: RowStyle,
    pub selection_style: SelectionStyle,
    pub badge_style: BadgeStyle,
    pub ambient_poster_tint: bool,
    pub active_row_pulse: bool,
    pub cell_sparklines: bool,
    pub motion_level: MotionLevel,
}

impl Default for DecoratorConfig {
    fn default() -> Self {
        Self {
            mica_glow_pct: 35,
            heatmaps_enabled: true,
            progress_underline: true,
            row_style: RowStyle::Flat,
            selection_style: SelectionStyle::LeftBar,
            badge_style: BadgeStyle::Outline,
            ambient_poster_tint: false,
            active_row_pulse: false,
            cell_sparklines: false,
            motion_level: MotionLevel::Subtle,
        }
    }
}

impl DecoratorConfig {
    pub fn normalized(mut self) -> Self {
        self.mica_glow_pct = self.mica_glow_pct.min(100);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesignSliders {
    pub table_row_height_px: u16,
    pub settings_row_height_px: u16,
    pub base_font_size_px: u16,
    pub poster_size_px: u16,
    pub corner_radius_px: u16,
    pub grid_opacity_pct: u8,
    pub mica_glow_pct: u8,
    pub left_nav_width_px: u16,
    pub right_inspector_width_px: u16,
    pub unified_search_width_px: u16,
    pub header_row1_height_px: u16,
    pub header_row2_height_px: u16,
    pub header_status_height_px: u16,
    pub bottom_status_height_px: u16,
    pub settings_col2_width_px: u16,
    pub settings_col3_width_px: u16,
    pub capsule_height_px: u16,
    pub capsule_width_px: u16,
}

impl Default for DesignSliders {
    fn default() -> Self {
        Self {
            table_row_height_px: 38,
            settings_row_height_px: 46,
            base_font_size_px: 13,
            poster_size_px: 28,
            corner_radius_px: 6,
            grid_opacity_pct: 6,
            mica_glow_pct: 35,
            left_nav_width_px: 216,
            right_inspector_width_px: 300,
            unified_search_width_px: 420,
            header_row1_height_px: 36,
            header_row2_height_px: 32,
            header_status_height_px: 30,
            bottom_status_height_px: 28,
            settings_col2_width_px: 170,
            settings_col3_width_px: 230,
            capsule_height_px: 30,
            capsule_width_px: 220,
        }
    }
}

impl DesignSliders {
    pub fn normalized(mut self) -> Self {
        self.table_row_height_px = self.table_row_height_px.clamp(24, 64);
        self.settings_row_height_px = self.settings_row_height_px.clamp(34, 64);
        self.base_font_size_px = self.base_font_size_px.clamp(10, 22);
        self.poster_size_px = self.poster_size_px.clamp(18, 48);
        self.corner_radius_px = self.corner_radius_px.min(14);
        self.grid_opacity_pct = self.grid_opacity_pct.min(30);
        self.mica_glow_pct = self.mica_glow_pct.min(100);
        self.left_nav_width_px = self.left_nav_width_px.clamp(160, 320);
        self.right_inspector_width_px = self.right_inspector_width_px.clamp(220, 440);
        self.unified_search_width_px = self.unified_search_width_px.clamp(220, 640);
        self.header_row1_height_px = self.header_row1_height_px.clamp(30, 46);
        self.header_row2_height_px = self.header_row2_height_px.clamp(26, 40);
        self.header_status_height_px = self.header_status_height_px.clamp(24, 40);
        self.bottom_status_height_px = self.bottom_status_height_px.clamp(24, 38);
        self.settings_col2_width_px = self.settings_col2_width_px.clamp(120, 260);
        self.settings_col3_width_px = self.settings_col3_width_px.clamp(160, 320);
        self.capsule_height_px = self.capsule_height_px.clamp(24, 40);
        self.capsule_width_px = self.capsule_width_px.clamp(140, 280);
        self
    }

    pub fn set_by_key(&mut self, key: &str, raw_value: i32) -> bool {
        let v = raw_value.max(0);
        match key {
            "table_row_height_px" => self.table_row_height_px = v.clamp(24, 64) as u16,
            "settings_row_height_px" => self.settings_row_height_px = v.clamp(34, 64) as u16,
            "base_font_size_px" => self.base_font_size_px = v.clamp(10, 22) as u16,
            "poster_size_px" => self.poster_size_px = v.clamp(18, 48) as u16,
            "corner_radius_px" => self.corner_radius_px = v.min(14) as u16,
            "grid_opacity_pct" => self.grid_opacity_pct = v.min(30) as u8,
            "mica_glow_pct" => self.mica_glow_pct = v.min(100) as u8,
            "left_nav_width_px" => self.left_nav_width_px = v.clamp(160, 320) as u16,
            "right_inspector_width_px" => self.right_inspector_width_px = v.clamp(220, 440) as u16,
            "unified_search_width_px" => self.unified_search_width_px = v.clamp(220, 640) as u16,
            "header_row1_height_px" => self.header_row1_height_px = v.clamp(30, 46) as u16,
            "header_row2_height_px" => self.header_row2_height_px = v.clamp(26, 40) as u16,
            "header_status_height_px" => self.header_status_height_px = v.clamp(24, 40) as u16,
            "bottom_status_height_px" => self.bottom_status_height_px = v.clamp(24, 38) as u16,
            "settings_col2_width_px" => self.settings_col2_width_px = v.clamp(120, 260) as u16,
            "settings_col3_width_px" => self.settings_col3_width_px = v.clamp(160, 320) as u16,
            "capsule_height_px" => self.capsule_height_px = v.clamp(24, 40) as u16,
            "capsule_width_px" => self.capsule_width_px = v.clamp(140, 280) as u16,
            _ => return false,
        }
        true
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesignConfig {
    pub schema_version: u32,
    pub theme_id: ArgusThemeId,
    pub use_system_accent: bool,
    pub accent_hex: String,
    pub grid_mode: GridMode,
    pub zone_grid_overrides: BTreeMap<String, GridMode>,
    pub settings_grid_override: Option<GridMode>,
    pub capsules: CapsuleConfig,
    pub zone_capsule_overrides: BTreeMap<String, CapsuleConfig>,
    pub settings_capsule_override: Option<CapsuleConfig>,
    pub sliders: DesignSliders,
    pub decorators: DecoratorConfig,
    pub hide_gear_buttons: bool,
    pub icon_system: IconSystemConfig,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for DesignConfig {
    fn default() -> Self {
        Self {
            schema_version: DESIGN_SCHEMA_VERSION,
            theme_id: ArgusThemeId::ArgusGraphite,
            use_system_accent: false,
            accent_hex: "#22d3ee".to_string(),
            grid_mode: GridMode::RowsOnly,
            zone_grid_overrides: BTreeMap::new(),
            settings_grid_override: None,
            capsules: CapsuleConfig::default(),
            zone_capsule_overrides: BTreeMap::new(),
            settings_capsule_override: None,
            sliders: DesignSliders::default(),
            decorators: DecoratorConfig::default(),
            hide_gear_buttons: false,
            icon_system: IconSystemConfig::default(),
            extra: BTreeMap::new(),
        }
    }
}

impl DesignConfig {
    pub fn normalized(mut self) -> Self {
        self.schema_version = DESIGN_SCHEMA_VERSION;
        self.sliders = self.sliders.normalized();
        self.decorators.mica_glow_pct = self.sliders.mica_glow_pct;
        self.decorators = self.decorators.normalized();
        self.capsules.height_px = self.sliders.capsule_height_px;
        self.capsules.width_px = self.sliders.capsule_width_px;
        self.capsules = self.capsules.normalized();
        for cap in self.zone_capsule_overrides.values_mut() {
            *cap = cap.clone().normalized();
        }
        if let Some(ref mut cap) = self.settings_capsule_override {
            *cap = cap.clone().normalized();
        }
        if !is_valid_hex_color(&self.accent_hex) {
            self.accent_hex = self.theme_id.palette().accent.to_string();
        }
        self.icon_system = self.icon_system.normalized();
        self
    }

    pub fn set_slider_by_key(&mut self, key: &str, raw_value: i32) -> bool {
        let changed = self.sliders.set_by_key(key, raw_value);
        if changed {
            if key == "mica_glow_pct" {
                self.decorators.mica_glow_pct = self.sliders.mica_glow_pct;
            } else if key == "capsule_height_px" {
                self.capsules.height_px = self.sliders.capsule_height_px;
            } else if key == "capsule_width_px" {
                self.capsules.width_px = self.sliders.capsule_width_px;
            }
        }
        changed
    }

    pub fn reset_sliders(&mut self) {
        self.sliders = DesignSliders::default();
        self.decorators.mica_glow_pct = self.sliders.mica_glow_pct;
        self.capsules.height_px = self.sliders.capsule_height_px;
        self.capsules.width_px = self.sliders.capsule_width_px;
    }

    pub fn effective_grid_mode(&self, zone_id: &str) -> GridMode {
        if zone_id == "settings" {
            return self.settings_grid_override.unwrap_or(self.grid_mode);
        }
        self.zone_grid_overrides
            .get(zone_id)
            .copied()
            .unwrap_or(self.grid_mode)
    }

    pub fn effective_capsule(&self, zone_id: &str) -> CapsuleConfig {
        if zone_id == "settings" {
            return self
                .settings_capsule_override
                .clone()
                .unwrap_or_else(|| self.capsules.clone());
        }
        self.zone_capsule_overrides
            .get(zone_id)
            .cloned()
            .unwrap_or_else(|| self.capsules.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sliders_clamp_strictly_to_argus_bounds() {
        let mut cfg = DesignConfig::default();
        cfg.sliders.table_row_height_px = 5;
        cfg.sliders.settings_row_height_px = 120;
        cfg.sliders.base_font_size_px = 99;
        cfg.sliders.grid_opacity_pct = 80;
        cfg.sliders.unified_search_width_px = 50;
        cfg.accent_hex = "not-a-color".to_string();
        let norm = cfg.normalized();
        assert_eq!(norm.sliders.table_row_height_px, 24);
        assert_eq!(norm.sliders.settings_row_height_px, 64);
        assert_eq!(norm.sliders.base_font_size_px, 22);
        assert_eq!(norm.sliders.grid_opacity_pct, 30);
        assert_eq!(norm.sliders.unified_search_width_px, 220);
        assert_eq!(norm.accent_hex, "#22d3ee");
    }

    #[test]
    fn key_setter_syncs_decorator_and_capsule_fields() {
        let mut cfg = DesignConfig::default();
        assert!(cfg.set_slider_by_key("mica_glow_pct", 72));
        assert_eq!(cfg.decorators.mica_glow_pct, 72);
        assert!(cfg.set_slider_by_key("capsule_height_px", 34));
        assert_eq!(cfg.capsules.height_px, 34);
        assert!(!cfg.set_slider_by_key("nonexistent_key", 10));
    }

    #[test]
    fn empty_json_defaults_cleanly_and_preserves_extra() {
        let cfg: DesignConfig = serde_json::from_str(r#"{"future_token": 42}"#).unwrap();
        assert_eq!(cfg.schema_version, 2);
        assert_eq!(cfg.theme_id, ArgusThemeId::ArgusGraphite);
        assert_eq!(cfg.sliders.table_row_height_px, 38);
        assert!(!cfg.hide_gear_buttons);
        assert!(cfg.decorators.heatmaps_enabled);
        assert!(cfg.decorators.progress_underline);
        assert!(!cfg.decorators.ambient_poster_tint);
        assert_eq!(cfg.extra.get("future_token").and_then(Value::as_i64), Some(42));
    }
}
