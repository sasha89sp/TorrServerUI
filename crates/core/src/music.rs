use serde::{Deserialize, Serialize};

pub use crate::music_filter::{
    audio_extension, audio_mime_for_filename, estimate_duration_ms, infer_genre_tags,
    is_acceptable_audio_file, is_acceptable_wave_audio_file, is_audio_filename,
    is_lossless_audio_filename, is_rejected_music_torrent, is_rejected_music_torrent_with_genre,
    parse_track_metadata, rutor_music_category_id, rutracker_forum_ids_for_genre,
    sanitize_windows_filename, torrent_has_cue_album_image, track_dedup_key,
};
pub use crate::music_ext::{
    format_music_duration, format_taste_summary_ru, MusicRepeatMode, PinnedMusicPlaylist,
    SleepTimerPreset,
};
pub use crate::music_query::{pick_next_wave_query, pick_smart_wave_query};
use crate::music_providers::MusicProviderSettings;
fn default_true() -> bool { true }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicQualityPref {
    #[serde(alias = "auto_mp3_first")]
    Any,
    #[default]
    #[serde(alias = "mp3_only")]
    PreferMp3,
    #[serde(alias = "flac_preferred")]
    PreferFlac,
}

impl MusicQualityPref {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Any => 0,
            Self::PreferMp3 => 1,
            Self::PreferFlac => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            0 => Self::Any,
            2 => Self::PreferFlac,
            _ => Self::PreferMp3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicDiscoveryLevel {
    Familiar85,
    #[default]
    Balanced75,
    Explore50,
}

impl MusicDiscoveryLevel {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Familiar85 => 0,
            Self::Balanced75 => 1,
            Self::Explore50 => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            0 => Self::Familiar85,
            2 => Self::Explore50,
            _ => Self::Balanced75,
        }
    }

    pub fn familiar_percent(self) -> u64 {
        match self {
            Self::Familiar85 => 85,
            Self::Balanced75 => 75,
            Self::Explore50 => 45,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MusicSettings {
    pub auto_download_liked: bool,
    pub music_dir: String,
    pub quality_pref: MusicQualityPref,
    pub discovery_level: MusicDiscoveryLevel,
    pub auto_pause_on_video: bool,
    pub volume: f32,
    #[serde(default = "default_true")]
    pub show_bottom_player: bool,
    #[serde(default = "default_true")]
    pub show_sidebar_player: bool,
    #[serde(default = "default_true")]
    pub pause_on_headphone_unplug: bool,
    #[serde(default = "default_true")]
    pub replay_gain_enabled: bool,
    #[serde(default)]
    pub auto_seed_saved_tracks: bool,
    #[serde(default)]
    pub crossfade_enabled: bool,
    #[serde(default)]
    pub shuffle_enabled: bool,
    #[serde(default)]
    pub repeat_mode: MusicRepeatMode,
    #[serde(default = "default_true")]
    pub ytdlp_enabled: bool,
    #[serde(default)]
    pub providers: MusicProviderSettings,
}
impl Default for MusicSettings {
    fn default() -> Self {
        Self {
            auto_download_liked: false, music_dir: String::new(),
            quality_pref: MusicQualityPref::PreferMp3, discovery_level: MusicDiscoveryLevel::Balanced75,
            auto_pause_on_video: true, volume: 0.85, show_bottom_player: true, show_sidebar_player: true,
            pause_on_headphone_unplug: true, replay_gain_enabled: true, auto_seed_saved_tracks: false,
            crossfade_enabled: false, shuffle_enabled: false, repeat_mode: MusicRepeatMode::Off,
            ytdlp_enabled: true, providers: MusicProviderSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MusicGenre {
    #[default]
    All,
    Rock,
    Pop,
    Electronic,
    RapHipHop,
    JazzSoul,
    Indie,
    Soundtracks,
}

pub type MusicMood = MusicGenre;

impl MusicGenre {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Rock,
            2 => Self::Pop,
            3 => Self::Electronic,
            4 => Self::RapHipHop,
            5 => Self::JazzSoul,
            6 => Self::Indie,
            7 => Self::Soundtracks,
            _ => Self::All,
        }
    }

    pub fn as_index(self) -> i32 {
        self as i32
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::All => "Все",
            Self::Rock => "Рок",
            Self::Pop => "Поп",
            Self::Electronic => "Электроника",
            Self::RapHipHop => "Рэп/Хип-хоп",
            Self::JazzSoul => "Джаз/Соул",
            Self::Indie => "Инди",
            Self::Soundtracks => "Саундтреки",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MusicSubgenre {
    #[default]
    None,
    Synthwave,
    LoFi,
    Alternative,
    ClassicRock,
    DeepHouse,
    RussianRock,
    Retro8090,
    Acoustic,
}

impl MusicSubgenre {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Synthwave,
            2 => Self::LoFi,
            3 => Self::Alternative,
            4 => Self::ClassicRock,
            5 => Self::DeepHouse,
            6 => Self::RussianRock,
            7 => Self::Retro8090,
            8 => Self::Acoustic,
            _ => Self::None,
        }
    }

    pub fn as_index(self) -> i32 {
        self as i32
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::None => "Все поджанры",
            Self::Synthwave => "Синтвейв",
            Self::LoFi => "Lo-Fi",
            Self::Alternative => "Альтернатива",
            Self::ClassicRock => "Классический рок",
            Self::DeepHouse => "Deep House",
            Self::RussianRock => "Русский рок",
            Self::Retro8090 => "80–90-е",
            Self::Acoustic => "Акустика / Chill",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MusicLanguageFilter {
    #[default]
    Any,
    Russian,
    Foreign,
}

impl MusicLanguageFilter {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Russian,
            2 => Self::Foreign,
            _ => Self::Any,
        }
    }

    pub fn as_index(self) -> i32 {
        self as i32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MusicVibeFilter {
    #[default]
    Any,
    Energetic,
    Calm,
    Road,
}

impl MusicVibeFilter {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Energetic,
            2 => Self::Calm,
            3 => Self::Road,
            _ => Self::Any,
        }
    }

    pub fn as_index(self) -> i32 {
        self as i32
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Any => "Любое",
            Self::Energetic => "Бодрое",
            Self::Calm => "Спокойное",
            Self::Road => "В дорогу",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MusicWaveFilter {
    pub genre: MusicGenre,
    pub subgenre: MusicSubgenre,
    pub language: MusicLanguageFilter,
    pub vibe: MusicVibeFilter,
    pub familiarity: MusicDiscoveryLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MusicTopMode {
    #[default]
    Chart,
    TrackerReleases,
}

impl MusicTopMode {
    pub fn from_index(idx: i32) -> Self {
        if idx == 1 { Self::TrackerReleases } else { Self::Chart }
    }
    pub fn as_index(self) -> i32 {
        self as i32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MusicTopPeriod {
    #[default]
    Day,
    Week,
    Month,
}

impl MusicTopPeriod {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Week,
            2 => Self::Month,
            _ => Self::Day,
        }
    }
    pub fn as_index(self) -> i32 {
        self as i32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MusicSearchFormat {
    #[default]
    Any,
    Mp3,
    Flac,
}

impl MusicSearchFormat {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Mp3,
            2 => Self::Flac,
            _ => Self::Any,
        }
    }
    pub fn as_index(self) -> i32 {
        self as i32
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Любой",
            Self::Mp3 => "MP3",
            Self::Flac => "FLAC",
        }
    }
    pub fn query_suffix(self) -> &'static str {
        match self {
            Self::Any => "",
            Self::Mp3 => "mp3",
            Self::Flac => "flac",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MusicTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub genre: String,
    pub torrent_hash: String,
    pub torrent_title: String,
    pub file_id: i32,
    pub file_name: String,
    pub file_size: u64,
    pub magnet: String,
    pub cover_url: String,
    pub liked: bool,
    pub disliked: bool,
    pub saved_path: String,
    pub played_at: i64,
    pub reason_label: String,
    pub duration_ms: u64,
    pub audio_format: String,
    pub bitrate_kbps: u32,
    pub sample_rate_hz: u32,
    pub bit_depth: u8,
    pub replay_gain_db: Option<f32>,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub stream_url: String,
    #[serde(default)]
    pub source_provider: String,
}

impl MusicTrack {
    pub fn has_direct_url(&self) -> bool {
        let u = self.stream_url.trim();
        u.starts_with("http://") || u.starts_with("https://")
    }

    pub fn is_direct_provider(&self) -> bool {
        self.has_direct_url()
            || !self.source_provider.trim().is_empty()
                && self.torrent_hash.trim().is_empty()
                && self.magnet.trim().is_empty()
    }
    pub fn effective_format(&self) -> String {
        if !self.audio_format.trim().is_empty() {
            return self.audio_format.trim().to_ascii_uppercase();
        }
        let ext = audio_extension(&self.file_name);
        if ext.is_empty() { "MP3".to_string() } else { ext.to_ascii_uppercase() }
    }

    pub fn is_hires_or_flac(&self) -> bool {
        let fmt = self.effective_format();
        fmt == "FLAC" || fmt == "WAV" || fmt == "ALAC" || self.bit_depth >= 24 || self.sample_rate_hz >= 88_200
    }

    pub fn format_quality_badge(&self) -> String {
        let fmt = self.effective_format();
        let khz = if self.sample_rate_hz > 0 {
            let val = self.sample_rate_hz as f32 / 1000.0;
            if (val.fract()).abs() < 0.05 {
                format!("{:.0} kHz", val)
            } else {
                format!("{:.1} kHz", val)
            }
        } else {
            String::new()
        };
        if fmt == "FLAC" || fmt == "WAV" || self.bit_depth >= 16 {
            let bits = if self.bit_depth > 0 { format!("{}-bit", self.bit_depth) } else { "Lossless".to_string() };
            if !khz.is_empty() {
                return format!("{fmt} • {bits} / {khz}");
            }
            return format!("{fmt} • {bits}");
        }
        if self.bitrate_kbps > 0 && !khz.is_empty() {
            format!("{fmt} • {} kbps • {khz}", self.bitrate_kbps)
        } else if self.bitrate_kbps > 0 {
            format!("{fmt} • {} kbps", self.bitrate_kbps)
        } else if !khz.is_empty() {
            format!("{fmt} • {khz}")
        } else {
            fmt
        }
    }

    pub fn format_short_badge(&self) -> String {
        let fmt = self.effective_format();
        if fmt == "FLAC" && self.bit_depth >= 24 {
            format!("FLAC {}-bit", self.bit_depth)
        } else if self.bitrate_kbps > 0 && fmt != "FLAC" {
            format!("{fmt} {}", self.bitrate_kbps)
        } else {
            fmt
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MusicTasteEntry {
    pub tag: String,
    pub weight: f32,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MusicChartItem {
    pub rank: u32,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    pub cover_url: String,
    pub source: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MusicReleaseItem {
    pub id: String,
    pub title: String,
    pub magnet: String,
    pub hash: String,
    pub provider: String,
    pub size_bytes: u64,
    pub seeds: u32,
    pub peers: u32,
    pub format_tag: String,
    pub expanded: bool,
    pub loading_files: bool,
    pub tracks: Vec<MusicTrack>,
}
