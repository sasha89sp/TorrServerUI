use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use torrserver_core::{build_magnet_with_trackers, normalize_magnet_or_hash, TorrentItem};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedTorrentRecord {
    pub hash: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub magnet: String,
    #[serde(default)]
    pub tracker: String,
    #[serde(default)]
    pub added_at: i64,
    #[serde(default)]
    pub torrent_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poster: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub size_bytes: u64,
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TorrentsBackupStore {
    pub records: BTreeMap<String, SavedTorrentRecord>,
    #[serde(skip)]
    known_server_hashes: HashSet<String>,
    #[serde(skip)]
    pending_restore_hashes: HashSet<String>,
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
            pending_restore_hashes: HashSet::new(),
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

        let meta: BTreeMap<&str, Value> = self
            .records
            .iter()
            .map(|(h, r)| {
                (
                    h.as_str(),
                    serde_json::json!({
                        "title": r.title,
                        "tracker": r.tracker,
                        "added_at": r.added_at,
                        "poster": r.poster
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
        self.record_added_full(hash, title, magnet, tracker, torrent_file, None, 0);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_added_full(
        &mut self,
        hash: &str,
        title: &str,
        magnet: &str,
        tracker: &str,
        torrent_file: Option<String>,
        poster: Option<String>,
        size_bytes: u64,
    ) {
        let key = hash.trim().to_ascii_lowercase();
        if key.is_empty() {
            return;
        }
        self.pending_restore_hashes.remove(&key);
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
                poster,
                size_bytes,
            },
        );
    }

    /// Stores a locally imported torrent without marking it as seen on server yet,
    /// so `reconcile_with_server` will auto-upload it once TorrServer comes online.
    pub fn record_offline_import(&mut self, mut rec: SavedTorrentRecord) {
        let key = rec.hash.trim().to_ascii_lowercase();
        if key.is_empty() {
            return;
        }
        rec.hash = key.clone();
        if rec.added_at <= 0 {
            rec.added_at = Utc::now().timestamp();
        }
        if !self.known_server_hashes.contains(&key) {
            self.pending_restore_hashes.insert(key.clone());
        }
        self.records.insert(key, rec);
    }

    pub fn remove_local(&mut self, hash: &str, torrents_dir: &Path, read_only: bool) {
        let key = hash.trim().to_ascii_lowercase();
        self.known_server_hashes.remove(&key);
        self.pending_restore_hashes.remove(&key);
        if let Some(rec) = self.records.remove(&key) {
            if !read_only {
                if let Some(fname) = rec.torrent_file {
                    let _ = fs::remove_file(torrents_dir.join(fname));
                }
            }
        }
    }

    /// Synchronizes live server list with local backup:
    /// - Restores all backup entries on first sync + any pending offline imports.
    /// - Removes entries explicitly deleted from Web UI (was in `known_server_hashes`, now gone).
    pub fn reconcile_with_server(&mut self, live: &[TorrentItem]) -> Vec<SavedTorrentRecord> {
        let live_hashes: HashSet<String> = live
            .iter()
            .map(|t| t.hash.trim().to_ascii_lowercase())
            .collect();

        let mut to_restore = Vec::new();
        let mut restore_seen = HashSet::new();
        let first_sync = self.known_server_hashes.is_empty();

        if first_sync {
            for (hash, rec) in &self.records {
                if !live_hashes.contains(hash) && restore_seen.insert(hash.clone()) {
                    to_restore.push(rec.clone());
                }
            }
        } else {
            let pending: Vec<String> = self.pending_restore_hashes.iter().cloned().collect();
            for h in pending {
                if live_hashes.contains(&h) {
                    self.pending_restore_hashes.remove(&h);
                } else if let Some(rec) = self.records.get(&h) {
                    if restore_seen.insert(h.clone()) {
                        to_restore.push(rec.clone());
                    }
                    self.pending_restore_hashes.remove(&h);
                }
            }

            if live.is_empty() && self.known_server_hashes.len() >= 3 {
                for (hash, rec) in &self.records {
                    if restore_seen.insert(hash.clone()) {
                        to_restore.push(rec.clone());
                    }
                }
            } else {
                let vanished: Vec<String> = self
                    .known_server_hashes
                    .difference(&live_hashes)
                    .filter(|h| !self.pending_restore_hashes.contains(*h))
                    .cloned()
                    .collect();
                for h in vanished {
                    self.records.remove(&h);
                }
            }
        }

        for t in live {
            let key = t.hash.trim().to_ascii_lowercase();
            self.pending_restore_hashes.remove(&key);
            self.records
                .entry(key.clone())
                .and_modify(|existing| {
                    if existing.title.is_empty() || existing.title == existing.hash {
                        existing.title = t.title.clone();
                    }
                    if t.size_bytes > 0 {
                        existing.size_bytes = t.size_bytes;
                    }
                })
                .or_insert_with(|| SavedTorrentRecord {
                    hash: key,
                    title: t.title.clone(),
                    magnet: build_magnet_with_trackers(&t.hash, &t.title),
                    tracker: t.tracker.clone(),
                    added_at: t.added_at,
                    torrent_file: None,
                    poster: None,
                    size_bytes: t.size_bytes,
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
        Self::parse_import_str(&raw)
    }

    pub fn parse_import_str(raw: &str) -> Result<Vec<SavedTorrentRecord>, String> {
        let cleaned = raw.trim_start_matches('\u{feff}').trim();
        let root: Value =
            serde_json::from_str(cleaned).map_err(|e| format!("Invalid JSON syntax: {e}"))?;

        let now = Utc::now().timestamp();
        let mut parsed = Vec::new();

        match &root {
            Value::Array(arr) => {
                for item in arr {
                    if let Some(rec) = parse_value_record(item, None, now) {
                        parsed.push(rec);
                    }
                }
            }
            Value::Object(map) => {
                let mut found_wrapper = false;
                for wrapper_key in ["torrents", "items", "records", "links"] {
                    if let Some(Value::Array(arr)) = map.get(wrapper_key) {
                        found_wrapper = true;
                        for item in arr {
                            if let Some(rec) = parse_value_record(item, None, now) {
                                parsed.push(rec);
                            }
                        }
                        break;
                    }
                }
                if !found_wrapper {
                    if let Some(single) = parse_value_record(&root, None, now) {
                        parsed.push(single);
                    } else {
                        for (k, v) in map {
                            if let Some(rec) = parse_value_record(v, Some(k.as_str()), now) {
                                parsed.push(rec);
                            }
                        }
                    }
                }
            }
            _ => return Err("Unsupported JSON export format".to_string()),
        }

        let mut seen = HashSet::new();
        let mut unique = Vec::with_capacity(parsed.len());
        for rec in parsed {
            if seen.insert(rec.hash.clone()) {
                unique.push(rec);
            }
        }

        if unique.is_empty() {
            return Err("No valid torrents found in JSON file".to_string());
        }
        Ok(unique)
    }
}

fn parse_value_record(val: &Value, key_hint: Option<&str>, now: i64) -> Option<SavedTorrentRecord> {
    if let Some(s) = val.as_str() {
        let magnet = normalize_magnet_or_hash(s)?;
        let hash = extract_btih_hash(&magnet).or_else(|| key_hint.and_then(clean_hash))?;
        return Some(SavedTorrentRecord {
            title: hash.clone(),
            hash,
            magnet,
            tracker: "Import".to_string(),
            added_at: now,
            torrent_file: None,
            poster: None,
            size_bytes: 0,
        });
    }

    let obj = val.as_object()?;
    let raw_magnet = obj
        .get("magnet")
        .or_else(|| obj.get("link"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let raw_hash = obj
        .get("hash")
        .and_then(Value::as_str)
        .and_then(clean_hash)
        .or_else(|| raw_magnet.and_then(extract_btih_hash))
        .or_else(|| key_hint.and_then(clean_hash))?;

    let title = obj
        .get("title")
        .or_else(|| obj.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| raw_hash.clone());

    let magnet = raw_magnet
        .and_then(|m| normalize_magnet_or_hash(m).or_else(|| Some(m.to_string())))
        .unwrap_or_else(|| build_magnet_with_trackers(&raw_hash, &title));

    let data_str = obj.get("data").and_then(Value::as_str).unwrap_or("");
    let tracker = obj
        .get("tracker")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| {
            if !data_str.is_empty() && data_str.chars().all(|c| c.is_ascii_digit()) {
                "RuTor".to_string()
            } else {
                "Import".to_string()
            }
        });

    let added_at = obj
        .get("added_at")
        .or_else(|| obj.get("timestamp"))
        .and_then(Value::as_i64)
        .filter(|&v| v > 0)
        .unwrap_or(now);

    let torrent_file = obj
        .get("torrent_file")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let poster = obj
        .get("poster")
        .and_then(Value::as_str)
        .and_then(normalize_poster_url);

    let size_bytes = obj
        .get("size_bytes")
        .or_else(|| obj.get("torrent_size"))
        .and_then(Value::as_u64)
        .unwrap_or_else(|| extract_size_from_data(data_str));

    Some(SavedTorrentRecord {
        hash: raw_hash,
        title,
        magnet,
        tracker,
        added_at,
        torrent_file,
        poster,
        size_bytes,
    })
}

fn clean_hash(raw: &str) -> Option<String> {
    let t = raw.trim().to_ascii_lowercase();
    let valid_hex = t.len() == 40 && t.chars().all(|c| c.is_ascii_hexdigit());
    let valid_b32 = t.len() == 32 && t.chars().all(|c| c.is_ascii_alphanumeric());
    if valid_hex || valid_b32 { Some(t) } else { None }
}

fn extract_btih_hash(magnet: &str) -> Option<String> {
    let lower = magnet.to_ascii_lowercase();
    let idx = lower.find("urn:btih:")?;
    let token = lower[idx + 9..].split('&').next().unwrap_or("").trim();
    clean_hash(token)
}

fn normalize_poster_url(raw: &str) -> Option<String> {
    let t = raw.trim();
    let lower = t.to_ascii_lowercase();
    if t.is_empty()
        || t.len() > 2048
        || !(lower.starts_with("http://") || lower.starts_with("https://"))
        || lower.contains("no-poster")
    {
        return None;
    }
    Some(t.to_string())
}

fn extract_size_from_data(data_str: &str) -> u64 {
    let trimmed = data_str.trim();
    if !trimmed.starts_with('{') {
        return 0;
    }
    serde_json::from_str::<Value>(trimmed)
        .ok()
        .and_then(|v| v.get("TorrServer")?.get("Files")?.as_array().cloned())
        .map(|files| files.iter().filter_map(|f| f.get("length").and_then(Value::as_u64)).sum())
        .unwrap_or(0)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_torrserver_backup_array_with_poster_and_data() {
        let sample = "\u{feff}[{\"hash\":\"6b846b4360fde3f6047d729e85d60901f1a32acb\",\"title\":\"Праздники [S00-03]\",\"poster\":\"http://tsrvwc.ru/no-poster.jpg\",\"data\":\"1022220\",\"magnet\":\"magnet:?xt=urn:btih:6b846b4360fde3f6047d729e85d60901f1a32acb\"},{\"hash\":\"7ab157c11ea810af987aa36ed54a410dd6ee393a\",\"title\":\"Праздники [S02]\",\"poster\":\"https://i7.imageban.ru/out/poster.jpg\",\"data\":\"{\\\"TorrServer\\\":{\\\"Files\\\":[{\\\"length\\\":1000},{\\\"length\\\":2500}]}}\",\"magnet\":\"magnet:?xt=urn:btih:7ab157c11ea810af987aa36ed54a410dd6ee393a\"}]";
        let list = TorrentsBackupStore::parse_import_str(sample).expect("parse array");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].tracker, "RuTor");
        assert!(list[0].poster.is_none());
        assert_eq!(list[1].poster.as_deref(), Some("https://i7.imageban.ru/out/poster.jpg"));
        assert_eq!(list[1].size_bytes, 3500);
    }

    #[test]
    fn parses_playlist_wrapper_and_map_formats() {
        let pl = r#"{"name":"Мой","torrents":[{"hash":"a94a8fe5ccb19ba61c4c0873d391e987982fbbd3","title":"Test"}]}"#;
        let list = TorrentsBackupStore::parse_import_str(pl).expect("parse wrapper");
        assert_eq!(list.len(), 1);
        assert!(list[0].magnet.contains("a94a8fe5ccb19ba61c4c0873d391e987982fbbd3"));
        let mp = r#"{"a94a8fe5ccb19ba61c4c0873d391e987982fbbd3":"magnet:?xt=urn:btih:a94a8fe5ccb19ba61c4c0873d391e987982fbbd3"}"#;
        assert_eq!(TorrentsBackupStore::parse_import_str(mp).expect("parse map").len(), 1);
    }
}
