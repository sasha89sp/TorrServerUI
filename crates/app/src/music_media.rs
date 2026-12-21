use std::path::{Path, PathBuf};
use std::sync::Arc;
use torrserver_core::{
    audio_extension, audio_mime_for_filename, percent_encode_basic, EngineMode, MusicTrack,
};
#[cfg(not(target_os = "android"))]
use torrserver_core::{format_bytes, is_lossless_audio_filename};
use torrserver_infra::{
    apply_probe_to_track, cast_audio_to_renderer, decode_cover_bytes_to_rgba,
    detect_network_endpoints, download_audio_to_file_proxied_fallback,
    download_audio_to_file_with_progress, extract_dominant_ambient_rgb, fetch_itunes_track_cover,
    fetch_track_cover_rgba, is_proxied_cdn_stream, probe_audio_file_metadata,
    replay_gain_multiplier, resolve_direct_track_playback_url, sanitize_fs_segment, stop_renderer,
    MusicSyncBundle, WebDavClient,
};
use torrserver_platform::{AudioPlaybackState, OsMediaEvent};
#[cfg(not(target_os = "android"))]
use torrserver_ui::slint::SharedString;
use torrserver_ui::slint::{self, Color, ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};
use torrserver_ui::{MainWindow, MusicState};

use crate::music_bridge::push_music_ui_async;
use crate::music_discovery::sync_active_matrix_torrents;
use crate::music_wave::{play_next_wave_track, play_specific_track};
use crate::viewmodel::AppController;
use crate::vpn_failover::resolve_active_vpn_socks5h;

/// Probes an on-disk audio file with `lofty`, repairs CP1251 mojibake, updates DB/UI metadata,
/// loads embedded album art if available, and returns `(known_duration_ms, replay_gain_mult, has_cover)`.
pub async fn probe_and_apply_local_audio_metadata(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    track: &mut MusicTrack,
    path: PathBuf,
    gen: u64,
) -> (u64, f32, bool) {
    let replay_gain_on = ctrl
        .settings
        .lock()
        .map(|s| s.music.replay_gain_enabled)
        .unwrap_or(true);

    let probe_res = tokio::task::spawn_blocking(move || probe_audio_file_metadata(&path)).await;

    let mut has_embedded_cover = false;
    if let Ok(info) = probe_res {
        apply_probe_to_track(track, &info);
        if let Some(cover_bytes) = info.embedded_cover_bytes {
            let rgba_opt = tokio::task::spawn_blocking(move || {
                decode_cover_bytes_to_rgba(&cover_bytes, 240)
            })
            .await
            .ok()
            .flatten();
            if let Some((w, h, rgba)) = rgba_opt {
                if ctrl.music.current_generation() == gen {
                    has_embedded_cover = true;
                    let amb = extract_dominant_ambient_rgb(&rgba);
                    if let Ok(mut g) = ctrl.music.cover_ambient_rgb.lock() {
                        *g = amb;
                    }
                    ctrl.music.has_cover_ambient.store(true, std::sync::atomic::Ordering::SeqCst);
                    let w_ui = weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = w_ui.upgrade() {
                            let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&rgba, w, h);
                            let m = win.global::<MusicState>();
                            m.set_cover_image(Image::from_rgba8(buf));
                            m.set_has_cover(true);
                            m.set_has_cover_ambient(true);
                            m.set_cover_ambient_color(Color::from_rgb_u8(amb.0, amb.1, amb.2));
                        }
                    });
                }
            }
        }
        if let Ok(mut cur) = ctrl.music.current_track.lock() {
            if cur.as_ref().map(|t| t.id == track.id).unwrap_or(false) {
                *cur = Some(track.clone());
            }
        }
        let db = ctrl.db.clone();
        let tr_up = track.clone();
        let _ = tokio::task::spawn_blocking(move || db.upsert_music_track(&tr_up)).await;
    }

    let gain = replay_gain_multiplier(track.replay_gain_db, replay_gain_on);
    (track.duration_ms, gain, has_embedded_cover)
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
    let url = if !track.saved_path.trim().is_empty() && Path::new(&track.saved_path).is_file() {
        ctrl.downloads
            .lan_bridge
            .build_music_url(&track.id, &track.saved_path)
    } else if track.is_direct_provider() {
        let proxy = resolve_active_vpn_socks5h(ctrl);
        let ytdlp_en = ctrl.settings.lock().map(|s| s.music.ytdlp_enabled).unwrap_or(true);
        let ytdlp = ctrl.music.active_ytdlp_path(ytdlp_en);
        resolve_direct_track_playback_url(track, ytdlp.as_deref(), proxy.as_deref())
            .await
            .map(|(u, _)| u)
            .unwrap_or_else(|_| track.stream_url.clone())
    } else {
        let enc = percent_encode_basic(short_name);
        format!(
            "{base}/stream/{enc}?link={}&index={}&play",
            track.torrent_hash,
            track.file_id.max(1)
        )
    };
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
    offline_only: bool,
) {
    ctrl.music.has_cover_ambient.store(false, std::sync::atomic::Ordering::SeqCst);
    let w_clear = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_clear.upgrade() {
            let m = win.global::<MusicState>();
            m.set_has_cover(false);
            m.set_has_cover_ambient(false);
        }
    });
    if offline_only {
        return;
    }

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
        let amb = extract_dominant_ambient_rgb(&rgba);
        if let Ok(mut g) = c.music.cover_ambient_rgb.lock() {
            *g = amb;
        }
        c.music.has_cover_ambient.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                let m = win.global::<MusicState>();
                if !m.get_has_cover() {
                    let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&rgba, w, h);
                    m.set_cover_image(Image::from_rgba8(buf));
                    m.set_has_cover(true);
                    m.set_has_cover_ambient(true);
                    m.set_cover_ambient_color(Color::from_rgb_u8(amb.0, amb.1, amb.2));
                }
            }
        });
    });
}

pub fn spawn_prefetch_next_track(ctrl: &Arc<AppController>, gen: u64) {
    let next_opt = ctrl.music.queue.lock().ok().and_then(|q| q.front().cloned());
    let Some(next) = next_opt else {
        return;
    };
    if !next.saved_path.is_empty() && Path::new(&next.saved_path).is_file() {
        return;
    }
    #[cfg(target_os = "android")]
    if !next.is_direct_provider() && next.file_size > 25 * 1024 * 1024 {
        return;
    }
    if next.is_direct_provider() {
        let c = Arc::clone(ctrl);
        let dest = c
            .music
            .music_cache_dir
            .join(format!("next_{}.mp3", sanitize_fs_segment(&next.id)));
        ctrl.runtime.spawn(async move {
            let proxy = resolve_active_vpn_socks5h(&c);
            let ytdlp_en = c.settings.lock().map(|s| s.music.ytdlp_enabled).unwrap_or(true);
            let ytdlp = c.music.active_ytdlp_path(ytdlp_en);
            let Ok((url, ext)) = resolve_direct_track_playback_url(&next, ytdlp.as_deref(), proxy.as_deref()).await else {
                return;
            };
            if url.contains(".m3u8") || ext.eq_ignore_ascii_case("m3u8") {
                return;
            }
            let real_dest = dest.with_extension(ext);
            if download_audio_to_file_proxied_fallback(&url, &real_dest, proxy.as_deref())
                .await
                .is_ok()
            {
                if c.music.current_generation() == gen {
                    if let Ok(mut pf) = c.music.prefetched_file.lock() {
                        *pf = Some((next.id, real_dest));
                    }
                }
            }
        });
        return;
    }
    let cur_hash = ctrl
        .music
        .current_track
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|t| t.torrent_hash.clone()))
        .unwrap_or_default();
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
        if !next.torrent_hash.is_empty() && !next.magnet.is_empty() {
            c.music.register_radio_hash(&next.torrent_hash);
            let _ = client
                .add_magnet(&next.magnet, Some(&next.torrent_title), None)
                .await;
            sync_active_matrix_torrents(&c, &[cur_hash.as_str(), next.torrent_hash.as_str()]).await;
        }
        let c_chk = Arc::clone(&c);
        if download_audio_to_file_with_progress(
            &url,
            &dest,
            next.file_size,
            30,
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

#[cfg(not(target_os = "android"))]
pub async fn buffer_remote_track_desktop(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    track: &MusicTrack,
    stream_url: &str,
    gen: u64,
) -> Result<PathBuf, String> {
    let prefetched = ctrl.music.prefetched_file.lock().ok().and_then(|mut g| {
        if g.as_ref()
            .map(|(id, p)| id == &track.id && p.is_file())
            .unwrap_or(false)
        {
            g.take().map(|(_, p)| p)
        } else {
            None
        }
    });
    if let Some(p) = prefetched {
        return Ok(p);
    }

    let ext = audio_extension(&track.file_name);
    let safe_ext = if ext.is_empty() { "mp3" } else { ext.as_str() };
    let dest = ctrl
        .music
        .music_cache_dir
        .join(format!("{}.{safe_ext}", sanitize_fs_segment(&track.id)));
    let total_timeout = if is_lossless_audio_filename(&track.file_name) {
        45
    } else {
        26
    };
    if track.is_direct_provider() && is_proxied_cdn_stream(stream_url) {
        let proxy_opt = resolve_active_vpn_socks5h(ctrl);
        ctrl.music.set_status("Буферизация трека…");
        let w_ui = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_ui.upgrade() {
                win.global::<MusicState>()
                    .set_status_text(SharedString::from("Буферизация трека…"));
                win.global::<MusicState>().set_progress(0.25);
            }
        });
        download_audio_to_file_proxied_fallback(stream_url, &dest, proxy_opt.as_deref()).await?;
        return Ok(dest);
    }

    let c_chk = Arc::clone(ctrl);
    let c_prog = Arc::clone(ctrl);
    let w_prog = weak.clone();
    download_audio_to_file_with_progress(
        stream_url,
        &dest,
        track.file_size,
        total_timeout,
        move || c_chk.music.current_generation() != gen,
        move |written, total, speed_bps| {
            if c_prog.music.current_generation() != gen {
                return;
            }
            let frac = if total > 0 {
                (written as f32 / total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let status = if written == 0 {
                "Буферизация трека…".to_string()
            } else if total > 0 {
                let pct = (frac * 100.0).round() as u32;
                let spd = if speed_bps > 0 {
                    format!(" • {}/с", format_bytes(speed_bps))
                } else {
                    String::new()
                };
                format!(
                    "Буферизация: {pct}% • {} / {}{spd}",
                    format_bytes(written),
                    format_bytes(total)
                )
            } else {
                format!(
                    "Буферизация: {} • {}/с",
                    format_bytes(written),
                    format_bytes(speed_bps)
                )
            };
            c_prog.music.set_status(status.clone());
            let w_ui = w_prog.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w_ui.upgrade() {
                    let m = win.global::<MusicState>();
                    m.set_status_text(SharedString::from(status));
                    m.set_progress(frac);
                }
            });
        },
    )
    .await
    .map(|_| dest)
}

pub fn push_os_media_metadata(ctrl: &AppController, track: &MusicTrack) {
    if let Ok(mc) = ctrl.music.media_controls.lock() {
        if let Some(ref os_mc) = *mc {
            let cover = (!track.cover_url.trim().is_empty() && track.cover_url.starts_with("http"))
                .then_some(track.cover_url.as_str());
            os_mc.update_metadata(&track.title, &track.artist, track.duration_ms, cover);
        }
    }
}

pub fn handle_os_media_event(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    ev: OsMediaEvent,
) {
    match ev {
        OsMediaEvent::Play => {
            let st = ctrl.music.player.snapshot().state;
            if st == AudioPlaybackState::Paused {
                ctrl.music.player.resume();
                ctrl.music.set_status("Играет");
                push_music_ui_async(ctrl, weak);
            } else if ctrl.music.current_track.lock().ok().and_then(|g| g.clone()).is_none() {
                play_next_wave_track(ctrl, weak.clone(), false);
            }
        }
        OsMediaEvent::Pause => {
            ctrl.music.player.pause();
            ctrl.music.set_status("На паузе");
            push_music_ui_async(ctrl, weak);
        }
        OsMediaEvent::Toggle => {
            let st = ctrl.music.player.snapshot().state;
            if st == AudioPlaybackState::Playing {
                ctrl.music.player.pause();
                ctrl.music.set_status("На паузе");
                push_music_ui_async(ctrl, weak);
            } else if st == AudioPlaybackState::Paused {
                ctrl.music.player.resume();
                ctrl.music.set_status("Играет");
                push_music_ui_async(ctrl, weak);
            } else {
                play_next_wave_track(ctrl, weak.clone(), false);
            }
        }
        OsMediaEvent::Next => play_next_wave_track(ctrl, weak.clone(), true),
        OsMediaEvent::Previous => {
            let prev_opt = ctrl.music.session_history.lock().ok().and_then(|mut h| h.pop());
            if let Some(prev) = prev_opt {
                play_specific_track(ctrl, weak.clone(), prev, false);
            }
        }
        OsMediaEvent::Stop => {
            ctrl.music.bump_generation();
            ctrl.music.player.stop();
            ctrl.music.mark_loading(false);
            ctrl.music.set_status("Воспроизведение остановлено");
            push_music_ui_async(ctrl, weak);
        }
    }
}

/// Syncs music tastes, likes, dislikes, and «Мои треки» metadata via `music_sync.json`
/// without ever overwriting device-local `saved_path` entries.
pub async fn sync_music_bundle_over_webdav(
    ctrl: &Arc<AppController>,
    client: &WebDavClient,
) -> Option<&'static str> {
    if let Ok(Some(remote_bytes)) = client.get_bytes("music_sync.json").await {
        if let Ok(remote_bundle) = serde_json::from_slice::<MusicSyncBundle>(&remote_bytes) {
            let db = ctrl.db.clone();
            let c_bg = Arc::clone(ctrl);
            let _ = tokio::task::spawn_blocking(move || {
                let _ = db.merge_music_sync_bundle(&remote_bundle);
                c_bg.music.refresh_from_db(&db);
            })
            .await;
        }
    }
    let db = ctrl.db.clone();
    let local_bundle = tokio::task::spawn_blocking(move || db.export_music_sync_bundle().ok())
        .await
        .ok()
        .flatten()?;
    if local_bundle.tastes.is_empty()
        && local_bundle.tracks.is_empty()
        && local_bundle.custom_playlists.is_empty()
    {
        return None;
    }
    if let Ok(bytes) = serde_json::to_vec(&local_bundle) {
        if client.put_bytes("music_sync.json", bytes).await.is_ok() {
            return Some("music_sync.json");
        }
    }
    None
}
