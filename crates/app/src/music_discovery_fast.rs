use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::task::JoinSet;
use torrserver_core::{
    build_magnet_with_trackers, extract_infohash_from_magnet, music_query_track_relevance,
    parse_track_metadata, track_dedup_key, EngineSettings, MusicQualityPref, MusicTasteEntry,
    MusicTopPeriod, MusicTrack, SearchResult, TorrentFile,
};
use torrserver_infra::{
    extract_playable_tracks_from_torrent, fetch_similar_artists, fetch_torrent_details,
    find_cover_file_in_torrent, music_charts_yandex::cached_music_chart, AppDatabase,
    TorrServerClient,
};

use crate::viewmodel::AppController;
use crate::vpn_failover::resolve_active_vpn_socks5h;

const SIMILAR_CACHE_KV_KEY: &str = "wave_similar_artists_v1";
const WAVE_FILES_KV_PREFIX: &str = "wave_files:";

/// Returns cached similar artists immediately (0ms delay), triggering a background refresh when stale.
pub fn get_similar_artists_nonblocking(ctrl: &Arc<AppController>) -> Vec<String> {
    let mut mem = ctrl
        .music
        .similar_artists_cache
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    if mem.is_empty() {
        if let Ok(Some(raw)) = ctrl.db.get_kv(SIMILAR_CACHE_KV_KEY) {
            if let Ok(parsed) = serde_json::from_str::<Vec<String>>(&raw) {
                if !parsed.is_empty() {
                    if let Ok(mut g) = ctrl.music.similar_artists_cache.lock() {
                        *g = parsed.clone();
                    }
                    mem = parsed;
                }
            }
        }
    }

    let stale = ctrl
        .music
        .similar_artists_loaded_at
        .lock()
        .ok()
        .and_then(|g| *g)
        .map(|t| t.elapsed() >= Duration::from_secs(600))
        .unwrap_or(true);

    if stale {
        let already_loaded_ts = ctrl
            .music
            .similar_artists_loaded_at
            .lock()
            .ok()
            .and_then(|g| *g)
            .is_some();
        // Stamp timestamp optimistically to prevent parallel duplicate background refreshes.
        if let Ok(mut ts) = ctrl.music.similar_artists_loaded_at.lock() {
            *ts = Some(Instant::now());
        }
        let c = Arc::clone(ctrl);
        ctrl.runtime.spawn(async move {
            let db = c.db.clone();
            let liked = tokio::task::spawn_blocking(move || {
                db.list_liked_artist_names(6).unwrap_or_default()
            })
            .await
            .unwrap_or_default();
            if liked.is_empty() {
                if !already_loaded_ts {
                    if let Ok(mut ts) = c.music.similar_artists_loaded_at.lock() {
                        *ts = None;
                    }
                }
                return;
            }
            let proxy = resolve_active_vpn_socks5h(&c);
            let sim = fetch_similar_artists(&liked, proxy.as_deref()).await;
            if !sim.is_empty() {
                if let Ok(mut cache) = c.music.similar_artists_cache.lock() {
                    *cache = sim.clone();
                }
                if let Ok(json) = serde_json::to_string(&sim) {
                    let db_w = c.db.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        let _ = db_w.set_kv(SIMILAR_CACHE_KV_KEY, &json);
                    })
                    .await;
                }
            }
        });
    }
    mem
}

/// Collects cached chart artists synchronously for Wave discovery variety.
pub fn collect_cached_chart_artists(ctrl: &AppController) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    if let Ok(chart) = ctrl.music.top_chart.lock() {
        for item in chart.iter() {
            let a = item.artist.trim();
            if a.len() >= 2 && seen.insert(a.to_ascii_lowercase()) {
                out.push(a.to_string());
            }
        }
    }
    if out.is_empty() {
        for period in [MusicTopPeriod::Day, MusicTopPeriod::Week, MusicTopPeriod::Month] {
            if let Some(items) = cached_music_chart(period) {
                for item in items {
                    let a = item.artist.trim();
                    if a.len() >= 2 && seen.insert(a.to_ascii_lowercase()) {
                        out.push(a.to_string());
                    }
                }
                if !out.is_empty() {
                    break;
                }
            }
        }
    }
    out.truncate(24);
    out
}

pub fn load_cached_wave_files(db: &AppDatabase, hash: &str) -> Option<Vec<TorrentFile>> {
    let key = format!("{WAVE_FILES_KV_PREFIX}{}", hash.trim().to_ascii_lowercase());
    let raw = db.get_kv(&key).ok()??;
    let files = serde_json::from_str::<Vec<TorrentFile>>(&raw).ok()?;
    if files.is_empty() { None } else { Some(files) }
}

pub fn store_cached_wave_files_async(db: AppDatabase, hash: String, files: Vec<TorrentFile>) {
    if files.is_empty() || hash.trim().is_empty() {
        return;
    }
    tokio::task::spawn_blocking(move || {
        // Cap serialized file list entries to avoid bloating kv_meta on huge discographies.
        let compact: Vec<TorrentFile> = files.into_iter().take(120).collect();
        if let Ok(json) = serde_json::to_string(&compact) {
            if json.len() <= 48_000 {
                let key = format!("{WAVE_FILES_KV_PREFIX}{}", hash.trim().to_ascii_lowercase());
                let _ = db.set_kv(&key, &json);
            }
        }
    });
}

pub struct ProbedWaveCandidate {
    pub hash: String,
    pub torrent_title: String,
    pub magnet: String,
    pub files: Vec<TorrentFile>,
    pub added_to_matrix: bool,
}

/// Resolves a batch of candidate torrents in parallel via `JoinSet` (checking SQLite file cache first),
/// yielding buckets as they resolve (short 3.6s DHT cap per torrent).
pub async fn probe_candidates_parallel(
    ctrl: &Arc<AppController>,
    eng_cfg: &EngineSettings,
    candidates: Vec<(String, SearchResult)>,
    gen: u64,
) -> (JoinSet<Option<ProbedWaveCandidate>>, usize) {
    let mut set = JoinSet::new();
    let total = candidates.len();
    for (hash, cand) in candidates {
        let c = Arc::clone(ctrl);
        let ecfg = eng_cfg.clone();
        set.spawn(async move {
            if c.music.current_generation() != gen {
                return None;
            }
            let enriched_magnet = build_magnet_with_trackers(&hash, &cand.title);
            let db_read = c.db.clone();
            let h_cache = hash.clone();
            if let Ok(Some(cached_files)) =
                tokio::task::spawn_blocking(move || load_cached_wave_files(&db_read, &h_cache))
                    .await
            {
                return Some(ProbedWaveCandidate {
                    hash,
                    torrent_title: cand.title,
                    magnet: enriched_magnet,
                    files: cached_files,
                    added_to_matrix: false,
                });
            }

            let client = c.engine.build_client(&ecfg);
            if client
                .add_magnet(&enriched_magnet, Some(&cand.title), None)
                .await
                .is_err()
            {
                return None;
            }

            for _ in 0..10 {
                if c.music.current_generation() != gen {
                    let _ = client.remove_torrent(&hash).await;
                    return None;
                }
                if let Ok(det) = fetch_torrent_details(&client, &hash).await {
                    if !det.files.is_empty() {
                        store_cached_wave_files_async(c.db.clone(), hash.clone(), det.files.clone());
                        return Some(ProbedWaveCandidate {
                            hash,
                            torrent_title: cand.title,
                            magnet: enriched_magnet,
                            files: det.files,
                            added_to_matrix: true,
                        });
                    }
                }
                tokio::time::sleep(Duration::from_millis(360)).await;
            }
            let _ = client.remove_torrent(&hash).await;
            None
        });
    }
    (set, total)
}

/// Converts a probed torrent's files into ranked, deduplicated wave tracks.
#[allow(clippy::too_many_arguments)]
pub fn build_scored_bucket_tracks(
    client: &TorrServerClient,
    cand: &ProbedWaveCandidate,
    quality_pref: MusicQualityPref,
    tv_mode: bool,
    reason: &str,
    query: &str,
    tastes: &[MusicTasteEntry],
    chart_artists: &[String],
    blocked_ids: &mut HashSet<String>,
    blocked_keys: &mut HashSet<String>,
    seed: u64,
) -> Vec<MusicTrack> {
    let cover_url = find_cover_file_in_torrent(&cand.files)
        .map(|f| client.build_stream_url(&cand.hash, f.id, &f.path))
        .unwrap_or_default();

    let mut tracks: Vec<MusicTrack> = extract_playable_tracks_from_torrent(
        &cand.hash,
        &cand.torrent_title,
        &cand.magnet,
        &cand.files,
        &cover_url,
        quality_pref,
        tv_mode,
        reason,
    )
    .into_iter()
    .filter(|t| {
        !blocked_ids.contains(&t.id)
            && !blocked_keys.contains(&track_dedup_key(&t.artist, &t.title))
    })
    .collect();

    if tracks.is_empty() {
        return tracks;
    }

    // Rotate before scoring so equal-score album tracks don't always play track #1 first.
    let rot = (seed as usize) % tracks.len();
    tracks.rotate_left(rot);

    tracks.sort_by(|a, b| {
        let sa = score_wave_track(a, query, tastes, chart_artists);
        let sb = score_wave_track(b, query, tastes, chart_artists);
        sb.cmp(&sa)
    });

    tracks.truncate(2);
    for t in &tracks {
        blocked_ids.insert(t.id.clone());
        blocked_keys.insert(track_dedup_key(&t.artist, &t.title));
    }
    tracks
}

fn score_wave_track(
    track: &MusicTrack,
    query: &str,
    tastes: &[MusicTasteEntry],
    chart_artists: &[String],
) -> i32 {
    let mut score = 0i32;
    let (_, _, parsed_tags) = parse_track_metadata(&track.file_name, &track.torrent_title);
    let artist_lc = track.artist.trim().to_ascii_lowercase();
    for t in tastes {
        if let Some(a) = t.tag.strip_prefix("artist:") {
            if !artist_lc.is_empty() && a.trim().eq_ignore_ascii_case(&artist_lc) {
                score += (t.weight * 8.0) as i32;
            }
        } else if parsed_tags.iter().any(|pt| pt.eq_ignore_ascii_case(&t.tag)) {
            score += (t.weight * 4.0) as i32;
        }
    }
    if chart_artists
        .iter()
        .any(|ca| !artist_lc.is_empty() && ca.trim().eq_ignore_ascii_case(&artist_lc))
    {
        score += 12;
    }
    let rel = music_query_track_relevance(&track.title, &track.artist, &track.file_name, query);
    if rel > 0 {
        score += (rel / 4).min(30);
    }
    score
}

/// Appends tracks into `queue` avoiding consecutive tracks by the exact same artist whenever possible.
pub fn enqueue_with_artist_diversity(queue: &mut std::collections::VecDeque<MusicTrack>, incoming: Vec<MusicTrack>) {
    let existing: HashSet<String> = queue.iter().map(|t| t.id.clone()).collect();
    for tr in incoming {
        if existing.contains(&tr.id) || queue.iter().any(|q| q.id == tr.id) {
            continue;
        }
        let same_as_tail = queue
            .back()
            .map(|last| {
                !last.artist.is_empty()
                    && last.artist != "Неизвестный исполнитель"
                    && last.artist.eq_ignore_ascii_case(&tr.artist)
            })
            .unwrap_or(false);
        if !same_as_tail || queue.len() < 2 {
            queue.push_back(tr);
        } else {
            // Insert one position earlier if possible so consecutive artists differ.
            let insert_at = queue.len().saturating_sub(1);
            queue.insert(insert_at, tr);
        }
    }
}

pub fn pick_unseen_candidates(
    results: Vec<SearchResult>,
    blacklist: &HashSet<String>,
    tried: &HashSet<String>,
    limit: usize,
) -> Vec<(String, SearchResult)> {
    let mut seen_hashes = HashSet::new();
    let mut out = Vec::new();
    for cand in results {
        let Some(hash) = extract_infohash_from_magnet(&cand.magnet) else {
            continue;
        };
        if blacklist.contains(&hash) || tried.contains(&hash) || !seen_hashes.insert(hash.clone()) {
            continue;
        }
        out.push((hash, cand));
        if out.len() >= limit {
            break;
        }
    }
    out
}
