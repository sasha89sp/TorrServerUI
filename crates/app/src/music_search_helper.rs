use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::{
    build_magnet_with_trackers, extract_infohash_from_magnet, is_rejected_music_torrent,
    rutor_music_category_id, rutracker_forum_ids_for_genre, MusicGenre, MusicLanguageFilter,
    MusicReleaseItem, MusicSearchFormat, SearchResult, SearchSettings,
};
use torrserver_infra::{
    lookup_music_track_context, music_provider_health_summary, search_direct_music_tracks_with_settings,
};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, MusicState};

use crate::music_bridge::push_music_ui_async;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_failover::{resolve_active_vpn_socks5h, run_music_search_with_vpn_failover};

pub(crate) fn read_music_search_creds(ctrl: &AppController) -> (SearchSettings, String, String) {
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

pub(crate) fn search_result_to_release(r: SearchResult) -> Option<MusicReleaseItem> {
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

/// Runs music torrent search for the «Поиск» tab with smart track -> artist/album resolution
/// and non-destructive local MP3/FLAC format filtering.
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
        if let Ok(mut d) = ctrl.music.direct_search_tracks.lock() {
            d.clear();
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
    ctrl.music.set_status(format!("Ищем музыку: «{q}»…"));
    if let Ok(mut exp) = ctrl.music.expanded_release_id.lock() {
        exp.clear();
    }
    push_music_ui_async(ctrl, &weak);

    let c = Arc::clone(ctrl);
    crate::activity_traces::spawn_traced(ctrl, "Музыка", format!("Поиск музыки: {q}"), "Поиск", move |scope| async move {
        let (search_cfg, cookie, jacred_key) = read_music_search_creds(&c);
        let rt_forums = rutracker_forum_ids_for_genre(MusicGenre::All, MusicLanguageFilter::Any);
        let rutor_cat = rutor_music_category_id();
        let mut merged: Vec<SearchResult> = Vec::new();
        let mut seen_hashes: HashSet<String> = HashSet::new();
        let proxy_d = resolve_active_vpn_socks5h(&c);
        let music_cfg = c.settings.lock().map(|s| s.music.clone()).unwrap_or_default();
        let ytdlp = c.music.active_ytdlp_path(music_cfg.ytdlp_enabled);
        let (primary, direct_outcome) = tokio::join!(
            run_music_search_with_vpn_failover(&c, weak.clone(), &search_cfg, &cookie, &jacred_key, &q, rt_forums, rutor_cat),
            search_direct_music_tracks_with_settings(&q, fmt, proxy_d.as_deref(), ytdlp.as_deref(), 24, &music_cfg.providers),
        );
        torrserver_infra::trace_step("Музыка", if primary.results.is_empty() { torrserver_core::ActivityStatus::Skipped } else { torrserver_core::ActivityStatus::Success }, "Трекеры (поиск)", "Трекеры", format!("{} релизов", primary.results.len()));
        torrserver_infra::trace_step("Музыка", if direct_outcome.tracks.is_empty() { torrserver_core::ActivityStatus::Skipped } else { torrserver_core::ActivityStatus::Success }, "Прямые аудио-источники", "Аудио", format!("{} треков", direct_outcome.tracks.len()));
        let _ = &scope;
        push_unique_music_results(&mut merged, &mut seen_hashes, primary.results);
        let direct_count = direct_outcome.tracks.len();
        if let Ok(mut d) = c.music.direct_search_tracks.lock() {
            *d = direct_outcome.tracks;
        }
        let health_txt = music_provider_health_summary();
        if !health_txt.is_empty() {
            let w_h = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w_h.upgrade() {
                    win.global::<MusicState>()
                        .set_provider_health_text(SharedString::from(health_txt));
                }
            });
        }
        if direct_count > 0 {
            push_music_ui_async(&c, &weak);
        }

        let mut context_note: Option<String> = None;

        // Step 2: If few hits (trackers index albums/discographies, not song titles), resolve Artist + Album.
        if merged.len() < 3 {
            let proxy = resolve_active_vpn_socks5h(&c);
            if let Some(ctx) = lookup_music_track_context(&q, proxy.as_deref()).await {
                if !ctx.album.is_empty() {
                    let album_q = format!("{} {}", ctx.artist, ctx.album);
                    if !album_q.eq_ignore_ascii_case(&q) {
                        let res = run_music_search_with_vpn_failover(
                            &c, weak.clone(), &search_cfg, &cookie, &jacred_key, &album_q, rt_forums, rutor_cat,
                        )
                        .await;
                        push_unique_music_results(&mut merged, &mut seen_hashes, res.results);
                    }
                }
                if merged.len() < 3 && !ctx.artist.eq_ignore_ascii_case(&q) {
                    let res = run_music_search_with_vpn_failover(
                        &c, weak.clone(), &search_cfg, &cookie, &jacred_key, &ctx.artist, rt_forums, rutor_cat,
                    )
                    .await;
                    push_unique_music_results(&mut merged, &mut seen_hashes, res.results);
                }
                if !merged.is_empty() {
                    let album_label = if ctx.album.is_empty() {
                        ctx.title.as_str()
                    } else {
                        ctx.album.as_str()
                    };
                    context_note = Some(format!(
                        "По треку найдены раздачи: {} — {}",
                        ctx.artist, album_label
                    ));
                }
            }
        }

        // Step 3: Offline P2P index + first-word token fallback if still empty.
        if merged.is_empty() {
            let (c_idx, q_idx) = (Arc::clone(&c), q.clone());
            let offline = tokio::task::spawn_blocking(move || c_idx.p2p.search_music_fallback(&q_idx, true, 30))
                .await
                .unwrap_or_default();
            push_unique_music_results(&mut merged, &mut seen_hashes, offline);
        }
        if merged.is_empty() {
            let tokens: Vec<&str> = q.split_whitespace().collect();
            if tokens.len() >= 2 {
                let shorter = tokens[0];
                if shorter.chars().count() >= 3 {
                    let res = run_music_search_with_vpn_failover(
                        &c, weak.clone(), &search_cfg, &cookie, &jacred_key, shorter, rt_forums, rutor_cat,
                    )
                    .await;
                    push_unique_music_results(&mut merged, &mut seen_hashes, res.results);
                }
            }
        }

        let all_releases: Vec<MusicReleaseItem> = merged
            .into_iter()
            .filter_map(search_result_to_release)
            .collect();

        let mut filtered: Vec<MusicReleaseItem> = all_releases
            .iter()
            .filter(|r| matches_format(&r.title, fmt))
            .cloned()
            .collect();

        let format_fallback_used = filtered.is_empty() && !all_releases.is_empty();
        if format_fallback_used {
            filtered = all_releases;
        }

        filtered.sort_by(|a, b| {
            let a_exact = is_exact_format_match(&a.title, fmt);
            let b_exact = is_exact_format_match(&b.title, fmt);
            b_exact
                .cmp(&a_exact)
                .then_with(|| b.seeds.cmp(&a.seeds))
        });
        filtered.truncate(40);

        let count = filtered.len();
        let status_msg = if count == 0 && direct_count == 0 {
            format!("По запросу «{q}» ничего не найдено")
        } else if direct_count > 0 && count == 0 {
            format!("Найдено треков: {direct_count}")
        } else if let Some(note) = context_note {
            format!("{note} ({count})")
        } else if format_fallback_used {
            format!("Треков: {direct_count} • точных {} нет — все раздачи ({count})", fmt.label())
        } else {
            format!("Найдено треков: {direct_count} • раздач: {count}")
        };
        if (count == 0 && direct_count == 0) || format_fallback_used {
            show_toast(&c.runtime, &weak, status_msg.clone());
        }

        if let Ok(mut g) = c.music.search_releases.lock() {
            *g = filtered;
        }
        c.music.set_status(status_msg);
        c.music.search_loading.store(false, Ordering::SeqCst);
        push_music_ui_async(&c, &weak);
    });
}

fn push_unique_music_results(
    out: &mut Vec<SearchResult>,
    seen: &mut HashSet<String>,
    items: Vec<SearchResult>,
) {
    for r in items {
        if r.magnet.trim().is_empty() || is_rejected_music_torrent(&r.title) {
            continue;
        }
        let Some(hash) = extract_infohash_from_magnet(&r.magnet) else {
            continue;
        };
        if seen.insert(hash) {
            out.push(r);
        }
    }
}

fn matches_format(title: &str, fmt: MusicSearchFormat) -> bool {
    let l = title.to_lowercase();
    match fmt {
        MusicSearchFormat::Any => true,
        MusicSearchFormat::Mp3 => {
            l.contains("mp3")
                || (!l.contains("flac") && !l.contains("lossless") && !l.contains("hi-res") && !l.contains("alac"))
        }
        MusicSearchFormat::Flac => {
            l.contains("flac") || l.contains("lossless") || l.contains("hi-res") || l.contains("alac") || l.contains("ape")
        }
    }
}

fn is_exact_format_match(title: &str, fmt: MusicSearchFormat) -> bool {
    let l = title.to_lowercase();
    match fmt {
        MusicSearchFormat::Any => false,
        MusicSearchFormat::Mp3 => l.contains("mp3") || l.contains("320"),
        MusicSearchFormat::Flac => l.contains("flac") || l.contains("lossless") || l.contains("hi-res"),
    }
}
