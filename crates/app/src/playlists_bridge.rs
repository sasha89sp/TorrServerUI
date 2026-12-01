use chrono::Utc;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use torrserver_core::{
    Playlist, PlaylistSettings, TorrentItem, PLAYLIST_ALL_ID, PLAYLIST_MINE_ID, PLAYLIST_SHARED_ID,
};
use torrserver_infra::AppDatabase;
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, PlaylistRow, PlaylistsState};

use crate::engine_bridge::re_render_torrents_from_cache;
pub use crate::playlists_export::{
    assign_torrent_to_target_playlist, assign_torrents_batch_to_playlist,
    delete_torrent_everywhere_impl, export_active_playlist, sync_published_torrents_with_matrix,
    toggle_playlist_published_action, toggle_publish_selected_only_action,
};
use crate::stage8_helpers::show_toast;
use crate::torrent_actions::delete_torrent_action;
use crate::viewmodel::AppController;

pub struct PlaylistsContext {
    pub playlists: Mutex<Vec<Playlist>>,
    /// Map of `playlist_id -> set of lowercase torrent hashes`.
    pub links: Mutex<HashMap<String, HashSet<String>>>,
    pub active_playlist_id: Mutex<String>,
}

impl PlaylistsContext {
    pub fn bootstrap(db: &AppDatabase, default_playlist_id: &str) -> Self {
        let ctx = Self {
            playlists: Mutex::new(Vec::new()),
            links: Mutex::new(HashMap::new()),
            active_playlist_id: Mutex::new(if default_playlist_id.trim().is_empty() {
                PLAYLIST_ALL_ID.to_string()
            } else {
                default_playlist_id.to_string()
            }),
        };
        ctx.reload_from_db(db);
        ctx
    }

    pub fn reload_from_db(&self, db: &AppDatabase) {
        let mut playlists = db.list_playlists().unwrap_or_default();
        if playlists.is_empty() {
            let now = Utc::now().timestamp();
            playlists = vec![
                Playlist {
                    id: PLAYLIST_MINE_ID.to_string(),
                    name: "Мой".to_string(),
                    is_system: true,
                    revision: 1,
                    updated_at: now,
                },
                Playlist {
                    id: PLAYLIST_SHARED_ID.to_string(),
                    name: "Общее".to_string(),
                    is_system: true,
                    revision: 1,
                    updated_at: now,
                },
            ];
        }
        let raw_links = db.list_all_playlist_links().unwrap_or_default();
        let mut map: HashMap<String, HashSet<String>> = HashMap::new();
        for (pid, hash) in raw_links {
            map.entry(pid)
                .or_default()
                .insert(hash.trim().to_ascii_lowercase());
        }

        if let Ok(mut g) = self.playlists.lock() {
            *g = playlists;
        }
        if let Ok(mut g) = self.links.lock() {
            *g = map;
        }
    }

    pub fn active_id(&self) -> String {
        self.active_playlist_id
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| PLAYLIST_ALL_ID.to_string())
    }

    pub fn filter_torrents(&self, torrents: &[TorrentItem]) -> Vec<TorrentItem> {
        let active = self.active_id();
        if active == PLAYLIST_ALL_ID {
            return torrents.to_vec();
        }
        let links = self.links.lock().unwrap_or_else(|e| e.into_inner());
        let Some(hashes) = links.get(&active) else {
            return Vec::new();
        };
        torrents
            .iter()
            .filter(|t| hashes.contains(&t.hash.to_ascii_lowercase()))
            .cloned()
            .collect()
    }

    pub fn playlists_label_for_hash(&self, hash: &str) -> String {
        let h = hash.trim().to_ascii_lowercase();
        let playlists = self.playlists.lock().unwrap_or_else(|e| e.into_inner());
        let links = self.links.lock().unwrap_or_else(|e| e.into_inner());
        let names: Vec<&str> = playlists
            .iter()
            .filter(|p| links.get(&p.id).map(|set| set.contains(&h)).unwrap_or(false))
            .map(|p| p.name.as_str())
            .collect();
        names.join(", ")
    }

    pub fn all_linked_hashes(&self) -> HashSet<String> {
        let links = self.links.lock().unwrap_or_else(|e| e.into_inner());
        links
            .values()
            .flat_map(|set| set.iter().cloned())
            .collect()
    }

    pub fn is_playlist_published(&self, pid: &str, cfg: &PlaylistSettings) -> bool {
        if !cfg.publish_selected_only {
            return true;
        }
        cfg.published_playlist_ids.iter().any(|id| id == pid)
    }

    pub fn is_hash_published(&self, hash: &str, cfg: &PlaylistSettings) -> bool {
        if !cfg.publish_selected_only {
            return true;
        }
        let h = hash.trim().to_ascii_lowercase();
        if h.is_empty() {
            return false;
        }
        let links = self.links.lock().unwrap_or_else(|e| e.into_inner());
        cfg.published_playlist_ids
            .iter()
            .any(|pid| links.get(pid).map(|set| set.contains(&h)).unwrap_or(false))
    }
}

pub fn sync_playlists_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let cfg = ctrl
        .settings
        .lock()
        .map(|s| s.playlists.clone())
        .unwrap_or_default();
    let active = ctrl.playlists.active_id();
    let playlists = ctrl
        .playlists
        .playlists
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let links = ctrl
        .playlists
        .links
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let existing_hashes: HashSet<String> = ctrl
        .engine
        .live_torrents
        .lock()
        .map(|g| g.iter().map(|t| t.hash.trim().to_ascii_lowercase()).collect())
        .unwrap_or_default();
    let total_torrents = existing_hashes.len() as i32;

    let mut rows = Vec::new();
    rows.push(PlaylistRow {
        id: SharedString::from(PLAYLIST_ALL_ID),
        name: SharedString::from("Все"),
        count: total_torrents,
        is_system: true,
        active: active == PLAYLIST_ALL_ID,
        published: !cfg.publish_selected_only,
    });

    for p in &playlists {
        if cfg.hide_other_playlists
            && p.id != active
            && p.id != cfg.default_playlist_id
            && p.id != PLAYLIST_SHARED_ID
            && p.id != PLAYLIST_MINE_ID
        {
            continue;
        }
        let count = links
            .get(&p.id)
            .map(|s| s.iter().filter(|h| existing_hashes.contains(*h)).count())
            .unwrap_or(0) as i32;
        rows.push(PlaylistRow {
            id: SharedString::from(p.id.as_str()),
            name: SharedString::from(p.name.as_str()),
            count,
            is_system: p.is_system,
            active: active == p.id,
            published: ctrl.playlists.is_playlist_published(&p.id, &cfg),
        });
    }

    let active_name = if active == PLAYLIST_ALL_ID {
        "Все".to_string()
    } else {
        playlists
            .iter()
            .find(|p| p.id == active)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Все".to_string())
    };
    let target_name = playlists
        .iter()
        .find(|p| p.id == cfg.target_add_playlist_id)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "Мой".to_string());

    let mut opt_labels = vec![SharedString::from("Все")];
    let mut opt_ids = vec![SharedString::from(PLAYLIST_ALL_ID)];
    let mut default_idx: i32 = 0;
    for p in &playlists {
        opt_labels.push(SharedString::from(p.name.as_str()));
        opt_ids.push(SharedString::from(p.id.as_str()));
        if p.id == cfg.default_playlist_id {
            default_idx = (opt_ids.len() - 1) as i32;
        }
    }

    let ps = ui.global::<PlaylistsState>();
    ps.set_playlists(ModelRc::new(VecModel::from(rows)));
    ps.set_playlist_option_labels(ModelRc::new(VecModel::from(opt_labels)));
    ps.set_playlist_option_ids(ModelRc::new(VecModel::from(opt_ids)));
    ps.set_default_playlist_index(default_idx);
    ps.set_active_playlist_id(SharedString::from(active));
    ps.set_active_playlist_name(SharedString::from(active_name));
    ps.set_default_playlist_id(SharedString::from(cfg.default_playlist_id));
    ps.set_target_add_playlist_id(SharedString::from(cfg.target_add_playlist_id));
    ps.set_target_add_playlist_name(SharedString::from(target_name));
    ps.set_hide_other_playlists(cfg.hide_other_playlists);
    ps.set_publish_selected_only(cfg.publish_selected_only);
}

pub fn wire_playlists_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ps = ui.global::<PlaylistsState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_select_playlist(move |pid| {
            if let Ok(mut g) = c.playlists.active_playlist_id.lock() {
                *g = pid.to_string();
            }
            if let Some(win) = w.upgrade() {
                sync_playlists_ui(&c, &win);
                re_render_torrents_from_cache(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_create_playlist(move |name| {
            let trimmed = name.trim().to_string();
            if trimmed.is_empty() {
                return;
            }
            let now = Utc::now().timestamp();
            let pl = Playlist {
                id: format!("pl-{now}"),
                name: trimmed.clone(),
                is_system: false,
                revision: 1,
                updated_at: now,
            };
            let db = c.db.clone();
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                match db.upsert_playlist(&pl) {
                    Ok(()) => {
                        c_bg.playlists.reload_from_db(&db);
                        if let Ok(mut active) = c_bg.playlists.active_playlist_id.lock() {
                            *active = pl.id.clone();
                        }
                        c_bg.logger
                            .info(format!("Created playlist '{}' ({})", trimmed, pl.id));
                        show_toast(&c_bg.runtime, &w_bg, format!("Плейлист «{trimmed}» создан"));
                    }
                    Err(err) => {
                        c_bg.logger
                            .warn(format!("Failed to save playlist '{trimmed}': {err}"));
                        show_toast(
                            &c_bg.runtime,
                            &w_bg,
                            format!("Ошибка создания плейлиста: {err}"),
                        );
                    }
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        win.global::<PlaylistsState>()
                            .set_new_playlist_name(SharedString::from(""));
                        sync_playlists_ui(&c_bg, &win);
                        re_render_torrents_from_cache(&c_bg, &win);
                    }
                });
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_delete_playlist(move |pid| {
            let id_str = pid.to_string();
            let db = c.db.clone();
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let _ = db.delete_playlist(&id_str);
                c_bg.playlists.reload_from_db(&db);
                if c_bg.playlists.active_id() == id_str {
                    if let Ok(mut g) = c_bg.playlists.active_playlist_id.lock() {
                        *g = PLAYLIST_ALL_ID.to_string();
                    }
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        sync_playlists_ui(&c_bg, &win);
                        re_render_torrents_from_cache(&c_bg, &win);
                    }
                });
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_assign_torrent_playlist(move |hash, pid| {
            let h = hash.trim().to_ascii_lowercase();
            let p = pid.to_string();
            let db = c.db.clone();
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let _ = db.assign_torrent_to_playlist(&p, &h);
                c_bg.playlists.reload_from_db(&db);
                show_toast(&c_bg.runtime, &w_bg, "Раздача добавлена в плейлист.");
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        sync_playlists_ui(&c_bg, &win);
                        re_render_torrents_from_cache(&c_bg, &win);
                    }
                });
            });
        });
    }

    // "Убрать из плейлиста": removes link; deletes from TorrServer ONLY if remaining playlist links == 0!
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_remove_torrent_from_playlist(move |hash| {
            let h = hash.trim().to_ascii_lowercase();
            let active_pid = c.playlists.active_id();
            if active_pid == PLAYLIST_ALL_ID {
                delete_torrent_everywhere_impl(&c, w.clone(), h);
                return;
            }
            let db = c.db.clone();
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let remaining = db
                    .remove_torrent_from_playlist(&active_pid, &h)
                    .unwrap_or(1);
                c_bg.playlists.reload_from_db(&db);
                if remaining == 0 {
                    show_toast(
                        &c_bg.runtime,
                        &w_bg,
                        "Раздача не состоит в плейлистах — удаляем из TorrServer.",
                    );
                    delete_torrent_action(&c_bg, w_bg.clone(), h);
                } else {
                    show_toast(
                        &c_bg.runtime,
                        &w_bg,
                        "Убрано из текущего плейлиста (осталось в других).",
                    );
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        sync_playlists_ui(&c_bg, &win);
                        re_render_torrents_from_cache(&c_bg, &win);
                    }
                });
            });
        });
    }

    // "Удалить везде": removes all playlist links + deletes from TorrServer.
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_delete_torrent_everywhere(move |hash| {
            delete_torrent_everywhere_impl(&c, w.clone(), hash.trim().to_ascii_lowercase());
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_cycle_target_add_playlist(move || {
            let playlists = c
                .playlists
                .playlists
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            if playlists.is_empty() {
                return;
            }
            c.mutate_settings(|s| {
                let idx = playlists
                    .iter()
                    .position(|p| p.id == s.playlists.target_add_playlist_id)
                    .unwrap_or(0);
                let next = &playlists[(idx + 1) % playlists.len()];
                s.playlists.target_add_playlist_id = next.id.clone();
            });
            if let Some(win) = w.upgrade() {
                sync_playlists_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_set_default_playlist(move |pid| {
            let id_str = pid.to_string();
            c.mutate_settings(|s| s.playlists.default_playlist_id = id_str);
            show_toast(&c.runtime, &w, "Плейлист по умолчанию обновлён.");
            if let Some(win) = w.upgrade() {
                sync_playlists_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_toggle_hide_other_playlists(move || {
            c.mutate_settings(|s| {
                s.playlists.hide_other_playlists = !s.playlists.hide_other_playlists;
            });
            if let Some(win) = w.upgrade() {
                sync_playlists_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_toggle_publish_selected_only(move || {
            toggle_publish_selected_only_action(&c, w.clone());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_toggle_playlist_published(move |pid| {
            toggle_playlist_published_action(&c, w.clone(), pid.to_string());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_sync_published_to_matrix(move || {
            sync_published_torrents_with_matrix(&c, w.clone(), true);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_export_active_playlist_json(move || export_active_playlist(&c, &w, false));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_export_active_playlist_m3u(move || export_active_playlist(&c, &w, true));
    }
}
