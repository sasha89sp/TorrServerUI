use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use torrserver_core::{PeerInfo, SpeedHistory, TorrentFile, TorrentMetadata};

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
}

pub fn parse_watched_files_json(raw: &str) -> HashSet<i32> {
    let mut out = HashSet::new();
    let trimmed = raw.trim().trim_start_matches('[').trim_end_matches(']');
    if trimmed.is_empty() {
        return out;
    }
    for part in trimmed.split(',') {
        if let Ok(id) = part.trim().parse::<i32>() {
            out.insert(id);
        }
    }
    out
}

pub fn format_watched_files_json(ids: &HashSet<i32>) -> String {
    let mut sorted: Vec<i32> = ids.iter().copied().collect();
    sorted.sort_unstable();
    let body: Vec<String> = sorted.into_iter().map(|id| id.to_string()).collect();
    format!("[{}]", body.join(","))
}

pub fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_watched_file_ids_json() {
        let mut ids = HashSet::new();
        ids.insert(5);
        ids.insert(1);
        ids.insert(12);
        let serialized = format_watched_files_json(&ids);
        assert_eq!(serialized, "[1,5,12]");
        let parsed = parse_watched_files_json(&serialized);
        assert_eq!(parsed, ids);
        assert!(parse_watched_files_json("[]").is_empty());
    }
}
