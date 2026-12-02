use std::sync::Arc;
use torrserver_core::{
    build_magnet_with_trackers, extract_infohash_from_magnet, filter_and_sort_search_results,
    format_bytes, SearchProvider, SearchProviderFilter, SearchQualityFilter, SearchSort,
};
use torrserver_infra::fetch_rutracker_topic_magnet;
use torrserver_platform::open_url_in_browser;
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, SearchResultRow, SearchState};

use crate::details_state::now_unix_secs;
use crate::history_bridge::{persist_history_async, push_history_to_ui};
use crate::playlists_bridge::assign_torrent_to_target_playlist;
use crate::playlists_export::save_local_unpublished_torrent;
use crate::search_state::{
    index_to_provider_filter, index_to_quality_filter, index_to_search_sort,
};
use crate::search_webview::launch_rutracker_webview_action;
use crate::sync_security_bridge::persist_secret_mutation;
use crate::torrent_actions::play_torrent_action;
use crate::ui_sync::push_logs_to_ui;
use crate::viewmodel::AppController;
use crate::vpn_bridge::{
    resolve_active_vpn_socks5h, run_search_with_vpn_failover, run_top24_with_vpn_failover,
};

pub fn push_search_config_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let cfg = ctrl
        .settings
        .lock()
        .map(|s| s.search.clone())
        .unwrap_or_default();
    let has_cookie = !ctrl.search.current_cookie().trim().is_empty();
    let jacred_key = ctrl.search.current_jacred_api_key();
    let ss = ui.global::<SearchState>();
    ss.set_enable_rutor(cfg.enable_rutor);
    ss.set_enable_rutracker(cfg.enable_rutracker);
    ss.set_enable_jacred(cfg.enable_jacred);
    ss.set_rutor_url(SharedString::from(cfg.rutor_url.as_str()));
    ss.set_rutracker_url(SharedString::from(cfg.rutracker_url.as_str()));
    ss.set_jacred_url(SharedString::from(cfg.jacred_url.as_str()));
    ss.set_jacred_api_key(SharedString::from(jacred_key));
    ss.set_rutracker_proxy(SharedString::from(cfg.rutracker_proxy.as_str()));
    ss.set_has_rutracker_cookie(has_cookie);
}

pub fn push_search_results_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let raw = ctrl
        .search
        .raw_results
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let q_filter = ctrl
        .search
        .quality_filter
        .lock()
        .map(|g| *g)
        .unwrap_or(SearchQualityFilter::All);
    let p_filter = ctrl
        .search
        .provider_filter
        .lock()
        .map(|g| *g)
        .unwrap_or(SearchProviderFilter::All);
    let sort = ctrl
        .search
        .sort_mode
        .lock()
        .map(|g| *g)
        .unwrap_or(SearchSort::Seeds);

    let visible = filter_and_sort_search_results(&raw, q_filter, p_filter, sort);
    let history = ctrl
        .history
        .store
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    let rows: Vec<SearchResultRow> = visible
        .into_iter()
        .map(|r| {
            let quality = r
                .quality_tags
                .iter()
                .map(|t| t.label())
                .collect::<Vec<_>>()
                .join(" ");
            let fav_key = if !r.infohash.is_empty() {
                r.infohash.as_str()
            } else {
                r.id.as_str()
            };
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
            }
        })
        .collect();

    ui.global::<SearchState>()
        .set_results(ModelRc::new(VecModel::from(rows)));
}

pub fn wire_search_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    crate::search_config_bridge::wire_search_config_callbacks(ctrl, ui);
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
            c.runtime.spawn(async move {
                let cfg = c_bg
                    .settings
                    .lock()
                    .map(|s| s.search.clone())
                    .unwrap_or_default();
                let cookie = c_bg.search.current_cookie();
                let jacred_key = c_bg.search.current_jacred_api_key();
                let outcome =
                    run_search_with_vpn_failover(&c_bg, &w_bg, &cfg, &cookie, &jacred_key, &q)
                        .await;
                finish_search_update(
                    &c_bg,
                    &w_bg,
                    outcome.results,
                    outcome.warnings,
                    outcome.provider_statuses,
                    "Поиск",
                );
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_load_top24(move || {
            if let Some(win) = w.upgrade() {
                let s = win.global::<SearchState>();
                s.set_mode(1);
                s.set_loading(true);
                s.set_provider_summary(SharedString::from(""));
                s.set_status_note(SharedString::from("Загрузка Топ 24ч (RuTor + JacRed)..."));
            }
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn(async move {
                let cfg = c_bg
                    .settings
                    .lock()
                    .map(|s| s.search.clone())
                    .unwrap_or_default();
                let jacred_key = c_bg.search.current_jacred_api_key();
                let outcome = run_top24_with_vpn_failover(&c_bg, &w_bg, &cfg, &jacred_key).await;
                finish_search_update(
                    &c_bg,
                    &w_bg,
                    outcome.results,
                    outcome.warnings,
                    outcome.provider_statuses,
                    "Топ 24ч",
                );
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_set_quality_filter(move |idx| {
            if let Ok(mut g) = c.search.quality_filter.lock() {
                *g = index_to_quality_filter(idx);
            }
            if let Some(win) = w.upgrade() {
                win.global::<SearchState>().set_quality_filter(idx);
                push_search_results_to_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_set_provider_filter(move |idx| {
            if let Ok(mut g) = c.search.provider_filter.lock() {
                *g = index_to_provider_filter(idx);
            }
            if let Some(win) = w.upgrade() {
                win.global::<SearchState>().set_provider_filter(idx);
                push_search_results_to_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_set_sort_mode(move |idx| {
            if let Ok(mut g) = c.search.sort_mode.lock() {
                *g = index_to_search_sort(idx);
            }
            if let Some(win) = w.upgrade() {
                win.global::<SearchState>().set_sort_mode(idx);
                push_search_results_to_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_toggle_provider(move |idx| {
            c.mutate_settings(|s| match idx {
                0 => s.search.enable_rutor = !s.search.enable_rutor,
                1 => s.search.enable_rutracker = !s.search.enable_rutracker,
                2 => s.search.enable_jacred = !s.search.enable_jacred,
                _ => {}
            });
            if let Some(win) = w.upgrade() {
                push_search_config_to_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_save_rutracker_config(move |proxy, cookie| {
            let proxy_str = proxy.trim().to_string();
            let cookie_str = cookie.trim().to_string();
            c.mutate_settings(|s| {
                s.search.rutracker_proxy = proxy_str.clone();
            });
            if let Ok(mut g) = c.search.rutracker_cookie.lock() {
                *g = cookie_str.clone();
            }
            persist_secret_mutation(&c, |b| b.rutracker_cookie = cookie_str);
            c.logger
                .info("Updated RuTracker proxy settings and encrypted Cookie in SecretStore");
            if let Some(win) = w.upgrade() {
                push_search_config_to_ui(&c, &win);
                win.global::<SearchState>()
                    .set_status_note(SharedString::from("RuTracker proxy & encrypted cookie updated."));
                c.refresh_logs_in_ui(&win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_open_rutracker_webview(move || {
            launch_rutracker_webview_action(&c, w.clone());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_add_result(move |id| {
            add_search_result_action(&c, w.clone(), id.to_string(), false, false);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_add_and_play_result(move |id| {
            add_search_result_action(&c, w.clone(), id.to_string(), true, false);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_download_result_offline(move |id| {
            add_search_result_action(&c, w.clone(), id.to_string(), false, true);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ss.on_toggle_result_favorite(move |id| {
            let Some(res) = c.search.find_result(id.as_str()) else {
                return;
            };
            let fav_hash = if !res.infohash.is_empty() {
                res.infohash.clone()
            } else {
                res.id.clone()
            };
            let magnet = if !res.magnet.is_empty() {
                res.magnet.clone()
            } else if !res.infohash.is_empty() {
                build_magnet_with_trackers(&res.infohash, &res.title)
            } else {
                String::new()
            };
            {
                let mut store = c.history.store.lock().unwrap_or_else(|e| e.into_inner());
                store.toggle_favorite(
                    &fav_hash,
                    &res.title,
                    &magnet,
                    res.provider.label(),
                    &res.topic_url,
                    res.size_bytes,
                    now_unix_secs(),
                );
            }
            persist_history_async(&c);
            if let Some(win) = w.upgrade() {
                push_search_results_to_ui(&c, &win);
                push_history_to_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        ss.on_open_result_topic(move |url| {
            let u = url.trim().to_string();
            if u.starts_with("http://") || u.starts_with("https://") {
                let logger = c.logger.clone();
                c.runtime.spawn_blocking(move || {
                    if let Err(err) = open_url_in_browser(&u) {
                        logger.warn(format!("Failed to open topic URL: {err}"));
                    }
                });
            }
        });
    }
}

fn finish_search_update(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    results: Vec<torrserver_core::SearchResult>,
    warnings: Vec<String>,
    provider_statuses: Vec<String>,
    label: &str,
) {
    let count = results.len();
    if let Ok(mut guard) = ctrl.search.raw_results.lock() {
        *guard = results;
    }
    for warn in &warnings {
        ctrl.logger.warn(format!("{label}: {warn}"));
    }
    let summary = provider_statuses.join("  •  ");
    let note = if warnings.is_empty() {
        format!("{label}: найдено {count} раздач(и).")
    } else {
        format!("{label}: {count} раздач(и) • {}", warnings.join(" | "))
    };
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
}

fn add_search_result_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    id: String,
    play_after: bool,
    offline_after: bool,
) {
    let Some(item) = ctrl.search.find_result(&id) else {
        return;
    };
    let ctrl_bg = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let mut magnet = item.magnet.clone();
        if magnet.trim().is_empty() && item.provider == SearchProvider::RuTracker {
            let manual_proxy = ctrl_bg
                .settings
                .lock()
                .map(|s| s.search.rutracker_proxy.clone())
                .unwrap_or_default();
            let proxy = resolve_active_vpn_socks5h(&ctrl_bg).unwrap_or(manual_proxy);
            let cookie = ctrl_bg.search.current_cookie();
            match fetch_rutracker_topic_magnet(&proxy, &cookie, &item.topic_url).await {
                Ok(m) => magnet = m,
                Err(err) => {
                    ctrl_bg.logger.warn(format!("RuTracker magnet resolve: {err}"));
                    set_search_note(&weak, err);
                    return;
                }
            }
        }
        if magnet.trim().is_empty() && !item.infohash.is_empty() {
            magnet = build_magnet_with_trackers(&item.infohash, &item.title);
        }
        if magnet.trim().is_empty() {
            set_search_note(&weak, "Magnet URI unavailable for this result.");
            return;
        }

        let (eng, pl_cfg) = ctrl_bg
            .settings
            .lock()
            .map(|s| (s.engine.clone(), s.playlists.clone()))
            .unwrap_or_default();
        let publish_target = ctrl_bg
            .playlists
            .is_playlist_published(&pl_cfg.target_add_playlist_id, &pl_cfg);

        if !play_after && !offline_after && !publish_target {
            let local_hash = if !item.infohash.is_empty() {
                item.infohash.trim().to_ascii_lowercase()
            } else {
                extract_infohash_from_magnet(&magnet).unwrap_or_default()
            };
            if !local_hash.is_empty() {
                save_local_unpublished_torrent(
                    &ctrl_bg, &weak, &local_hash, &item.title, &magnet, item.provider.label(),
                    item.size_bytes, item.seeds, item.seeds.saturating_add(item.leeches),
                );
                if let Ok(mut b) = ctrl_bg.engine.backup.lock() { if b.update_topic_url(&local_hash, &item.topic_url) { let _ = b.persist(&ctrl_bg.storage.paths.torrserver_dir, ctrl_bg.storage.read_only); } }
                set_search_note(&weak, format!("Добавлено локально (скрыто от Lampa): {}", item.title));
                return;
            }
        }

        let client = ctrl_bg.engine.build_client(&eng);
        match client.add_magnet(&magnet, Some(&item.title), None).await {
            Ok(hash) => {
                let effective_hash = if hash.is_empty() {
                    extract_infohash_from_magnet(&magnet).unwrap_or_default()
                } else {
                    hash
                };
                {
                    let mut backup = ctrl_bg.engine.backup.lock().unwrap_or_else(|e| e.into_inner());
                    backup.record_added_full(
                        &effective_hash, &item.title, &magnet, item.provider.label(),
                        None, None, item.size_bytes, item.seeds, item.seeds.saturating_add(item.leeches),
                    );
                    backup.update_topic_url(&effective_hash, &item.topic_url);
                    let _ = backup.persist(&ctrl_bg.storage.paths.torrserver_dir, ctrl_bg.storage.read_only);
                }
                assign_torrent_to_target_playlist(&ctrl_bg, &weak, &effective_hash);
                ctrl_bg.logger.info(format!("Added search result from {}: {} ({effective_hash})", item.provider.label(), item.title));
                set_search_note(&weak, format!("Added to TorrServer: {}", item.title));
                if play_after && !effective_hash.is_empty() {
                    play_torrent_action(&ctrl_bg, weak.clone(), effective_hash);
                } else if offline_after && !effective_hash.is_empty() {
                    crate::downloads_worker::queue_or_open_torrent_offline(
                        &ctrl_bg,
                        weak.clone(),
                        effective_hash,
                    );
                }
            }
            Err(err) => {
                ctrl_bg.logger.warn(format!("Add search result failed: {err}"));
                set_search_note(&weak, format!("Add failed: {err}"));
            }
        }
    });
}

fn set_search_note(weak: &slint::Weak<MainWindow>, msg: impl Into<String>) {
    let text = msg.into();
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            win.global::<SearchState>()
                .set_status_note(SharedString::from(text));
        }
    });
}
