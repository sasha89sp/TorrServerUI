use chrono::Utc;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
#[cfg(not(target_os = "android"))]
use torrserver_core::{audio_extension, format_bytes, is_lossless_audio_filename};
use torrserver_core::{format_music_duration, MusicTrack};
#[cfg(not(target_os = "android"))]
use torrserver_infra::{
    cleanup_music_temp_cache, download_audio_to_file_with_progress, sanitize_fs_segment,
};
use torrserver_infra::get_renderer_transport_state;
use torrserver_platform::{set_android_foreground_service, AudioPlaybackState, AudioSource};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, MusicState};

use crate::music_bridge::push_music_ui_async;
#[cfg(not(target_os = "android"))]
use crate::music_discovery::spawn_prefetch_next_track;
use crate::music_discovery::{
    abandon_dead_torrent_and_clear_queue, apply_fast_skip_penalty_if_needed,
    discover_and_fill_wave_queue, play_track_on_tv, spawn_cover_art_loader,
};
pub use crate::music_discovery::{drop_active_radio_torrent_sync, stop_tv_playback_async};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

/// Polls local NativeAudioPlayer / DLNA TV status every 500ms, updates progress bar, and auto-advances tracks.
pub fn start_music_monitor_loop(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let mut tv_tick = 0u32;
        let mut last_android_fg = false;
        let mut last_state = AudioPlaybackState::Idle;
        let mut last_pos_sec = u64::MAX;

        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let has_track = c.music.current_track.lock().map(|g| g.is_some()).unwrap_or(false);
            let loading = c.music.is_loading.load(Ordering::SeqCst);

            if c.music.tv_cast_enabled.load(Ordering::SeqCst) {
                tv_tick = tv_tick.wrapping_add(1);
                if has_track && !loading && tv_tick % 6 == 0 {
                    let started_long_ago = c
                        .music
                        .tv_track_started_at
                        .lock()
                        .ok()
                        .and_then(|g| *g)
                        .map(|t| t.elapsed() >= Duration::from_secs(7))
                        .unwrap_or(false);
                    let dev_opt = c.music.tv_device.lock().ok().and_then(|g| g.clone());
                    if started_long_ago {
                        if let Some(dev) = dev_opt {
                            if let Ok(state_str) = get_renderer_transport_state(&dev).await {
                                if state_str == "STOPPED" || state_str == "NO_MEDIA_PRESENT" {
                                    play_next_wave_track(&c, weak.clone(), false);
                                }
                            }
                        }
                    }
                }
                continue;
            }

            let snap = c.music.player.snapshot();
            let playing_now = snap.state == AudioPlaybackState::Playing;
            if cfg!(target_os = "android") && playing_now != last_android_fg {
                last_android_fg = playing_now;
                if playing_now {
                    set_android_foreground_service(true, "Моя волна — воспроизведение музыки");
                } else {
                    let dl_active = c
                        .downloads
                        .records
                        .lock()
                        .map(|l| l.iter().any(|r| r.status == torrserver_core::DownloadStatus::Downloading))
                        .unwrap_or(false);
                    if !dl_active {
                        set_android_foreground_service(false, "Музыка на паузе");
                    }
                }
            }

            let pos_sec = snap.position_ms / 1000;
            if has_track && !loading && (snap.state != last_state || pos_sec != last_pos_sec) {
                last_state = snap.state;
                last_pos_sec = pos_sec;
                let progress = if snap.duration_ms > 0 {
                    (snap.position_ms as f32 / snap.duration_ms as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let pos_txt = format_music_duration(snap.position_ms);
                let dur_txt = format_music_duration(snap.duration_ms);
                let is_pl = snap.state == AudioPlaybackState::Playing;
                let is_pa = snap.state == AudioPlaybackState::Paused;
                let w_ui = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_ui.upgrade() {
                        let m = win.global::<MusicState>();
                        m.set_is_playing(is_pl);
                        m.set_is_paused(is_pa);
                        m.set_position_text(SharedString::from(pos_txt));
                        m.set_duration_text(SharedString::from(dur_txt));
                        m.set_progress(progress);
                    }
                });
            }

            if has_track && !loading && snap.state == AudioPlaybackState::Ended {
                last_state = AudioPlaybackState::Idle;
                play_next_wave_track(&c, weak.clone(), false);
            } else if has_track && !loading && snap.state == AudioPlaybackState::Error {
                last_state = AudioPlaybackState::Idle;
                let err_msg = snap
                    .error
                    .unwrap_or_else(|| "Ошибка воспроизведения трека".to_string());
                c.logger.warn(format!("Music playback error, skipping: {err_msg}"));
                let bad_hash = c
                    .music
                    .current_track
                    .lock()
                    .ok()
                    .and_then(|g| g.as_ref().map(|t| t.torrent_hash.clone()))
                    .unwrap_or_default();
                if !bad_hash.is_empty() {
                    abandon_dead_torrent_and_clear_queue(&c, &bad_hash).await;
                }
                c.music.set_status(format!("{err_msg} — переключаю…"));
                push_music_ui_async(&c, &weak);
                tokio::time::sleep(Duration::from_millis(600)).await;
                play_next_wave_track(&c, weak.clone(), false);
            }
        }
    });
}

/// Advances «Моя волна» to the next track (reusing queue or discovering a fresh music torrent).
pub fn play_next_wave_track(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    user_skipped: bool,
) {
    if user_skipped {
        apply_fast_skip_penalty_if_needed(ctrl);
    }
    let gen = ctrl.music.bump_generation();
    ctrl.music.player.stop();
    ctrl.music.is_loading.store(true, Ordering::SeqCst);
    ctrl.music.set_status("Подбираем следующий трек…");
    push_music_ui_async(ctrl, &weak);

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let mut next_opt = c.music.queue.lock().ok().and_then(|mut q| q.pop_front());
        if next_opt.is_none() {
            match discover_and_fill_wave_queue(&c, &weak, gen).await {
                Ok(()) => {
                    next_opt = c.music.queue.lock().ok().and_then(|mut q| q.pop_front());
                }
                Err(err) => {
                    if c.music.current_generation() == gen {
                        c.music.is_loading.store(false, Ordering::SeqCst);
                        c.music.set_status(err.clone());
                        push_music_ui_async(&c, &weak);
                        show_toast(&c.runtime, &weak, err);
                    }
                    return;
                }
            }
        }

        if c.music.current_generation() != gen {
            return;
        }
        let Some(track) = next_opt else {
            c.music.is_loading.store(false, Ordering::SeqCst);
            c.music.set_status("Не удалось найти подходящие треки. Попробуйте другую волну.");
            push_music_ui_async(&c, &weak);
            return;
        };

        start_playing_track_inner(&c, &weak, track, gen, true).await;
    });
}

/// Plays a specific track from «Мои треки» (offline file first, otherwise streams via MatriX).
pub fn play_specific_track(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    track: MusicTrack,
    push_history: bool,
) {
    let gen = ctrl.music.bump_generation();
    ctrl.music.player.stop();
    ctrl.music.is_loading.store(true, Ordering::SeqCst);
    ctrl.music.set_status("Загрузка трека…");
    push_music_ui_async(ctrl, &weak);

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        start_playing_track_inner(&c, &weak, track, gen, push_history).await;
    });
}

async fn start_playing_track_inner(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    mut track: MusicTrack,
    gen: u64,
    push_history: bool,
) {
    if ctrl.music.current_generation() != gen {
        return;
    }

    if push_history {
        let prev = ctrl.music.current_track.lock().ok().and_then(|g| g.clone());
        if let Some(p) = prev {
            if p.id != track.id {
                if let Ok(mut hist) = ctrl.music.session_history.lock() {
                    hist.push(p);
                    if hist.len() > 30 {
                        hist.remove(0);
                    }
                }
            }
        }
    }

    let db = ctrl.db.clone();
    let tid = track.id.clone();
    if let Ok(Some(saved)) = tokio::task::spawn_blocking(move || db.get_music_track(&tid)).await.unwrap_or(Ok(None)) {
        track.liked = saved.liked;
        if !saved.saved_path.is_empty() && Path::new(&saved.saved_path).is_file() {
            track.saved_path = saved.saved_path;
        }
        if track.cover_url.is_empty() && !saved.cover_url.is_empty() {
            track.cover_url = saved.cover_url;
        }
    }
    track.played_at = Utc::now().timestamp();

    if let Ok(mut cur) = ctrl.music.current_track.lock() {
        *cur = Some(track.clone());
    }
    let db_up = ctrl.db.clone();
    let tr_up = track.clone();
    let _ = tokio::task::spawn_blocking(move || db_up.upsert_music_track(&tr_up)).await;

    spawn_cover_art_loader(ctrl, weak.clone(), track.clone(), gen);

    let tv_mode = ctrl.music.tv_cast_enabled.load(Ordering::SeqCst);
    if tv_mode {
        ctrl.music.set_status("Отправка трека на ТВ…");
        push_music_ui_async(ctrl, weak);
        if let Err(err) = play_track_on_tv(ctrl, &track).await {
            ctrl.music.is_loading.store(false, Ordering::SeqCst);
            ctrl.music.set_status(err.clone());
            push_music_ui_async(ctrl, weak);
            show_toast(&ctrl.runtime, weak, err);
            return;
        }
        ctrl.music.is_loading.store(false, Ordering::SeqCst);
        if let Ok(mut ts) = ctrl.music.tv_track_started_at.lock() {
            *ts = Some(Instant::now());
        }
        if let Ok(mut ts) = ctrl.music.track_started_at.lock() {
            *ts = Some(Instant::now());
        }
        let dev_name = ctrl
            .music
            .tv_device
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|d| d.friendly_name.clone()))
            .unwrap_or_else(|| "Smart TV".to_string());
        ctrl.music.set_status(format!("Играет на ТВ: {dev_name}"));
        push_music_ui_async(ctrl, weak);
        return;
    }

    let vol = ctrl.music.effective_volume();
    if !track.saved_path.is_empty() && Path::new(&track.saved_path).is_file() {
        let path = Path::new(&track.saved_path).to_path_buf();
        if let Ok(mut tf) = ctrl.music.current_temp_file.lock() {
            *tf = Some(path.clone());
        }
        match ctrl.music.player.play(AudioSource::File(path), vol) {
            Ok(()) => {
                ctrl.music.is_loading.store(false, Ordering::SeqCst);
                if let Ok(mut ts) = ctrl.music.track_started_at.lock() {
                    *ts = Some(Instant::now());
                }
                ctrl.music.set_status("Играет (офлайн)");
                push_music_ui_async(ctrl, weak);
            }
            Err(err) => {
                ctrl.music.is_loading.store(false, Ordering::SeqCst);
                ctrl.music.set_status(err);
                push_music_ui_async(ctrl, weak);
            }
        }
        return;
    }

    // Stream from MatriX (avoid redundant add_magnet if already active so MatriX preload isn't reset)
    ctrl.music.set_status("Подключение к пирам…");
    push_music_ui_async(ctrl, weak);

    let eng_cfg = ctrl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
    let client = ctrl.engine.build_client(&eng_cfg);
    if !track.torrent_hash.is_empty() {
        ctrl.music.register_radio_hash(&track.torrent_hash);
        let already_active = ctrl
            .music
            .active_torrent_hash
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|h| h == &track.torrent_hash))
            .unwrap_or(false);
        if !already_active && !track.magnet.is_empty() {
            let _ = client
                .add_magnet(&track.magnet, Some(&track.torrent_title), None)
                .await;
        }
    }
    let stream_url = client.build_stream_url(&track.torrent_hash, track.file_id, &track.file_name);

    #[cfg(target_os = "android")]
    {
        if ctrl.music.current_generation() != gen {
            return;
        }
        match ctrl.music.player.play(AudioSource::Url(stream_url), vol) {
            Ok(()) => {
                ctrl.music.is_loading.store(false, Ordering::SeqCst);
                if let Ok(mut ts) = ctrl.music.track_started_at.lock() {
                    *ts = Some(Instant::now());
                }
                ctrl.music.set_status("Играет");
                push_music_ui_async(ctrl, weak);
            }
            Err(err) => {
                ctrl.music.is_loading.store(false, Ordering::SeqCst);
                ctrl.music.set_status(err);
                push_music_ui_async(ctrl, weak);
            }
        }
    }

    #[cfg(not(target_os = "android"))]
    {
        let prefetched = ctrl
            .music
            .prefetched_file
            .lock()
            .ok()
            .and_then(|mut g| {
                if g.as_ref().map(|(id, p)| id == &track.id && p.is_file()).unwrap_or(false) {
                    g.take().map(|(_, p)| p)
                } else {
                    None
                }
            });

        let play_path = if let Some(p) = prefetched {
            p
        } else {
            let ext = audio_extension(&track.file_name);
            let safe_ext = if ext.is_empty() { "mp3" } else { ext.as_str() };
            let dest = ctrl
                .music
                .music_cache_dir
                .join(format!("{}.{safe_ext}", sanitize_fs_segment(&track.id)));
            let total_timeout = if is_lossless_audio_filename(&track.file_name) {
                45
            } else {
                28
            };
            let c_chk = Arc::clone(ctrl);
            let c_prog = Arc::clone(ctrl);
            let w_prog = weak.clone();
            match download_audio_to_file_with_progress(
                &stream_url,
                &dest,
                track.file_size,
                total_timeout,
                move || c_chk.music.current_generation() != gen,
                move |written, total, speed_bps| {
                    if c_prog.music.current_generation() != gen {
                        return;
                    }
                    let frac = if total > 0 {
                        (written as f32 / total as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let status = if written == 0 {
                        "Буферизация трека…".to_string()
                    } else if total > 0 {
                        let pct = (frac * 100.0).round() as u32;
                        let spd = if speed_bps > 0 {
                            format!(" • {}/с", format_bytes(speed_bps))
                        } else {
                            String::new()
                        };
                        format!(
                            "Буферизация: {pct}% • {} / {}{spd}",
                            format_bytes(written),
                            format_bytes(total)
                        )
                    } else {
                        format!(
                            "Буферизация: {} • {}/с",
                            format_bytes(written),
                            format_bytes(speed_bps)
                        )
                    };
                    c_prog.music.set_status(status.clone());
                    let w_ui = w_prog.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = w_ui.upgrade() {
                            let m = win.global::<MusicState>();
                            m.set_status_text(SharedString::from(status));
                            m.set_progress(frac);
                        }
                    });
                },
            )
            .await
            {
                Ok(_) => dest,
                Err(err) => {
                    if err == "cancelled" || ctrl.music.current_generation() != gen {
                        return;
                    }
                    ctrl.logger.warn(format!("Music buffer failed ({}): {err}", track.title));
                    abandon_dead_torrent_and_clear_queue(ctrl, &track.torrent_hash).await;
                    ctrl.music.is_loading.store(false, Ordering::SeqCst);
                    ctrl.music.set_status("Медленная раздача — ищу другую…");
                    push_music_ui_async(ctrl, weak);
                    play_next_wave_track(ctrl, weak.clone(), false);
                    return;
                }
            }
        };

        if ctrl.music.current_generation() != gen {
            return;
        }
        if let Ok(mut tf) = ctrl.music.current_temp_file.lock() {
            *tf = Some(play_path.clone());
        }
        cleanup_music_temp_cache(&ctrl.music.music_cache_dir, &[play_path.as_path()]);

        match ctrl.music.player.play(AudioSource::File(play_path), vol) {
            Ok(()) => {
                ctrl.music.is_loading.store(false, Ordering::SeqCst);
                if let Ok(mut ts) = ctrl.music.track_started_at.lock() {
                    *ts = Some(Instant::now());
                }
                ctrl.music.set_status("Играет");
                push_music_ui_async(ctrl, weak);
                spawn_prefetch_next_track(ctrl, gen);
            }
            Err(err) => {
                ctrl.music.is_loading.store(false, Ordering::SeqCst);
                ctrl.music.set_status(err);
                push_music_ui_async(ctrl, weak);
            }
        }
    }
}
