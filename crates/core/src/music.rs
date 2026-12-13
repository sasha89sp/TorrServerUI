use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicQualityPref {
    AutoMp3First,
    Mp3Only,
    FlacPreferred,
}

impl Default for MusicQualityPref {
    fn default() -> Self {
        Self::AutoMp3First
    }
}

impl MusicQualityPref {
    pub fn as_index(self) -> i32 {
        match self {
            Self::AutoMp3First => 0,
            Self::Mp3Only => 1,
            Self::FlacPreferred => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Mp3Only,
            2 => Self::FlacPreferred,
            _ => Self::AutoMp3First,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicDiscoveryLevel {
    Familiar85,
    Balanced75,
    Explore50,
}

impl Default for MusicDiscoveryLevel {
    fn default() -> Self {
        Self::Balanced75
    }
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
            Self::Explore50 => 50,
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
}

impl Default for MusicSettings {
    fn default() -> Self {
        Self {
            auto_download_liked: false,
            music_dir: String::new(),
            quality_pref: MusicQualityPref::AutoMp3First,
            discovery_level: MusicDiscoveryLevel::Balanced75,
            auto_pause_on_video: true,
            volume: 0.85,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicMood {
    All,
    Rock,
    Pop,
    Electronic,
    Russian,
    Retro8090,
    Chill,
    Soundtracks,
}

impl MusicMood {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Rock,
            2 => Self::Pop,
            3 => Self::Electronic,
            4 => Self::Russian,
            5 => Self::Retro8090,
            6 => Self::Chill,
            7 => Self::Soundtracks,
            _ => Self::All,
        }
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::All => 0,
            Self::Rock => 1,
            Self::Pop => 2,
            Self::Electronic => 3,
            Self::Russian => 4,
            Self::Retro8090 => 5,
            Self::Chill => 6,
            Self::Soundtracks => 7,
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::All => "Все",
            Self::Rock => "Рок",
            Self::Pop => "Поп",
            Self::Electronic => "Электроника",
            Self::Russian => "Русская",
            Self::Retro8090 => "80–90-е",
            Self::Chill => "Chill",
            Self::Soundtracks => "Саундтреки",
        }
    }

    pub fn seed_queries(self) -> &'static [&'static str] {
        match self {
            Self::All => &[
                "сборник mp3",
                "top hits mp3",
                "хиты mp3",
                "лучшие песни mp3",
                "rock hits mp3",
                "electronic chill mp3",
                "дискотека 80 90 mp3",
                "soundtrack ost mp3",
            ],
            Self::Rock => &[
                "rock hits mp3",
                "русский рок сборник mp3",
                "classic rock mp3",
                "alternative rock mp3",
                "hard rock hits mp3",
            ],
            Self::Pop => &[
                "pop hits mp3",
                "поп хиты сборник mp3",
                "европа плюс сборник mp3",
                "dance pop hits mp3",
                "новинки музыки mp3",
            ],
            Self::Electronic => &[
                "electronic music mp3",
                "deep house сборник mp3",
                "synthwave mp3",
                "trance hits mp3",
                "drum and bass mp3",
            ],
            Self::Russian => &[
                "русские хиты mp3",
                "русский рок mp3",
                "русская музыка сборник mp3",
                "лучшие русские песни mp3",
                "авторадио сборник mp3",
            ],
            Self::Retro8090 => &[
                "дискотека 80 90 mp3",
                "retro hits 80s 90s mp3",
                "хиты 80-х mp3",
                "хиты 90-х mp3",
                "eurodance 90s mp3",
            ],
            Self::Chill => &[
                "chillout lounge mp3",
                "lofi chill mp3",
                "ambient relax mp3",
                "cafe del mar mp3",
                "acoustic chill mp3",
            ],
            Self::Soundtracks => &[
                "soundtrack ost mp3",
                "музыка из фильмов mp3",
                "game soundtrack ost mp3",
                "hans zimmer mp3",
                "киномузыка сборник mp3",
            ],
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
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
}

#[derive(Debug, Clone, PartialEq)]
pub struct MusicTasteEntry {
    pub tag: String,
    pub weight: f32,
}

pub use crate::music_filter::{
    audio_extension, audio_mime_for_filename, infer_genre_tags, is_acceptable_audio_file,
    is_audio_filename, is_lossless_audio_filename, is_rejected_music_torrent, parse_track_metadata,
    track_dedup_key,
};

pub fn pick_next_wave_query(
    mood: MusicMood,
    tastes: &[MusicTasteEntry],
    discovery: MusicDiscoveryLevel,
    seed: u64,
) -> (String, String) {
    if mood != MusicMood::All {
        let queries = mood.seed_queries();
        let q = queries[(seed as usize) % queries.len()];
        return (q.to_string(), format!("Волна: {}", mood.label_ru()));
    }

    let positive: Vec<&MusicTasteEntry> = tastes.iter().filter(|t| t.weight > 0.4).collect();
    let roll = seed.wrapping_mul(6364136223846793005).wrapping_add(1) % 100;

    if !positive.is_empty() && roll < discovery.familiar_percent() {
        let top_n = positive.len().min(6);
        let picked = positive[(seed as usize) % top_n];
        if let Some(artist) = picked.tag.strip_prefix("artist:") {
            let query = format!("{artist} mp3");
            return (query, format!("По вашему вкусу: {artist}"));
        }
        let query = match picked.tag.as_str() {
            "Рок" => MusicMood::Rock.seed_queries()[(seed as usize) % MusicMood::Rock.seed_queries().len()],
            "Поп" => MusicMood::Pop.seed_queries()[(seed as usize) % MusicMood::Pop.seed_queries().len()],
            "Электроника" => MusicMood::Electronic.seed_queries()[(seed as usize) % MusicMood::Electronic.seed_queries().len()],
            "Русская" => MusicMood::Russian.seed_queries()[(seed as usize) % MusicMood::Russian.seed_queries().len()],
            "80–90-е" => MusicMood::Retro8090.seed_queries()[(seed as usize) % MusicMood::Retro8090.seed_queries().len()],
            "Chill" => MusicMood::Chill.seed_queries()[(seed as usize) % MusicMood::Chill.seed_queries().len()],
            "Саундтреки" => MusicMood::Soundtracks.seed_queries()[(seed as usize) % MusicMood::Soundtracks.seed_queries().len()],
            other => {
                return (
                    format!("{other} mp3"),
                    format!("По вашему вкусу: {other}"),
                );
            }
        };
        return (query.to_string(), format!("По вашему вкусу: {}", picked.tag));
    }

    let queries = MusicMood::All.seed_queries();
    let q = queries[(seed as usize) % queries.len()];
    let reason = if positive.is_empty() {
        "Случайный микс".to_string()
    } else {
        "Новое открытие волны".to_string()
    };
    (q.to_string(), reason)
}

pub fn format_music_duration(ms: u64) -> String {
    let secs = ms / 1000;
    let m = secs / 60;
    let s = secs % 60;
    format!("{m}:{s:02}")
}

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
        return "Вкусы пока не сформированы — ставьте ♥ понравившимся трекам".to_string();
    }
    top.dedup();
    format!("Ваши вкусы: {}", top.join(" · "))
}
