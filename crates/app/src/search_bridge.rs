use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;
use torrserver_core::{
    build_all_versions_query, build_magnet_with_trackers,
    filter_and_sort_search_results_with_genres, is_likely_non_video_release, matches_custom_genre,
    matches_search_kind, SearchGenreFilter, SearchKindFilter, SearchProviderFilter,
    SearchQualityFilter, SearchSort, SearchTopPeriod,
};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, SearchResultRow, SearchState};

use crate::details_state::now_unix_secs;
use crate::history_bridge::{persist_history_async, push_history_to_ui};
use crate::link_opener::open_configured_url;
use crate::search_add::{
    add_search_result_action, seed_search_results_metadata, spawn_search_batch_enrichment,
    SearchAddAfterAction,
};
use crate::search_preview_bridge::resolve_search_cache_key;
use crate::search_row_builder::{apply_genre_filter_by_name, clear_genre_filters_in_ui};
use crate::search_state::{
    build_results_genre_map, ensure_cached_genres_loaded_async, format_genre_filter_status_note,
    index_to_genre_filter, index_to_kind_filter, index_to_provider_filter,
    index_to_quality_filter, index_to_search_sort,
};
use crate::search_webview::launch_rutracker_webview_action;
use crate::sync_security_bridge::persist_secret_mutation;
use crate::ui_sync::push_logs_to_ui;
use crate::viewmodel::AppController;
use crate::vpn_bridge::{run_search_with_vpn_failover, run_top_period_with_vpn_failover};

pub use crate::search_config_bridge::push_search_config_to_ui;

pub fn push_search_results_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let mut raw = ctrl
        .search
        .raw_results
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let q_filter = ctrl.search.quality_filter.lock().map(|g| *g).unwrap_or(SearchQualityFilter::All);
    let g_filter = ctrl.search.genre_filter.lock().map(|g| *g).unwrap_or(SearchGenreFilter::All);
    let custom_genre = ctrl.search.custom_genre_filter.lock().map(|g| g.clone()).unwrap_or_default();
    let kind_filter = ctrl.search.kind_filter.lock().map(|g| *g).unwrap_or(SearchKindFilter::All);
    let p_filter = ctrl.search.provider_filter.lock().map(|g| *g).unwrap_or(SearchProviderFilter::All);
    let sort = ctrl.search.sort_mode.lock().map(|g| *g).unwrap_or(SearchSort::Seeds);

    let (simple_mode, scope) = ctrl
        .settings
        .lock()
        .map(|s| (s.simple_mode, s.metadata.search_preview_scope))
        .unwrap_or_default();
    let posters_dir = &ctrl.storage.paths.posters_dir;
    for r in &mut raw {
        if r.rating_kp.is_none() || r.rating_imdb.is_none() {
            let key = resolve_search_cache_key(posters_dir, r, scope);
            let ih = r.infohash.trim().to_ascii_lowercase();
            let (rk, ri) = if !ih.is_empty() {
                let by_ih = ctrl.details.get_card_rating(&ih);
                if by_ih.0.is_some() || by_ih.1.is_some() { by_ih } else { ctrl.details.get_card_rating(&key) }
            } else {
                ctrl.details.get_card_rating(&key)
            };
            if r.rating_kp.is_none() { r.rating_kp = rk; }
            if r.rating_imdb.is_none() { r.rating_imdb = ri; }
        }
    }
    let has_genre_filter = g_filter != SearchGenreFilter::All || !custom_genre.trim().is_empty();
    let genres_map = if !has_genre_filter {
        std::collections::HashMap::new()
    } else {
        build_results_genre_map(ctrl, &raw, scope)
    };
    let mut visible = filter_and_sort_search_results_with_genres(
        &raw, q_filter, g_filter, p_filter, sort, &genres_map,
    );
    if !custom_genre.trim().is_empty() {
        visible.retain(|r| {
            let meta_g = genres_map.get(&r.id.to_ascii_lowercase()).map(|v| v.as_slice()).unwrap_or(&[]);
            matches_custom_genre(r, meta_g, &custom_genre)
        });
    }
    visible.retain(|r| {
        !is_likely_non_video_release(&r.title) && matches_search_kind(r, kind_filter)
    });
    if simple_mode {
        visible = torrserver_core::curate_for_simple_mode(visible, sort);
    }
    let history = ctrl.history.store.lock().unwrap_or_else(|e| e.into_inner());
    let live_hashes: HashSet<String> = ctrl
        .engine
        .live_torrents
        .lock()
        .map(|g| g.iter().map(|t| t.hash.to_ascii_lowercase()).collect())
        .unwrap_or_default();

    crate::table_bridge::push_search_table_rows(ctrl, ui, &visible, &history, &live_hashes, simple_mode);

    let rows: Vec<SearchResultRow> = visible
        .iter()
        .enumerate()
        .map(|(idx, r)| {
            let mut row = crate::search_preview_bridge::build_search_result_row(ctrl, r, &history, &live_hashes);
            if simple_mode && idx < 3 && r.seeds >= 3 && !row.is_dead {
                row.advice_badge = SharedString::from("★ Лучший выбор");
                row.advice_kind = 1;
            }
            row
        })
        .collect();

    let ss = ui.global::<SearchState>();
    let sel_id = ctrl.search.current_selected_id();
    if !sel_id.is_empty() {
        if let Some(sel_row) = rows.iter().find(|row| row.id.as_str() == sel_id) {
            ss.set_selected_favorite(sel_row.favorite);
            ss.set_selected_in_library(sel_row.in_library);
        }
    }
    if has_genre_filter {
        if let Some(note) = format_genre_filter_status_note(ctrl, g_filter, &custom_genre, rows.len(), genres_map.len(), raw.len()) {
            ss.set_status_note(SharedString::from(note));
        }
    }
    ss.set_results(ModelRc::new(VecModel::from(rows)));
}

pub fn wire_search_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    crate::search_config_bridge::wire_search_config_callbacks(ctrl, ui);
    crate::search_preview_bridge::wire_search_preview_callbacks(ctrl, ui);
    let ss = ui.global::<SearchState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_submit_search(move |query| {
            let q = query.trim().to_string();
            if q.is_empty() {
                return;
            }
            if let Some(win) = w.upgrade() {
                let s = win.global::<SearchState>();
                s.set_mode(0);
                s.set_loading(true);
                s.set_provider_summary(SharedString::from(""));
                s.set_status_note(SharedString::from("Поиск по RuTor / RuTracker / JacRed..."));
            }
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            let q_tr = q.clone();
            crate::activity_traces::spawn_traced(&c, "Поиск", format!("Поиск: {q_tr}"), "Агрегатор", move |scope| async move {
                let cfg = c_bg.settings.lock().map(|s| s.search.clone()).unwrap_or_default();
                let cookie = c_bg.search.current_cookie();
                let jacred_key = c_bg.search.current_jacred_api_key();
                let t0 = Instant::now();
                let mut outcome = run_search_with_vpn_failover(&c_bg, w_bg.clone(), &cfg, &cookie, &jacred_key, &q).await;
                if outcome.results.is_empty() {
                    scope.step(torrserver_core::ActivityStatus::Retry, "Поиск в локальном офлайн-индексе", "P2P Индекс", "");
                    let c_idx = Arc::clone(&c_bg);
                    let q_idx = q.clone();
                    let offline = tokio::task::spawn_blocking(move || c_idx.p2p.search_general_fallback(&q_idx, true, 60))
                        .await.unwrap_or_default();
                    if !offline.is_empty() {
                        outcome.provider_statuses.push(format!("Офлайн-индекс: {}", offline.len()));
                        outcome.results = offline;
                    }
                }
                let total_found = outcome.results.len();
                let summary_det = outcome.provider_statuses.join(" • ");
                c_bg.diag.record_slow_op(format!("Поиск «{q}»"), t0.elapsed().as_millis() as u64);
                finish_search_update(
                    &c_bg, &w_bg, outcome.results, outcome.warnings, outcome.provider_statuses,
                    outcome.corrected_query, outcome.smart_fallback_used, "Поиск",
                );
                let fin_st = if total_found > 0 { torrserver_core::ActivityStatus::Success } else { torrserver_core::ActivityStatus::Skipped };
                scope.finish(fin_st, format!("Найдено результатов: {total_found}"), "Поиск", summary_det);
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_load_top24(move || {
            let p = w.upgrade().map(|win| win.global::<SearchState>().get_top_period()).unwrap_or(0);
            trigger_top_period_load(&c, &w, p);
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_load_top_period(move |period_idx| trigger_top_period_load(&c, &w, period_idx));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_find_all_versions(move |id, only_4k| {
            let Some(res) = c.search.find_result(id.as_str()) else { return; };
            let clean_q = build_all_versions_query(&res.title);
            if clean_q.trim().is_empty() { return; }
            let q_idx = if only_4k { 1 } else { 0 };
            if let Ok(mut g) = c.search.quality_filter.lock() { *g = index_to_quality_filter(q_idx); }
            if let Some(win) = w.upgrade() {
                let s = win.global::<SearchState>();
                s.set_mode(0);
                s.set_quality_filter(q_idx);
                s.set_query(SharedString::from(clean_q.as_str()));
                s.invoke_submit_search(SharedString::from(clean_q));
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_ensure_initial_top24(move || {
            let has_results = c.search.raw_results.lock().map(|g| !g.is_empty()).unwrap_or(false);
            if has_results {
                return;
            }
            if let Some(win) = w.upgrade() {
                let s = win.global::<SearchState>();
                if s.get_loading() || s.get_initial_top24_requested() {
                    return;
                }
                s.set_initial_top24_requested(true);
                s.invoke_load_top24();
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_set_quality_filter(move |idx| {
            if let Ok(mut g) = c.search.quality_filter.lock() { *g = index_to_quality_filter(idx); }
            if let Some(win) = w.upgrade() { win.global::<SearchState>().set_quality_filter(idx); push_search_results_to_ui(&c, &win); }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_set_genre_filter(move |idx| {
            let next_filter = index_to_genre_filter(idx);
            if next_filter == SearchGenreFilter::All {
                if let Some(win) = w.upgrade() { clear_genre_filters_in_ui(&c, &win); push_search_results_to_ui(&c, &win); }
                return;
            }
            if let Ok(mut g) = c.search.genre_filter.lock() { *g = next_filter; }
            if let Ok(mut cg) = c.search.custom_genre_filter.lock() { cg.clear(); }
            ensure_cached_genres_loaded_async(&c, &w);
            if let Some(win) = w.upgrade() {
                let s = win.global::<SearchState>();
                s.set_genre_filter(idx);
                s.set_custom_genre_label(SharedString::from(""));
                push_search_results_to_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_select_genre_by_name(move |name| {
            if let Some(win) = w.upgrade() { apply_genre_filter_by_name(&c, &win, name.as_str()); }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_set_kind_filter(move |idx| {
            let kf = index_to_kind_filter(idx);
            if let Ok(mut g) = c.search.kind_filter.lock() { *g = kf; }
            if let Some(win) = w.upgrade() {
                win.global::<SearchState>().set_kind_filter(kf.as_index());
                push_search_results_to_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_toggle_video_only(move || {
            let next = !c.search.video_only.load(Ordering::Relaxed);
            c.search.video_only.store(next, Ordering::Relaxed);
            if let Some(win) = w.upgrade() {
                win.global::<SearchState>().set_video_only(next);
                push_search_results_to_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_set_provider_filter(move |idx| {
            if let Ok(mut g) = c.search.provider_filter.lock() { *g = index_to_provider_filter(idx); }
            if let Some(win) = w.upgrade() { win.global::<SearchState>().set_provider_filter(idx); push_search_results_to_ui(&c, &win); }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_set_sort_mode(move |idx| {
            if let Ok(mut g) = c.search.sort_mode.lock() { *g = index_to_search_sort(idx); }
            let (col, desc) = match idx {
                1 => (torrserver_core::TableColumnId::Size, true),
                2 => (torrserver_core::TableColumnId::Date, true),
                3 => (torrserver_core::TableColumnId::Title, false),
                4 => (torrserver_core::TableColumnId::Kp, true),
                5 => (torrserver_core::TableColumnId::Imdb, true),
                _ => (torrserver_core::TableColumnId::Seeds, true),
            };
            c.mutate_settings(|s| { s.table_config.sort_col = col; s.table_config.sort_desc = desc; });
            if let Some(win) = w.upgrade() {
                win.global::<SearchState>().set_sort_mode(idx);
                crate::table_bridge::sync_table_config_to_ui(&c, &win);
                push_search_results_to_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_toggle_provider(move |idx| {
            c.mutate_settings(|s| match idx {
                0 => s.search.enable_rutor = !s.search.enable_rutor,
                1 => s.search.enable_rutracker = !s.search.enable_rutracker,
                2 => s.search.enable_jacred = !s.search.enable_jacred,
                _ => {}
            });
            if let Some(win) = w.upgrade() { push_search_config_to_ui(&c, &win); }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_save_rutracker_config(move |proxy, cookie| {
            let proxy_str = proxy.trim().to_string();
            let cookie_str = cookie.trim().to_string();
            c.mutate_settings(|s| s.search.rutracker_proxy = proxy_str.clone());
            if let Ok(mut g) = c.search.rutracker_cookie.lock() { *g = cookie_str.clone(); }
            persist_secret_mutation(&c, |b| b.rutracker_cookie = cookie_str);
            c.logger.info("Updated RuTracker proxy settings and encrypted Cookie in SecretStore");
            if let Some(win) = w.upgrade() {
                push_search_config_to_ui(&c, &win);
                win.global::<SearchState>().set_status_note(SharedString::from("RuTracker proxy & encrypted cookie updated."));
                c.refresh_logs_in_ui(&win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_open_rutracker_webview(move || launch_rutracker_webview_action(&c, w.clone()));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_add_result(move |id| add_search_result_action(&c, w.clone(), id.to_string(), SearchAddAfterAction::None));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_add_and_play_result(move |id| add_search_result_action(&c, w.clone(), id.to_string(), SearchAddAfterAction::Play));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_cast_result_to_tv(move |id| add_search_result_action(&c, w.clone(), id.to_string(), SearchAddAfterAction::CastToTv));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_download_result_offline(move |id| add_search_result_action(&c, w.clone(), id.to_string(), SearchAddAfterAction::DownloadOffline));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_toggle_result_favorite(move |id| {
            let Some(res) = c.search.find_result(id.as_str()) else { return; };
            let fav_hash = if !res.infohash.is_empty() { res.infohash.clone() } else { res.id.clone() };
            let magnet = if !res.magnet.is_empty() { res.magnet.clone() }
                else if !res.infohash.is_empty() { build_magnet_with_trackers(&res.infohash, &res.title) }
                else { String::new() };
            {
                let mut store = c.history.store.lock().unwrap_or_else(|e| e.into_inner());
                store.toggle_favorite(&fav_hash, &res.title, &magnet, res.provider.label(), &res.topic_url, res.size_bytes, now_unix_secs());
            }
            persist_history_async(&c);
            if let Some(win) = w.upgrade() {
                push_search_results_to_ui(&c, &win);
                push_history_to_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ss.on_open_result_topic(move |url| open_configured_url(&c, Some(w.clone()), url.to_string(), "Страница раздачи"));
    }
}

fn trigger_top_period_load(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    period_idx: i32,
) {
    let period = SearchTopPeriod::from_index(period_idx);
    let label = period.label();
    if let Some(win) = weak.upgrade() {
        let s = win.global::<SearchState>();
        s.set_mode(1);
        s.set_top_period(period_idx);
        s.set_loading(true);
        s.set_provider_summary(SharedString::from(""));
        s.set_status_note(SharedString::from(format!(
            "Загрузка «{label}» (RuTor + JacRed)..."
        )));
    }
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak.clone();
    ctrl.runtime.spawn(async move {
        let cfg = c_bg
            .settings
            .lock()
            .map(|s| s.search.clone())
            .unwrap_or_default();
        let jacred_key = c_bg.search.current_jacred_api_key();
        let t0 = Instant::now();
        let outcome =
            run_top_period_with_vpn_failover(&c_bg, w_bg.clone(), &cfg, &jacred_key, period).await;
        c_bg.diag.record_slow_op(label, t0.elapsed().as_millis() as u64);
        finish_search_update(
            &c_bg,
            &w_bg,
            outcome.results,
            outcome.warnings,
            outcome.provider_statuses,
            None,
            false,
            label,
        );
    });
}

#[allow(clippy::too_many_arguments)]
fn finish_search_update(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    results: Vec<torrserver_core::SearchResult>,
    warnings: Vec<String>,
    provider_statuses: Vec<String>,
    corrected_query: Option<String>,
    smart_fallback_used: bool,
    label: &str,
) {
    let count = results.len();
    let generation = ctrl.search.bump_query_generation();
    seed_search_results_metadata(ctrl, &results);
    if let Ok(mut guard) = ctrl.search.raw_results.lock() {
        *guard = results;
    }
    for warn in &warnings {
        ctrl.logger.warn(format!("{label}: {warn}"));
    }
    let summary = provider_statuses.join("  •  ");
    let prefix = if let Some(ref corr) = corrected_query {
        ctrl.logger
            .info(format!("Smart search canonical correction -> '{corr}' ({count} items)"));
        format!("Показаны результаты для «{corr}» • найдено {count} раздач(и).")
    } else if smart_fallback_used {
        ctrl.logger
            .info(format!("Smart search fuzzy fallback recovered {count} items"));
        format!("Умный поиск: найдено {count} раздач(и).")
    } else {
        format!("{label}: найдено {count} раздач(и).")
    };
    let note = if warnings.is_empty() {
        prefix
    } else {
        format!("{prefix} • {}", warnings.join(" | "))
    };
    if let Ok(mut g) = ctrl.search.base_status_note.lock() {
        *g = note.clone();
    }
    let ctrl_ui = Arc::clone(ctrl);
    let weak_ui = weak.clone();
    let logs = ctrl.logger.recent_events();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = weak_ui.upgrade() {
            let ss = win.global::<SearchState>();
            ss.set_loading(false);
            ss.set_provider_summary(SharedString::from(summary));
            ss.set_status_note(SharedString::from(note));
            push_search_results_to_ui(&ctrl_ui, &win);
            push_logs_to_ui(&win, &logs);
        }
    });
    ensure_cached_genres_loaded_async(ctrl, &weak);
    spawn_search_batch_enrichment(ctrl, weak, generation);
}
