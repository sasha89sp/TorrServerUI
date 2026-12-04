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
    KinopoiskDirect,
    TmdbApi,
    CinemetaApi,
    ItunesApi,
    TvMazeApi,
    ImdbJsonLd,
    WikidataRuWiki,
    JacRedMeta,
    FallbackTitle,
}

impl MetadataSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::TorrServerLampa => "TorrServer / Lampa",
            Self::TrackerHtml => "RuTracker / RuTor",
            Self::KinopoiskApi => "Kinopoisk API",
            Self::KinopoiskDirect => "Kinopoisk",
            Self::TmdbApi => "TMDB",
            Self::CinemetaApi => "Cinemeta",
            Self::ItunesApi => "Apple / iTunes",
            Self::TvMazeApi => "TVMaze",
            Self::ImdbJsonLd => "IMDb",
            Self::WikidataRuWiki => "Wikidata + RuWiki",
            Self::JacRedMeta => "JacRed",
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

#[derive(Debug, Clone)]
pub struct SpeedHistory {
    samples: VecDeque<u64>,
}

impl Default for SpeedHistory {
    fn default() -> Self {
        Self {
            samples: VecDeque::from(vec![0u64; SPEED_HISTORY_POINTS]),
        }
    }
}

impl SpeedHistory {
    pub fn push(&mut self, bps: u64) {
        if self.samples.len() >= SPEED_HISTORY_POINTS {
            self.samples.pop_front();
        }
        self.samples.push_back(bps);
    }

    pub fn clear(&mut self) {
        self.samples.clear();
        self.samples.resize(SPEED_HISTORY_POINTS, 0);
    }

    pub fn peak_bps(&self) -> u64 {
        self.samples.iter().copied().max().unwrap_or(0)
    }

    /// Returns `(normalized_height_0_to_1, raw_bps)` pairs padded to `SPEED_HISTORY_POINTS`.
    pub fn normalized_points(&self) -> Vec<(f32, u64)> {
        let peak = self.peak_bps().max(1);
        let mut out = Vec::with_capacity(SPEED_HISTORY_POINTS);
        let pad = SPEED_HISTORY_POINTS.saturating_sub(self.samples.len());
        for _ in 0..pad {
            out.push((0.0, 0));
        }
        for &bps in &self.samples {
            let ratio = if bps == 0 {
                0.0
            } else {
                (bps as f32 / peak as f32).clamp(0.06, 1.0)
            };
            out.push((ratio, bps));
        }
        out
    }
}

pub use crate::title_clean::{
    clean_media_title, detect_file_codec, is_valid_poster_url, media_title_cache_key,
    normalize_yo, split_media_title_variants,
};

#[cfg(test)]
mod tests {
    use super::*;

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
}
