use crate::search::SearchResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchGenreFilter {
    #[default]
    All,
    Action,
    Comedy,
    Thriller,
    Drama,
    SciFi,
    Horror,
    Animation,
    Detective,
    Documentary,
}

impl SearchGenreFilter {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Action,
            2 => Self::Comedy,
            3 => Self::Thriller,
            4 => Self::Drama,
            5 => Self::SciFi,
            6 => Self::Horror,
            7 => Self::Animation,
            8 => Self::Detective,
            9 => Self::Documentary,
            _ => Self::All,
        }
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::All => 0,
            Self::Action => 1,
            Self::Comedy => 2,
            Self::Thriller => 3,
            Self::Drama => 4,
            Self::SciFi => 5,
            Self::Horror => 6,
            Self::Animation => 7,
            Self::Detective => 8,
            Self::Documentary => 9,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Все жанры",
            Self::Action => "Боевик",
            Self::Comedy => "Комедия",
            Self::Thriller => "Триллер",
            Self::Drama => "Драма",
            Self::SciFi => "Фантастика",
            Self::Horror => "Ужасы",
            Self::Animation => "Мультфильм",
            Self::Detective => "Детектив",
            Self::Documentary => "Документальный",
        }
    }

    pub fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::All => &[],
            Self::Action => &["боевик", "action", "экшн", "экшен"],
            Self::Comedy => &["комеди", "comedy", "ситком", "юмор"],
            Self::Thriller => &["триллер", "thriller", "саспенс", "suspense"],
            Self::Drama => &["драма", "drama", "мелодрама"],
            Self::SciFi => &["фантастик", "sci-fi", "science fiction", "фэнтези", "fantasy", "киберпанк"],
            Self::Horror => &["ужас", "horror", "хоррор", "слэшер", "мистик"],
            Self::Animation => &["мульт", "аним", "animation", "anime", "pixar", "disney", "dreamworks"],
            Self::Detective => &["детектив", "detective", "криминал", "crime", "mystery", "нуар"],
            Self::Documentary => &["документ", "documentary", "биография", "научпоп", "bbc", "discovery", "national geographic"],
        }
    }
}

pub fn matches_search_genre(
    item: &SearchResult,
    metadata_genres: &[String],
    filter: SearchGenreFilter,
) -> bool {
    if filter == SearchGenreFilter::All {
        return true;
    }
    let keys = filter.keywords();
    for g in metadata_genres {
        let gl = g.to_lowercase();
        if keys.iter().any(|k| gl.contains(k)) {
            return true;
        }
    }
    let title_lower = item.title.to_lowercase();
    keys.iter().any(|k| title_lower.contains(k))
}

pub fn match_genre_filter_by_name(name: &str) -> Option<SearchGenreFilter> {
    let norm = name.trim().to_lowercase();
    if norm.is_empty() {
        return None;
    }
    const PRESETS: [SearchGenreFilter; 9] = [
        SearchGenreFilter::Action,
        SearchGenreFilter::Comedy,
        SearchGenreFilter::Thriller,
        SearchGenreFilter::Drama,
        SearchGenreFilter::SciFi,
        SearchGenreFilter::Horror,
        SearchGenreFilter::Animation,
        SearchGenreFilter::Detective,
        SearchGenreFilter::Documentary,
    ];
    for preset in PRESETS {
        if preset.label().to_lowercase() == norm
            || preset.keywords().iter().any(|k| norm.contains(k))
        {
            return Some(preset);
        }
    }
    None
}

pub fn matches_custom_genre(
    item: &SearchResult,
    metadata_genres: &[String],
    custom_genre: &str,
) -> bool {
    let needle = custom_genre.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    if metadata_genres
        .iter()
        .any(|g| g.to_lowercase().contains(&needle))
    {
        return true;
    }
    item.title.to_lowercase().contains(&needle)
}

/// Detects PC/console games, software/APK, pure audio/music, and books/audiobooks so the
/// optional "Только видео" search chip can filter them out without ever hiding movies/series.
pub fn is_likely_non_video_release(title: &str) -> bool {
    let low = title.to_lowercase();

    // Never hide anything with clear video release markers (movies, series, anime).
    const VIDEO_MARKERS: &[&str] = &[
        "2160p", "1080p", "1080i", "720p", "480p", "4k", "uhd", "web-dl", "webdl", "webrip",
        "bdrip", "bdremux", "bluray", "blu-ray", "hdrip", "dvdrip", "hdtv", "satrip", "iptvrip",
        " ts ", "[ts]", "(ts)", "telesync", "camrip", "hevc", "h.265", "x265", "x264", "av1",
        "dolby vision", "hdr10", "сезон", "серии", "серия", "s01", "s02", "s03", "s04", "s05",
        "s06", "s07", "s08", "дубляж", "озвучк", "субтитр",
    ];
    if VIDEO_MARKERS.iter().any(|m| low.contains(m)) {
        return false;
    }

    const NON_VIDEO_MARKERS: &[&str] = &[
        // Games & repacks
        "repack", "fitgirl", "dodi", "xatab", "chovka", "insaneramzes", "portable] [pc",
        "(pc)", "[pc]", " pc ", "gog", "steam-rip", "steamrip", "codex", "skidrow", "empress",
        "rune ", "tenoke", "elamigos", "nintendo switch", "[nsw]", "[nsz]", "[xci]", "[nsp]",
        "[ps4]", "[ps5]", "[ps3]", "[xbox]", "+ dlc", "all dlcs", "game of the year",
        "build ", "v 1.", "v1.", "v2.", "patch ",
        // Software & OS
        "windows 10", "windows 11", "x64]", "x86/x64", "x64/x86", "multilingual", "portable",
        "adobe ", "photoshop", "autocad", "office 20", "crack", "keygen", "activator", "kms",
        "android apk", "[apk]", ".apk", "macos", "linux x64", "driverpack",
        // Music & pure audio
        "[flac]", "(flac)", " flac", "[mp3]", "(mp3)", " mp3", "320 kbps", "320kbps", "lossless",
        "discography", "дискография", "ost]", "soundtrack", "hi-res", "24bit", "24-bit",
        "vinyl rip", "cd-rip", "vinyl", "сборник", "альбом", "музык", "шансон", "хиты",
        "сингл", " aac", "[aac]", " ogg", " wav", "alac", " ape", " wv ", "+ cue", "cue]",
        "kbps", "кбит", "vbr", "cbr", "itunes", "beatport", "deezer", "spotify", "soundcloud",
        "greatest hits", "best of ", "radio edit", "mixtape", "va -", "va –",
        // Books & audiobooks
        "аудиокниг", "audiobook", "[fb2", "(fb2", "fb2,", "epub", "mobi", "djvu", "pdf]",
        "комикс", "манга ", "журнал ",
    ];
    NON_VIDEO_MARKERS.iter().any(|m| low.contains(m))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchKindFilter {
    #[default]
    All,
    Movies,
    Series,
}

impl SearchKindFilter {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Movies,
            2 => Self::Series,
            _ => Self::All,
        }
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::All => 0,
            Self::Movies => 1,
            Self::Series => 2,
        }
    }
}

pub fn matches_search_kind(item: &SearchResult, kind: SearchKindFilter) -> bool {
    match kind {
        SearchKindFilter::All => true,
        SearchKindFilter::Movies => !crate::torrents_logic::detect_is_series(&item.title, 0),
        SearchKindFilter::Series => crate::torrents_logic::detect_is_series(&item.title, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::SearchProvider;

    fn sample(title: &str) -> SearchResult {
        SearchResult {
            id: "1".into(),
            infohash: String::new(),
            title: title.into(),
            magnet: String::new(),
            topic_url: String::new(),
            provider: SearchProvider::RuTor,
            size_bytes: 1_000_000,
            seeds: 10,
            leeches: 1,
            published_at: 0,
            published_label: String::new(),
            quality_tags: Vec::new(),
            poster_url: String::new(),
            kp_id: None,
            imdb_id: String::new(),
            rating_kp: None,
            rating_imdb: None,
        }
    }

    #[test]
    fn matches_metadata_genres_and_title_keywords() {
        let s = sample("Дюна 2 (2024) 4K");
        assert!(matches_search_genre(&s, &["Фантастика".into(), "Драма".into()], SearchGenreFilter::SciFi));
        assert!(!matches_search_genre(&s, &["Комедия".into()], SearchGenreFilter::Horror));

        let doc = sample("BBC Планета Земля [Документальный] 2024");
        assert!(matches_search_genre(&doc, &[], SearchGenreFilter::Documentary));
    }

    #[test]
    fn matches_preset_and_custom_genre_names() {
        assert_eq!(match_genre_filter_by_name("драма"), Some(SearchGenreFilter::Drama));
        assert_eq!(match_genre_filter_by_name("Фантастика"), Some(SearchGenreFilter::SciFi));
        assert_eq!(match_genre_filter_by_name("приключения"), None);

        let s = sample("Битва моторов (2026) WEB-DL 1080p");
        assert!(matches_custom_genre(&s, &["драма".into(), "приключения".into()], "приключения"));
        assert!(!matches_custom_genre(&s, &["драма".into()], "вестерн"));
    }

    #[test]
    fn detects_non_video_releases_without_hiding_movies() {
        assert!(is_likely_non_video_release(
            "Hollow Knight: Silksong & Soundtrack Bundle [v 1.1.33339 + DLC] (2025) PC | RePack от FitGirl"
        ));
        assert!(is_likely_non_video_release("Hans Zimmer - Discography (1988-2024) [FLAC] Lossless"));
        assert!(is_likely_non_video_release("Лучшие Hits 2025 (MP3) 320 kbps"));
        assert!(is_likely_non_video_release("Сборник Шансон 2025"));
        assert!(is_likely_non_video_release("VA - Greatest Hits Vol. 2"));
        assert!(is_likely_non_video_release("Adobe Photoshop 2026 v27.0 x64 Multilingual + Crack"));
        assert!(!is_likely_non_video_release("Титаник [TS] 1997"));
        assert!(!is_likely_non_video_release("Битва моторов (2026) WEB-DL 1080p от ExKinoRay"));
        assert!(!is_likely_non_video_release("Сталин [S01] (2026) WEBRip 1080p"));
        assert!(!is_likely_non_video_release("Кино про геймеров PC (2025) BDRip 1080p Дубляж"));
    }
}
