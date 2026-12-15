use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use torrserver_core::{
    build_magnet_with_trackers, extract_infohash_from_magnet, is_rejected_music_torrent,
    rutor_music_category_id, rutracker_forum_ids_for_genre, MusicGenre, MusicLanguageFilter,
    MusicReleaseItem, MusicSearchFormat, MusicTopMode, MusicTopPeriod, MusicTrack, SearchResult,
    SearchSettings,
};
use torrserver_infra::{
    extract_playable_tracks_with_options, fetch_music_chart, fetch_torrent_details,
    find_cover_file_in_torrent,
};
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::music_actions::save_track_to_disk_async;
use crate::music_bridge::push_music_ui_async;
use crate::music_wave::play_specific_track;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_failover::{resolve_active_vpn_socks5h, run_music_search_with_vpn_failover};

fn read_music_search_creds(ctrl: &AppController) -> (SearchSettings, String, String) {
    let search_cfg = ctrl.settings.lock().map(|g| g.search.clone()).unwrap_or_default();
    let (cookie, jacred_key) = ctrl
        .sync_sec
        .secrets
        .lock()
        .map(|b| (b.rutracker_cookie.clone(), b.jacred_api_key.clone()))
        .unwrap_or_default();
    (search_cfg, cookie, jacred_key)
}

fn detect_release_format_badge(title: &str) -> String {
    let low = title.to_lowercase();
    if low.contains("flac") || low.contains("lossless") || low.contains("hi-res") || low.contains("alac") {
        "FLAC".to_string()
    } else if low.contains("mp3") || low.contains("320") {
        "MP3".to_string()
    } else if low.contains("aac") || low.contains("m4a") {
        "AAC".to_string()
    } else if low.contains("ogg") || low.contains("opus") {
        "OGG".to_string()
    } else {
        "Аудио".to_string()
    }
}

fn search_result_to_release(r: SearchResult) -> Option<MusicReleaseItem> {
    let hash = extract_infohash_from_magnet(&r.magnet)?;
    let magnet = build_magnet_with_trackers(&hash, &r.title);
    let format_tag = detect_release_format_badge(&r.title);
    Some(MusicReleaseItem {
        id: hash.clone(),
        title: r.title,
        magnet,
        hash,
        provider: r.provider.label().to_string(),
        size_bytes: r.size_bytes,
        seeds: r.seeds,
        peers: r.leeches,
        format_tag,
        expanded: false,
        loading_files: false,
        tracks: Vec::new(),
    })
}

/// Loads data for the «Топ» tab (either Deezer/Apple Chart or fresh seeded Tracker Releases).
pub fn load_music_top_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    if ctrl
        .music
        .top_loading
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    ctrl.music.top_loaded_once.store(true, Ordering::SeqCst);
    push_music_ui_async(ctrl, &weak);

    let mode = ctrl.music.top_mode.lock().map(|g| *g).unwrap_or(MusicTopMode::Chart);
    let period = ctrl.music.top_period.lock().map(|g| *g).unwrap_or(MusicTopPeriod::Week);
    let c = Arc::clone(ctrl);

    ctrl.runtime.spawn(async move {
        match mode {
            MusicTopMode::Chart => {
                let proxy = resolve_active_vpn_socks5h(&c);
                match fetch_music_chart(period, proxy.as_deref()).await {
                    Ok(items) => {
                        if let Ok(mut g) = c.music.top_chart.lock() {
                            *g = items;
                        }
                    }
                    Err(err) => {
                        c.logger.warn(format!("Music chart load failed: {err}"));
                        show_toast(&c.runtime, &weak, err);
                    }
                }
            }
            MusicTopMode::TrackerReleases => {
                let (search_cfg, cookie, jacred_key) = read_music_search_creds(&c);
                let query = match period {
                    MusicTopPeriod::Day => "музыка 2025 2026 сборник mp3",
                    MusicTopPeriod::Week => "новинки музыки сборник mp3 flac",
                    MusicTopPeriod::Month => "лучшая музыка хиты сборник mp3",
                };
                let rt_forums = rutracker_forum_ids_for_genre(MusicGenre::All, MusicLanguageFilter::Any);
                let outcome = run_music_search_with_vpn_failover(
                    &c,
                    weak.clone(),
                    &search_cfg,
                    &cookie,
                    &jacred_key,
                    query,
                    rt_forums,
                    rutor_music_category_id(),
                )
                .await;
                let mut releases: Vec<MusicReleaseItem> = outcome
                    .results
                    .into_iter()
                    .filter(|r| !r.magnet.trim().is_empty() && !is_rejected_music_torrent(&r.title) && r.seeds >= 1)
                    .filter_map(search_result_to_release)
                    .take(35)
                    .collect();
                releases.sort_by(|a, b| b.seeds.cmp(&a.seeds));
                if let Ok(mut g) = c.music.top_releases.lock() {
                    *g = releases;
                }
            }
        }
        c.music.top_loading.store(false, Ordering::SeqCst);
        push_music_ui_async(&c, &weak);
    });
}

/// Finds a chart track on music trackers and starts playback immediately.
pub fn play_chart_track_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    chart_idx: usize,
) {
    let item_opt = ctrl.music.top_chart.lock().ok().and_then(|g| g.get(chart_idx).cloned());
    let Some(item) = item_opt else {
        return;
    };

    ctrl.music.mark_loading(true);
    ctrl.music
        .set_status(format!("Ищем на трекерах: {} — {}…", item.artist, item.title));
    push_music_ui_async(ctrl, &weak);
    show_toast(
        &ctrl.runtime,
        &weak,
        format!("Поиск трека «{} — {}»…", item.artist, item.title),
    );

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let (search_cfg, cookie, jacred_key) = read_music_search_creds(&c);
        let (music_cfg, eng_cfg) = c
            .settings
            .lock()
            .map(|s| (s.music.clone(), s.engine.clone()))
            .unwrap_or_default();
        let query = format!("{} {}", item.artist, item.title);
        let rt_forums = rutracker_forum_ids_for_genre(MusicGenre::All, MusicLanguageFilter::Any);
        let mut outcome = run_music_search_with_vpn_failover(
            &c,
            weak.clone(),
            &search_cfg,
            &cookie,
            &jacred_key,
            &query,
            rt_forums,
            rutor_music_category_id(),
        )
        .await;
        let mut candidates: Vec<_> = outcome
            .results
            .into_iter()
            .filter(|r| !r.magnet.trim().is_empty() && !is_rejected_music_torrent(&r.title) && r.seeds >= 1)
            .collect();
        if candidates.is_empty() {
            outcome = run_music_search_with_vpn_failover(
                &c,
                weak.clone(),
                &search_cfg,
                &cookie,
                &jacred_key,
                &item.artist,
                rt_forums,
                rutor_music_category_id(),
            )
            .await;
            candidates = outcome
                .results
                .into_iter()
                .filter(|r| !r.magnet.trim().is_empty() && !is_rejected_music_torrent(&r.title) && r.seeds >= 1)
                .collect();
        }
        candidates.sort_by(|a, b| b.seeds.cmp(&a.seeds));

        let client = c.engine.build_client(&eng_cfg);
        let tv_mode = c.music.tv_cast_enabled.load(Ordering::SeqCst);
        let target_low = item.title.to_lowercase();
        let artist_low = item.artist.to_lowercase();

        for cand in candidates.into_iter().take(4) {
            let Some(hash) = extract_infohash_from_magnet(&cand.magnet) else {
                continue;
            };
            c.music.register_radio_hash(&hash);
            let enriched = build_magnet_with_trackers(&hash, &cand.title);
            if client.add_magnet(&enriched, Some(&cand.title), None).await.is_err() {
                continue;
            }
            let mut files = Vec::new();
            for _ in 0..6 {
                if let Ok(det) = fetch_torrent_details(&client, &hash).await {
                    if !det.files.is_empty() {
                        files = det.files;
                        break;
                    }
                }
                tokio::time::sleep(Duration::from_millis(550)).await;
            }
            if files.is_empty() {
                let _ = client.remove_torrent(&hash).await;
                continue;
            }
            let cover_url = find_cover_file_in_torrent(&files)
                .map(|f| client.build_stream_url(&hash, f.id, &f.path))
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| item.cover_url.clone());

            let tracks = extract_playable_tracks_with_options(
                &hash,
                &cand.title,
                &enriched,
                &files,
                &cover_url,
                music_cfg.quality_pref,
                tv_mode,
                "Чарт • Топ",
                true,
            );
            if tracks.is_empty() {
                let _ = client.remove_torrent(&hash).await;
                continue;
            }
            let best = tracks
                .iter()
                .find(|t| t.title.to_lowercase().contains(&target_low) || t.file_name.to_lowercase().contains(&target_low))
                .or_else(|| tracks.iter().find(|t| t.artist.to_lowercase().contains(&artist_low)))
                .cloned()
                .unwrap_or_else(|| tracks[0].clone());
            play_specific_track(&c, weak, best, true);
            return;
        }

        c.music.mark_loading(false);
        let msg = format!("Не удалось найти «{} — {}» на трекерах", item.artist, item.title);
        c.music.set_status(msg.clone());
        push_music_ui_async(&c, &weak);
        show_toast(&c.runtime, &weak, msg);
    });
}

/// Runs music torrent search for the «Поиск» tab with format filter (`Any` / `Mp3` / `Flac`).
pub fn run_music_search_tab_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    raw_query: String,
) {
    let q = raw_query.trim().to_string();
    if let Ok(mut g) = ctrl.music.search_query.lock() {
        *g = q.clone();
    }
    if q.is_empty() {
        if let Ok(mut g) = ctrl.music.search_releases.lock() {
            g.clear();
        }
        push_music_ui_async(ctrl, &weak);
        return;
    }

    let fmt = ctrl
        .music
        .search_format
        .lock()
        .map(|g| *g)
        .unwrap_or(MusicSearchFormat::Any);
    ctrl.music.search_loading.store(true, Ordering::SeqCst);
    if let Ok(mut exp) = ctrl.music.expanded_release_id.lock() {
        exp.clear();
    }
    push_music_ui_async(ctrl, &weak);

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let (search_cfg, cookie, jacred_key) = read_music_search_creds(&c);
        let suffix = fmt.query_suffix();
        let full_query = if suffix.is_empty() {
            q.clone()
        } else {
            format!("{q} {suffix}")
        };
        let rt_forums = rutracker_forum_ids_for_genre(MusicGenre::All, MusicLanguageFilter::Any);
        let mut outcome = run_music_search_with_vpn_failover(
            &c, weak.clone(), &search_cfg, &cookie, &jacred_key, &full_query, rt_forums, rutor_music_category_id(),
        )
        .await;
        if outcome.results.is_empty() {
            let (c_idx, q_idx) = (Arc::clone(&c), q.clone());
            outcome.results = tokio::task::spawn_blocking(move || c_idx.p2p.search_music_fallback(&q_idx, true, 30))
                .await
                .unwrap_or_default();
        }

        let mut releases: Vec<MusicReleaseItem> = outcome
            .results
            .into_iter()
            .filter(|r| !r.magnet.trim().is_empty() && !is_rejected_music_torrent(&r.title))
            .filter(|r| match fmt {
                MusicSearchFormat::Any => true,
                MusicSearchFormat::Mp3 => {
                    let l = r.title.to_lowercase();
                    l.contains("mp3") || !l.contains("flac")
                }
                MusicSearchFormat::Flac => {
                    let l = r.title.to_lowercase();
                    l.contains("flac") || l.contains("lossless") || l.contains("hi-res") || l.contains("alac")
                }
            })
            .filter_map(search_result_to_release)
            .take(40)
            .collect();
        releases.sort_by(|a, b| b.seeds.cmp(&a.seeds));

        if let Ok(mut g) = c.music.search_releases.lock() {
            *g = releases;
        }
        c.music.search_loading.store(false, Ordering::SeqCst);
        push_music_ui_async(&c, &weak);
    });
}

/// Expands a release card in «Поиск» or «Топ раздач», loading its individual audio tracks via MatriX.
pub fn toggle_expand_music_release_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    release_id: String,
) {
    let already = ctrl
        .music
        .expanded_release_id
        .lock()
        .map(|g| *g == release_id)
        .unwrap_or(false);
    if already {
        if let Ok(mut g) = ctrl.music.expanded_release_id.lock() {
            g.clear();
        }
        push_music_ui_async(ctrl, &weak);
        return;
    }

    if let Ok(mut g) = ctrl.music.expanded_release_id.lock() {
        *g = release_id.clone();
    }
    let Some(rel) = find_release_by_id(ctrl, &release_id) else {
        push_music_ui_async(ctrl, &weak);
        return;
    };
    if !rel.tracks.is_empty() {
        push_music_ui_async(ctrl, &weak);
        return;
    }

    ctrl.music.expanded_release_loading.store(true, Ordering::SeqCst);
    push_music_ui_async(ctrl, &weak);

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let (eng_cfg, music_cfg) = c
            .settings
            .lock()
            .map(|s| (s.engine.clone(), s.music.clone()))
            .unwrap_or_default();
        let client = c.engine.build_client(&eng_cfg);
        c.music.register_radio_hash(&rel.hash);
        let _ = client.add_magnet(&rel.magnet, Some(&rel.title), None).await;

        let mut files = Vec::new();
        for _ in 0..7 {
            if let Ok(det) = fetch_torrent_details(&client, &rel.hash).await {
                if !det.files.is_empty() {
                    files = det.files;
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(550)).await;
        }

        let tracks = if files.is_empty() {
            Vec::new()
        } else {
            let cover_url = find_cover_file_in_torrent(&files)
                .map(|f| client.build_stream_url(&rel.hash, f.id, &f.path))
                .unwrap_or_default();
            let tv_mode = c.music.tv_cast_enabled.load(Ordering::SeqCst);
            extract_playable_tracks_with_options(
                &rel.hash,
                &rel.title,
                &rel.magnet,
                &files,
                &cover_url,
                music_cfg.quality_pref,
                tv_mode,
                "Поиск музыки",
                true,
            )
        };

        store_release_tracks(&c, &release_id, tracks);
        c.music.expanded_release_loading.store(false, Ordering::SeqCst);
        push_music_ui_async(&c, &weak);
    });
}

/// Handles `▶` (0 = play), `+` (1 = add to queue), and `⬇` (2 = save offline) on an expanded release track.
pub fn handle_release_track_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    release_id: String,
    track_id: String,
    action: u8,
) {
    let track_opt = find_release_by_id(ctrl, &release_id)
        .and_then(|r| r.tracks.into_iter().find(|t| t.id == track_id));
    let Some(track) = track_opt else {
        return;
    };
    match action {
        0 => play_specific_track(ctrl, weak, track, true),
        1 => {
            if let Ok(mut q) = ctrl.music.queue.lock() {
                q.push_back(track.clone());
            }
            push_music_ui_async(ctrl, &weak);
            show_toast(&ctrl.runtime, &weak, format!("Добавлено в очередь: {}", track.title));
        }
        2 => save_track_to_disk_async(ctrl, weak, track),
        _ => {}
    }
}

fn find_release_by_id(ctrl: &AppController, id: &str) -> Option<MusicReleaseItem> {
    if let Ok(g) = ctrl.music.search_releases.lock() {
        if let Some(r) = g.iter().find(|r| r.id == id) {
            return Some(r.clone());
        }
    }
    if let Ok(g) = ctrl.music.top_releases.lock() {
        if let Some(r) = g.iter().find(|r| r.id == id) {
            return Some(r.clone());
        }
    }
    None
}

fn store_release_tracks(ctrl: &AppController, id: &str, tracks: Vec<MusicTrack>) {
    if let Ok(mut g) = ctrl.music.search_releases.lock() {
        if let Some(r) = g.iter_mut().find(|r| r.id == id) {
            r.tracks = tracks.clone();
        }
    }
    if let Ok(mut g) = ctrl.music.top_releases.lock() {
        if let Some(r) = g.iter_mut().find(|r| r.id == id) {
            r.tracks = tracks;
        }
    }
}
