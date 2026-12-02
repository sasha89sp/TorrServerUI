use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

use crate::models::{PeerInfo, TorrentFile};

pub const SPEED_HISTORY_POINTS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetadataSource {
    TorrServerLampa,
    TrackerHtml,
    KinopoiskApi,
    TmdbApi,
    ItunesApi,
    TvMazeApi,
    ImdbJsonLd,
    WikidataRuWiki,
    FallbackTitle,
}

impl MetadataSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::TorrServerLampa => "TorrServer / Lampa",
            Self::TrackerHtml => "RuTracker / RuTor",
            Self::KinopoiskApi => "Kinopoisk API",
            Self::TmdbApi => "TMDB",
            Self::ItunesApi => "Apple / iTunes",
            Self::TvMazeApi => "TVMaze",
            Self::ImdbJsonLd => "IMDb",
            Self::WikidataRuWiki => "Wikidata + RuWiki",
            Self::FallbackTitle => "Title",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FrameItem {
    pub url: String,
    pub local_path: Option<String>,
    pub caption: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TorrentMetadata {
    pub hash: String,
    pub title: String,
    pub original_title: String,
    pub year: Option<u16>,
    pub rating_kp: Option<f32>,
    pub rating_imdb: Option<f32>,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub runtime_min: Option<u16>,
    pub synopsis: String,
    pub poster_url: Option<String>,
    pub poster_local_path: Option<String>,
    pub frames: Vec<FrameItem>,
    pub source: MetadataSource,
    pub tracker_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trailer_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kp_id: Option<u64>,
    pub fetched_at: i64,
}

impl TorrentMetadata {
    pub fn fallback(hash: &str, raw_title: &str, fetched_at: i64) -> Self {
        let (clean, year) = clean_media_title(raw_title);
        Self {
            hash: hash.to_ascii_lowercase(),
            title: if clean.is_empty() {
                raw_title.to_string()
            } else {
                clean
            },
            original_title: String::new(),
            year,
            rating_kp: None,
            rating_imdb: None,
            genres: Vec::new(),
            countries: Vec::new(),
            runtime_min: None,
            synopsis: String::new(),
            poster_url: None,
            poster_local_path: None,
            frames: Vec::new(),
            source: MetadataSource::FallbackTitle,
            tracker_url: None,
            trailer_url: None,
            kp_id: None,
            fetched_at,
        }
    }

    pub fn is_rich(&self) -> bool {
        self.poster_url.is_some()
            && !self.synopsis.trim().is_empty()
            && (self.rating_kp.is_some() || self.rating_imdb.is_some())
    }
}

/// Builds a guaranteed YouTube trailer search URL when no direct trailer video URL was returned.
pub fn build_youtube_trailer_search_url(title: &str, year: Option<u16>) -> String {
    let (clean, extracted_year) = clean_media_title(title);
    let base = if clean.trim().is_empty() {
        title.trim().to_string()
    } else {
        clean
    };
    let y = year.or(extracted_year);
    let query = match y {
        Some(yr) => format!("{base} {yr} трейлер русский"),
        None => format!("{base} трейлер русский"),
    };
    format!(
        "https://www.youtube.com/results?search_query={}",
        crate::torrents_logic::percent_encode_basic(&query)
    )
}

/// Deterministic, filesystem-safe cache key (`s_<16hex>`) based on cleaned media title + year,
/// allowing multiple search results for the same movie/series to share one cached poster & ratings.
pub fn media_title_cache_key(raw_title: &str) -> String {
    let (variants, year) = split_media_title_variants(raw_title);
    let primary = variants
        .first()
        .map(String::as_str)
        .unwrap_or(raw_title)
        .trim()
        .to_lowercase();
    let normalized: String = primary
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let key_src = match year {
        Some(y) => format!("{normalized}|{y}"),
        None => normalized,
    };
    let mut h: u64 = 0xcbf29ce484222325;
    for b in key_src.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("s_{h:016x}")
}

#[derive(Debug, Clone, Default)]
pub struct TorrentDetailsData {
    pub hash: String,
    pub title: String,
    pub files: Vec<TorrentFile>,
    pub peers: Vec<PeerInfo>,
    pub poster_hint: String,
    pub data_json_hint: String,
    pub tracker_url_hint: String,
    pub down_speed_bps: u64,
    pub up_speed_bps: u64,
    pub connected_seeders: u32,
    pub active_peers: u32,
    pub total_peers: u32,
}

/// 16-point rolling speed history buffer for the live Peers tab graph.
#[derive(Debug, Clone)]
pub struct SpeedHistory {
    samples: VecDeque<u64>,
}

impl Default for SpeedHistory {
    fn default() -> Self {
        let mut samples = VecDeque::with_capacity(SPEED_HISTORY_POINTS);
        for _ in 0..SPEED_HISTORY_POINTS {
            samples.push_back(0);
        }
        Self { samples }
    }
}

impl SpeedHistory {
    pub fn clear(&mut self) {
        self.samples.clear();
        for _ in 0..SPEED_HISTORY_POINTS {
            self.samples.push_back(0);
        }
    }

    pub fn push(&mut self, bps: u64) {
        if self.samples.len() >= SPEED_HISTORY_POINTS {
            self.samples.pop_front();
        }
        self.samples.push_back(bps);
    }

    pub fn peak_bps(&self) -> u64 {
        self.samples.iter().copied().max().unwrap_or(0)
    }

    pub fn normalized_points(&self) -> Vec<(f32, u64)> {
        let peak = self.peak_bps().max(1);
        self.samples
            .iter()
            .copied()
            .map(|bps| {
                let ratio = if bps == 0 {
                    0.06
                } else {
                    ((bps as f32) / (peak as f32)).clamp(0.10, 1.0)
                };
                (ratio, bps)
            })
            .collect()
    }
}

/// Normalizes a torrent title into `(clean_title, optional_year)` for metadata API queries.
pub fn clean_media_title(raw: &str) -> (String, Option<u16>) {
    let mut s = raw
        .replace('.', " ")
        .replace('_', " ")
        .replace('|', " ");

    let year = extract_release_year(&s);

    // Strip bracketed release metadata [...]
    while let (Some(start), Some(end)) = (s.find('['), s.find(']')) {
        if end > start {
            s.replace_range(start..=end, " ");
        } else {
            break;
        }
    }

    // Strip parenthesized season/episode info like "(0-3 сезоны: 1-56 серии...)" or "(Сезон 1)"
    s = strip_season_parentheses(&s);

    // Truncate at common release quality/codec/series markers
    let stop_tokens = [
        "2160P", "1080P", "720P", "480P", "4K", "UHD", "HDR", "BDREMUX", "REMUX", "BLURAY",
        "BDRIP", "WEB-DL", "WEBDL", "WEBRIP", "HDTV", "HEVC", "X265", "H265", "X264", "H264",
        "AV1", "DOLBY", "S01", "S02", "S03", "S04", "S05", "SEASON", "SEASONS", "EPISODE",
        "СЕЗОН", "СЕЗОНЫ", "СЕЗОНОВ", "СЕЗОНА", "СЕРИИ", "СЕРИЙ", "СЕРИЯ", "ВЫПУСК",
    ];

    let mut kept_words = Vec::new();
    let tokens: Vec<&str> = s.split_whitespace().collect();
    for (idx, token) in tokens.iter().enumerate() {
        let stripped = token.trim_matches(|c: char| matches!(c, '(' | ')' | '-' | '/' | ',' | ':'));
        if stripped.is_empty() {
            continue;
        }
        let upper = stripped.to_uppercase();
        if stop_tokens.iter().any(|stop| upper == *stop || upper.starts_with(stop)) {
            break;
        }
        // Stop on range tokens like "0-3", "1-16", "1-56" when followed by series words or after title words
        if !kept_words.is_empty() && is_numeric_range_token(stripped) {
            if let Some(next_tok) = tokens.get(idx + 1) {
                let nu = next_tok
                    .trim_matches(|c: char| matches!(c, '(' | ')' | '-' | '/' | ',' | ':'))
                    .to_uppercase();
                if nu.starts_with("СЕЗОН")
                    || nu.starts_with("СЕРИ")
                    || nu.starts_with("SEASON")
                    || nu.starts_with("ИЗ")
                {
                    break;
                }
            }
        }
        if let Some(y) = year {
            if stripped == y.to_string() && !kept_words.is_empty() {
                break;
            }
        }
        kept_words.push(stripped.to_string());
        if kept_words.len() >= 10 {
            break;
        }
    }

    let cleaned = kept_words.join(" ").trim().to_string();
    (cleaned, year)
}

fn is_numeric_range_token(s: &str) -> bool {
    let Some((a, b)) = s.split_once('-') else {
        return false;
    };
    !a.is_empty()
        && !b.is_empty()
        && a.chars().all(|c| c.is_ascii_digit())
        && b.chars().all(|c| c.is_ascii_digit())
}

fn strip_season_parentheses(input: &str) -> String {
    let mut out = input.to_string();
    let mut search_from = 0usize;
    while let Some(rel_start) = out[search_from..].find('(') {
        let start = search_from + rel_start;
        let end = out[start..]
            .find(')')
            .map(|e| start + e)
            .unwrap_or(out.len().saturating_sub(1));
        let inner = out[start..=end].to_uppercase();
        let is_series_paren = inner.contains("СЕЗОН")
            || inner.contains("СЕРИ")
            || inner.contains("SEASON")
            || inner.contains("EPISODE")
            || inner.contains("БОРИС")
            || inner.contains("WEB-DL");
        if is_series_paren && start > 0 {
            out.truncate(start);
            break;
        }
        search_from = end.saturating_add(1);
        if search_from >= out.len() {
            break;
        }
    }
    out
}

/// Returns true for real HTTP(S) or embedded `data:image/` poster URLs, rejecting known placeholders
/// such as `tsrvwc.ru/no-poster.jpg`.
pub fn is_valid_poster_url(raw: &str) -> bool {
    let t = raw.trim();
    if t.is_empty() {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("data:image/") && lower.contains(";base64,") {
        return t.len() <= 512 * 1024;
    }
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return false;
    }
    !lower.contains("no-poster")
        && !lower.contains("noposter")
        && !lower.contains("no_poster")
        && !lower.contains("placeholder")
}

/// Splits dual-language torrent titles like `"Плетёный муж / Wicker (2026) WEB-DL 1080p от New-Team"`
/// into clean individual query variants (`["Wicker", "Плетёный муж"]`) plus the extracted year.
/// Latin/English variants are ordered first for international APIs (IMDb/TVMaze) while preserving Cyrillic variants.
pub fn split_media_title_variants(raw: &str) -> (Vec<String>, Option<u16>) {
    let year = extract_release_year(raw);
    let mut pre = raw.to_string();
    while let (Some(start), Some(end)) = (pre.find('['), pre.find(']')) {
        if end > start {
            pre.replace_range(start..=end, " ");
        } else {
            break;
        }
    }
    // Truncate at release group markers or year parenthesis before splitting on `/`
    if let Some(pos) = pre.find(" от ") {
        pre.truncate(pos);
    }
    if let Some(pos) = pre.find('|') {
        pre.truncate(pos);
    }
    if let Some(y) = year {
        let y_paren = format!("({y}");
        if let Some(pos) = pre.find(&y_paren) {
            pre.truncate(pos);
        }
    }
    pre = strip_season_parentheses(&pre);

    let mut latin = Vec::new();
    let mut cyrillic = Vec::new();
    for segment in pre.split('/') {
        let (clean, _) = clean_media_title(segment);
        let trimmed = clean.trim();
        if trimmed.len() < 2 {
            continue;
        }
        let has_cyr = trimmed.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
        let target = if has_cyr { &mut cyrillic } else { &mut latin };
        if !target.iter().any(|x: &String| x.eq_ignore_ascii_case(trimmed)) {
            target.push(trimmed.to_string());
        }
    }

    let mut out = Vec::new();
    out.extend(latin);
    out.extend(cyrillic);
    if out.is_empty() {
        let (fallback, _) = clean_media_title(raw);
        if !fallback.is_empty() {
            out.push(fallback);
        }
    }
    (out, year)
}

fn extract_release_year(text: &str) -> Option<u16> {
    for token in text.split(|c: char| !c.is_ascii_digit()) {
        if token.len() == 4 {
            if let Ok(num) = token.parse::<u16>() {
                if (1920..=2035).contains(&num) {
                    return Some(num);
                }
            }
        }
    }
    None
}

/// Detects concise video/audio codec badge for an individual torrent file path.
pub fn detect_file_codec(path: &str) -> String {
    let upper = path.to_uppercase();
    let mut parts = Vec::new();

    if upper.contains("2160P") || upper.contains("4K") || upper.contains("UHD") {
        parts.push("4K");
    } else if upper.contains("1080P") {
        parts.push("1080p");
    } else if upper.contains("720P") {
        parts.push("720p");
    }

    if upper.contains("AV1") {
        parts.push("AV1");
    } else if upper.contains("HEVC") || upper.contains("H.265") || upper.contains("X265") {
        parts.push("HEVC");
    } else if upper.contains("H.264") || upper.contains("X264") || upper.contains("AVC") {
        parts.push("H.264");
    }

    if upper.contains("HDR") {
        parts.push("HDR");
    }
    if upper.contains("ATMOS") {
        parts.push("Atmos");
    } else if upper.contains("DTS") {
        parts.push("DTS");
    }

    if parts.is_empty() {
        path.rsplit('.')
            .next()
            .map(|ext| ext.to_uppercase())
            .filter(|ext| ext.len() <= 5)
            .unwrap_or_else(|| "FILE".to_string())
    } else {
        parts.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_release_title_and_extracts_year() {
        let (title, year) =
            clean_media_title("Dune.Part.Two.2024.2160p.WEB-DL.HDR.HEVC.[RuTor].mkv");
        assert_eq!(title, "Dune Part Two");
        assert_eq!(year, Some(2024));
    }

    #[test]
    fn maintains_16_point_speed_history() {
        let mut hist = SpeedHistory::default();
        for i in 1..=20 {
            hist.push(i * 1024);
        }
        let pts = hist.normalized_points();
        assert_eq!(pts.len(), 16);
        assert_eq!(hist.peak_bps(), 20 * 1024);
        assert!((pts.last().unwrap().0 - 1.0).abs() < 0.01);
    }

    #[test]
    fn detects_codec_badges_per_file() {
        assert_eq!(
            detect_file_codec("Season 1/Episode.01.2160p.HEVC.HDR.Atmos.mkv"),
            "4K HEVC HDR Atmos"
        );
        assert_eq!(detect_file_codec("subs/en.srt"), "SRT");
    }
}
