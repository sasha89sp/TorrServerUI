use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use torrserver_core::{
    PeerInfo, PlaybackPosition, SeriesUpdateNotice, SpeedHistory, TorrentFile, TorrentMetadata,
};

pub struct DetailsContext {
    pub selected_hash: Mutex<String>,
    pub selected_title: Mutex<String>,
    pub files: Mutex<Vec<TorrentFile>>,
    pub peers: Mutex<Vec<PeerInfo>>,
    pub watched_ids: Mutex<HashSet<i32>>,
    pub video_only_filter: Mutex<bool>,
    pub note_text: Mutex<String>,
    pub metadata: Mutex<Option<TorrentMetadata>>,
    pub speed_history: Mutex<SpeedHistory>,
    pub lightbox_index: Mutex<usize>,
    pub kinopoisk_api_key: Mutex<String>,
    pub tmdb_api_key: Mutex<String>,
    pub card_ratings: Mutex<HashMap<String, (Option<f32>, Option<f32>)>>,
    pub files_by_hash: Mutex<HashMap<String, Vec<TorrentFile>>>,
    pub watched_by_hash: Mutex<HashMap<String, HashSet<i32>>>,
    pub recently_unwatched: Mutex<HashMap<(String, i32), Instant>>,
    pub card_play_labels: Mutex<HashMap<String, String>>,
    pub positions_by_key: Mutex<HashMap<(String, i32), (u64, u64)>>,
    pub series_updates: Mutex<HashMap<String, SeriesUpdateNotice>>,
    pub notes_by_hash: Mutex<HashMap<String, String>>,
    pub poster_rescan_gen: AtomicU64,
    pub poster_notify: tokio::sync::Notify,
}

impl Default for DetailsContext {
    fn default() -> Self {
        Self {
            selected_hash: Mutex::new(String::new()),
            selected_title: Mutex::new(String::new()),
            files: Mutex::new(Vec::new()),
            peers: Mutex::new(Vec::new()),
            watched_ids: Mutex::new(HashSet::new()),
            video_only_filter: Mutex::new(true),
            note_text: Mutex::new(String::new()),
            metadata: Mutex::new(None),
            speed_history: Mutex::new(SpeedHistory::default()),
            lightbox_index: Mutex::new(0),
            kinopoisk_api_key: Mutex::new(String::new()),
            tmdb_api_key: Mutex::new(String::new()),
            card_ratings: Mutex::new(HashMap::new()),
            files_by_hash: Mutex::new(HashMap::new()),
            watched_by_hash: Mutex::new(HashMap::new()),
            recently_unwatched: Mutex::new(HashMap::new()),
            card_play_labels: Mutex::new(HashMap::new()),
            positions_by_key: Mutex::new(HashMap::new()),
            series_updates: Mutex::new(HashMap::new()),
            notes_by_hash: Mutex::new(HashMap::new()),
            poster_rescan_gen: AtomicU64::new(0),
            poster_notify: tokio::sync::Notify::new(),
        }
    }
}

impl DetailsContext {
    pub fn current_selected_hash(&self) -> String {
        self.selected_hash
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn snapshot_files(&self) -> Vec<TorrentFile> {
        self.files.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn snapshot_watched(&self) -> HashSet<i32> {
        self.watched_ids.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn video_only(&self) -> bool {
        self.video_only_filter.lock().map(|g| *g).unwrap_or(true)
    }

    pub fn note(&self) -> String {
        self.note_text.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn set_card_rating(&self, hash: &str, kp: Option<f32>, imdb: Option<f32>) -> bool {
        let key = hash.trim().to_ascii_lowercase();
        if key.is_empty() || (kp.is_none() && imdb.is_none()) {
            return false;
        }
        if let Ok(mut map) = self.card_ratings.lock() {
            let prev = map.get(&key).copied();
            if prev != Some((kp, imdb)) {
                map.insert(key, (kp, imdb));
                return true;
            }
        }
        false
    }

    pub fn load_card_ratings_batch(&self, items: HashMap<String, (Option<f32>, Option<f32>)>) -> usize {
        if items.is_empty() {
            return 0;
        }
        if let Ok(mut map) = self.card_ratings.lock() {
            let mut added = 0;
            for (k, v) in items {
                if map.insert(k, v).is_none() {
                    added += 1;
                }
            }
            return added;
        }
        0
    }

    pub fn get_card_rating(&self, hash: &str) -> (Option<f32>, Option<f32>) {
        let key = hash.trim().to_ascii_lowercase();
        self.card_ratings
            .lock()
            .ok()
            .and_then(|map| map.get(&key).copied())
            .unwrap_or((None, None))
    }

    pub fn clear_card_ratings(&self) {
        if let Ok(mut map) = self.card_ratings.lock() {
            map.clear();
        }
    }

    pub fn bump_poster_rescan(&self) {
        self.poster_rescan_gen.fetch_add(1, Ordering::Relaxed);
        self.poster_notify.notify_one();
    }

    pub fn wake_poster_fetcher(&self) {
        self.poster_notify.notify_one();
    }

    pub fn poster_rescan_generation(&self) -> u64 {
        self.poster_rescan_gen.load(Ordering::Relaxed)
    }

    pub fn set_files_for_hash(&self, hash: &str, files: &[TorrentFile]) {
        let key = hash.trim().to_ascii_lowercase();
        if key.is_empty() || files.is_empty() {
            return;
        }
        if let Ok(mut map) = self.files_by_hash.lock() {
            if map.len() > 800 && !map.contains_key(&key) {
                map.clear();
            }
            map.insert(key, files.to_vec());
        }
    }

    pub fn get_files_for_hash(&self, hash: &str) -> Option<Vec<TorrentFile>> {
        let key = hash.trim().to_ascii_lowercase();
        self.files_by_hash.lock().ok().and_then(|m| m.get(&key).cloned())
    }

    pub fn has_files_cached(&self, hash: &str) -> bool {
        let key = hash.trim().to_ascii_lowercase();
        self.files_by_hash.lock().map(|m| m.contains_key(&key)).unwrap_or(false)
    }

    pub fn set_watched_for_hash(&self, hash: &str, watched: &HashSet<i32>) {
        let key = hash.trim().to_ascii_lowercase();
        if key.is_empty() {
            return;
        }
        if let Ok(mut map) = self.watched_by_hash.lock() {
            if watched.is_empty() {
                map.remove(&key);
            } else {
                map.insert(key, watched.clone());
            }
        }
    }

    pub fn seed_watched_map(&self, watched_map: HashMap<String, HashSet<i32>>) {
        if let Ok(mut map) = self.watched_by_hash.lock() {
            for (h, ids) in watched_map {
                if !ids.is_empty() {
                    map.entry(h).or_default().extend(ids);
                }
            }
        }
    }

    pub fn get_watched_for_hash(&self, hash: &str) -> HashSet<i32> {
        let key = hash.trim().to_ascii_lowercase();
        self.watched_by_hash
            .lock()
            .ok()
            .and_then(|m| m.get(&key).cloned())
            .unwrap_or_default()
    }

    pub fn mark_recently_unwatched(&self, hash: &str, file_id: i32) {
        let key = (hash.trim().to_ascii_lowercase(), file_id.max(1));
        if let Ok(mut map) = self.recently_unwatched.lock() {
            let now = Instant::now();
            map.retain(|_, ts| now.saturating_duration_since(*ts) < Duration::from_secs(60));
            map.insert(key, now);
        }
    }

    pub fn clear_recently_unwatched(&self, hash: &str, file_id: i32) {
        let key = (hash.trim().to_ascii_lowercase(), file_id.max(1));
        if let Ok(mut map) = self.recently_unwatched.lock() {
            map.remove(&key);
        }
    }

    pub fn is_recently_unwatched(&self, hash: &str, file_id: i32) -> bool {
        let key = (hash.trim().to_ascii_lowercase(), file_id.max(1));
        if let Ok(mut map) = self.recently_unwatched.lock() {
            let now = Instant::now();
            map.retain(|_, ts| now.saturating_duration_since(*ts) < Duration::from_secs(60));
            return map.contains_key(&key);
        }
        false
    }

    pub fn set_card_play_label(&self, hash: &str, label: String) -> bool {
        let key = hash.trim().to_ascii_lowercase();
        if key.is_empty() {
            return false;
        }
        if let Ok(mut map) = self.card_play_labels.lock() {
            if map.get(&key) != Some(&label) {
                map.insert(key, label);
                return true;
            }
        }
        false
    }

    pub fn get_card_play_label(&self, hash: &str, is_series: bool) -> String {
        let key = hash.trim().to_ascii_lowercase();
        if let Ok(map) = self.card_play_labels.lock() {
            if let Some(lbl) = map.get(&key) {
                return lbl.clone();
            }
        }
        if is_series {
            "▶ Продолжить".to_string()
        } else {
            "▶".to_string()
        }
    }

    pub fn seed_playback_positions(&self, rows: Vec<PlaybackPosition>) {
        if let Ok(mut map) = self.positions_by_key.lock() {
            for r in rows {
                let h = r.hash.trim().to_ascii_lowercase();
                if !h.is_empty() && r.position_secs > 0 {
                    map.insert((h, r.file_id.max(1)), (r.position_secs, r.duration_secs));
                }
            }
        }
    }

    pub fn set_playback_position(&self, hash: &str, file_id: i32, pos_secs: u64, dur_secs: u64) {
        let key = (hash.trim().to_ascii_lowercase(), file_id.max(1));
        if let Ok(mut map) = self.positions_by_key.lock() {
            if pos_secs == 0 {
                map.remove(&key);
            } else {
                map.insert(key, (pos_secs, dur_secs));
            }
        }
    }

    pub fn get_playback_position(&self, hash: &str, file_id: i32) -> Option<(u64, u64)> {
        let key = (hash.trim().to_ascii_lowercase(), file_id.max(1));
        self.positions_by_key.lock().ok()?.get(&key).copied()
    }

    pub fn set_series_update(&self, notice: SeriesUpdateNotice) {
        let key = notice.old_hash.trim().to_ascii_lowercase();
        if !key.is_empty() {
            if let Ok(mut map) = self.series_updates.lock() {
                map.insert(key, notice);
            }
        }
    }

    pub fn remove_series_update(&self, old_hash: &str) {
        let key = old_hash.trim().to_ascii_lowercase();
        if let Ok(mut map) = self.series_updates.lock() {
            map.remove(&key);
        }
    }

    pub fn get_series_update(&self, hash: &str) -> Option<SeriesUpdateNotice> {
        let key = hash.trim().to_ascii_lowercase();
        self.series_updates.lock().ok()?.get(&key).cloned()
    }

    pub fn series_updates_count(&self) -> usize {
        self.series_updates.lock().map(|m| m.len()).unwrap_or(0)
    }

    pub fn seed_notes_map(&self, notes_map: HashMap<String, String>) {
        if let Ok(mut map) = self.notes_by_hash.lock() {
            for (h, note) in notes_map {
                let k = h.trim().to_ascii_lowercase();
                let v = note.trim().to_string();
                if !k.is_empty() && !v.is_empty() {
                    map.insert(k, v);
                }
            }
        }
    }

    pub fn set_note_for_hash(&self, hash: &str, note: &str) {
        let key = hash.trim().to_ascii_lowercase();
        if key.is_empty() {
            return;
        }
        let val = note.trim().to_string();
        if let Ok(mut map) = self.notes_by_hash.lock() {
            if val.is_empty() {
                map.remove(&key);
            } else {
                map.insert(key, val);
            }
        }
    }

    pub fn get_note_for_hash(&self, hash: &str) -> String {
        let key = hash.trim().to_ascii_lowercase();
        self.notes_by_hash
            .lock()
            .ok()
            .and_then(|m| m.get(&key).cloned())
            .unwrap_or_default()
    }
}

pub use torrserver_core::{format_watched_files_json, parse_watched_files_json};

pub fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
