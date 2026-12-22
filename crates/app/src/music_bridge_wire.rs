use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::{
    format_music_duration, MusicDiscoveryLevel, MusicGenre, MusicLanguageFilter, MusicSearchFormat,
    MusicSubgenre, MusicTopMode, MusicTopPeriod, MusicVibeFilter,
};
use torrserver_platform::AudioPlaybackState;
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, MiniConsoleState, MusicState};

use crate::music_actions::{
    copy_track_lan_action, copy_track_magnet_action, delete_saved_track_action,
    dislike_track_action, reveal_track_in_file_manager_action, save_track_to_disk_async,
    toggle_track_like_action, toggle_tv_cast_action,
};
use crate::music_bridge::{push_music_ui_async, wire_music_settings_callbacks};
use crate::music_explore::{
    handle_release_track_action, load_music_top_action, play_chart_track_action,
    run_music_search_tab_action, toggle_expand_music_release_action,
};
use crate::music_wave::{play_next_wave_track, play_specific_track, stop_tv_playback_async};
use crate::viewmodel::AppController;

fn on_wave_filter_changed(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    if let Ok(mut q) = ctrl.music.queue.lock() {
        q.clear();
    }
    let active = ctrl.music.current_track.lock().map(|g| g.is_some()).unwrap_or(false)
        || ctrl.music.is_loading.load(Ordering::SeqCst);
    push_music_ui_async(ctrl, weak);
    if active {
        play_next_wave_track(ctrl, weak.clone(), false);
    }
}

pub fn wire_music_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let m = ui.global::<MusicState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_play_pause(move || {
            if !c.music.current_track.lock().map(|g| g.is_some()).unwrap_or(false) {
                play_next_wave_track(&c, w.clone(), false);
                return;
            }
            if c.music.tv_cast_enabled.load(Ordering::SeqCst) {
                stop_tv_playback_async(&c);
                c.music.bump_generation();
                c.music.set_status("Остановлено на ТВ");
                push_music_ui_async(&c, &w);
                return;
            }
            match c.music.player.snapshot().state {
                AudioPlaybackState::Playing => {
                    c.music.player.pause();
                    c.music.set_status("Пауза");
                    push_music_ui_async(&c, &w);
                }
                AudioPlaybackState::Paused => {
                    c.music.player.resume();
                    c.music.set_status("Играет");
                    push_music_ui_async(&c, &w);
                }
                _ => play_next_wave_track(&c, w.clone(), false),
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_stop_music(move || {
            c.music.bump_generation();
            c.music.mark_loading(false);
            c.music.player.stop();
            if c.music.tv_cast_enabled.load(Ordering::SeqCst) {
                stop_tv_playback_async(&c);
            }
            if let Ok(mut cur) = c.music.current_track.lock() {
                *cur = None;
            }
            c.music.set_status("Воспроизведение остановлено");
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_next_track(move || play_next_wave_track(&c, w.clone(), true));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_prev_track(move || {
            if let Some(track) = c.music.session_history.lock().ok().and_then(|mut h| h.pop()) {
                play_specific_track(&c, w.clone(), track, false);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_like(move || {
            if let Some(tr) = c.music.current_track.lock().ok().and_then(|g| g.clone()) {
                toggle_track_like_action(&c, w.clone(), tr);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_dislike_track(move || {
            if let Some(tr) = c.music.current_track.lock().ok().and_then(|g| g.clone()) {
                dislike_track_action(&c, w.clone(), tr);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_save_current_track(move || {
            if let Some(tr) = c.music.current_track.lock().ok().and_then(|g| g.clone()) {
                save_track_to_disk_async(&c, w.clone(), tr);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_reveal_current_track(move || {
            if let Some(tr) = c.music.current_track.lock().ok().and_then(|g| g.clone()) {
                reveal_track_in_file_manager_action(&c, &w, &tr.saved_path);
            }
        });
    }
    // Smart Wave filters
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_set_mood(move |idx| {
            if let Ok(mut f) = c.music.wave_filter.lock() {
                f.genre = MusicGenre::from_index(idx);
            }
            on_wave_filter_changed(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_set_subgenre(move |idx| {
            if let Ok(mut f) = c.music.wave_filter.lock() {
                f.subgenre = MusicSubgenre::from_index(idx);
            }
            on_wave_filter_changed(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_subgenres(move || {
            let next = !c.music.subgenres_expanded.load(Ordering::SeqCst);
            c.music.subgenres_expanded.store(next, Ordering::SeqCst);
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_set_language(move |idx| {
            if let Ok(mut f) = c.music.wave_filter.lock() {
                f.language = MusicLanguageFilter::from_index(idx);
            }
            on_wave_filter_changed(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_set_vibe(move |idx| {
            if let Ok(mut f) = c.music.wave_filter.lock() {
                f.vibe = MusicVibeFilter::from_index(idx);
            }
            on_wave_filter_changed(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_set_familiarity(move |idx| {
            let level = MusicDiscoveryLevel::from_index(idx);
            if let Ok(mut f) = c.music.wave_filter.lock() {
                f.familiarity = level;
            }
            c.mutate_settings(|s| s.music.discovery_level = level);
            on_wave_filter_changed(&c, &w);
        });
    }
    // Volume, seek, mute, TV, queue
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_set_volume(move |vol| {
            let v = vol.clamp(0.0, 1.0);
            c.music.muted.store(false, Ordering::SeqCst);
            if let Ok(mut g) = c.music.volume.lock() {
                *g = v;
            }
            c.music.player.set_volume(v);
            c.mutate_settings(|s| s.music.volume = v);
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_seek_to(move |frac| {
            if c.music.tv_cast_enabled.load(Ordering::SeqCst)
                || c.music.is_loading.load(Ordering::SeqCst)
            {
                return;
            }
            let f = frac.clamp(0.0, 1.0);
            let snap = c.music.player.snapshot();
            let dur_ms = if snap.duration_ms > 0 {
                snap.duration_ms
            } else {
                c.music
                    .current_track
                    .lock()
                    .ok()
                    .and_then(|g| g.as_ref().map(|t| t.duration_ms))
                    .unwrap_or(0)
            };
            if dur_ms == 0 {
                return;
            }
            let target_ms = ((dur_ms as f64) * (f as f64)).round() as u64;
            c.music.player.seek(target_ms);
            if let Some(win) = w.upgrade() {
                let ms = win.global::<MusicState>();
                ms.set_progress(f);
                ms.set_position_text(SharedString::from(format_music_duration(target_ms)));
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_play_queue_track(move |id| {
            let tid = id.to_string();
            let chosen = c
                .music
                .queue
                .lock()
                .ok()
                .and_then(|mut q| q.iter().position(|t| t.id == tid).and_then(|i| q.remove(i)));
            if let Some(track) = chosen {
                play_specific_track(&c, w.clone(), track, true);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_mute(move || {
            let next = !c.music.muted.load(Ordering::SeqCst);
            c.music.muted.store(next, Ordering::SeqCst);
            c.music.player.set_volume(c.music.effective_volume());
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_tv_cast(move || toggle_tv_cast_action(&c, w.clone()));
    }
    // 5-tab navigation (+ pinned search playlists) & lazy-load Top on first visit
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_select_subtab(move |tab| {
            let clamped = tab.clamp(0, 6) as u8;
            c.music.subtab.store(clamped, Ordering::SeqCst);
            if clamped != 5 {
                if let Ok(mut act) = c.music.active_pinned_id.lock() {
                    act.clear();
                }
            }
            push_music_ui_async(&c, &w);
            if clamped == 1 && !c.music.top_loaded_once.load(Ordering::SeqCst) {
                load_music_top_action(&c, w.clone());
            }
            if let Some(win) = w.upgrade() {
                let tid = crate::zones_bridge::music_tab_id_for_state(&c);
                crate::zones_bridge::switch_to_named_tab_id(&c, &win, tid);
            }
        });
    }
    // Library actions
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_play_library_track(move |id| {
            let tid = id.to_string();
            let picked = c.music.library.lock().ok().and_then(|l| {
                let idx = l.iter().position(|t| t.id == tid)?;
                let current = l[idx].clone();
                let next_tracks: Vec<_> = l[idx + 1..].iter().cloned().collect();
                Some((idx, l.len(), current, next_tracks))
            });
            if let Some((idx, total, tr, next_tracks)) = picked {
                let queued_cnt = next_tracks.len();
                if let Ok(mut q) = c.music.queue.lock() {
                    q.clear();
                    for nt in next_tracks {
                        q.push_back(nt);
                    }
                }
                c.logger.info(format!(
                    "Music library play #{}/{total}: «{} — {}» (source={}, queued next={queued_cnt})",
                    idx + 1,
                    tr.artist,
                    tr.title,
                    tr.source_provider
                ));
                play_specific_track(&c, w.clone(), tr, true);
            } else {
                c.logger.warn(format!("Music library play failed: track id={tid} not found"));
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_library_like(move |id| {
            let tid = id.to_string();
            if let Some(tr) = c.music.library.lock().ok().and_then(|l| l.iter().find(|t| t.id == tid).cloned()) {
                toggle_track_like_action(&c, w.clone(), tr);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_save_library_track(move |id| {
            let tid = id.to_string();
            if let Some(tr) = c.music.library.lock().ok().and_then(|l| l.iter().find(|t| t.id == tid).cloned()) {
                save_track_to_disk_async(&c, w.clone(), tr);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_delete_saved_track(move |id| delete_saved_track_action(&c, w.clone(), id.to_string()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_reveal_library_track(move |id| {
            let tid = id.to_string();
            if let Some(tr) = c.music.library.lock().ok().and_then(|l| l.iter().find(|t| t.id == tid).cloned()) {
                reveal_track_in_file_manager_action(&c, &w, &tr.saved_path);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_copy_track_magnet(move |id| {
            let tid = id.to_string();
            if let Some(tr) = c.music.library.lock().ok().and_then(|l| l.iter().find(|t| t.id == tid).cloned()) {
                copy_track_magnet_action(&c, &w, &tr.magnet);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_copy_track_lan(move |id| {
            let tid = id.to_string();
            if let Some(tr) = c.music.library.lock().ok().and_then(|l| l.iter().find(|t| t.id == tid).cloned()) {
                copy_track_lan_action(&c, &w, &tr);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_library_seeding(move |id| {
            let tid = id.to_string();
            if let Some(tr) = c.music.library.lock().ok().and_then(|l| l.iter().find(|t| t.id == tid).cloned()) {
                crate::downloads_rqbit::toggle_music_track_seeding(&c, w.clone(), tr);
            }
        });
    }
    // Top & Search callbacks
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_set_top_mode(move |idx| {
            let next_mode = MusicTopMode::from_index(idx);
            if let Ok(mut g) = c.music.top_mode.lock() {
                *g = next_mode;
            }
            if let Some(win) = w.upgrade() {
                let target = if next_mode == MusicTopMode::TrackerReleases {
                    "music_top_trackers"
                } else {
                    "music_top_chart"
                };
                crate::zones_bridge::switch_to_named_tab_id(&c, &win, target);
            }
            load_music_top_action(&c, w.clone());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_set_top_period(move |idx| {
            if let Ok(mut g) = c.music.top_period.lock() {
                *g = MusicTopPeriod::from_index(idx);
            }
            load_music_top_action(&c, w.clone());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_refresh_top(move || load_music_top_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_play_chart_track(move |idx| {
            if idx >= 0 {
                play_chart_track_action(&c, w.clone(), idx as usize);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_submit_music_search(move |q| run_music_search_tab_action(&c, w.clone(), q.to_string()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_set_music_search_format(move |idx| {
            if let Ok(mut g) = c.music.search_format.lock() {
                *g = MusicSearchFormat::from_index(idx);
            }
            let q = c.music.search_query.lock().map(|g| g.clone()).unwrap_or_default();
            if !q.trim().is_empty() {
                run_music_search_tab_action(&c, w.clone(), q);
            } else {
                push_music_ui_async(&c, &w);
            }
        });
    }
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    m.on_toggle_expand_release(move |rid| toggle_expand_music_release_action(&c, w.clone(), rid.to_string()));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    m.on_play_release_track(move |rid, tid| handle_release_track_action(&c, w.clone(), rid.to_string(), tid.to_string(), 0));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    m.on_enqueue_release_track(move |rid, tid| handle_release_track_action(&c, w.clone(), rid.to_string(), tid.to_string(), 1));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    m.on_save_release_track(move |rid, tid| handle_release_track_action(&c, w.clone(), rid.to_string(), tid.to_string(), 2));
    let w = ui.as_weak();
    m.on_open_music_settings(move || {
        if let Some(win) = w.upgrade() {
            win.global::<MiniConsoleState>().set_settings_subtab(8);
            win.set_active_tab(6);
        }
    });

    wire_music_settings_callbacks(ctrl, ui);
    crate::music_bridge_extra::wire_extra_music_callbacks(ctrl, ui);
}
