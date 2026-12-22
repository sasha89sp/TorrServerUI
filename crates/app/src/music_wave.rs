use chrono::Utc;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use torrserver_core::{format_music_duration, MusicRepeatMode, MusicTrack};
use torrserver_infra::cleanup_music_temp_cache;
use torrserver_infra::{get_renderer_transport_state, resolve_direct_track_playback_url};
use torrserver_platform::{
    poll_android_media_action, set_android_foreground_service, AudioPlaybackState, AudioSource,
    OsMediaControls,
};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, MusicState};

use crate::music_bridge::push_music_ui_async;
pub use crate::music_discovery::drop_active_radio_torrent_sync;
use crate::music_discovery::{
    abandon_dead_torrent_and_clear_queue, apply_fast_skip_penalty_if_needed,
    apply_listen_completion_bonus, discover_and_fill_wave_queue, sync_active_matrix_torrents,
};
#[cfg(not(target_os = "android"))]
use crate::music_media::buffer_remote_track_desktop;
use crate::music_media::spawn_prefetch_next_track;
pub use crate::music_media::stop_tv_playback_async;
use crate::music_media::{
    handle_os_media_event, play_track_on_tv, probe_and_apply_local_audio_metadata,
    push_os_media_metadata, spawn_cover_art_loader,
};
use crate::music_rebuild::check_sleep_timer_expired;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_failover::resolve_active_vpn_socks5h;

/// Polls audio playback & TV cast every 500ms: updates progress, triggers 15-20s pre-buffer,
/// awards >80% listen bonus, auto-skips dead tracks (>10s stalled), handles OS media keys, and advances queue.
pub fn start_music_monitor_loop(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    {
        let c_ev = Arc::clone(ctrl);
        let w_ev = weak.clone();
        let hwnd = ctrl.os_ctx.hwnd();
        let os_mc = OsMediaControls::init(hwnd, move |ev| {
            handle_os_media_event(&c_ev, &w_ev, ev);
        });
        if let Ok(mut guard) = ctrl.music.media_controls.lock() {
            *guard = Some(os_mc);
        }
    }

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let mut tv_tick = 0u32;
        let mut last_android_fg = false;
        let mut last_state = AudioPlaybackState::Idle;
        let mut last_pos_sec = u64::MAX;

        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            while let Some(ev) = poll_android_media_action() {
                handle_os_media_event(&c, &weak, ev);
            }
            if check_sleep_timer_expired(&c, &weak) {
                last_state = AudioPlaybackState::Idle;
                continue;
            }
            let cur_track = c.music.current_track.lock().ok().and_then(|g| g.clone());
            let has_track = cur_track.is_some();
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
            let playing_now = snap.state == AudioPlaybackState::Playing
                || snap.state == AudioPlaybackState::Loading
                || (loading && has_track);
            if cfg!(target_os = "android") && playing_now != last_android_fg {
                last_android_fg = playing_now;
                if playing_now {
                    set_android_foreground_service(true, "Моя волна — воспроизведение музыки");
                } else {
                    let dl_active = c.downloads.records.lock()
                        .map(|l| l.iter().any(|r| r.status == torrserver_core::DownloadStatus::Downloading))
                        .unwrap_or(false);
                    if !dl_active {
                        set_android_foreground_service(false, "Музыка на паузе");
                    }
                }
            }

            // Auto-skip guard: if a remote stream stays in Loading > 10s (e.g. Android MediaPlayer stall).
            if let Some(ref tr) = cur_track {
                let is_offline = !tr.saved_path.is_empty() && Path::new(&tr.saved_path).is_file();
                let stalled = !is_offline && snap.state == AudioPlaybackState::Loading && c.music.track_started_at.lock().ok()
                    .and_then(|g| *g).map(|t| t.elapsed() >= Duration::from_secs(10)).unwrap_or(false);
                if stalled {
                    c.logger.warn(format!("Music stream stalled >10s: {}", tr.title));
                    if !tr.torrent_hash.is_empty() { abandon_dead_torrent_and_clear_queue(&c, &tr.torrent_hash).await; }
                    crate::music_fallback::handle_track_playback_failure(&c, &weak, tr, "Медленный поток (>10 с)").await;
                    continue;
                }
            }

            let effective_dur_ms = if snap.duration_ms > 0 { snap.duration_ms } else { cur_track.as_ref().map(|t| t.duration_ms).unwrap_or(0) };

            // Pre-buffer next track after 6s of smooth playback (or within last 20s) on desktop & Android.
            if let Some(ref tr) = cur_track {
                let played_long_enough = snap.position_ms >= 6_000;
                let near_end = effective_dur_ms > 25_000
                    && effective_dur_ms.saturating_sub(snap.position_ms) <= 20_000;
                if playing_now && (played_long_enough || near_end) {
                    let should_trigger = c.music.prebuffer_triggered_for.lock()
                        .map(|mut last| if *last != tr.id { *last = tr.id.clone(); true } else { false })
                        .unwrap_or(false);
                    if should_trigger { spawn_prefetch_next_track(&c, c.music.current_generation()); }
                }
            }

            // Implicit positive taste bonus when listening > 80% of the track.
            if let Some(ref tr) = cur_track {
                if playing_now && effective_dur_ms > 15_000 && snap.position_ms.saturating_mul(100) / effective_dur_ms >= 80 {
                    let should_award = c.music.listened_80_awarded_for.lock()
                        .map(|mut last| if *last != tr.id { *last = tr.id.clone(); true } else { false })
                        .unwrap_or(false);
                    if should_award { apply_listen_completion_bonus(&c, tr); }
                }
            }

            let pos_sec = snap.position_ms / 1000;
            if has_track && !loading && (snap.state != last_state || pos_sec != last_pos_sec) {
                last_state = snap.state;
                last_pos_sec = pos_sec;
                let progress = if effective_dur_ms > 0 { (snap.position_ms as f32 / effective_dur_ms as f32).clamp(0.0, 1.0) } else { 0.0 };
                let (pos_txt, dur_txt) = (format_music_duration(snap.position_ms), format_music_duration(effective_dur_ms));
                let (is_pl, is_pa) = (snap.state == AudioPlaybackState::Playing, snap.state == AudioPlaybackState::Paused);
                if let Ok(mc) = c.music.media_controls.lock() {
                    if let Some(ref os_mc) = *mc { os_mc.update_playback(is_pl, is_pa); }
                }
                let w_ui = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_ui.upgrade() {
                        let m = win.global::<MusicState>();
                        m.set_is_playing(is_pl); m.set_is_paused(is_pa);
                        m.set_position_text(SharedString::from(pos_txt));
                        m.set_duration_text(SharedString::from(dur_txt));
                        m.set_progress(progress);
                    }
                });
            }

            if has_track && !loading && snap.state == AudioPlaybackState::Ended {
                last_state = AudioPlaybackState::Idle;
                let repeat_mode = c.settings.lock().map(|s| s.music.repeat_mode).unwrap_or_default();
                let q_len = c.music.queue.lock().map(|q| q.len()).unwrap_or(0);
                if let Some(ref tr_end) = cur_track {
                    c.logger.info(format!("Music track ended: «{} — {}» (repeat={repeat_mode:?}, queue_remaining={q_len})", tr_end.artist, tr_end.title));
                }
                if repeat_mode == MusicRepeatMode::One {
                    if let Some(tr_rep) = cur_track.clone() { play_specific_track(&c, weak.clone(), tr_rep, false); continue; }
                } else if repeat_mode == MusicRepeatMode::Queue {
                    if let Some(tr_q) = cur_track.clone() {
                        if let Ok(mut q) = c.music.queue.lock() { if !q.iter().any(|x| x.id == tr_q.id) { q.push_back(tr_q); } }
                    }
                }
                play_next_wave_track(&c, weak.clone(), false);
            } else if has_track && !loading && snap.state == AudioPlaybackState::Error {
                last_state = AudioPlaybackState::Idle;
                let err_msg = snap.error.unwrap_or_else(|| "Ошибка воспроизведения трека".to_string());
                c.logger.warn(format!("Music playback error: {err_msg}"));
                if let Some(ref tr_err) = cur_track {
                    if !tr_err.torrent_hash.is_empty() { abandon_dead_torrent_and_clear_queue(&c, &tr_err.torrent_hash).await; }
                    tokio::time::sleep(Duration::from_millis(350)).await;
                    crate::music_fallback::handle_track_playback_failure(&c, &weak, tr_err, &err_msg).await;
                }
            }
        }
    });
}

/// Advances «Моя волна» to the next track (reusing queue or discovering fresh music torrents).
pub fn play_next_wave_track(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    user_skipped: bool,
) {
    if user_skipped {
        apply_fast_skip_penalty_if_needed(ctrl);
    }
    let was_wave_auto = ctrl.music.is_wave_auto.load(Ordering::SeqCst);
    let has_queued = ctrl.music.queue.lock().map(|q| !q.is_empty()).unwrap_or(false);
    if !has_queued {
        ctrl.music.is_wave_auto.store(true, Ordering::SeqCst);
    }
    let gen = ctrl.music.bump_generation();
    ctrl.music.player.stop();
    ctrl.music.mark_loading(true);
    ctrl.music.set_status("Подбираем следующий трек…");
    push_music_ui_async(ctrl, &weak);

    let c = Arc::clone(ctrl);
    crate::activity_traces::spawn_traced(ctrl, "Музыка", "Моя волна: подбор и запуск трека", "Волна", move |scope| async move {
        let shuffle = c.settings.lock().map(|s| s.music.shuffle_enabled).unwrap_or(false);
        let pop_from_queue = |ctrl_ref: &AppController| -> Option<(MusicTrack, usize)> {
            ctrl_ref.music.queue.lock().ok().and_then(|mut q| {
                let tr = if shuffle && q.len() > 1 {
                    let idx = (ctrl_ref.music.next_seed() as usize) % q.len();
                    q.remove(idx)
                } else { q.pop_front() }?;
                Some((tr, q.len()))
            })
        };
        let mut next_opt = pop_from_queue(&c);
        let mut from_wave_discovery = false;
        if next_opt.is_none() {
            from_wave_discovery = true;
            c.music.is_wave_auto.store(true, Ordering::SeqCst);
            scope.step(torrserver_core::ActivityStatus::Running, "Очередь пуста — подбор новой волны", "Волна", "");
            c.logger.info("Music queue empty — discovering next Wave tracks");
            match discover_and_fill_wave_queue(&c, weak.clone(), gen).await {
                Ok(()) => { next_opt = pop_from_queue(&c); }
                Err(err) => {
                    if c.music.current_generation() == gen {
                        c.music.mark_loading(false); c.music.set_status(err.clone());
                        push_music_ui_async(&c, &weak); show_toast(&c.runtime, &weak, err.clone());
                        scope.finish(torrserver_core::ActivityStatus::Error, "Не удалось подобрать волну", "Волна", err);
                    }
                    return;
                }
            }
        }

        if c.music.current_generation() != gen {
            return;
        }
        let Some((track, remaining)) = next_opt else {
            c.music.mark_loading(false);
            c.music
                .set_status("Не удалось найти подходящие треки. Попробуйте другую волну.");
            push_music_ui_async(&c, &weak);
            return;
        };
        let _ = &scope;
        c.logger.info(format!(
            "Music advance: playing «{} — {}» (provider={}, remaining_queue={remaining}, wave_discovery={from_wave_discovery})",
            track.artist, track.title, track.source_provider
        ));
        let push_history = from_wave_discovery || was_wave_auto || has_queued;
        start_playing_track_inner(&c, weak, track, gen, push_history).await;
    });
}

/// Plays a specific track from «Мои треки», «Топ», or «Поиск» (offline file first without MatriX/net).
pub fn play_specific_track(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    track: MusicTrack,
    push_history: bool,
) {
    ctrl.music.is_wave_auto.store(false, Ordering::SeqCst);
    crate::music_fallback::reset_fallback_attempts(&track);
    let gen = ctrl.music.bump_generation();
    ctrl.music.player.stop();
    ctrl.music.mark_loading(true);
    ctrl.music.set_status("Загрузка трека…");
    push_music_ui_async(ctrl, &weak);

    let c = Arc::clone(ctrl);
    let act = format!("Трек: {} — {}", track.artist, track.title);
    let src = track.source_provider.clone();
    crate::activity_traces::spawn_traced(ctrl, "Музыка", act, src, move |_scope| async move {
        start_playing_track_inner(&c, weak, track, gen, push_history).await;
    });
}

pub(crate) async fn start_playing_track_inner(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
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
    if let Ok(Some(saved)) =
        tokio::task::spawn_blocking(move || db.get_music_track(&tid))
            .await
            .unwrap_or(Ok(None))
    {
        track.liked = saved.liked;
        if !saved.saved_path.is_empty() && Path::new(&saved.saved_path).is_file() { track.saved_path = saved.saved_path; }
        if track.cover_url.is_empty() && !saved.cover_url.is_empty() { track.cover_url = saved.cover_url; }
        if track.duration_ms == 0 && saved.duration_ms > 0 { track.duration_ms = saved.duration_ms; }
    }
    track.played_at = Utc::now().timestamp();
    if let Ok(mut cur) = ctrl.music.current_track.lock() { *cur = Some(track.clone()); }
    let (db_up, tr_up) = (ctrl.db.clone(), track.clone());
    let _ = tokio::task::spawn_blocking(move || db_up.upsert_music_track(&tr_up)).await;
    push_os_media_metadata(ctrl, &track);

    let is_offline = !track.saved_path.is_empty() && Path::new(&track.saved_path).is_file();
    if ctrl.music.tv_cast_enabled.load(Ordering::SeqCst) {
        spawn_cover_art_loader(ctrl, weak.clone(), track.clone(), gen, false);
        ctrl.music.set_status("Отправка трека на ТВ…");
        push_music_ui_async(ctrl, &weak);
        if let Err(err) = play_track_on_tv(ctrl, &track).await {
            ctrl.music.mark_loading(false);
            ctrl.music.set_status(err.clone());
            push_music_ui_async(ctrl, &weak);
            show_toast(&ctrl.runtime, &weak, err);
            return;
        }
        ctrl.music.mark_loading(false);
        if let Ok(mut ts) = ctrl.music.tv_track_started_at.lock() { *ts = Some(Instant::now()); }
        if let Ok(mut ts) = ctrl.music.track_started_at.lock() { *ts = Some(Instant::now()); }
        let dev_name = ctrl.music.tv_device.lock().ok()
            .and_then(|g| g.as_ref().map(|d| d.friendly_name.clone()))
            .unwrap_or_else(|| "Smart TV".to_string());
        ctrl.music.set_status(format!("Играет на ТВ: {dev_name}"));
        push_music_ui_async(ctrl, &weak);
        return;
    }

    let vol = ctrl.music.effective_volume();
    if is_offline {
        let path = Path::new(&track.saved_path).to_path_buf();
        let (known_dur, gain, has_cover) = probe_and_apply_local_audio_metadata(ctrl, weak.clone(), &mut track, path.clone(), gen).await;
        torrserver_infra::trace_step("Музыка", torrserver_core::ActivityStatus::Success, "Анализ качества / ReplayGain (офлайн)", &track.source_provider, format!("{} · {} kbps · gain={gain:.2}", track.effective_format(), track.bitrate_kbps));
        if !has_cover { spawn_cover_art_loader(ctrl, weak.clone(), track.clone(), gen, true); }
        if let Ok(mut tf) = ctrl.music.current_temp_file.lock() { *tf = Some(path.clone()); }
        finish_audio_start(ctrl, &weak, AudioSource::File(path), vol, gain, known_dur, &track, "Играет (офлайн)");
        return;
    }

    spawn_cover_art_loader(ctrl, weak.clone(), track.clone(), gen, false);
    let stream_url = if track.is_direct_provider() {
        ctrl.music.set_status("Получаем аудиопоток…");
        push_music_ui_async(ctrl, &weak);
        let proxy = resolve_active_vpn_socks5h(ctrl);
        let ytdlp_en = ctrl.settings.lock().map(|s| s.music.ytdlp_enabled).unwrap_or(true);
        let ytdlp = ctrl.music.active_ytdlp_path(ytdlp_en);
        let mut resolved = resolve_direct_track_playback_url(&track, ytdlp.as_deref(), proxy.as_deref()).await;
        if resolved.is_err() && ctrl.music.current_generation() == gen {
            tokio::time::sleep(Duration::from_millis(450)).await;
            resolved = resolve_direct_track_playback_url(&track, ytdlp.as_deref(), proxy.as_deref()).await;
        }
        match resolved {
            Ok((url, ext)) => {
                if track.file_name.trim().is_empty() { track.file_name = format!("{}.{}", track.id, ext); }
                torrserver_infra::trace_step("Музыка", torrserver_core::ActivityStatus::Success, "Поток получен", &track.source_provider, ext);
                url
            }
            Err(err) => {
                if ctrl.music.current_generation() != gen { return; }
                torrserver_infra::trace_step("Музыка", torrserver_core::ActivityStatus::Warn, "Поток недоступен — пробуем запасной источник", &track.source_provider, &err);
                ctrl.logger.warn(format!("Direct stream resolve failed ({}): {err}", track.title));
                crate::music_fallback::handle_track_playback_failure(ctrl, &weak, &track, &err).await;
                return;
            }
        }
    } else {
        ctrl.music.set_status("Подключение к пирам…");
        push_music_ui_async(ctrl, &weak);
        let eng_cfg = ctrl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
        let client = ctrl.engine.build_client(&eng_cfg);
        let next_hash = ctrl.music.queue.lock().ok()
            .and_then(|q| q.front().map(|t| t.torrent_hash.clone())).unwrap_or_default();
        if !track.torrent_hash.is_empty() {
            ctrl.music.register_radio_hash(&track.torrent_hash);
            let already_active = ctrl.music.active_torrent_hashes.lock()
                .map(|g| g.iter().any(|h| h == &track.torrent_hash)).unwrap_or(false);
            if !already_active && !track.magnet.is_empty() {
                let _ = client.add_magnet(&track.magnet, Some(&track.torrent_title), None).await;
            }
            sync_active_matrix_torrents(ctrl, &[track.torrent_hash.as_str(), next_hash.as_str()]).await;
        }
        client.build_stream_url(&track.torrent_hash, track.file_id, &track.file_name)
    };

    #[cfg(target_os = "android")]
    if ctrl.music.current_generation() == gen {
        let prefetched = ctrl.music.prefetched_file.lock().ok().and_then(|mut g| {
            if g.as_ref().map(|(id, p)| id == &track.id && p.is_file()).unwrap_or(false) {
                g.take().map(|(_, p)| p)
            } else {
                None
            }
        });
        if let Some(pf_path) = prefetched {
            if let Ok(mut tf) = ctrl.music.current_temp_file.lock() { *tf = Some(pf_path.clone()); }
            cleanup_music_temp_cache(&ctrl.music.music_cache_dir, &[pf_path.as_path()]);
            finish_audio_start(ctrl, &weak, AudioSource::File(pf_path), vol, 1.0, track.duration_ms, &track, "Играет (предзагружено)");
        } else {
            finish_audio_start(ctrl, &weak, AudioSource::Url(stream_url), vol, 1.0, track.duration_ms, &track, "Играет");
        }
    }

    #[cfg(not(target_os = "android"))]
    if ctrl.music.current_generation() != gen {
        return;
    } else if stream_url.contains(".m3u8") || track.effective_format().eq_ignore_ascii_case("M3U8") {
        finish_audio_start(ctrl, &weak, AudioSource::Url(stream_url), vol, 1.0, track.duration_ms, &track, "Играет (HLS)");
    } else {
        let mut buf_res = buffer_remote_track_desktop(ctrl, weak.clone(), &track, &stream_url, gen).await;
        if matches!(&buf_res, Err(e) if e != "cancelled")
            && track.is_direct_provider()
            && ctrl.music.current_generation() == gen
        {
            tokio::time::sleep(Duration::from_millis(450)).await;
            buf_res = buffer_remote_track_desktop(ctrl, weak.clone(), &track, &stream_url, gen).await;
        }
        let play_path = match buf_res {
            Ok(p) => p,
            Err(err) => {
                if err == "cancelled" || ctrl.music.current_generation() != gen { return; }
                ctrl.logger.warn(format!("Music buffer failed ({}): {err}", track.title));
                if !track.torrent_hash.is_empty() { abandon_dead_torrent_and_clear_queue(ctrl, &track.torrent_hash).await; }
                crate::music_fallback::handle_track_playback_failure(ctrl, &weak, &track, &err).await;
                return;
            }
        };
        if ctrl.music.current_generation() != gen { return; }
        let (known_dur, gain, _) = probe_and_apply_local_audio_metadata(ctrl, weak.clone(), &mut track, play_path.clone(), gen).await;
        torrserver_infra::trace_step("Музыка", torrserver_core::ActivityStatus::Success, "Анализ качества / ReplayGain", &track.source_provider, format!("{} · {} kbps · gain={gain:.2}", track.effective_format(), track.bitrate_kbps));
        if let Ok(mut tf) = ctrl.music.current_temp_file.lock() { *tf = Some(play_path.clone()); }
        let pref_keep = ctrl.music.prefetched_file.lock().ok().and_then(|g| g.as_ref().map(|(_, p)| p.clone()));
        let mut keep: Vec<&Path> = vec![play_path.as_path()];
        if let Some(ref kp) = pref_keep { keep.push(kp.as_path()); }
        cleanup_music_temp_cache(&ctrl.music.music_cache_dir, &keep);
        finish_audio_start(ctrl, &weak, AudioSource::File(play_path), vol, gain, known_dur, &track, "Играет");
    }
}

#[allow(clippy::too_many_arguments)]
fn finish_audio_start(
    ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, source: AudioSource,
    vol: f32, gain: f32, known_dur: u64, track: &MusicTrack, ok_status: &str,
) {
    let crossfade = ctrl.settings.lock().map(|s| s.music.crossfade_enabled).unwrap_or(false);
    match ctrl.music.player.play_with_full_options(source, vol, gain, known_dur, crossfade) {
        Ok(()) => {
            ctrl.music.mark_loading(false);
            if let Ok(mut ts) = ctrl.music.track_started_at.lock() { *ts = Some(Instant::now()); }
            ctrl.music.set_status(ok_status);
            torrserver_infra::trace_step("Музыка", torrserver_core::ActivityStatus::Success, format!("{ok_status}: {} — {}", track.artist, track.title), &track.source_provider, "");
            push_os_media_metadata(ctrl, track);
            push_music_ui_async(ctrl, weak);
        }
        Err(err) => {
            ctrl.music.mark_loading(false);
            torrserver_infra::trace_step("Музыка", torrserver_core::ActivityStatus::Error, "Ошибка воспроизведения", &track.source_provider, &err);
            ctrl.music.set_status(err);
            push_music_ui_async(ctrl, weak);
        }
    }
}
