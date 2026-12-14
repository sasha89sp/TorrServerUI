use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use torrserver_core::{
    media_title_cache_key, HistoryStore, SearchGenreFilter, SearchKindFilter,
    SearchProviderFilter, SearchQualityFilter, SearchResult, SearchSort, TorrentMetadata,
};
use torrserver_infra::load_cached_genres_map;
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::search_bridge::push_search_results_to_ui;
use crate::search_preview_bridge::resolve_search_cache_key;
use crate::viewmodel::AppController;

pub struct SearchContext {
    pub raw_results: Mutex<Vec<SearchResult>>,
    pub quality_filter: Mutex<SearchQualityFilter>,
    pub genre_filter: Mutex<SearchGenreFilter>,
    pub custom_genre_filter: Mutex<String>,
    pub kind_filter: Mutex<SearchKindFilter>,
    pub video_only: AtomicBool,
    pub provider_filter: Mutex<SearchProviderFilter>,
    pub sort_mode: Mutex<SearchSort>,
    pub cached_genres: Mutex<HashMap<String, Vec<String>>>,
    pub genres_loaded: AtomicBool,
    pub genres_enriching: AtomicBool,
    pub base_status_note: Mutex<String>,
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
            genre_filter: Mutex::new(SearchGenreFilter::All),
            custom_genre_filter: Mutex::new(String::new()),
            kind_filter: Mutex::new(SearchKindFilter::All),
            video_only: AtomicBool::new(false),
            provider_filter: Mutex::new(SearchProviderFilter::All),
            sort_mode: Mutex::new(SearchSort::Seeds),
            cached_genres: Mutex::new(HashMap::new()),
            genres_loaded: AtomicBool::new(false),
            genres_enriching: AtomicBool::new(false),
            base_status_note: Mutex::new(String::new()),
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

    pub fn cache_genres(&self, key: &str, genres: &[String]) {
        if key.trim().is_empty() || genres.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.cached_genres.lock() {
            guard.insert(key.trim().to_ascii_lowercase(), genres.to_vec());
        }
    }

    pub fn has_cached_genres(&self, key: &str) -> bool {
        let norm = key.trim().to_ascii_lowercase();
        !norm.is_empty()
            && self
                .cached_genres
                .lock()
                .map(|g| g.contains_key(&norm))
                .unwrap_or(false)
    }
}

pub fn ensure_cached_genres_loaded_async(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    if ctrl.search.genres_loaded.swap(true, Ordering::Relaxed) {
        return;
    }
    let dir = ctrl.storage.paths.posters_dir.clone();
    let c = Arc::clone(ctrl);
    let w = weak.clone();
    ctrl.runtime.spawn_blocking(move || {
        let map = load_cached_genres_map(&dir);
        if map.is_empty() {
            return;
        }
        if let Ok(mut guard) = c.search.cached_genres.lock() {
            for (k, v) in map {
                guard.entry(k).or_insert(v);
            }
        }
        let active_genre = c
            .search
            .genre_filter
            .lock()
            .map(|g| *g)
            .unwrap_or(SearchGenreFilter::All);
        let has_custom = c
            .search
            .custom_genre_filter
            .lock()
            .map(|g| !g.trim().is_empty())
            .unwrap_or(false);
        if active_genre != SearchGenreFilter::All || has_custom {
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w.upgrade() {
                    push_search_results_to_ui(&c, &win);
                }
            });
        }
    });
}

pub fn build_results_genre_map(
    ctrl: &AppController,
    raw: &[SearchResult],
    scope: torrserver_core::SearchPreviewScope,
) -> HashMap<String, Vec<String>> {
    let mut out = HashMap::new();
    let Ok(cached) = ctrl.search.cached_genres.lock() else {
        return out;
    };
    if cached.is_empty() {
        return out;
    }
    let posters_dir = &ctrl.storage.paths.posters_dir;
    for r in raw {
        let ih = r.infohash.trim().to_ascii_lowercase();
        let found = (!ih.is_empty())
            .then(|| cached.get(&ih))
            .flatten()
            .or_else(|| cached.get(&resolve_search_cache_key(posters_dir, r, scope)))
            .or_else(|| cached.get(&media_title_cache_key(&r.title)));
        if let Some(genres) = found {
            out.insert(r.id.to_ascii_lowercase(), genres.clone());
        }
    }
    out
}

pub fn format_genre_filter_status_note(
    ctrl: &AppController,
    g_filter: SearchGenreFilter,
    custom_genre: &str,
    matched: usize,
    enriched: usize,
    total: usize,
) -> Option<String> {
    let custom = custom_genre.trim();
    if g_filter == SearchGenreFilter::All && custom.is_empty() {
        return ctrl
            .search
            .base_status_note
            .lock()
            .ok()
            .map(|g| g.clone())
            .filter(|s| !s.is_empty());
    }
    let label = if !custom.is_empty() {
        custom
    } else {
        g_filter.label()
    };
    let enriching = ctrl.search.genres_enriching.load(Ordering::Relaxed);
    if enriching {
        Some(format!(
            "Жанр «{label}»: {matched} разд. • жанры загружены для {enriched}/{total} (обогащение...)"
        ))
    } else {
        Some(format!(
            "Жанр «{label}»: {matched} разд. • жанры определены у {enriched}/{total}"
        ))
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

pub fn index_to_genre_filter(idx: i32) -> SearchGenreFilter {
    SearchGenreFilter::from_index(idx)
}

pub fn index_to_provider_filter(idx: i32) -> SearchProviderFilter {
    match idx {
        1 => SearchProviderFilter::RuTor,
        2 => SearchProviderFilter::RuTracker,
        3 => SearchProviderFilter::JacRed,
        _ => SearchProviderFilter::All,
    }
}

pub fn index_to_kind_filter(idx: i32) -> SearchKindFilter {
    SearchKindFilter::from_index(idx)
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
