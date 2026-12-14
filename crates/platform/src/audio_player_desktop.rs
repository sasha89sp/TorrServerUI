use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::audio_player::{AudioCmd, AudioPlaybackState, SharedDesktopState};

fn current_default_output_name() -> Option<String> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    rodio::cpal::default_host()
        .default_output_device()
        .and_then(|d| d.name().ok())
}

fn open_sink_for_file(
    handle: &rodio::OutputStreamHandle,
    path: &PathBuf,
    effective_vol: f32,
    known_duration_ms: u64,
    start_pos: Option<Duration>,
    start_paused: bool,
) -> Result<(rodio::Sink, u64), String> {
    use rodio::{Decoder, Sink, Source};

    let file = File::open(path).map_err(|e| format!("Не удалось открыть аудиофайл: {e}"))?;
    let decoder = Decoder::new(BufReader::new(file))
        .map_err(|e| format!("Формат трека не поддерживается: {e}"))?;
    let decoder_dur_ms = decoder
        .total_duration()
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let dur_ms = if decoder_dur_ms > 0 {
        decoder_dur_ms
    } else {
        known_duration_ms
    };
    let sink = Sink::try_new(handle).map_err(|e| format!("Ошибка аудиовыхода: {e}"))?;
    sink.set_volume(effective_vol.clamp(0.0, 1.5));
    sink.append(decoder);
    if let Some(pos) = start_pos {
        if pos > Duration::from_millis(250) {
            let _ = sink.try_seek(pos);
        }
    }
    if start_paused {
        sink.pause();
    } else {
        sink.play();
    }
    Ok((sink, dur_ms))
}

pub(crate) fn desktop_audio_loop(rx: Receiver<AudioCmd>, shared: Arc<SharedDesktopState>) {
    use rodio::{OutputStream, Sink};

    let mut output_pair: Option<(OutputStream, rodio::OutputStreamHandle)> = None;
    let mut active_sink: Option<Sink> = None;
    let mut active_file: Option<PathBuf> = None;
    let mut active_known_dur_ms: u64 = 0;
    let mut user_volume: f32 = 0.85;
    let mut gain_mult: f32 = 1.0;
    let mut pause_on_device_change = true;
    let mut active_device_name: Option<String> = current_default_output_name();
    let mut last_device_poll = Instant::now();

    loop {
        let cmd = match rx.recv_timeout(Duration::from_millis(160)) {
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
                } => {
                    user_volume = volume.clamp(0.0, 1.0);
                    gain_mult = gm.clamp(0.18, 2.0);
                    active_known_dur_ms = known_duration_ms;
                    if let Some(old) = active_sink.take() {
                        old.stop();
                    }
                    shared.clear_error();
                    shared.pos_ms.store(0, Ordering::SeqCst);
                    shared.dur_ms.store(known_duration_ms, Ordering::SeqCst);

                    let cur_dev = current_default_output_name();
                    if output_pair.is_none() || cur_dev != active_device_name {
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
                    match open_sink_for_file(handle, &path, eff_vol, known_duration_ms, None, false) {
                        Ok((sink, dur_ms)) => {
                            shared.dur_ms.store(dur_ms, Ordering::SeqCst);
                            shared.pos_ms.store(0, Ordering::SeqCst);
                            shared
                                .state
                                .store(AudioPlaybackState::Playing as u8, Ordering::SeqCst);
                            active_sink = Some(sink);
                            active_file = Some(path);
                        }
                        Err(err) => shared.set_error(err),
                    }
                }
                AudioCmd::Pause => {
                    if let Some(ref sink) = active_sink {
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
                    if let Some(old) = active_sink.take() {
                        old.stop();
                    }
                    active_file = None;
                    shared.pos_ms.store(0, Ordering::SeqCst);
                    shared.dur_ms.store(0, Ordering::SeqCst);
                    shared
                        .state
                        .store(AudioPlaybackState::Idle as u8, Ordering::SeqCst);
                }
                AudioCmd::SetVolume(vol) => {
                    user_volume = vol.clamp(0.0, 1.0);
                    if let Some(ref sink) = active_sink {
                        sink.set_volume((user_volume * gain_mult).clamp(0.0, 1.5));
                    }
                }
                AudioCmd::SetGainMultiplier(gm) => {
                    gain_mult = gm.clamp(0.18, 2.0);
                    if let Some(ref sink) = active_sink {
                        sink.set_volume((user_volume * gain_mult).clamp(0.0, 1.5));
                    }
                }
                AudioCmd::SetPauseOnDeviceChange(enabled) => {
                    pause_on_device_change = enabled;
                }
                AudioCmd::Seek(target) => {
                    if let Some(ref sink) = active_sink {
                        let dur = shared.dur_ms.load(Ordering::SeqCst);
                        let target_ms = target.as_millis() as u64;
                        let clamped_ms = if dur > 0 {
                            target_ms.min(dur.saturating_sub(200))
                        } else {
                            target_ms
                        };
                        if sink.try_seek(Duration::from_millis(clamped_ms)).is_ok() {
                            shared.pos_ms.store(clamped_ms, Ordering::SeqCst);
                        }
                    }
                }
                AudioCmd::Shutdown => {
                    if let Some(old) = active_sink.take() {
                        old.stop();
                    }
                    break;
                }
            }
        }

        // Hot-switch audio output device (headphones <-> speakers / Bluetooth) every ~1.5s
        if active_sink.is_some() && last_device_poll.elapsed() >= Duration::from_millis(1500) {
            last_device_poll = Instant::now();
            let now_dev = current_default_output_name();
            if now_dev.is_some() && now_dev != active_device_name {
                let st = AudioPlaybackState::from_code(shared.state.load(Ordering::SeqCst));
                let was_playing = st == AudioPlaybackState::Playing;
                let resume_pos = active_sink
                    .as_ref()
                    .map(|s| s.get_pos())
                    .unwrap_or_else(|| Duration::from_millis(shared.pos_ms.load(Ordering::SeqCst)));
                if let Some(old) = active_sink.take() {
                    old.stop();
                }
                output_pair = None;
                active_device_name = now_dev;
                if let (Ok(pair), Some(ref path)) = (OutputStream::try_default(), active_file.clone()) {
                    let start_paused = !was_playing || pause_on_device_change;
                    let eff_vol = (user_volume * gain_mult).clamp(0.0, 1.5);
                    if let Ok((sink, dur_ms)) = open_sink_for_file(
                        &pair.1,
                        path,
                        eff_vol,
                        active_known_dur_ms,
                        Some(resume_pos),
                        start_paused,
                    ) {
                        shared.dur_ms.store(dur_ms, Ordering::SeqCst);
                        shared
                            .pos_ms
                            .store(resume_pos.as_millis() as u64, Ordering::SeqCst);
                        shared.state.store(
                            if start_paused {
                                AudioPlaybackState::Paused as u8
                            } else {
                                AudioPlaybackState::Playing as u8
                            },
                            Ordering::SeqCst,
                        );
                        active_sink = Some(sink);
                        output_pair = Some(pair);
                    }
                }
            }
        }

        if let Some(ref sink) = active_sink {
            let pos = sink.get_pos().as_millis() as u64;
            shared.pos_ms.store(pos, Ordering::SeqCst);
            if sink.empty() {
                let st = AudioPlaybackState::from_code(shared.state.load(Ordering::SeqCst));
                if st == AudioPlaybackState::Playing {
                    shared
                        .state
                        .store(AudioPlaybackState::Ended as u8, Ordering::SeqCst);
                }
                active_sink = None;
            }
        }
    }
}
