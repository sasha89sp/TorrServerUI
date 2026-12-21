use chrono::DateTime;
use std::collections::HashSet;
use std::sync::Arc;
use torrserver_core::{
    clean_media_title, compute_seeds_heat, compute_size_heat, format_bytes, format_speed,
    split_clean_title_and_release, HistoryStore, SearchResult, TableColumnId, TorrentItem,
    TorrentStatus,
};
use torrserver_ui::slint::{ComponentHandle, Image, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, MediaTableRow, TableConfigState, TableSummaryData};

use crate::poster_sync::load_card_poster_cached;
use crate::viewmodel::AppController;

#[derive(Clone)]
struct SortableRow {
    row: MediaTableRow,
    title_lc: String,
    release_lc: String,
    tracker_lc: String,
    playlist_lc: String,
    quality_lc: String,
    kp_val: f32,
    imdb_val: f32,
    speed_bps: u64,
    size_bytes: u64,
    ram_bytes: u64,
    seeds: u32,
    peers: u32,
    pct: u8,
    date_ts: i64,
    note_lc: String,
    down_bps: u64,
    up_bps: u64,
}

pub fn push_torrent_table_rows(
    ctrl: &AppController,
    ui: &MainWindow,
    visible: &[TorrentItem],
    show_card_ratings: bool,
) {
    let cfg = ctrl
        .settings
        .lock()
        .map(|s| s.table_config.clone())
        .unwrap_or_default()
        .normalized();
    let sel_hash = ctrl.details.current_selected_hash();
    let posters_dir = &ctrl.storage.paths.posters_dir;
    let history = ctrl.history.store.lock().unwrap_or_else(|e| e.into_inner());

    let mut items: Vec<SortableRow> = visible
        .iter()
        .map(|t| {
            let h_low = t.hash.trim().to_ascii_lowercase();
            let (clean, year) = clean_media_title(&t.title);
            let (clean_title, release_info) =
                split_clean_title_and_release(&t.title, Some(&clean), year);
            let quality = if t.tags.is_empty() {
                "—".to_string()
            } else {
                t.tags.iter().map(|tag| tag.label()).collect::<Vec<_>>().join(" ")
            };
            let is_active = matches!(t.status, TorrentStatus::Active | TorrentStatus::Buffering)
                || t.down_speed_bps > 0;
            let is_watched = crate::watched_actions::is_torrent_watched(&ctrl.details, &t.hash, t.is_series);
            let playlist_raw = ctrl.playlists.playlists_label_for_hash(&t.hash);
            let playlist_name = if playlist_raw.trim().is_empty() { "—".to_string() } else { playlist_raw };
            let raw_play = ctrl.details.get_card_play_label(&t.hash, t.is_series);
            let play_badge = extract_play_badge(&raw_play);
            let (kp, imdb) = if show_card_ratings { ctrl.details.get_card_rating(&t.hash) } else { (None, None) };
            let (has_poster, poster_image) = load_card_poster_cached(posters_dir, &t.hash);
            let note_raw = ctrl.details.get_note_for_hash(&h_low);
            let note_text = if note_raw.is_empty() { "—".to_string() } else { note_raw };
            let speed_text = if t.down_speed_bps > 0 || t.up_speed_bps > 0 {
                format!("↓{} / ↑{}", format_speed(t.down_speed_bps), format_speed(t.up_speed_bps))
            } else {
                "—".to_string()
            };
            let date_text = format_unix_short(t.added_at);
            let short_hash = short_infohash(&h_low);
            let tracker = if t.tracker.trim().is_empty() { "Magnet".to_string() } else { t.tracker.clone() };
            let ram_text = if t.cache_bytes > 0 { format_bytes(t.cache_bytes) } else { "—".to_string() };
            let rec_badge = ctrl.details.get_series_update(&t.hash).map(|u| u.badge_text).unwrap_or_else(|| "—".to_string());
            let topic_url_present = ctrl.engine.backup.lock().ok()
                .and_then(|b| b.records.get(&h_low).and_then(|r| r.topic_url.clone()))
                .map(|u| !u.trim().is_empty())
                .unwrap_or(false);

            let row = MediaTableRow {
                row_id: SharedString::from(t.hash.as_str()),
                infohash: SharedString::from(h_low.as_str()),
                short_hash: SharedString::from(short_hash.as_str()),
                title: SharedString::from(clean_title.as_str()),
                release_info: SharedString::from(release_info.as_str()),
                tracker: SharedString::from(tracker.as_str()),
                playlist_name: SharedString::from(playlist_name.as_str()),
                in_library: true,
                is_watched,
                rec_badge: SharedString::from(rec_badge.as_str()),
                rec_kind: 0,
                rating_kp: SharedString::from(kp.map(|v| format!("{v:.1}")).unwrap_or_else(|| "—".to_string())),
                rating_imdb: SharedString::from(imdb.map(|v| format!("{v:.1}")).unwrap_or_else(|| "—".to_string())),
                quality: SharedString::from(quality.as_str()),
                speed_text: SharedString::from(speed_text.as_str()),
                size_text: SharedString::from(if t.size_bytes > 0 { format_bytes(t.size_bytes) } else { "—".to_string() }),
                size_heat: compute_size_heat(t.size_bytes),
                ram_text: SharedString::from(ram_text.as_str()),
                seeds_text: SharedString::from(t.seeds.to_string()),
                seeds_heat: compute_seeds_heat(t.seeds),
                peers_text: SharedString::from(t.peers.to_string()),
                progress_text: SharedString::from(format!("{}%", t.preload_pct.min(100))),
                date_text: SharedString::from(date_text.as_str()),
                note_text: SharedString::from(note_text.as_str()),
                poster_tag: SharedString::from(year.map(|y| y.to_string()).unwrap_or_default()),
                poster_palette: (h_low.bytes().fold(0u32, |a, b| a.wrapping_add(b as u32)) % 4) as i32,
                has_poster,
                poster_image,
                play_badge: SharedString::from(play_badge),
                is_active,
                is_downloaded: ctrl.downloads.is_torrent_downloaded(&t.hash),
                is_favorite: history.is_favorite(&h_low),
                is_dead: t.seeds == 0 && !is_active,
                can_cast_tv: true,
                can_download: true,
                can_favorite: true,
                can_versions: true,
                can_share: true,
                can_watched: true,
                can_m3u: true,
                can_delete: true,
                can_drop_cache: true,
                has_topic: topic_url_present,
                selected: !sel_hash.is_empty() && h_low == sel_hash,
            };
            SortableRow {
                row,
                title_lc: clean_title.to_lowercase(),
                release_lc: release_info.to_lowercase(),
                tracker_lc: tracker.to_lowercase(),
                playlist_lc: playlist_name.to_lowercase(),
                quality_lc: quality.to_lowercase(),
                kp_val: kp.unwrap_or(-1.0),
                imdb_val: imdb.unwrap_or(-1.0),
                speed_bps: t.down_speed_bps.saturating_add(t.up_speed_bps),
                size_bytes: t.size_bytes,
                ram_bytes: t.cache_bytes,
                seeds: t.seeds,
                peers: t.peers,
                pct: t.preload_pct,
                date_ts: t.added_at,
                note_lc: note_text.to_lowercase(),
                down_bps: t.down_speed_bps,
                up_bps: t.up_speed_bps,
            }
        })
        .collect();

    sort_sortable_rows(&mut items, cfg.sort_col, cfg.sort_desc);
    let summary = compute_summary(&items, true);
    let rows: Vec<MediaTableRow> = items.into_iter().map(|s| s.row).collect();
    let tcs = ui.global::<TableConfigState>();
    tcs.set_torrents_summary(summary);
    tcs.set_torrents_rows(ModelRc::new(VecModel::from(rows)));
}

pub fn push_search_table_rows(
    ctrl: &Arc<AppController>,
    ui: &MainWindow,
    visible: &[SearchResult],
    history: &HistoryStore,
    live_hashes: &HashSet<String>,
    simple_mode: bool,
) {
    let cfg = ctrl
        .settings
        .lock()
        .map(|s| s.table_config.clone())
        .unwrap_or_default()
        .normalized();
    let sel_id = ctrl.search.current_selected_id();
    let posters_dir = &ctrl.storage.paths.posters_dir;

    let mut items: Vec<SortableRow> = visible
        .iter()
        .enumerate()
        .map(|(idx, r)| {
            let built = crate::search_row_builder::build_search_result_row(ctrl, r, history, live_hashes);
            let ih = r.infohash.trim().to_ascii_lowercase();
            let (clean, year) = clean_media_title(&r.title);
            let (clean_title, release_info) =
                split_clean_title_and_release(&r.title, Some(&clean), year);
            let quality = if built.quality_badge.is_empty() { "—".to_string() } else { built.quality_badge.to_string() };
            let adv_badge = if simple_mode && idx < 3 && r.seeds >= 3 && !built.is_dead {
                "Оптимально".to_string()
            } else if built.advice_badge.is_empty() {
                "—".to_string()
            } else {
                built.advice_badge.to_string()
            };
            let kp_str = r.rating_kp.map(|v| format!("{v:.1}")).unwrap_or_else(|| {
                let s = built.rating_kp.trim_start_matches("КП ").trim();
                if s.is_empty() { "—".to_string() } else { s.to_string() }
            });
            let imdb_str = r.rating_imdb.map(|v| format!("{v:.1}")).unwrap_or_else(|| {
                let s = built.rating_imdb.trim_start_matches("IMDb ").trim();
                if s.is_empty() { "—".to_string() } else { s.to_string() }
            });
            let note_raw = if !ih.is_empty() { ctrl.details.get_note_for_hash(&ih) } else { String::new() };
            let note_text = if note_raw.is_empty() { "—".to_string() } else { note_raw };
            let is_watched = !ih.is_empty() && crate::watched_actions::is_torrent_watched(&ctrl.details, &ih, false);
            let playlist_raw = if !ih.is_empty() { ctrl.playlists.playlists_label_for_hash(&ih) } else { String::new() };
            let playlist_name = if playlist_raw.trim().is_empty() { "—".to_string() } else { playlist_raw };
            let date_text = if !r.published_label.trim().is_empty() {
                r.published_label.clone()
            } else {
                format_unix_short(r.published_at)
            };
            let short_hash = short_infohash(&ih);
            let (has_poster, poster_image) = if built.has_poster {
                (true, built.poster_image.clone())
            } else if !ih.is_empty() {
                load_card_poster_cached(posters_dir, &ih)
            } else {
                (false, Image::default())
            };

            let row = MediaTableRow {
                row_id: built.id.clone(),
                infohash: SharedString::from(ih.as_str()),
                short_hash: SharedString::from(short_hash.as_str()),
                title: SharedString::from(clean_title.as_str()),
                release_info: SharedString::from(release_info.as_str()),
                tracker: built.provider.clone(),
                playlist_name: SharedString::from(playlist_name.as_str()),
                in_library: built.in_library,
                is_watched,
                rec_badge: SharedString::from(adv_badge.as_str()),
                rec_kind: built.advice_kind,
                rating_kp: SharedString::from(kp_str.as_str()),
                rating_imdb: SharedString::from(imdb_str.as_str()),
                quality: SharedString::from(quality.as_str()),
                speed_text: SharedString::from("—"),
                size_text: built.size_text.clone(),
                size_heat: compute_size_heat(r.size_bytes),
                ram_text: SharedString::from("—"),
                seeds_text: SharedString::from(r.seeds.to_string()),
                seeds_heat: compute_seeds_heat(r.seeds),
                peers_text: SharedString::from(if r.leeches > 0 { r.leeches.to_string() } else { "—".to_string() }),
                progress_text: SharedString::from("—"),
                date_text: SharedString::from(date_text.as_str()),
                note_text: SharedString::from(note_text.as_str()),
                poster_tag: built.poster_tag.clone(),
                poster_palette: built.poster_palette,
                has_poster,
                poster_image,
                play_badge: SharedString::from(""),
                is_active: false,
                is_downloaded: !ih.is_empty() && ctrl.downloads.is_torrent_downloaded(&ih),
                is_favorite: built.favorite,
                is_dead: built.is_dead,
                can_cast_tv: true,
                can_download: true,
                can_favorite: true,
                can_versions: true,
                can_share: true,
                can_watched: !ih.is_empty(),
                can_m3u: !ih.is_empty(),
                can_delete: false,
                can_drop_cache: !ih.is_empty(),
                has_topic: !r.topic_url.trim().is_empty(),
                selected: !sel_id.is_empty() && built.id.as_str() == sel_id,
            };
            SortableRow {
                row,
                title_lc: clean_title.to_lowercase(),
                release_lc: release_info.to_lowercase(),
                tracker_lc: built.provider.to_lowercase(),
                playlist_lc: playlist_name.to_lowercase(),
                quality_lc: quality.to_lowercase(),
                kp_val: kp_str.parse::<f32>().unwrap_or(-1.0),
                imdb_val: imdb_str.parse::<f32>().unwrap_or(-1.0),
                speed_bps: 0,
                size_bytes: r.size_bytes,
                ram_bytes: 0,
                seeds: r.seeds,
                peers: r.leeches,
                pct: 0,
                date_ts: r.published_at,
                note_lc: note_text.to_lowercase(),
                down_bps: 0,
                up_bps: 0,
            }
        })
        .collect();

    sort_sortable_rows(&mut items, cfg.sort_col, cfg.sort_desc);
    let summary = compute_summary(&items, false);
    let rows: Vec<MediaTableRow> = items.into_iter().map(|s| s.row).collect();
    let tcs = ui.global::<TableConfigState>();
    tcs.set_search_summary(summary);
    tcs.set_search_rows(ModelRc::new(VecModel::from(rows)));
}

fn sort_sortable_rows(items: &mut [SortableRow], col: TableColumnId, desc: bool) {
    use std::cmp::Ordering;
    items.sort_by(|a, b| {
        let ord = match col {
            TableColumnId::Title => a.title_lc.cmp(&b.title_lc),
            TableColumnId::Release => a.release_lc.cmp(&b.release_lc),
            TableColumnId::Tracker => a.tracker_lc.cmp(&b.tracker_lc),
            TableColumnId::Playlist => a.playlist_lc.cmp(&b.playlist_lc),
            TableColumnId::Library => a.row.in_library.cmp(&b.row.in_library),
            TableColumnId::Watched => a.row.is_watched.cmp(&b.row.is_watched),
            TableColumnId::Rec => a.row.rec_badge.as_str().cmp(b.row.rec_badge.as_str()),
            TableColumnId::Kp => a.kp_val.partial_cmp(&b.kp_val).unwrap_or(Ordering::Equal),
            TableColumnId::Imdb => a.imdb_val.partial_cmp(&b.imdb_val).unwrap_or(Ordering::Equal),
            TableColumnId::Quality => a.quality_lc.cmp(&b.quality_lc),
            TableColumnId::Speed => a.speed_bps.cmp(&b.speed_bps),
            TableColumnId::Size => a.size_bytes.cmp(&b.size_bytes),
            TableColumnId::Ram => a.ram_bytes.cmp(&b.ram_bytes),
            TableColumnId::Seeds => a.seeds.cmp(&b.seeds),
            TableColumnId::Peers => a.peers.cmp(&b.peers),
            TableColumnId::Progress => a.pct.cmp(&b.pct),
            TableColumnId::Date => a.date_ts.cmp(&b.date_ts),
            TableColumnId::Infohash => a.row.short_hash.as_str().cmp(b.row.short_hash.as_str()),
            TableColumnId::Note => a.note_lc.cmp(&b.note_lc),
            TableColumnId::Actions => a.row.is_favorite.cmp(&b.row.is_favorite),
        };
        let ord = if desc { ord.reverse() } else { ord };
        ord.then_with(|| a.title_lc.cmp(&b.title_lc))
    });
}

fn compute_summary(items: &[SortableRow], is_torrents: bool) -> TableSummaryData {
    let count = items.len();
    let total_size: u64 = items.iter().map(|i| i.size_bytes).sum();
    let max_seeds: u32 = items.iter().map(|i| i.seeds).max().unwrap_or(0);
    let total_down: u64 = items.iter().map(|i| i.down_bps).sum();
    let total_up: u64 = items.iter().map(|i| i.up_bps).sum();
    let total_ram: u64 = items.iter().map(|i| i.ram_bytes).sum();

    TableSummaryData {
        count_text: SharedString::from(count.to_string()),
        size_text: SharedString::from(if total_size > 0 { format_bytes(total_size) } else { "—".to_string() }),
        seeds_max_text: SharedString::from(if max_seeds > 0 { max_seeds.to_string() } else { "—".to_string() }),
        speed_text: SharedString::from(if is_torrents && (total_down > 0 || total_up > 0) {
            format!("↓{} · ↑{}", format_speed(total_down), format_speed(total_up))
        } else {
            "—".to_string()
        }),
        ram_text: SharedString::from(if is_torrents && total_ram > 0 { format_bytes(total_ram) } else { "—".to_string() }),
    }
}

fn format_unix_short(ts: i64) -> String {
    if ts <= 0 {
        return "—".to_string();
    }
    DateTime::from_timestamp(ts, 0)
        .map(|dt| dt.format("%d.%m.%y").to_string())
        .unwrap_or_else(|| "—".to_string())
}

fn short_infohash(hash: &str) -> String {
    let trimmed = hash.trim();
    if trimmed.is_empty() {
        "—".to_string()
    } else {
        trimmed.chars().take(8).collect()
    }
}

fn extract_play_badge(play_label: &str) -> String {
    let trimmed = play_label.trim();
    let stripped = trimmed
        .strip_prefix("▶")
        .unwrap_or(trimmed)
        .trim()
        .strip_prefix("Продолжить")
        .unwrap_or_else(|| trimmed.strip_prefix("▶").unwrap_or(trimmed).trim())
        .trim()
        .trim_matches(|c| c == '(' || c == ')');
    if stripped.is_empty() || stripped == "▶" {
        String::new()
    } else {
        stripped.to_string()
    }
}
