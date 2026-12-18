use serde::{Deserialize, Serialize};

/// Action executed when a sleep/auto-power timer finishes its 60-second countdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerAction {
    /// Stop playback/downloads safely without shutting down the OS (always available, incl. Android).
    #[default]
    StopAndPause = 0,
    /// Put desktop PC to sleep / suspend.
    Sleep = 1,
    /// Shut down desktop PC.
    Shutdown = 2,
}

impl PowerAction {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Sleep,
            2 => Self::Shutdown,
            _ => Self::StopAndPause,
        }
    }

    pub fn as_index(self) -> i32 {
        self as i32
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::StopAndPause => "Пауза и стоп",
            Self::Sleep => "Спящий режим",
            Self::Shutdown => "Выключить ПК",
        }
    }

    pub fn short_icon_label(self) -> &'static str {
        match self {
            Self::StopAndPause => "Стоп",
            Self::Sleep => "Сон",
            Self::Shutdown => "Выкл",
        }
    }
}

/// Condition that initiates the 60-second power warning countdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerTrigger {
    #[default]
    Off = 0,
    Countdown = 1,
    AfterDownloads = 2,
    AfterMedia = 3,
}

impl PowerTrigger {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Countdown,
            2 => Self::AfterDownloads,
            3 => Self::AfterMedia,
            _ => Self::Off,
        }
    }

    pub fn as_index(self) -> i32 {
        self as i32
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Off => "Выкл",
            Self::Countdown => "Через N мин",
            Self::AfterDownloads => "После загрузок",
            Self::AfterMedia => "После медиа",
        }
    }
}

/// Safety warning window before executing sleep/shutdown/stop.
pub const POWER_COUNTDOWN_WARNING_SECS: u64 = 60;

/// Supported duration preset values in minutes.
pub const POWER_DURATION_PRESETS_MIN: [u64; 6] = [15, 30, 45, 60, 90, 120];

pub fn power_minutes_from_index(idx: i32) -> u64 {
    POWER_DURATION_PRESETS_MIN
        .get(idx.max(0) as usize)
        .copied()
        .unwrap_or(30)
}

/// Formats remaining seconds as `mm:ss` or `h:mm:ss`.
pub fn format_power_remaining(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_power_remaining_cleanly() {
        assert_eq!(format_power_remaining(0), "00:00");
        assert_eq!(format_power_remaining(65), "01:05");
        assert_eq!(format_power_remaining(3661), "1:01:01");
    }

    #[test]
    fn roundtrips_indices() {
        for i in 0..=2 {
            assert_eq!(PowerAction::from_index(i).as_index(), i);
        }
        for i in 0..=3 {
            assert_eq!(PowerTrigger::from_index(i).as_index(), i);
        }
        assert_eq!(power_minutes_from_index(0), 15);
        assert_eq!(power_minutes_from_index(5), 120);
        assert_eq!(power_minutes_from_index(99), 30);
    }
}
