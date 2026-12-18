use chrono::Utc;
use std::path::Path;
use std::sync::Arc;
use torrserver_core::{
    format_music_duration, parse_m3u_playlist, M3uParsedEntry, MusicSearchFormat, MusicTrack,
};
use torrserver_infra::{fetch_text_via_vpn_fallback, find_ytdlp_binary};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    CustomPlaylistRow, CustomPlaylistTrackRow, MainWindow, MusicPlaylistsState, MusicState,
};

use crate::music_wave::play_specific_track;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_failover::resolve_active_vpn_socks5h;

fn slug_playlist_id(name: &str) -> String {
    let ts = Utc::now().timestamp_millis();
    let slug: String = name
        .trim()
        .to_lowercase()
        .chars()
        .take(24)
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    format!("cpl:{slug}:{ts}")
}

fn entry_to_music_track(entry: &M3uParsedEntry, idx: usize, pl_id: &str) -> MusicTrack {
    let loc = entry.location.trim();
    let is_http = loc.starts_with("http://") || loc.starts_with("https://");
    let is_magnet = loc.starts_with("magnet:");
    let is_local = !is_http && !is_magnet && !loc.is_empty() && Path::new(loc).is_file();
    let lower = loc.to_ascii_lowercase();
    let audio_format = if lower.ends_with(".flac") {
        "FLAC"
    } else if lower.ends_with(".m4a") || lower.ends_with(".aac") {
        "M4A"
    } else if lower.ends_with(".ogg") || lower.ends_with(".opus") {
        "OGG"
    } else if lower.ends_with(".wav") {
        "WAV"
    } else {
        "MP3"
    };

    MusicTrack {
        id: format!("m3u:{pl_id}:{idx}"),
        title: entry.title.clone(),
        artist: entry.artist.clone(),
        genre: "Плейлист".to_string(),
        duration_ms: entry.duration_ms,
        audio_format: audio_format.to_string(),
        saved_path: if is_local { loc.to_string() } else { String::new() },
        stream_url: if is_http { loc.to_string() } else { String::new() },
        magnet: if is_magnet { loc.to_string() } else { String::new() },
        source_provider: if is_http {
            "M3U поток".to_string()
        } else if is_local {
            "Локальный файл".to_string()
        } else {
            "Поиск по названию".to_string()
        },
        reason_label: "Импорт M3U".to_string(),
        ..Default::default()
    }
}

pub fn sync_custom_playlists_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let list = ctrl.db.list_custom_music_playlists().unwrap_or_default();
    let ps = ui.global::<MusicPlaylistsState>();
    let current_active = ps.get_active_id().to_string();
    let active_id = if list.iter().any(|p| p.id == current_active) {
        current_active
    } else {
        list.first().map(|p| p.id.clone()).unwrap_or_default()
    };

    let rows: Vec<CustomPlaylistRow> = list
        .iter()
        .map(|p| CustomPlaylistRow {
            id: SharedString::from(p.id.as_str()),
            name: SharedString::from(p.name.as_str()),
            track_count: p.track_count as i32,
            source_hint: SharedString::from(p.source_url.as_str()),
            active: p.id == active_id,
        })
        .collect();
    ps.set_playlists(ModelRc::new(VecModel::from(rows)));
    ps.set_playlists_count(list.len() as i32);
    ps.set_active_id(SharedString::from(active_id.as_str()));

    if let Some(active) = list.iter().find(|p| p.id == active_id) {
        ps.set_active_name(SharedString::from(active.name.as_str()));
        ps.set_active_source(SharedString::from(active.source_url.as_str()));
    } else {
        ps.set_active_name(SharedString::default());
        ps.set_active_source(SharedString::default());
    }

    let cur_playing_id = ctrl
        .music
        .current_track
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|t| t.id.clone()))
        .unwrap_or_default();
    let tracks = if active_id.is_empty() {
        Vec::new()
    } else {
        ctrl.db
            .list_custom_playlist_tracks(&active_id)
            .unwrap_or_default()
    };
    let trows: Vec<CustomPlaylistTrackRow> = tracks
        .iter()
        .map(|t| CustomPlaylistTrackRow {
            id: SharedString::from(t.id.as_str()),
            title: SharedString::from(t.title.as_str()),
            artist: SharedString::from(t.artist.as_str()),
            format_badge: SharedString::from(t.audio_format.as_str()),
            duration_text: SharedString::from(if t.duration_ms > 0 {
                format_music_duration(t.duration_ms)
            } else {
                String::new()
            }),
            playing: !cur_playing_id.is_empty() && t.id == cur_playing_id,
            is_stream: !t.stream_url.is_empty(),
        })
        .collect();
    ps.set_active_tracks(ModelRc::new(VecModel::from(trows)));
}

fn find_track_by_id(ctrl: &AppController, id: &str) -> Option<MusicTrack> {
    if let Some(cur) = ctrl.music.current_track.lock().ok().and_then(|g| g.clone()) {
        if cur.id == id {
            return Some(cur);
        }
    }
    if let Ok(wt) = ctrl.music.wave_tracks.lock() {
        if let Some(t) = wt.iter().find(|t| t.id == id) {
            return Some(t.clone());
        }
    }
    if let Ok(dt) = ctrl.music.direct_search_tracks.lock() {
        if let Some(t) = dt.iter().find(|t| t.id == id) {
            return Some(t.clone());
        }
    }
    ctrl.db
        .list_music_library()
        .ok()
        .and_then(|list| list.into_iter().find(|t| t.id == id))
}

fn resolve_and_play_playlist_track(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    track: MusicTrack,
) {
    let has_direct = !track.saved_path.is_empty()
        || !track.stream_url.is_empty()
        || !track.torrent_hash.is_empty();
    if has_direct {
        play_specific_track(ctrl, weak, track, true);
        return;
    }

    let c = Arc::clone(ctrl);
    let q = format!("{} {}", track.artist, track.title).trim().to_string();
    let w = weak.clone();
    ctrl.runtime.spawn(async move {
        let proxy = resolve_active_vpn_socks5h(&c);
        let ytdlp = find_ytdlp_binary(&c.music.ytdlp_dir);
        let outcome = torrserver_infra::search_direct_music_tracks(
            &q,
            MusicSearchFormat::Mp3,
            proxy.as_deref(),
            ytdlp.as_deref(),
            5,
        )
        .await;
        if let Some(best) = outcome.tracks.into_iter().next() {
            play_specific_track(&c, w, best, true);
        } else {
            show_toast(&c.runtime, &w, format!("Не удалось найти поток для «{q}»"));
        }
    });
}

fn import_parsed_m3u(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    raw_content: &str,
    fallback_name: &str,
    source_url: &str,
) -> (String, usize) {
    let (name, entries) = parse_m3u_playlist(raw_content, fallback_name);
    let pl_id = slug_playlist_id(&name);
    let _ = ctrl.db.create_custom_music_playlist(&pl_id, &name, source_url);
    for (idx, e) in entries.iter().enumerate() {
        let tr = entry_to_music_track(e, idx, &pl_id);
        let _ = ctrl.db.add_track_to_custom_playlist(&pl_id, &tr);
    }
    let c = Arc::clone(ctrl);
    let w = weak.clone();
    let pl_id_ui = pl_id.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            let ps = win.global::<MusicPlaylistsState>();
            ps.set_active_id(SharedString::from(pl_id_ui.as_str()));
            ps.set_importing(false);
            sync_custom_playlists_ui(&c, &win);
            win.global::<MusicState>().set_subtab(6);
        }
    });
    (name, entries.len())
}

pub fn wire_music_playlists_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    sync_custom_playlists_ui(ctrl, ui);
    let ps = ui.global::<MusicPlaylistsState>();

    {
        let w = ui.as_weak();
        ps.on_open_create_modal(move || {
            if let Some(win) = w.upgrade() {
                win.global::<MusicPlaylistsState>().set_create_modal_open(true);
            }
        });
    }
    {
        let w = ui.as_weak();
        ps.on_close_create_modal(move || {
            if let Some(win) = w.upgrade() {
                win.global::<MusicPlaylistsState>().set_create_modal_open(false);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_create_playlist(move |name| {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return;
            }
            let id = slug_playlist_id(trimmed);
            let _ = c.db.create_custom_music_playlist(&id, trimmed, "");
            if let Some(win) = w.upgrade() {
                let p = win.global::<MusicPlaylistsState>();
                p.set_create_modal_open(false);
                p.set_active_id(SharedString::from(id.as_str()));
                sync_custom_playlists_ui(&c, &win);
            }
            show_toast(&c.runtime, &w, format!("Создан плейлист «{trimmed}»"));
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_rename_playlist(move |id, name| {
            let _ = c.db.rename_custom_music_playlist(id.as_str(), name.as_str());
            if let Some(win) = w.upgrade() {
                sync_custom_playlists_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_delete_playlist(move |id| {
            let _ = c.db.delete_custom_music_playlist(id.as_str());
            if let Some(win) = w.upgrade() {
                sync_custom_playlists_ui(&c, &win);
            }
            show_toast(&c.runtime, &w, "Плейлист удалён");
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_select_playlist(move |id| {
            if let Some(win) = w.upgrade() {
                win.global::<MusicPlaylistsState>().set_active_id(id);
                sync_custom_playlists_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_play_all(move || {
            let Some(win) = w.upgrade() else { return };
            let active_id = win.global::<MusicPlaylistsState>().get_active_id().to_string();
            let tracks = c.db.list_custom_playlist_tracks(&active_id).unwrap_or_default();
            if let Some((first, rest)) = tracks.split_first() {
                if let Ok(mut q) = c.music.queue.lock() {
                    q.clear();
                    for t in rest {
                        if !t.saved_path.is_empty() || !t.stream_url.is_empty() || !t.torrent_hash.is_empty() {
                            q.push_back(t.clone());
                        }
                    }
                }
                resolve_and_play_playlist_track(&c, w.clone(), first.clone());
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_play_track(move |tid| {
            let Some(win) = w.upgrade() else { return };
            let active_id = win.global::<MusicPlaylistsState>().get_active_id().to_string();
            let tracks = c.db.list_custom_playlist_tracks(&active_id).unwrap_or_default();
            if let Some(tr) = tracks.into_iter().find(|t| t.id == tid.as_str()) {
                resolve_and_play_playlist_track(&c, w.clone(), tr);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_remove_track(move |tid| {
            if let Some(win) = w.upgrade() {
                let active_id = win.global::<MusicPlaylistsState>().get_active_id().to_string();
                let _ = c.db.remove_track_from_custom_playlist(&active_id, tid.as_str());
                sync_custom_playlists_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_move_track(move |tid, delta| {
            if let Some(win) = w.upgrade() {
                let active_id = win.global::<MusicPlaylistsState>().get_active_id().to_string();
                let _ = c.db.move_custom_playlist_track(&active_id, tid.as_str(), delta);
                sync_custom_playlists_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_open_add_current(move || {
            let cur = c.music.current_track.lock().ok().and_then(|g| g.clone());
            let Some(tr) = cur else {
                show_toast(&c.runtime, &w, "Сначала запустите трек");
                return;
            };
            if let Some(win) = w.upgrade() {
                let p = win.global::<MusicPlaylistsState>();
                p.set_pending_track_id(SharedString::from(tr.id.as_str()));
                p.set_pending_track_title(SharedString::from(format!("{} — {}", tr.artist, tr.title)));
                sync_custom_playlists_ui(&c, &win);
                p.set_add_modal_open(true);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_open_add_track(move |tid, label| {
            if let Some(win) = w.upgrade() {
                let p = win.global::<MusicPlaylistsState>();
                p.set_pending_track_id(tid);
                p.set_pending_track_title(label);
                sync_custom_playlists_ui(&c, &win);
                p.set_add_modal_open(true);
            }
        });
    }
    {
        let w = ui.as_weak();
        ps.on_close_add_modal(move || {
            if let Some(win) = w.upgrade() {
                win.global::<MusicPlaylistsState>().set_add_modal_open(false);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_add_to_playlist(move |pl_id| {
            let Some(win) = w.upgrade() else { return };
            let tid = win.global::<MusicPlaylistsState>().get_pending_track_id().to_string();
            win.global::<MusicPlaylistsState>().set_add_modal_open(false);
            if let Some(tr) = find_track_by_id(&c, &tid) {
                let _ = c.db.add_track_to_custom_playlist(pl_id.as_str(), &tr);
                sync_custom_playlists_ui(&c, &win);
                show_toast(&c.runtime, &w, format!("Добавлено: {}", tr.title));
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_create_and_add(move |name| {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return;
            }
            let Some(win) = w.upgrade() else { return };
            let tid = win.global::<MusicPlaylistsState>().get_pending_track_id().to_string();
            let id = slug_playlist_id(trimmed);
            let _ = c.db.create_custom_music_playlist(&id, trimmed, "");
            if let Some(tr) = find_track_by_id(&c, &tid) {
                let _ = c.db.add_track_to_custom_playlist(&id, &tr);
            }
            let p = win.global::<MusicPlaylistsState>();
            p.set_add_modal_open(false);
            p.set_active_id(SharedString::from(id.as_str()));
            sync_custom_playlists_ui(&c, &win);
            show_toast(&c.runtime, &w, format!("Создан плейлист «{trimmed}» и добавлен трек"));
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_import_m3u_file(move || {
            let c2 = Arc::clone(&c);
            let w2 = w.clone();
            c.runtime.spawn(async move {
                let picked = tokio::task::spawn_blocking(torrserver_platform::pick_any_file)
                    .await
                    .ok()
                    .flatten();
                let Some(path) = picked else { return };
                let fallback = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Импорт M3U")
                    .to_string();
                let raw = match tokio::fs::read_to_string(&path).await {
                    Ok(t) => t,
                    Err(e) => {
                        show_toast(&c2.runtime, &w2, format!("Ошибка чтения файла: {e}"));
                        return;
                    }
                };
                let (name, count) = import_parsed_m3u(&c2, &w2, &raw, &fallback, &path.display().to_string());
                show_toast(&c2.runtime, &w2, format!("Импортирован «{name}»: {count} треков"));
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_import_m3u_url(move |url_raw| {
            let url = url_raw.trim().to_string();
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                show_toast(&c.runtime, &w, "Укажите ссылку http:// или https:// на .m3u / .m3u8");
                return;
            }
            if let Some(win) = w.upgrade() {
                win.global::<MusicPlaylistsState>().set_importing(true);
            }
            let c2 = Arc::clone(&c);
            let w2 = w.clone();
            c.runtime.spawn(async move {
                let cfg = c2.settings.lock().map(|s| s.amnezia.clone()).unwrap_or_default();
                let configs = c2.vpn.snapshot_configs();
                let res = fetch_text_via_vpn_fallback(&url, &c2.vpn.manager, &cfg, &configs).await;
                match res {
                    Ok(text) => {
                        let fallback = url
                            .rsplit('/')
                            .next()
                            .unwrap_or("Веб-плейлист")
                            .split('?')
                            .next()
                            .unwrap_or("Веб-плейлист")
                            .trim_end_matches(".m3u8")
                            .trim_end_matches(".m3u");
                        let (name, count) = import_parsed_m3u(&c2, &w2, &text, fallback, &url);
                        show_toast(&c2.runtime, &w2, format!("Импортирован «{name}»: {count} треков"));
                    }
                    Err(err) => {
                        let w3 = w2.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(win) = w3.upgrade() {
                                let p = win.global::<MusicPlaylistsState>();
                                p.set_importing(false);
                                p.set_import_status(SharedString::from(format!("Ошибка импорта: {err}")));
                            }
                        });
                    }
                }
            });
        });
    }
}
