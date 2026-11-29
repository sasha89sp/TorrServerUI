use std::collections::HashSet;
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
