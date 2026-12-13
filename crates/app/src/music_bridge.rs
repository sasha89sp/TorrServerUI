use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::{
    audio_extension, format_bytes, format_music_duration, format_taste_summary_ru, MusicMood,
};
use torrserver_platform::AudioPlaybackState;
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, MiniConsoleState, MusicQueueRow, MusicState, MusicTrackRow};

pub use crate::music_actions::resolve_effective_music_dir;
use crate::music_actions::{
    delete_saved_track_action, dislike_track_action, save_track_to_disk_async,
    toggle_track_like_action, toggle_tv_cast_action, wire_music_settings_callbacks,
};
use crate::music_wave::{play_next_wave_track, play_specific_track, stop_tv_playback_async};
use crate::viewmodel::AppController;

pub fn sync_music_ui(ctrl: &AppController, ui: &MainWindow) {
    let m = ui.global::<MusicState>();
    let cfg = ctrl
        .settings
        .lock()
        .map(|s| s.music.clone())
        .unwrap_or_default();
    let cur = ctrl.music.current_track.lock().ok().and_then(|g| g.clone());
    let snap = ctrl.music.player.snapshot();
    let tv_on = ctrl.music.tv_cast_enabled.load(Ordering::SeqCst);
    let loading = ctrl.music.is_loading.load(Ordering::SeqCst);
    let saving = ctrl.music.is_saving.load(Ordering::SeqCst);
    let status = ctrl
        .music
        .status_text
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let mood = ctrl
        .music
        .active_mood
        .lock()
        .map(|g| g.as_index())
        .unwrap_or(0);
    let tastes = ctrl.music.tastes.lock().map(|g| g.clone()).unwrap_or_default();
    let lib = ctrl.music.library.lock().map(|g| g.clone()).unwrap_or_default();
    let can_prev = ctrl
        .music
        .session_history
        .lock()
        .map(|g| !g.is_empty())
        .unwrap_or(false);
    let tv_lbl = ctrl
        .music
        .tv_device
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|d| d.friendly_name.clone()))
        .unwrap_or_default();
    let cur_id = cur.as_ref().map(|t| t.id.clone()).unwrap_or_default();

    m.set_has_track(cur.is_some());
    m.set_is_loading(loading);
    m.set_is_playing(if tv_on {
        cur.is_some() && !loading
    } else {
        snap.state == AudioPlaybackState::Playing
    });
    m.set_is_paused(!tv_on && snap.state == AudioPlaybackState::Paused);
    m.set_status_text(SharedString::from(status));
    m.set_active_mood(mood);
    m.set_subtab(ctrl.music.subtab.load(Ordering::SeqCst) as i32);
    m.set_can_go_prev(can_prev);
    m.set_muted(ctrl.music.muted.load(Ordering::SeqCst));
    m.set_volume(ctrl.music.volume.lock().map(|g| *g).unwrap_or(cfg.volume));
    m.set_tv_cast_enabled(tv_on);
    m.set_tv_device_label(SharedString::from(tv_lbl));
    m.set_track_saving(saving);

    if let Some(ref tr) = cur {
        let is_saved = !tr.saved_path.is_empty() && Path::new(&tr.saved_path).is_file();
        m.set_track_id(SharedString::from(tr.id.as_str()));
        m.set_track_title(SharedString::from(tr.title.as_str()));
        m.set_track_artist(SharedString::from(tr.artist.as_str()));
        m.set_track_genre(SharedString::from(tr.genre.as_str()));
        m.set_track_reason(SharedString::from(tr.reason_label.as_str()));
        m.set_track_liked(tr.liked);
        m.set_track_saved(is_saved);
    } else {
        m.set_track_id(SharedString::default());
        m.set_track_title(SharedString::from("Моя волна"));
        m.set_track_artist(SharedString::from(
            "Персональное радио на основе ваших вкусов",
        ));
        m.set_track_genre(SharedString::default());
        m.set_track_reason(SharedString::default());
        m.set_track_liked(false);
        m.set_track_saved(false);
        m.set_has_cover(false);
        m.set_progress(0.0);
        m.set_position_text(SharedString::from("0:00"));
        m.set_duration_text(SharedString::from("0:00"));
    }

    m.set_taste_summary(SharedString::from(format_taste_summary_ru(&tastes)));
    m.set_library_count(lib.len() as i32);
    let rows: Vec<MusicTrackRow> = lib
        .iter()
        .map(|t| {
            let saved = !t.saved_path.is_empty() && Path::new(&t.saved_path).is_file();
            MusicTrackRow {
                id: SharedString::from(t.id.as_str()),
                title: SharedString::from(t.title.as_str()),
                artist: SharedString::from(t.artist.as_str()),
                genre: SharedString::from(t.genre.as_str()),
                size_text: SharedString::from(if t.file_size > 0 {
                    format_bytes(t.file_size)
                } else {
                    String::new()
                }),
                liked: t.liked,
                saved,
                playing: !cur_id.is_empty() && t.id == cur_id,
            }
        })
        .collect();
    m.set_library_tracks(ModelRc::new(VecModel::from(rows)));

    let queue_rows: Vec<MusicQueueRow> = ctrl
        .music
        .queue
        .lock()
        .map(|q| {
            q.iter()
                .take(8)
                .map(|t| {
                    let ext = audio_extension(&t.file_name).to_ascii_uppercase();
                    MusicQueueRow {
                        id: SharedString::from(t.id.as_str()),
                        title: SharedString::from(t.title.as_str()),
                        artist: SharedString::from(t.artist.as_str()),
                        format_tag: SharedString::from(ext),
                        size_text: SharedString::from(if t.file_size > 0 {
                            format_bytes(t.file_size)
                        } else {
                            String::new()
                        }),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    m.set_queue_tracks(ModelRc::new(VecModel::from(queue_rows)));

    // Settings -> Music sync
    let dir_display = resolve_effective_music_dir(ctrl).display().to_string();
    m.set_auto_download_liked(cfg.auto_download_liked);
    m.set_music_dir(SharedString::from(dir_display));
    m.set_quality_pref(cfg.quality_pref.as_index());
    m.set_discovery_level(cfg.discovery_level.as_index());
    m.set_auto_pause_on_video(cfg.auto_pause_on_video);
}

pub fn push_music_ui_async(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            sync_music_ui(&c, &win);
        }
    });
}

/// Automatically pauses «Моя волна» when a movie/series playback starts if enabled in Music settings.
pub fn pause_music_for_video_if_enabled(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let enabled = ctrl
        .settings
        .lock()
        .map(|s| s.music.auto_pause_on_video)
        .unwrap_or(true);
    if !enabled {
        return;
    }
    if ctrl.music.tv_cast_enabled.load(Ordering::SeqCst) {
        stop_tv_playback_async(ctrl);
        ctrl.music.set_status("Пауза (запущен фильм)");
        push_music_ui_async(ctrl, weak);
        return;
    }
    let snap = ctrl.music.player.snapshot();
    if snap.state == AudioPlaybackState::Playing {
        ctrl.music.player.pause();
        ctrl.music.set_status("Пауза (запущен фильм)");
        push_music_ui_async(ctrl, weak);
    }
}

pub fn wire_music_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let m = ui.global::<MusicState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_play_pause(move || {
            let has_track = c.music.current_track.lock().map(|g| g.is_some()).unwrap_or(false);
            if !has_track {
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
            let snap = c.music.player.snapshot();
            match snap.state {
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
            c.music.is_loading.store(false, Ordering::SeqCst);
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
            let prev = c.music.session_history.lock().ok().and_then(|mut h| h.pop());
            if let Some(track) = prev {
                play_specific_track(&c, w.clone(), track, false);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_like(move || {
            let cur_opt = c.music.current_track.lock().ok().and_then(|g| g.clone());
            if let Some(track) = cur_opt {
                toggle_track_like_action(&c, w.clone(), track);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_dislike_track(move || {
            let cur_opt = c.music.current_track.lock().ok().and_then(|g| g.clone());
            if let Some(track) = cur_opt {
                dislike_track_action(&c, w.clone(), track);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_save_current_track(move || {
            let cur_opt = c.music.current_track.lock().ok().and_then(|g| g.clone());
            if let Some(track) = cur_opt {
                save_track_to_disk_async(&c, w.clone(), track);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_set_mood(move |idx| {
            let mood = MusicMood::from_index(idx);
            if let Ok(mut g) = c.music.active_mood.lock() {
                *g = mood;
            }
            if let Ok(mut q) = c.music.queue.lock() {
                q.clear();
            }
            let active = c.music.current_track.lock().map(|g| g.is_some()).unwrap_or(false)
                || c.music.is_loading.load(Ordering::SeqCst);
            push_music_ui_async(&c, &w);
            if active {
                play_next_wave_track(&c, w.clone(), false);
            }
        });
    }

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
            if snap.duration_ms == 0 {
                return;
            }
            let target_ms = ((snap.duration_ms as f64) * (f as f64)).round() as u64;
            c.music.player.seek(target_ms);
            let pos_txt = format_music_duration(target_ms);
            if let Some(win) = w.upgrade() {
                let ms = win.global::<MusicState>();
                ms.set_progress(f);
                ms.set_position_text(SharedString::from(pos_txt));
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_play_queue_track(move |id| {
            let tid = id.to_string();
            let chosen = c.music.queue.lock().ok().and_then(|mut q| {
                q.iter()
                    .position(|t| t.id == tid)
                    .and_then(|idx| q.remove(idx))
            });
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

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_select_subtab(move |tab| {
            c.music.subtab.store(if tab == 1 { 1 } else { 0 }, Ordering::SeqCst);
            push_music_ui_async(&c, &w);
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_play_library_track(move |id| {
            let tid = id.to_string();
            let found = c
                .music
                .library
                .lock()
                .ok()
                .and_then(|l| l.iter().find(|t| t.id == tid).cloned());
            if let Some(track) = found {
                c.music.subtab.store(0, Ordering::SeqCst);
                play_specific_track(&c, w.clone(), track, true);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_library_like(move |id| {
            let tid = id.to_string();
            let found = c
                .music
                .library
                .lock()
                .ok()
                .and_then(|l| l.iter().find(|t| t.id == tid).cloned());
            if let Some(track) = found {
                toggle_track_like_action(&c, w.clone(), track);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_save_library_track(move |id| {
            let tid = id.to_string();
            let found = c
                .music
                .library
                .lock()
                .ok()
                .and_then(|l| l.iter().find(|t| t.id == tid).cloned());
            if let Some(track) = found {
                save_track_to_disk_async(&c, w.clone(), track);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_delete_saved_track(move |id| {
            delete_saved_track_action(&c, w.clone(), id.to_string());
        });
    }

    {
        let w = ui.as_weak();
        m.on_open_music_settings(move || {
            if let Some(win) = w.upgrade() {
                win.global::<MiniConsoleState>().set_settings_subtab(8);
                win.set_active_tab(6);
            }
        });
    }

    wire_music_settings_callbacks(ctrl, ui);
}
