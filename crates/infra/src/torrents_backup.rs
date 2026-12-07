use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use torrserver_core::{
    build_magnet_with_trackers, detect_is_series, parse_quality_tags, TorrentItem, TorrentStatus,
};

use crate::torrents_import_parser::parse_import_json_str;

const MAX_RESTORE_PER_TICK: usize = 4;
const MAX_RESTORE_ATTEMPTS: u8 = 2;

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
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub seeds: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub peers: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic_url: Option<String>,
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TorrentsBackupStore {
    pub records: BTreeMap<String, SavedTorrentRecord>,
    #[serde(skip)]
    restore_attempts: HashMap<String, u8>,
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
            restore_attempts: HashMap::new(),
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
                        "poster": r.poster,
                        "seeds": r.seeds,
                        "peers": r.peers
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
        self.record_added_full(hash, title, magnet, tracker, torrent_file, None, 0, 0, 0);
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
        seeds: u32,
        peers: u32,
    ) {
        let key = hash.trim().to_ascii_lowercase();
        if key.is_empty() {
            return;
        }
        self.restore_attempts.remove(&key);
        let prev = self.records.get(&key);
        let kept_seeds = if seeds > 0 { seeds } else { prev.map(|p| p.seeds).unwrap_or(0) };
        let kept_peers = if peers > 0 { peers } else { prev.map(|p| p.peers).unwrap_or(0) };
        let kept_size = if size_bytes > 0 {
            size_bytes
        } else {
            prev.map(|p| p.size_bytes).unwrap_or(0)
        };
        let kept_poster = poster.or_else(|| prev.and_then(|p| p.poster.clone()));
        let kept_topic_url = prev.and_then(|p| p.topic_url.clone());

        self.records.insert(
            key.clone(),
            SavedTorrentRecord {
                hash: key,
                title: title.to_string(),
                magnet: magnet.to_string(),
                tracker: tracker.to_string(),
                added_at: Utc::now().timestamp(),
                torrent_file,
                poster: kept_poster,
                size_bytes: kept_size,
                seeds: kept_seeds,
                peers: kept_peers,
                topic_url: kept_topic_url,
            },
        );
    }

    /// Stores a locally imported torrent so it remains immediately visible and is gently
    /// synced to MatriX without ever vanishing if MatriX is slow or offline.
    pub fn record_offline_import(&mut self, mut rec: SavedTorrentRecord) {
        let key = rec.hash.trim().to_ascii_lowercase();
        if key.is_empty() {
            return;
        }
        rec.hash = key.clone();
        if rec.added_at <= 0 {
            rec.added_at = Utc::now().timestamp();
        }
        if let Some(prev) = self.records.get(&key) {
            if rec.seeds == 0 {
                rec.seeds = prev.seeds;
            }
            if rec.peers == 0 {
                rec.peers = prev.peers;
            }
            if rec.size_bytes == 0 {
                rec.size_bytes = prev.size_bytes;
            }
            if rec.poster.is_none() {
                rec.poster = prev.poster.clone();
            }
            if rec.topic_url.is_none() {
                rec.topic_url = prev.topic_url.clone();
            }
        }
        self.restore_attempts.remove(&key);
        self.records.insert(key, rec);
    }

    pub fn update_swarm_stats(&mut self, hash: &str, seeds: u32, peers: u32) -> bool {
        let key = hash.trim().to_ascii_lowercase();
        if let Some(rec) = self.records.get_mut(&key) {
            if (seeds > 0 || peers > 0) && (rec.seeds != seeds || rec.peers != peers) {
                rec.seeds = seeds;
                rec.peers = peers;
                return true;
            }
        }
        false
    }

    pub fn update_poster(&mut self, hash: &str, poster_url: &str) -> bool {
        let key = hash.trim().to_ascii_lowercase();
        let trimmed = poster_url.trim();
        if trimmed.is_empty() || !torrserver_core::is_valid_poster_url(trimmed) {
            return false;
        }
        if let Some(rec) = self.records.get_mut(&key) {
            if rec.poster.as_deref() != Some(trimmed) {
                rec.poster = Some(trimmed.to_string());
                return true;
            }
        }
        false
    }

    pub fn update_topic_url(&mut self, hash: &str, url: &str) -> bool {
        let key = hash.trim().to_ascii_lowercase();
        let trimmed = url.trim();
        if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
            return false;
        }
        if let Some(rec) = self.records.get_mut(&key) {
            if rec.topic_url.as_deref() != Some(trimmed) {
                rec.topic_url = Some(trimmed.to_string());
                return true;
            }
        }
        false
    }

    pub fn remove_local(&mut self, hash: &str, torrents_dir: &Path, read_only: bool) {
        let key = hash.trim().to_ascii_lowercase();
        self.restore_attempts.remove(&key);
        if let Some(rec) = self.records.remove(&key) {
            if !read_only {
                if let Some(fname) = rec.torrent_file {
                    let _ = fs::remove_file(torrents_dir.join(fname));
                }
            }
        }
    }

    /// Reconciles MatriX live torrents with the local backup without EVER auto-deleting
    /// saved/imported user torrents. Returns a bounded batch (max 4 per tick) of missing
    /// torrents to register gently in MatriX.
    pub fn reconcile_with_server(&mut self, live: &[TorrentItem]) -> Vec<SavedTorrentRecord> {
        let live_hashes: HashSet<String> = live
            .iter()
            .map(|t| t.hash.trim().to_ascii_lowercase())
            .collect();

        for t in live {
            let key = t.hash.trim().to_ascii_lowercase();
            self.restore_attempts.remove(&key);
            self.records
                .entry(key.clone())
                .and_modify(|existing| {
                    if existing.title.is_empty() || existing.title == existing.hash {
                        existing.title = t.title.clone();
                    }
                    if t.size_bytes > 0 {
                        existing.size_bytes = t.size_bytes;
                    }
                    if existing.seeds == 0 || t.seeds > existing.seeds {
                        existing.seeds = t.seeds;
                    }
                    if existing.peers == 0 || t.peers > existing.peers {
                        existing.peers = t.peers;
                    }
                    if existing.added_at <= 0 && t.added_at > 0 { existing.added_at = t.added_at; }
                })
                .or_insert_with(|| SavedTorrentRecord {
                    hash: key,
                    title: t.title.clone(),
                    magnet: build_magnet_with_trackers(&t.hash, &t.title),
                    tracker: t.tracker.clone(),
                    added_at: if t.added_at > 0 { t.added_at } else { Utc::now().timestamp() },
                    torrent_file: None,
                    poster: None,
                    size_bytes: t.size_bytes,
                    seeds: t.seeds,
                    peers: t.peers,
                    topic_url: None,
                });
        }

        let mut missing: Vec<SavedTorrentRecord> = self.records.iter()
            .filter(|(h, _)| !live_hashes.contains(*h))
            .filter(|(h, _)| *self.restore_attempts.get(*h).unwrap_or(&0) < MAX_RESTORE_ATTEMPTS)
            .map(|(_, r)| r.clone()).collect();
        missing.sort_by_key(|r| r.added_at);
        missing.truncate(MAX_RESTORE_PER_TICK);
        for rec in &missing { *self.restore_attempts.entry(rec.hash.clone()).or_insert(0) += 1; }
        missing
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
        parse_import_json_str(raw)
    }
}

/// Merges live MatriX torrents with `TorrentsBackupStore` records so:
/// 1. Idle MatriX torrents keep their saved tracker, size, and last known/scraped seeds & peers.
/// 2. Imported/saved torrents missing from MatriX remain visible in playlists and auto-register on Play.
pub fn merge_live_with_backup(
    live: &[TorrentItem],
    records: &BTreeMap<String, SavedTorrentRecord>,
) -> Vec<TorrentItem> {
    let mut merged = Vec::with_capacity(live.len().max(records.len()));
    let mut seen = HashSet::with_capacity(live.len() + records.len());

    for item in live {
        let key = item.hash.trim().to_ascii_lowercase();
        seen.insert(key.clone());
        let mut enriched = item.clone();
        if let Some(rec) = records.get(&key) {
            if (enriched.tracker.is_empty() || enriched.tracker == "TorrServer")
                && !rec.tracker.is_empty()
                && rec.tracker != "TorrServer"
            {
                enriched.tracker = rec.tracker.clone();
            }
            if enriched.size_bytes == 0 && rec.size_bytes > 0 {
                enriched.size_bytes = rec.size_bytes;
            }
            if rec.seeds > enriched.seeds {
                enriched.seeds = rec.seeds;
            }
            if rec.peers > enriched.peers {
                enriched.peers = rec.peers;
            }
            if rec.added_at > 0 {
                enriched.added_at = rec.added_at;
            }
        }
        merged.push(enriched);
    }

    for (key, rec) in records {
        if seen.contains(key) {
            continue;
        }
        merged.push(TorrentItem {
            hash: rec.hash.clone(),
            title: if rec.title.is_empty() {
                rec.hash.clone()
            } else {
                rec.title.clone()
            },
            tracker: if rec.tracker.is_empty() {
                "Библиотека".to_string()
            } else {
                rec.tracker.clone()
            },
            is_series: detect_is_series(&rec.title, 0),
            size_bytes: rec.size_bytes,
            down_speed_bps: 0,
            up_speed_bps: 0,
            seeds: rec.seeds,
            peers: rec.peers,
            cache_bytes: 0,
            preload_pct: 0,
            status: TorrentStatus::Paused,
            added_at: rec.added_at,
            tags: parse_quality_tags(&rec.title),
        });
    }

    merged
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

    #[test]
    fn merge_keeps_backup_items_and_enriches_idle_seeds() {
        let mut store = TorrentsBackupStore::default();
        store.record_added_full(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "Live Idle Movie",
            "magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "RuTor",
            None,
            None,
            5_000_000_000,
            120,
            140,
        );
        store.record_added_full(
            "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            "Imported Offline Movie",
            "magnet:?xt=urn:btih:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            "Import",
            None,
            None,
            2_000_000_000,
            35,
            40,
        );
        let live = vec![TorrentItem {
            hash: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            title: "Live Idle Movie".into(),
            tracker: "TorrServer".into(),
            is_series: false,
            size_bytes: 0,
            down_speed_bps: 0,
            up_speed_bps: 0,
            seeds: 0,
            peers: 0,
            cache_bytes: 0,
            preload_pct: 0,
            status: TorrentStatus::Paused,
            added_at: 100,
            tags: vec![],
        }];
        let merged = merge_live_with_backup(&live, &store.records);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].seeds, 120);
        assert_eq!(merged[0].tracker, "RuTor");
        assert_eq!(merged[1].title, "Imported Offline Movie");
        assert_eq!(merged[1].seeds, 35);
    }
}
