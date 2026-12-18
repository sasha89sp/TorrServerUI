use serde::{Deserialize, Serialize};

use crate::music::MusicTasteEntry;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicRepeatMode {
    #[default]
    Off = 0,
    Queue = 1,
    One = 2,
}

impl MusicRepeatMode {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Queue,
            2 => Self::One,
            _ => Self::Off,
        }
    }

    pub fn as_index(self) -> i32 {
        self as i32
    }

    pub fn next_mode(self) -> Self {
        match self {
            Self::Off => Self::Queue,
            Self::Queue => Self::One,
            Self::One => Self::Off,
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Off => "Повтор выкл.",
            Self::Queue => "Повтор очереди",
            Self::One => "Повтор трека",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SleepTimerPreset {
    #[default]
    Off = 0,
    Min15 = 15,
    Min30 = 30,
    Min60 = 60,
}

impl SleepTimerPreset {
    pub fn from_minutes(mins: i32) -> Self {
        match mins {
            15 => Self::Min15,
            30 => Self::Min30,
            60 => Self::Min60,
            _ => Self::Off,
        }
    }

    pub fn minutes(self) -> i32 {
        self as i32
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Off => "Выкл",
            Self::Min15 => "15 мин",
            Self::Min30 => "30 мин",
            Self::Min60 => "60 мин",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PinnedMusicPlaylist {
    pub id: String,
    pub query: String,
    pub format_index: i32,
    pub created_at: i64,
}

impl PinnedMusicPlaylist {
    pub fn make_id(query: &str, format_index: i32) -> String {
        let norm: String = query
            .trim()
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect();
        let trimmed = norm.trim_matches('_');
        let slug = if trimmed.is_empty() { "playlist" } else { trimmed };
        format!("pin:{slug}:{format_index}")
    }
}

/// Formats `[m:ss]` playback timestamps cleanly.
pub fn format_music_duration(ms: u64) -> String {
    let secs = ms / 1000;
    let m = secs / 60;
    let s = secs % 60;
    format!("{m}:{s:02}")
}

/// Builds a concise Russian summary of the user's top musical tastes.
pub fn format_taste_summary_ru(tastes: &[MusicTasteEntry]) -> String {
    let mut top: Vec<String> = tastes
        .iter()
        .filter(|t| t.weight > 0.5)
        .take(5)
        .map(|t| {
            t.tag
                .strip_prefix("artist:")
                .map(|a| a.to_string())
                .unwrap_or_else(|| t.tag.clone())
        })
        .collect();
    if top.is_empty() {
        return "Вкусы пока не сформированы — ставьте «Нравится» понравившимся трекам".to_string();
    }
    top.dedup();
    format!("Ваши вкусы: {}", top.join(" · "))
}

/// Formats an `(r, g, b)` cover accent into `#RRGGBB` string.
pub fn rgb_to_hex(rgb: (u8, u8, u8)) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2)
}
