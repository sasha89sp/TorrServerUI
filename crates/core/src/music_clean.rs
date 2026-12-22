//! Pure helpers for Step 4 music table normalization, remix/version extraction,
//! audio quality heat rules, explicit cache status labels, and duplicate-format grouping.

/// Extracts a clean display title, optional remix/version/edition string, and preserved raw filename.
/// Example: `"(11) [МакSим] Знаешь ли ты (Slow Version) [flac].flac"` ->
/// `("Знаешь ли ты", "Slow Version", "(11) [МакSим] Знаешь ли ты (Slow Version) [flac].flac")`.
pub fn split_music_clean_title_and_edition(
    raw_title: &str,
    raw_artist: &str,
    raw_file_name: &str,
) -> (String, String, String) {
    let raw_src = if !raw_file_name.trim().is_empty() {
        raw_file_name.trim().to_string()
    } else {
        raw_title.trim().to_string()
    };

    let mut base = raw_title.trim().to_string();
    if base.is_empty() && !raw_file_name.trim().is_empty() {
        base = strip_audio_ext(raw_file_name.trim()).to_string();
    }

    // Strip leading track index prefixes like "(11) ", "01. ", "03 - ".
    base = strip_leading_track_num(&base);

    // Strip leading "[Artist] " bracket when it duplicates artist or wraps format tags.
    let mut edition_parts: Vec<String> = Vec::new();
    let artist_low = raw_artist.trim().to_lowercase();
    base = extract_bracket_tokens(&base, &artist_low, &mut edition_parts);
    base = strip_trailing_audio_ext(&base);

    // Collapse double whitespace and trim separator leftovers.
    let clean = base
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c: char| matches!(c, '-' | '–' | '—' | '_' | '.'))
        .trim()
        .to_string();

    let final_title = if clean.is_empty() {
        raw_title.trim().to_string()
    } else {
        clean
    };
    let edition = edition_parts.join(" · ");
    (final_title, edition, raw_src)
}

fn strip_audio_ext(s: &str) -> &str {
    for ext in [".flac", ".mp3", ".m4a", ".aac", ".ogg", ".opus", ".wav", ".alac", ".wv", ".ape"] {
        if let Some(stem) = s.strip_suffix(ext) {
            return stem;
        }
        let up = ext.to_ascii_uppercase();
        if let Some(stem) = s.strip_suffix(&up) {
            return stem;
        }
    }
    s
}

fn strip_trailing_audio_ext(s: &str) -> String {
    strip_audio_ext(s.trim()).to_string()
}

fn strip_leading_track_num(s: &str) -> String {
    let t = s.trim();
    if let Some(rest) = t.strip_prefix('(') {
        if let Some((num, tail)) = rest.split_once(')') {
            if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit() || c == '-') {
                return tail.trim_start_matches(['.', '-', ' ', '_']).to_string();
            }
        }
    }
    let bytes = t.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0 && i <= 3 && i < bytes.len() {
        let after = t[i..].trim_start();
        if let Some(rest) = after
            .strip_prefix('.')
            .or_else(|| after.strip_prefix('-'))
            .or_else(|| after.strip_prefix(')'))
        {
            return rest.trim().to_string();
        }
    }
    t.to_string()
}

fn is_noise_tag(low: &str) -> bool {
    matches!(
        low,
        "flac" | "mp3" | "wav" | "alac" | "ogg" | "opus" | "aac" | "m4a" | "lossless"
            | "hi-res" | "hires" | "320" | "320kbps" | "320 kbps" | "128" | "128kbps"
            | "128 kbps" | "192" | "256" | "cbr" | "vbr" | "v0" | "cd" | "web"
    )
}

fn is_edition_hint(low: &str) -> bool {
    const HINTS: &[&str] = &[
        "remix", "ремикс", "version", "версия", "slow", "speed", "acoustic", "акуст",
        "live", "edit", "mix", "extended", "radio", "club", "remaster", "instrumental",
        "cover", "кавер", "karaoke", "demo", "unplugged", "deluxe", "vip", "rework",
        "voice", "sped up", "nightcore", "lofi", "lo-fi", "dub", "original", "bonus",
    ];
    HINTS.iter().any(|h| low.contains(h))
}

fn extract_bracket_tokens(input: &str, artist_low: &str, editions: &mut Vec<String>) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '[' || ch == '(' {
            let close = if ch == '[' { ']' } else { ')' };
            let mut inner = String::new();
            let mut closed = false;
            for nch in chars.by_ref() {
                if nch == close {
                    closed = true;
                    break;
                }
                inner.push(nch);
            }
            if !closed {
                out.push(ch);
                out.push_str(&inner);
                continue;
            }
            let trimmed = inner.trim();
            let low = trimmed.to_lowercase();
            if is_noise_tag(&low) {
                continue;
            }
            if !artist_low.is_empty() && (low == artist_low || low.contains(artist_low) && ch == '[') {
                continue;
            }
            if is_edition_hint(&low) {
                if !trimmed.is_empty() && !editions.iter().any(|e| e.eq_ignore_ascii_case(trimmed)) {
                    editions.push(trimmed.to_string());
                }
                continue;
            }
            // Keep meaningful parentheticals (e.g. feat., year, subtitle).
            out.push(ch);
            out.push_str(trimmed);
            out.push(close);
        } else {
            out.push(ch);
        }
    }
    out
}

/// Canonical duplicate-format grouping key so FLAC / MP3 320 / MP3 128 variants
/// of the same track collapse under one expandable row.
pub fn music_track_group_key(artist: &str, clean_title: &str) -> String {
    let a = artist.trim().to_lowercase();
    let t = clean_title.trim().to_lowercase();
    format!("{a}::{t}")
}

/// Returns `(heat_strength, heat_kind, semantic)` for audio format & bitrate cells.
/// `heat_kind == 4` is soft teal (`FLAC`/`Lossless`/`Hi-Res`); `semantic == 4` is muted gray (`MP3 128`).
pub fn music_audio_heat(format: &str, bitrate_kbps: u32) -> (f32, i32, i32) {
    let fmt = format.trim().to_ascii_uppercase();
    if matches!(fmt.as_str(), "FLAC" | "WAV" | "ALAC" | "APE" | "WV" | "DSD" | "HI-RES")
        || fmt.contains("FLAC")
        || fmt.contains("LOSSLESS")
    {
        return (0.72, 4, 1);
    }
    if fmt.contains("128") || (fmt == "MP3" && bitrate_kbps > 0 && bitrate_kbps <= 160) {
        return (0.0, 0, 4);
    }
    if bitrate_kbps >= 320 || fmt.contains("320") {
        return (0.28, 3, 2);
    }
    (0.0, 0, 0)
}

/// Explicit status label & semantic color distinguishing autonomous offline, temporary cache,
/// active P2P seeding, and online-only tracks.
pub fn music_cache_status_label(
    is_saved_offline: bool,
    is_temp_cached: bool,
    is_seeding: bool,
) -> (&'static str, i32) {
    if is_seeding {
        ("Раздаётся ↑", 2)
    } else if is_saved_offline {
        ("Офлайн", 1)
    } else if is_temp_cached {
        ("В кэше (временно)", 3)
    } else {
        ("Только онлайн", 4)
    }
}

/// Formats ReplayGain dB nicely (e.g. `-4.2 dB` or `—`).
pub fn format_replay_gain(db: Option<f32>) -> String {
    match db {
        Some(v) if v.is_finite() => format!("{v:+.1} dB"),
        _ => "—".to_string(),
    }
}

/// Computes `(clean_track_label, format_short)` helper for chart/release display.
pub fn is_lossless_format_tag(fmt: &str) -> bool {
    let f = fmt.trim().to_ascii_uppercase();
    matches!(f.as_str(), "FLAC" | "WAV" | "ALAC" | "APE" | "WV" | "HI-RES") || f.contains("FLAC")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_raw_filename_and_extracts_remix_edition() {
        let (clean, ed, raw) = split_music_clean_title_and_edition(
            "(11) [МакSим] Знаешь ли ты (Slow Version) [flac]",
            "МакSим",
            "(11) [МакSим] Знаешь ли ты (Slow Version) [flac].flac",
        );
        assert_eq!(clean, "Знаешь ли ты");
        assert_eq!(ed, "Slow Version");
        assert_eq!(raw, "(11) [МакSим] Знаешь ли ты (Slow Version) [flac].flac");
    }

    #[test]
    fn differentiates_offline_cache_seeding_online_and_heat() {
        assert_eq!(music_cache_status_label(true, false, true), ("Раздаётся ↑", 2));
        assert_eq!(music_cache_status_label(true, false, false), ("Офлайн", 1));
        assert_eq!(music_cache_status_label(false, true, false), ("В кэше (временно)", 3));
        assert_eq!(music_cache_status_label(false, false, false), ("Только онлайн", 4));

        assert_eq!(music_audio_heat("FLAC", 950).1, 4); // teal
        assert_eq!(music_audio_heat("MP3", 128).2, 4); // muted gray
    }
}
