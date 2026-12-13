use std::path::PathBuf;
#[cfg(not(target_os = "android"))]
use std::fs::File;
#[cfg(not(target_os = "android"))]
use std::io::BufReader;
#[cfg(not(target_os = "android"))]
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
#[cfg(not(target_os = "android"))]
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioSnapshot {
    pub state: AudioPlaybackState,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub error: Option<String>,
}

impl Default for AudioSnapshot {
    fn default() -> Self {
        Self {
            state: AudioPlaybackState::Idle,
            position_ms: 0,
            duration_ms: 0,
            error: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum AudioSource {
    File(PathBuf),
    Url(String),
}

#[cfg(not(target_os = "android"))]
enum AudioCmd {
    PlayFile { path: PathBuf, volume: f32 },
    Pause,
    Resume,
    Stop,
    SetVolume(f32),
    Seek(Duration),
    Shutdown,
}

#[cfg(not(target_os = "android"))]
struct SharedDesktopState {
    state: AtomicU8,
    pos_ms: AtomicU64,
    dur_ms: AtomicU64,
    error: Mutex<Option<String>>,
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

    fn set_error(&self, msg: String) {
        if let Ok(mut g) = self.error.lock() {
            *g = Some(msg);
        }
        self.state.store(AudioPlaybackState::Error as u8, Ordering::SeqCst);
    }

    fn clear_error(&self) {
        if let Ok(mut g) = self.error.lock() {
            *g = None;
        }
    }
}

/// Cross-platform native in-app audio player:
/// - Windows / macOS / Linux: dedicated background thread using pure-Rust `rodio` 0.20 (`symphonia-all`).
/// - Android: native `android.media.MediaPlayer` via JNI (supports both MatriX HTTP URLs and local files).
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
                .spawn(move || desktop_audio_loop(rx, shared_bg));
            Self { tx, shared }
        }
        #[cfg(target_os = "android")]
        {
            Self { _android_marker: () }
        }
    }

    pub fn play(&self, source: AudioSource, volume: f32) -> Result<(), String> {
        let vol = volume.clamp(0.0, 1.0);
        #[cfg(not(target_os = "android"))]
        {
            match source {
                AudioSource::File(path) => {
                    self.shared.clear_error();
                    self.shared
                        .state
                        .store(AudioPlaybackState::Loading as u8, Ordering::SeqCst);
                    self.shared.pos_ms.store(0, Ordering::SeqCst);
                    self.shared.dur_ms.store(0, Ordering::SeqCst);
                    self.tx
                        .send(AudioCmd::PlayFile { path, volume: vol })
                        .map_err(|_| "Аудиопоток не запущен".to_string())
                }
                AudioSource::Url(_) => {
                    Err("На ПК требуется предварительная буферизация аудиофайла".to_string())
                }
            }
        }
        #[cfg(target_os = "android")]
        {
            let target = match source {
                AudioSource::File(p) => p.display().to_string(),
                AudioSource::Url(u) => u,
            };
            crate::android_audio::android_music_play(&target, vol)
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

#[cfg(not(target_os = "android"))]
fn desktop_audio_loop(rx: Receiver<AudioCmd>, shared: Arc<SharedDesktopState>) {
    use rodio::{Decoder, OutputStream, Sink, Source};

    let mut output_pair: Option<(OutputStream, rodio::OutputStreamHandle)> = None;
    let mut active_sink: Option<Sink> = None;

    loop {
        let cmd = match rx.recv_timeout(Duration::from_millis(160)) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };

        if let Some(command) = cmd {
            match command {
                AudioCmd::PlayFile { path, volume } => {
                    let play_volume = volume.clamp(0.0, 1.0);
                    if let Some(old) = active_sink.take() {
                        old.stop();
                    }
                    shared.clear_error();
                    shared.pos_ms.store(0, Ordering::SeqCst);
                    shared.dur_ms.store(0, Ordering::SeqCst);

                    if output_pair.is_none() {
                        match OutputStream::try_default() {
                            Ok(pair) => output_pair = Some(pair),
                            Err(err) => {
                                shared.set_error(format!("Аудиоустройство недоступно: {err}"));
                                continue;
                            }
                        }
                    }

                    let file = match File::open(&path) {
                        Ok(f) => f,
                        Err(err) => {
                            shared.set_error(format!("Не удалось открыть аудиофайл: {err}"));
                            continue;
                        }
                    };
                    let decoder = match Decoder::new(BufReader::new(file)) {
                        Ok(d) => d,
                        Err(err) => {
                            shared.set_error(format!("Формат трека не поддерживается: {err}"));
                            continue;
                        }
                    };
                    let dur_ms = decoder
                        .total_duration()
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(0);
                    let Some((_, ref handle)) = output_pair else {
                        shared.set_error("Аудиоустройство не инициализировано".to_string());
                        continue;
                    };
                    match Sink::try_new(handle) {
                        Ok(sink) => {
                            sink.set_volume(play_volume);
                            sink.append(decoder);
                            sink.play();
                            shared.dur_ms.store(dur_ms, Ordering::SeqCst);
                            shared.pos_ms.store(0, Ordering::SeqCst);
                            shared
                                .state
                                .store(AudioPlaybackState::Playing as u8, Ordering::SeqCst);
                            active_sink = Some(sink);
                        }
                        Err(err) => {
                            shared.set_error(format!("Ошибка аудиовыхода: {err}"));
                        }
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
                    shared.pos_ms.store(0, Ordering::SeqCst);
                    shared.dur_ms.store(0, Ordering::SeqCst);
                    shared
                        .state
                        .store(AudioPlaybackState::Idle as u8, Ordering::SeqCst);
                }
                AudioCmd::SetVolume(vol) => {
                    let clamped = vol.clamp(0.0, 1.0);
                    if let Some(ref sink) = active_sink {
                        sink.set_volume(clamped);
                    }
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
