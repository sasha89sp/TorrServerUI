//! Cross-platform appearance, navigation, motion, and optional UI chrome settings
//! inspired by the minimalist Fluent 2 graphite aesthetic.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavPosition {
    Side,
    Top,
}

impl Default for NavPosition {
    fn default() -> Self {
        Self::Top
    }
}

impl NavPosition {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Side => 0,
            Self::Top => 1,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            0 => Self::Side,
            _ => Self::Top,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimationMode {
    Full,
    Minimal,
    Off,
}

impl Default for AnimationMode {
    fn default() -> Self {
        Self::Full
    }
}

impl AnimationMode {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Full => 0,
            Self::Minimal => 1,
            Self::Off => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Minimal,
            2 => Self::Off,
            _ => Self::Full,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiFontPreset {
    Default,
    SegoeUiVariable,
    Inter,
    Roboto,
}

impl Default for UiFontPreset {
    fn default() -> Self {
        Self::Default
    }
}

impl UiFontPreset {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Default => 0,
            Self::SegoeUiVariable => 1,
            Self::Inter => 2,
            Self::Roboto => 3,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::SegoeUiVariable,
            2 => Self::Inter,
            3 => Self::Roboto,
            _ => Self::Default,
        }
    }

    pub fn slint_family(self) -> &'static str {
        match self {
            Self::Default => "",
            Self::SegoeUiVariable => "Segoe UI Variable Text",
            Self::Inter => "Inter",
            Self::Roboto => "Roboto",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MonoFontPreset {
    Default,
    CascadiaMono,
    Consolas,
    JetBrainsMono,
}

impl Default for MonoFontPreset {
    fn default() -> Self {
        Self::Default
    }
}

impl MonoFontPreset {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Default => 0,
            Self::CascadiaMono => 1,
            Self::Consolas => 2,
            Self::JetBrainsMono => 3,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::CascadiaMono,
            2 => Self::Consolas,
            3 => Self::JetBrainsMono,
            _ => Self::Default,
        }
    }

    pub fn slint_family(self) -> &'static str {
        match self {
            Self::Default => "Cascadia Mono",
            Self::CascadiaMono => "Cascadia Mono",
            Self::Consolas => "Consolas",
            Self::JetBrainsMono => "JetBrains Mono",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiAppearanceSettings {
    pub nav_position: NavPosition,
    pub animation_mode: AnimationMode,
    pub base_font_size: u8,
    pub compact_density: bool,
    pub ui_font_preset: UiFontPreset,
    pub mono_font_preset: MonoFontPreset,
    pub show_sparklines_diag: bool,
    pub show_sparklines_torrents: bool,
    pub show_top_search_bar: bool,
    pub show_status_bar: bool,
    pub show_status_activity: bool,
    pub show_status_telemetry: bool,
    pub show_status_mode_switcher: bool,
    pub heat_tint_metrics: bool,
    pub show_sidebar_badges: bool,
}

impl Default for UiAppearanceSettings {
    fn default() -> Self {
        Self {
            nav_position: NavPosition::Top,
            animation_mode: AnimationMode::Full,
            base_font_size: 13,
            compact_density: false,
            ui_font_preset: UiFontPreset::Default,
            mono_font_preset: MonoFontPreset::Default,
            show_sparklines_diag: true,
            show_sparklines_torrents: true,
            show_top_search_bar: true,
            show_status_bar: true,
            show_status_activity: true,
            show_status_telemetry: true,
            show_status_mode_switcher: true,
            heat_tint_metrics: true,
            show_sidebar_badges: true,
        }
    }
}

impl UiAppearanceSettings {
    pub fn normalized(mut self) -> Self {
        self.base_font_size = self.base_font_size.clamp(11, 20);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_graphite_ready_with_all_optional_chrome_enabled() {
        let cfg = UiAppearanceSettings::default();
        assert_eq!(cfg.nav_position, NavPosition::Top);
        assert_eq!(cfg.animation_mode, AnimationMode::Full);
        assert_eq!(cfg.base_font_size, 13);
        assert!(cfg.show_sparklines_diag);
        assert!(cfg.show_sparklines_torrents);
        assert!(cfg.show_status_bar);
        assert!(cfg.heat_tint_metrics);
    }

    #[test]
    fn font_size_clamps_to_safe_bounds() {
        let mut cfg = UiAppearanceSettings::default();
        cfg.base_font_size = 5;
        assert_eq!(cfg.clone().normalized().base_font_size, 11);
        cfg.base_font_size = 42;
        assert_eq!(cfg.normalized().base_font_size, 20);
    }

    #[test]
    fn roundtrip_and_missing_fields_default_cleanly() {
        let empty: UiAppearanceSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, UiAppearanceSettings::default());
        let json = serde_json::to_string(&empty).unwrap();
        let back: UiAppearanceSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(back, empty);
    }
}
