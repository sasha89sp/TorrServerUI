use chrono::Utc;
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use torrserver_core::{
    build_magnet_with_trackers, extract_infohash_from_magnet, is_rejected_music_torrent,
    parse_track_metadata, pick_smart_wave_query, rutor_music_category_id,
    rutracker_forum_ids_for_genre, track_dedup_key, EngineHealth, MusicGenre, MusicLanguageFilter,
    MusicTrack, MusicWaveFilter,
};
use torrserver_infra::{
    extract_playable_tracks_from_torrent, fetch_similar_artists, fetch_torrent_details,
    find_cover_file_in_torrent,
};
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::music_bridge::push_music_ui_async;
use crate::viewmodel::AppController;
use crate::vpn_failover::{resolve_active_vpn_socks5h, run_music_search_with_vpn_failover};

/// Refreshes the similar-artists cache from liked artists at most once every 10 minutes.
async fn refresh_similar_artists_if_stale(ctrl: &Arc<AppController>) -> Vec<String> {
    let stale = ctrl
        .music
        .similar_artists_loaded_at
        .lock()
        .ok()
        .and_then(|g| *g)
        .map(|t| t.elapsed() >= Duration::from_secs(600))
        .unwrap_or(true);
    if !stale {
        return ctrl
            .music
            .similar_artists_cache
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
    }
    let db = ctrl.db.clone();
    let liked = tokio::task::spawn_blocking(move || db.list_liked_artist_names(6).unwrap_or_default())
        .await
        .unwrap_or_default();
    if liked.is_empty() {
        return Vec::new();
    }
    let proxy = resolve_active_vpn_socks5h(ctrl);
    let sim = fetch_similar_artists(&liked, proxy.as_deref()).await;
    if let Ok(mut ts) = ctrl.music.similar_artists_loaded_at.lock() {
        *ts = Some(Instant::now());
    }
    if !sim.is_empty() {
        if let Ok(mut cache) = ctrl.music.similar_artists_cache.lock() {
            *cache = sim.clone();
        }
    }
    sim
}

/// Discovers 4-5 distinct healthy music torrents, extracts max 2 tracks from each, interleaves
/// them into the Wave queue, and immediately drops extra temporary torrents from MatriX.
pub async fn discover_and_fill_wave_queue(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    gen: u64,
) -> Result<(), String> {
    let filter = ctrl
        .music
        .wave_filter
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| MusicWaveFilter::default());
    let tastes = ctrl.music.tastes.lock().map(|g| g.clone()).unwrap_or_default();
    let similar = refresh_similar_artists_if_stale(ctrl).await;
    let (search_cfg, music_cfg, eng_cfg) = ctrl
        .settings
        .lock()
        .map(|s| (s.search.clone(), s.music.clone(), s.engine.clone()))
        .unwrap_or_default();
    let (cookie, jacred_key) = ctrl
        .sync_sec
        .secrets
        .lock()
        .map(|b| (b.rutracker_cookie.clone(), b.jacred_api_key.clone()))
        .unwrap_or_default();
    let tv_mode = ctrl.music.tv_cast_enabled.load(Ordering::SeqCst);

    let db = ctrl.db.clone();
    let (disliked_rows, recent_rows) = tokio::task::spawn_blocking(move || {
        (
            db.list_disliked_music_keys().unwrap_or_default(),
            db.list_recent_music_keys(100).unwrap_or_default(),
        )
    })
    .await
    .unwrap_or_default();

    let mut blocked_ids = HashSet::new();
    let mut blocked_keys = HashSet::new();
    for (id, a, t) in disliked_rows.into_iter().chain(recent_rows.into_iter()) {
        blocked_ids.insert(id);
        blocked_keys.insert(track_dedup_key(&a, &t));
    }

    let client = ctrl.engine.build_client(&eng_cfg);
    let probe = client.probe_echo().await;
    if probe.health == EngineHealth::SiloIncompatible {
        return Err(
            "Обнаружен несовместимый TorrServer Silo. Установите релиз MatriX в Настройках."
                .to_string(),
        );
    }
    if probe.health != EngineHealth::Online {
        return Err(
            "Движок MatriX не отвечает. Запустите TorrServer и проверьте порт в мини-консоли."
                .to_string(),
        );
    }

    let rt_forums = rutracker_forum_ids_for_genre(filter.genre, filter.language);
    let rutor_cat = rutor_music_category_id();
    let mut source_buckets: Vec<Vec<MusicTrack>> = Vec::new();
    let mut kept_hashes: Vec<String> = Vec::new();
    let mut total_tracker_hits: usize = 0;
    let mut metadata_timeouts: usize = 0;
    let mut last_search_warning: Option<String> = None;

    for attempt in 0..3 {
        if ctrl.music.current_generation() != gen {
            return Err("cancelled".to_string());
        }
        let seed = ctrl.music.next_seed();
        let (mut query, mut reason) = pick_smart_wave_query(&filter, &tastes, &similar, seed);
        if attempt == 2 && source_buckets.is_empty() {
            // Guaranteed high-recall fallback on the last attempt so strict filters never stall Wave.
            let ru_fallback = matches!(filter.language, MusicLanguageFilter::Russian);
            query = if ru_fallback {
                ["русский рок", "кино", "земфира"][(seed as usize) % 3].to_string()
            } else if filter.genre == MusicGenre::Electronic {
                "deep house".to_string()
            } else {
                ["rock", "русский рок", "daft punk"][(seed as usize) % 3].to_string()
            };
            reason = "Широкий микс волны".to_string();
        }
        ctrl.music.set_status(format!("Подбираем волну ({})…", attempt + 1));
        push_music_ui_async(ctrl, &weak);

        let mut outcome = run_music_search_with_vpn_failover(
            ctrl,
            weak.clone(),
            &search_cfg,
            &cookie,
            &jacred_key,
            &query,
            rt_forums,
            rutor_cat,
        )
        .await;
        if last_search_warning.is_none() {
            last_search_warning = outcome.warnings.first().cloned();
        }
        if outcome.results.is_empty() {
            let c_idx = Arc::clone(ctrl);
            let q_idx = query.clone();
            outcome.results = tokio::task::spawn_blocking(move || {
                c_idx.p2p.search_music_fallback(&q_idx, true, 24)
            })
            .await
            .unwrap_or_default();
        }
        total_tracker_hits += outcome.results.len();

        let mut candidates: Vec<_> = outcome
            .results
            .into_iter()
            .filter(|r| !r.magnet.trim().is_empty())
            .filter(|r| !is_rejected_music_torrent(&r.title))
            .filter(|r| r.size_bytes == 0 || r.size_bytes <= 2_200_000_000)
            .collect();
        if candidates.iter().any(|r| r.seeds >= 3) {
            candidates.retain(|r| r.seeds >= 3);
        } else {
            candidates.retain(|r| r.seeds >= 1);
        }
        candidates.sort_by(|a, b| {
            let a_compact = a.size_bytes > 0 && a.size_bytes <= 950_000_000;
            let b_compact = b.size_bytes > 0 && b.size_bytes <= 950_000_000;
            b_compact.cmp(&a_compact).then_with(|| b.seeds.cmp(&a.seeds))
        });

        let blacklist = ctrl
            .music
            .session_blacklist_hashes
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let tried = ctrl
            .music
            .tried_torrent_hashes
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();

        for cand in candidates.into_iter().take(10) {
            if ctrl.music.current_generation() != gen {
                return Err("cancelled".to_string());
            }
            if source_buckets.len() >= 5 {
                break;
            }
            let Some(hash) = extract_infohash_from_magnet(&cand.magnet) else {
                continue;
            };
            if blacklist.contains(&hash) || tried.contains(&hash) {
                continue;
            }
            if let Ok(mut tr) = ctrl.music.tried_torrent_hashes.lock() {
                tr.insert(hash.clone());
            }

            ctrl.music.register_radio_hash(&hash);
            let enriched_magnet = build_magnet_with_trackers(&hash, &cand.title);
            if client
                .add_magnet(&enriched_magnet, Some(&cand.title), None)
                .await
                .is_err()
            {
                continue;
            }

            let mut files = Vec::new();
            for _ in 0..14 {
                if ctrl.music.current_generation() != gen {
                    let _ = client.remove_torrent(&hash).await;
                    return Err("cancelled".to_string());
                }
                if let Ok(det) = fetch_torrent_details(&client, &hash).await {
                    if !det.files.is_empty() {
                        files = det.files;
                        break;
                    }
                }
                tokio::time::sleep(Duration::from_millis(600)).await;
            }
            if files.is_empty() {
                metadata_timeouts += 1;
                let _ = client.remove_torrent(&hash).await;
                continue;
            }

            let cover_url = find_cover_file_in_torrent(&files)
                .map(|f| client.build_stream_url(&hash, f.id, &f.path))
                .unwrap_or_default();

            let mut playable: Vec<MusicTrack> = extract_playable_tracks_from_torrent(
                &hash,
                &cand.title,
                &enriched_magnet,
                &files,
                &cover_url,
                music_cfg.quality_pref,
                tv_mode,
                &reason,
            )
            .into_iter()
            .filter(|t| {
                !blocked_ids.contains(&t.id)
                    && !blocked_keys.contains(&track_dedup_key(&t.artist, &t.title))
            })
            .collect();

            if playable.is_empty() {
                let _ = client.remove_torrent(&hash).await;
                continue;
            }

            let rot = (ctrl.music.next_seed() as usize) % playable.len();
            playable.rotate_left(rot);
            // Multi-source rotation: max 2 tracks per torrent so Wave never gets stuck on 1 album.
            playable.truncate(2);
            for t in &playable {
                blocked_ids.insert(t.id.clone());
                blocked_keys.insert(track_dedup_key(&t.artist, &t.title));
            }

            // Keep only the first 2 torrents active in MatriX; remaining magnets will be re-added on demand.
            if kept_hashes.len() < 2 {
                kept_hashes.push(hash.clone());
            } else {
                let _ = client.remove_torrent(&hash).await;
            }
            source_buckets.push(playable);
        }

        if source_buckets.len() >= 3 || (!source_buckets.is_empty() && attempt >= 1) {
            break;
        }
    }

    if source_buckets.is_empty() {
        let msg = if total_tracker_hits == 0 {
            if let Some(w) = last_search_warning {
                format!("Трекеры не ответили ({w}). Проверьте AmneziaWG или зеркала в Настройках.")
            } else {
                "Трекеры вернули 0 музыкальных раздач. Попробуйте сбросить фильтры Волны."
                    .to_string()
            }
        } else if metadata_timeouts > 0 {
            "Трекеры нашли раздачи, но пиры не отдали файлы в MatriX (таймаут DHT). Повторите попытку."
                .to_string()
        } else {
            "Не найдено подходящих новых треков по текущему фильтру Волны.".to_string()
        };
        return Err(msg);
    }

    // Interleave tracks round-robin across the 4-5 distinct source torrents.
    let mut interleaved = Vec::new();
    for round in 0..2 {
        for bucket in &source_buckets {
            if let Some(t) = bucket.get(round) {
                interleaved.push(t.clone());
            }
        }
    }

    let keep_refs: Vec<&str> = kept_hashes.iter().map(String::as_str).collect();
    sync_active_matrix_torrents(ctrl, &keep_refs).await;

    if let Ok(mut q) = ctrl.music.queue.lock() {
        q.clear();
        for t in interleaved {
            q.push_back(t);
        }
    }
    Ok(())
}

/// Ensures MatriX keeps ONLY the specified 1-2 temporary radio torrents in memory, dropping finished ones.
pub async fn sync_active_matrix_torrents(ctrl: &Arc<AppController>, keep_hashes: &[&str]) {
    let keep_set: HashSet<String> = keep_hashes
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .filter(|h| !h.is_empty())
        .collect();
    let to_remove: Vec<String> = {
        let mut active = ctrl
            .music
            .active_torrent_hashes
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let stale: Vec<String> = active
            .iter()
            .filter(|h| !keep_set.contains(*h))
            .cloned()
            .collect();
        *active = keep_set.into_iter().collect();
        stale
    };
    if to_remove.is_empty() {
        return;
    }
    let eng_cfg = ctrl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
    let client = ctrl.engine.build_client(&eng_cfg);
    for old_h in to_remove {
        let _ = tokio::time::timeout(Duration::from_millis(1200), client.remove_torrent(&old_h)).await;
    }
}

/// Drops a dead/stalled radio torrent from MatriX, blacklists it for the session, and purges its tracks.
pub async fn abandon_dead_torrent_and_clear_queue(ctrl: &Arc<AppController>, bad_hash: &str) {
    let hash_low = bad_hash.trim().to_ascii_lowercase();
    if hash_low.is_empty() {
        return;
    }
    if let Ok(mut q) = ctrl.music.queue.lock() {
        q.retain(|t| t.torrent_hash != hash_low);
    }
    if let Ok(mut bl) = ctrl.music.session_blacklist_hashes.lock() {
        bl.insert(hash_low.clone());
    }
    if let Ok(mut tr) = ctrl.music.tried_torrent_hashes.lock() {
        tr.insert(hash_low.clone());
    }
    if let Ok(mut active) = ctrl.music.active_torrent_hashes.lock() {
        active.retain(|h| h != &hash_low);
    }
    let eng_cfg = ctrl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
    let client = ctrl.engine.build_client(&eng_cfg);
    let _ = tokio::time::timeout(Duration::from_millis(1200), client.remove_torrent(&hash_low)).await;
}

/// Implicit negative signal: skipping before 25 seconds subtracts -1 from artist and genre/subgenre.
pub fn apply_fast_skip_penalty_if_needed(ctrl: &Arc<AppController>) {
    let elapsed_short = ctrl
        .music
        .track_started_at
        .lock()
        .ok()
        .and_then(|g| *g)
        .map(|t| t.elapsed() < Duration::from_secs(25))
        .unwrap_or(false);
    if !elapsed_short {
        return;
    }
    let cur = ctrl.music.current_track.lock().ok().and_then(|g| g.clone());
    let Some(track) = cur else {
        return;
    };
    if track.liked {
        return;
    }
    let (_, _, mut tags) = parse_track_metadata(&track.file_name, &track.torrent_title);
    if !track.artist.trim().is_empty() && track.artist != "Неизвестный исполнитель" {
        tags.push(format!("artist:{}", track.artist.trim()));
    }
    let db = ctrl.db.clone();
    let now = Utc::now().timestamp();
    ctrl.runtime.spawn_blocking(move || {
        for tag in tags {
            let _ = db.adjust_music_taste(&tag, -1.0, now);
        }
    });
}

/// Implicit positive signal: listening >= 80% of a track awards +1 to artist and genre even without Like.
pub fn apply_listen_completion_bonus(ctrl: &Arc<AppController>, track: &MusicTrack) {
    if track.disliked {
        return;
    }
    let (_, _, mut tags) = parse_track_metadata(&track.file_name, &track.torrent_title);
    if !track.artist.trim().is_empty() && track.artist != "Неизвестный исполнитель" {
        tags.push(format!("artist:{}", track.artist.trim()));
    }
    let db = ctrl.db.clone();
    let now = Utc::now().timestamp();
    ctrl.runtime.spawn_blocking(move || {
        for tag in tags {
            let _ = db.adjust_music_taste(&tag, 1.0, now);
        }
    });
}

/// Drops all active temporary radio compilations from MatriX when shutting down.
pub fn drop_active_radio_torrent_sync(ctrl: &AppController) {
    let hashes: Vec<String> = ctrl
        .music
        .active_torrent_hashes
        .lock()
        .map(|mut g| std::mem::take(&mut *g))
        .unwrap_or_default();
    if hashes.is_empty() {
        return;
    }
    let eng_cfg = ctrl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
    let client = ctrl.engine.build_client(&eng_cfg);
    let _ = ctrl.runtime.block_on(async move {
        for hash in hashes {
            let _ = tokio::time::timeout(Duration::from_millis(700), client.remove_torrent(&hash)).await;
        }
    });
}
