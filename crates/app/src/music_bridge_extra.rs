use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::{
    format_music_duration, MusicDiscoveryLevel, MusicLanguageFilter, MusicProviderId,
    MusicSettings, MusicTrack, MusicWaveFilter,
};
use torrserver_ui::slint::{Color, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, MusicPinnedTabRow, MusicProviderRow, MusicState, MusicWaveTrackRow};

use crate::music_bridge::push_music_ui_async;
use crate::music_direct_actions::{
    clear_queue_action, handle_chart_track_extra_action, handle_direct_track_action,
    handle_wave_track_action, pin_current_search_action, remove_queue_track_action,
    select_pinned_playlist_action, unpin_playlist_action,
};
use crate::music_rebuild::{install_ytdlp_action, rebuild_wave_action, set_sleep_timer_action};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn sync_extra_music_ui(
    ctrl: &AppController,
    ui: &MainWindow,
    cfg: &MusicSettings,
    wf: &MusicWaveFilter,
    cur: Option<&MusicTrack>,
    cur_id: &str,
) {
    let m = ui.global::<MusicState>();
    let subtab = ctrl.music.subtab.load(Ordering::SeqCst);

    if let Some(tr) = cur {
        let is_saved = !tr.saved_path.is_empty() && Path::new(&tr.saved_path).is_file();
        let src_label = if is_saved {
            "Офлайн (без MatriX)".to_string()
        } else if tr.is_direct_provider() {
            if tr.source_provider.trim().is_empty() {
                "Прямой поток".to_string()
            } else {
                tr.source_provider.clone()
            }
        } else {
            "Поток MatriX".to_string()
        };
        m.set_track_album(SharedString::from(tr.album.as_str()));
        m.set_track_source_label(SharedString::from(src_label));
    } else {
        m.set_track_album(SharedString::default());
        m.set_track_source_label(SharedString::from("Радио потока"));
    }

    let amb = ctrl
        .music
        .cover_ambient_rgb
        .lock()
        .map(|g| *g)
        .unwrap_or((96, 205, 255));
    m.set_has_cover_ambient(ctrl.music.has_cover_ambient.load(Ordering::SeqCst));
    m.set_cover_ambient_color(Color::from_rgb_u8(amb.0, amb.1, amb.2));

    m.set_wave_filters_open(ctrl.music.wave_filters_open.load(Ordering::SeqCst));
    m.set_wave_rebuilding(ctrl.music.wave_rebuilding.load(Ordering::SeqCst));
    m.set_wave_summary(SharedString::from(format_wave_summary_ru(wf)));

    m.set_sound_modal_open(ctrl.music.sound_modal_open.load(Ordering::SeqCst));
    m.set_crossfade_enabled(cfg.crossfade_enabled);
    m.set_shuffle_enabled(cfg.shuffle_enabled);
    m.set_repeat_mode(cfg.repeat_mode.as_index());
    m.set_sleep_timer_minutes(ctrl.music.sleep_timer_minutes.load(Ordering::SeqCst) as i32);
    m.set_ytdlp_enabled(cfg.ytdlp_enabled);
    m.set_ytdlp_installed(ctrl.music.ytdlp_installed.load(Ordering::SeqCst));
    m.set_ytdlp_installing(ctrl.music.ytdlp_installing.load(Ordering::SeqCst));
    let prov_rows: Vec<MusicProviderRow> = cfg
        .providers
        .normalized_order()
        .into_iter()
        .enumerate()
        .map(|(idx, id)| MusicProviderRow {
            key: SharedString::from(id.key()),
            label: SharedString::from(if id == MusicProviderId::Custom && !cfg.providers.custom_name.trim().is_empty() {
                cfg.providers.custom_name.trim()
            } else {
                id.label_ru()
            }),
            enabled: cfg.providers.is_enabled(id),
            position: (idx + 1) as i32,
        })
        .collect();
    m.set_provider_rows(ModelRc::new(VecModel::from(prov_rows)));
    m.set_provider_order_summary(SharedString::from(cfg.providers.priority_summary_ru()));
    m.set_custom_provider_name(SharedString::from(cfg.providers.custom_name.as_str()));
    m.set_custom_provider_url(SharedString::from(cfg.providers.custom_url_template.as_str()));
    let health = torrserver_infra::music_provider_health_summary();
    if !health.is_empty() {
        m.set_provider_health_text(SharedString::from(health));
    }

    let q_count = ctrl.music.queue.lock().map(|q| q.len()).unwrap_or(0);
    m.set_queue_count(q_count as i32);

    let wave_rows = map_wave_rows(
        &ctrl.music.wave_tracks.lock().map(|g| g.clone()).unwrap_or_default(),
        cur_id,
    );
    m.set_wave_tracks(ModelRc::new(VecModel::from(wave_rows)));

    let direct_rows = map_wave_rows(
        &ctrl
            .music
            .direct_search_tracks
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default(),
        cur_id,
    );
    m.set_direct_search_tracks(ModelRc::new(VecModel::from(direct_rows)));

    let active_pin = ctrl
        .music
        .active_pinned_id
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    m.set_active_pinned_id(SharedString::from(active_pin.as_str()));
    let pinned_rows: Vec<MusicPinnedTabRow> = ctrl
        .music
        .pinned_playlists
        .lock()
        .map(|g| {
            g.iter()
                .map(|p| MusicPinnedTabRow {
                    id: SharedString::from(p.id.as_str()),
                    title: SharedString::from(p.query.as_str()),
                    active: subtab == 5 && !active_pin.is_empty() && p.id == active_pin,
                })
                .collect()
        })
        .unwrap_or_default();
    m.set_pinned_playlists(ModelRc::new(VecModel::from(pinned_rows)));

    let sq = ctrl.music.search_query.lock().map(|g| g.clone()).unwrap_or_default();
    m.set_search_query(SharedString::from(sq.as_str()));
}

fn map_wave_rows(tracks: &[MusicTrack], cur_id: &str) -> Vec<MusicWaveTrackRow> {
    tracks
        .iter()
        .map(|t| {
            let is_saved = !t.saved_path.is_empty() && Path::new(&t.saved_path).is_file();
            let prov = if !t.source_provider.trim().is_empty() {
                t.source_provider.clone()
            } else if is_saved {
                "Офлайн".to_string()
            } else {
                "MatriX".to_string()
            };
            MusicWaveTrackRow {
                id: SharedString::from(t.id.as_str()),
                title: SharedString::from(t.title.as_str()),
                artist: SharedString::from(t.artist.as_str()),
                format_badge: SharedString::from(t.format_short_badge()),
                duration_text: SharedString::from(if t.duration_ms > 0 {
                    format_music_duration(t.duration_ms)
                } else {
                    "—".to_string()
                }),
                provider: SharedString::from(prov),
                liked: t.liked,
                saved: is_saved,
                playing: !cur_id.is_empty() && t.id == cur_id,
            }
        })
        .collect()
}

fn format_wave_summary_ru(wf: &MusicWaveFilter) -> String {
    let g = if wf.subgenre != torrserver_core::MusicSubgenre::None {
        wf.subgenre.label_ru()
    } else {
        wf.genre.label_ru()
    };
    let lang = match wf.language {
        MusicLanguageFilter::Any => "Любой",
        MusicLanguageFilter::Russian => "Русский",
        MusicLanguageFilter::Foreign => "Иностранный",
    };
    let vibe = wf.vibe.label_ru();
    let fam = match wf.familiarity {
        MusicDiscoveryLevel::Familiar85 => "Моё любимое",
        MusicDiscoveryLevel::Balanced75 => "Баланс",
        MusicDiscoveryLevel::Explore50 => "Новые открытия",
    };
    format!("{g} • {lang} • {vibe} • {fam}")
}

pub fn wire_extra_music_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let m = ui.global::<MusicState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_rebuild_wave(move || rebuild_wave_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_wave_filters(move || {
            let next = !c.music.wave_filters_open.load(Ordering::SeqCst);
            c.music.wave_filters_open.store(next, Ordering::SeqCst);
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_play_wave_track(move |id| handle_wave_track_action(&c, w.clone(), id.as_str(), 0));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_enqueue_wave_track(move |id| handle_wave_track_action(&c, w.clone(), id.as_str(), 1));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_save_wave_track(move |id| handle_wave_track_action(&c, w.clone(), id.as_str(), 2));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_like_wave_track(move |id| handle_wave_track_action(&c, w.clone(), id.as_str(), 3));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_play_direct_track(move |id| handle_direct_track_action(&c, w.clone(), id.as_str(), 0));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_enqueue_direct_track(move |id| {
            handle_direct_track_action(&c, w.clone(), id.as_str(), 1);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_save_direct_track(move |id| handle_direct_track_action(&c, w.clone(), id.as_str(), 2));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_like_direct_track(move |id| handle_direct_track_action(&c, w.clone(), id.as_str(), 3));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_remove_queue_track(move |id| remove_queue_track_action(&c, &w, id.as_str()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_clear_queue(move || clear_queue_action(&c, &w));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_enqueue_chart_track(move |idx| {
            if idx >= 0 {
                handle_chart_track_extra_action(&c, w.clone(), idx as usize, 1);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_save_chart_track(move |idx| {
            if idx >= 0 {
                handle_chart_track_extra_action(&c, w.clone(), idx as usize, 2);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_pin_current_search(move || pin_current_search_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_select_pinned_playlist(move |id| {
            select_pinned_playlist_action(&c, w.clone(), id.to_string());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_unpin_playlist(move |id| unpin_playlist_action(&c, w.clone(), id.to_string()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_sound_modal(move || {
            let next = !c.music.sound_modal_open.load(Ordering::SeqCst);
            c.music.sound_modal_open.store(next, Ordering::SeqCst);
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_crossfade(move || {
            let next = c.mutate_settings(|s| {
                s.music.crossfade_enabled = !s.music.crossfade_enabled;
            });
            show_toast(
                &c.runtime,
                &w,
                if next.music.crossfade_enabled {
                    "Crossfade (плавный переход 3 сек) включён"
                } else {
                    "Crossfade выключен"
                },
            );
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_shuffle(move || {
            let next = c.mutate_settings(|s| {
                s.music.shuffle_enabled = !s.music.shuffle_enabled;
            });
            show_toast(
                &c.runtime,
                &w,
                if next.music.shuffle_enabled {
                    "Перемешивание очереди включено"
                } else {
                    "Перемешивание выключено"
                },
            );
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_cycle_repeat_mode(move || {
            let next = c.mutate_settings(|s| {
                s.music.repeat_mode = s.music.repeat_mode.next_mode();
            });
            show_toast(&c.runtime, &w, next.music.repeat_mode.label_ru());
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_set_sleep_timer(move |mins| set_sleep_timer_action(&c, &w, mins));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_ytdlp_enabled(move || {
            c.mutate_settings(|s| s.music.ytdlp_enabled = !s.music.ytdlp_enabled);
            push_music_ui_async(&c, &w);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_install_ytdlp(move || install_ytdlp_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_music_provider(move |key| {
            if let Some(id) = MusicProviderId::from_key(key.as_str()) {
                c.mutate_settings(|s| {
                    let next = !s.music.providers.is_enabled(id);
                    s.music.providers.set_enabled(id, next);
                    if id == MusicProviderId::YtDlp { s.music.ytdlp_enabled = next; }
                });
                push_music_ui_async(&c, &w);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_move_music_provider(move |key, delta| {
            if let Some(id) = MusicProviderId::from_key(key.as_str()) {
                c.mutate_settings(|s| s.music.providers.move_priority(id, delta as isize));
                push_music_ui_async(&c, &w);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_save_custom_music_provider(move |name, url| {
            let tpl = url.trim().to_string();
            let valid = tpl.is_empty()
                || ((tpl.starts_with("http://") || tpl.starts_with("https://")) && tpl.contains("{query}"));
            if !valid {
                show_toast(&c.runtime, &w, "URL должен начинаться с http(s):// и содержать {query}");
                return;
            }
            c.mutate_settings(|s| {
                s.music.providers.custom_name = name.trim().to_string();
                s.music.providers.custom_url_template = tpl.clone();
                s.music.providers.enable_custom = !tpl.is_empty();
            });
            show_toast(
                &c.runtime,
                &w,
                if tpl.is_empty() { "Свой источник очищен" } else { "Свой музыкальный источник сохранён" },
            );
            push_music_ui_async(&c, &w);
        });
    }
}
