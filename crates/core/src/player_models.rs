//! Domain models and pure helpers for the embedded `libmpv` video player.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerRenderMode {
    /// Hardware GPU (`vo=gpu` + `hwdec`) on desktop, adaptive software RGBA on Android.
    Auto,
    /// Force native hardware GPU output (`vo=gpu`).
    HardwareGpu,
    /// Force adaptive software RGBA rendering inside Slint window.
    Software,
}

impl Default for PlayerRenderMode {
    fn default() -> Self {
        Self::Auto
    }
}

impl PlayerRenderMode {
    pub fn from_setting(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "gpu" | "hardware" | "hardware_gpu" => Self::HardwareGpu,
            "sw" | "software" => Self::Software,
            _ => Self::Auto,
        }
    }

    pub fn as_setting(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::HardwareGpu => "gpu",
            Self::Software => "sw",
        }
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::Auto => 0,
            Self::HardwareGpu => 1,
            Self::Software => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::HardwareGpu,
            2 => Self::Software,
            _ => Self::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerTrackKind {
    Video,
    Audio,
    Sub,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerTrackInfo {
    pub id: i64,
    pub kind: PlayerTrackKind,
    pub title: String,
    pub lang: String,
    pub codec: String,
    pub channels: String,
    pub selected: bool,
    pub external: bool,
}

impl PlayerTrackInfo {
    pub fn display_label(&self) -> String {
        let mut parts = Vec::new();
        if !self.title.trim().is_empty() {
            parts.push(self.title.trim().to_string());
        }
        if !self.lang.trim().is_empty() {
            parts.push(format!("[{}]", self.lang.trim().to_uppercase()));
        }
        if !self.codec.trim().is_empty() {
            parts.push(self.codec.trim().to_uppercase());
        }
        if !self.channels.trim().is_empty() {
            parts.push(self.channels.trim().to_string());
        }
        if self.external {
            parts.push("(внешн.)".to_string());
        }
        if parts.is_empty() {
            format!("Дорожка #{}", self.id)
        } else {
            parts.join(" • ")
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerChapterInfo {
    pub index: i32,
    pub title: String,
    pub time_secs: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerAudioDevice {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerBookmark {
    pub id: i64,
    pub hash: String,
    pub file_id: i32,
    pub position_secs: u64,
    pub label: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerPlaylistEntry {
    pub file_id: i32,
    pub title: String,
    pub target: String,
    pub watched: bool,
    pub ready_hint: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlayerCacheRange {
    pub start_secs: f64,
    pub end_secs: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerStatsSnapshot {
    pub video_codec: String,
    pub audio_codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub video_bitrate_bps: u64,
    pub audio_bitrate_bps: u64,
    pub audio_channels: String,
    pub audio_sample_rate: u32,
    pub hwdec_current: String,
    pub dropped_vo_frames: u64,
    pub dropped_decoder_frames: u64,
    pub cache_buffering_pct: u32,
    pub cache_used_bytes: u64,
    pub cache_forward_secs: f64,
    pub raw_input_rate_bps: u64,
    pub paused_for_cache: bool,
    pub seekable_ranges: Vec<PlayerCacheRange>,
}

/// 10-band equalizer frequencies in Hz (`31..16000`).
pub const EQ_BAND_FREQS: [u32; 10] = [31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

pub fn eq_preset_gains(preset_idx: i32) -> [f32; 10] {
    match preset_idx {
        1 => [6.0, 5.0, 3.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], // Bass Boost
        2 => [-2.0, -1.0, 1.0, 4.0, 5.0, 4.0, 2.0, 0.0, -1.0, -2.0], // Voice / Dialogue
        3 => [4.0, 3.0, 1.0, 0.0, -1.0, 0.0, 2.0, 3.0, 3.0, 2.0], // Movie
        4 => [4.0, 3.0, 1.0, -1.0, -1.0, 1.0, 3.0, 4.0, 4.0, 3.0], // Rock
        5 => [-3.0, -2.0, 0.0, 2.0, 3.0, 2.0, 0.0, -2.0, -3.0, -4.0], // Night
        _ => [0.0; 10], // Flat
    }
}

/// Formats seconds as `HH:MM:SS` if >= 1 hour, otherwise `MM:SS`.
pub fn format_player_time(total_secs: u64) -> String {
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours:02}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

/// Parses `SS`, `MM:SS`, or `HH:MM:SS` into total seconds.
pub fn parse_timecode_to_secs(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    match parts.as_slice() {
        [s] => s.trim().parse::<f64>().ok().filter(|v| *v >= 0.0),
        [m, s] => {
            let mv = m.trim().parse::<u64>().ok()?;
            let sv = s.trim().parse::<f64>().ok()?;
            (sv >= 0.0).then_some((mv as f64) * 60.0 + sv)
        }
        [h, m, s] => {
            let hv = h.trim().parse::<u64>().ok()?;
            let mv = m.trim().parse::<u64>().ok()?;
            let sv = s.trim().parse::<f64>().ok()?;
            (sv >= 0.0).then_some((hv as f64) * 3600.0 + (mv as f64) * 60.0 + sv)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_timecodes() {
        assert_eq!(parse_timecode_to_secs("45"), Some(45.0));
        assert_eq!(parse_timecode_to_secs("12:34"), Some(754.0));
        assert_eq!(parse_timecode_to_secs("1:02:03"), Some(3723.0));
        assert_eq!(parse_timecode_to_secs("bad"), None);
        assert_eq!(format_player_time(65), "01:05");
        assert_eq!(format_player_time(3723), "01:02:03");
    }
}
