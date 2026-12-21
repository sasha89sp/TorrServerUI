use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use torrserver_core::{
    count_filters, filter_and_sort_torrents, format_bytes, format_speed,
    is_likely_non_video_release, TorrentFilter, TorrentItem, TorrentSort, TorrentStatus,
};
use torrserver_ui::slint::{ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, TorrentSummaryRow};

use crate::details_state::DetailsContext;
use crate::downloads_bridge::DownloadsContext;
use crate::music_state::MusicContext;
use crate::playlists_bridge::PlaylistsContext;
use crate::ui_sync::{filter_to_index, sort_to_index};
use crate::viewmodel::AppController;

thread_local! {
    static LAST_TORRENTS_FP: RefCell<Option<u64>> = const { RefCell::new(None) };
}

/// Returns `true` only for movies and series (excludes music radio/library/seeding and non-video releases).
pub fn is_movie_or_series_torrent(
    t: &TorrentItem,
    music: &MusicContext,
    downloads: &DownloadsContext,
    details: &DetailsContext,
) -> bool {
    let h = t.hash.trim().to_ascii_lowercase();
    if !h.is_empty() {
        if music.is_music_hash(&h) {
            return false;
        }
        let is_music_seeding = downloads
            .music_seeding_tasks
            .lock()
            .map(|m| m.values().any(|(_, p)| p.to_ascii_lowercase().contains(&h)))
            .unwrap_or(false);
        if is_music_seeding {
            return false;
        }
        let (r_kp, r_imdb) = details.get_card_rating(&h);
        if r_kp.is_some() || r_imdb.is_some() {
            return true;
        }
    }
    if t.is_series {
        return true;
    }
    !is_likely_non_video_release(&t.title)
}

/// Forces the next `push_torrents_view_to_ui` call to rebuild the Slint `VecModel`.
pub fn invalidate_torrents_ui_fingerprint() {
    LAST_TORRENTS_FP.with(|c| *c.borrow_mut() = None);
}

#[allow(clippy::too_many_arguments)]
pub fn push_torrents_view_to_ui(
    ctrl: &AppController,
    ui: &MainWindow,
    all_torrents: &[TorrentItem],
    playlists: &PlaylistsContext,
    downloads: &DownloadsContext,
    details: &DetailsContext,
    music: &MusicContext,
    show_card_ratings: bool,
    posters_dir: &std::path::Path,
    filter: TorrentFilter,
    sort: TorrentSort,
    search_query: &str,
    down_bps: u64,
    up_bps: u64,
    cache_bytes: u64,
    ping_ms: u32,
    online: bool,
    version_label: &str,
    silo_warning: &str,
) {
    let video_only: Vec<TorrentItem> = all_torrents
        .iter()
        .filter(|t| is_movie_or_series_torrent(t, music, downloads, details))
        .cloned()
        .collect();
    let scoped = playlists.filter_torrents(&video_only);
    let counts = count_filters(&scoped);
    ui.set_filter_all_count(counts.all as i32);
    ui.set_filter_active_count(counts.active as i32);
    ui.set_filter_4k_count(counts.uhd_4k_hdr as i32);
    ui.set_filter_series_count(counts.series as i32);
    ui.set_filter_done_count(counts.done as i32);
    ui.set_active_filter(filter_to_index(filter));
    ui.set_active_sort(sort_to_index(sort));

    ui.set_engine_online(online);
    ui.set_engine_version_label(SharedString::from(version_label));
    ui.set_engine_silo_warning(SharedString::from(silo_warning));
    ui.set_telemetry_down(SharedString::from(format_speed(down_bps)));
    ui.set_telemetry_up(SharedString::from(format_speed(up_bps)));
    ui.set_telemetry_cache(SharedString::from(format_bytes(cache_bytes)));
    ui.set_telemetry_ping(SharedString::from(if online {
        format!("{ping_ms} ms")
    } else {
        "-- ms".to_string()
    }));

    let mut visible = filter_and_sort_torrents(&scoped, filter, sort);
    let needle = search_query.trim().to_ascii_lowercase();
    if !needle.is_empty() {
        visible.retain(|t| {
            t.title.to_ascii_lowercase().contains(&needle)
                || t.hash.to_ascii_lowercase().contains(&needle)
                || t.tracker.to_ascii_lowercase().contains(&needle)
        });
    }

    // Structural fingerprint skips redundant 1.6s Watchdog VecModel rebuilds when idle
    let mut hasher = DefaultHasher::new();
    visible.len().hash(&mut hasher);
    needle.hash(&mut hasher);
    show_card_ratings.hash(&mut hasher);
    ctrl.details.current_selected_hash().hash(&mut hasher);
    if let Ok(s) = ctrl.settings.lock() {
        (s.table_config.sort_col as u8).hash(&mut hasher);
        s.table_config.sort_desc.hash(&mut hasher);
    }
    for t in &visible {
        t.hash.hash(&mut hasher);
        t.title.hash(&mut hasher);
        t.tracker.hash(&mut hasher);
        t.down_speed_bps.hash(&mut hasher);
        t.up_speed_bps.hash(&mut hasher);
        t.size_bytes.hash(&mut hasher);
        t.seeds.hash(&mut hasher);
        t.peers.hash(&mut hasher);
        t.cache_bytes.hash(&mut hasher);
        t.preload_pct.hash(&mut hasher);
        t.is_series.hash(&mut hasher);
        downloads.is_torrent_downloaded(&t.hash).hash(&mut hasher);
        downloads.is_torrent_queued(&t.hash).hash(&mut hasher);
        playlists.playlists_label_for_hash(&t.hash).hash(&mut hasher);
        details.get_card_play_label(&t.hash, t.is_series).hash(&mut hasher);
        crate::watched_actions::is_torrent_watched(details, &t.hash, t.is_series).hash(&mut hasher);
        details
            .get_series_update(&t.hash)
            .map(|u| u.badge_text)
            .hash(&mut hasher);
        if show_card_ratings {
            let (r_kp, r_imdb) = details.get_card_rating(&t.hash);
            r_kp.map(|v| (v * 10.0).round() as i32).hash(&mut hasher);
            r_imdb.map(|v| (v * 10.0).round() as i32).hash(&mut hasher);
        }
        torrserver_infra::find_cached_card_thumb_path(posters_dir, &t.hash)
            .is_some()
            .hash(&mut hasher);
    }
    let fp = hasher.finish();
    let unchanged = LAST_TORRENTS_FP.with(|c| *c.borrow() == Some(fp));
    if unchanged {
        return;
    }
    LAST_TORRENTS_FP.with(|c| *c.borrow_mut() = Some(fp));

    crate::table_bridge::push_torrent_table_rows(ctrl, ui, &visible, show_card_ratings);

    let rows: Vec<TorrentSummaryRow> = visible
        .into_iter()
        .map(|t| {
            let quality = t
                .tags
                .iter()
                .map(|tag| tag.label())
                .collect::<Vec<_>>()
                .join(" ");
            let is_active = matches!(t.status, TorrentStatus::Active | TorrentStatus::Buffering)
                || t.down_speed_bps > 0;
            let is_downloaded = downloads.is_torrent_downloaded(&t.hash);
            let is_queued = downloads.is_torrent_queued(&t.hash);
            let is_watched = crate::watched_actions::is_torrent_watched(details, &t.hash, t.is_series);
            let playlists_label = playlists.playlists_label_for_hash(&t.hash);
            let play_label = details.get_card_play_label(&t.hash, t.is_series);
            let poster_tag = extract_poster_tag(&t.title, &quality);
            let poster_palette =
                (t.hash.bytes().fold(0u32, |acc, b| acc.wrapping_add(b as u32)) % 6) as i32;
            let (has_poster, poster_image) =
                crate::poster_sync::load_card_poster_cached(posters_dir, &t.hash);
            let (rating_kp, rating_imdb) = if show_card_ratings {
                let (kp, imdb) = details.get_card_rating(&t.hash);
                (
                    kp.map(|v| format!("КП {v:.1}")).unwrap_or_default(),
                    imdb.map(|v| format!("IMDb {v:.1}")).unwrap_or_default(),
                )
            } else {
                (String::new(), String::new())
            };
            let update_badge = details
                .get_series_update(&t.hash)
                .map(|u| u.badge_text)
                .unwrap_or_default();
            TorrentSummaryRow {
                hash: SharedString::from(t.hash.as_str()),
                title: SharedString::from(t.title.as_str()),
                tracker: SharedString::from(t.tracker.as_str()),
                quality_badge: SharedString::from(quality),
                poster_tag: SharedString::from(poster_tag),
                poster_palette,
                has_poster,
                poster_image,
                speed_text: SharedString::from(format_speed(t.down_speed_bps)),
                up_speed_text: SharedString::from(format_speed(t.up_speed_bps)),
                size_text: SharedString::from(format_bytes(t.size_bytes)),
                peers_text: SharedString::from(format!("Сиды: {} / {}", t.seeds, t.peers)),
                cache_text: SharedString::from(format!("RAM {}", format_bytes(t.cache_bytes))),
                pct_text: SharedString::from(format!("{}%", t.preload_pct.min(100))),
                progress: (t.preload_pct as f32 / 100.0).clamp(0.0, 1.0),
                is_active,
                play_label: SharedString::from(play_label),
                is_downloaded,
                is_queued,
                playlists_label: SharedString::from(playlists_label),
                rating_kp: SharedString::from(rating_kp),
                rating_imdb: SharedString::from(rating_imdb),
                is_series: t.is_series,
                is_watched,
                update_badge: SharedString::from(update_badge),
            }
        })
        .collect();
    ui.set_torrents(ModelRc::new(VecModel::from(rows)));
}

fn extract_poster_tag(title: &str, quality: &str) -> String {
    for tok in title.split(|c: char| !c.is_ascii_digit()) {
        if tok.len() == 4 && (tok.starts_with("19") || tok.starts_with("20")) {
            return tok.to_string();
        }
    }
    if quality.contains("4K") || quality.contains("2160") {
        "4K".to_string()
    } else if quality.contains("HDR") {
        "HDR".to_string()
    } else if quality.contains("1080") {
        "FHD".to_string()
    } else {
        "HD".to_string()
    }
}
