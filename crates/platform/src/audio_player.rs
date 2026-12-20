use std::path::PathBuf;
#[cfg(not(target_os = "android"))]
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
#[cfg(not(target_os = "android"))]
use std::sync::mpsc::{self, Sender};
#[cfg(not(target_os = "android"))]
use std::sync::{Arc, Mutex};
#[cfg(not(target_os = "android"))]
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioPlaybackState {
    Idle = 0,
    Loading = 1,
    Playing = 2,
    Paused = 3,
    Ended = 4,
    Error = 5,
}

impl AudioPlaybackState {
    pub fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Loading,
            2 => Self::Playing,
            3 => Self::Paused,
            4 => Self::Ended,
            5 => Self::Error,
            _ => Self::Idle,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AudioSnapshot {
    pub state: AudioPlaybackState,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub error: Option<String>,
}

impl Default for AudioPlaybackState {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Debug, Clone)]
pub enum AudioSource {
    File(PathBuf),
    Url(String),
}

#[cfg(not(target_os = "android"))]
pub(crate) enum AudioCmd {
    PlayFile {
        path: PathBuf,
        volume: f32,
        gain_mult: f32,
        known_duration_ms: u64,
        crossfade: bool,
    },
    Pause,
    Resume,
    Stop,
    SetVolume(f32),
    SetGainMultiplier(f32),
    #[allow(dead_code)]
    SetPauseOnDeviceChange(bool),
    Seek(Duration),
    Shutdown,
}

#[cfg(not(target_os = "android"))]
pub(crate) struct SharedDesktopState {
    pub(crate) state: AtomicU8,
    pub(crate) pos_ms: AtomicU64,
    pub(crate) dur_ms: AtomicU64,
    pub(crate) error: Mutex<Option<String>>,
}

#[cfg(not(target_os = "android"))]
impl SharedDesktopState {
    fn new() -> Self {
        Self {
            state: AtomicU8::new(AudioPlaybackState::Idle as u8),
            pos_ms: AtomicU64::new(0),
            dur_ms: AtomicU64::new(0),
            error: Mutex::new(None),
        }
    }

    pub(crate) fn set_error(&self, msg: String) {
        if let Ok(mut g) = self.error.lock() {
            *g = Some(msg);
        }
        self.state.store(AudioPlaybackState::Error as u8, Ordering::SeqCst);
    }

    pub(crate) fn clear_error(&self) {
        if let Ok(mut g) = self.error.lock() {
            *g = None;
        }
    }
}

/// Cross-platform native in-app audio player:
/// - Windows / macOS / Linux: dedicated background thread using pure-Rust `rodio` 0.20 (`symphonia-all`),
///   with ReplayGain volume normalization and hot audio output device switching via `rodio::cpal`.
/// - Android: native `android.media.MediaPlayer` via JNI (supports AudioFocus, noisy-unplug pause & MediaSession).
#[derive(Clone)]
pub struct NativeAudioPlayer {
    #[cfg(not(target_os = "android"))]
    tx: Sender<AudioCmd>,
    #[cfg(not(target_os = "android"))]
    shared: Arc<SharedDesktopState>,
    #[cfg(target_os = "android")]
    _android_marker: (),
}

impl NativeAudioPlayer {
    pub fn new() -> Self {
        #[cfg(not(target_os = "android"))]
        {
            let (tx, rx) = mpsc::channel::<AudioCmd>();
            let shared = Arc::new(SharedDesktopState::new());
            let shared_bg = Arc::clone(&shared);
            let _ = std::thread::Builder::new()
                .name("asrx-audio".to_string())
                .spawn(move || {
                    #[cfg(feature = "rodio-audio")]
                    crate::audio_player_desktop::desktop_audio_loop(rx, shared_bg);
                    #[cfg(not(feature = "rodio-audio"))]
                    crate::audio_player_mpv::desktop_audio_loop(rx, shared_bg);
                });
            Self { tx, shared }
        }
        #[cfg(target_os = "android")]
        {
            Self { _android_marker: () }
        }
    }

    pub fn play(&self, source: AudioSource, volume: f32) -> Result<(), String> {
        self.play_with_options(source, volume, 1.0, 0)
    }

    pub fn play_with_options(
        &self,
        source: AudioSource,
        volume: f32,
        gain_mult: f32,
        known_duration_ms: u64,
    ) -> Result<(), String> {
        self.play_with_full_options(source, volume, gain_mult, known_duration_ms, false)
    }

    pub fn play_with_full_options(
        &self,
        source: AudioSource,
        volume: f32,
        gain_mult: f32,
        known_duration_ms: u64,
        crossfade: bool,
    ) -> Result<(), String> {
        let vol = volume.clamp(0.0, 1.0);
        let gain = gain_mult.clamp(0.18, 2.0);
        #[cfg(not(target_os = "android"))]
        {
            match source {
                AudioSource::File(path) => {
                    self.shared.clear_error();
                    self.shared
                        .state
                        .store(AudioPlaybackState::Loading as u8, Ordering::SeqCst);
                    self.shared.pos_ms.store(0, Ordering::SeqCst);
                    self.shared.dur_ms.store(known_duration_ms, Ordering::SeqCst);
                    self.tx
                        .send(AudioCmd::PlayFile {
                            path,
                            volume: vol,
                            gain_mult: gain,
                            known_duration_ms,
                            crossfade,
                        })
                        .map_err(|_| "Аудиопоток не запущен".to_string())
                }
                AudioSource::Url(_) => {
                    Err("На ПК требуется предварительная буферизация аудиофайла".to_string())
                }
            }
        }
        #[cfg(target_os = "android")]
        {
            let _ = (known_duration_ms, crossfade);
            let eff_vol = (vol * gain).clamp(0.0, 1.0);
            let target = match source {
                AudioSource::File(p) => p.display().to_string(),
                AudioSource::Url(u) => u,
            };
            crate::android_audio::android_music_play(&target, eff_vol)
        }
    }

    pub fn pause(&self) {
        #[cfg(not(target_os = "android"))]
        {
            let _ = self.tx.send(AudioCmd::Pause);
        }
        #[cfg(target_os = "android")]
        {
            crate::android_audio::android_music_pause();
        }
    }

    pub fn resume(&self) {
        #[cfg(not(target_os = "android"))]
        {
            let _ = self.tx.send(AudioCmd::Resume);
        }
        #[cfg(target_os = "android")]
        {
            crate::android_audio::android_music_resume();
        }
    }

    pub fn stop(&self) {
        #[cfg(not(target_os = "android"))]
        {
            let _ = self.tx.send(AudioCmd::Stop);
        }
        #[cfg(target_os = "android")]
        {
            crate::android_audio::android_music_stop();
        }
    }

    pub fn set_volume(&self, volume: f32) {
        let vol = volume.clamp(0.0, 1.0);
        #[cfg(not(target_os = "android"))]
        {
            let _ = self.tx.send(AudioCmd::SetVolume(vol));
        }
        #[cfg(target_os = "android")]
        {
            crate::android_audio::android_music_set_volume(vol);
        }
    }

    pub fn set_gain_multiplier(&self, gain_mult: f32) {
        #[cfg(not(target_os = "android"))]
        {
            let _ = self
                .tx
                .send(AudioCmd::SetGainMultiplier(gain_mult.clamp(0.18, 2.0)));
        }
        #[cfg(target_os = "android")]
        {
            let _ = gain_mult;
        }
    }

    pub fn set_pause_on_device_change(&self, enabled: bool) {
        #[cfg(not(target_os = "android"))]
        {
            let _ = self.tx.send(AudioCmd::SetPauseOnDeviceChange(enabled));
        }
        #[cfg(target_os = "android")]
        {
            let _ = enabled;
        }
    }

    pub fn seek(&self, position_ms: u64) {
        #[cfg(not(target_os = "android"))]
        {
            let _ = self.tx.send(AudioCmd::Seek(Duration::from_millis(position_ms)));
        }
        #[cfg(target_os = "android")]
        {
            crate::android_audio::android_music_seek(position_ms);
        }
    }

    pub fn snapshot(&self) -> AudioSnapshot {
        #[cfg(not(target_os = "android"))]
        {
            let state = AudioPlaybackState::from_code(self.shared.state.load(Ordering::SeqCst));
            let position_ms = self.shared.pos_ms.load(Ordering::SeqCst);
            let duration_ms = self.shared.dur_ms.load(Ordering::SeqCst);
            let error = self.shared.error.lock().ok().and_then(|g| g.clone());
            AudioSnapshot {
                state,
                position_ms,
                duration_ms,
                error,
            }
        }
        #[cfg(target_os = "android")]
        {
            crate::android_audio::android_music_snapshot()
        }
    }

    pub fn shutdown(&self) {
        #[cfg(not(target_os = "android"))]
        {
            let _ = self.tx.send(AudioCmd::Shutdown);
        }
        #[cfg(target_os = "android")]
        {
            crate::android_audio::android_music_stop();
        }
    }
}

impl Default for NativeAudioPlayer {
    fn default() -> Self {
        Self::new()
    }
}
