//! Live real-data row mapper for Step 3 `UnifiedTableV2` (`TabArgusShell`).
//! Converts existing Slint models (`SearchState.results`, `MainWindow.torrents`,
//! `DownloadsState.items`, `HistoryState.entries`, `PlaylistsState.playlists`)
//! into `Vec<ArgusTableRowData>` matching the active tab's independent `TableV2Config`.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use torrserver_core::{
    find_column_spec, header_context_ru, normalize_managed_tab_id, split_clean_title_and_release,
    ColumnPin, SummaryComputeInput, TableV2Config, TAB_ALL_PLAYLISTS, TAB_FAVORITES, TAB_HISTORY,
    TAB_OFFLINE_DOWNLOADS, TAB_OFFLINE_DOWNLOADS_SEARCH, TAB_RELEASES, TAB_SEARCH,
    TAB_SEARCH_AND_TOP, TAB_TOP,
};
use torrserver_ui::slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    ArgusCellVal, ArgusTableRowData, ArgusZonesState, DetailsState, DownloadsState, HistoryState,
    MainWindow, PlaylistsState, SearchState, UnifiedTableState,
};

use crate::viewmodel::AppController;

fn make_cell(
    col_id: &str,
    width_px: i32,
    text: String,
    semantic: i32,
    heat_strength: f32,
    heat_kind: i32,
    progress: f32,
) -> ArgusCellVal {
    let spec = find_column_spec(col_id);
    let is_action = spec.is_some_and(|s| s.is_action());
    let glyph = spec.map(|s| s.action_glyph).unwrap_or("");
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
        progress,
        editable: spec.is_some_and(|s| s.editable),
        rating_stars: 0,
    }
}

fn split_cells<F>(cfg: &TableV2Config, vp_w: i32, mut val_fn: F) -> (Vec<ArgusCellVal>, Vec<ArgusCellVal>, Vec<ArgusCellVal>)
where
    F: FnMut(&str, i32) -> ArgusCellVal,
{
    let effective = cfg.effective_visible_columns(vp_w);
    let (mut left, mut mid, mut right) = (Vec::new(), Vec::new(), Vec::new());
    for col in effective {
        let cell = if col.id == "title" {
            make_cell(&col.id, col.width_px, String::new(), 0, 0.0, 0, -1.0)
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

fn make_row(
    row_id: String,
    row_index: i32,
    clean_title: String,
    type_glyph: &str,
    has_thumb: bool,
    thumb: torrserver_ui::slint::Image,
    selected: bool,
    checked: bool,
    progress: f32,
    is_tree_parent: bool,
    tree_expanded: bool,
    tree_depth: i32,
    cells: (Vec<ArgusCellVal>, Vec<ArgusCellVal>, Vec<ArgusCellVal>),
) -> ArgusTableRowData {
    ArgusTableRowData {
        row_id: SharedString::from(row_id),
        row_index,
        clean_title: SharedString::from(clean_title),
        type_glyph: SharedString::from(type_glyph),
        has_thumb,
        thumb,
        selected,
        checked,
        progress,
        progress_color_kind: if progress >= 1.0 { 1 } else { 2 },
        is_group_header: false,
        group_label: SharedString::default(),
        group_meta: SharedString::default(),
        group_collapsed: false,
        is_tree_parent,
        tree_expanded,
        tree_depth,
        is_skeleton: false,
        ambient_tint: Color::from_argb_u8(0, 0, 0, 0),
        left_cells: ModelRc::new(VecModel::from(cells.0)),
        mid_cells: ModelRc::new(VecModel::from(cells.1)),
        right_cells: ModelRc::new(VecModel::from(cells.2)),
    }
}

fn parse_u32_prefix(s: &str) -> u32 {
    s.split(|c: char| !c.is_ascii_digit())
        .find(|p| !p.is_empty())
        .and_then(|p| p.parse::<u32>().ok())
        .unwrap_or(0)
}

fn strip_prefix_trim(s: &str, prefixes: &[&str]) -> String {
    let mut cur = s.trim();
    for p in prefixes {
        if let Some(rest) = cur.strip_prefix(p) {
            cur = rest.trim();
        }
    }
    if cur.is_empty() {
        "—".to_string()
    } else {
        cur.to_string()
    }
}

fn split_seeds_and_peers(raw: &str) -> (String, String) {
    let clean = strip_prefix_trim(raw, &["Сиды:", "Сиды", "Пиры:", "Пиры"]);
    if let Some((a, b)) = clean.split_once('/') {
        let sa = a.trim();
        let sb = b.trim();
        (
            if sa.is_empty() { "—".to_string() } else { sa.to_string() },
            if sb.is_empty() { "—".to_string() } else { sb.to_string() },
        )
    } else {
        (clean, "—".to_string())
    }
}

pub fn sync_tab_table_rows_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let tab_id = ctrl.zones.current_tab_id();
    let norm = normalize_managed_tab_id(&tab_id);
    let cfg = ctrl.zones.config_for_tab(norm);
    let vp_w = ctrl.shell.last_viewport_width.lock().map(|w| *w).unwrap_or(1120);
    let checked_set: HashSet<String> = ctrl
        .shell
        .selected_rows
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let expanded: HashSet<String> = ctrl
        .zones
        .expanded_trees
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();

    let mut summary = SummaryComputeInput::default();
    let rows = match norm {
        TAB_SEARCH_AND_TOP | TAB_SEARCH | TAB_TOP => {
            let ss = ui.global::<SearchState>();
            let model = ss.get_results();
            let sel = ss.get_selected_id().to_string();
            let mut out = Vec::with_capacity(model.row_count());
            for i in 0..model.row_count() {
                let Some(item) = model.row_data(i) else { continue };
                let (clean, rel) = split_clean_title_and_release(&item.title, None, None);
                let (seeds_str, peers_str) = split_seeds_and_peers(item.seeds_text.as_str());
                let seeds = parse_u32_prefix(&seeds_str);
                summary.max_seeds = summary.max_seeds.max(seeds);
                let id_s = item.id.to_string();
                let checked = checked_set.contains(&id_s);
                let cells = split_cells(&cfg, vp_w, |col, w| match col {
                    "release" => make_cell(col, w, rel.clone(), 0, 0.0, 0, -1.0),
                    "seeds" => make_cell(col, w, seeds_str.clone(), if seeds > 50 { 3 } else { 0 }, (seeds as f32 / 500.0).min(1.0), 1, -1.0),
                    "leechers" | "peers" => make_cell(col, w, peers_str.clone(), 0, 0.0, 0, -1.0),
                    "date" => make_cell(col, w, item.date_text.to_string(), 0, 0.0, 0, -1.0),
                    "tracker" => make_cell(col, w, item.provider.to_string(), 0, 0.0, 0, -1.0),
                    "library" => make_cell(col, w, if item.in_library { "✓".into() } else { "—".into() }, if item.in_library { 1 } else { 4 }, 0.0, 0, -1.0),
                    "kp" => make_cell(col, w, strip_prefix_trim(item.rating_kp.as_str(), &["КП"]), 3, 0.0, 1, -1.0),
                    "imdb" => make_cell(col, w, strip_prefix_trim(item.rating_imdb.as_str(), &["IMDb"]), 2, 0.0, 3, -1.0),
                    "quality" => make_cell(col, w, item.quality_badge.to_string(), 2, 0.0, 4, -1.0),
                    "size" => make_cell(col, w, item.size_text.to_string(), 0, 0.0, 0, -1.0),
                    "act_favorite" => {
                        let mut c = make_cell(col, w, String::new(), if item.favorite { 3 } else { 0 }, 0.0, 0, -1.0);
                        c.action_glyph = SharedString::from(if item.favorite { "★" } else { "☆" });
                        c
                    }
                    _ => make_cell(col, w, String::new(), 0, 0.0, 0, -1.0),
                });
                out.push(make_row(id_s.clone(), i as i32, clean, "film", item.has_poster, item.poster_image, id_s == sel, checked, -1.0, false, false, 0, cells));
            }
            summary.record_count = out.len();
            let ctx = header_context_ru(norm, out.len(), ss.get_provider_summary().as_str());
            ui.global::<ArgusZonesState>().set_search_context_line(SharedString::from(ctx));
            out
        }
        TAB_RELEASES => {
            let model = ui.get_torrents();
            let sel_h = ui.global::<DetailsState>().get_selected_hash().to_string();
            let added_at_map: std::collections::HashMap<String, i64> = ctrl
                .engine
                .live_torrents
                .lock()
                .map(|g| g.iter().map(|t| (t.hash.trim().to_ascii_lowercase(), t.added_at)).collect())
                .unwrap_or_default();
            let mut out = Vec::with_capacity(model.row_count());
            for i in 0..model.row_count() {
                let Some(item) = model.row_data(i) else { continue };
                let (clean, rel) = split_clean_title_and_release(&item.title, None, None);
                let h = item.hash.to_string();
                let checked = checked_set.contains(&h);
                let prog = item.progress.clamp(0.0, 1.0);
                let (seeds_str, peers_str) = split_seeds_and_peers(item.peers_text.as_str());
                let seeds = parse_u32_prefix(&seeds_str);
                summary.max_seeds = summary.max_seeds.max(seeds);
                let is_sel = if sel_h.is_empty() { item.is_active } else { h.eq_ignore_ascii_case(&sel_h) };
                let date_ts = added_at_map.get(&h.trim().to_ascii_lowercase()).copied().unwrap_or(0);
                let date_str = crate::table_rows::format_unix_short(date_ts);
                let cells = split_cells(&cfg, vp_w, |col, w| match col {
                    "release" => make_cell(col, w, rel.clone(), 0, 0.0, 0, -1.0),
                    "seeds" => make_cell(col, w, seeds_str.clone(), if seeds > 50 { 3 } else { 0 }, (seeds as f32 / 500.0).min(1.0), 1, -1.0),
                    "peers" | "leechers" => make_cell(col, w, peers_str.clone(), 0, 0.0, 0, -1.0),
                    "tracker" => make_cell(col, w, item.tracker.to_string(), 0, 0.0, 0, -1.0),
                    "date" => make_cell(col, w, date_str.clone(), 0, 0.0, 0, -1.0),
                    "playlist" => make_cell(col, w, item.playlists_label.to_string(), 0, 0.0, 0, -1.0),
                    "library" => make_cell(col, w, "✓".into(), 1, 0.0, 0, -1.0),
                    "watched" => make_cell(col, w, if item.is_watched { "✓".into() } else { "—".into() }, if item.is_watched { 1 } else { 4 }, 0.0, 0, -1.0),
                    "kp" => make_cell(col, w, strip_prefix_trim(item.rating_kp.as_str(), &["КП"]), 3, 0.0, 1, -1.0),
                    "imdb" => make_cell(col, w, strip_prefix_trim(item.rating_imdb.as_str(), &["IMDb"]), 2, 0.0, 3, -1.0),
                    "quality" => make_cell(col, w, item.quality_badge.to_string(), 2, 0.0, 4, -1.0),
                    "speed_dl" => make_cell(col, w, item.speed_text.to_string(), if item.is_active { 1 } else { 0 }, 0.0, 5, -1.0),
                    "speed_ul" => make_cell(col, w, item.up_speed_text.to_string(), 0, 0.0, 0, -1.0),
                    "size" => make_cell(col, w, item.size_text.to_string(), 0, 0.0, 0, -1.0),
                    "ram" => make_cell(col, w, strip_prefix_trim(item.cache_text.as_str(), &["RAM"]), 0, 0.0, 0, -1.0),
                    "progress" => make_cell(col, w, item.pct_text.to_string(), if item.is_active { 2 } else { 0 }, 0.0, 0, prog),
                    _ => make_cell(col, w, String::new(), 0, 0.0, 0, -1.0),
                });
                out.push(make_row(h, i as i32, clean, if item.is_series { "tv" } else { "film" }, item.has_poster, item.poster_image, is_sel, checked, if item.is_active { prog } else { -1.0 }, false, false, 0, cells));
            }
            summary.record_count = out.len();
            let ctx = header_context_ru(norm, out.len(), "");
            ui.global::<ArgusZonesState>().set_releases_context_line(SharedString::from(ctx));
            out
        }
        TAB_OFFLINE_DOWNLOADS | TAB_OFFLINE_DOWNLOADS_SEARCH => {
            let ds = ui.global::<DownloadsState>();
            let insp_id = ds.get_insp_id().to_string();
            let model = ds.get_items();
            // Group duplicate titles (e.g. 1080p vs 2160p) into expandable sub-rows!
            let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
            let mut titles = Vec::with_capacity(model.row_count());
            for i in 0..model.row_count() {
                let t = model.row_data(i).map(|x| split_clean_title_and_release(&x.title, None, None).0).unwrap_or_default();
                groups.entry(t.to_lowercase()).or_default().push(i);
                titles.push(t);
            }
            let mut out = Vec::with_capacity(model.row_count());
            for (g_key, idxs) in groups {
                let is_parent = idxs.len() > 1;
                let is_exp = expanded.contains(&g_key);
                for (pos, &i) in idxs.iter().enumerate() {
                    if is_parent && pos > 0 && !is_exp {
                        continue;
                    }
                    let Some(item) = model.row_data(i) else { continue };
                    let id_s = item.id.to_string();
                    let finished = item.progress >= 0.999;
                    let prog = item.progress.clamp(0.0, 1.0);
                    if !finished {
                        summary.active_tasks += 1;
                    }
                    if item.watched {
                        summary.watched_count += 1;
                    }
                    let depth = if is_parent && pos > 0 { 1 } else { 0 };
                    let cells = split_cells(&cfg, vp_w, |col, w| match col {
                        "position" => make_cell(col, w, format!("{}", item.priority_rank), 0, 0.0, 0, -1.0),
                        "status" => make_cell(col, w, item.status_label.to_string(), if finished { 1 } else { 2 }, 0.0, 0, -1.0),
                        "engine" => make_cell(col, w, item.backend_label.to_string(), 0, 0.0, 0, -1.0),
                        "dl_of_size" => make_cell(col, w, item.size_text.to_string(), 0, 0.0, 0, -1.0),
                        "progress" => make_cell(col, w, format!("{:.0}%", prog * 100.0), if finished { 1 } else { 2 }, 0.0, 0, prog),
                        "speed_dl" => make_cell(col, w, item.speed_text.to_string(), 1, 0.0, 5, -1.0),
                        "speed_ul" => make_cell(col, w, item.upload_speed_text.to_string(), 0, 0.0, 0, -1.0),
                        "uploaded_total" => make_cell(col, w, item.uploaded_text.to_string(), 0, 0.0, 0, -1.0),
                        "ratio" => make_cell(col, w, item.ratio_text.to_string(), 0, 0.0, 0, -1.0),
                        "watched" => make_cell(col, w, if item.watched { "✓".into() } else { "—".into() }, if item.watched { 1 } else { 4 }, 0.0, 0, -1.0),
                        "act_play" => {
                            let mut c = make_cell(col, w, String::new(), if finished { 1 } else { 0 }, 0.0, 0, -1.0);
                            c.action_glyph = SharedString::from(if finished { "▶" } else { "▷" });
                            c
                        }
                        "act_pause" => {
                            let paused = item.status.as_str() == "paused";
                            let mut c = make_cell(col, w, String::new(), if paused { 3 } else { 0 }, 0.0, 0, -1.0);
                            c.action_glyph = SharedString::from(if paused { "▶" } else { "||" });
                            c
                        }
                        "act_seed" => {
                            let seeding = item.status.as_str() == "seeding";
                            let mut c = make_cell(col, w, String::new(), if seeding { 2 } else { 0 }, 0.0, 0, -1.0);
                            c.action_glyph = SharedString::from(if seeding { "■" } else { "↑↓" });
                            c
                        }
                        "act_watched" => make_cell(col, w, String::new(), if item.watched { 1 } else { 0 }, 0.0, 0, -1.0),
                        _ => make_cell(col, w, String::new(), 0, 0.0, 0, -1.0),
                    });
                    let row_prog = if finished { -1.0 } else { prog };
                    let is_sel = !insp_id.is_empty() && id_s == insp_id;
                    out.push(make_row(id_s, i as i32, titles[i].clone(), "download", false, Default::default(), is_sel, item.selected, row_prog, is_parent && pos == 0, is_exp, depth, cells));
                }
            }
            summary.record_count = out.len();
            let free = ds.get_free_space_text();
            let ctx = header_context_ru(norm, out.len(), &format!("· Свободно: {free}"));
            ui.global::<ArgusZonesState>().set_downloads_context_line(SharedString::from(ctx));
            out
        }
        TAB_HISTORY | TAB_FAVORITES => {
            let hs = ui.global::<HistoryState>();
            let model = hs.get_entries();
            let mut out = Vec::with_capacity(model.row_count());
            for i in 0..model.row_count() {
                let Some(item) = model.row_data(i) else { continue };
                let (clean, rel) = split_clean_title_and_release(&item.title, None, None);
                let h = item.hash.to_string();
                let cells = split_cells(&cfg, vp_w, |col, w| match col {
                    "release" => make_cell(col, w, rel.clone(), 0, 0.0, 0, -1.0),
                    "tracker" => make_cell(col, w, item.tracker.to_string(), 0, 0.0, 0, -1.0),
                    "size" => make_cell(col, w, item.size_text.to_string(), 0, 0.0, 0, -1.0),
                    "launch_count" => make_cell(col, w, item.plays_text.to_string(), 0, 0.0, 0, -1.0),
                    "date" => make_cell(col, w, item.plays_text.to_string(), 0, 0.0, 0, -1.0),
                    "act_favorite" => {
                        let mut c = make_cell(col, w, String::new(), if item.favorite { 3 } else { 0 }, 0.0, 0, -1.0);
                        c.action_glyph = SharedString::from(if item.favorite { "★" } else { "☆" });
                        c
                    }
                    _ => make_cell(col, w, "—".into(), 0, 0.0, 0, -1.0),
                });
                out.push(make_row(h, i as i32, clean, "history", false, Default::default(), false, false, -1.0, false, false, 0, cells));
            }
            summary.record_count = out.len();
            let ctx = header_context_ru(norm, out.len(), "");
            ui.global::<ArgusZonesState>().set_history_context_line(SharedString::from(ctx));
            out
        }
        TAB_ALL_PLAYLISTS => {
            let ps = ui.global::<PlaylistsState>();
            let model = ps.get_playlists();
            let mut out = Vec::with_capacity(model.row_count());
            for i in 0..model.row_count() {
                let Some(item) = model.row_data(i) else { continue };
                let id_s = item.id.to_string();
                let cells = split_cells(&cfg, vp_w, |col, w| match col {
                    "files_count" => make_cell(col, w, item.count.to_string(), 0, 0.0, 0, -1.0),
                    "curator" => make_cell(col, w, if item.is_system { "Система".into() } else { "Пользователь".into() }, 0, 0.0, 0, -1.0),
                    _ => make_cell(col, w, "—".into(), 0, 0.0, 0, -1.0),
                });
                out.push(make_row(id_s, i as i32, item.name.to_string(), "folder", false, Default::default(), item.active, false, -1.0, false, false, 0, cells));
            }
            summary.record_count = out.len();
            out
        }
        _ => Vec::new(),
    };

    if !cfg.sort_stack.is_empty() {
        crate::table_sort_helper::sort_argus_rows(&mut rows, &cfg.sort_stack);
    }

    if let Ok(mut g) = ctrl.shell.last_summary_input.lock() {
        *g = summary;
    }
    ui.global::<UnifiedTableState>()
        .set_rows(ModelRc::new(VecModel::from(rows)));
}
