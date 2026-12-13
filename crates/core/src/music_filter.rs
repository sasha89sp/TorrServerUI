use crate::music::MusicQualityPref;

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

pub fn is_rejected_music_torrent(title: &str) -> bool {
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
        "sacd",
        "dsd",
        "vinyl rip",
        "минус",
        "минусовк",
    ];
    REJECT.iter().any(|kw| lower.contains(kw))
}

pub fn is_acceptable_audio_file(
    path: &str,
    size_bytes: u64,
    pref: MusicQualityPref,
    tv_mode: bool,
) -> bool {
    if !is_audio_filename(path) {
        return false;
    }
    let ext = audio_extension(path);
    let lossless = is_lossless_audio_filename(path);
    if tv_mode && !matches!(ext.as_str(), "mp3" | "m4a" | "aac" | "flac") {
        return false;
    }
    if pref == MusicQualityPref::Mp3Only && lossless {
        return false;
    }
    const MIN_BYTES: u64 = 1_100_000; // >= 1.1 MB (reject jingles / samples)
    let max_bytes: u64 = if lossless { 95_000_000 } else { 45_000_000 };
    if size_bytes > 0 && (size_bytes < MIN_BYTES || size_bytes > max_bytes) {
        return false;
    }
    let lower = path.to_lowercase();
    !lower.contains("sample") && !lower.contains("intro") && !lower.contains("ringtone")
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
    let base = file_path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(file_path);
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
            .filter(|s| {
                !s.is_empty()
                    && !s.eq_ignore_ascii_case("mp3")
                    && !s.eq_ignore_ascii_case("cd1")
            })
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
        ("Рок", &["rock", "рок", "metal", "метал", "punk", "панк", "grunge", "indie"]),
        ("Поп", &["pop", "поп", "hits", "хиты", "dance", "европа плюс", "chart"]),
        (
            "Электроника",
            &["electronic", "house", "techno", "trance", "synthwave", "dnb", "drum and bass", "edm", "dubstep"],
        ),
        (
            "Русская",
            &["русск", "российск", "russian", "шансон", "авторадио", "наше радио", "кино", "би-2", "ддт", "земфира"],
        ),
        (
            "80–90-е",
            &["80-х", "90-х", "80s", "90s", "retro", "ретро", "дискотека 80", "дискотека 90", "eurodance"],
        ),
        ("Chill", &["chill", "lofi", "lo-fi", "ambient", "lounge", "relax", "acoustic", "cafe del mar"]),
        ("Саундтреки", &["soundtrack", "ost", "саундтрек", "из фильмов", "киномузыка", "zimmer"]),
        ("Джаз / Блюз", &["jazz", "джаз", "blues", "блюз", "soul", "funk"]),
        ("Хип-хоп", &["hip-hop", "hip hop", "rap", "рэп"]),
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
    fn rejects_audiobooks_and_video_releases() {
        assert!(is_rejected_music_torrent("Аудиокнига: Дюна MP3"));
        assert!(is_rejected_music_torrent("Interstellar 2014 BDRip 1080p"));
        assert!(!is_rejected_music_torrent("Сборник Rock Hits 2025 MP3 320 kbps"));
    }

    #[test]
    fn parses_artist_and_title_from_filename() {
        let (artist, title, tags) =
            parse_track_metadata("03. Linkin Park - Numb.mp3", "Best Rock Hits MP3");
        assert_eq!(artist, "Linkin Park");
        assert_eq!(title, "Numb");
        assert!(tags.iter().any(|t| t == "Рок"));
        assert!(tags.iter().any(|t| t == "artist:linkin park"));
    }

    #[test]
    fn validates_audio_size_and_format_prefs() {
        assert!(is_acceptable_audio_file("song.mp3", 5_000_000, MusicQualityPref::Mp3Only, false));
        assert!(!is_acceptable_audio_file("song.flac", 25_000_000, MusicQualityPref::Mp3Only, false));
        assert!(is_acceptable_audio_file("song.flac", 25_000_000, MusicQualityPref::FlacPreferred, false));
        assert!(!is_acceptable_audio_file("jingle.mp3", 200_000, MusicQualityPref::AutoMp3First, false));
    }
}
