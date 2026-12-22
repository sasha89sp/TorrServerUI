//! Cross-platform AsrX icon & micro-cube animation configuration (`design.json -> icon_system`).
//! Matches `asrx_icon_studio.html` v2.0 styles, density presets, and animation modes.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconStyle {
    ClassicBlue,
    ArgusDark,
    #[serde(alias = "nobg_white_blue")]
    NoBgWhiteX,
    #[serde(alias = "nobg_blue_white")]
    NoBgBlueX,
}

impl Default for IconStyle {
    fn default() -> Self {
        Self::ClassicBlue
    }
}

impl IconStyle {
    pub const ALL: [Self; 4] = [
        Self::ClassicBlue,
        Self::ArgusDark,
        Self::NoBgWhiteX,
        Self::NoBgBlueX,
    ];

    pub fn as_index(self) -> i32 {
        match self {
            Self::ClassicBlue => 0,
            Self::ArgusDark => 1,
            Self::NoBgWhiteX => 2,
            Self::NoBgBlueX => 3,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::ArgusDark,
            2 => Self::NoBgWhiteX,
            3 => Self::NoBgBlueX,
            _ => Self::ClassicBlue,
        }
    }

    pub fn has_bg(self) -> bool {
        matches!(self, Self::ClassicBlue | Self::ArgusDark)
    }

    pub fn short_label_ru(self) -> &'static str {
        match self {
            Self::ClassicBlue => "Классика",
            Self::ArgusDark => "Argus Dark",
            Self::NoBgWhiteX => "Белый X",
            Self::NoBgBlueX => "Синий X",
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::ClassicBlue => "Классика с подложкой",
            Self::ArgusDark => "Argus Dark с подложкой",
            Self::NoBgWhiteX => "Без подложки (Белый X)",
            Self::NoBgBlueX => "Без подложки (Синий X)",
        }
    }

    pub fn android_alias_name(self) -> &'static str {
        match self {
            Self::ClassicBlue => "ClassicBlue",
            Self::ArgusDark => "ArgusDark",
            Self::NoBgWhiteX => "NoBgWhite",
            Self::NoBgBlueX => "NoBgBlue",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconAnimMode {
    Swarm,
    Tetris,
    Vortex,
    Live,
    ScatterHover,
    Random,
    Off,
}

impl Default for IconAnimMode {
    fn default() -> Self {
        Self::Swarm
    }
}

impl IconAnimMode {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Swarm => 0,
            Self::Tetris => 1,
            Self::Vortex => 2,
            Self::Live => 3,
            Self::ScatterHover => 4,
            Self::Random => 5,
            Self::Off => 6,
        }
    }

    pub fn from_splash_index(idx: i32) -> Self {
        match idx {
            1 => Self::Tetris,
            2 => Self::Vortex,
            3 => Self::Random,
            4 => Self::Off,
            _ => Self::Swarm,
        }
    }

    pub fn to_splash_index(self) -> i32 {
        match self {
            Self::Tetris => 1,
            Self::Vortex => 2,
            Self::Random => 3,
            Self::Off => 4,
            _ => 0,
        }
    }

    pub fn from_hover_click_index(idx: i32) -> Self {
        match idx {
            0 => Self::Live,
            1 => Self::Swarm,
            2 => Self::Tetris,
            3 => Self::Vortex,
            _ => Self::Off,
        }
    }

    pub fn to_hover_click_index(self) -> i32 {
        match self {
            Self::Live => 0,
            Self::Swarm => 1,
            Self::Tetris => 2,
            Self::Vortex => 3,
            _ => 4,
        }
    }

    pub fn is_assembly(self) -> bool {
        matches!(self, Self::Swarm | Self::Tetris | Self::Vortex)
    }

    pub fn resolve_random(self, seed: u64) -> Self {
        if self == Self::Random {
            match seed % 3 {
                0 => Self::Swarm,
                1 => Self::Tetris,
                _ => Self::Vortex,
            }
        } else {
            self
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Swarm => "Слёт (Рой)",
            Self::Tetris => "Тетрис",
            Self::Vortex => "Вихрь",
            Self::Live => "Живой",
            Self::ScatterHover => "Россыпь",
            Self::Random => "Случайный",
            Self::Off => "Статика",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconHeaderIdleMode {
    Static,
    ScatterHover,
}

impl Default for IconHeaderIdleMode {
    fn default() -> Self {
        Self::Static
    }
}

impl IconHeaderIdleMode {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Static => 0,
            Self::ScatterHover => 1,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::ScatterHover,
            _ => Self::Static,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconMoodPreset {
    ArgusClassic,
    AiryNoBg,
    InteractiveScatter,
    TetrisStart,
    StrictStatic,
}

impl IconMoodPreset {
    pub fn from_index(idx: i32) -> Option<Self> {
        match idx {
            0 => Some(Self::ArgusClassic),
            1 => Some(Self::AiryNoBg),
            2 => Some(Self::InteractiveScatter),
            3 => Some(Self::TetrisStart),
            4 => Some(Self::StrictStatic),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IconSplashConfig {
    pub style: IconStyle,
    pub mode: IconAnimMode,
    pub glow_on_complete: bool,
}

impl Default for IconSplashConfig {
    fn default() -> Self {
        Self {
            style: IconStyle::NoBgWhiteX,
            mode: IconAnimMode::Swarm,
            glow_on_complete: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IconHeaderConfig {
    pub style: IconStyle,
    pub idle_mode: IconHeaderIdleMode,
    pub hover_click_mode: IconAnimMode,
    pub active_task_live: bool,
}

impl Default for IconHeaderConfig {
    fn default() -> Self {
        Self {
            style: IconStyle::ClassicBlue,
            idle_mode: IconHeaderIdleMode::Static,
            hover_click_mode: IconAnimMode::Live,
            active_task_live: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IconOsConfig {
    pub taskbar_style: IconStyle,
    pub tray_style: IconStyle,
    pub sync_with_header: bool,
}

impl Default for IconOsConfig {
    fn default() -> Self {
        Self {
            taskbar_style: IconStyle::ClassicBlue,
            tray_style: IconStyle::ClassicBlue,
            sync_with_header: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IconSystemConfig {
    pub enabled: bool,
    pub grid_size: u16,
    pub seam_opacity_pct: u8,
    pub splash: IconSplashConfig,
    pub header: IconHeaderConfig,
    pub os_icon: IconOsConfig,
}

impl Default for IconSystemConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            grid_size: 18,
            seam_opacity_pct: 35,
            splash: IconSplashConfig::default(),
            header: IconHeaderConfig::default(),
            os_icon: IconOsConfig::default(),
        }
    }
}

impl IconSystemConfig {
    pub fn normalize_grid_size(val: u16) -> u16 {
        match val {
            0..=15 => 14,
            16..=20 => 18,
            _ => 24,
        }
    }

    pub fn grid_size_index(self_grid: u16) -> i32 {
        match Self::normalize_grid_size(self_grid) {
            14 => 0,
            24 => 2,
            _ => 1,
        }
    }

    pub fn grid_size_from_index(idx: i32) -> u16 {
        match idx {
            0 => 14,
            2 => 24,
            _ => 18,
        }
    }

    pub fn normalized(mut self) -> Self {
        self.grid_size = Self::normalize_grid_size(self.grid_size);
        self.seam_opacity_pct = self.seam_opacity_pct.min(100);
        if !matches!(
            self.splash.mode,
            IconAnimMode::Swarm
                | IconAnimMode::Tetris
                | IconAnimMode::Vortex
                | IconAnimMode::Random
                | IconAnimMode::Off
        ) {
            self.splash.mode = IconAnimMode::Swarm;
        }
        if matches!(self.header.hover_click_mode, IconAnimMode::Random | IconAnimMode::ScatterHover) {
            self.header.hover_click_mode = IconAnimMode::Live;
        }
        if self.os_icon.sync_with_header {
            self.os_icon.taskbar_style = self.header.style;
            self.os_icon.tray_style = self.header.style;
        }
        self
    }

    pub fn effective_taskbar_style(&self) -> IconStyle {
        if self.os_icon.sync_with_header {
            self.header.style
        } else {
            self.os_icon.taskbar_style
        }
    }

    pub fn effective_tray_style(&self) -> IconStyle {
        if self.os_icon.sync_with_header {
            self.header.style
        } else {
            self.os_icon.tray_style
        }
    }

    pub fn apply_preset(&mut self, preset: IconMoodPreset) {
        match preset {
            IconMoodPreset::ArgusClassic => {
                self.enabled = true;
                self.grid_size = 18;
                self.seam_opacity_pct = 35;
                self.splash = IconSplashConfig {
                    style: IconStyle::ArgusDark,
                    mode: IconAnimMode::Swarm,
                    glow_on_complete: true,
                };
                self.header = IconHeaderConfig {
                    style: IconStyle::ArgusDark,
                    idle_mode: IconHeaderIdleMode::Static,
                    hover_click_mode: IconAnimMode::Live,
                    active_task_live: true,
                };
                self.os_icon.taskbar_style = IconStyle::ArgusDark;
                self.os_icon.tray_style = IconStyle::ArgusDark;
            }
            IconMoodPreset::AiryNoBg => {
                self.enabled = true;
                self.grid_size = 18;
                self.seam_opacity_pct = 35;
                self.splash = IconSplashConfig {
                    style: IconStyle::NoBgWhiteX,
                    mode: IconAnimMode::Vortex,
                    glow_on_complete: true,
                };
                self.header = IconHeaderConfig {
                    style: IconStyle::NoBgWhiteX,
                    idle_mode: IconHeaderIdleMode::Static,
                    hover_click_mode: IconAnimMode::Live,
                    active_task_live: true,
                };
                self.os_icon.taskbar_style = IconStyle::NoBgWhiteX;
                self.os_icon.tray_style = IconStyle::NoBgWhiteX;
            }
            IconMoodPreset::InteractiveScatter => {
                self.enabled = true;
                self.grid_size = 18;
                self.seam_opacity_pct = 40;
                self.splash = IconSplashConfig {
                    style: IconStyle::NoBgBlueX,
                    mode: IconAnimMode::Swarm,
                    glow_on_complete: true,
                };
                self.header = IconHeaderConfig {
                    style: IconStyle::ClassicBlue,
                    idle_mode: IconHeaderIdleMode::ScatterHover,
                    hover_click_mode: IconAnimMode::Swarm,
                    active_task_live: true,
                };
            }
            IconMoodPreset::TetrisStart => {
                self.enabled = true;
                self.grid_size = 14;
                self.seam_opacity_pct = 45;
                self.splash = IconSplashConfig {
                    style: IconStyle::ClassicBlue,
                    mode: IconAnimMode::Tetris,
                    glow_on_complete: true,
                };
                self.header = IconHeaderConfig {
                    style: IconStyle::ClassicBlue,
                    idle_mode: IconHeaderIdleMode::Static,
                    hover_click_mode: IconAnimMode::Tetris,
                    active_task_live: true,
                };
                self.os_icon.taskbar_style = IconStyle::ClassicBlue;
                self.os_icon.tray_style = IconStyle::ClassicBlue;
            }
            IconMoodPreset::StrictStatic => {
                self.enabled = false;
                self.grid_size = 18;
                self.seam_opacity_pct = 25;
                self.splash.mode = IconAnimMode::Off;
                self.splash.glow_on_complete = false;
                self.header.idle_mode = IconHeaderIdleMode::Static;
                self.header.hover_click_mode = IconAnimMode::Off;
                self.header.active_task_live = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_spec() {
        let cfg = IconSystemConfig::default();
        assert!(cfg.enabled && cfg.grid_size == 18 && cfg.seam_opacity_pct == 35);
        assert_eq!((cfg.splash.style, cfg.splash.mode, cfg.splash.glow_on_complete), (IconStyle::NoBgWhiteX, IconAnimMode::Swarm, true));
        assert_eq!((cfg.header.style, cfg.header.idle_mode, cfg.header.hover_click_mode), (IconStyle::ClassicBlue, IconHeaderIdleMode::Static, IconAnimMode::Live));
        assert!(cfg.header.active_task_live && !cfg.os_icon.sync_with_header);
        assert_eq!((cfg.os_icon.taskbar_style, cfg.os_icon.tray_style), (IconStyle::ClassicBlue, IconStyle::ClassicBlue));
    }

    #[test]
    fn normalization_and_aliases_work() {
        let parsed: IconSystemConfig = serde_json::from_str(
            r#"{"grid_size":21,"seam_opacity_pct":150,"splash":{"style":"nobg_white_blue","mode":"random"}}"#,
        ).unwrap();
        let cfg = parsed.normalized();
        assert_eq!((cfg.grid_size, cfg.seam_opacity_pct), (24, 100));
        assert_eq!((cfg.splash.style, cfg.splash.mode), (IconStyle::NoBgWhiteX, IconAnimMode::Random));
    }

    #[test]
    fn sync_with_header_overrides_os_styles() {
        let mut cfg = IconSystemConfig::default();
        cfg.header.style = IconStyle::ArgusDark;
        cfg.os_icon.sync_with_header = true;
        assert_eq!(cfg.effective_taskbar_style(), IconStyle::ArgusDark);
        assert_eq!(cfg.effective_tray_style(), IconStyle::ArgusDark);
    }
}
