use std::sync::Arc;
use torrserver_core::{build_all_versions_query, build_magnet_with_trackers};
use torrserver_platform::set_clipboard_text;
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{DetailsState, MainWindow, SearchState, ShareState, TableConfigState};

use crate::details_state::now_unix_secs;
use crate::downloads_series::handle_save_torrent_offline;
use crate::history_bridge::{persist_history_async, push_history_to_ui};
use crate::link_opener::open_configured_url;
use crate::search_add::{add_search_result_action, SearchAddAfterAction};
use crate::search_bridge::push_search_results_to_ui;
use crate::stage8_helpers::show_toast;
use crate::torrent_actions::{
    copy_magnet_action, delete_torrent_action, download_m3u_action, drop_torrent_action,
    play_torrent_action,
};
use crate::viewmodel::AppController;

pub fn handle_row_select(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    mode: i32,
    row_id: &str,
) {
    let rid = row_id.trim();
    if rid.is_empty() {
        return;
    }
    if mode == 0 {
        crate::search_preview_bridge::load_search_preview_action(
            ctrl,
            weak.clone(),
            rid.to_string(),
            false,
        );
        if let Some(win) = weak.upgrade() {
            let tcs = win.global::<TableConfigState>();
            let rows = tcs.get_search_rows();
            let mut updated = Vec::with_capacity(slint::Model::row_count(&rows));
            for mut r in slint::Model::iter(&rows) {
                r.selected = r.row_id.as_str() == rid;
                updated.push(r);
            }
            tcs.set_search_rows(slint::ModelRc::new(slint::VecModel::from(updated)));
        }
    } else {
        crate::details_bridge::load_torrent_details_action(
            ctrl,
            weak.clone(),
            rid.to_string(),
            false,
        );
        if let Some(win) = weak.upgrade() {
            let tcs = win.global::<TableConfigState>();
            let rows = tcs.get_torrents_rows();
            let mut updated = Vec::with_capacity(slint::Model::row_count(&rows));
            for mut r in slint::Model::iter(&rows) {
                r.selected = r.row_id.as_str().eq_ignore_ascii_case(rid);
                updated.push(r);
            }
            tcs.set_torrents_rows(slint::ModelRc::new(slint::VecModel::from(updated)));
        }
    }
}

pub fn handle_row_action(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    mode: i32,
    row_id: &str,
    action: &str,
) {
    if mode == 0 {
        handle_search_row_action(ctrl, weak, row_id, action);
    } else {
        handle_torrent_row_action(ctrl, weak, row_id, action);
    }
}

fn handle_search_row_action(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    row_id: &str,
    action: &str,
) {
    let Some(res) = ctrl.search.find_result(row_id) else {
        return;
    };
    match action {
        "play" => add_search_result_action(ctrl, weak.clone(), res.id, SearchAddAfterAction::Play),
        "tv" => {
            add_search_result_action(ctrl, weak.clone(), res.id, SearchAddAfterAction::CastToTv)
        }
        "download" => add_search_result_action(
            ctrl,
            weak.clone(),
            res.id,
            SearchAddAfterAction::DownloadOffline,
        ),
        "favorite" => {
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
                let mut store = ctrl
                    .history
                    .store
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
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
            persist_history_async(ctrl);
            if let Some(win) = weak.upgrade() {
                push_search_results_to_ui(ctrl, &win);
                push_history_to_ui(ctrl, &win);
            }
        }
        "versions" => {
            if let Some(win) = weak.upgrade() {
                win.global::<SearchState>()
                    .invoke_find_all_versions(SharedString::from(res.id.as_str()), false);
            }
        }
        "share" => {
            if let Some(win) = weak.upgrade() {
                win.global::<ShareState>()
                    .invoke_share_search_result(SharedString::from(res.id.as_str()));
            }
        }
        "watched" => {
            let ih = res.infohash.trim().to_string();
            if ih.is_empty() {
                show_toast(&ctrl.runtime, weak, "Отметка «Просмотрено» доступна после добавления");
                return;
            }
            crate::watched_actions::toggle_torrent_watched_action(ctrl, weak.clone(), ih);
            if let Some(win) = weak.upgrade() {
                push_search_results_to_ui(ctrl, &win);
            }
        }
        "m3u" => {
            if res.infohash.trim().is_empty() {
                show_toast(&ctrl.runtime, weak, "Сначала добавьте раздачу для .m3u");
                return;
            }
            download_m3u_action(ctrl, weak.clone(), Some(res.infohash));
        }
        "copy_magnet" => {
            let text = if !res.magnet.trim().is_empty() {
                res.magnet.clone()
            } else if !res.infohash.trim().is_empty() {
                build_magnet_with_trackers(&res.infohash, &res.title)
            } else {
                res.topic_url.clone()
            };
            if text.is_empty() {
                return;
            }
            let w_toast = weak.clone();
            let rt = ctrl.runtime.clone();
            ctrl.runtime.spawn_blocking(move || {
                if set_clipboard_text(&text).is_ok() {
                    show_toast(&rt, &w_toast, "Magnet-ссылка скопирована");
                }
            });
        }
        "open_topic" => {
            if !res.topic_url.trim().is_empty() {
                open_configured_url(
                    ctrl,
                    Some(weak.clone()),
                    res.topic_url,
                    "Страница раздачи",
                );
            }
        }
        "drop" => {
            if !res.infohash.trim().is_empty() {
                drop_torrent_action(ctrl, weak.clone(), res.infohash);
            }
        }
        _ => {}
    }
}

fn handle_torrent_row_action(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    hash: &str,
    action: &str,
) {
    let h = hash.trim().to_ascii_lowercase();
    if h.is_empty() {
        return;
    }
    match action {
        "play" => play_torrent_action(ctrl, weak.clone(), h),
        "tv" => crate::tv_cast_app::cast_torrent_to_tv_action(ctrl, weak.clone(), h, None),
        "download" => handle_save_torrent_offline(ctrl, weak.clone(), h),
        "favorite" => {
            let (title, tracker, size_bytes) = ctrl
                .engine
                .find_torrent(&h)
                .map(|t| (t.title, t.tracker, t.size_bytes))
                .unwrap_or_else(|| (h.clone(), String::new(), 0));
            let (magnet, topic_url) = ctrl
                .engine
                .backup
                .lock()
                .ok()
                .and_then(|b| {
                    b.records
                        .get(&h)
                        .map(|r| (r.magnet.clone(), r.topic_url.clone().unwrap_or_default()))
                })
                .unwrap_or_else(|| (build_magnet_with_trackers(&h, &title), String::new()));
            {
                let mut store = ctrl
                    .history
                    .store
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                store.toggle_favorite(
                    &h,
                    &title,
                    &magnet,
                    &tracker,
                    &topic_url,
                    size_bytes,
                    now_unix_secs(),
                );
            }
            persist_history_async(ctrl);
            crate::torrents_ui::invalidate_torrents_ui_fingerprint();
            if let Some(win) = weak.upgrade() {
                crate::engine_bridge::re_render_torrents_from_cache(ctrl, &win);
                push_search_results_to_ui(ctrl, &win);
                push_history_to_ui(ctrl, &win);
            }
        }
        "versions" => {
            let title = ctrl
                .engine
                .find_torrent(&h)
                .map(|t| t.title)
                .unwrap_or_default();
            let q = build_all_versions_query(&title);
            if q.trim().is_empty() {
                return;
            }
            if let Some(win) = weak.upgrade() {
                win.set_active_tab(1);
                let ss = win.global::<SearchState>();
                ss.set_mode(0);
                ss.set_quality_filter(0);
                ss.set_query(SharedString::from(q.as_str()));
                ss.invoke_submit_search(SharedString::from(q));
            }
        }
        "share" => {
            if let Some(win) = weak.upgrade() {
                win.global::<ShareState>()
                    .invoke_share_torrent(SharedString::from(h.as_str()));
            }
        }
        "watched" => {
            let cur_sel = ctrl.details.current_selected_hash();
            if cur_sel.eq_ignore_ascii_case(&h) {
                if let Some(win) = weak.upgrade() {
                    win.global::<DetailsState>()
                        .invoke_toggle_torrent_watched(SharedString::from(h.as_str()));
                    return;
                }
            }
            crate::watched_actions::toggle_torrent_watched_action(ctrl, weak.clone(), h);
        }
        "m3u" => download_m3u_action(ctrl, weak.clone(), Some(h)),
        "drop" => drop_torrent_action(ctrl, weak.clone(), h),
        "copy_magnet" => copy_magnet_action(ctrl, weak.clone(), h),
        "open_topic" => {
            let url = ctrl
                .engine
                .backup
                .lock()
                .ok()
                .and_then(|b| b.records.get(&h).and_then(|r| r.topic_url.clone()))
                .unwrap_or_default();
            if !url.trim().is_empty() {
                open_configured_url(ctrl, Some(weak.clone()), url, "Страница раздачи");
            }
        }
        "delete" => delete_torrent_action(ctrl, weak.clone(), h),
        _ => {}
    }
}
