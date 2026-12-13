use chrono::Utc;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::{
    parse_track_metadata, MusicDiscoveryLevel, MusicQualityPref, MusicTrack,
};
use torrserver_infra::{discover_tv_renderers, download_audio_to_file, resolve_music_save_path};
use torrserver_platform::{
    open_directory_in_file_manager, pick_directory, resolve_portable_path, to_portable_path,
};
use torrserver_ui::slint::{self, ComponentHandle};
use torrserver_ui::{MainWindow, MusicState};

use crate::music_bridge::push_music_ui_async;
use crate::music_wave::{play_next_wave_track, play_specific_track, stop_tv_playback_async};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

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

pub fn wire_music_settings_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let m = ui.global::<MusicState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_auto_download_liked(move || {
            c.mutate_settings(|s| s.music.auto_download_liked = !s.music.auto_download_liked);
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_set_quality_pref(move |idx| {
            c.mutate_settings(|s| s.music.quality_pref = MusicQualityPref::from_index(idx));
            if let Ok(mut q) = c.music.queue.lock() {
                q.clear();
            }
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_set_discovery_level(move |idx| {
            c.mutate_settings(|s| s.music.discovery_level = MusicDiscoveryLevel::from_index(idx));
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_auto_pause_video(move || {
            c.mutate_settings(|s| s.music.auto_pause_on_video = !s.music.auto_pause_on_video);
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_pick_music_dir(move || {
            let root = c.storage.paths.root.clone();
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                if let Some(chosen) = pick_directory() {
                    let portable = to_portable_path(&root, &chosen);
                    c_bg.mutate_settings(|s| s.music.music_dir = portable);
                    push_music_ui_async(&c_bg, &w_bg);
                }
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_open_music_dir(move || {
            let dir = resolve_effective_music_dir(&c);
            let _ = fs::create_dir_all(&dir);
            if let Err(err) = open_directory_in_file_manager(&dir) {
                show_toast(&c.runtime, &w, err);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_reset_tastes(move || {
            let db = c.db.clone();
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let _ = db.clear_music_tastes();
                c_bg.music.refresh_from_db(&db);
                push_music_ui_async(&c_bg, &w_bg);
            });
            show_toast(&c.runtime, &w, "Профиль музыкальных вкусов сброшен");
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_clear_history(move || {
            let db = c.db.clone();
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let _ = db.clear_music_play_history();
                if let Ok(mut tr) = c_bg.music.tried_torrent_hashes.lock() {
                    tr.clear();
                }
                c_bg.music.refresh_from_db(&db);
                push_music_ui_async(&c_bg, &w_bg);
            });
            show_toast(&c.runtime, &w, "История прослушиваний очищена");
        });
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
    let (_, _, tags) = parse_track_metadata(&track.file_name, &track.torrent_title);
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
    let (_, _, tags) = parse_track_metadata(&track.file_name, &track.torrent_title);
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
    show_toast(&ctrl.runtime, &weak, "Трек скрыт, вкусы волны скорректированы");
    play_next_wave_track(ctrl, weak, false);
}

pub fn delete_saved_track_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    tid: String,
) {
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
                let c_db = Arc::clone(&c);
                let _ = tokio::task::spawn_blocking(move || {
                    let _ = db.set_music_track_saved_path(&tid, &ps);
                    c_db.music.refresh_from_db(&db);
                })
                .await;
                if let Ok(mut cur) = c.music.current_track.lock() {
                    if let Some(ref mut ct) = *cur {
                        if ct.id == track.id {
                            ct.saved_path = path_str;
                        }
                    }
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
