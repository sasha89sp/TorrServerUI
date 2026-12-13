use chrono::Utc;
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
#[cfg(not(target_os = "android"))]
use torrserver_core::audio_extension;
use torrserver_core::{
    audio_mime_for_filename, build_magnet_with_trackers, extract_infohash_from_magnet,
    is_rejected_music_torrent, parse_track_metadata, percent_encode_basic, pick_next_wave_query,
    track_dedup_key, EngineMode, MusicMood, MusicTrack,
};
#[cfg(not(target_os = "android"))]
use torrserver_infra::{download_audio_to_file_with_progress, sanitize_fs_segment};
use torrserver_infra::{
    cast_audio_to_renderer, detect_network_endpoints, extract_playable_tracks_from_torrent,
    fetch_itunes_track_cover, fetch_torrent_details, fetch_track_cover_rgba,
    find_cover_file_in_torrent, stop_renderer,
};
use torrserver_ui::slint::{self, ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};
use torrserver_ui::{MainWindow, MusicState};

use crate::music_bridge::push_music_ui_async;
use crate::viewmodel::AppController;
use crate::vpn_failover::run_search_with_vpn_failover;

pub async fn discover_and_fill_wave_queue(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    gen: u64,
) -> Result<(), String> {
    let mood = ctrl
        .music
        .active_mood
        .lock()
        .map(|g| *g)
        .unwrap_or(MusicMood::All);
    let tastes = ctrl.music.tastes.lock().map(|g| g.clone()).unwrap_or_default();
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
            db.list_recent_music_keys(120).unwrap_or_default(),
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

    for attempt in 0..3 {
        if ctrl.music.current_generation() != gen {
            return Err("cancelled".to_string());
        }
        let seed = ctrl.music.next_seed();
        let (query, reason) = pick_next_wave_query(mood, &tastes, music_cfg.discovery_level, seed);
        ctrl.music.set_status(format!("Ищем музыкальный сборник ({})…", attempt + 1));
        push_music_ui_async(ctrl, weak);

        let outcome = run_search_with_vpn_failover(
            ctrl,
            weak,
            &search_cfg,
            &cookie,
            &jacred_key,
            &query,
        )
        .await;

        let mut candidates: Vec<_> = outcome
            .results
            .into_iter()
            .filter(|r| !r.magnet.trim().is_empty())
            .filter(|r| !is_rejected_music_torrent(&r.title))
            .filter(|r| r.size_bytes == 0 || r.size_bytes <= 1_800_000_000)
            .collect();
        let healthy_count = candidates.iter().filter(|r| r.seeds >= 3).count();
        if healthy_count > 0 {
            candidates.retain(|r| r.seeds >= 3);
        } else {
            candidates.retain(|r| r.seeds >= 1);
        }
        // Prefer compact packs (<= 900 MB) with the highest seed count so MatriX starts streaming immediately.
        candidates.sort_by(|a, b| {
            let a_compact = a.size_bytes > 0 && a.size_bytes <= 900_000_000;
            let b_compact = b.size_bytes > 0 && b.size_bytes <= 900_000_000;
            b_compact.cmp(&a_compact).then_with(|| b.seeds.cmp(&a.seeds))
        });

        let tried = ctrl
            .music
            .tried_torrent_hashes
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();

        for cand in candidates.into_iter().take(6) {
            if ctrl.music.current_generation() != gen {
                return Err("cancelled".to_string());
            }
            let Some(hash) = extract_infohash_from_magnet(&cand.magnet) else {
                continue;
            };
            if tried.contains(&hash) {
                continue;
            }
            if let Ok(mut tr) = ctrl.music.tried_torrent_hashes.lock() {
                tr.insert(hash.clone());
            }

            // Register radio hash BEFORE adding to MatriX so TorrentsView never shows it.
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
            for _ in 0..7 {
                if ctrl.music.current_generation() != gen {
                    return Err("cancelled".to_string());
                }
                if let Ok(det) = fetch_torrent_details(&client, &hash).await {
                    if !det.files.is_empty() {
                        files = det.files;
                        break;
                    }
                }
                tokio::time::sleep(Duration::from_millis(650)).await;
            }
            if files.is_empty() {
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

            // Deterministic rotation so repeated compilations start on varied tracks.
            let rot = (ctrl.music.next_seed() as usize) % playable.len();
            playable.rotate_left(rot);
            playable.truncate(14);

            let prev_hash = ctrl
                .music
                .active_torrent_hash
                .lock()
                .ok()
                .and_then(|mut g| g.replace(hash.clone()));
            if let Some(old_h) = prev_hash {
                if old_h != hash {
                    let _ = client.remove_torrent(&old_h).await;
                }
            }

            if let Ok(mut q) = ctrl.music.queue.lock() {
                q.clear();
                for t in playable {
                    q.push_back(t);
                }
            }
            return Ok(());
        }
    }

    Err("Не удалось найти живые музыкальные раздачи. Проверьте MatriX и трекеры.".to_string())
}

pub async fn play_track_on_tv(ctrl: &Arc<AppController>, track: &MusicTrack) -> Result<(), String> {
    let dev = ctrl
        .music
        .tv_device
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Smart TV не выбран.".to_string())?;
    let eng_cfg = ctrl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
    let client = ctrl.engine.build_client(&eng_cfg);
    if !track.torrent_hash.is_empty() && !track.magnet.is_empty() {
        ctrl.music.register_radio_hash(&track.torrent_hash);
        let _ = client
            .add_magnet(&track.magnet, Some(&track.torrent_title), None)
            .await;
    }

    // Prefer Smart LAN Bridge when running (adds DLNA headers), otherwise fall back to Remote or local MatriX LAN IP.
    let base = if ctrl.downloads.lan_bridge.is_running() {
        ctrl.downloads.lan_bridge.build_base_url()
    } else if eng_cfg.mode == EngineMode::Remote && !eng_cfg.remote_url.trim().is_empty() {
        eng_cfg.remote_url.trim().trim_end_matches('/').to_string()
    } else {
        let ep = detect_network_endpoints(eng_cfg.port);
        ep.lan_url.unwrap_or(ep.local_url)
    };
    let short_name = Path::new(&track.file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("track.mp3");
    let enc = percent_encode_basic(short_name);
    let url = format!(
        "{base}/stream/{enc}?link={}&index={}&play",
        track.torrent_hash,
        track.file_id.max(1)
    );
    let mime = audio_mime_for_filename(short_name);
    let cover = (!track.cover_url.trim().is_empty() && track.cover_url.starts_with("http"))
        .then_some(track.cover_url.as_str());

    cast_audio_to_renderer(&dev, &url, &track.title, Some(&track.artist), mime, cover).await
}

pub fn stop_tv_playback_async(ctrl: &Arc<AppController>) {
    let dev_opt = ctrl.music.tv_device.lock().ok().and_then(|g| g.clone());
    if let Some(dev) = dev_opt {
        ctrl.runtime.spawn(async move {
            let _ = stop_renderer(&dev).await;
        });
    }
}

pub fn spawn_cover_art_loader(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    track: MusicTrack,
    gen: u64,
) {
    let w_clear = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_clear.upgrade() {
            win.global::<MusicState>().set_has_cover(false);
        }
    });

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let url = if !track.cover_url.trim().is_empty() {
            Some(track.cover_url.clone())
        } else {
            fetch_itunes_track_cover(&track.artist, &track.title).await
        };
        let Some(img_url) = url else {
            return;
        };
        let Some((w, h, rgba)) = fetch_track_cover_rgba(&img_url, 240).await else {
            return;
        };
        if c.music.current_generation() != gen {
            return;
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&rgba, w, h);
                let m = win.global::<MusicState>();
                m.set_cover_image(Image::from_rgba8(buf));
                m.set_has_cover(true);
            }
        });
    });
}

#[cfg(not(target_os = "android"))]
pub fn spawn_prefetch_next_track(ctrl: &Arc<AppController>, gen: u64) {
    let next_opt = ctrl.music.queue.lock().ok().and_then(|q| q.front().cloned());
    let Some(next) = next_opt else {
        return;
    };
    if !next.saved_path.is_empty() && Path::new(&next.saved_path).is_file() {
        return;
    }
    let eng_cfg = ctrl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
    let client = ctrl.engine.build_client(&eng_cfg);
    let url = client.build_stream_url(&next.torrent_hash, next.file_id, &next.file_name);
    let ext = audio_extension(&next.file_name);
    let safe_ext = if ext.is_empty() { "mp3" } else { ext.as_str() };
    let dest = ctrl
        .music
        .music_cache_dir
        .join(format!("next_{}.{safe_ext}", sanitize_fs_segment(&next.id)));

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let c_chk = Arc::clone(&c);
        if download_audio_to_file_with_progress(
            &url,
            &dest,
            next.file_size,
            32,
            move || c_chk.music.current_generation() != gen,
            |_, _, _| {},
        )
        .await
        .is_ok()
        {
            if let Ok(mut pf) = c.music.prefetched_file.lock() {
                *pf = Some((next.id, dest));
            }
        }
    });
}

/// Drops a dead/stalled radio torrent from MatriX and removes its remaining queued tracks so
/// the next skip jumps straight to a fresh, healthy torrent instead of retrying the same swarm.
pub async fn abandon_dead_torrent_and_clear_queue(ctrl: &Arc<AppController>, bad_hash: &str) {
    let hash_low = bad_hash.trim().to_ascii_lowercase();
    if hash_low.is_empty() {
        return;
    }
    if let Ok(mut q) = ctrl.music.queue.lock() {
        q.retain(|t| t.torrent_hash != hash_low);
    }
    if let Ok(mut active) = ctrl.music.active_torrent_hash.lock() {
        if active.as_deref() == Some(hash_low.as_str()) {
            *active = None;
        }
    }
    if let Ok(mut tr) = ctrl.music.tried_torrent_hashes.lock() {
        tr.insert(hash_low.clone());
    }
    let eng_cfg = ctrl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
    let client = ctrl.engine.build_client(&eng_cfg);
    let _ = tokio::time::timeout(Duration::from_millis(1500), client.remove_torrent(&hash_low)).await;
}

pub fn apply_fast_skip_penalty_if_needed(ctrl: &Arc<AppController>) {
    let elapsed_short = ctrl
        .music
        .track_started_at
        .lock()
        .ok()
        .and_then(|g| *g)
        .map(|t| t.elapsed() < Duration::from_secs(10))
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
    let (_, _, tags) = parse_track_metadata(&track.file_name, &track.torrent_title);
    let db = ctrl.db.clone();
    let now = Utc::now().timestamp();
    ctrl.runtime.spawn_blocking(move || {
        for tag in tags {
            let _ = db.adjust_music_taste(&tag, -0.5, now);
        }
    });
}

/// Drops any active temporary radio compilation from MatriX when shutting down.
pub fn drop_active_radio_torrent_sync(ctrl: &AppController) {
    let hash_opt = ctrl
        .music
        .active_torrent_hash
        .lock()
        .ok()
        .and_then(|mut g| g.take());
    let Some(hash) = hash_opt else {
        return;
    };
    let eng_cfg = ctrl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
    let client = ctrl.engine.build_client(&eng_cfg);
    let _ = ctrl.runtime.block_on(async move {
        let _ = tokio::time::timeout(Duration::from_millis(800), client.remove_torrent(&hash)).await;
    });
}
