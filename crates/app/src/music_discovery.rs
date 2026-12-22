use chrono::Utc;
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use torrserver_core::{
    is_rejected_music_torrent, parse_track_metadata, pick_smart_wave_query_with_chart,
    rutor_music_category_id, rutracker_forum_ids_for_genre, track_dedup_key, EngineHealth,
    MusicGenre, MusicLanguageFilter, MusicSearchFormat, MusicTrack, MusicWaveFilter,
};
use torrserver_infra::search_direct_music_tracks;
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::music_bridge::push_music_ui_async;
use crate::music_discovery_fast::{
    build_scored_bucket_tracks, collect_cached_chart_artists, enqueue_with_artist_diversity,
    get_similar_artists_nonblocking, pick_unseen_candidates, probe_candidates_parallel,
};
use crate::viewmodel::AppController;
use crate::vpn_failover::{resolve_active_vpn_socks5h, run_music_search_with_vpn_failover};

/// Discovers healthy music torrents with Play-First streaming:
/// probes top candidates concurrently (plus SQLite file-list cache), starts playback
/// immediately on the 1st ready bucket, and finishes enriching remaining buckets in background.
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
    let similar = get_similar_artists_nonblocking(ctrl);
    let chart_artists = collect_cached_chart_artists(ctrl);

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
    let matrix_ready = probe.health == EngineHealth::Online;
    if probe.health == EngineHealth::SiloIncompatible {
        return Err(
            "Обнаружен несовместимый TorrServer Silo. Установите релиз MatriX в Настройках."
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
    let mut fallback_wave_query = String::new();

    for attempt in 0..3 {
        if !matrix_ready {
            let seed = ctrl.music.next_seed();
            let (q0, _) = pick_smart_wave_query_with_chart(&filter, &tastes, &similar, &chart_artists, seed);
            fallback_wave_query = q0;
            break;
        }
        if ctrl.music.current_generation() != gen {
            return Err("cancelled".to_string());
        }
        let seed = ctrl.music.next_seed();
        let (mut query, mut reason) =
            pick_smart_wave_query_with_chart(&filter, &tastes, &similar, &chart_artists, seed);
        fallback_wave_query = query.clone();
        if attempt == 2 && source_buckets.is_empty() {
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

        let mut outcome = run_music_search_with_vpn_failover(ctrl, weak.clone(), &search_cfg, &cookie, &jacred_key, &query, rt_forums, rutor_cat).await;
        if last_search_warning.is_none() { last_search_warning = outcome.warnings.first().cloned(); }
        let st_k = if !outcome.results.is_empty() { torrserver_core::ActivityStatus::Success } else if !outcome.warnings.is_empty() { torrserver_core::ActivityStatus::Warn } else { torrserver_core::ActivityStatus::Skipped };
        torrserver_infra::trace_step("Музыка", st_k, format!("Поиск волны #{}: {query}", attempt + 1), "Трекеры", format!("найдено {}", outcome.results.len()));
        if outcome.results.is_empty() {
            let (c_idx, q_idx) = (Arc::clone(ctrl), query.clone());
            outcome.results = tokio::task::spawn_blocking(move || c_idx.p2p.search_music_fallback(&q_idx, true, 24)).await.unwrap_or_default();
            torrserver_infra::trace_step("Музыка", if outcome.results.is_empty() { torrserver_core::ActivityStatus::Skipped } else { torrserver_core::ActivityStatus::Success }, format!("P2P индекс: {query}"), "P2P", format!("найдено {}", outcome.results.len()));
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

        let selected = pick_unseen_candidates(candidates, &blacklist, &tried, 4);
        if selected.is_empty() {
            continue;
        }
        if let Ok(mut tr) = ctrl.music.tried_torrent_hashes.lock() {
            for (h, _) in &selected {
                tr.insert(h.clone());
            }
        }
        for (h, _) in &selected {
            ctrl.music.register_radio_hash(h);
        }

        let (mut set, batch_total) = probe_candidates_parallel(ctrl, &eng_cfg, selected, gen).await;
        let mut batch_resolved = 0usize;
        while let Some(joined) = set.join_next().await {
            if ctrl.music.current_generation() != gen {
                set.abort_all();
                return Err("cancelled".to_string());
            }
            match joined {
                Ok(Some(probed)) => {
                    let tracks = build_scored_bucket_tracks(
                        &client,
                        &probed,
                        music_cfg.quality_pref,
                        tv_mode,
                        &reason,
                        &query,
                        &tastes,
                        &chart_artists,
                        &mut blocked_ids,
                        &mut blocked_keys,
                        ctrl.music.next_seed(),
                    );
                    if tracks.is_empty() {
                        if probed.added_to_matrix {
                            let _ = client.remove_torrent(&probed.hash).await;
                        }
                        continue;
                    }
                    batch_resolved += 1;
                    if kept_hashes.len() < 2 {
                        if !probed.added_to_matrix {
                            let _ = client
                                .add_magnet(&probed.magnet, Some(&probed.torrent_title), None)
                                .await;
                        }
                        kept_hashes.push(probed.hash.clone());
                    } else if probed.added_to_matrix {
                        let _ = client.remove_torrent(&probed.hash).await;
                    }
                    source_buckets.push(tracks);
                    // Play-First: once we have 1 ready bucket, move remaining probes to background enrichment!
                    if !source_buckets.is_empty() && !set.is_empty() {
                        let c_bg = Arc::clone(ctrl);
                        let reason_bg = reason.clone();
                        let query_bg = query.clone();
                        let tastes_bg = tastes.clone();
                        let chart_bg = chart_artists.clone();
                        let mut blocked_ids_bg = blocked_ids.clone();
                        let mut blocked_keys_bg = blocked_keys.clone();
                        ctrl.runtime.spawn(async move {
                            let c_eng = c_bg.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
                            let bg_client = c_bg.engine.build_client(&c_eng);
                            while let Some(rem) = set.join_next().await {
                                if c_bg.music.current_generation() != gen {
                                    set.abort_all();
                                    return;
                                }
                                if let Ok(Some(extra)) = rem {
                                    let more = build_scored_bucket_tracks(
                                        &bg_client,
                                        &extra,
                                        music_cfg.quality_pref,
                                        tv_mode,
                                        &reason_bg,
                                        &query_bg,
                                        &tastes_bg,
                                        &chart_bg,
                                        &mut blocked_ids_bg,
                                        &mut blocked_keys_bg,
                                        c_bg.music.next_seed(),
                                    );
                                    let _ = bg_client.remove_torrent(&extra.hash).await;
                                    if !more.is_empty() {
                                        if let Ok(mut q) = c_bg.music.queue.lock() {
                                            enqueue_with_artist_diversity(&mut q, more.clone());
                                        }
                                        append_wave_tracks(&c_bg, &more);
                                    }
                                }
                            }
                        });
                        break;
                    }
                }
                Ok(None) | Err(_) => {}
            }
        }
        if batch_resolved == 0 && batch_total > 0 {
            metadata_timeouts += batch_total;
        }
        if !source_buckets.is_empty() {
            break;
        }
    }

    if source_buckets.is_empty() {
        // Keyless direct music parsers fallback (YouTube Music / SoundCloud / Hitmotop / Sefon)
        let proxy = resolve_active_vpn_socks5h(ctrl);
        let ytdlp = ctrl.music.active_ytdlp_path(music_cfg.ytdlp_enabled);
        let direct_q = if fallback_wave_query.trim().is_empty() {
            "новинки музыки".to_string()
        } else {
            fallback_wave_query
        };
        let direct_out = search_direct_music_tracks(
            &direct_q,
            MusicSearchFormat::Mp3,
            proxy.as_deref(),
            ytdlp.as_deref(),
            16,
        )
        .await;
        let direct_filtered: Vec<MusicTrack> = direct_out
            .tracks
            .into_iter()
            .filter(|t| {
                !blocked_ids.contains(&t.id)
                    && !blocked_keys.contains(&track_dedup_key(&t.artist, &t.title))
            })
            .map(|mut t| {
                t.reason_label = "Моя волна • Поток".to_string();
                t
            })
            .collect();
        if !direct_filtered.is_empty() {
            source_buckets.push(direct_filtered);
        }
    }

    if source_buckets.is_empty() {
        let msg = if !matrix_ready {
            "Движок MatriX не отвечает и прямые источники недоступны.".to_string()
        } else if total_tracker_hits == 0 {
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

    let mut interleaved = Vec::new();
    let max_rounds = source_buckets.iter().map(|b| b.len()).max().unwrap_or(0).min(6);
    for round in 0..max_rounds {
        for bucket in &source_buckets {
            if let Some(t) = bucket.get(round) {
                interleaved.push(t.clone());
            }
        }
    }

    let keep_refs: Vec<&str> = kept_hashes.iter().map(String::as_str).collect();
    if matrix_ready {
        sync_active_matrix_torrents(ctrl, &keep_refs).await;
    }

    if let Ok(mut q) = ctrl.music.queue.lock() {
        q.clear();
        enqueue_with_artist_diversity(&mut q, interleaved);
    }
    if let Ok(q) = ctrl.music.queue.lock() {
        let list: Vec<MusicTrack> = q.iter().take(24).cloned().collect();
        if let Ok(mut wt) = ctrl.music.wave_tracks.lock() {
            *wt = list;
        }
    }
    push_music_ui_async(ctrl, &weak);
    Ok(())
}

fn append_wave_tracks(ctrl: &AppController, more: &[MusicTrack]) {
    if let Ok(mut wt) = ctrl.music.wave_tracks.lock() {
        for t in more {
            if wt.len() >= 28 {
                break;
            }
            if !wt.iter().any(|x| x.id == t.id) {
                wt.push(t.clone());
            }
        }
    }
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
