use std::sync::Arc;
use torrserver_core::{build_magnet_with_trackers, format_bytes};
use torrserver_infra::save_history_atomic;
use torrserver_platform::open_url_in_browser;
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{HistoryItemRow, HistoryState, MainWindow};

use crate::details_state::now_unix_secs;
use crate::search_bridge::push_search_results_to_ui;
use crate::torrent_actions::play_torrent_action;
use crate::ui_sync::push_logs_to_ui;
use crate::viewmodel::AppController;

pub fn push_history_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let fav_only = ctrl
        .history
        .favorites_only
        .lock()
        .map(|g| *g)
        .unwrap_or(false);
    let query = ctrl
        .history
        .filter_query
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    let (total, favs, rows) = {
        let store = ctrl
            .history
            .store
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (total, favs) = store.counts();
        let rows: Vec<HistoryItemRow> = store
            .filtered(fav_only, &query)
            .into_iter()
            .map(|e| HistoryItemRow {
                hash: SharedString::from(e.hash.as_str()),
                title: SharedString::from(e.title.as_str()),
                tracker: SharedString::from(e.tracker.as_str()),
                size_text: SharedString::from(if e.size_bytes > 0 {
                    format_bytes(e.size_bytes)
                } else {
                    String::new()
                }),
                plays_text: SharedString::from(format!("▶ {}", e.play_count)),
                topic_url: SharedString::from(e.topic_url.as_str()),
                favorite: e.favorite,
            })
            .collect();
        (total, favs, rows)
    };

    let hs = ui.global::<HistoryState>();
    hs.set_favorites_only(fav_only);
    hs.set_total_count(total as i32);
    hs.set_favorites_count(favs as i32);
    hs.set_entries(ModelRc::new(VecModel::from(rows)));
}

pub fn wire_history_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let hs = ui.global::<HistoryState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        hs.on_set_favorites_only(move |fav_only| {
            if let Ok(mut g) = c.history.favorites_only.lock() {
                *g = fav_only;
            }
            if let Some(win) = w.upgrade() {
                push_history_to_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        hs.on_set_filter_query(move |q| {
            if let Ok(mut g) = c.history.filter_query.lock() {
                *g = q.to_string();
            }
            if let Some(win) = w.upgrade() {
                push_history_to_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        hs.on_play_entry(move |hash| {
            readd_and_optionally_play_history(&c, w.clone(), hash.to_string(), true);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        hs.on_readd_entry(move |hash| {
            readd_and_optionally_play_history(&c, w.clone(), hash.to_string(), false);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        hs.on_toggle_favorite(move |hash| {
            let h = hash.to_string();
            {
                let mut store = c.history.store.lock().unwrap_or_else(|e| e.into_inner());
                let (title, magnet, tracker, topic, size) = store
                    .find(&h)
                    .map(|e| {
                        (
                            e.title.clone(),
                            e.magnet.clone(),
                            e.tracker.clone(),
                            e.topic_url.clone(),
                            e.size_bytes,
                        )
                    })
                    .unwrap_or_default();
                store.toggle_favorite(&h, &title, &magnet, &tracker, &topic, size, now_unix_secs());
            }
            persist_history_async(&c);
            if let Some(win) = w.upgrade() {
                push_history_to_ui(&c, &win);
                push_search_results_to_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        hs.on_remove_entry(move |hash| {
            if let Ok(mut store) = c.history.store.lock() {
                store.remove_entry(hash.as_str());
            }
            persist_history_async(&c);
            if let Some(win) = w.upgrade() {
                push_history_to_ui(&c, &win);
                push_search_results_to_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        hs.on_clear_non_favorites(move || {
            if let Ok(mut store) = c.history.store.lock() {
                store.clear_non_favorites();
            }
            persist_history_async(&c);
            if let Some(win) = w.upgrade() {
                win.global::<HistoryState>()
                    .set_status_note(SharedString::from("Cleared history (favorites preserved)."));
                push_history_to_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        hs.on_open_entry_topic(move |url| {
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

#[allow(clippy::too_many_arguments)]
pub fn record_playback_in_history(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    hash: &str,
    title: &str,
    magnet: &str,
    tracker: &str,
    topic_url: &str,
    size_bytes: u64,
) {
    let effective_magnet = if magnet.trim().is_empty() {
        build_magnet_with_trackers(hash, title)
    } else {
        magnet.to_string()
    };
    {
        let mut store = ctrl
            .history
            .store
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        store.record_watch(
            hash,
            title,
            &effective_magnet,
            tracker,
            topic_url,
            size_bytes,
            now_unix_secs(),
        );
    }
    persist_history_async(ctrl);
    let ctrl_ui = Arc::clone(ctrl);
    let weak_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = weak_ui.upgrade() {
            push_history_to_ui(&ctrl_ui, &win);
        }
    });
}

pub fn persist_history_async(ctrl: &Arc<AppController>) {
    let snapshot = ctrl
        .history
        .store
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let path = ctrl.storage.paths.history_json.clone();
    let read_only = ctrl.storage.read_only;
    let logger = ctrl.logger.clone();
    ctrl.runtime.spawn_blocking(move || {
        if let Err(err) = save_history_atomic(&path, &snapshot, read_only) {
            logger.warn(format!("Failed to save history.json: {err}"));
        }
    });
}

fn readd_and_optionally_play_history(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
    play_after: bool,
) {
    let entry_opt = ctrl
        .history
        .store
        .lock()
        .ok()
        .and_then(|s| s.find(&hash).cloned());
    let Some(entry) = entry_opt else {
        return;
    };

    let ctrl_bg = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let already_on_server = ctrl_bg.engine.find_torrent(&entry.hash).is_some();
        let mut target_hash = entry.hash.clone();

        if !already_on_server || !play_after {
            let eng = ctrl_bg
                .settings
                .lock()
                .map(|s| s.engine.clone())
                .unwrap_or_default();
            let client = ctrl_bg.engine.build_client(&eng);
            let magnet = if entry.magnet.trim().is_empty() {
                build_magnet_with_trackers(&entry.hash, &entry.title)
            } else {
                entry.magnet.clone()
            };
            match client.add_magnet(&magnet, Some(&entry.title), None).await {
                Ok(added_hash) => {
                    target_hash = added_hash.clone();
                    {
                        let mut backup = ctrl_bg
                            .engine
                            .backup
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        backup.record_added(
                            &added_hash,
                            &entry.title,
                            &magnet,
                            &entry.tracker,
                            None,
                        );
                        let _ = backup.persist(
                            &ctrl_bg.storage.paths.torrserver_dir,
                            ctrl_bg.storage.read_only,
                        );
                    }
                    ctrl_bg
                        .logger
                        .info(format!("Auto-readded from history: {} ({added_hash})", entry.title));
                    set_history_note(&weak, format!("Re-added: {}", entry.title));
                }
                Err(err) => {
                    ctrl_bg.logger.warn(format!("History re-add failed: {err}"));
                    set_history_note(&weak, format!("Re-add failed: {err}"));
                    push_logs_async(&ctrl_bg, &weak);
                    return;
                }
            }
        }

        if play_after {
            play_torrent_action(&ctrl_bg, weak.clone(), target_hash);
        }
        push_logs_async(&ctrl_bg, &weak);
    });
}

fn set_history_note(weak: &slint::Weak<MainWindow>, msg: impl Into<String>) {
    let text = msg.into();
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            win.global::<HistoryState>()
                .set_status_note(SharedString::from(text));
        }
    });
}

fn push_logs_async(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let logs = ctrl.logger.recent_events();
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            push_logs_to_ui(&win, &logs);
        }
    });
}
