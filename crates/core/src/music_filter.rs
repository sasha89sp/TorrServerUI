use crate::models::TorrentFile;
use crate::music::{MusicGenre, MusicLanguageFilter, MusicQualityPref};

const LOSSY_EXTS: &[&str] = &["mp3", "m4a", "aac", "ogg", "opus"];
const LOSSLESS_EXTS: &[&str] = &["flac", "wav"];

pub fn audio_extension(path: &str) -> String {
    path.rsplit('.')
        .next()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn is_audio_filename(path: &str) -> bool {
    let ext = audio_extension(path);
    LOSSY_EXTS.contains(&ext.as_str()) || LOSSLESS_EXTS.contains(&ext.as_str())
}

pub fn is_lossless_audio_filename(path: &str) -> bool {
    let ext = audio_extension(path);
    LOSSLESS_EXTS.contains(&ext.as_str())
}

pub fn audio_mime_for_filename(path: &str) -> &'static str {
    match audio_extension(path).as_str() {
        "flac" => "audio/flac",
        "m4a" | "aac" => "audio/mp4",
        "ogg" => "audio/ogg",
        "opus" => "audio/opus",
        "wav" => "audio/wav",
        _ => "audio/mpeg",
    }
}

/// Estimates audio duration in ms from file size & extension when headers haven't been read yet.
pub fn estimate_duration_ms(path: &str, size_bytes: u64) -> u64 {
    if size_bytes == 0 {
        return 0;
    }
    let bytes_per_sec: u64 = match audio_extension(path).as_str() {
        "flac" => 115_000, // ~920 kbps average 16-bit FLAC
        "wav" => 176_400,  // 16-bit 44.1 kHz stereo PCM
        "ogg" | "opus" | "m4a" | "aac" => 24_000, // ~192 kbps
        _ => 36_000,       // ~288 kbps MP3
    };
    size_bytes.saturating_mul(1000) / bytes_per_sec.max(1)
}

/// Rejects non-music, karaoke, audiobooks, chanson/novelty compilations, and single-image `.cue` torrents.
pub fn is_rejected_music_torrent(title: &str) -> bool {
    is_rejected_music_torrent_with_genre(title, MusicGenre::All)
}

pub fn is_rejected_music_torrent_with_genre(title: &str, _genre: MusicGenre) -> bool {
    let lower = title.to_lowercase();
    const REJECT: &[&str] = &[
        "аудиокниг",
        "audiobook",
        "подкаст",
        "podcast",
        "караоке",
        "karaoke",
        "рингтон",
        "ringtone",
        "спектакль",
        "аудиоспектакль",
        "лекция",
        "лекции",
        "обучение",
        "самоучитель",
        "учебник",
        "детские",
        "детская",
        "детский",
        "колыбельн",
        "сказки",
        "шансон",
        "блатной",
        "блатные",
        "застольн",
        "дискотека дачная",
        "дачная дискотека",
        "сборник шансона",
        "минус",
        "минусовк",
        "кавер",
        "cover version",
        "tribute",
        "repack",
        "fitgirl",
        "bdrip",
        "web-dl",
        "webrip",
        "hdtv",
        "dvdrip",
        "1080p",
        "2160p",
        "4k",
        "image+.cue",
        "image+cue",
        "image + .cue",
        "sacd",
        "dsd",
        "vinyl rip",
        "dvd-audio",
    ];
    if REJECT.iter().any(|kw| lower.contains(kw)) {
        return true;
    }
    // Reject explicit standalone "cover" collections unless part of an album word like "discover".
    lower
        .split(|c: char| !c.is_alphanumeric())
        .any(|tok| tok == "cover" || tok == "covers")
}

/// Detects continuous single-file album images (`.cue` sheet paired with 1-2 huge audio files).
pub fn torrent_has_cue_album_image(files: &[TorrentFile]) -> bool {
    let has_cue = files
        .iter()
        .any(|f| audio_extension(&f.path) == "cue");
    if !has_cue {
        return false;
    }
    let audio_files: Vec<&TorrentFile> = files
        .iter()
        .filter(|f| is_audio_filename(&f.path))
        .collect();
    if audio_files.is_empty() {
        return true;
    }
    let huge_single = audio_files.iter().any(|f| {
        let est_ms = estimate_duration_ms(&f.path, f.size_bytes);
        est_ms > 15 * 60 * 1000
    });
    audio_files.len() <= 2 && huge_single
}

pub fn is_acceptable_audio_file(
    path: &str,
    size_bytes: u64,
    pref: MusicQualityPref,
    tv_mode: bool,
) -> bool {
    is_acceptable_wave_audio_file(path, size_bytes, pref, tv_mode, false)
}

pub fn is_acceptable_wave_audio_file(
    path: &str,
    size_bytes: u64,
    pref: MusicQualityPref,
    tv_mode: bool,
    allow_long: bool,
) -> bool {
    if !is_audio_filename(path) {
        return false;
    }
    let ext = audio_extension(path);
    let lossless = is_lossless_audio_filename(path);
    if tv_mode && !matches!(ext.as_str(), "mp3" | "m4a" | "aac" | "flac") {
        return false;
    }
    const MIN_BYTES: u64 = 1_100_000;
    let max_bytes: u64 = if allow_long {
        220_000_000
    } else if lossless {
        105_000_000
    } else {
        38_000_000
    };
    if size_bytes > 0 && (size_bytes < MIN_BYTES || size_bytes > max_bytes) {
        return false;
    }
    if !allow_long && size_bytes > 0 {
        let est_ms = estimate_duration_ms(path, size_bytes);
        // Reject continuous album mixes / podcasts > 14 minutes in Wave mode
        if est_ms > 14 * 60 * 1000 {
            return false;
        }
    }
    let _ = pref;
    let lower = path.to_lowercase();
    !lower.contains("sample")
        && !lower.contains("intro")
        && !lower.contains("ringtone")
        && !lower.contains("karaoke")
        && !lower.contains("minus")
}

/// Maps MusicGenre + Language to specific RuTracker forum IDs so audio search stays clean.
pub fn rutracker_forum_ids_for_genre(genre: MusicGenre, lang: MusicLanguageFilter) -> &'static [u32] {
    match (genre, lang) {
        (MusicGenre::Rock, MusicLanguageFilter::Russian) => &[737, 738, 739],
        (MusicGenre::Rock, _) => &[1702, 1703, 1716, 1720, 1732, 737],
        (MusicGenre::Pop, MusicLanguageFilter::Russian) => &[424, 1361, 1631],
        (MusicGenre::Pop, _) => &[428, 1362, 424, 1361],
        (MusicGenre::Electronic, _) => &[1821, 1822, 1829, 1847, 1859],
        (MusicGenre::RapHipHop, MusicLanguageFilter::Russian) => &[1665, 1666],
        (MusicGenre::RapHipHop, _) => &[441, 446, 1665],
        (MusicGenre::JazzSoul, _) => &[2277, 2278, 2279, 2283],
        (MusicGenre::Indie, _) => &[1732, 1736, 1737],
        (MusicGenre::Soundtracks, _) => &[416, 418, 691],
        (MusicGenre::All, MusicLanguageFilter::Russian) => &[424, 737, 1361, 1665],
        (MusicGenre::All, MusicLanguageFilter::Foreign) => &[428, 1702, 1720, 1821, 441, 2277],
        (MusicGenre::All, MusicLanguageFilter::Any) => &[424, 428, 737, 1702, 1720, 1821, 441, 2277],
    }
}

/// RuTor category ID for Music (`2`).
pub fn rutor_music_category_id() -> u32 {
    2
}

/// Sanitizes track filename stem for Windows/macOS/Android (strips `:?*"<>|/\`, trailing dots/spaces, reserved names).
pub fn sanitize_windows_filename(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_control() || matches!(ch, ':' | '?' | '*' | '"' | '<' | '>' | '|' | '/' | '\\') {
            cleaned.push(' ');
        } else {
            cleaned.push(ch);
        }
    }
    let collapsed: Vec<&str> = cleaned.split_whitespace().collect();
    let mut out = collapsed.join(" ");
    while out.ends_with('.') || out.ends_with(' ') {
        out.pop();
    }
    while out.starts_with('.') || out.starts_with(' ') {
        out.remove(0);
    }
    if out.len() > 140 {
        out = out.chars().take(140).collect::<String>();
        while out.ends_with('.') || out.ends_with(' ') {
            out.pop();
        }
    }
    let upper = out.to_ascii_uppercase();
    let is_reserved = matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    );
    if out.is_empty() {
        "track".to_string()
    } else if is_reserved {
        format!("{out}_track")
    } else {
        out
    }
}

pub fn track_dedup_key(artist: &str, title: &str) -> String {
    let clean = |s: &str| -> String {
        s.to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect()
    };
    format!("{}|{}", clean(artist), clean(title))
}

pub fn parse_track_metadata(file_path: &str, torrent_title: &str) -> (String, String, Vec<String>) {
    let base = file_path.rsplit(['/', '\\']).next().unwrap_or(file_path);
    let stem = match base.rfind('.') {
        Some(idx) if idx > 0 => &base[..idx],
        _ => base,
    };
    let cleaned = strip_leading_track_num(stem).replace('_', " ");
    let cleaned = cleaned.trim();

    let (artist, title) = if let Some((a, t)) = split_artist_title(cleaned) {
        (a, t)
    } else {
        let folder_artist = file_path
            .rsplit(['/', '\\'])
            .nth(1)
            .map(|s| s.replace('_', " ").trim().to_string())
            .filter(|s| !is_ignored_artist_folder(s))
            .unwrap_or_else(|| "Неизвестный исполнитель".to_string());
        (
            folder_artist,
            if cleaned.is_empty() {
                "Без названия".to_string()
            } else {
                cleaned.to_string()
            },
        )
    };

    let mut tags = infer_genre_tags(&format!("{torrent_title} {file_path}"));
    if artist != "Неизвестный исполнитель" && artist.chars().count() >= 2 {
        tags.push(format!("artist:{}", artist.to_lowercase()));
    }
    (artist, title, tags)
}

fn is_ignored_artist_folder(name: &str) -> bool {
    let clean = name.trim();
    if clean.is_empty() || clean.chars().count() < 2 {
        return true;
    }
    let lower = clean.to_lowercase();
    if matches!(
        lower.as_str(),
        "адрес" | "address" | "mp3" | "flac" | "wav" | "ogg" | "m4a" | "aac" | "alac" | "ape"
            | "music" | "музыка" | "audio" | "аудио" | "downloads" | "загрузки" | "album"
            | "albums" | "альбом" | "альбомы" | "track" | "tracks" | "треки" | "single"
            | "singles" | "синглы" | "misc" | "разное" | "other" | "new" | "новая" | "folder"
            | "папка" | "bonus" | "бонус" | "lossless" | "hi-res" | "hires" | "web" | "vinyl"
            | "ripped" | "rips" | "cd" | "disc" | "disk" | "диск" | "covers" | "scans"
            | "music cache" | "music_cache" | "torrserver" | "userdata"
    ) {
        return true;
    }
    if lower.starts_with("cd") || lower.starts_with("disc") || lower.starts_with("disk") {
        let tail = lower
            .trim_start_matches("disc")
            .trim_start_matches("disk")
            .trim_start_matches("cd")
            .trim();
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
            return true;
        }
    }
    false
}

fn strip_leading_track_num(s: &str) -> &str {
    let trimmed = s.trim();
    let bytes = trimmed.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0 && i <= 3 && i < bytes.len() {
        let rest = trimmed[i..].trim_start();
        if let Some(after) = rest
            .strip_prefix('.')
            .or_else(|| rest.strip_prefix('-'))
            .or_else(|| rest.strip_prefix(')'))
        {
            return after.trim_start();
        }
        if bytes[i] == b' ' {
            return rest;
        }
    }
    trimmed
}

fn split_artist_title(s: &str) -> Option<(String, String)> {
    for sep in [" - ", " — ", " – "] {
        if let Some((left, right)) = s.split_once(sep) {
            let a = left.trim();
            let t = right.trim();
            if !a.is_empty() && !t.is_empty() {
                return Some((a.to_string(), t.to_string()));
            }
        }
    }
    None
}

pub fn infer_genre_tags(raw: &str) -> Vec<String> {
    let lower = raw.to_lowercase();
    let rules: &[(&str, &[&str])] = &[
        ("Рок", &["rock", "рок", "metal", "метал", "punk", "панк", "grunge", "alternative", "альтернатив"]),
        ("Поп", &["pop", "поп", "hits", "хиты", "dance", "европа плюс", "chart"]),
        (
            "Электроника",
            &["electronic", "house", "techno", "trance", "synthwave", "dnb", "drum and bass", "edm", "dubstep", "lofi", "lo-fi"],
        ),
        ("Рэп/Хип-хоп", &["hip-hop", "hip hop", "rap", "рэп", "trap"]),
        ("Джаз/Соул", &["jazz", "джаз", "blues", "блюз", "soul", "соул", "funk"]),
        ("Инди", &["indie", "инди", "britpop", "shoegaze", "post-punk"]),
        ("Саундтреки", &["soundtrack", "ost", "саундтрек", "из фильмов", "киномузыка", "zimmer"]),
        ("Chill", &["chill", "lofi", "lo-fi", "ambient", "lounge", "relax", "acoustic"]),
    ];
    let mut out = Vec::new();
    for (label, keywords) in rules {
        if keywords.iter().any(|kw| lower.contains(kw)) {
            out.push((*label).to_string());
        }
    }
    if out.is_empty() {
        out.push("Микс".to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_stop_words_and_cue_images() {
        assert!(is_rejected_music_torrent("Аудиокнига: Дюна MP3"));
        assert!(is_rejected_music_torrent("Дискотека дачная — сборник шансона"));
        assert!(is_rejected_music_torrent("Караоке минусовка хиты"));
        assert!(is_rejected_music_torrent("Best Cover Hits 2025"));
        assert!(!is_rejected_music_torrent("Linkin Park - Meteora (FLAC)"));
    }

    #[test]
    fn sanitizes_windows_filenames() {
        assert_eq!(sanitize_windows_filename("AC/DC: Back? *In* Black... "), "AC DC Back In Black");
        assert_eq!(sanitize_windows_filename("CON"), "CON_track");
    }

    #[test]
    fn detects_long_wave_files() {
        assert!(!is_acceptable_wave_audio_file("mix.mp3", 50_000_000, MusicQualityPref::Any, false, false));
        assert!(is_acceptable_wave_audio_file("song.mp3", 7_000_000, MusicQualityPref::Any, false, false));
    }
}
