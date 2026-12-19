use chrono::Utc;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::{parse_track_metadata, percent_encode_basic, EngineMode, MusicTrack};
use torrserver_infra::{
    detect_network_endpoints, discover_tv_renderers, download_audio_to_file,
    download_audio_to_file_proxied, resolve_direct_track_playback_url, resolve_music_save_path,
};
use torrserver_platform::{resolve_portable_path, reveal_in_file_manager, set_clipboard_text};
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::music_bridge::push_music_ui_async;
use crate::music_discovery::abandon_dead_torrent_and_clear_queue;
use crate::music_wave::{play_next_wave_track, play_specific_track, stop_tv_playback_async};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_failover::resolve_active_vpn_socks5h;

pub fn resolve_effective_music_dir(ctrl: &AppController) -> PathBuf {
    let raw = ctrl
        .settings
        .lock()
        .map(|s| s.music.music_dir.clone())
        .unwrap_or_default();
    if raw.trim().is_empty() {
        ctrl.storage.paths.downloads_dir.join("Music")
    } else {
        resolve_portable_path(&ctrl.storage.paths.root, &raw)
    }
}

pub fn toggle_track_like_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    mut track: MusicTrack,
) {
    let next_liked = !track.liked;
    track.liked = next_liked;
    if let Ok(mut cur) = ctrl.music.current_track.lock() {
        if let Some(ref mut ct) = *cur {
            if ct.id == track.id {
                ct.liked = next_liked;
            }
        }
    }
    let (_, _, mut tags) = parse_track_metadata(&track.file_name, &track.torrent_title);
    if !track.artist.trim().is_empty() && track.artist != "Неизвестный исполнитель" {
        tags.push(format!("artist:{}", track.artist.trim()));
    }
    let db = ctrl.db.clone();
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak.clone();
    let tid = track.id.clone();
    let tr_for_save = track.clone();
    let auto_dl = ctrl
        .settings
        .lock()
        .map(|s| s.music.auto_download_liked)
        .unwrap_or(false);
    let now = Utc::now().timestamp();

    ctrl.runtime.spawn_blocking(move || {
        let _ = db.set_music_track_liked(&tid, next_liked);
        for tag in tags {
            let delta = if next_liked {
                if tag.starts_with("artist:") { 4.0 } else { 3.0 }
            } else {
                -2.0
            };
            let _ = db.adjust_music_taste(&tag, delta, now);
        }
        if next_liked {
            if let Ok(mut ts) = c_bg.music.similar_artists_loaded_at.lock() {
                *ts = None;
            }
        }
        c_bg.music.refresh_from_db(&db);
        push_music_ui_async(&c_bg, &w_bg);
        if next_liked && auto_dl {
            save_track_to_disk_async(&c_bg, w_bg, tr_for_save);
        }
    });
}

pub fn dislike_track_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    track: MusicTrack,
) {
    let (_, _, mut tags) = parse_track_metadata(&track.file_name, &track.torrent_title);
    if !track.artist.trim().is_empty() && track.artist != "Неизвестный исполнитель" {
        tags.push(format!("artist:{}", track.artist.trim()));
    }
    let bad_hash = track.torrent_hash.clone();
    if !bad_hash.is_empty() {
        if let Ok(mut q) = ctrl.music.queue.lock() {
            q.retain(|t| t.torrent_hash != bad_hash);
        }
        let c_drop = Arc::clone(ctrl);
        let h_drop = bad_hash.clone();
        ctrl.runtime.spawn(async move {
            abandon_dead_torrent_and_clear_queue(&c_drop, &h_drop).await;
        });
    }

    let db = ctrl.db.clone();
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak.clone();
    let now = Utc::now().timestamp();
    ctrl.runtime.spawn_blocking(move || {
        let _ = db.set_music_track_disliked(&track.id, true);
        for tag in tags {
            let delta = if tag.starts_with("artist:") { -4.0 } else { -2.0 };
            let _ = db.adjust_music_taste(&tag, delta, now);
        }
        c_bg.music.refresh_from_db(&db);
        push_music_ui_async(&c_bg, &w_bg);
    });
    show_toast(&ctrl.runtime, &weak, "Трек и раздача скрыты, вкусы скорректированы");
    play_next_wave_track(ctrl, weak, false);
}

pub fn reveal_track_in_file_manager_action(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    saved_path: &str,
) {
    let p = Path::new(saved_path.trim());
    if saved_path.trim().is_empty() || !p.exists() {
        show_toast(&ctrl.runtime, weak, "Аудиофайл не найден на диске");
        return;
    }
    if let Err(err) = reveal_in_file_manager(p) {
        show_toast(&ctrl.runtime, weak, err);
    }
}

pub fn copy_track_magnet_action(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    magnet: &str,
) {
    let clean = magnet.trim();
    if clean.is_empty() {
        show_toast(&ctrl.runtime, weak, "Magnet-ссылка недоступна для этого трека");
        return;
    }
    match set_clipboard_text(clean) {
        Ok(()) => show_toast(&ctrl.runtime, weak, "Magnet-ссылка скопирована в буфер"),
        Err(err) => show_toast(&ctrl.runtime, weak, err),
    }
}

pub fn copy_track_lan_action(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    track: &MusicTrack,
) {
    let url = if !track.saved_path.trim().is_empty() && Path::new(&track.saved_path).is_file() {
        ctrl.downloads
            .lan_bridge
            .build_music_url(&track.id, &track.saved_path)
    } else if track.has_direct_url() {
        track.stream_url.clone()
    } else {
        let eng_cfg = ctrl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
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
        format!(
            "{base}/stream/{enc}?link={}&index={}&play",
            track.torrent_hash,
            track.file_id.max(1)
        )
    };
    match set_clipboard_text(&url) {
        Ok(()) => show_toast(&ctrl.runtime, weak, format!("LAN HTTP ссылка скопирована: {url}")),
        Err(err) => show_toast(&ctrl.runtime, weak, err),
    }
}

pub fn delete_saved_track_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    tid: String,
) {
    crate::downloads_rqbit::stop_music_track_seeding_sync_spawn(ctrl, &tid);
    let db = ctrl.db.clone();
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak.clone();
    ctrl.runtime.spawn_blocking(move || {
        if let Ok(Some(tr)) = db.get_music_track(&tid) {
            if !tr.saved_path.is_empty() {
                let _ = fs::remove_file(&tr.saved_path);
            }
            let _ = db.set_music_track_saved_path(&tid, "");
            if let Ok(mut cur) = c_bg.music.current_track.lock() {
                if let Some(ref mut ct) = *cur {
                    if ct.id == tid {
                        ct.saved_path.clear();
                    }
                }
            }
        }
        c_bg.music.refresh_from_db(&db);
        crate::lan_bridge_app::sync_lan_bridge_state(&c_bg);
        crate::downloads_worker::refresh_storage_usage_async(&c_bg, w_bg.clone());
        push_music_ui_async(&c_bg, &w_bg);
    });
    show_toast(&ctrl.runtime, &weak, "Сохранённый аудиофайл удалён с диска");
}

pub fn save_track_to_disk_async(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    track: MusicTrack,
) {
    if !track.saved_path.is_empty() && Path::new(&track.saved_path).is_file() {
        show_toast(&ctrl.runtime, &weak, "Трек уже сохранён на диск");
        return;
    }
    if ctrl
        .music
        .is_saving
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    push_music_ui_async(ctrl, &weak);

    let dest = resolve_music_save_path(&resolve_effective_music_dir(ctrl), &track);
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let cached_opt = {
            let cur_same = c
                .music
                .current_track
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|t| t.id == track.id))
                .unwrap_or(false);
            if cur_same {
                c.music.current_temp_file.lock().ok().and_then(|g| g.clone())
            } else {
                None
            }
        };

        let result: Result<PathBuf, String> = if let Some(src) = cached_opt.filter(|p| p.is_file()) {
            let d = dest.clone();
            tokio::task::spawn_blocking(move || {
                if let Some(parent) = d.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                fs::copy(&src, &d)
                    .map(|_| d)
                    .map_err(|e| format!("Не удалось скопировать трек: {e}"))
            })
            .await
            .map_err(|e| format!("Ошибка потока: {e}"))
            .and_then(|r| r)
        } else if track.is_direct_provider() {
            let proxy = resolve_active_vpn_socks5h(&c);
            let ytdlp_en = c.settings.lock().map(|s| s.music.ytdlp_enabled).unwrap_or(true);
            let ytdlp = c.music.active_ytdlp_path(ytdlp_en);
            match resolve_direct_track_playback_url(&track, ytdlp.as_deref(), proxy.as_deref()).await {
                Ok((url, _ext)) => download_audio_to_file_proxied(&url, &dest, proxy.as_deref())
                    .await
                    .map(|_| dest.clone()),
                Err(err) => Err(err),
            }
        } else {
            let eng_cfg = c.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
            let client = c.engine.build_client(&eng_cfg);
            if !track.torrent_hash.is_empty() && !track.magnet.is_empty() {
                c.music.register_radio_hash(&track.torrent_hash);
                let _ = client
                    .add_magnet(&track.magnet, Some(&track.torrent_title), None)
                    .await;
            }
            let url = client.build_stream_url(&track.torrent_hash, track.file_id, &track.file_name);
            download_audio_to_file(&url, &dest, || false)
                .await
                .map(|_| dest.clone())
        };

        c.music.is_saving.store(false, Ordering::SeqCst);
        match result {
            Ok(saved_file) => {
                let path_str = saved_file.display().to_string();
                let db = c.db.clone();
                let tid = track.id.clone();
                let ps = path_str.clone();
                let tr_save = track.clone();
                let c_db = Arc::clone(&c);
                let mut tr_seeded = track.clone();
                tr_seeded.saved_path = path_str.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    let _ = db.upsert_music_track(&tr_save);
                    let _ = db.set_music_track_saved_path(&tid, &ps);
                    c_db.music.refresh_from_db(&db);
                    crate::lan_bridge_app::sync_lan_bridge_state(&c_db);
                })
                .await;
                if let Ok(mut cur) = c.music.current_track.lock() {
                    if let Some(ref mut ct) = *cur {
                        if ct.id == track.id {
                            ct.saved_path = path_str;
                        }
                    }
                }
                crate::downloads_worker::refresh_storage_usage_async(&c, weak.clone());
                let dl_cfg = c.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
                if crate::downloads_rqbit::can_seed_automatically(&dl_cfg) {
                    crate::downloads_rqbit::spawn_music_track_seeding(&c, weak.clone(), tr_seeded, false);
                }
                show_toast(&c.runtime, &weak, format!("Трек сохранён: {}", track.title));
            }
            Err(err) => {
                show_toast(&c.runtime, &weak, format!("Не удалось сохранить трек: {err}"));
            }
        }
        push_music_ui_async(&c, &weak);
    });
}

pub fn toggle_tv_cast_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let currently_on = ctrl.music.tv_cast_enabled.load(Ordering::SeqCst);
    if currently_on {
        ctrl.music.tv_cast_enabled.store(false, Ordering::SeqCst);
        stop_tv_playback_async(ctrl);
        ctrl.music.set_status("Передача на ТВ отключена");
        push_music_ui_async(ctrl, &weak);
        if let Some(track) = ctrl.music.current_track.lock().ok().and_then(|g| g.clone()) {
            play_specific_track(ctrl, weak, track, false);
        }
        return;
    }

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let pref = c
            .settings
            .lock()
            .map(|s| s.downloads.preferred_tv_udn.trim().to_string())
            .unwrap_or_default();
        let existing = c.downloads.tv_devices.lock().ok().and_then(|l| {
            l.iter()
                .find(|d| !pref.is_empty() && (d.udn == pref || d.host_ip == pref))
                .or_else(|| l.first())
                .cloned()
        });
        let tv_opt = if existing.is_some() {
            existing
        } else {
            show_toast(&c.runtime, &weak, "Поиск Smart TV / DLNA колонок в сети…");
            let found = discover_tv_renderers(2300).await;
            let first = found.first().cloned();
            if let Ok(mut g) = c.downloads.tv_devices.lock() {
                *g = found;
            }
            first
        };

        let Some(tv) = tv_opt else {
            show_toast(
                &c.runtime,
                &weak,
                "Smart TV с DLNA не найден. Проверьте Wi-Fi и что ТВ включён.",
            );
            return;
        };

        c.music.player.stop();
        if let Ok(mut d) = c.music.tv_device.lock() {
            *d = Some(tv.clone());
        }
        c.music.tv_cast_enabled.store(true, Ordering::SeqCst);
        push_music_ui_async(&c, &weak);
        show_toast(
            &c.runtime,
            &weak,
            format!("Музыка переключена на «{}»", tv.friendly_name),
        );

        let cur = c.music.current_track.lock().ok().and_then(|g| g.clone());
        if let Some(track) = cur {
            play_specific_track(&c, weak, track, false);
        } else {
            play_next_wave_track(&c, weak, false);
        }
    });
}
