use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::audio_player::{AudioCmd, AudioPlaybackState, SharedDesktopState};
use crate::audio_seek_fallback::open_sink_with_seek_fallback;

const CROSSFADE_DURATION_MS: f32 = 2800.0;

fn current_default_output_name() -> Option<String> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    rodio::cpal::default_host()
        .default_output_device()
        .and_then(|d| d.name().ok())
}

fn stop_crossfade(
    crossfade_prev: &mut Option<(rodio::Sink, Instant, f32)>,
    fade_in_started: &mut Option<Instant>,
) {
    if let Some((old, _, _)) = crossfade_prev.take() {
        old.stop();
    }
    *fade_in_started = None;
}

pub(crate) fn desktop_audio_loop(rx: Receiver<AudioCmd>, shared: Arc<SharedDesktopState>) {
    use rodio::{OutputStream, Sink};

    let mut output_pair: Option<(OutputStream, rodio::OutputStreamHandle)> = None;
    let mut active_sink: Option<Sink> = None;
    let mut crossfade_prev: Option<(Sink, Instant, f32)> = None;
    let mut fade_in_started: Option<Instant> = None;
    let mut active_file: Option<PathBuf> = None;
    let mut active_known_dur_ms: u64 = 0;
    let mut seek_base_ms: u64 = 0;
    let mut user_volume: f32 = 0.85;
    let mut gain_mult: f32 = 1.0;
    let mut pause_on_device_change = true;
    let mut active_device_name: Option<String> = current_default_output_name();
    let mut last_device_poll = Instant::now();

    loop {
        let timeout_ms = if crossfade_prev.is_some() || fade_in_started.is_some() {
            55
        } else {
            150
        };
        let cmd = match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };

        if let Some(command) = cmd {
            match command {
                AudioCmd::PlayFile {
                    path,
                    volume,
                    gain_mult: gm,
                    known_duration_ms,
                    crossfade,
                } => {
                    let prev_eff_vol = (user_volume * gain_mult).clamp(0.0, 1.5);
                    user_volume = volume.clamp(0.0, 1.0);
                    gain_mult = gm.clamp(0.18, 2.0);
                    active_known_dur_ms = known_duration_ms;

                    let was_playing = AudioPlaybackState::from_code(shared.state.load(Ordering::SeqCst))
                        == AudioPlaybackState::Playing;
                    let cur_dev = current_default_output_name();
                    let device_changed = output_pair.is_some() && cur_dev != active_device_name;
                    let use_crossfade = crossfade && was_playing && !device_changed && active_sink.is_some();

                    if let Some((old_fade, _, _)) = crossfade_prev.take() {
                        old_fade.stop();
                    }
                    fade_in_started = None;

                    if use_crossfade {
                        if let Some(prev) = active_sink.take() {
                            crossfade_prev = Some((prev, Instant::now(), prev_eff_vol));
                        }
                    } else if let Some(old) = active_sink.take() {
                        old.stop();
                    }

                    seek_base_ms = 0;
                    shared.clear_error();
                    shared.pos_ms.store(0, Ordering::SeqCst);
                    shared.dur_ms.store(known_duration_ms, Ordering::SeqCst);

                    if output_pair.is_none() || device_changed {
                        stop_crossfade(&mut crossfade_prev, &mut fade_in_started);
                        output_pair = None;
                        match OutputStream::try_default() {
                            Ok(pair) => {
                                output_pair = Some(pair);
                                active_device_name = cur_dev;
                            }
                            Err(err) => {
                                shared.set_error(format!("Аудиоустройство недоступно: {err}"));
                                continue;
                            }
                        }
                    }

                    let Some((_, ref handle)) = output_pair else {
                        shared.set_error("Аудиоустройство не инициализировано".to_string());
                        continue;
                    };
                    let eff_vol = (user_volume * gain_mult).clamp(0.0, 1.5);
                    let init_vol = if use_crossfade { 0.0 } else { eff_vol };
                    match open_sink_with_seek_fallback(
                        handle,
                        &path,
                        init_vol,
                        known_duration_ms,
                        None,
                        false,
                    ) {
                        Ok(opened) => {
                            seek_base_ms = opened.seek_base_ms;
                            shared.dur_ms.store(opened.duration_ms, Ordering::SeqCst);
                            shared.pos_ms.store(0, Ordering::SeqCst);
                            shared
                                .state
                                .store(AudioPlaybackState::Playing as u8, Ordering::SeqCst);
                            active_sink = Some(opened.sink);
                            active_file = Some(path);
                            if use_crossfade {
                                fade_in_started = Some(Instant::now());
                            }
                        }
                        Err(err) => {
                            stop_crossfade(&mut crossfade_prev, &mut fade_in_started);
                            shared.set_error(err);
                        }
                    }
                }
                AudioCmd::Pause => {
                    stop_crossfade(&mut crossfade_prev, &mut fade_in_started);
                    if let Some(ref sink) = active_sink {
                        sink.set_volume((user_volume * gain_mult).clamp(0.0, 1.5));
                        sink.pause();
                        shared
                            .state
                            .store(AudioPlaybackState::Paused as u8, Ordering::SeqCst);
                    }
                }
                AudioCmd::Resume => {
                    if let Some(ref sink) = active_sink {
                        sink.play();
                        shared
                            .state
                            .store(AudioPlaybackState::Playing as u8, Ordering::SeqCst);
                    }
                }
                AudioCmd::Stop => {
                    stop_crossfade(&mut crossfade_prev, &mut fade_in_started);
                    if let Some(old) = active_sink.take() {
                        old.stop();
                    }
                    active_file = None;
                    seek_base_ms = 0;
                    shared.pos_ms.store(0, Ordering::SeqCst);
                    shared.dur_ms.store(0, Ordering::SeqCst);
                    shared
                        .state
                        .store(AudioPlaybackState::Idle as u8, Ordering::SeqCst);
                }
                AudioCmd::SetVolume(vol) => {
                    user_volume = vol.clamp(0.0, 1.0);
                    if fade_in_started.is_none() {
                        if let Some(ref sink) = active_sink {
                            sink.set_volume((user_volume * gain_mult).clamp(0.0, 1.5));
                        }
                    }
                }
                AudioCmd::SetGainMultiplier(gm) => {
                    gain_mult = gm.clamp(0.18, 2.0);
                    if fade_in_started.is_none() {
                        if let Some(ref sink) = active_sink {
                            sink.set_volume((user_volume * gain_mult).clamp(0.0, 1.5));
                        }
                    }
                }
                AudioCmd::SetPauseOnDeviceChange(enabled) => {
                    pause_on_device_change = enabled;
                }
                AudioCmd::Seek(target) => {
                    stop_crossfade(&mut crossfade_prev, &mut fade_in_started);
                    if let Some(ref sink) = active_sink {
                        let dur = shared.dur_ms.load(Ordering::SeqCst);
                        let target_ms = target.as_millis() as u64;
                        let clamped_ms = if dur > 0 {
                            target_ms.min(dur.saturating_sub(200))
                        } else {
                            target_ms
                        };
                        let clamped_dur = Duration::from_millis(clamped_ms);

                        // Fast native seek only if sink has zero sample-skip offset.
                        if seek_base_ms == 0 && sink.try_seek(clamped_dur).is_ok() {
                            shared.pos_ms.store(clamped_ms, Ordering::SeqCst);
                        } else if let (Some((_, ref handle)), Some(ref path)) =
                            (&output_pair, &active_file)
                        {
                            let was_paused = AudioPlaybackState::from_code(
                                shared.state.load(Ordering::SeqCst),
                            ) == AudioPlaybackState::Paused;
                            let eff_vol = (user_volume * gain_mult).clamp(0.0, 1.5);
                            if let Some(old) = active_sink.take() {
                                old.stop();
                            }
                            match open_sink_with_seek_fallback(
                                handle,
                                path,
                                eff_vol,
                                active_known_dur_ms,
                                Some(clamped_dur),
                                was_paused,
                            ) {
                                Ok(opened) => {
                                    seek_base_ms = opened.seek_base_ms;
                                    shared.dur_ms.store(opened.duration_ms, Ordering::SeqCst);
                                    shared.pos_ms.store(clamped_ms, Ordering::SeqCst);
                                    active_sink = Some(opened.sink);
                                }
                                Err(err) => shared.set_error(err),
                            }
                        }
                    }
                }
                AudioCmd::Shutdown => {
                    stop_crossfade(&mut crossfade_prev, &mut fade_in_started);
                    if let Some(old) = active_sink.take() {
                        old.stop();
                    }
                    break;
                }
            }
        }

        // Smooth crossfade volume ramping
        let eff_vol = (user_volume * gain_mult).clamp(0.0, 1.5);
        if let Some((prev_sink, started_at, start_vol)) = crossfade_prev.take() {
            let t = (started_at.elapsed().as_millis() as f32 / CROSSFADE_DURATION_MS).clamp(0.0, 1.0);
            if t >= 1.0 || prev_sink.empty() {
                prev_sink.stop();
            } else {
                prev_sink.set_volume((start_vol * (1.0 - t)).clamp(0.0, 1.5));
                crossfade_prev = Some((prev_sink, started_at, start_vol));
            }
        }
        if let Some(started_at) = fade_in_started {
            let t = (started_at.elapsed().as_millis() as f32 / CROSSFADE_DURATION_MS).clamp(0.0, 1.0);
            if let Some(ref sink) = active_sink {
                sink.set_volume((eff_vol * t).clamp(0.0, 1.5));
            }
            if t >= 1.0 {
                fade_in_started = None;
            }
        }

        // Hot-switch audio output device (headphones <-> speakers / Bluetooth) every ~1.5s
        if active_sink.is_some() && last_device_poll.elapsed() >= Duration::from_millis(1500) {
            last_device_poll = Instant::now();
            let now_dev = current_default_output_name();
            if now_dev.is_some() && now_dev != active_device_name {
                stop_crossfade(&mut crossfade_prev, &mut fade_in_started);
                let st = AudioPlaybackState::from_code(shared.state.load(Ordering::SeqCst));
                let was_playing = st == AudioPlaybackState::Playing;
                let resume_ms = active_sink
                    .as_ref()
                    .map(|s| seek_base_ms.saturating_add(s.get_pos().as_millis() as u64))
                    .unwrap_or_else(|| shared.pos_ms.load(Ordering::SeqCst));
                if let Some(old) = active_sink.take() {
                    old.stop();
                }
                output_pair = None;
                active_device_name = now_dev;
                if let (Ok(pair), Some(ref path)) = (OutputStream::try_default(), active_file.clone()) {
                    let start_paused = !was_playing || pause_on_device_change;
                    if let Ok(opened) = open_sink_with_seek_fallback(
                        &pair.1,
                        path,
                        eff_vol,
                        active_known_dur_ms,
                        Some(Duration::from_millis(resume_ms)),
                        start_paused,
                    ) {
                        seek_base_ms = opened.seek_base_ms;
                        shared.dur_ms.store(opened.duration_ms, Ordering::SeqCst);
                        shared.pos_ms.store(resume_ms, Ordering::SeqCst);
                        shared.state.store(
                            if start_paused {
                                AudioPlaybackState::Paused as u8
                            } else {
                                AudioPlaybackState::Playing as u8
                            },
                            Ordering::SeqCst,
                        );
                        active_sink = Some(opened.sink);
                        output_pair = Some(pair);
                    }
                }
            }
        }

        if let Some(ref sink) = active_sink {
            let pos = seek_base_ms.saturating_add(sink.get_pos().as_millis() as u64);
            shared.pos_ms.store(pos, Ordering::SeqCst);
            if sink.empty() {
                let st = AudioPlaybackState::from_code(shared.state.load(Ordering::SeqCst));
                if st == AudioPlaybackState::Playing {
                    shared
                        .state
                        .store(AudioPlaybackState::Ended as u8, Ordering::SeqCst);
                }
                active_sink = None;
                seek_base_ms = 0;
            }
        }
    }
}
