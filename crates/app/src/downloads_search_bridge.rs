use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::{
    build_magnet_with_trackers, classify_downloads_category, deduplicate_search_results,
    extract_infohash_from_magnet, format_bytes, is_quarantine_filename,
    matches_downloads_search_category, matches_search_quality_filter, parse_quality_tags,
    DownloadsSearchCategory, SearchProvider, SearchResult,
};
use torrserver_infra::{fetch_rutracker_topic_magnet, merge_live_with_backup};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{DlSearchRow, DownloadsSearchState, DownloadsState, MainWindow};

use crate::downloads_security::{enqueue_with_preflight_checks, PendingPreflightDownload};
use crate::engine_bridge::re_render_torrents_from_cache;
use crate::link_opener::open_configured_url;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_bridge::{resolve_proxy_for_url, run_search_with_vpn_failover};

pub fn sync_search_history_ui(ctrl: &AppController, ui: &MainWindow) {
    let history = ctrl
        .settings
        .lock()
        .map(|s| s.downloads.search_history.clone())
        .unwrap_or_default();
    let rows: Vec<SharedString> = history.into_iter().map(SharedString::from).collect();
    ui.global::<DownloadsSearchState>()
        .set_search_history(ModelRc::new(VecModel::from(rows)));
}

fn push_search_history_entry(ctrl: &AppController, query: &str) {
    let q = query.trim();
    if q.is_empty() {
        return;
    }
    ctrl.mutate_settings(|s| {
        s.downloads
            .search_history
            .retain(|item| !item.eq_ignore_ascii_case(q));
        s.downloads.search_history.insert(0, q.to_string());
        s.downloads.search_history.truncate(8);
    });
}

pub fn wire_downloads_search_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    sync_search_history_ui(ctrl, ui);
    let ds = ui.global::<DownloadsSearchState>();

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_submit_search(move |query| {
            let q = query.trim().to_string();
            if q.is_empty() {
                return;
            }
            push_search_history_entry(&c, &q);
            if let Some(win) = w.upgrade() {
                sync_search_history_ui(&c, &win);
                let st = win.global::<DownloadsSearchState>();
                st.set_loading(true);
                st.set_expanded(true);
                st.set_rutracker_has_issue(false);
                st.set_status_note(SharedString::from(
                    "Поиск по всем категориям (RuTor / RuTracker / JacRed)...",
                ));
            }
            let (c_bg, w_bg) = (Arc::clone(&c), w.clone());
            c.runtime.spawn(async move {
                let cfg = c_bg.settings.lock().map(|s| s.search.clone()).unwrap_or_default();
                let cookie = c_bg.search.current_cookie();
                let jacred_key = c_bg.search.current_jacred_api_key();
                let mut outcome =
                    run_search_with_vpn_failover(&c_bg, w_bg.clone(), &cfg, &cookie, &jacred_key, &q)
                        .await;
                if outcome.results.is_empty() {
                    let c_idx = Arc::clone(&c_bg);
                    let q_idx = q.clone();
                    let offline = tokio::task::spawn_blocking(move || {
                        c_idx.p2p.search_general_fallback(&q_idx, false, 60)
                    })
                    .await
                    .unwrap_or_default();
                    if !offline.is_empty() {
                        outcome.provider_statuses.push(format!("Офлайн-индекс: {}", offline.len()));
                        outcome.results = offline;
                    }
                }
                let rutor_cnt = outcome.results.iter().filter(|r| r.provider == SearchProvider::RuTor).count();
                let rt_cnt = outcome.results.iter().filter(|r| r.provider == SearchProvider::RuTracker).count();
                let jr_cnt = outcome.results.iter().filter(|r| r.provider == SearchProvider::JacRed).count();
                let rt_warning = outcome
                    .warnings
                    .iter()
                    .find(|w| w.to_lowercase().contains("rutracker") || w.to_lowercase().contains("cookie") || w.to_lowercase().contains("onion"))
                    .cloned()
                    .unwrap_or_default();
                let rt_issue = cfg.enable_rutracker && (!rt_warning.is_empty() || (rt_cnt == 0 && !outcome.warnings.is_empty()));
                let rt_status = outcome
                    .provider_statuses
                    .iter()
                    .find(|s| s.starts_with("RuTracker"))
                    .cloned()
                    .unwrap_or_else(|| format!("RuTracker: {rt_cnt}"));
                let rt_detail = if !rt_warning.is_empty() {
                    rt_warning
                } else if rt_issue {
                    "RuTracker не вернул раздач (проверьте Tor .onion, прокси или cookies авторизации).".to_string()
                } else {
                    "RuTracker отвечает корректно.".to_string()
                };
                let total = outcome.results.len();
                let summary = outcome.provider_statuses.join("  •  ");
                let note = if summary.is_empty() {
                    format!("Найдено раздач: {total}")
                } else {
                    format!("{summary}  •  Всего: {total}")
                };
                if let Ok(mut guard) = c_bg.downloads.universal_search_results.lock() {
                    *guard = outcome.results;
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        let st = win.global::<DownloadsSearchState>();
                        st.set_loading(false);
                        st.set_expanded(true);
                        st.set_status_note(SharedString::from(note));
                        st.set_rutor_count(SharedString::from(rutor_cnt.to_string()));
                        st.set_rutracker_count(SharedString::from(rt_cnt.to_string()));
                        st.set_jacred_count(SharedString::from(jr_cnt.to_string()));
                        st.set_rutracker_status(SharedString::from(rt_status));
                        st.set_rutracker_has_issue(rt_issue);
                        st.set_rutracker_diag_detail(SharedString::from(rt_detail));
                        push_universal_search_to_ui(&c_bg, &win);
                    }
                });
            });
        });
    }

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_set_category_filter(move |idx| {
            let cat = DownloadsSearchCategory::from_index(idx);
            c.downloads.universal_search_cat.store(cat.as_index(), Ordering::Relaxed);
            if let Some(win) = w.upgrade() {
                win.global::<DownloadsSearchState>().set_category_filter(cat.as_index());
                push_universal_search_to_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_set_quality_filter(move |idx| {
            if let Some(win) = w.upgrade() {
                win.global::<DownloadsSearchState>().set_quality_filter(idx.clamp(0, 3));
                push_universal_search_to_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_set_sort_mode(move |idx| {
            let mode = idx.clamp(0, 3);
            c.downloads.universal_search_sort.store(mode, Ordering::Relaxed);
            if let Some(win) = w.upgrade() {
                win.global::<DownloadsSearchState>().set_sort_mode(mode);
                push_universal_search_to_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_toggle_hide_zero_seeds(move || {
            if let Some(win) = w.upgrade() {
                let st = win.global::<DownloadsSearchState>();
                st.set_hide_zero_seeds(!st.get_hide_zero_seeds());
                push_universal_search_to_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_toggle_dedup(move || {
            if let Some(win) = w.upgrade() {
                let st = win.global::<DownloadsSearchState>();
                st.set_dedup_enabled(!st.get_dedup_enabled());
                push_universal_search_to_ui(&c, &win);
            }
        });
    }
    {
        let w = ui.as_weak();
        ds.on_toggle_expanded(move || {
            if let Some(win) = w.upgrade() {
                let st = win.global::<DownloadsSearchState>();
                st.set_expanded(!st.get_expanded());
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_clear_results(move || {
            if let Ok(mut guard) = c.downloads.universal_search_results.lock() {
                guard.clear();
            }
            if let Some(win) = w.upgrade() {
                win.global::<DownloadsState>().set_search_mode(false);
                win.global::<DownloadsState>().set_smart_query(SharedString::from(""));
                let st = win.global::<DownloadsSearchState>();
                st.set_query(SharedString::from(""));
                st.set_status_note(SharedString::from(""));
                st.set_expanded(false);
                st.set_results(ModelRc::new(VecModel::<DlSearchRow>::default()));
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_download_direct(move |id| trigger_universal_action(&c, w.clone(), id.to_string(), false));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_add_to_matrix(move |id| trigger_universal_action(&c, w.clone(), id.to_string(), true));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_open_topic(move |url| {
            open_configured_url(&c, Some(w.clone()), url.to_string(), "Страница раздачи");
        });
    }
    {
        let w = ui.as_weak();
        ds.on_open_rutracker_diag(move || {
            if let Some(win) = w.upgrade() {
                win.global::<DownloadsSearchState>().set_rutracker_diag_open(true);
            }
        });
    }
    {
        let w = ui.as_weak();
        ds.on_close_rutracker_diag(move || {
            if let Some(win) = w.upgrade() {
                win.global::<DownloadsSearchState>().set_rutracker_diag_open(false);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_retry_rutracker_tor(move || {
            let (c_bg, w_bg) = (Arc::clone(&c), w.clone());
            show_toast(&c.runtime, &w, "Переключаем RuTracker на Tor (.onion) и повторяем поиск...");
            c.runtime.spawn(async move {
                let tor_cfg = c_bg.settings.lock().map(|s| s.amnezia.tor.clone()).unwrap_or_default();
                let _ = c_bg.vpn.manager.ensure_tor_started(&tor_cfg).await;
                let q = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        let st = win.global::<DownloadsSearchState>();
                        st.set_rutracker_diag_open(false);
                        let cur_q = st.get_query();
                        if !cur_q.trim().is_empty() {
                            st.invoke_submit_search(cur_q);
                        }
                    }
                });
                let _ = q;
            });
        });
    }
    {
        let w = ui.as_weak();
        ds.on_pick_history_query(move |q| {
            if let Some(win) = w.upgrade() {
                win.global::<DownloadsState>().set_search_mode(true);
                win.global::<DownloadsState>().set_smart_query(q.clone());
                let st = win.global::<DownloadsSearchState>();
                st.set_query(q.clone());
                st.invoke_submit_search(q);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_open_existing_duplicate(move |hash| {
            let h = hash.trim().to_ascii_lowercase();
            let match_rec = c.downloads.records.lock().ok().and_then(|l| {
                l.iter().find(|r| r.torrent_hash.eq_ignore_ascii_case(&h)).cloned()
            });
            if let Some(rec) = match_rec {
                crate::downloads_inspector::select_inspector_item(&c, &w, &rec.id);
                if rec.is_on_disk() {
                    crate::downloads_security::open_local_with_quarantine_check(&c, &w, rec.save_path);
                }
            }
        });
    }
}

pub fn push_universal_search_to_ui(ctrl: &AppController, ui: &MainWindow) {
    let st = ui.global::<DownloadsSearchState>();
    let cat = DownloadsSearchCategory::from_index(
        ctrl.downloads.universal_search_cat.load(Ordering::Relaxed),
    );
    let quality_idx = st.get_quality_filter();
    let hide_zero = st.get_hide_zero_seeds();
    let dedup = st.get_dedup_enabled();
    let sort_mode = ctrl
        .downloads
        .universal_search_sort
        .load(Ordering::Relaxed)
        .clamp(0, 3);
    let mut items = ctrl
        .downloads
        .universal_search_results
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    if dedup {
        items = deduplicate_search_results(items);
    }
    items.retain(|r| {
        matches_downloads_search_category(&r.title, cat)
            && matches_search_quality_filter(&r.quality_tags, &r.title, quality_idx)
            && (!hide_zero || r.seeds > 0)
    });
    match sort_mode {
        1 => items.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then_with(|| b.seeds.cmp(&a.seeds))),
        2 => items.sort_by(|a, b| b.published_at.cmp(&a.published_at).then_with(|| b.seeds.cmp(&a.seeds))),
        3 => items.sort_by(|a, b| b.leeches.cmp(&a.leeches).then_with(|| b.seeds.cmp(&a.seeds))),
        _ => items.sort_by(|a, b| b.seeds.cmp(&a.seeds).then_with(|| b.leeches.cmp(&a.leeches))),
    }

    let rows: Vec<DlSearchRow> = items
        .iter()
        .map(|r| {
            let badge = classify_downloads_category(&r.title).badge_label();
            let qtags = if r.quality_tags.is_empty() {
                parse_quality_tags(&r.title)
            } else {
                r.quality_tags.clone()
            };
            let q_badge = qtags.first().map(|t| t.label()).unwrap_or("");
            let is_dup = !r.infohash.trim().is_empty()
                && (ctrl.downloads.is_torrent_downloaded(&r.infohash)
                    || ctrl.downloads.is_torrent_queued(&r.infohash));
            DlSearchRow {
                id: SharedString::from(r.id.as_str()),
                infohash: SharedString::from(r.infohash.as_str()),
                title: SharedString::from(r.title.as_str()),
                provider: SharedString::from(r.provider.label()),
                category_badge: SharedString::from(badge),
                quality_badge: SharedString::from(q_badge),
                size_text: SharedString::from(if r.size_bytes > 0 { format_bytes(r.size_bytes) } else { "—".into() }),
                seeds_text: SharedString::from(format!("Сиды: {}", r.seeds)),
                leeches_text: SharedString::from(format!("Пиры: {}", r.leeches)),
                date_text: SharedString::from(r.published_label.as_str()),
                topic_url: SharedString::from(r.topic_url.as_str()),
                is_dead: r.seeds == 0,
                blake3_ok: !r.infohash.trim().is_empty(),
                quarantine: is_quarantine_filename(&r.title),
                duplicate: is_dup,
            }
        })
        .collect();
    st.set_results(ModelRc::new(VecModel::from(rows)));
}

fn trigger_universal_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    id: String,
    add_matrix_only: bool,
) {
    let item_opt = ctrl
        .downloads
        .universal_search_results
        .lock()
        .ok()
        .and_then(|g| g.iter().find(|r| r.id == id).cloned());
    let Some(item) = item_opt else { return };

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let Some((hash, magnet)) = resolve_item_hash_and_magnet(&c, weak.clone(), &item).await else {
            return;
        };
        if let Ok(mut map) = c.downloads.direct_magnets.lock() {
            map.insert(hash.clone(), magnet.clone());
        }
        if !add_matrix_only {
            enqueue_with_preflight_checks(
                &c,
                weak.clone(),
                PendingPreflightDownload {
                    hash,
                    torrent_title: item.title.clone(),
                    file_id: 0,
                    file_name: item.title,
                    size_bytes: item.size_bytes,
                    is_multi: true,
                    magnet_uri: magnet,
                    source_label: item.provider.label().to_string(),
                },
            );
            return;
        }

        let eng = c.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
        let client = c.engine.build_client(&eng);
        let poster = (!item.poster_url.trim().is_empty()).then_some(item.poster_url.as_str());
        match client.add_magnet(&magnet, Some(&item.title), poster).await {
            Ok(server_hash) => {
                let eff = if server_hash.is_empty() { hash } else { server_hash.trim().to_ascii_lowercase() };
                let merged = {
                    let mut b = c.engine.backup.lock().unwrap_or_else(|e| e.into_inner());
                    b.record_added_full(
                        &eff,
                        &item.title,
                        &magnet,
                        item.provider.label(),
                        None,
                        poster.map(ToOwned::to_owned),
                        item.size_bytes,
                        item.seeds,
                        item.seeds.saturating_add(item.leeches),
                    );
                    b.update_topic_url(&eff, &item.topic_url);
                    let _ = b.persist(&c.storage.paths.torrserver_dir, c.storage.read_only);
                    let cur = c.engine.live_torrents.lock().map(|g| g.clone()).unwrap_or_default();
                    merge_live_with_backup(&cur, &b.records)
                };
                if let Ok(mut live) = c.engine.live_torrents.lock() {
                    *live = merged;
                }
                show_toast(&c.runtime, &weak, format!("Добавлено в MatriX: {}", item.title));
                let c_ui = Arc::clone(&c);
                let w_ui = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_ui.upgrade() {
                        re_render_torrents_from_cache(&c_ui, &win);
                    }
                });
            }
            Err(err) => show_toast(&c.runtime, &weak, format!("Ошибка добавления в MatriX: {err}")),
        }
    });
}

async fn resolve_item_hash_and_magnet(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    item: &SearchResult,
) -> Option<(String, String)> {
    let mut magnet = item.magnet.clone();
    if magnet.trim().is_empty() && item.provider == SearchProvider::RuTracker {
        let manual = ctrl
            .settings
            .lock()
            .map(|s| s.search.rutracker_proxy.clone())
            .unwrap_or_default();
        let proxy = resolve_proxy_for_url(ctrl, &item.topic_url, manual).await;
        let cookie = ctrl.search.current_cookie();
        match fetch_rutracker_topic_magnet(&proxy, &cookie, &item.topic_url).await {
            Ok(m) => magnet = m,
            Err(err) => {
                show_toast(&ctrl.runtime, &weak, format!("RuTracker magnet: {err}"));
                return None;
            }
        }
    }
    if magnet.trim().is_empty() && !item.infohash.trim().is_empty() {
        magnet = build_magnet_with_trackers(&item.infohash, &item.title);
    }
    let hash = if !item.infohash.trim().is_empty() {
        item.infohash.trim().to_ascii_lowercase()
    } else {
        extract_infohash_from_magnet(&magnet).unwrap_or_default()
    };
    if hash.is_empty() || magnet.trim().is_empty() {
        show_toast(&ctrl.runtime, &weak, "Magnet / infohash недоступны для этой раздачи.");
        return None;
    }
    Some((hash, magnet))
}
