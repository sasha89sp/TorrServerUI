use std::collections::HashSet;
use std::sync::Arc;
use torrserver_core::TorrentNote;
use torrserver_infra::fetch_torrent_details;
use torrserver_platform::set_clipboard_text;
use torrserver_ui::slint::{self, ComponentHandle};
use torrserver_ui::{DetailsState, MainWindow};

use crate::details_state::{format_watched_files_json, now_unix_secs, DetailsContext};
use crate::details_ui::push_files_to_ui;
use crate::episode_sync::recompute_card_play_label;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn is_torrent_watched(details: &DetailsContext, hash: &str, is_series: bool) -> bool {
    let h = hash.trim().to_ascii_lowercase();
    if h.is_empty() {
        return false;
    }
    let watched = details.get_watched_for_hash(&h);
    if watched.is_empty() {
        return false;
    }
    if let Some(files) = details.get_files_for_hash(&h) {
        let mut target_ids: Vec<i32> = files
            .iter()
            .filter(|f| f.is_video)
            .map(|f| f.id.max(1))
            .collect();
        if target_ids.is_empty() {
            target_ids = files.iter().map(|f| f.id.max(1)).collect();
        }
        if !target_ids.is_empty() {
            return target_ids.iter().all(|id| watched.contains(id));
        }
    }
    !is_series || watched.contains(&1)
}

pub fn toggle_torrent_watched_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
) {
    let h = hash.trim().to_ascii_lowercase();
    if h.is_empty() {
        return;
    }
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak;
    ctrl.runtime.spawn(async move {
        let torrent = c_bg.engine.find_torrent(&h);
        let is_series = torrent.as_ref().map(|t| t.is_series).unwrap_or(false);
        let engine_cfg = c_bg
            .settings
            .lock()
            .map(|s| s.engine.clone())
            .unwrap_or_default();
        let client = c_bg.engine.build_client(&engine_cfg);

        let mut files = c_bg.details.get_files_for_hash(&h).unwrap_or_default();
        if files.is_empty() {
            if let Ok(details_data) = fetch_torrent_details(&client, &h).await {
                if !details_data.files.is_empty() {
                    c_bg.details.set_files_for_hash(&h, &details_data.files);
                    files = details_data.files;
                }
            }
        }

        let mut target_ids: Vec<i32> = files
            .iter()
            .filter(|f| f.is_video)
            .map(|f| f.id.max(1))
            .collect();
        if target_ids.is_empty() {
            target_ids = files.iter().map(|f| f.id.max(1)).collect();
        }
        if target_ids.is_empty() {
            target_ids.push(1);
        }

        let currently_watched = is_torrent_watched(&c_bg.details, &h, is_series);
        let mark_watched = !currently_watched;

        let new_watched: HashSet<i32> = if mark_watched {
            let mut next = c_bg.details.get_watched_for_hash(&h);
            for fid in &target_ids {
                c_bg.details.clear_recently_unwatched(&h, *fid);
                next.insert(*fid);
            }
            next
        } else {
            for fid in &target_ids {
                c_bg.details.mark_recently_unwatched(&h, *fid);
            }
            HashSet::new()
        };

        c_bg.details.set_watched_for_hash(&h, &new_watched);
        if c_bg.details.current_selected_hash() == h {
            if let Ok(mut w_cur) = c_bg.details.watched_ids.lock() {
                *w_cur = new_watched.clone();
            }
        }
        recompute_card_play_label(&c_bg, &h, is_series || files.len() > 1);

        let note_text = c_bg
            .db
            .get_torrent_note(&h)
            .ok()
            .flatten()
            .map(|r| r.note)
            .unwrap_or_default();
        let watched_json = format_watched_files_json(&new_watched);
        let db = c_bg.db.clone();
        let h_db = h.clone();
        let c_lan = Arc::clone(&c_bg);
        let _ = tokio::task::spawn_blocking(move || {
            let _ = db.upsert_torrent_note(&TorrentNote {
                hash: h_db,
                note: note_text,
                watched_files_json: watched_json,
                updated_at: now_unix_secs(),
            });
            crate::lan_bridge_app::sync_lan_bridge_state(&c_lan);
        })
        .await;

        for fid in &target_ids {
            let _ = if mark_watched {
                client.mark_file_viewed(&h, *fid).await
            } else {
                client.remove_file_viewed(&h, *fid).await
            };
        }

        let video_only = c_bg.details.video_only();
        let c_ui = Arc::clone(&c_bg);
        let w_ui = w_bg.clone();
        let h_ui = h.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_ui.upgrade() {
                if c_ui.details.current_selected_hash() == h_ui {
                    let ds = win.global::<DetailsState>();
                    ds.set_is_watched(mark_watched);
                    push_files_to_ui(&c_ui, &win, &h_ui, &files, &new_watched, video_only);
                }
                crate::engine_bridge::re_render_torrents_from_cache(&c_ui, &win);
            }
        });
        show_toast(
            &c_bg.runtime,
            &w_bg,
            if mark_watched {
                "Раздача отмечена как просмотренная."
            } else {
                "Отметка «Просмотрено» снята."
            },
        );
    });
}

pub fn copy_infohash_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
) {
    let h = hash.trim().to_ascii_lowercase();
    if h.is_empty() {
        return;
    }
    let c_bg = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || match set_clipboard_text(&h) {
        Ok(()) => show_toast(&c_bg.runtime, &weak, format!("InfoHash скопирован: {h}")),
        Err(e) => show_toast(&c_bg.runtime, &weak, format!("Ошибка буфера: {e}")),
    });
}
