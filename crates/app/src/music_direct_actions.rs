use chrono::Utc;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::{music_track_match_score, MusicSearchFormat, MusicTrack, PinnedMusicPlaylist};
use torrserver_infra::search_direct_music_tracks_with_settings;
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::music_actions::{save_track_to_disk_async, toggle_track_like_action};
use crate::music_bridge::push_music_ui_async;
use crate::music_search_helper::run_music_search_tab_action;
use crate::music_wave::play_specific_track;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_failover::resolve_active_vpn_socks5h;

fn find_wave_track(ctrl: &AppController, tid: &str) -> Option<MusicTrack> {
    ctrl.music
        .wave_tracks
        .lock()
        .ok()
        .and_then(|g| g.iter().find(|t| t.id == tid).cloned())
}

fn find_direct_track(ctrl: &AppController, tid: &str) -> Option<MusicTrack> {
    ctrl.music
        .direct_search_tracks
        .lock()
        .ok()
        .and_then(|g| g.iter().find(|t| t.id == tid).cloned())
}

pub fn handle_wave_track_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    track_id: &str,
    action: u8,
) {
    let Some(track) = find_wave_track(ctrl, track_id) else {
        return;
    };
    dispatch_track_action(ctrl, weak, track, action, false);
}

pub fn handle_direct_track_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    track_id: &str,
    action: u8,
) {
    let Some(track) = find_direct_track(ctrl, track_id) else {
        return;
    };
    dispatch_track_action(ctrl, weak, track, action, false);
}

fn dispatch_track_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    track: MusicTrack,
    action: u8,
    switch_to_wave: bool,
) {
    match action {
        0 => {
            if switch_to_wave {
                ctrl.music.subtab.store(0, Ordering::SeqCst);
            }
            play_specific_track(ctrl, weak, track, true);
        }
        1 => {
            if let Ok(mut q) = ctrl.music.queue.lock() {
                q.push_back(track.clone());
            }
            push_music_ui_async(ctrl, &weak);
            show_toast(&ctrl.runtime, &weak, format!("Добавлено в очередь: {}", track.title));
        }
        2 => save_track_to_disk_async(ctrl, weak, track),
        3 => toggle_track_like_action(ctrl, weak, track),
        _ => {}
    }
}

pub fn remove_queue_track_action(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    track_id: &str,
) {
    if let Ok(mut q) = ctrl.music.queue.lock() {
        if let Some(pos) = q.iter().position(|t| t.id == track_id) {
            q.remove(pos);
        }
    }
    push_music_ui_async(ctrl, weak);
}

pub fn clear_queue_action(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    if let Ok(mut q) = ctrl.music.queue.lock() {
        q.clear();
    }
    push_music_ui_async(ctrl, weak);
    show_toast(&ctrl.runtime, weak, "Очередь воспроизведения очищена");
}

/// Pins the current music search query into the playlist tab bar (`★ <query>`) and saves to SQLite.
pub fn pin_current_search_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let query = ctrl
        .music
        .search_query
        .lock()
        .map(|g| g.trim().to_string())
        .unwrap_or_default();
    if query.is_empty() {
        show_toast(&ctrl.runtime, &weak, "Сначала введите запрос в поиске музыки");
        return;
    }
    let fmt_idx = ctrl
        .music
        .search_format
        .lock()
        .map(|g| g.as_index())
        .unwrap_or(0);
    let playlist = PinnedMusicPlaylist {
        id: PinnedMusicPlaylist::make_id(&query, fmt_idx),
        query: query.clone(),
        format_index: fmt_idx,
        created_at: Utc::now().timestamp(),
    };
    let pid = playlist.id.clone();
    if let Ok(mut act) = ctrl.music.active_pinned_id.lock() {
        *act = pid.clone();
    }
    ctrl.music.subtab.store(5, Ordering::SeqCst);

    let db = ctrl.db.clone();
    let c_bg = Arc::clone(ctrl);
    let pl_save = playlist.clone();
    ctrl.runtime.spawn_blocking(move || {
        let _ = db.save_pinned_music_playlist(&pl_save);
        c_bg.music.refresh_from_db(&db);
        push_music_ui_async(&c_bg, &weak);
        show_toast(&c_bg.runtime, &weak, format!("Закреплён плейлист «{query}»"));
    });
}

pub fn select_pinned_playlist_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    pinned_id: String,
) {
    let pl_opt = ctrl
        .music
        .pinned_playlists
        .lock()
        .ok()
        .and_then(|g| g.iter().find(|p| p.id == pinned_id).cloned());
    let Some(pl) = pl_opt else {
        return;
    };
    if let Ok(mut act) = ctrl.music.active_pinned_id.lock() {
        *act = pl.id.clone();
    }
    if let Ok(mut fmt) = ctrl.music.search_format.lock() {
        *fmt = MusicSearchFormat::from_index(pl.format_index);
    }
    ctrl.music.subtab.store(5, Ordering::SeqCst);
    run_music_search_tab_action(ctrl, weak, pl.query);
}

pub fn unpin_playlist_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    pinned_id: String,
) {
    let db = ctrl.db.clone();
    let c_bg = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let _ = db.remove_pinned_music_playlist(&pinned_id);
        c_bg.music.refresh_from_db(&db);
        if let Ok(mut act) = c_bg.music.active_pinned_id.lock() {
            if *act == pinned_id {
                act.clear();
                c_bg.music.subtab.store(2, Ordering::SeqCst);
            }
        }
        push_music_ui_async(&c_bg, &weak);
        show_toast(&c_bg.runtime, &weak, "Плейлист откреплён");
    });
}

/// Handles `+` (1 = enqueue), `⬇` (2 = save offline), `♡` (3 = like) for a Top Chart item via keyless search.
pub fn handle_chart_track_extra_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    chart_idx: usize,
    action: u8,
) {
    let item_opt = ctrl
        .music
        .top_chart
        .lock()
        .ok()
        .and_then(|g| g.get(chart_idx).cloned());
    let Some(item) = item_opt else {
        return;
    };
    let q = format!("{} {}", item.artist, item.title);
    show_toast(&ctrl.runtime, &weak, format!("Ищем «{q}»…"));
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let proxy = resolve_active_vpn_socks5h(&c);
        let music_cfg = c.settings.lock().map(|s| s.music.clone()).unwrap_or_default();
        let ytdlp = c.music.active_ytdlp_path(music_cfg.ytdlp_enabled);
        let direct = search_direct_music_tracks_with_settings(
            &q,
            MusicSearchFormat::Any,
            proxy.as_deref(),
            ytdlp.as_deref(),
            8,
            &music_cfg.providers,
        )
        .await;
        let matched = direct
            .tracks
            .into_iter()
            .filter_map(|t| {
                let s = music_track_match_score(&t.title, &t.artist, &t.file_name, &item.title, &item.artist);
                (s > 0).then_some((s, t))
            })
            .max_by_key(|(s, _)| *s)
            .map(|(_, t)| t);
        if let Some(track) = matched {
            dispatch_track_action(&c, weak, track, action, false);
        } else {
            let msg = crate::music_fallback::format_provider_error_summary(
                &item.artist,
                &item.title,
                &direct.failed_providers,
                None,
            );
            show_toast(&c.runtime, &weak, msg);
        }
    });
}
