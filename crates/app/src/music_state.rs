use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use torrserver_core::{
    MusicChartItem, MusicGenre, MusicReleaseItem, MusicSearchFormat, MusicTasteEntry,
    MusicTopMode, MusicTopPeriod, MusicTrack, MusicWaveFilter, PinnedMusicPlaylist,
};
use torrserver_infra::{find_ytdlp_binary, AppDatabase, DlnaRendererDevice};
use torrserver_platform::{NativeAudioPlayer, OsMediaControls};

pub struct MusicContext {
    pub player: NativeAudioPlayer,
    pub media_controls: Mutex<Option<OsMediaControls>>,
    pub wave_filter: Mutex<MusicWaveFilter>,
    pub subgenres_expanded: AtomicBool,
    pub wave_filters_open: AtomicBool,
    pub wave_rebuilding: AtomicBool,
    pub subtab: AtomicU8,
    pub current_track: Mutex<Option<MusicTrack>>,
    pub current_temp_file: Mutex<Option<PathBuf>>,
    pub prefetched_file: Mutex<Option<(String, PathBuf)>>,
    pub prebuffer_triggered_for: Mutex<String>,
    pub listened_80_awarded_for: Mutex<String>,
    pub wave_tracks: Mutex<Vec<MusicTrack>>,
    pub direct_search_tracks: Mutex<Vec<MusicTrack>>,
    pub pinned_playlists: Mutex<Vec<PinnedMusicPlaylist>>,
    pub active_pinned_id: Mutex<String>,
    pub queue: Mutex<VecDeque<MusicTrack>>,
    pub session_history: Mutex<Vec<MusicTrack>>,
    pub tried_torrent_hashes: Mutex<HashSet<String>>,
    pub session_blacklist_hashes: Mutex<HashSet<String>>,
    pub active_radio_hashes: RwLock<HashSet<String>>,
    pub radio_hashes_path: PathBuf,
    pub is_wave_auto: AtomicBool,
    pub active_torrent_hashes: Mutex<Vec<String>>,
    pub similar_artists_cache: Mutex<Vec<String>>,
    pub similar_artists_loaded_at: Mutex<Option<Instant>>,
    pub tv_cast_enabled: AtomicBool,
    pub tv_device: Mutex<Option<DlnaRendererDevice>>,
    pub tv_track_started_at: Mutex<Option<Instant>>,
    pub track_started_at: Mutex<Option<Instant>>,
    pub loading_started_at: Mutex<Option<Instant>>,
    pub sleep_timer_until: Mutex<Option<Instant>>,
    pub sleep_timer_minutes: AtomicU8,
    pub sound_modal_open: AtomicBool,
    pub cover_ambient_rgb: Mutex<(u8, u8, u8)>,
    pub has_cover_ambient: AtomicBool,
    pub ytdlp_dir: PathBuf,
    pub ytdlp_installed: AtomicBool,
    pub ytdlp_installing: AtomicBool,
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
    // «Топ» tab state
    pub top_mode: Mutex<MusicTopMode>,
    pub top_period: Mutex<MusicTopPeriod>,
    pub top_chart: Mutex<Vec<MusicChartItem>>,
    pub top_releases: Mutex<Vec<MusicReleaseItem>>,
    pub top_loading: AtomicBool,
    pub top_loaded_once: AtomicBool,
    // «Поиск» tab state
    pub search_query: Mutex<String>,
    pub search_format: Mutex<MusicSearchFormat>,
    pub search_releases: Mutex<Vec<MusicReleaseItem>>,
    pub search_loading: AtomicBool,
    pub expanded_release_id: Mutex<String>,
    pub expanded_release_loading: AtomicBool,
}

impl MusicContext {
    pub fn bootstrap(db: &AppDatabase, torrserver_dir: &std::path::Path, initial_volume: f32) -> Self {
        let tastes = db.list_music_tastes().unwrap_or_default();
        let library = db.list_music_library().unwrap_or_default();
        let pinned_playlists = db.list_pinned_music_playlists().unwrap_or_default();
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(42);
        let music_cache_dir = torrserver_dir.join("music_cache");
        let ytdlp_dir = torrserver_dir
            .parent()
            .unwrap_or(torrserver_dir)
            .join("modules")
            .join("ytdlp");
        let ytdlp_installed = find_ytdlp_binary(&ytdlp_dir).is_some();
        let player = NativeAudioPlayer::new();
        let vol = initial_volume.clamp(0.0, 1.0);
        player.set_volume(vol);

        let radio_hashes_path = torrserver_dir.join("music_radio_hashes.json");
        let mut initial_radio: HashSet<String> = fs::read_to_string(&radio_hashes_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
            .map(|list| list.into_iter().map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()).collect())
            .unwrap_or_default();
        for t in &library {
            let h = t.torrent_hash.trim().to_ascii_lowercase();
            if !h.is_empty() {
                initial_radio.insert(h);
            }
        }
        Self {
            player,
            media_controls: Mutex::new(None),
            wave_filter: Mutex::new(MusicWaveFilter::default()),
            subgenres_expanded: AtomicBool::new(false),
            wave_filters_open: AtomicBool::new(false),
            wave_rebuilding: AtomicBool::new(false),
            subtab: AtomicU8::new(0),
            current_track: Mutex::new(None),
            current_temp_file: Mutex::new(None),
            prefetched_file: Mutex::new(None),
            prebuffer_triggered_for: Mutex::new(String::new()),
            listened_80_awarded_for: Mutex::new(String::new()),
            wave_tracks: Mutex::new(Vec::new()),
            direct_search_tracks: Mutex::new(Vec::new()),
            pinned_playlists: Mutex::new(pinned_playlists),
            active_pinned_id: Mutex::new(String::new()),
            queue: Mutex::new(VecDeque::new()),
            session_history: Mutex::new(Vec::new()),
            tried_torrent_hashes: Mutex::new(HashSet::new()),
            session_blacklist_hashes: Mutex::new(HashSet::new()),
            active_radio_hashes: RwLock::new(initial_radio),
            radio_hashes_path,
            is_wave_auto: AtomicBool::new(false),
            active_torrent_hashes: Mutex::new(Vec::new()),
            similar_artists_cache: Mutex::new(Vec::new()),
            similar_artists_loaded_at: Mutex::new(None),
            tv_cast_enabled: AtomicBool::new(false),
            tv_device: Mutex::new(None),
            tv_track_started_at: Mutex::new(None),
            track_started_at: Mutex::new(None),
            loading_started_at: Mutex::new(None),
            sleep_timer_until: Mutex::new(None),
            sleep_timer_minutes: AtomicU8::new(0),
            sound_modal_open: AtomicBool::new(false),
            cover_ambient_rgb: Mutex::new((96, 205, 255)),
            has_cover_ambient: AtomicBool::new(false),
            ytdlp_dir,
            ytdlp_installed: AtomicBool::new(ytdlp_installed),
            ytdlp_installing: AtomicBool::new(false),
            generation: AtomicU64::new(1),
            wave_seed: AtomicU64::new(seed),
            is_loading: AtomicBool::new(false),
            is_saving: AtomicBool::new(false),
            muted: AtomicBool::new(false),
            volume: Mutex::new(vol),
            status_text: Mutex::new(
                "Нажмите ▶, чтобы запустить «Моя волна»".to_string(),
            ),
            tastes: Mutex::new(tastes),
            library: Mutex::new(library),
            music_cache_dir,
            top_mode: Mutex::new(MusicTopMode::Chart),
            top_period: Mutex::new(MusicTopPeriod::Week),
            top_chart: Mutex::new(Vec::new()),
            top_releases: Mutex::new(Vec::new()),
            top_loading: AtomicBool::new(false),
            top_loaded_once: AtomicBool::new(false),
            search_query: Mutex::new(String::new()),
            search_format: Mutex::new(MusicSearchFormat::Any),
            search_releases: Mutex::new(Vec::new()),
            search_loading: AtomicBool::new(false),
            expanded_release_id: Mutex::new(String::new()),
            expanded_release_loading: AtomicBool::new(false),
        }
    }

    #[allow(dead_code)]
    pub fn active_genre(&self) -> MusicGenre {
        self.wave_filter
            .lock()
            .map(|f| f.genre)
            .unwrap_or(MusicGenre::All)
    }

    pub fn active_ytdlp_path(&self, ytdlp_enabled: bool) -> Option<PathBuf> {
        if !ytdlp_enabled {
            return None;
        }
        let p = find_ytdlp_binary(&self.ytdlp_dir);
        self.ytdlp_installed.store(p.is_some(), Ordering::SeqCst);
        p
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

    pub fn is_music_hash(&self, hash: &str) -> bool {
        let h = hash.trim().to_ascii_lowercase();
        if h.is_empty() {
            return false;
        }
        if self.is_radio_hash(&h) {
            return true;
        }
        self.library
            .lock()
            .map(|list| list.iter().any(|t| t.torrent_hash.trim().eq_ignore_ascii_case(&h)))
            .unwrap_or(false)
    }

    pub fn register_radio_hash(&self, hash: &str) {
        let h = hash.trim().to_ascii_lowercase();
        if h.is_empty() {
            return;
        }
        let snapshot = if let Ok(mut g) = self.active_radio_hashes.write() {
            if g.insert(h) {
                if g.len() > 300 {
                    let drop_n = g.len() - 300;
                    let to_drop: Vec<String> = g.iter().take(drop_n).cloned().collect();
                    for k in to_drop { g.remove(&k); }
                }
                Some(g.iter().cloned().collect::<Vec<_>>())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(list) = snapshot {
            if let Ok(json) = serde_json::to_string(&list) {
                if let Some(parent) = self.radio_hashes_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(&self.radio_hashes_path, json);
            }
        }
    }

    pub fn mark_loading(&self, loading: bool) {
        self.is_loading.store(loading, Ordering::SeqCst);
        if let Ok(mut ts) = self.loading_started_at.lock() {
            *ts = if loading { Some(Instant::now()) } else { None };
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
        if let Ok(pins) = db.list_pinned_music_playlists() {
            if let Ok(mut g) = self.pinned_playlists.lock() {
                *g = pins;
            }
        }
    }

    pub fn shutdown(&self) {
        self.bump_generation();
        if let Ok(mut mc) = self.media_controls.lock() {
            if let Some(ctrl) = mc.take() {
                ctrl.shutdown();
            }
        }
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
