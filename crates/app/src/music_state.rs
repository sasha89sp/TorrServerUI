use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use torrserver_core::{MusicMood, MusicTasteEntry, MusicTrack};
use torrserver_infra::{AppDatabase, DlnaRendererDevice};
use torrserver_platform::NativeAudioPlayer;

pub struct MusicContext {
    pub player: NativeAudioPlayer,
    pub active_mood: Mutex<MusicMood>,
    pub subtab: AtomicU8,
    pub current_track: Mutex<Option<MusicTrack>>,
    pub current_temp_file: Mutex<Option<PathBuf>>,
    pub prefetched_file: Mutex<Option<(String, PathBuf)>>,
    pub queue: Mutex<VecDeque<MusicTrack>>,
    pub session_history: Mutex<Vec<MusicTrack>>,
    pub tried_torrent_hashes: Mutex<HashSet<String>>,
    pub active_radio_hashes: RwLock<HashSet<String>>,
    pub active_torrent_hash: Mutex<Option<String>>,
    pub tv_cast_enabled: AtomicBool,
    pub tv_device: Mutex<Option<DlnaRendererDevice>>,
    pub tv_track_started_at: Mutex<Option<Instant>>,
    pub track_started_at: Mutex<Option<Instant>>,
    pub generation: AtomicU64,
    pub wave_seed: AtomicU64,
    pub is_loading: AtomicBool,
    pub is_saving: AtomicBool,
    pub muted: AtomicBool,
    pub volume: Mutex<f32>,
    pub status_text: Mutex<String>,
    pub tastes: Mutex<Vec<MusicTasteEntry>>,
    pub library: Mutex<Vec<MusicTrack>>,
    pub music_cache_dir: PathBuf,
}

impl MusicContext {
    pub fn bootstrap(db: &AppDatabase, torrserver_dir: &std::path::Path, initial_volume: f32) -> Self {
        let tastes = db.list_music_tastes().unwrap_or_default();
        let library = db.list_music_library().unwrap_or_default();
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(42);
        let music_cache_dir = torrserver_dir.join("music_cache");
        let player = NativeAudioPlayer::new();
        let vol = initial_volume.clamp(0.0, 1.0);
        player.set_volume(vol);

        Self {
            player,
            active_mood: Mutex::new(MusicMood::All),
            subtab: AtomicU8::new(0),
            current_track: Mutex::new(None),
            current_temp_file: Mutex::new(None),
            prefetched_file: Mutex::new(None),
            queue: Mutex::new(VecDeque::new()),
            session_history: Mutex::new(Vec::new()),
            tried_torrent_hashes: Mutex::new(HashSet::new()),
            active_radio_hashes: RwLock::new(HashSet::new()),
            active_torrent_hash: Mutex::new(None),
            tv_cast_enabled: AtomicBool::new(false),
            tv_device: Mutex::new(None),
            tv_track_started_at: Mutex::new(None),
            track_started_at: Mutex::new(None),
            generation: AtomicU64::new(1),
            wave_seed: AtomicU64::new(seed),
            is_loading: AtomicBool::new(false),
            is_saving: AtomicBool::new(false),
            muted: AtomicBool::new(false),
            volume: Mutex::new(vol),
            status_text: Mutex::new(
                "Нажмите «Включить волну», чтобы запустить персональное радио".to_string(),
            ),
            tastes: Mutex::new(tastes),
            library: Mutex::new(library),
            music_cache_dir,
        }
    }

    pub fn is_radio_hash(&self, hash: &str) -> bool {
        let h = hash.trim().to_ascii_lowercase();
        if h.is_empty() {
            return false;
        }
        self.active_radio_hashes
            .read()
            .map(|g| g.contains(&h))
            .unwrap_or(false)
    }

    pub fn register_radio_hash(&self, hash: &str) {
        let h = hash.trim().to_ascii_lowercase();
        if h.is_empty() {
            return;
        }
        if let Ok(mut g) = self.active_radio_hashes.write() {
            g.insert(h);
        }
    }

    pub fn next_seed(&self) -> u64 {
        self.wave_seed.fetch_add(1, Ordering::SeqCst)
    }

    pub fn bump_generation(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn current_generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub fn effective_volume(&self) -> f32 {
        if self.muted.load(Ordering::SeqCst) {
            0.0
        } else {
            self.volume.lock().map(|g| *g).unwrap_or(0.85).clamp(0.0, 1.0)
        }
    }

    pub fn set_status(&self, msg: impl Into<String>) {
        if let Ok(mut g) = self.status_text.lock() {
            *g = msg.into();
        }
    }

    pub fn refresh_from_db(&self, db: &AppDatabase) {
        if let Ok(t) = db.list_music_tastes() {
            if let Ok(mut g) = self.tastes.lock() {
                *g = t;
            }
        }
        if let Ok(lib) = db.list_music_library() {
            if let Ok(mut g) = self.library.lock() {
                *g = lib;
            }
        }
    }

    pub fn shutdown(&self) {
        self.bump_generation();
        self.player.shutdown();
        if self.music_cache_dir.exists() {
            if let Ok(entries) = fs::read_dir(&self.music_cache_dir) {
                for entry in entries.flatten() {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }
}
