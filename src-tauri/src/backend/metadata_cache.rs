//! Metadata cache maintenance & MatriX poster sync helpers (split from `metadata_cascade.rs`).

use std::fs;
use std::path::Path;
use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

use crate::backend::metadata_cascade::ResolvedMetadata;

/// Removes an in-flight dedup entry and wakes all waiters without lost-wakeup races,
/// even if the leader task finishes, panics, or is aborted before waiters await.
pub(crate) struct InflightNotifyGuard<'a> {
    pub active: bool,
    pub map: &'a Mutex<HashMap<String, watch::Receiver<bool>>>,
    pub key: String,
    pub tx: Arc<watch::Sender<bool>>,
}

impl Drop for InflightNotifyGuard<'_> {
    fn drop(&mut self) {
        if self.active {
            if let Ok(mut guard) = self.map.lock() {
                guard.remove(&self.key);
            }
            let _ = self.tx.send(true);
        }
    }
}

pub const CACHE_TTL_SECS: i64 = 14 * 86_400;

static META_CACHE_TTL_DAYS: AtomicU16 = AtomicU16::new(14);
static META_CACHE_TTL_INIT: AtomicBool = AtomicBool::new(false);

pub fn set_meta_cache_ttl_days(days: u16) {
    META_CACHE_TTL_DAYS.store(days.min(365), Ordering::Release);
    META_CACHE_TTL_INIT.store(true, Ordering::Release);
}

pub fn effective_meta_ttl_days(userdata_dir: &Path) -> u16 {
    if !META_CACHE_TTL_INIT.load(Ordering::Acquire) {
        let cfg = crate::backend::metadata::load_tauri_metadata_settings(userdata_dir);
        return cfg.meta_cache_ttl_days.min(365);
    }
    META_CACHE_TTL_DAYS.load(Ordering::Acquire).min(365)
}

pub fn effective_cache_ttl_secs(userdata_dir: &Path) -> i64 {
    i64::from(effective_meta_ttl_days(userdata_dir)) * 86_400
}

static SYNCED_MATRIX_POSTERS: std::sync::OnceLock<Mutex<HashMap<String, String>>> = std::sync::OnceLock::new();

/// Returns `true` only if `(infohash, poster_url)` has not already been pushed to MatriX in this session.
pub fn should_sync_poster_to_matrix(infohash: &str, poster_url: &str) -> bool {
    let hash = infohash.trim().to_ascii_lowercase();
    let poster = poster_url.trim();
    if hash.len() < 32 || !poster.starts_with("http") {
        return false;
    }
    let map = SYNCED_MATRIX_POSTERS.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut guard) = map.lock() else { return false; };
    if guard.get(&hash).map(String::as_str) == Some(poster) {
        return false;
    }
    if guard.len() > 2_000 {
        guard.clear();
    }
    guard.insert(hash, poster.to_string());
    true
}

/// Best-effort push of a resolved poster URL back into TorrServer MatriX so Lampa/Smart TV see it.
pub async fn sync_poster_to_matrix(
    http: &Client,
    matrix_url: &str,
    infohash: &str,
    poster_url: &str,
    title: &str,
) {
    let hash = infohash.trim();
    let poster = poster_url.trim();
    if hash.len() < 32 || !poster.starts_with("http") {
        return;
    }
    let endpoint = format!("{}/torrents", matrix_url.trim_end_matches('/'));
    let _ = http
        .post(&endpoint)
        .json(&serde_json::json!({
            "action": "set",
            "hash": hash,
            "title": title.trim(),
            "poster": poster,
        }))
        .timeout(Duration::from_secs(4))
        .send()
        .await;
}

/// Rewrites heavy poster CDN URLs into compact thumbnail variants when `compact_posters_only` is enabled.
pub fn compact_poster_url(url: &str) -> String {
    let u = url.trim();
    if u.contains("st.kp.yandex.net/images/film_big/") {
        return u.replace("/film_big/", "/film_iphone/iphone360_");
    }
    if u.contains("mzstatic.com/") {
        for big in ["1200x1200bb", "1000x1000bb", "600x600bb", "600x900bb"] {
            if u.contains(big) {
                return u.replace(big, "200x300bb");
            }
        }
    }
    if u.contains("media-amazon.com/images/") && u.contains("._V1_.") {
        return u.replace("._V1_.", "._V1_UX220_.");
    }
    u.to_string()
}

/// Removes expired cache entries and any standalone frame/image dumps inside `UserData/cache/posters`.
pub fn prune_cache_frames(userdata_dir: &Path) -> Result<(usize, u64), String> {
    let dir = userdata_dir.join("cache").join("posters");
    if !dir.exists() {
        return Ok((0, 0));
    }
    let now = Utc::now().timestamp();
    let mut removed = 0usize;
    let mut freed = 0u64;
    let rd = fs::read_dir(&dir).map_err(|e| format!("Read cache dir failed: {e}"))?;
    let ttl_secs = effective_cache_ttl_secs(userdata_dir);
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let should_remove = if ext == "json" {
            if ttl_secs <= 0 {
                true
            } else {
                fs::read_to_string(&p)
                    .ok()
                    .and_then(|s| serde_json::from_str::<ResolvedMetadata>(&s).ok())
                    .map(|m| now - m.fetched_at > ttl_secs)
                    .unwrap_or(true)
            }
        } else {
            matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "tmp")
        };
        if should_remove {
            let sz = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if fs::remove_file(&p).is_ok() {
                removed += 1;
                freed = freed.saturating_add(sz);
            }
        }
    }
    Ok((removed, freed))
}
