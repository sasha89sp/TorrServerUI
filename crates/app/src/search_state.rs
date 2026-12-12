use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use torrserver_core::{
    HistoryStore, SearchProviderFilter, SearchQualityFilter, SearchResult, SearchSort,
    TorrentMetadata,
};

pub struct SearchContext {
    pub raw_results: Mutex<Vec<SearchResult>>,
    pub quality_filter: Mutex<SearchQualityFilter>,
    pub provider_filter: Mutex<SearchProviderFilter>,
    pub sort_mode: Mutex<SearchSort>,
    pub rutracker_cookie: Mutex<String>,
    pub jacred_api_key: Mutex<String>,
    pub selected_id: Mutex<String>,
    pub preview_meta: Mutex<Option<TorrentMetadata>>,
    pub query_generation: AtomicU64,
}

impl Default for SearchContext {
    fn default() -> Self {
        Self {
            raw_results: Mutex::new(Vec::new()),
            quality_filter: Mutex::new(SearchQualityFilter::All),
            provider_filter: Mutex::new(SearchProviderFilter::All),
            sort_mode: Mutex::new(SearchSort::Seeds),
            rutracker_cookie: Mutex::new(String::new()),
            jacred_api_key: Mutex::new(String::new()),
            selected_id: Mutex::new(String::new()),
            preview_meta: Mutex::new(None),
            query_generation: AtomicU64::new(0),
        }
    }
}

impl SearchContext {
    pub fn bump_query_generation(&self) -> u64 {
        self.query_generation.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn query_generation(&self) -> u64 {
        self.query_generation.load(Ordering::Relaxed)
    }

    pub fn find_result(&self, id: &str) -> Option<SearchResult> {
        self.raw_results
            .lock()
            .ok()
            .and_then(|g| g.iter().find(|r| r.id == id).cloned())
    }

    pub fn current_selected_id(&self) -> String {
        self.selected_id
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn current_cookie(&self) -> String {
        self.rutracker_cookie
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn current_jacred_api_key(&self) -> String {
        self.jacred_api_key
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }
}

pub struct HistoryContext {
    pub store: Mutex<HistoryStore>,
    pub favorites_only: Mutex<bool>,
    pub filter_query: Mutex<String>,
}

impl HistoryContext {
    pub fn new(initial: HistoryStore) -> Self {
        Self {
            store: Mutex::new(initial),
            favorites_only: Mutex::new(false),
            filter_query: Mutex::new(String::new()),
        }
    }
}

pub fn index_to_quality_filter(idx: i32) -> SearchQualityFilter {
    match idx {
        1 => SearchQualityFilter::Uhd4K,
        2 => SearchQualityFilter::FullHd1080p,
        3 => SearchQualityFilter::Hdr,
        4 => SearchQualityFilter::Hevc,
        _ => SearchQualityFilter::All,
    }
}

pub fn index_to_provider_filter(idx: i32) -> SearchProviderFilter {
    match idx {
        1 => SearchProviderFilter::RuTor,
        2 => SearchProviderFilter::RuTracker,
        3 => SearchProviderFilter::JacRed,
        _ => SearchProviderFilter::All,
    }
}

pub fn index_to_search_sort(idx: i32) -> SearchSort {
    match idx {
        1 => SearchSort::Size,
        2 => SearchSort::Date,
        3 => SearchSort::Title,
        4 => SearchSort::RatingKp,
        5 => SearchSort::RatingImdb,
        _ => SearchSort::Seeds,
    }
}
