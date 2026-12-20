//! Desktop audio playback backend powered by bundled `libmpv` (`vid=no`, `vo=null`).
//! Eliminates heavy pure-Rust `rodio`/`symphonia-all` compilation while adding native support
//! for FLAC, Opus, ALAC, APE, WV, DSF, MP3, M4A, OGG, WAV, WMA, AAC, and smooth crossfade.

use std::ffi::{c_char, c_int, c_void, CString};
use std::ptr;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::audio_player::{AudioCmd, AudioPlaybackState, SharedDesktopState};
use crate::embedded_player_ffi::{LibMpvApi, MpvHandle, MPV_FORMAT_DOUBLE, MPV_FORMAT_FLAG};

const CROSSFADE_DURATION_MS: f32 = 2800.0;

struct MpvAudioInstance {
    api: Arc<LibMpvApi>,
    handle: *mut MpvHandle,
}

impl MpvAudioInstance {
    fn new(api: Arc<LibMpvApi>) -> Result<Self, String> {
        let handle = unsafe { (api.mpv_create)() };
        if handle.is_null() {
            return Err("Не удалось создать экземпляр libmpv для аудио".to_string());
        }
        let inst = Self { api, handle };
        for (k, v) in [
            ("vid", "no"),
            ("vo", "null"),
            ("audio-display", "no"),
            ("ytdl", "no"),
            ("keep-open", "yes"),
            ("terminal", "no"),
            ("msg-level", "all=error"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
        ] {
            let _ = inst.set_option(k, v);
        }
        let rc = unsafe { (inst.api.mpv_initialize)(inst.handle) };
        if rc < 0 {
            return Err(format!(
                "Ошибка инициализации libmpv (аудио): {}",
                inst.api.error_text(rc)
            ));
        }
        Ok(inst)
    }

    fn set_option(&self, key: &str, val: &str) -> Result<(), String> {
        let ck = CString::new(key).map_err(|_| "invalid option key".to_string())?;
        let cv = CString::new(val).map_err(|_| "invalid option val".to_string())?;
        let rc = unsafe { (self.api.mpv_set_option_string)(self.handle, ck.as_ptr(), cv.as_ptr()) };
        if rc < 0 {
            Err(self.api.error_text(rc))
        } else {
            Ok(())
        }
    }

    fn set_prop(&self, key: &str, val: &str) {
        if let (Ok(ck), Ok(cv)) = (CString::new(key), CString::new(val)) {
            unsafe {
                let _ = (self.api.mpv_set_property_string)(self.handle, ck.as_ptr(), cv.as_ptr());
            }
        }
    }

    fn command(&self, args: &[&str]) -> Result<(), String> {
        let cargs: Result<Vec<CString>, _> = args.iter().map(|s| CString::new(*s)).collect();
        let cargs = cargs.map_err(|_| "invalid mpv command argument".to_string())?;
        let mut ptrs: Vec<*const c_char> = cargs.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(ptr::null());
        let rc = unsafe { (self.api.mpv_command)(self.handle, ptrs.as_ptr()) };
        if rc < 0 {
            Err(self.api.error_text(rc))
        } else {
            Ok(())
        }
    }

    fn get_double(&self, key: &str) -> Option<f64> {
        let ck = CString::new(key).ok()?;
        let mut val: f64 = 0.0;
        let rc = unsafe {
            (self.api.mpv_get_property)(
                self.handle,
                ck.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut val as *mut f64).cast::<c_void>(),
            )
        };
        if rc == 0 && val.is_finite() {
            Some(val)
        } else {
            None
        }
    }

    fn get_flag(&self, key: &str) -> Option<bool> {
        let ck = CString::new(key).ok()?;
        let mut val: c_int = 0;
        let rc = unsafe {
            (self.api.mpv_get_property)(
                self.handle,
                ck.as_ptr(),
                MPV_FORMAT_FLAG,
                (&mut val as *mut c_int).cast::<c_void>(),
            )
        };
        if rc == 0 {
            Some(val != 0)
        } else {
            None
        }
    }

    fn set_volume_mult(&self, eff_vol: f32) {
        let pct = (eff_vol.clamp(0.0, 1.5) * 100.0).clamp(0.0, 150.0);
        self.set_prop("volume", &format!("{pct:.1}"));
    }

    fn load_file(&self, path: &str, init_vol: f32) -> Result<(), String> {
        self.set_volume_mult(init_vol);
        self.set_prop("pause", "no");
        self.command(&["loadfile", path, "replace"])
    }

    fn stop(&self) {
        let _ = self.command(&["stop"]);
    }
}

impl Drop for MpvAudioInstance {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                (self.api.mpv_terminate_destroy)(self.handle);
            }
            self.handle = ptr::null_mut();
        }
    }
}

fn ensure_api(api_slot: &mut Option<Arc<LibMpvApi>>) -> Result<Arc<LibMpvApi>, String> {
    if let Some(ref existing) = api_slot {
        return Ok(Arc::clone(existing));
    }
    let loaded = Arc::new(LibMpvApi::load()?);
    *api_slot = Some(Arc::clone(&loaded));
    Ok(loaded)
}

fn stop_crossfade(
    crossfade_prev: &mut Option<(MpvAudioInstance, Instant, f32)>,
    fade_in_started: &mut Option<Instant>,
) {
    if let Some((old, _, _)) = crossfade_prev.take() {
        old.stop();
    }
    *fade_in_started = None;
}

pub(crate) fn desktop_audio_loop(rx: Receiver<AudioCmd>, shared: Arc<SharedDesktopState>) {
    let mut api_slot: Option<Arc<LibMpvApi>> = None;
    let mut active: Option<MpvAudioInstance> = None;
    let mut crossfade_prev: Option<(MpvAudioInstance, Instant, f32)> = None;
    let mut fade_in_started: Option<Instant> = None;
    let mut active_known_dur_ms: u64 = 0;
    let mut user_volume: f32 = 0.85;
    let mut gain_mult: f32 = 1.0;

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

                    let was_playing =
                        AudioPlaybackState::from_code(shared.state.load(Ordering::SeqCst))
                            == AudioPlaybackState::Playing;
                    let use_crossfade = crossfade && was_playing && active.is_some();

                    if let Some((old_fade, _, _)) = crossfade_prev.take() {
                        old_fade.stop();
                    }
                    fade_in_started = None;

                    if use_crossfade {
                        if let Some(prev) = active.take() {
                            crossfade_prev = Some((prev, Instant::now(), prev_eff_vol));
                        }
                    } else if let Some(ref curr) = active {
                        curr.stop();
                    }

                    shared.clear_error();
                    shared.pos_ms.store(0, Ordering::SeqCst);
                    shared.dur_ms.store(known_duration_ms, Ordering::SeqCst);

                    if active.is_none() {
                        let api = match ensure_api(&mut api_slot) {
                            Ok(a) => a,
                            Err(err) => {
                                stop_crossfade(&mut crossfade_prev, &mut fade_in_started);
                                shared.set_error(format!("Аудиодвижок libmpv недоступен: {err}"));
                                continue;
                            }
                        };
                        match MpvAudioInstance::new(api) {
                            Ok(inst) => active = Some(inst),
                            Err(err) => {
                                stop_crossfade(&mut crossfade_prev, &mut fade_in_started);
                                shared.set_error(err);
                                continue;
                            }
                        }
                    }

                    let eff_vol = (user_volume * gain_mult).clamp(0.0, 1.5);
                    let init_vol = if use_crossfade { 0.0 } else { eff_vol };
                    let target_path = path.to_string_lossy().into_owned();
                    if let Some(ref inst) = active {
                        match inst.load_file(&target_path, init_vol) {
                            Ok(()) => {
                                shared
                                    .state
                                    .store(AudioPlaybackState::Playing as u8, Ordering::SeqCst);
                                if use_crossfade {
                                    fade_in_started = Some(Instant::now());
                                }
                            }
                            Err(err) => {
                                stop_crossfade(&mut crossfade_prev, &mut fade_in_started);
                                shared.set_error(format!("Не удалось открыть трек: {err}"));
                            }
                        }
                    }
                }
                AudioCmd::Pause => {
                    stop_crossfade(&mut crossfade_prev, &mut fade_in_started);
                    if let Some(ref inst) = active {
                        inst.set_volume_mult((user_volume * gain_mult).clamp(0.0, 1.5));
                        inst.set_prop("pause", "yes");
                        shared
                            .state
                            .store(AudioPlaybackState::Paused as u8, Ordering::SeqCst);
                    }
                }
                AudioCmd::Resume => {
                    if let Some(ref inst) = active {
                        inst.set_prop("pause", "no");
                        shared
                            .state
                            .store(AudioPlaybackState::Playing as u8, Ordering::SeqCst);
                    }
                }
                AudioCmd::Stop => {
                    stop_crossfade(&mut crossfade_prev, &mut fade_in_started);
                    if let Some(ref inst) = active {
                        inst.stop();
                    }
                    shared.pos_ms.store(0, Ordering::SeqCst);
                    shared.dur_ms.store(0, Ordering::SeqCst);
                    shared
                        .state
                        .store(AudioPlaybackState::Idle as u8, Ordering::SeqCst);
                }
                AudioCmd::SetVolume(vol) => {
                    user_volume = vol.clamp(0.0, 1.0);
                    if fade_in_started.is_none() {
                        if let Some(ref inst) = active {
                            inst.set_volume_mult((user_volume * gain_mult).clamp(0.0, 1.5));
                        }
                    }
                }
                AudioCmd::SetGainMultiplier(gm) => {
                    gain_mult = gm.clamp(0.18, 2.0);
                    if fade_in_started.is_none() {
                        if let Some(ref inst) = active {
                            inst.set_volume_mult((user_volume * gain_mult).clamp(0.0, 1.5));
                        }
                    }
                }
                AudioCmd::SetPauseOnDeviceChange(_) => {}
                AudioCmd::Seek(target) => {
                    stop_crossfade(&mut crossfade_prev, &mut fade_in_started);
                    if let Some(ref inst) = active {
                        let secs = target.as_secs_f64().max(0.0);
                        if inst.command(&["seek", &format!("{secs:.3}"), "absolute"]).is_ok() {
                            shared.pos_ms.store(target.as_millis() as u64, Ordering::SeqCst);
                        }
                    }
                }
                AudioCmd::Shutdown => {
                    stop_crossfade(&mut crossfade_prev, &mut fade_in_started);
                    drop(active.take());
                    break;
                }
            }
        }

        let eff_vol = (user_volume * gain_mult).clamp(0.0, 1.5);
        if let Some((prev_inst, started_at, start_vol)) = crossfade_prev.take() {
            let t =
                (started_at.elapsed().as_millis() as f32 / CROSSFADE_DURATION_MS).clamp(0.0, 1.0);
            if t >= 1.0 || prev_inst.get_flag("eof-reached").unwrap_or(false) {
                prev_inst.stop();
            } else {
                prev_inst.set_volume_mult((start_vol * (1.0 - t)).clamp(0.0, 1.5));
                crossfade_prev = Some((prev_inst, started_at, start_vol));
            }
        }
        if let Some(started_at) = fade_in_started {
            let t =
                (started_at.elapsed().as_millis() as f32 / CROSSFADE_DURATION_MS).clamp(0.0, 1.0);
            if let Some(ref inst) = active {
                inst.set_volume_mult((eff_vol * t).clamp(0.0, 1.5));
            }
            if t >= 1.0 {
                fade_in_started = None;
            }
        }

        if let Some(ref inst) = active {
            let st = AudioPlaybackState::from_code(shared.state.load(Ordering::SeqCst));
            if matches!(st, AudioPlaybackState::Playing | AudioPlaybackState::Paused) {
                if let Some(pos_sec) = inst.get_double("time-pos") {
                    shared
                        .pos_ms
                        .store((pos_sec.max(0.0) * 1000.0) as u64, Ordering::SeqCst);
                }
                if let Some(dur_sec) = inst.get_double("duration") {
                    let dur_ms = (dur_sec.max(0.0) * 1000.0) as u64;
                    if dur_ms > 0 {
                        shared.dur_ms.store(dur_ms, Ordering::SeqCst);
                    } else if active_known_dur_ms > 0 {
                        shared.dur_ms.store(active_known_dur_ms, Ordering::SeqCst);
                    }
                }
                if st == AudioPlaybackState::Playing && inst.get_flag("eof-reached").unwrap_or(false)
                {
                    shared
                        .state
                        .store(AudioPlaybackState::Ended as u8, Ordering::SeqCst);
                }
            }
        }
    }
}
