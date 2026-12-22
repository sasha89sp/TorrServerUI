use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::{
    format_bytes, format_music_duration, format_taste_summary_ru, MusicDiscoveryLevel,
    MusicQualityPref,
};
use torrserver_infra::replay_gain_multiplier;
use torrserver_platform::{
    open_directory_in_file_manager, pick_directory, to_portable_path, AudioPlaybackState,
};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    MainWindow, MusicChartRow, MusicQueueRow, MusicReleaseRow, MusicReleaseTrackRow, MusicState,
    MusicTrackRow,
};

pub use crate::music_actions::resolve_effective_music_dir;
pub use crate::music_bridge_wire::wire_music_callbacks;
use crate::music_wave::stop_tv_playback_async;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn sync_music_ui(ctrl: &AppController, ui: &MainWindow) {
    let m = ui.global::<MusicState>();
    let cfg = ctrl
        .settings
        .lock()
        .map(|s| s.music.clone())
        .unwrap_or_default();
    ctrl.music
        .player
        .set_pause_on_device_change(cfg.pause_on_headphone_unplug);

    let cur = ctrl.music.current_track.lock().ok().and_then(|g| g.clone());
    let snap = ctrl.music.player.snapshot();
    let tv_on = ctrl.music.tv_cast_enabled.load(Ordering::SeqCst);
    let loading = ctrl.music.is_loading.load(Ordering::SeqCst);
    let saving = ctrl.music.is_saving.load(Ordering::SeqCst);
    let status = ctrl.music.status_text.lock().map(|g| g.clone()).unwrap_or_default();
    let wf = ctrl.music.wave_filter.lock().map(|g| g.clone()).unwrap_or_default();
    let tastes = ctrl.music.tastes.lock().map(|g| g.clone()).unwrap_or_default();
    let lib = ctrl.music.library.lock().map(|g| g.clone()).unwrap_or_default();
    let can_prev = ctrl.music.session_history.lock().map(|g| !g.is_empty()).unwrap_or(false);
    let tv_lbl = ctrl
        .music
        .tv_device
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|d| d.friendly_name.clone()))
        .unwrap_or_default();
    let cur_id = cur.as_ref().map(|t| t.id.clone()).unwrap_or_default();

    m.set_has_track(cur.is_some());
    m.set_is_loading(loading);
    m.set_is_playing(if tv_on {
        cur.is_some() && !loading
    } else {
        snap.state == AudioPlaybackState::Playing
    });
    m.set_is_paused(!tv_on && snap.state == AudioPlaybackState::Paused);
    m.set_status_text(SharedString::from(status));
    m.set_subtab(ctrl.music.subtab.load(Ordering::SeqCst) as i32);
    m.set_active_mood(wf.genre.as_index());
    m.set_active_subgenre(wf.subgenre.as_index());
    m.set_subgenres_expanded(ctrl.music.subgenres_expanded.load(Ordering::SeqCst));
    m.set_active_language(wf.language.as_index());
    m.set_active_vibe(wf.vibe.as_index());
    m.set_active_familiarity(wf.familiarity.as_index());
    m.set_can_go_prev(can_prev);
    m.set_muted(ctrl.music.muted.load(Ordering::SeqCst));
    m.set_volume(ctrl.music.volume.lock().map(|g| *g).unwrap_or(cfg.volume));
    m.set_tv_cast_enabled(tv_on);
    m.set_tv_device_label(SharedString::from(tv_lbl));
    m.set_track_saving(saving);

    if let Some(ref tr) = cur {
        let is_saved = !tr.saved_path.is_empty() && Path::new(&tr.saved_path).is_file();
        m.set_track_id(SharedString::from(tr.id.as_str()));
        m.set_track_title(SharedString::from(tr.title.as_str()));
        m.set_track_artist(SharedString::from(tr.artist.as_str()));
        m.set_track_genre(SharedString::from(tr.genre.as_str()));
        m.set_track_reason(SharedString::from(tr.reason_label.as_str()));
        m.set_track_quality_badge(SharedString::from(tr.format_quality_badge()));
        m.set_track_format_short(SharedString::from(tr.format_short_badge()));
        m.set_track_is_hires(tr.is_hires_or_flac());
        m.set_track_liked(tr.liked);
        m.set_track_saved(is_saved);
        if tr.duration_ms > 0 && snap.duration_ms == 0 {
            m.set_duration_text(SharedString::from(format_music_duration(tr.duration_ms)));
        }
    } else {
        m.set_track_id(SharedString::default());
        m.set_track_title(SharedString::from("Моя волна"));
        m.set_track_artist(SharedString::from("Персональное радио на основе ваших вкусов"));
        m.set_track_genre(SharedString::default());
        m.set_track_reason(SharedString::default());
        m.set_track_quality_badge(SharedString::default());
        m.set_track_format_short(SharedString::default());
        m.set_track_is_hires(false);
        m.set_track_liked(false);
        m.set_track_saved(false);
        m.set_has_cover(false);
        m.set_progress(0.0);
        m.set_position_text(SharedString::from("0:00"));
        m.set_duration_text(SharedString::from("0:00"));
    }

    m.set_taste_summary(SharedString::from(format_taste_summary_ru(&tastes)));
    m.set_library_count(lib.len() as i32);
    let seeding_ids: std::collections::HashSet<String> = ctrl
        .downloads
        .music_seeding_tasks
        .lock()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    let rqbit_ok = ctrl.downloads.rqbit.is_available();
    let lib_rows: Vec<MusicTrackRow> = lib
        .iter()
        .map(|t| {
            let is_saved = !t.saved_path.is_empty() && Path::new(&t.saved_path).is_file();
            let has_hash = !t.torrent_hash.trim().is_empty();
            MusicTrackRow {
                id: SharedString::from(t.id.as_str()),
                title: SharedString::from(t.title.as_str()),
                artist: SharedString::from(t.artist.as_str()),
                genre: SharedString::from(t.genre.as_str()),
                format_badge: SharedString::from(t.format_short_badge()),
                size_text: SharedString::from(if t.file_size > 0 {
                    format_bytes(t.file_size)
                } else {
                    String::new()
                }),
                liked: t.liked,
                saved: is_saved,
                has_magnet: !t.magnet.trim().is_empty() && has_hash,
                seeding: seeding_ids.contains(&t.id),
                can_seed: rqbit_ok && is_saved && has_hash,
                playing: !cur_id.is_empty() && t.id == cur_id,
            }
        })
        .collect();
    m.set_library_tracks(ModelRc::new(VecModel::from(lib_rows)));

    let queue_rows: Vec<MusicQueueRow> = ctrl
        .music
        .queue
        .lock()
        .map(|q| {
            q.iter()
                .take(24)
                .map(|t| MusicQueueRow {
                    id: SharedString::from(t.id.as_str()),
                    title: SharedString::from(t.title.as_str()),
                    artist: SharedString::from(t.artist.as_str()),
                    format_tag: SharedString::from(t.format_short_badge()),
                    size_text: SharedString::from(if t.file_size > 0 {
                        format_bytes(t.file_size)
                    } else {
                        String::new()
                    }),
                })
                .collect()
        })
        .unwrap_or_default();
    m.set_queue_tracks(ModelRc::new(VecModel::from(queue_rows)));

    crate::music_bridge_extra::sync_extra_music_ui(ctrl, ui, &cfg, &wf, cur.as_ref(), &cur_id);
    sync_top_and_search_models(ctrl, ui);

    m.set_auto_download_liked(cfg.auto_download_liked);
    m.set_music_dir(SharedString::from(
        resolve_effective_music_dir(ctrl).display().to_string(),
    ));
    m.set_quality_pref(cfg.quality_pref.as_index());
    m.set_discovery_level(cfg.discovery_level.as_index());
    m.set_auto_pause_on_video(cfg.auto_pause_on_video);
    m.set_show_bottom_player(cfg.show_bottom_player);
    m.set_show_sidebar_player(cfg.show_sidebar_player);
    m.set_pause_on_headphone_unplug(cfg.pause_on_headphone_unplug);
    m.set_replay_gain_enabled(cfg.replay_gain_enabled);
    m.set_auto_seed_saved(cfg.auto_seed_saved_tracks);
}

fn sync_top_and_search_models(ctrl: &AppController, ui: &MainWindow) {
    let m = ui.global::<MusicState>();
    let exp_id = ctrl
        .music
        .expanded_release_id
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    m.set_top_mode(ctrl.music.top_mode.lock().map(|g| g.as_index()).unwrap_or(0));
    m.set_top_period(ctrl.music.top_period.lock().map(|g| g.as_index()).unwrap_or(1));
    m.set_top_loading(ctrl.music.top_loading.load(Ordering::SeqCst));
    m.set_search_format(
        ctrl.music
            .search_format
            .lock()
            .map(|g| g.as_index())
            .unwrap_or(0),
    );
    m.set_search_loading(ctrl.music.search_loading.load(Ordering::SeqCst));
    m.set_expanded_release_id(SharedString::from(exp_id.as_str()));
    m.set_expanded_release_loading(ctrl.music.expanded_release_loading.load(Ordering::SeqCst));

    let chart_rows: Vec<MusicChartRow> = ctrl
        .music
        .top_chart
        .lock()
        .map(|g| {
            g.iter()
                .map(|c| MusicChartRow {
                    rank: c.rank as i32,
                    title: SharedString::from(c.title.as_str()),
                    artist: SharedString::from(c.artist.as_str()),
                    duration_text: SharedString::from(if c.duration_ms > 0 {
                        format_music_duration(c.duration_ms)
                    } else {
                        String::new()
                    }),
                    source: SharedString::from(c.source.as_str()),
                })
                .collect()
        })
        .unwrap_or_default();
    m.set_top_chart_rows(ModelRc::new(VecModel::from(chart_rows)));

    let mut expanded_tracks: Vec<MusicReleaseTrackRow> = Vec::new();
    let map_rel = |r: &torrserver_core::MusicReleaseItem, exp_tracks: &mut Vec<MusicReleaseTrackRow>| {
        let is_exp = !exp_id.is_empty() && r.id == exp_id;
        if is_exp {
            *exp_tracks = r
                .tracks
                .iter()
                .map(|t| MusicReleaseTrackRow {
                    id: SharedString::from(t.id.as_str()),
                    title: SharedString::from(t.title.as_str()),
                    artist: SharedString::from(t.artist.as_str()),
                    format_badge: SharedString::from(t.format_short_badge()),
                    duration_text: SharedString::from(if t.duration_ms > 0 {
                        format_music_duration(t.duration_ms)
                    } else {
                        String::new()
                    }),
                    size_text: SharedString::from(if t.file_size > 0 {
                        format_bytes(t.file_size)
                    } else {
                        String::new()
                    }),
                })
                .collect();
        }
        MusicReleaseRow {
            id: SharedString::from(r.id.as_str()),
            title: SharedString::from(r.title.as_str()),
            format_badge: SharedString::from(r.format_tag.as_str()),
            size_text: SharedString::from(if r.size_bytes > 0 {
                format_bytes(r.size_bytes)
            } else {
                "—".to_string()
            }),
            seeds_text: SharedString::from(r.seeds.to_string()),
            provider: SharedString::from(r.provider.as_str()),
            expanded: is_exp,
        }
    };

    let top_rels: Vec<MusicReleaseRow> = ctrl
        .music
        .top_releases
        .lock()
        .map(|g| g.iter().map(|r| map_rel(r, &mut expanded_tracks)).collect())
        .unwrap_or_default();
    let search_rels: Vec<MusicReleaseRow> = ctrl
        .music
        .search_releases
        .lock()
        .map(|g| g.iter().map(|r| map_rel(r, &mut expanded_tracks)).collect())
        .unwrap_or_default();
    m.set_top_release_rows(ModelRc::new(VecModel::from(top_rels)));
    m.set_search_release_rows(ModelRc::new(VecModel::from(search_rels)));
    m.set_expanded_release_tracks(ModelRc::new(VecModel::from(expanded_tracks)));
}

pub fn push_music_ui_async(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            sync_music_ui(&c, &win);
            if torrserver_core::is_music_tab_id(&c.zones.current_tab_id()) {
                crate::music_table_rows::sync_music_table_rows_to_ui(&c, &win);
            }
        }
    });
}

pub fn pause_music_for_video_if_enabled(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let enabled = ctrl
        .settings
        .lock()
        .map(|s| s.music.auto_pause_on_video)
        .unwrap_or(true);
    if !enabled {
        return;
    }
    if ctrl.music.tv_cast_enabled.load(Ordering::SeqCst) {
        stop_tv_playback_async(ctrl);
        ctrl.music.set_status("Пауза (запущен фильм)");
        push_music_ui_async(ctrl, weak);
        return;
    }
    if ctrl.music.player.snapshot().state == AudioPlaybackState::Playing {
        ctrl.music.player.pause();
        ctrl.music.set_status("Пауза (запущен фильм)");
        push_music_ui_async(ctrl, weak);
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
            let level = MusicDiscoveryLevel::from_index(idx);
            c.mutate_settings(|s| s.music.discovery_level = level);
            if let Ok(mut f) = c.music.wave_filter.lock() {
                f.familiarity = level;
            }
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
        m.on_toggle_show_bottom_player(move || {
            c.mutate_settings(|s| s.music.show_bottom_player = !s.music.show_bottom_player);
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_show_sidebar_player(move || {
            c.mutate_settings(|s| s.music.show_sidebar_player = !s.music.show_sidebar_player);
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_pause_on_unplug(move || {
            let next = c.mutate_settings(|s| {
                s.music.pause_on_headphone_unplug = !s.music.pause_on_headphone_unplug;
            });
            c.music
                .player
                .set_pause_on_device_change(next.music.pause_on_headphone_unplug);
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_replay_gain(move || {
            let next = c.mutate_settings(|s| {
                s.music.replay_gain_enabled = !s.music.replay_gain_enabled;
            });
            let rg_db = c
                .music
                .current_track
                .lock()
                .ok()
                .and_then(|g| g.as_ref().and_then(|t| t.replay_gain_db));
            let mult = replay_gain_multiplier(rg_db, next.music.replay_gain_enabled);
            c.music.player.set_gain_multiplier(mult);
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_auto_seed_saved(move || {
            let next = c.mutate_settings(|s| {
                s.music.auto_seed_saved_tracks = !s.music.auto_seed_saved_tracks;
            });
            if next.music.auto_seed_saved_tracks {
                crate::downloads_rqbit::seed_all_saved_music_tracks(&c, w.clone(), true);
            }
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_seed_all_saved_tracks(move || {
            crate::downloads_rqbit::seed_all_saved_music_tracks(&c, w.clone(), true);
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
                if let Ok(mut sim) = c_bg.music.similar_artists_cache.lock() {
                    sim.clear();
                }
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
