use encoding_rs::WINDOWS_1251;
use image::imageops::FilterType;
use lofty::prelude::{Accessor, AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{ItemKey, ItemValue};
use std::fs;
use std::path::Path;
use torrserver_core::{audio_extension, estimate_duration_ms, MusicTrack};

#[derive(Debug, Clone, Default)]
pub struct AudioFileProbeInfo {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub duration_ms: u64,
    pub audio_format: String,
    pub bitrate_kbps: u32,
    pub sample_rate_hz: u32,
    pub bit_depth: u8,
    pub replay_gain_db: Option<f32>,
    pub embedded_cover_bytes: Option<Vec<u8>>,
}

/// Detects classic ID3v1/ID3v2.3 mojibake where CP1251 Cyrillic bytes were decoded as Latin-1
/// (`U+00C0..=U+00FF`) and re-decodes them into proper UTF-8 Cyrillic.
pub fn fix_mojibake_cp1251(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let has_cyrillic = trimmed
        .chars()
        .any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    if has_cyrillic {
        return trimmed.to_string();
    }
    let all_latin1 = trimmed.chars().all(|c| (c as u32) <= 0xFF);
    if !all_latin1 {
        return trimmed.to_string();
    }
    let high_cyr_candidates = trimmed
        .chars()
        .filter(|&c| {
            let b = c as u32;
            (0xC0..=0xFF).contains(&b) || b == 0xA8 || b == 0xB8
        })
        .count();
    if high_cyr_candidates < 2 {
        return trimmed.to_string();
    }
    let bytes: Vec<u8> = trimmed.chars().map(|c| c as u8).collect();
    let (decoded, _, had_errors) = WINDOWS_1251.decode(&bytes);
    if !had_errors && decoded.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)) {
        decoded.trim().to_string()
    } else {
        trimmed.to_string()
    }
}

/// Parses a ReplayGain text tag (e.g. `"-6.42 dB"`, `"+1.2 dB"`) into dB clamped to `[-18.0, 12.0]`.
pub fn parse_replay_gain_db(raw: &str) -> Option<f32> {
    let cleaned = raw
        .trim()
        .to_ascii_lowercase()
        .replace("db", "")
        .replace(',', ".");
    let token = cleaned.split_whitespace().next()?;
    let val = token.parse::<f32>().ok()?;
    if val.is_finite() {
        Some(val.clamp(-18.0, 12.0))
    } else {
        None
    }
}

/// Converts ReplayGain dB into a linear gain multiplier (defaults to gentle `0.88` headroom if absent).
pub fn replay_gain_multiplier(gain_db: Option<f32>, enabled: bool) -> f32 {
    if !enabled {
        return 1.0;
    }
    match gain_db {
        Some(db) => 10f32.powf(db.clamp(-14.0, 9.0) / 20.0).clamp(0.18, 2.0),
        None => 0.88,
    }
}

/// Reads real duration, audio properties (bit depth, sample rate, bitrate), CP1251-safe tags,
/// ReplayGain gain, and embedded cover art bytes from a local audio file using pure-Rust `lofty`.
pub fn probe_audio_file_metadata(path: &Path) -> AudioFileProbeInfo {
    let mut info = AudioFileProbeInfo::default();
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.trim().to_ascii_uppercase())
        .unwrap_or_default();
    info.audio_format = if ext.is_empty() {
        "MP3".to_string()
    } else {
        ext
    };

    let file_size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);

    if let Ok(probed) = Probe::open(path).and_then(|p| Ok(p.guess_file_type()?)) {
        if let Ok(tagged) = probed.read() {
            let props = tagged.properties();
            info.duration_ms = props.duration().as_millis() as u64;
            info.bitrate_kbps = props.audio_bitrate().unwrap_or(0);
            info.sample_rate_hz = props.sample_rate().unwrap_or(0);
            info.bit_depth = props.bit_depth().unwrap_or(0);

            if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
                if let Some(t) = tag.title() {
                    let fixed = fix_mojibake_cp1251(t.as_ref());
                    if !fixed.is_empty() {
                        info.title = Some(fixed);
                    }
                }
                if let Some(a) = tag.artist() {
                    let fixed = fix_mojibake_cp1251(a.as_ref());
                    if !fixed.is_empty() {
                        info.artist = Some(fixed);
                    }
                }
                if let Some(alb) = tag.album() {
                    let fixed = fix_mojibake_cp1251(alb.as_ref());
                    if !fixed.is_empty() {
                        info.album = Some(fixed);
                    }
                }
                if let Some(g) = tag.genre() {
                    let fixed = fix_mojibake_cp1251(g.as_ref());
                    if !fixed.is_empty() {
                        info.genre = Some(fixed);
                    }
                }

                let mut album_gain: Option<f32> = None;
                for item in tag.items() {
                    let ItemValue::Text(val) = item.value() else {
                        continue;
                    };
                    let key_name = match item.key() {
                        ItemKey::Unknown(k) => k.to_ascii_lowercase(),
                        other => format!("{other:?}").to_ascii_lowercase(),
                    };
                    if key_name.contains("replaygain_track_gain")
                        || key_name.contains("replaygaintrackgain")
                    {
                        if let Some(db) = parse_replay_gain_db(&val) {
                            info.replay_gain_db = Some(db);
                        }
                    } else if album_gain.is_none()
                        && (key_name.contains("replaygain_album_gain")
                            || key_name.contains("replaygainalbumgain"))
                    {
                        album_gain = parse_replay_gain_db(&val);
                    }
                }
                if info.replay_gain_db.is_none() {
                    info.replay_gain_db = album_gain;
                }

                if let Some(pic) = tag.pictures().first() {
                    if !pic.data().is_empty() && pic.data().len() <= 8 * 1024 * 1024 {
                        info.embedded_cover_bytes = Some(pic.data().to_vec());
                    }
                }
            }
        }
    }

    if info.duration_ms == 0 && file_size > 0 {
        let name = path.to_string_lossy();
        info.duration_ms = estimate_duration_ms(&name, file_size);
    }
    if info.bitrate_kbps == 0 && info.duration_ms >= 5_000 && file_size > 0 {
        // Fallback bitrate estimate in kbps = (bytes * 8) / ms
        info.bitrate_kbps = ((file_size.saturating_mul(8)) / info.duration_ms.max(1)) as u32;
    }
    info
}

/// Applies probed audio properties & CP1251-decoded ID3/Vorbis tags onto a `MusicTrack`.
pub fn apply_probe_to_track(track: &mut MusicTrack, info: &AudioFileProbeInfo) {
    if info.duration_ms > 0 {
        track.duration_ms = info.duration_ms;
    }
    if !info.audio_format.is_empty() {
        track.audio_format = info.audio_format.clone();
    } else if track.audio_format.is_empty() {
        track.audio_format = audio_extension(&track.file_name).to_ascii_uppercase();
    }
    if info.bitrate_kbps > 0 {
        track.bitrate_kbps = info.bitrate_kbps;
    }
    if info.sample_rate_hz > 0 {
        track.sample_rate_hz = info.sample_rate_hz;
    }
    if info.bit_depth > 0 {
        track.bit_depth = info.bit_depth;
    }
    if info.replay_gain_db.is_some() {
        track.replay_gain_db = info.replay_gain_db;
    }
    if let Some(ref t) = info.title {
        if track.title.is_empty() || track.title == "Без названия" || track.title.contains('_') {
            track.title = t.clone();
        }
    }
    if let Some(ref a) = info.artist {
        if track.artist.is_empty() || track.artist == "Неизвестный исполнитель" {
            track.artist = a.clone();
        }
    }
    if let Some(ref alb) = info.album {
        if track.album.trim().is_empty() {
            track.album = alb.clone();
        }
    }
}

/// Decodes raw embedded cover bytes (JPEG/PNG/WEBP) into downscaled RGBA8 pixels for Slint.
pub fn decode_cover_bytes_to_rgba(raw: &[u8], max_dim: u32) -> Option<(u32, u32, Vec<u8>)> {
    if raw.is_empty() || raw.len() > 8 * 1024 * 1024 {
        return None;
    }
    let img = image::load_from_memory(raw).ok()?;
    let resized = if img.width() > max_dim || img.height() > max_dim {
        img.resize(max_dim, max_dim, FilterType::Triangle)
    } else {
        img
    };
    let rgba = resized.to_rgba8();
    Some((rgba.width(), rgba.height(), rgba.into_raw()))
}

/// Extracts a pleasant ambient accent `(r, g, b)` from cover RGBA8 pixels.
/// Falls back to `(96, 205, 255)` (AsrX cyan-blue accent) when cover is monochrome or empty.
pub fn extract_dominant_ambient_rgb(rgba: &[u8]) -> (u8, u8, u8) {
    let mut sum_r = 0f64;
    let mut sum_g = 0f64;
    let mut sum_b = 0f64;
    let mut sum_w = 0f64;

    for px in rgba.chunks_exact(4) {
        if px[3] < 48 {
            continue;
        }
        let r = px[0] as f64;
        let g = px[1] as f64;
        let b = px[2] as f64;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let lum = (r + g + b) / 3.0;
        if lum < 18.0 || lum > 242.0 {
            continue;
        }
        let sat = if max > 1.0 { (max - min) / max } else { 0.0 };
        let weight = 0.25 + sat * 2.5;
        sum_r += r * weight;
        sum_g += g * weight;
        sum_b += b * weight;
        sum_w += weight;
    }

    if sum_w <= 0.1 {
        return (96, 205, 255);
    }
    let avg_r = (sum_r / sum_w).clamp(32.0, 235.0) as u8;
    let avg_g = (sum_g / sum_w).clamp(32.0, 235.0) as u8;
    let avg_b = (sum_b / sum_w).clamp(32.0, 235.0) as u8;
    (avg_r, avg_g, avg_b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixes_cp1251_mojibake_tags() {
        // "Кино" in CP1251 bytes: 0xCA, 0xE8, 0xED, 0xEE -> Latin-1 "Êèíî"
        let garbled: String = [0xCAu8, 0xE8, 0xED, 0xEE].iter().map(|&b| b as char).collect();
        assert_eq!(fix_mojibake_cp1251(&garbled), "Кино");
        assert_eq!(fix_mojibake_cp1251("Linkin Park"), "Linkin Park");
        assert_eq!(fix_mojibake_cp1251("Кино"), "Кино");
    }

    #[test]
    fn parses_replay_gain_strings() {
        assert_eq!(parse_replay_gain_db("-6.42 dB"), Some(-6.42));
        assert_eq!(parse_replay_gain_db("+2,5 dB"), Some(2.5));
        assert_eq!(parse_replay_gain_db("invalid"), None);
    }
}
