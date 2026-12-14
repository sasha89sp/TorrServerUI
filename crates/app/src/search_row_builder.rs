use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use torrserver_core::{
    clean_media_title, format_bytes, match_genre_filter_by_name, media_title_cache_key,
    HistoryStore, SearchGenreFilter, SearchPreviewScope, SearchResult,
};
use torrserver_infra::find_cached_card_thumb_path;
use torrserver_ui::slint::{ComponentHandle, Image, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, SearchResultRow, SearchState};

use crate::poster_sync::load_card_poster_cached;
use crate::search_bridge::push_search_results_to_ui;
use crate::search_state::{ensure_cached_genres_loaded_async, format_genre_filter_status_note};
use crate::viewmodel::AppController;

pub fn sanitize_search_id_key(id: &str) -> String {
    let s: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .take(48)
        .collect();
    if s.is_empty() {
        "search_item".to_string()
    } else {
        s
    }
}

/// Resolves the local cache key for a `SearchResult` respecting the user's `SearchPreviewScope`.
pub fn resolve_search_cache_key(
    posters_dir: &Path,
    item: &SearchResult,
    scope: SearchPreviewScope,
) -> String {
    let ih = item.infohash.trim().to_ascii_lowercase();
    if scope == SearchPreviewScope::SelectedOnly {
        return if !ih.is_empty() {
            ih
        } else {
            sanitize_search_id_key(&item.id)
        };
    }
    if !ih.is_empty() && find_cached_card_thumb_path(posters_dir, &ih).is_some() {
        return ih;
    }
    media_title_cache_key(&item.title)
}

/// Builds a Slint `ModelRc<SharedString>` of clean non-empty genre badges for overview panels.
pub fn genre_tags_model(genres: &[String]) -> ModelRc<SharedString> {
    let mut seen = HashSet::new();
    let tags: Vec<SharedString> = genres
        .iter()
        .flat_map(|raw| raw.split([',', '/', ';']))
        .map(str::trim)
        .filter(|g| !g.is_empty())
        .filter(|g| seen.insert(g.to_lowercase()))
        .take(8)
        .map(SharedString::from)
        .collect();
    ModelRc::new(VecModel::from(tags))
}

/// Applies a genre filter selected by clicking a genre badge (either preset chip or custom badge).
pub fn apply_genre_filter_by_name(
    ctrl: &Arc<AppController>,
    ui: &MainWindow,
    raw_name: &str,
) {
    let clean = raw_name.trim();
    if clean.is_empty() {
        return;
    }
    let ss = ui.global::<SearchState>();
    if let Some(preset) = match_genre_filter_by_name(clean) {
        if let Ok(mut g) = ctrl.search.genre_filter.lock() {
            *g = preset;
        }
        if let Ok(mut cg) = ctrl.search.custom_genre_filter.lock() {
            cg.clear();
        }
        ss.set_genre_filter(preset.as_index());
        ss.set_custom_genre_label(SharedString::from(""));
    } else {
        if let Ok(mut g) = ctrl.search.genre_filter.lock() {
            *g = SearchGenreFilter::All;
        }
        if let Ok(mut cg) = ctrl.search.custom_genre_filter.lock() {
            *cg = clean.to_string();
        }
        ss.set_genre_filter(0);
        ss.set_custom_genre_label(SharedString::from(clean));
    }
    ensure_cached_genres_loaded_async(ctrl, &ui.as_weak());
    push_search_results_to_ui(ctrl, ui);
}

/// Resets both preset and custom genre filters and restores the base status note if available.
pub fn clear_genre_filters_in_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    if let Ok(mut g) = ctrl.search.genre_filter.lock() {
        *g = SearchGenreFilter::All;
    }
    if let Ok(mut cg) = ctrl.search.custom_genre_filter.lock() {
        cg.clear();
    }
    let ss = ui.global::<SearchState>();
    ss.set_genre_filter(0);
    ss.set_custom_genre_label(SharedString::from(""));
    if let Some(base) = format_genre_filter_status_note(ctrl, SearchGenreFilter::All, "", 0, 0, 0) {
        ss.set_status_note(SharedString::from(base));
    }
}

/// Builds a `SearchResultRow` enriched with cached mini-poster, KP/IMDb ratings (cached or direct
/// from JacRed), and library membership flag respecting `SearchPreviewScope`.
pub fn build_search_result_row(
    ctrl: &Arc<AppController>,
    r: &SearchResult,
    history: &HistoryStore,
    live_hashes: &HashSet<String>,
) -> SearchResultRow {
    let quality = r
        .quality_tags
        .iter()
        .map(|t| t.label())
        .collect::<Vec<_>>()
        .join(" ");
    let ih = r.infohash.trim().to_ascii_lowercase();
    let fav_key = if !ih.is_empty() {
        ih.as_str()
    } else {
        r.id.as_str()
    };
    let in_library = !ih.is_empty() && live_hashes.contains(&ih);
    let posters_dir = &ctrl.storage.paths.posters_dir;
    let scope = ctrl
        .settings
        .lock()
        .map(|s| s.metadata.search_preview_scope)
        .unwrap_or_default();
    let title_key = media_title_cache_key(&r.title);
    let release_key = if !ih.is_empty() {
        ih.clone()
    } else {
        sanitize_search_id_key(&r.id)
    };

    let (has_poster, poster_image) = if scope == SearchPreviewScope::SelectedOnly {
        load_card_poster_cached(posters_dir, &release_key)
    } else {
        let by_hash = if !ih.is_empty() {
            load_card_poster_cached(posters_dir, &ih)
        } else {
            (false, Image::default())
        };
        if by_hash.0 {
            by_hash
        } else {
            load_card_poster_cached(posters_dir, &title_key)
        }
    };

    let (kp, imdb) = {
        let from_rel = ctrl.details.get_card_rating(&release_key);
        let (rk, ri) = if from_rel.0.is_some() || from_rel.1.is_some() {
            from_rel
        } else if scope != SearchPreviewScope::SelectedOnly {
            ctrl.details.get_card_rating(&title_key)
        } else {
            (None, None)
        };
        (rk.or(r.rating_kp), ri.or(r.rating_imdb))
    };

    let palette = (title_key
        .bytes()
        .fold(0u32, |acc, b| acc.wrapping_add(b as u32))
        % 6) as i32;
    let adv = torrserver_core::analyze_search_result(r);
    let size_text = if r.size_bytes > 0 {
        format_bytes(r.size_bytes)
    } else {
        "—".to_string()
    };
    let year_tag = clean_media_title(&r.title)
        .1
        .map(|y| y.to_string())
        .unwrap_or_default();

    SearchResultRow {
        id: SharedString::from(r.id.as_str()),
        infohash: SharedString::from(r.infohash.as_str()),
        title: SharedString::from(r.title.as_str()),
        provider: SharedString::from(r.provider.label()),
        quality_badge: SharedString::from(quality),
        size_text: SharedString::from(size_text),
        seeds_text: SharedString::from(format!("Сиды: {} / {}", r.seeds, r.leeches)),
        date_text: SharedString::from(r.published_label.as_str()),
        topic_url: SharedString::from(r.topic_url.as_str()),
        favorite: history.is_favorite(fav_key),
        poster_tag: SharedString::from(year_tag),
        poster_palette: palette,
        has_poster,
        poster_image,
        rating_kp: SharedString::from(kp.map(|v| format!("КП {v:.1}")).unwrap_or_default()),
        rating_imdb: SharedString::from(imdb.map(|v| format!("IMDb {v:.1}")).unwrap_or_default()),
        in_library,
        advice_badge: SharedString::from(adv.badge),
        advice_kind: adv.kind as i32,
        is_dead: adv.is_dead,
    }
}
