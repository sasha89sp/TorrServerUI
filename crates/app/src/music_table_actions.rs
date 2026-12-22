//! Action dispatcher for Step 4 music tabs inside `UnifiedTableV2`.
//! Routes play, like/dislike, queue add/next/reorder, P2P seed/stop, reveal, copy magnet,
//! open web, share, remove-from-list vs delete-from-disk, and edit tags without losing
//! any existing player/wave/playlist logic.

use std::sync::Arc;
use torrserver_core::{
    is_music_tab_id, normalize_managed_tab_id, MusicTrack, TAB_MUSIC, TAB_MUSIC_PLAYLISTS,
    TAB_MUSIC_SEARCH, TAB_MUSIC_TOP_CHART, TAB_MUSIC_TOP_TRACKERS, TAB_MY_MUSIC, TAB_MY_TRACKS,
    TAB_MY_WAVE, TAB_MY_WAVE_ALL_PLAYLISTS, TAB_MY_WAVE_SUB, TAB_QUEUE,
};
use torrserver_platform::set_clipboard_text;
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, MusicPlaylistsState, ShareState};

use crate::music_actions::{
    copy_track_magnet_action, delete_saved_track_action, dislike_track_action,
    reveal_track_in_file_manager_action, save_track_to_disk_async, toggle_track_like_action,
};
use crate::music_bridge::push_music_ui_async;
use crate::music_direct_actions::{handle_chart_track_extra_action, remove_queue_track_action};
use crate::music_explore::play_chart_track_action;
use crate::music_wave::play_specific_track;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn is_active_music_table(ctrl: &AppController) -> bool {
    is_music_tab_id(&ctrl.zones.current_tab_id())
}

fn find_music_track_in_tab(ctrl: &AppController, norm_tab: &str, row_id: &str) -> Option<MusicTrack> {
    match norm_tab {
        TAB_MY_TRACKS => ctrl.music.library.lock().ok()?.iter().find(|t| t.id == row_id).cloned(),
        TAB_QUEUE => ctrl.music.queue.lock().ok()?.iter().find(|t| t.id == row_id).cloned(),
        TAB_MUSIC_SEARCH => ctrl.music.direct_search_tracks.lock().ok()?.iter().find(|t| t.id == row_id).cloned(),
        _ => ctrl.music.wave_tracks.lock().ok()?.iter().find(|t| t.id == row_id).cloned(),
    }
}

/// Reorders a track inside `ctrl.music.queue` (supports ↑↓ clicks and Queue D&D).
pub fn move_queue_track_action(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    track_id: &str,
    delta: i32,
) {
    let moved = ctrl.music.queue.lock().ok().map(|mut q| {
        let Some(pos) = q.iter().position(|t| t.id == track_id) else {
            return false;
        };
        let target = if delta < 0 {
            pos.saturating_sub((-delta) as usize)
        } else {
            (pos + delta as usize).min(q.len().saturating_sub(1))
        };
        if target == pos {
            return false;
        }
        if let Some(item) = q.remove(pos) {
            q.insert(target, item);
            return true;
        }
        false
    });
    if moved == Some(true) {
        push_music_ui_async(ctrl, weak);
        if let Some(win) = weak.upgrade() {
            crate::music_table_rows::sync_music_table_rows_to_ui(ctrl, &win);
        }
    }
}

pub fn handle_music_table_row_action(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    row_id: &str,
    col_id: &str,
) {
    let norm = normalize_managed_tab_id(&ctrl.zones.current_tab_id());
    if norm == TAB_MUSIC_TOP_CHART {
        let idx = row_id.strip_prefix("chart:").and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
        match col_id {
            "act_play" => play_chart_track_action(ctrl, weak.clone(), idx),
            "act_queue_add" | "act_play_next" => {
                handle_chart_track_extra_action(ctrl, weak.clone(), idx, 1);
            }
            "act_download" => handle_chart_track_extra_action(ctrl, weak.clone(), idx, 2),
            "act_lyrics" => show_toast(&ctrl.runtime, weak, "Поиск текста песни для трека из чарта"),
            _ => play_chart_track_action(ctrl, weak.clone(), idx),
        }
        return;
    }

    if norm == TAB_MUSIC_TOP_TRACKERS {
        let rel = ctrl.music.top_releases.lock().ok().and_then(|l| l.iter().find(|r| r.id == row_id).cloned());
        if let Some(r) = rel {
            match col_id {
                "act_copy_magnet" => copy_track_magnet_action(ctrl, weak, &r.magnet),
                "act_share" => {
                    if let Some(win) = weak.upgrade() {
                        let sh = win.global::<ShareState>();
                        sh.set_item_kind_label(SharedString::from("Релиз"));
                        sh.set_share_title(SharedString::from(r.title.as_str()));
                        sh.set_magnet_link(SharedString::from(r.magnet.as_str()));
                        sh.set_formatted_preview(SharedString::from(format!("{}\n{}", r.title, r.magnet)));
                        sh.set_modal_open(true);
                    }
                }
                _ => {
                    let rid = r.id.clone();
                    crate::music_explore::toggle_expand_music_release_action(ctrl, weak.clone(), rid);
                    show_toast(&ctrl.runtime, weak, format!("Релиз открыт: {}", r.title));
                }
            }
        }
        return;
    }

    if matches!(norm, TAB_MUSIC_PLAYLISTS | TAB_MY_WAVE_ALL_PLAYLISTS) {
        if let Some(win) = weak.upgrade() {
            let ps = win.global::<MusicPlaylistsState>();
            match col_id {
                "act_play" => {
                    ps.invoke_select_playlist(SharedString::from(row_id));
                    ps.invoke_play_all();
                }
                "act_delete_disk" => ps.invoke_delete_playlist(SharedString::from(row_id)),
                _ => ps.invoke_select_playlist(SharedString::from(row_id)),
            }
        }
        return;
    }

    let Some(track) = find_music_track_in_tab(ctrl, norm, row_id) else {
        return;
    };

    match col_id {
        "act_play" => play_specific_track(ctrl, weak.clone(), track, true),
        "act_like" => toggle_track_like_action(ctrl, weak.clone(), track),
        "act_dislike" => dislike_track_action(ctrl, weak.clone(), track),
        "act_queue_add" => {
            if let Ok(mut q) = ctrl.music.queue.lock() {
                q.push_back(track.clone());
            }
            push_music_ui_async(ctrl, weak);
            show_toast(&ctrl.runtime, weak, format!("Добавлено в очередь: {}", track.title));
        }
        "act_play_next" => {
            if let Ok(mut q) = ctrl.music.queue.lock() {
                q.push_front(track.clone());
            }
            push_music_ui_async(ctrl, weak);
            show_toast(&ctrl.runtime, weak, format!("Следующим в очереди: {}", track.title));
        }
        "act_add_playlist" => {
            if let Some(win) = weak.upgrade() {
                win.global::<MusicPlaylistsState>()
                    .invoke_open_add_track(SharedString::from(track.id), SharedString::from(track.title));
            }
        }
        "act_download" => save_track_to_disk_async(ctrl, weak.clone(), track),
        "act_seed" => crate::downloads_rqbit::toggle_music_track_seeding(ctrl, weak.clone(), track),
        "act_reveal" => reveal_track_in_file_manager_action(ctrl, weak, &track.saved_path),
        "act_copy_magnet" => copy_track_magnet_action(ctrl, weak, &track.magnet),
        "act_open_web" => {
            let url = if !track.stream_url.trim().is_empty() {
                track.stream_url.clone()
            } else {
                track.magnet.clone()
            };
            if url.starts_with("http://") || url.starts_with("https://") {
                let _ = torrserver_platform::open_url_in_browser(&url);
            } else if !url.is_empty() {
                let _ = set_clipboard_text(&url);
                show_toast(&ctrl.runtime, weak, "Ссылка скопирована для браузера");
            }
        }
        "act_share" => {
            if let Some(win) = weak.upgrade() {
                win.global::<ShareState>()
                    .invoke_share_music_track(SharedString::from(track.id.as_str()));
            }
        }
        "act_move_queue" | "act_move_queue_up" => {
            if norm == TAB_QUEUE {
                move_queue_track_action(ctrl, weak, row_id, -1);
            }
        }
        "act_move_queue_down" => {
            if norm == TAB_QUEUE {
                move_queue_track_action(ctrl, weak, row_id, 1);
            }
        }
        "act_remove_list" => {
            if norm == TAB_QUEUE {
                remove_queue_track_action(ctrl, weak, row_id);
                if let Some(win) = weak.upgrade() {
                    crate::music_table_rows::sync_music_table_rows_to_ui(ctrl, &win);
                }
            } else {
                // Explicitly remove from likes/list while KEEPING file on disk!
                let db = ctrl.db.clone();
                let tid = track.id.clone();
                let c_bg = Arc::clone(ctrl);
                let w_bg = weak.clone();
                ctrl.runtime.spawn_blocking(move || {
                    let _ = db.set_music_track_liked(&tid, false);
                    c_bg.music.refresh_from_db(&db);
                    push_music_ui_async(&c_bg, &w_bg);
                });
                show_toast(&ctrl.runtime, weak, "Убрано из списка (файл сохранён на диске)");
            }
        }
        "act_delete_disk" => {
            delete_saved_track_action(ctrl, weak.clone(), track.id);
        }
        "act_edit_tags" | "act_more" => {
            show_toast(&ctrl.runtime, weak, format!("Теги / свойства: {} — {}", track.artist, track.title));
        }
        "act_lyrics" => {
            show_toast(&ctrl.runtime, weak, format!("Текст песни: {} — {}", track.artist, track.title));
        }
        _ => {}
    }
}

pub fn handle_music_table_double_click(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    row_id: &str,
) {
    let norm = normalize_managed_tab_id(&ctrl.zones.current_tab_id());
    if matches!(
        norm,
        TAB_MUSIC | TAB_MY_MUSIC | TAB_MY_WAVE | TAB_MY_WAVE_SUB | TAB_MUSIC_SEARCH | TAB_MY_TRACKS | TAB_QUEUE | TAB_MUSIC_TOP_CHART
    ) {
        handle_music_table_row_action(ctrl, weak, row_id, "act_play");
    }
}
