use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use torrserver_core::{
    build_magnet_with_trackers, clean_music_search_query, extract_infohash_from_magnet,
    is_rejected_music_torrent, music_query_track_relevance, music_track_match_score,
    rutor_music_category_id, rutracker_forum_ids_for_genre, strip_track_noise, MusicGenre,
    MusicLanguageFilter, MusicReleaseItem, MusicSearchFormat, MusicTopMode, MusicTopPeriod,
    MusicTrack,
};
use torrserver_infra::{
    extract_playable_tracks_with_options, fetch_music_chart, fetch_torrent_details,
    find_cover_file_in_torrent, search_direct_music_tracks_with_settings,
};
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::music_actions::save_track_to_disk_async;
use crate::music_bridge::push_music_ui_async;
use crate::music_search_helper::{read_music_search_creds, search_result_to_release};
pub use crate::music_search_helper::run_music_search_tab_action;
use crate::music_wave::play_specific_track;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_failover::{
    ensure_music_vpn_or_tor_proxy, resolve_active_vpn_socks5h, run_music_search_with_vpn_failover,
};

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
    crate::activity_traces::spawn_traced(ctrl, "Музыка", "Загрузка чарта / топа музыки", "Чарты", move |scope| async move {
        match mode {
            MusicTopMode::Chart => {
                let proxy = resolve_active_vpn_socks5h(&c);
                match fetch_music_chart(period, proxy.as_deref()).await {
                    Ok(items) => {
                        let cnt = items.len();
                        if let Ok(mut g) = c.music.top_chart.lock() { *g = items; }
                        scope.finish(torrserver_core::ActivityStatus::Success, format!("Загружено треков чарта: {cnt}"), "Чарты", "");
                    }
                    Err(err) => {
                        c.logger.warn(format!("Music chart load failed: {err}"));
                        show_toast(&c.runtime, &weak, err.clone());
                        scope.finish(torrserver_core::ActivityStatus::Error, "Чарт недоступен", "Чарты", err);
                    }
                }
            }
            MusicTopMode::TrackerReleases => {
                let (search_cfg, cookie, jacred_key) = read_music_search_creds(&c);
                let query = match period {
                    MusicTopPeriod::Day => "сборник mp3",
                    MusicTopPeriod::Week => "новинки музыки",
                    MusicTopPeriod::Month => "лучшие хиты",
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
    let chart_act = format!("Чарт-трек: {} — {}", item.artist, item.title);
    crate::activity_traces::spawn_traced(ctrl, "Музыка", chart_act, "Чарты", move |_scope| async move {
        let (search_cfg, cookie, jacred_key) = read_music_search_creds(&c);
        let (music_cfg, eng_cfg) = c
            .settings
            .lock()
            .map(|s| (s.music.clone(), s.engine.clone()))
            .unwrap_or_default();
        let query = clean_music_search_query(&item.artist, &item.title);
        let fallback_query = format!(
            "{} {}",
            strip_track_noise(&item.title),
            strip_track_noise(&item.artist)
        )
        .trim()
        .to_string();

        // Step 1: Fast keyless direct match honoring user-enabled providers & priority order.
        let proxy = resolve_active_vpn_socks5h(&c);
        let ytdlp = c.music.active_ytdlp_path(music_cfg.ytdlp_enabled);
        let direct = search_direct_music_tracks_with_settings(
            &query,
            MusicSearchFormat::Any,
            proxy.as_deref(),
            ytdlp.as_deref(),
            24,
            &music_cfg.providers,
        )
        .await;
        let mut direct_failed = direct.failed_providers.clone();
        let mut best_direct = direct
            .tracks
            .into_iter()
            .filter_map(|t| {
                let s = music_track_match_score(
                    &t.title,
                    &t.artist,
                    &t.file_name,
                    &item.title,
                    &item.artist,
                );
                (s > 0).then_some((s, t))
            })
            .max_by_key(|(s, _)| *s)
            .map(|(_, t)| t);

        if best_direct.is_none() {
            let proxy2 = if proxy.is_none() {
                ensure_music_vpn_or_tor_proxy(&c).await
            } else {
                proxy.clone()
            };
            let retry_query = if !fallback_query.is_empty() && fallback_query != query {
                fallback_query.as_str()
            } else {
                query.as_str()
            };
            if retry_query != query || proxy2 != proxy {
                let direct2 = search_direct_music_tracks_with_settings(
                    retry_query,
                    MusicSearchFormat::Any,
                    proxy2.as_deref(),
                    ytdlp.as_deref(),
                    24,
                    &music_cfg.providers,
                )
                .await;
                if !direct2.failed_providers.is_empty() {
                    direct_failed = direct2.failed_providers;
                }
                best_direct = direct2
                    .tracks
                    .into_iter()
                    .filter_map(|t| {
                        let s = music_track_match_score(
                            &t.title,
                            &t.artist,
                            &t.file_name,
                            &item.title,
                            &item.artist,
                        );
                        (s > 0).then_some((s, t))
                    })
                    .max_by_key(|(s, _)| *s)
                    .map(|(_, t)| t);
            }
        }

        if let Some(mut matched) = best_direct {
            if matched.cover_url.is_empty() && !item.cover_url.is_empty() {
                matched.cover_url = item.cover_url.clone();
            }
            matched.reason_label = format!("Чарт • {}", matched.source_provider);
            play_specific_track(&c, weak, matched, true);
            return;
        }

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

        for cand in candidates.into_iter().take(6) {
            let Some(hash) = extract_infohash_from_magnet(&cand.magnet) else {
                continue;
            };
            c.music.register_radio_hash(&hash);
            let enriched = build_magnet_with_trackers(&hash, &cand.title);
            if client.add_magnet(&enriched, Some(&cand.title), None).await.is_err() {
                continue;
            }
            let mut files = Vec::new();
            for _ in 0..10 {
                if let Ok(det) = fetch_torrent_details(&client, &hash).await {
                    if !det.files.is_empty() {
                        files = det.files;
                        break;
                    }
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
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
            if let Some(best) = tracks
                .iter()
                .filter_map(|t| {
                    let s = music_track_match_score(
                        &t.title,
                        &t.artist,
                        &t.file_name,
                        &item.title,
                        &item.artist,
                    );
                    (s > 0).then_some((s, t))
                })
                .max_by_key(|(s, _)| *s)
                .map(|(_, t)| t.clone())
            {
                play_specific_track(&c, weak, best, true);
                return;
            }
            // Do NOT fall back to unrelated track[0] — try the next candidate torrent.
            let _ = client.remove_torrent(&hash).await;
        }

        c.music.mark_loading(false);
        let msg = crate::music_fallback::format_provider_error_summary(
            &item.artist,
            &item.title,
            &direct_failed,
            Some("на трекерах совпадений нет"),
        );
        c.music.set_status(msg.clone());
        push_music_ui_async(&c, &weak);
        show_toast(&c.runtime, &weak, msg);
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
        for _ in 0..14 {
            if let Ok(det) = fetch_torrent_details(&client, &rel.hash).await {
                if !det.files.is_empty() {
                    files = det.files;
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(600)).await;
        }

        let mut tracks = if files.is_empty() {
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
        let active_q = c.music.search_query.lock().map(|g| g.clone()).unwrap_or_default();
        if !active_q.trim().is_empty() && tracks.len() > 1 {
            tracks.sort_by(|a, b| {
                let sb = music_query_track_relevance(&b.title, &b.artist, &b.file_name, &active_q);
                let sa = music_query_track_relevance(&a.title, &a.artist, &a.file_name, &active_q);
                sb.cmp(&sa)
            });
        }
        if tracks.is_empty() {
            show_toast(
                &c.runtime,
                &weak,
                "Пиры раздачи не отдали список треков (таймаут MatriX).",
            );
        }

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
