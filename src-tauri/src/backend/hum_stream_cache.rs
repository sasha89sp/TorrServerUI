//! In-memory TTL cache + single-flight deduplication for Hum and MusicDeck stream resolution.
//! Prevents duplicate concurrent `yt-dlp` / HTTP probes when clicking rapidly or preloading.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tokio::sync::watch;

use crate::backend::hum_types::HumStreamResult;

const STREAM_CACHE_TTL: Duration = Duration::from_secs(10 * 60);

struct CacheEntry<T> {
    value: T,
    expires_at: Instant,
}

static HUM_CACHE: OnceLock<Mutex<HashMap<String, CacheEntry<HumStreamResult>>>> = OnceLock::new();
static HUM_LAST_OUTCOME: OnceLock<Mutex<HashMap<String, CacheEntry<Result<HumStreamResult, String>>>>> = OnceLock::new();
static HUM_INFLIGHT: OnceLock<Mutex<HashMap<String, watch::Receiver<bool>>>> = OnceLock::new();

static MUSIC_CACHE: OnceLock<Mutex<HashMap<String, CacheEntry<String>>>> = OnceLock::new();
static MUSIC_INFLIGHT: OnceLock<Mutex<HashMap<String, watch::Receiver<bool>>>> = OnceLock::new();

pub fn put_last_hum_outcome(video_id: &str, outcome: Result<HumStreamResult, String>) {
    let map = HUM_LAST_OUTCOME.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = map.lock() {
        guard.insert(
            video_id.to_string(),
            CacheEntry {
                value: outcome,
                expires_at: Instant::now() + Duration::from_secs(12),
            },
        );
    }
}

pub fn get_last_hum_outcome(video_id: &str) -> Option<Result<HumStreamResult, String>> {
    let map = HUM_LAST_OUTCOME.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().ok()?;
    let now = Instant::now();
    guard.retain(|_, v| v.expires_at > now);
    guard.get(video_id).map(|e| e.value.clone())
}

struct InflightGuard {
    map: &'static OnceLock<Mutex<HashMap<String, watch::Receiver<bool>>>>,
    key: String,
    tx: Arc<watch::Sender<bool>>,
    active: bool,
}

impl Drop for InflightGuard {
    fn drop(&mut self) {
        if self.active {
            if let Ok(mut g) = self.map.get_or_init(|| Mutex::new(HashMap::new())).lock() {
                g.remove(&self.key);
            }
            let _ = self.tx.send(true);
        }
    }
}

pub fn get_cached_hum_stream(video_id: &str) -> Option<HumStreamResult> {
    let map = HUM_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().ok()?;
    let now = Instant::now();
    guard.retain(|_, v| v.expires_at > now);
    guard.get(video_id).map(|e| e.value.clone())
}

pub fn put_cached_hum_stream(video_id: &str, result: &HumStreamResult) {
    // Do not cache degraded IOS fallback streams that may throttle at 1 MiB.
    if result.client_used.starts_with("IOS") {
        return;
    }
    let map = HUM_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = map.lock() {
        guard.insert(
            video_id.to_string(),
            CacheEntry {
                value: result.clone(),
                expires_at: Instant::now() + STREAM_CACHE_TTL,
            },
        );
    }
}

/// Acquires single-flight leadership for `video_id`. Returns `None` if caller waited for an in-flight
/// resolve (and should re-check `get_cached_hum_stream`), or `Some(guard)` if caller is the leader.
pub async fn begin_hum_inflight(video_id: &str) -> Option<impl Drop> {
    let (wait_rx, leader_tx) = {
        let mut guard = HUM_INFLIGHT
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.get(video_id) {
            (Some(existing.clone()), None)
        } else {
            let (tx, rx) = watch::channel(false);
            guard.insert(video_id.to_string(), rx);
            (None, Some(Arc::new(tx)))
        }
    };
    if let Some(mut rx) = wait_rx {
        let _ = rx.wait_for(|&done| done).await;
        return None;
    }
    Some(InflightGuard {
        map: &HUM_INFLIGHT,
        key: video_id.to_string(),
        tx: leader_tx?,
        active: true,
    })
}

pub fn get_cached_music_url(key: &str) -> Option<String> {
    let map = MUSIC_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().ok()?;
    let now = Instant::now();
    guard.retain(|_, v| v.expires_at > now);
    guard.get(key).map(|e| e.value.clone())
}

pub fn put_cached_music_url(key: &str, resolved_url: &str) {
    let map = MUSIC_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = map.lock() {
        guard.insert(
            key.to_string(),
            CacheEntry {
                value: resolved_url.to_string(),
                expires_at: Instant::now() + STREAM_CACHE_TTL,
            },
        );
    }
}

pub async fn begin_music_inflight(key: &str) -> Option<impl Drop> {
    let (wait_rx, leader_tx) = {
        let mut guard = MUSIC_INFLIGHT
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.get(key) {
            (Some(existing.clone()), None)
        } else {
            let (tx, rx) = watch::channel(false);
            guard.insert(key.to_string(), rx);
            (None, Some(Arc::new(tx)))
        }
    };
    if let Some(mut rx) = wait_rx {
        let _ = rx.wait_for(|&done| done).await;
        return None;
    }
    Some(InflightGuard {
        map: &MUSIC_INFLIGHT,
        key: key.to_string(),
        tx: leader_tx?,
        active: true,
    })
}

/// Normalizes noisy `yt-dlp` stderr into a short single-line message and flags YouTube bot-checks.
/// Returns `(concise_message, is_bot_check)`.
pub fn summarize_ytdlp_error(stderr: &str) -> (String, bool) {
    let raw = stderr.trim();
    if raw.is_empty() {
        return ("пустой ответ yt-dlp".to_string(), false);
    }
    let low = raw.to_ascii_lowercase();
    if low.contains("not a bot")
        || low.contains("sign in to confirm")
        || low.contains("confirm you")
        || low.contains("http error 429")
        || low.contains("too many requests")
    {
        return (
            "YouTube запросил проверку на бота (IP прокси/сети помечен)".to_string(),
            true,
        );
    }
    if low.contains("timed out") || low.contains("timeout") {
        return ("таймаут соединения yt-dlp".to_string(), false);
    }
    let picked = raw
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("ошибка yt-dlp");
    let stripped = picked
        .split(" See  http")
        .next()
        .unwrap_or(picked)
        .split(" See http")
        .next()
        .unwrap_or(picked)
        .split(" Also see http")
        .next()
        .unwrap_or(picked)
        .trim();
    let short: String = stripped.chars().take(160).collect();
    let msg = if short.is_empty() { "ошибка yt-dlp".to_string() } else { short };
    (msg, false)
}

