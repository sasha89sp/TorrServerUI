use crate::genres::is_likely_non_video_release;
use crate::torrents_logic::detect_is_series;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DownloadsSearchCategory {
    #[default]
    All,
    Software,
    Games,
    Movies,
    Series,
    Music,
    Books,
}

impl DownloadsSearchCategory {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Software,
            2 => Self::Games,
            3 => Self::Movies,
            4 => Self::Series,
            5 => Self::Music,
            6 => Self::Books,
            _ => Self::All,
        }
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::All => 0,
            Self::Software => 1,
            Self::Games => 2,
            Self::Movies => 3,
            Self::Series => 4,
            Self::Music => 5,
            Self::Books => 6,
        }
    }

    pub fn badge_label(self) -> &'static str {
        match self {
            Self::All => "Разное",
            Self::Software => "Программы",
            Self::Games => "Игры",
            Self::Movies => "Фильм",
            Self::Series => "Сериал",
            Self::Music => "Музыка",
            Self::Books => "Книга",
        }
    }
}

pub fn classify_downloads_category(title: &str) -> DownloadsSearchCategory {
    let low = title.to_lowercase();

    const BOOK_MARKERS: &[&str] = &[
        "аудиокниг", "audiobook", "[fb2", "(fb2", "fb2,", "epub", "mobi", "djvu", "pdf]",
        "комикс", "манга ", "журнал ",
    ];
    if BOOK_MARKERS.iter().any(|m| low.contains(m)) {
        return DownloadsSearchCategory::Books;
    }

    const MUSIC_MARKERS: &[&str] = &[
        "[flac]", "(flac)", " flac", "[mp3]", "(mp3)", "320 kbps", "320kbps", "lossless",
        "discography", "дискография", "ost]", "soundtrack", "hi-res", "24bit", "24-bit",
        "vinyl rip", "cd-rip", "[alac]", "[wav]",
    ];
    if MUSIC_MARKERS.iter().any(|m| low.contains(m)) {
        return DownloadsSearchCategory::Music;
    }

    const GAME_MARKERS: &[&str] = &[
        "fitgirl", "dodi", "xatab", "chovka", "insaneramzes", "portable] [pc", "(pc)", "[pc]",
        " pc ", "gog", "steam-rip", "steamrip", "codex", "skidrow", "empress", "rune ", "tenoke",
        "elamigos", "nintendo switch", "[nsw]", "[nsz]", "[xci]", "[nsp]", "[ps4]", "[ps5]",
        "[ps3]", "[xbox]", "+ dlc", "all dlcs", "game of the year", "repack",
    ];
    const SOFTWARE_MARKERS: &[&str] = &[
        "windows 10", "windows 11", "x64]", "x86/x64", "x64/x86", "multilingual", "adobe ",
        "photoshop", "autocad", "office 20", "crack", "keygen", "activator", "kms", "android apk",
        "[apk]", ".apk", "macos", "linux x64", "driverpack", "portable",
    ];

    if SOFTWARE_MARKERS.iter().any(|m| low.contains(m))
        && !GAME_MARKERS.iter().any(|m| low.contains(m))
    {
        return DownloadsSearchCategory::Software;
    }
    if GAME_MARKERS.iter().any(|m| low.contains(m)) {
        return DownloadsSearchCategory::Games;
    }
    if !is_likely_non_video_release(title) {
        if detect_is_series(title, 0) {
            return DownloadsSearchCategory::Series;
        }
        return DownloadsSearchCategory::Movies;
    }
    DownloadsSearchCategory::Software
}

pub fn matches_downloads_search_category(title: &str, cat: DownloadsSearchCategory) -> bool {
    if cat == DownloadsSearchCategory::All {
        return true;
    }
    classify_downloads_category(title) == cat
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_all_torrent_categories() {
        assert_eq!(
            classify_downloads_category("Adobe Photoshop 2026 v27.0 x64 Multilingual + Crack"),
            DownloadsSearchCategory::Software
        );
        assert_eq!(
            classify_downloads_category("Hollow Knight Silksong (2025) PC | RePack от FitGirl"),
            DownloadsSearchCategory::Games
        );
        assert_eq!(
            classify_downloads_category("Дюна 2 (2024) BDRip 1080p"),
            DownloadsSearchCategory::Movies
        );
        assert_eq!(
            classify_downloads_category("Настоящий детектив [S01] (2014) WEB-DL 1080p"),
            DownloadsSearchCategory::Series
        );
        assert_eq!(
            classify_downloads_category("Pink Floyd - Discography [FLAC] Lossless"),
            DownloadsSearchCategory::Music
        );
        assert_eq!(
            classify_downloads_category("Дюна Фрэнк Герберт [FB2, EPUB]"),
            DownloadsSearchCategory::Books
        );
    }
}
