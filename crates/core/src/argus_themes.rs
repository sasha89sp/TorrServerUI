//! Built-in Argus Studio Standard theme palettes (6 themes) and accent presets.
//! Keeps exact restrained Windows 11 / Argus matte graphite color tokens centralized
//! so Slint and Rust stay synchronized from one source of truth.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArgusThemeId {
    ArgusGraphite,
    MidnightSlate,
    WarmObsidian,
    DeepNord,
    PureDark,
    LightMica,
}

impl Default for ArgusThemeId {
    fn default() -> Self {
        Self::ArgusGraphite
    }
}

impl ArgusThemeId {
    pub const ALL: [Self; 6] = [
        Self::ArgusGraphite,
        Self::MidnightSlate,
        Self::WarmObsidian,
        Self::DeepNord,
        Self::PureDark,
        Self::LightMica,
    ];

    pub fn as_index(self) -> i32 {
        match self {
            Self::ArgusGraphite => 0,
            Self::MidnightSlate => 1,
            Self::WarmObsidian => 2,
            Self::DeepNord => 3,
            Self::PureDark => 4,
            Self::LightMica => 5,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::MidnightSlate,
            2 => Self::WarmObsidian,
            3 => Self::DeepNord,
            4 => Self::PureDark,
            5 => Self::LightMica,
            _ => Self::ArgusGraphite,
        }
    }

    pub fn id_str(self) -> &'static str {
        match self {
            Self::ArgusGraphite => "argus_graphite",
            Self::MidnightSlate => "midnight_slate",
            Self::WarmObsidian => "warm_obsidian",
            Self::DeepNord => "deep_nord",
            Self::PureDark => "pure_dark",
            Self::LightMica => "light_mica",
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::ArgusGraphite => "Argus Graphite",
            Self::MidnightSlate => "Midnight Slate",
            Self::WarmObsidian => "Warm Obsidian",
            Self::DeepNord => "Deep Nord",
            Self::PureDark => "Pure Dark",
            Self::LightMica => "Light Mica",
        }
    }

    pub fn is_dark(self) -> bool {
        !matches!(self, Self::LightMica)
    }

    pub fn palette(self) -> ArgusPalette {
        match self {
            Self::ArgusGraphite => ArgusPalette {
                id: self,
                window_bg: "#111317",
                table_bg: "#1c1c1e",
                table_alt_bg: "#16181d",
                header_bg: "#17171a",
                popover_bg: "#232327",
                popover_border: "#38383d",
                zone_border: "#2a2f38",
                header_divider: "#2c2c30",
                selected_bg: "#1e2f3d",
                selected_bar: "#38bdf8",
                primary_btn_bg: "#17272e",
                accent: "#22d3ee",
                text_primary: "#e8e8ea",
                text_secondary: "#9a9aa2",
                text_muted: "#6e6e77",
                status_ok: "#34d399",
                status_running: "#38bdf8",
                status_warn: "#f59e0b",
                status_skip: "#6e6e77",
                status_error: "#fb7185",
                heat_seeds: "#d97706",
                heat_size: "#8b5cf6",
                heat_audio_lossless: "#22d3ee",
                heat_audio_low: "#6e6e77",
                heat_latency_warn: "#f59e0b",
                heat_latency_err: "#fb7185",
            },
            Self::MidnightSlate => ArgusPalette {
                id: self,
                window_bg: "#0f141c",
                table_bg: "#161d28",
                table_alt_bg: "#121822",
                header_bg: "#121923",
                popover_bg: "#1c2533",
                popover_border: "#303d52",
                zone_border: "#253142",
                header_divider: "#283548",
                selected_bg: "#1c3347",
                selected_bar: "#38bdf8",
                primary_btn_bg: "#142a3a",
                accent: "#38bdf8",
                text_primary: "#e6edf5",
                text_secondary: "#93a3b8",
                text_muted: "#64748b",
                status_ok: "#34d399",
                status_running: "#38bdf8",
                status_warn: "#f59e0b",
                status_skip: "#64748b",
                status_error: "#fb7185",
                heat_seeds: "#d97706",
                heat_size: "#8b5cf6",
                heat_audio_lossless: "#38bdf8",
                heat_audio_low: "#64748b",
                heat_latency_warn: "#f59e0b",
                heat_latency_err: "#fb7185",
            },
            Self::WarmObsidian => ArgusPalette {
                id: self,
                window_bg: "#141210",
                table_bg: "#1e1b18",
                table_alt_bg: "#191614",
                header_bg: "#181513",
                popover_bg: "#26221f",
                popover_border: "#3e3731",
                zone_border: "#302b26",
                header_divider: "#342e29",
                selected_bg: "#2f2a22",
                selected_bar: "#f59e0b",
                primary_btn_bg: "#2a2319",
                accent: "#f59e0b",
                text_primary: "#ece6df",
                text_secondary: "#a79d93",
                text_muted: "#776e66",
                status_ok: "#34d399",
                status_running: "#38bdf8",
                status_warn: "#f59e0b",
                status_skip: "#776e66",
                status_error: "#fb7185",
                heat_seeds: "#d97706",
                heat_size: "#8b5cf6",
                heat_audio_lossless: "#f59e0b",
                heat_audio_low: "#776e66",
                heat_latency_warn: "#f59e0b",
                heat_latency_err: "#fb7185",
            },
            Self::DeepNord => ArgusPalette {
                id: self,
                window_bg: "#1c2128",
                table_bg: "#242a33",
                table_alt_bg: "#20252e",
                header_bg: "#1f242c",
                popover_bg: "#2b323d",
                popover_border: "#414b5b",
                zone_border: "#333c4a",
                header_divider: "#384150",
                selected_bg: "#2b3d4f",
                selected_bar: "#58b7d4",
                primary_btn_bg: "#213340",
                accent: "#58b7d4",
                text_primary: "#e5e9f0",
                text_secondary: "#9aa5b5",
                text_muted: "#6e7a8c",
                status_ok: "#6bbf8e",
                status_running: "#58b7d4",
                status_warn: "#e0ad58",
                status_skip: "#6e7a8c",
                status_error: "#e07480",
                heat_seeds: "#d97706",
                heat_size: "#8b5cf6",
                heat_audio_lossless: "#58b7d4",
                heat_audio_low: "#6e7a8c",
                heat_latency_warn: "#e0ad58",
                heat_latency_err: "#e07480",
            },
            Self::PureDark => ArgusPalette {
                id: self,
                window_bg: "#090a0c",
                table_bg: "#101114",
                table_alt_bg: "#0c0d10",
                header_bg: "#0d0e11",
                popover_bg: "#18191d",
                popover_border: "#2c2d33",
                zone_border: "#202227",
                header_divider: "#24262c",
                selected_bg: "#162633",
                selected_bar: "#22d3ee",
                primary_btn_bg: "#112129",
                accent: "#22d3ee",
                text_primary: "#f0f0f2",
                text_secondary: "#9898a1",
                text_muted: "#686870",
                status_ok: "#34d399",
                status_running: "#38bdf8",
                status_warn: "#f59e0b",
                status_skip: "#686870",
                status_error: "#fb7185",
                heat_seeds: "#d97706",
                heat_size: "#8b5cf6",
                heat_audio_lossless: "#22d3ee",
                heat_audio_low: "#686870",
                heat_latency_warn: "#f59e0b",
                heat_latency_err: "#fb7185",
            },
            Self::LightMica => ArgusPalette {
                id: self,
                window_bg: "#f3f4f6",
                table_bg: "#ffffff",
                table_alt_bg: "#f8f9fb",
                header_bg: "#f0f2f5",
                popover_bg: "#ffffff",
                popover_border: "#cfd4dc",
                zone_border: "#d8dce3",
                header_divider: "#dde1e7",
                selected_bg: "#e3f1fa",
                selected_bar: "#0284c7",
                primary_btn_bg: "#e6f4f8",
                accent: "#0891b2",
                text_primary: "#181a1f",
                text_secondary: "#525866",
                text_muted: "#848c99",
                status_ok: "#0f7b0f",
                status_running: "#0284c7",
                status_warn: "#b45309",
                status_skip: "#7b818c",
                status_error: "#c42b1c",
                heat_seeds: "#d97706",
                heat_size: "#7c3aed",
                heat_audio_lossless: "#0891b2",
                heat_audio_low: "#7b818c",
                heat_latency_warn: "#b45309",
                heat_latency_err: "#c42b1c",
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArgusPalette {
    pub id: ArgusThemeId,
    pub window_bg: &'static str,
    pub table_bg: &'static str,
    pub table_alt_bg: &'static str,
    pub header_bg: &'static str,
    pub popover_bg: &'static str,
    pub popover_border: &'static str,
    pub zone_border: &'static str,
    pub header_divider: &'static str,
    pub selected_bg: &'static str,
    pub selected_bar: &'static str,
    pub primary_btn_bg: &'static str,
    pub accent: &'static str,
    pub text_primary: &'static str,
    pub text_secondary: &'static str,
    pub text_muted: &'static str,
    pub status_ok: &'static str,
    pub status_running: &'static str,
    pub status_warn: &'static str,
    pub status_skip: &'static str,
    pub status_error: &'static str,
    pub heat_seeds: &'static str,
    pub heat_size: &'static str,
    pub heat_audio_lossless: &'static str,
    pub heat_audio_low: &'static str,
    pub heat_latency_warn: &'static str,
    pub heat_latency_err: &'static str,
}

pub const ARGUS_ACCENT_PRESETS: &[(&str, &str)] = &[
    ("Cyan", "#22d3ee"),
    ("Sky", "#38bdf8"),
    ("Emerald", "#34d399"),
    ("Amber", "#f59e0b"),
    ("Violet", "#8b5cf6"),
    ("Rose", "#fb7185"),
];

pub fn is_valid_hex_color(raw: &str) -> bool {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_six_themes_have_valid_hex_tokens() {
        assert_eq!(ArgusThemeId::ALL.len(), 6);
        assert_eq!(ArgusThemeId::default(), ArgusThemeId::ArgusGraphite);
        for theme in ArgusThemeId::ALL {
            let p = theme.palette();
            for tok in [
                p.window_bg,
                p.table_bg,
                p.table_alt_bg,
                p.header_bg,
                p.popover_bg,
                p.popover_border,
                p.zone_border,
                p.header_divider,
                p.selected_bg,
                p.selected_bar,
                p.primary_btn_bg,
                p.accent,
                p.text_primary,
                p.text_secondary,
                p.text_muted,
                p.status_ok,
                p.status_running,
                p.status_warn,
                p.status_skip,
                p.status_error,
                p.heat_seeds,
                p.heat_size,
            ] {
                assert!(
                    is_valid_hex_color(tok),
                    "Invalid hex {tok} in theme {:?}",
                    theme
                );
            }
            assert_eq!(ArgusThemeId::from_index(theme.as_index()), theme);
        }
        assert!(ArgusThemeId::ArgusGraphite.is_dark());
        assert!(!ArgusThemeId::LightMica.is_dark());
    }

    #[test]
    fn argus_graphite_exact_tokens_match_standard() {
        let p = ArgusThemeId::ArgusGraphite.palette();
        assert_eq!(p.window_bg, "#111317");
        assert_eq!(p.table_bg, "#1c1c1e");
        assert_eq!(p.table_alt_bg, "#16181d");
        assert_eq!(p.header_bg, "#17171a");
        assert_eq!(p.popover_bg, "#232327");
        assert_eq!(p.popover_border, "#38383d");
        assert_eq!(p.zone_border, "#2a2f38");
        assert_eq!(p.header_divider, "#2c2c30");
        assert_eq!(p.selected_bg, "#1e2f3d");
        assert_eq!(p.selected_bar, "#38bdf8");
        assert_eq!(p.primary_btn_bg, "#17272e");
    }
}
