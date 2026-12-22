//! Live real-data row mapper for Step 4 music tabs inside `UnifiedTableV2`:
//! - `music`, `my_music`, `my_wave`, `my_wave_sub`, `music_search`
//! - `music_top_chart` <-> `music_top_trackers`
//! - `my_tracks` (clean title + edition/remix + raw_filename + FLAC teal / MP3 128 gray heat +
//!   explicit statuses + contextual hiding of Stop/P2P link on autonomous offline tracks +
//!   expandable duplicate-format group rows + active_row_pulse on playing track)
//! - `queue` (queue position 1..N + D&D / ↑↓ reorder)
//! - `music_playlists` / `my_wave_all_playlists`

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use torrserver_core::{
    find_column_spec, format_bytes, format_music_duration, format_replay_gain, header_context_ru,
    music_audio_heat, music_cache_status_label, music_track_group_key, normalize_managed_tab_id,
    split_music_clean_title_and_edition, ColumnPin, MusicTrack, SummaryComputeInput, TableV2Config,
    TAB_MUSIC, TAB_MUSIC_PLAYLISTS, TAB_MUSIC_SEARCH, TAB_MUSIC_TOP_CHART, TAB_MUSIC_TOP_TRACKERS,
    TAB_MY_MUSIC, TAB_MY_TRACKS, TAB_MY_WAVE, TAB_MY_WAVE_ALL_PLAYLISTS, TAB_MY_WAVE_SUB,
    TAB_QUEUE,
};
use torrserver_ui::slint::{Color, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{ArgusCellVal, ArgusTableRowData, ArgusZonesState, MainWindow, UnifiedTableState};

use crate::viewmodel::AppController;

fn make_cell(
    col_id: &str,
    width_px: i32,
    text: String,
    semantic: i32,
    heat_strength: f32,
    heat_kind: i32,
    glyph_override: Option<&str>,
) -> ArgusCellVal {
    let spec = find_column_spec(col_id);
    let is_action = spec.is_some_and(|s| s.is_action());
    let glyph = glyph_override
        .unwrap_or_else(|| spec.map(|s| s.action_glyph).unwrap_or(""));
    let final_text = if is_action && text.is_empty() {
        spec.map(|s| s.label.to_string()).unwrap_or_default()
    } else {
        text
    };
    ArgusCellVal {
        col_id: SharedString::from(col_id),
        text: SharedString::from(final_text),
        width_px,
        mono: spec.is_some_and(|s| s.mono),
        right_align: spec.is_some_and(|s| s.right_align),
        is_action,
        action_glyph: SharedString::from(glyph),
        semantic,
        heat_strength,
        heat_kind,
        progress: -1.0,
        editable: spec.is_some_and(|s| s.editable),
        rating_stars: 0,
    }
}

fn split_cells<F>(
    cfg: &TableV2Config,
    vp_w: i32,
    mut val_fn: F,
) -> (Vec<ArgusCellVal>, Vec<ArgusCellVal>, Vec<ArgusCellVal>)
where
    F: FnMut(&str, i32) -> ArgusCellVal,
{
    let effective = cfg.effective_visible_columns(vp_w);
    let (mut left, mut mid, mut right) = (Vec::new(), Vec::new(), Vec::new());
    for col in effective {
        let cell = if col.id == "title" {
            make_cell(&col.id, col.width_px, String::new(), 0, 0.0, 0, None)
        } else {
            val_fn(&col.id, col.width_px)
        };
        match col.pin {
            ColumnPin::Left => left.push(cell),
            ColumnPin::Right => right.push(cell),
            ColumnPin::None => mid.push(cell),
        }
    }
    (left, mid, right)
}

#[allow(clippy::too_many_arguments)]
fn make_row(
    row_id: String,
    row_index: i32,
    clean_title: String,
    type_glyph: &str,
    selected: bool,
    checked: bool,
    playing: bool,
    is_tree_parent: bool,
    tree_expanded: bool,
    tree_depth: i32,
    cells: (Vec<ArgusCellVal>, Vec<ArgusCellVal>, Vec<ArgusCellVal>),
) -> ArgusTableRowData {
    ArgusTableRowData {
        row_id: SharedString::from(row_id),
        row_index,
        clean_title: SharedString::from(clean_title),
        type_glyph: SharedString::from(if playing { "music" } else { type_glyph }),
        has_thumb: false,
        thumb: Default::default(),
        selected: selected || playing,
        checked,
        progress: -1.0,
        // `progress_color_kind == 3` triggers subtle `active_row_pulse` indicator for playing track.
        progress_color_kind: if playing { 3 } else { 0 },
        is_group_header: false,
        group_label: SharedString::default(),
        group_meta: SharedString::default(),
        group_collapsed: false,
        is_tree_parent,
        tree_expanded,
        tree_depth,
        is_skeleton: false,
        ambient_tint: if playing {
            Color::from_argb_u8(28, 45, 212, 191)
        } else {
            Color::from_argb_u8(0, 0, 0, 0)
        },
        left_cells: ModelRc::new(VecModel::from(cells.0)),
        mid_cells: ModelRc::new(VecModel::from(cells.1)),
        right_cells: ModelRc::new(VecModel::from(cells.2)),
    }
}

fn format_track_source(t: &MusicTrack, is_saved: bool) -> String {
    if is_saved && t.source_provider.trim().is_empty() {
        "Локально".to_string()
    } else if !t.source_provider.trim().is_empty() {
        t.source_provider.clone()
    } else if !t.torrent_hash.trim().is_empty() {
        "MatriX P2P".to_string()
    } else {
        "Поток".to_string()
    }
}

fn matches_chip(chip: i32, is_saved: bool, is_seeding: bool, is_flac: bool, liked: bool) -> bool {
    match chip {
        1 => is_saved,
        2 => is_seeding,
        3 => is_flac,
        4 => liked,
        _ => true,
    }
}

fn map_music_track_cells(
    t: &MusicTrack,
    idx_1based: usize,
    cfg: &TableV2Config,
    vp_w: i32,
    is_saved: bool,
    is_temp_cached: bool,
    is_seeding: bool,
    can_seed: bool,
    playing: bool,
    edition: &str,
    raw_filename: &str,
) -> (Vec<ArgusCellVal>, Vec<ArgusCellVal>, Vec<ArgusCellVal>) {
    let fmt = t.effective_format();
    let (heat_s, heat_k, fmt_sem) = music_audio_heat(&fmt, t.bitrate_kbps);
    let (cache_lbl, cache_sem) = music_cache_status_label(is_saved, is_temp_cached, is_seeding);
    let has_p2p = !t.torrent_hash.trim().is_empty() && !t.magnet.trim().is_empty();
    let dur_txt = if t.duration_ms > 0 {
        format_music_duration(t.duration_ms)
    } else {
        "—".to_string()
    };
    let br_txt = if t.bitrate_kbps > 0 {
        format!("{} kbps", t.bitrate_kbps)
    } else {
        "—".to_string()
    };
    let size_txt = if t.file_size > 0 { format_bytes(t.file_size) } else { "—".to_string() };
    let src_txt = format_track_source(t, is_saved);
    let react_txt = if t.liked {
        "♥".to_string()
    } else if t.disliked {
        "−".to_string()
    } else {
        "—".to_string()
    };
    let react_sem = if t.liked { 5 } else if t.disliked { 4 } else { 0 };
    let album_txt = if t.album.trim().is_empty() { "—".into() } else { t.album.clone() };
    let mood_txt = if !t.genre.trim().is_empty() { t.genre.clone() } else { "—".into() };

    split_cells(cfg, vp_w, |col, w| match col {
        "position" | "queue_pos" => make_cell(col, w, idx_1based.to_string(), 0, 0.0, 0, None),
        "artist" => make_cell(col, w, t.artist.clone(), 0, 0.0, 0, None),
        "album" => make_cell(col, w, album_txt.clone(), 0, 0.0, 0, None),
        "edition" => make_cell(col, w, if edition.is_empty() { "—".into() } else { edition.to_string() }, 0, 0.0, 0, None),
        "raw_filename" => make_cell(col, w, raw_filename.to_string(), 4, 0.0, 0, None),
        "duration" => make_cell(col, w, dur_txt.clone(), 0, 0.0, 0, None),
        "audio_source" => make_cell(col, w, src_txt.clone(), 0, 0.0, 0, None),
        "audio_codec" => make_cell(col, w, fmt.clone(), fmt_sem, heat_s, heat_k, None),
        "audio_bitrate" => make_cell(col, w, br_txt.clone(), fmt_sem, 0.0, 0, None),
        "replay_gain" => make_cell(col, w, format_replay_gain(t.replay_gain_db), 0, 0.0, 0, None),
        "bpm" => make_cell(col, w, "—".into(), 0, 0.0, 0, None),
        "mood" => make_cell(col, w, mood_txt.clone(), 0, 0.0, 0, None),
        "reaction" => make_cell(col, w, react_txt.clone(), react_sem, 0.0, 0, None),
        "audio_cache" | "status" => make_cell(col, w, cache_lbl.to_string(), cache_sem, 0.0, 0, None),
        "size" => make_cell(col, w, size_txt.clone(), 0, 0.0, 0, None),
        "act_play" => make_cell(col, w, String::new(), if playing { 1 } else { 0 }, 0.0, 0, Some(if playing { "||" } else { "▶" })),
        "act_like" => make_cell(col, w, String::new(), if t.liked { 5 } else { 0 }, 0.0, 0, Some(if t.liked { "♥" } else { "♡" })),
        "act_seed" => {
            // Contextual hiding: autonomous offline tracks without P2P hide Stop/Seed button cleanly!
            let glyph = if is_seeding {
                "■"
            } else if can_seed {
                "↑↓"
            } else {
                ""
            };
            make_cell(col, w, String::new(), if is_seeding { 2 } else { 0 }, 0.0, 0, Some(glyph))
        }
        "act_copy_magnet" => {
            // Contextual hiding: hide P2P link button on autonomous offline tracks without magnet/hash!
            let glyph = if has_p2p || is_seeding { "#" } else { "" };
            make_cell(col, w, String::new(), 0, 0.0, 0, Some(glyph))
        }
        "act_reveal" => {
            let glyph = if is_saved { "П" } else { "" };
            make_cell(col, w, String::new(), 0, 0.0, 0, Some(glyph))
        }
        "act_delete_disk" => {
            let glyph = if is_saved { "×" } else { "" };
            make_cell(col, w, String::new(), 5, 0.0, 0, Some(glyph))
        }
        _ => make_cell(col, w, "—".into(), 0, 0.0, 0, None),
    })
}

fn accumulate_track_summary(summary: &mut SummaryComputeInput, t: &MusicTrack, is_seeding: bool) {
    summary.total_bytes = summary.total_bytes.saturating_add(t.file_size);
    summary.total_duration_secs = summary.total_duration_secs.saturating_add(t.duration_ms / 1000);
    if t.is_hires_or_flac() {
        summary.flac_count += 1;
    } else {
        summary.mp3_count += 1;
    }
    if is_seeding {
        summary.active_tasks += 1;
    }
}

pub fn sync_music_table_rows_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let tab_id = ctrl.zones.current_tab_id();
    let norm = normalize_managed_tab_id(&tab_id);
    let cfg = ctrl.zones.config_for_tab(norm);
    let vp_w = ctrl.shell.last_viewport_width.lock().map(|w| *w).unwrap_or(1120);
    let chip = ui.global::<ArgusZonesState>().get_music_filter_chip();
    let checked_set: HashSet<String> = ctrl.shell.selected_rows.lock().map(|s| s.clone()).unwrap_or_default();
    let expanded: HashSet<String> = ctrl.zones.expanded_trees.lock().map(|s| s.clone()).unwrap_or_default();
    let cur_id = ctrl.music.current_track.lock().ok().and_then(|g| g.as_ref().map(|t| t.id.clone())).unwrap_or_default();
    let seeding_ids: HashSet<String> = ctrl.downloads.music_seeding_tasks.lock().map(|m| m.keys().cloned().collect()).unwrap_or_default();
    let temp_id = ctrl.music.prefetched_file.lock().ok().and_then(|g| g.as_ref().map(|(id, _)| id.clone())).unwrap_or_default();
    let rqbit_ok = ctrl.downloads.rqbit.is_available();

    let mut summary = SummaryComputeInput::default();
    let mut br_sum: u64 = 0;
    let mut br_cnt: u64 = 0;

    let rows = match norm {
        TAB_MUSIC | TAB_MY_MUSIC | TAB_MY_WAVE | TAB_MY_WAVE_SUB | TAB_MUSIC_SEARCH => {
            let src_tracks = if norm == TAB_MUSIC_SEARCH {
                ctrl.music.direct_search_tracks.lock().map(|g| g.clone()).unwrap_or_default()
            } else {
                ctrl.music.wave_tracks.lock().map(|g| g.clone()).unwrap_or_default()
            };
            let mut out = Vec::new();
            for (idx, t) in src_tracks.iter().enumerate() {
                let is_saved = !t.saved_path.is_empty() && Path::new(&t.saved_path).is_file();
                let is_seeding = seeding_ids.contains(&t.id);
                let is_temp = !is_saved && t.id == temp_id;
                if !matches_chip(chip, is_saved, is_seeding, t.is_hires_or_flac(), t.liked) {
                    continue;
                }
                let (clean, ed, raw) = split_music_clean_title_and_edition(&t.title, &t.artist, &t.file_name);
                let can_seed = rqbit_ok && is_saved && !t.torrent_hash.trim().is_empty();
                let playing = !cur_id.is_empty() && t.id == cur_id;
                let cells = map_music_track_cells(t, idx + 1, &cfg, vp_w, is_saved, is_temp, is_seeding, can_seed, playing, &ed, &raw);
                accumulate_track_summary(&mut summary, t, is_seeding);
                if t.bitrate_kbps > 0 { br_sum += t.bitrate_kbps as u64; br_cnt += 1; }
                out.push(make_row(t.id.clone(), out.len() as i32, clean, "music", false, checked_set.contains(&t.id), playing, false, false, 0, cells));
            }
            summary.record_count = out.len();
            out
        }
        TAB_MUSIC_TOP_CHART => {
            let chart = ctrl.music.top_chart.lock().map(|g| g.clone()).unwrap_or_default();
            let mut out = Vec::with_capacity(chart.len());
            for (idx, item) in chart.iter().enumerate() {
                let dur_txt = if item.duration_ms > 0 { format_music_duration(item.duration_ms) } else { "—".into() };
                summary.total_duration_secs += item.duration_ms / 1000;
                let row_id = format!("chart:{idx}");
                let (clean, ed, _) = split_music_clean_title_and_edition(&item.title, &item.artist, "");
                let cells = split_cells(&cfg, vp_w, |col, w| match col {
                    "position" => make_cell(col, w, item.rank.to_string(), 0, 0.0, 0, None),
                    "artist" => make_cell(col, w, item.artist.clone(), 0, 0.0, 0, None),
                    "edition" => make_cell(col, w, if ed.is_empty() { "—".into() } else { ed.clone() }, 0, 0.0, 0, None),
                    "duration" => make_cell(col, w, dur_txt.clone(), 0, 0.0, 0, None),
                    "audio_source" => make_cell(col, w, item.source.clone(), 0, 0.0, 0, None),
                    "audio_cache" => make_cell(col, w, "Только онлайн".into(), 4, 0.0, 0, None),
                    _ => make_cell(col, w, "—".into(), 0, 0.0, 0, None),
                });
                out.push(make_row(row_id, idx as i32, clean, "music", false, false, false, false, false, 0, cells));
            }
            summary.record_count = out.len();
            out
        }
        TAB_MUSIC_TOP_TRACKERS => {
            let rels = ctrl.music.top_releases.lock().map(|g| g.clone()).unwrap_or_default();
            let mut out = Vec::with_capacity(rels.len());
            for (idx, r) in rels.iter().enumerate() {
                if chip == 3 && !r.format_tag.to_ascii_uppercase().contains("FLAC") {
                    continue;
                }
                let (heat_s, heat_k, fmt_sem) = music_audio_heat(&r.format_tag, 0);
                summary.total_bytes = summary.total_bytes.saturating_add(r.size_bytes);
                summary.max_seeds = summary.max_seeds.max(r.seeds as u32);
                let (clean, ed, _) = split_music_clean_title_and_edition(&r.title, "", "");
                let cells = split_cells(&cfg, vp_w, |col, w| match col {
                    "release" => make_cell(col, w, if ed.is_empty() { r.title.clone() } else { ed.clone() }, 0, 0.0, 0, None),
                    "audio_codec" => make_cell(col, w, r.format_tag.clone(), fmt_sem, heat_s, heat_k, None),
                    "seeds" => make_cell(col, w, r.seeds.to_string(), if r.seeds > 20 { 3 } else { 0 }, (r.seeds as f32 / 200.0).min(1.0), 1, None),
                    "leechers" => make_cell(col, w, r.peers.to_string(), 0, 0.0, 0, None),
                    "tracker" => make_cell(col, w, r.provider.clone(), 0, 0.0, 0, None),
                    "size" => make_cell(col, w, if r.size_bytes > 0 { format_bytes(r.size_bytes) } else { "—".into() }, 0, 0.0, 0, None),
                    _ => make_cell(col, w, "—".into(), 0, 0.0, 0, None),
                });
                out.push(make_row(r.id.clone(), idx as i32, clean, "music", false, false, false, false, false, 0, cells));
            }
            summary.record_count = out.len();
            out
        }
        TAB_MY_TRACKS => {
            let lib = ctrl.music.library.lock().map(|g| g.clone()).unwrap_or_default();
            // Collapse duplicate formats (FLAC / MP3 320 / MP3 128) of the same track under 1 expandable row!
            let mut groups: BTreeMap<String, Vec<(usize, String, String, String)>> = BTreeMap::new();
            for (i, t) in lib.iter().enumerate() {
                let is_saved = !t.saved_path.is_empty() && Path::new(&t.saved_path).is_file();
                let is_seeding = seeding_ids.contains(&t.id);
                if !matches_chip(chip, is_saved, is_seeding, t.is_hires_or_flac(), t.liked) {
                    continue;
                }
                let (clean, ed, raw) = split_music_clean_title_and_edition(&t.title, &t.artist, &t.file_name);
                let gkey = music_track_group_key(&t.artist, &clean);
                groups.entry(gkey).or_default().push((i, clean, ed, raw));
            }
            let mut out = Vec::new();
            for (gkey, entries) in groups {
                let is_parent = entries.len() > 1;
                let parent_id = lib[entries[0].0].id.clone();
                let is_exp = expanded.contains(&gkey) || expanded.contains(&parent_id);
                for (pos, (i, clean, ed, raw)) in entries.into_iter().enumerate() {
                    if is_parent && pos > 0 && !is_exp {
                        continue;
                    }
                    let t = &lib[i];
                    let is_saved = !t.saved_path.is_empty() && Path::new(&t.saved_path).is_file();
                    let is_seeding = seeding_ids.contains(&t.id);
                    let is_temp = !is_saved && t.id == temp_id;
                    let can_seed = rqbit_ok && is_saved && !t.torrent_hash.trim().is_empty();
                    let playing = !cur_id.is_empty() && t.id == cur_id;
                    let cells = map_music_track_cells(t, i + 1, &cfg, vp_w, is_saved, is_temp, is_seeding, can_seed, playing, &ed, &raw);
                    accumulate_track_summary(&mut summary, t, is_seeding);
                    if t.bitrate_kbps > 0 { br_sum += t.bitrate_kbps as u64; br_cnt += 1; }
                    let depth = if is_parent && pos > 0 { 1 } else { 0 };
                    out.push(make_row(t.id.clone(), out.len() as i32, clean, "music", false, checked_set.contains(&t.id), playing, is_parent && pos == 0, is_exp, depth, cells));
                }
            }
            summary.record_count = out.len();
            out
        }
        TAB_QUEUE => {
            let queue = ctrl.music.queue.lock().map(|q| q.iter().cloned().collect::<Vec<_>>()).unwrap_or_default();
            let mut out = Vec::with_capacity(queue.len());
            for (idx, t) in queue.iter().enumerate() {
                let is_saved = !t.saved_path.is_empty() && Path::new(&t.saved_path).is_file();
                let is_seeding = seeding_ids.contains(&t.id);
                let is_temp = !is_saved && t.id == temp_id;
                let (clean, ed, raw) = split_music_clean_title_and_edition(&t.title, &t.artist, &t.file_name);
                let can_seed = rqbit_ok && is_saved && !t.torrent_hash.trim().is_empty();
                let cells = map_music_track_cells(t, idx + 1, &cfg, vp_w, is_saved, is_temp, is_seeding, can_seed, false, &ed, &raw);
                accumulate_track_summary(&mut summary, t, is_seeding);
                if t.bitrate_kbps > 0 { br_sum += t.bitrate_kbps as u64; br_cnt += 1; }
                out.push(make_row(t.id.clone(), idx as i32, clean, "music", false, false, false, false, false, 0, cells));
            }
            summary.record_count = out.len();
            out
        }
        TAB_MUSIC_PLAYLISTS | TAB_MY_WAVE_ALL_PLAYLISTS => {
            let list = ctrl.db.list_custom_music_playlists().unwrap_or_default();
            let mut out = Vec::with_capacity(list.len());
            for (idx, p) in list.iter().enumerate() {
                let cells = split_cells(&cfg, vp_w, |col, w| match col {
                    "media_type" => make_cell(col, w, "Плейлист".into(), 0, 0.0, 0, None),
                    "curator" => make_cell(col, w, if p.source_url.is_empty() { "Пользователь".into() } else { "M3U".into() }, 0, 0.0, 0, None),
                    "files_count" => make_cell(col, w, p.track_count.to_string(), 0, 0.0, 0, None),
                    "description" => make_cell(col, w, if p.source_url.is_empty() { "—".into() } else { p.source_url.clone() }, 4, 0.0, 0, None),
                    _ => make_cell(col, w, "—".into(), 0, 0.0, 0, None),
                });
                out.push(make_row(p.id.clone(), idx as i32, p.name.clone(), "folder", false, false, false, false, false, 0, cells));
            }
            summary.record_count = out.len();
            out
        }
        _ => Vec::new(),
    };

    if br_cnt > 0 {
        summary.avg_bitrate_kbps = (br_sum / br_cnt) as u32;
    }
    let ctx = header_context_ru(norm, summary.record_count, "");
    ui.global::<ArgusZonesState>().set_music_context_line(SharedString::from(ctx));
    if let Ok(mut g) = ctrl.shell.last_summary_input.lock() {
        *g = summary;
    }
    ui.global::<UnifiedTableState>()
        .set_rows(ModelRc::new(VecModel::from(rows)));
}
