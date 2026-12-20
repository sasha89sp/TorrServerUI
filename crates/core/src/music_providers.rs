use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MusicProviderId {
    Hitmotop,
    Sefon,
    SoundCloud,
    YouTubeMusic,
    Audius,
    Drivemusic,
    InternetArchive,
    Custom,
    YtDlp,
}

impl MusicProviderId {
    pub const ALL_DEFAULT: [Self; 9] = [
        Self::Hitmotop,
        Self::Sefon,
        Self::Audius,
        Self::SoundCloud,
        Self::YouTubeMusic,
        Self::Drivemusic,
        Self::InternetArchive,
        Self::Custom,
        Self::YtDlp,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Hitmotop => "hitmotop",
            Self::Sefon => "sefon",
            Self::SoundCloud => "soundcloud",
            Self::YouTubeMusic => "youtube_music",
            Self::Audius => "audius",
            Self::Drivemusic => "drivemusic",
            Self::InternetArchive => "archive",
            Self::Custom => "custom",
            Self::YtDlp => "ytdlp",
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Hitmotop => "Hitmotop",
            Self::Sefon => "Sefon",
            Self::SoundCloud => "SoundCloud",
            Self::YouTubeMusic => "YouTube Music",
            Self::Audius => "Audius",
            Self::Drivemusic => "Drivemusic",
            Self::InternetArchive => "Internet Archive",
            Self::Custom => "Свой источник",
            Self::YtDlp => "yt-dlp",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "hitmotop" => Some(Self::Hitmotop),
            "sefon" => Some(Self::Sefon),
            "soundcloud" => Some(Self::SoundCloud),
            "youtube_music" | "youtube" => Some(Self::YouTubeMusic),
            "audius" => Some(Self::Audius),
            "drivemusic" => Some(Self::Drivemusic),
            "archive" | "internet archive" | "internet_archive" => Some(Self::InternetArchive),
            "custom" | "свой источник" => Some(Self::Custom),
            "ytdlp" | "yt-dlp" => Some(Self::YtDlp),
            _ => None,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_priority_order() -> Vec<String> {
    MusicProviderId::ALL_DEFAULT
        .iter()
        .map(|p| p.key().to_string())
        .collect()
}

/// User-configurable toggles, fallback priority order, and custom URL template for direct music sources.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MusicProviderSettings {
    #[serde(default = "default_true")]
    pub enable_hitmotop: bool,
    #[serde(default = "default_true")]
    pub enable_sefon: bool,
    #[serde(default = "default_true")]
    pub enable_soundcloud: bool,
    #[serde(default = "default_true")]
    pub enable_youtube_music: bool,
    #[serde(default = "default_true")]
    pub enable_audius: bool,
    #[serde(default = "default_true")]
    pub enable_drivemusic: bool,
    #[serde(default = "default_true")]
    pub enable_archive: bool,
    #[serde(default = "default_true")]
    pub enable_ytdlp: bool,
    #[serde(default)]
    pub enable_custom: bool,
    #[serde(default = "default_priority_order")]
    pub priority_order: Vec<String>,
    #[serde(default)]
    pub custom_name: String,
    #[serde(default)]
    pub custom_url_template: String,
}

impl Default for MusicProviderSettings {
    fn default() -> Self {
        Self {
            enable_hitmotop: true,
            enable_sefon: true,
            enable_soundcloud: true,
            enable_youtube_music: true,
            enable_audius: true,
            enable_drivemusic: true,
            enable_archive: true,
            enable_ytdlp: true,
            enable_custom: false,
            priority_order: default_priority_order(),
            custom_name: String::new(),
            custom_url_template: String::new(),
        }
    }
}

impl MusicProviderSettings {
    pub fn normalized_order(&self) -> Vec<MusicProviderId> {
        let mut out = Vec::new();
        for k in &self.priority_order {
            if let Some(id) = MusicProviderId::from_key(k) {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
        for id in MusicProviderId::ALL_DEFAULT {
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }

    pub fn is_enabled(&self, id: MusicProviderId) -> bool {
        match id {
            MusicProviderId::Hitmotop => self.enable_hitmotop,
            MusicProviderId::Sefon => self.enable_sefon,
            MusicProviderId::SoundCloud => self.enable_soundcloud,
            MusicProviderId::YouTubeMusic => self.enable_youtube_music,
            MusicProviderId::Audius => self.enable_audius,
            MusicProviderId::Drivemusic => self.enable_drivemusic,
            MusicProviderId::InternetArchive => self.enable_archive,
            MusicProviderId::YtDlp => self.enable_ytdlp,
            MusicProviderId::Custom => {
                self.enable_custom && self.custom_url_template.trim().contains("{query}")
            }
        }
    }

    pub fn set_enabled(&mut self, id: MusicProviderId, en: bool) {
        match id {
            MusicProviderId::Hitmotop => self.enable_hitmotop = en,
            MusicProviderId::Sefon => self.enable_sefon = en,
            MusicProviderId::SoundCloud => self.enable_soundcloud = en,
            MusicProviderId::YouTubeMusic => self.enable_youtube_music = en,
            MusicProviderId::Audius => self.enable_audius = en,
            MusicProviderId::Drivemusic => self.enable_drivemusic = en,
            MusicProviderId::InternetArchive => self.enable_archive = en,
            MusicProviderId::YtDlp => self.enable_ytdlp = en,
            MusicProviderId::Custom => self.enable_custom = en,
        }
    }

    pub fn ordered_enabled(&self) -> Vec<MusicProviderId> {
        self.normalized_order()
            .into_iter()
            .filter(|id| self.is_enabled(*id))
            .collect()
    }

    pub fn move_priority(&mut self, id: MusicProviderId, delta: isize) {
        let mut ord = self.normalized_order();
        let Some(pos) = ord.iter().position(|x| *x == id) else {
            return;
        };
        let target = (pos as isize + delta).clamp(0, (ord.len() as isize) - 1) as usize;
        if target != pos {
            ord.swap(pos, target);
            self.priority_order = ord.iter().map(|p| p.key().to_string()).collect();
        }
    }

    pub fn priority_bonus(&self, provider_label: &str) -> i32 {
        let ord = self.normalized_order();
        let Some(id) = MusicProviderId::from_key(provider_label)
            .or_else(|| {
                if !self.custom_name.trim().is_empty()
                    && provider_label.eq_ignore_ascii_case(self.custom_name.trim())
                {
                    Some(MusicProviderId::Custom)
                } else {
                    None
                }
            })
        else {
            return 0;
        };
        let idx = ord.iter().position(|p| *p == id).unwrap_or(ord.len());
        (ord.len().saturating_sub(idx)) as i32
    }

    pub fn priority_summary_ru(&self) -> String {
        let labels: Vec<&str> = self
            .ordered_enabled()
            .into_iter()
            .map(|id| {
                if id == MusicProviderId::Custom && !self.custom_name.trim().is_empty() {
                    self.custom_name.trim()
                } else {
                    id.label_ru()
                }
            })
            .collect();
        if labels.is_empty() {
            "Все прямые источники отключены".to_string()
        } else {
            labels.join(" → ")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_priority_and_custom_enable_work() {
        let mut s = MusicProviderSettings::default();
        assert!(!s.is_enabled(MusicProviderId::Custom));
        s.custom_url_template = "https://example.com/api?q={query}".into();
        s.enable_custom = true;
        assert!(s.is_enabled(MusicProviderId::Custom));
        s.move_priority(MusicProviderId::Audius, -1);
        assert_eq!(s.normalized_order()[1], MusicProviderId::Audius);
    }
}
