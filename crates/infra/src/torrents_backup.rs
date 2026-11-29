use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use torrserver_core::{build_magnet_with_trackers, TorrentItem};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedTorrentRecord {
    pub hash: String,
    pub title: String,
    pub magnet: String,
    pub tracker: String,
    pub added_at: i64,
    pub torrent_file: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TorrentsBackupStore {
    pub records: BTreeMap<String, SavedTorrentRecord>,
    #[serde(skip)]
    known_server_hashes: HashSet<String>,
}

impl TorrentsBackupStore {
    pub fn load(torrserver_dir: &Path) -> Self {
        let saved_path = torrserver_dir.join("torrents_saved.json");
        let records = fs::read_to_string(&saved_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<BTreeMap<String, SavedTorrentRecord>>(&raw).ok())
            .unwrap_or_default();

        Self {
            records,
            known_server_hashes: HashSet::new(),
        }
    }

    /// Persists `torrents_saved.json`, `torrents_links.json`, and `torrents_meta.json`.
    pub fn persist(&self, torrserver_dir: &Path, read_only: bool) -> Result<(), String> {
        if read_only {
            return Ok(());
        }
        fs::create_dir_all(torrserver_dir)
            .map_err(|e| format!("Cannot create torrserver backup dir: {e}"))?;

        let saved_json = serde_json::to_string_pretty(&self.records)
            .map_err(|e| format!("Serialize saved torrents failed: {e}"))?;
        write_atomic(&torrserver_dir.join("torrents_saved.json"), &saved_json)?;

        let links: BTreeMap<&str, &str> = self
            .records
            .iter()
            .map(|(h, r)| (h.as_str(), r.magnet.as_str()))
            .collect();
        let links_json = serde_json::to_string_pretty(&links)
            .map_err(|e| format!("Serialize links failed: {e}"))?;
        write_atomic(&torrserver_dir.join("torrents_links.json"), &links_json)?;

        let meta: BTreeMap<&str, serde_json::Value> = self
            .records
            .iter()
            .map(|(h, r)| {
                (
                    h.as_str(),
                    serde_json::json!({
                        "title": r.title,
                        "tracker": r.tracker,
                        "added_at": r.added_at
                    }),
                )
            })
            .collect();
        let meta_json = serde_json::to_string_pretty(&meta)
            .map_err(|e| format!("Serialize meta failed: {e}"))?;
        write_atomic(&torrserver_dir.join("torrents_meta.json"), &meta_json)?;

        Ok(())
    }

    pub fn record_added(
        &mut self,
        hash: &str,
        title: &str,
        magnet: &str,
        tracker: &str,
        torrent_file: Option<String>,
    ) {
        let key = hash.trim().to_ascii_lowercase();
        if key.is_empty() {
            return;
        }
        self.known_server_hashes.insert(key.clone());
        self.records.insert(
            key.clone(),
            SavedTorrentRecord {
                hash: key,
                title: title.to_string(),
                magnet: magnet.to_string(),
                tracker: tracker.to_string(),
                added_at: Utc::now().timestamp(),
                torrent_file,
            },
        );
    }

    pub fn remove_local(&mut self, hash: &str, torrents_dir: &Path, read_only: bool) {
        let key = hash.trim().to_ascii_lowercase();
        self.known_server_hashes.remove(&key);
        if let Some(rec) = self.records.remove(&key) {
            if !read_only {
                if let Some(fname) = rec.torrent_file {
                    let _ = fs::remove_file(torrents_dir.join(fname));
                }
            }
        }
    }

    /// Synchronizes live server list with local backup:
    /// - Removes entries explicitly deleted from Web UI (was in `known_server_hashes`, now gone).
    /// - Returns magnets that should be auto-restored if server lost its DB on startup.
    pub fn reconcile_with_server(&mut self, live: &[TorrentItem]) -> Vec<SavedTorrentRecord> {
        let live_hashes: HashSet<String> = live
            .iter()
            .map(|t| t.hash.trim().to_ascii_lowercase())
            .collect();

        let mut to_restore = Vec::new();
        let first_sync = self.known_server_hashes.is_empty();

        if first_sync {
            for (hash, rec) in &self.records {
                if !live_hashes.contains(hash) {
                    to_restore.push(rec.clone());
                }
            }
        } else {
            // If a previously seen torrent disappeared while server stayed live, sync Web UI deletion.
            let vanished: Vec<String> = self
                .known_server_hashes
                .difference(&live_hashes)
                .cloned()
                .collect();
            for h in vanished {
                self.records.remove(&h);
            }
        }

        // Upsert any newly added torrents from Web UI into local backup.
        for t in live {
            let key = t.hash.trim().to_ascii_lowercase();
            self.records.entry(key.clone()).or_insert_with(|| SavedTorrentRecord {
                hash: key,
                title: t.title.clone(),
                magnet: build_magnet_with_trackers(&t.hash, &t.title),
                tracker: t.tracker.clone(),
                added_at: t.added_at,
                torrent_file: None,
            });
        }

        self.known_server_hashes = live_hashes;
        to_restore
    }

    pub fn export_to_json(&self, exports_dir: &Path) -> Result<PathBuf, String> {
        fs::create_dir_all(exports_dir)
            .map_err(|e| format!("Cannot create Exports dir: {e}"))?;
        let stamp = Utc::now().format("%Y%m%d_%H%M%S");
        let dest = exports_dir.join(format!("torrents_export_{stamp}.json"));
        let list: Vec<&SavedTorrentRecord> = self.records.values().collect();
        let json = serde_json::to_string_pretty(&list)
            .map_err(|e| format!("Export serialize failed: {e}"))?;
        write_atomic(&dest, &json)?;
        Ok(dest)
    }

    pub fn parse_import_json(path: &Path) -> Result<Vec<SavedTorrentRecord>, String> {
        let raw = fs::read_to_string(path).map_err(|e| format!("Cannot read import file: {e}"))?;
        if let Ok(list) = serde_json::from_str::<Vec<SavedTorrentRecord>>(&raw) {
            return Ok(list);
        }
        if let Ok(map) = serde_json::from_str::<BTreeMap<String, SavedTorrentRecord>>(&raw) {
            return Ok(map.into_values().collect());
        }
        Err("Unsupported JSON export format".to_string())
    }
}

fn write_atomic(target: &Path, content: &str) -> Result<(), String> {
    let tmp = target.with_extension("json.tmp");
    fs::write(&tmp, content.as_bytes()).map_err(|e| format!("Write temp failed: {e}"))?;
    if fs::rename(&tmp, target).is_err() {
        let _ = fs::remove_file(target);
        fs::rename(&tmp, target).map_err(|e| format!("Atomic rename failed: {e}"))?;
    }
    Ok(())
}
