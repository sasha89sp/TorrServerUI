use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use torrserver_core::{
    build_youtube_trailer_search_url, format_bytes, media_title_cache_key, HistoryStore,
    SearchResult, TorrentDetailsData, TorrentMetadata,
};
use torrserver_infra::{
    find_cached_card_thumb_path, resolve_metadata_with_options, MetadataResolveOptions,
};
use torrserver_platform::open_url_in_browser;
use torrserver_ui::slint::{self, ComponentHandle, Image, ModelRc, SharedString, VecModel};
use torrserver_ui::{DetailsState, FrameThumbRow, MainWindow, SearchResultRow, SearchState};

use crate::details_ui::load_slint_image_capped;
use crate::poster_sync::{evict_card_poster_cache, load_card_poster_cached};
use crate::search_bridge::push_search_results_to_ui;
use crate::viewmodel::AppController;
use crate::vpn_bridge::resolve_active_vpn_socks5h;

/// Resolves the best local cache key for a SearchResult (Variant B):
/// prefers an already-cached `infohash` thumbnail if present, otherwise uses the shared
/// normalized `media_title_cache_key(&title)` so all releases of the same movie share 1 fetch.
pub fn resolve_search_cache_key(posters_dir: &Path, item: &SearchResult) -> String {
    let ih = item.infohash.trim().to_ascii_lowercase();
    if !ih.is_empty() && find_cached_card_thumb_path(posters_dir, &ih).is_some() {
        return ih;
    }
    media_title_cache_key(&item.title)
}

/// Builds a `SearchResultRow` enriched with zero-network Variant B cached mini-poster,
/// cached KP/IMDb ratings, and library membership flag.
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
    let title_key = media_title_cache_key(&r.title);

    let (has_poster, poster_image) = if !ih.is_empty() {
        let by_hash = load_card_poster_cached(posters_dir, &ih);
        if by_hash.0 {
            by_hash
        } else {
            load_card_poster_cached(posters_dir, &title_key)
        }
    } else {
        load_card_poster_cached(posters_dir, &title_key)
    };

    let (kp, imdb) = {
        let from_hash = if !ih.is_empty() {
            ctrl.details.get_card_rating(&ih)
        } else {
            (None, None)
        };
        if from_hash.0.is_some() || from_hash.1.is_some() {
            from_hash
        } else {
            ctrl.details.get_card_rating(&title_key)
        }
    };

    let palette = (title_key
        .bytes()
        .fold(0u32, |acc, b| acc.wrapping_add(b as u32))
        % 6) as i32;

    SearchResultRow {
        id: SharedString::from(r.id.as_str()),
        infohash: SharedString::from(r.infohash.as_str()),
        title: SharedString::from(r.title.as_str()),
        provider: SharedString::from(r.provider.label()),
        quality_badge: SharedString::from(quality),
        size_text: SharedString::from(if r.size_bytes > 0 {
            format_bytes(r.size_bytes)
        } else {
            "—".to_string()
        }),
        seeds_text: SharedString::from(format!("▲ {} / {}", r.seeds, r.leeches)),
        date_text: SharedString::from(r.published_label.as_str()),
        topic_url: SharedString::from(r.topic_url.as_str()),
        favorite: history.is_favorite(fav_key),
        poster_tag: SharedString::from(""),
        poster_palette: palette,
        has_poster,
        poster_image,
        rating_kp: SharedString::from(kp.map(|v| format!("КП {v:.1}")).unwrap_or_default()),
        rating_imdb: SharedString::from(imdb.map(|v| format!("IMDb {v:.1}")).unwrap_or_default()),
        in_library,
    }
}

pub fn wire_search_preview_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ss = ui.global::<SearchState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_toggle_inspector(move || {
            let mut next = true;
            c.mutate_settings(|s| {
                s.search.show_search_inspector = !s.search.show_search_inspector;
                next = s.search.show_search_inspector;
            });
            if let Some(win) = w.upgrade() {
                win.global::<SearchState>().set_show_inspector(next);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_select_result(move |id| {
            load_search_preview_action(&c, w.clone(), id.to_string(), false);
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_refresh_selected_preview(move || {
            let cur = c.search.current_selected_id();
            if !cur.is_empty() {
                load_search_preview_action(&c, w.clone(), cur, true);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        ss.on_open_preview_trailer(move |url| {
            let u = url.trim().to_string();
            if u.starts_with("http://") || u.starts_with("https://") {
                let logger = c.logger.clone();
                c.runtime.spawn_blocking(move || {
                    if let Err(err) = open_url_in_browser(&u) {
                        logger.warn(format!("Failed to open search trailer URL: {err}"));
                    }
                });
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_open_preview_lightbox(move |idx| {
            let target = idx.max(0) as usize;
            let meta_opt = c.search.preview_meta.lock().ok().and_then(|g| g.clone());
            let Some(meta) = meta_opt else {
                return;
            };
            let Some(frame) = meta.frames.get(target).cloned() else {
                return;
            };
            // Sync into DetailsContext so Lightbox prev/next arrows also work seamlessly
            if let Ok(mut g) = c.details.metadata.lock() {
                *g = Some(meta);
            }
            if let Ok(mut g) = c.details.lightbox_index.lock() {
                *g = target;
            }
            if let Some(win) = w.upgrade() {
                let ds = win.global::<DetailsState>();
                ds.set_lightbox_caption(SharedString::from(frame.caption.as_str()));
                match frame
                    .local_path
                    .as_deref()
                    .and_then(|p| load_slint_image_capped(p, 1280, 720))
                {
                    Some(img) => {
                        ds.set_lightbox_image(img);
                        ds.set_lightbox_has_image(true);
                    }
                    None => {
                        ds.set_lightbox_image(Image::default());
                        ds.set_lightbox_has_image(false);
                    }
                }
                ds.set_lightbox_open(true);
            }
        });
    }
}

pub fn load_search_preview_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    result_id: String,
    force_refresh: bool,
) {
    let Some(item) = ctrl.search.find_result(&result_id) else {
        return;
    };
    if let Ok(mut g) = ctrl.search.selected_id.lock() {
        *g = result_id.clone();
    }

    let ih = item.infohash.trim().to_ascii_lowercase();
    let in_library = !ih.is_empty() && ctrl.engine.find_torrent(&ih).is_some();
    let is_fav = ctrl
        .history
        .store
        .lock()
        .map(|h| h.is_favorite(if !ih.is_empty() { &ih } else { &item.id }))
        .unwrap_or(false);
    let quality = item
        .quality_tags
        .iter()
        .map(|t| t.label())
        .collect::<Vec<_>>()
        .join(" ");
    let size_text = if item.size_bytes > 0 {
        format_bytes(item.size_bytes)
    } else {
        "—".to_string()
    };
    let seeds_text = format!("▲ {} / {}", item.seeds, item.leeches);

    {
        let w_init = weak.clone();
        let id_ui = result_id.clone();
        let title_ui = item.title.clone();
        let prov_ui = item.provider.label().to_string();
        let qual_ui = quality.clone();
        let size_ui = size_text.clone();
        let seeds_ui = seeds_text.clone();
        let date_ui = item.published_label.clone();
        let topic_ui = item.topic_url.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_init.upgrade() {
                let ss = win.global::<SearchState>();
                ss.set_selected_id(SharedString::from(id_ui));
                ss.set_selected_title(SharedString::from(title_ui));
                ss.set_selected_provider(SharedString::from(prov_ui));
                ss.set_selected_quality(SharedString::from(qual_ui));
                ss.set_selected_size(SharedString::from(size_ui));
                ss.set_selected_seeds(SharedString::from(seeds_ui));
                ss.set_selected_date(SharedString::from(date_ui));
                ss.set_selected_topic_url(SharedString::from(topic_ui));
                ss.set_selected_favorite(is_fav);
                ss.set_selected_in_library(in_library);
                ss.set_preview_loading(true);
            }
        });
    }

    let c_bg = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let cache_key = resolve_search_cache_key(&c_bg.storage.paths.posters_dir, &item);
        let kp_key = c_bg
            .details
            .kinopoisk_api_key
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let tmdb_key = c_bg
            .details
            .tmdb_api_key
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let meta_cfg = c_bg
            .settings
            .lock()
            .map(|s| s.metadata.clone())
            .unwrap_or_default();
        let vpn_proxy = resolve_active_vpn_socks5h(&c_bg);

        let details = TorrentDetailsData {
            hash: cache_key.clone(),
            title: item.title.clone(),
            tracker_url_hint: item.topic_url.clone(),
            ..Default::default()
        };

        let meta = resolve_metadata_with_options(
            &cache_key,
            &item.title,
            &details,
            &c_bg.storage.paths.posters_dir,
            MetadataResolveOptions {
                kinopoisk_api_key: &kp_key,
                tmdb_api_key: &tmdb_key,
                settings: &meta_cfg,
                read_only: c_bg.storage.read_only,
                force_refresh,
                vpn_socks5h_proxy: vpn_proxy.as_deref(),
            },
        )
        .await;

        c_bg.details
            .set_card_rating(&cache_key, meta.rating_kp, meta.rating_imdb);
        if !ih.is_empty() {
            c_bg.details
                .set_card_rating(&ih, meta.rating_kp, meta.rating_imdb);
        }

        if c_bg.search.current_selected_id() != result_id {
            return;
        }
        if let Ok(mut pm) = c_bg.search.preview_meta.lock() {
            *pm = Some(meta.clone());
        }

        let c_ui = Arc::clone(&c_bg);
        let w_ui = weak.clone();
        let key_evict = cache_key.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if force_refresh {
                evict_card_poster_cache(&key_evict);
            }
            if let Some(win) = w_ui.upgrade() {
                push_search_preview_to_ui(&win, &meta);
                push_search_results_to_ui(&c_ui, &win);
            }
        });
    });
}

fn push_search_preview_to_ui(ui: &MainWindow, meta: &TorrentMetadata) {
    let ss = ui.global::<SearchState>();
    ss.set_preview_loading(false);
    ss.set_preview_title(SharedString::from(meta.title.as_str()));
    ss.set_preview_year(SharedString::from(
        meta.year.map(|y| y.to_string()).unwrap_or_default(),
    ));

    let mut sub_parts = Vec::new();
    let orig = meta.original_title.trim();
    if !orig.is_empty() && !orig.eq_ignore_ascii_case(meta.title.trim()) {
        sub_parts.push(orig.to_string());
    }
    if !meta.countries.is_empty() {
        sub_parts.push(meta.countries.join(", "));
    }
    if let Some(mins) = meta.runtime_min {
        sub_parts.push(format!("{mins} мин"));
    }
    ss.set_preview_subtitle(SharedString::from(sub_parts.join(" • ")));

    ss.set_preview_rating_kp(SharedString::from(
        meta.rating_kp
            .map(|kp| format!("КП {kp:.1}"))
            .unwrap_or_default(),
    ));
    ss.set_preview_rating_imdb(SharedString::from(
        meta.rating_imdb
            .map(|imdb| format!("IMDb {imdb:.1}"))
            .unwrap_or_default(),
    ));
    ss.set_preview_genres(SharedString::from(meta.genres.join(", ")));
    ss.set_preview_synopsis(SharedString::from(meta.synopsis.as_str()));
    ss.set_preview_source(SharedString::from(meta.source.label()));
    let trailer_url = meta
        .trailer_url
        .clone()
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .unwrap_or_else(|| build_youtube_trailer_search_url(&meta.title, meta.year));
    ss.set_preview_trailer_url(SharedString::from(trailer_url));

    match meta
        .poster_local_path
        .as_deref()
        .and_then(|p| load_slint_image_capped(p, 360, 520))
    {
        Some(img) => {
            ss.set_preview_poster_image(img);
            ss.set_preview_has_poster(true);
        }
        None => {
            ss.set_preview_poster_image(Image::default());
            ss.set_preview_has_poster(false);
        }
    }

    let frames: Vec<FrameThumbRow> = meta
        .frames
        .iter()
        .enumerate()
        .map(|(idx, f)| {
            let (has_image, img) = match f
                .local_path
                .as_deref()
                .and_then(|p| load_slint_image_capped(p, 320, 200))
            {
                Some(i) => (true, i),
                None => (false, Image::default()),
            };
            FrameThumbRow {
                index: idx as i32,
                caption: SharedString::from(f.caption.as_str()),
                has_image,
                img,
            }
        })
        .collect();
    ss.set_preview_frames(ModelRc::new(VecModel::from(frames)));
}
