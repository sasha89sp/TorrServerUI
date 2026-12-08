use serde::{Deserialize, Serialize};

/// Controls how poster, ratings, and frames are loaded from Search results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchPreviewScope {
    /// Fetch and share metadata by cleaned film/series title across all matching rows.
    AllMatching,
    /// Fetch and store metadata strictly per selected release (`infohash` / item id).
    SelectedOnly,
    /// Automatically resolve posters and ratings in the background across the whole search result list.
    EntireQuery,
}

impl Default for SearchPreviewScope {
    fn default() -> Self {
        Self::AllMatching
    }
}

impl SearchPreviewScope {
    pub fn as_index(self) -> i32 {
        match self {
            Self::AllMatching => 0,
            Self::SelectedOnly => 1,
            Self::EntireQuery => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::SelectedOnly,
            2 => Self::EntireQuery,
            _ => Self::AllMatching,
        }
    }
}

/// Persistent user configuration for the hybrid metadata, poster, ratings, and trailer pipeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MetadataSettings {
    /// Background resolution of missing posters, descriptions, and ratings.
    pub auto_fetch: bool,
    /// Push resolved HTTP posters & compact Lampa JSON back to TorrServer MatriX for LAN clients.
    pub sync_posters_to_matrix: bool,
    /// Prefer Russian-language sources (RuWiki, iTunes RU) first for Cyrillic-only titles.
    pub prefer_ru_for_cyrillic: bool,
    /// Search result preview / poster loading scope.
    pub search_preview_scope: SearchPreviewScope,

    // Individual providers in the metadata cascade
    pub enable_tracker_html: bool,
    pub enable_kp_api: bool,
    pub enable_tmdb_api: bool,
    pub enable_kp_xml_rating: bool,
    pub enable_ruwiki: bool,
    pub enable_itunes: bool,
    pub enable_imdb: bool,
    pub enable_tvmaze: bool,

    // UI display preferences
    pub show_ratings_overview: bool,
    pub show_ratings_cards: bool,
    pub show_trailer_button: bool,

    // RAM & disk cache economy (enabled by default)
    /// Skip downloading backdrop/still frame images automatically (can still be loaded on demand).
    pub skip_frames: bool,
    /// Immediately re-encode posters into compact 180x260 JPEG (~15 KB) and discard heavy originals.
    pub compact_posters_only: bool,
}

impl Default for MetadataSettings {
    fn default() -> Self {
        Self {
            auto_fetch: true,
            sync_posters_to_matrix: true,
            prefer_ru_for_cyrillic: true,
            search_preview_scope: SearchPreviewScope::AllMatching,
            enable_tracker_html: true,
            enable_kp_api: true,
            enable_tmdb_api: true,
            enable_kp_xml_rating: true,
            enable_ruwiki: true,
            enable_itunes: true,
            enable_imdb: true,
            enable_tvmaze: true,
            show_ratings_overview: true,
            show_ratings_cards: true,
            show_trailer_button: true,
            skip_frames: true,
            compact_posters_only: true,
        }
    }
}

impl MetadataSettings {
    /// Toggles a boolean option by stable UI index (used by Settings -> Metadata checkboxes).
    pub fn toggle_by_index(&mut self, idx: i32) {
        match idx {
            0 => self.auto_fetch = !self.auto_fetch,
            1 => self.sync_posters_to_matrix = !self.sync_posters_to_matrix,
            2 => self.prefer_ru_for_cyrillic = !self.prefer_ru_for_cyrillic,
            3 => self.enable_tracker_html = !self.enable_tracker_html,
            4 => self.enable_kp_api = !self.enable_kp_api,
            5 => self.enable_tmdb_api = !self.enable_tmdb_api,
            6 => self.enable_kp_xml_rating = !self.enable_kp_xml_rating,
            7 => self.enable_ruwiki = !self.enable_ruwiki,
            8 => self.enable_itunes = !self.enable_itunes,
            9 => self.enable_imdb = !self.enable_imdb,
            10 => self.enable_tvmaze = !self.enable_tvmaze,
            11 => self.show_ratings_overview = !self.show_ratings_overview,
            12 => self.show_ratings_cards = !self.show_ratings_cards,
            13 => self.show_trailer_button = !self.show_trailer_button,
            14 => self.skip_frames = !self.skip_frames,
            15 => self.compact_posters_only = !self.compact_posters_only,
            _ => {}
        }
    }
}
