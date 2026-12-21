use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use torrserver_core::{
    build_magnet_with_trackers, extract_infohash_from_magnet, format_bytes,
    normalize_magnet_or_hash, TorrentStatus,
};
use torrserver_infra::merge_live_with_backup;
use torrserver_platform::{get_clipboard_text, pick_torrent_file, set_clipboard_text};
use torrserver_ui::slint::{self, SharedString};
use torrserver_ui::MainWindow;

use crate::engine_bridge::{re_render_torrents_from_cache, trigger_swarm_scrape};
use crate::playlists_bridge::assign_torrent_to_target_playlist;
use crate::playlists_export::save_local_unpublished_torrent;
use crate::stage8_helpers::show_toast;
use crate::ui_sync::push_logs_to_ui;
use crate::viewmodel::AppController;

fn extract_magnet_dn(magnet: &str) -> Option<String> {
    let query = magnet.split_once('?')?.1;
    for part in query.split('&') {
        if let Some(val) = part.strip_prefix("dn=").or_else(|| part.strip_prefix("DN=")) {
            let decoded = val.replace('+', " ");
            let trimmed = decoded.trim();
            if !trimmed.is_empty() && !trimmed.contains('%') {
                return Some(trimmed.to_string());
            }
            if !trimmed.is_empty() {
                return Some(percent_decode_utf8(trimmed));
            }
        }
    }
    None
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).trim().to_string()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn add_magnet_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>, raw: String) {
    let Some(magnet) = normalize_magnet_or_hash(&raw) else {
        set_torrents_note(&weak, "Invalid magnet link or infohash.");
        return;
    };
    let ctrl_cl = Arc::clone(ctrl);
    crate::activity_traces::spawn_traced(ctrl, "Раздачи", "Добавление magnet", "MatriX", move |scope| async move {
        let (eng, pl_cfg) = ctrl_cl.settings.lock().map(|s| (s.engine.clone(), s.playlists.clone())).unwrap_or_default();
        let publish_target = ctrl_cl.playlists.is_playlist_published(&pl_cfg.target_add_playlist_id, &pl_cfg);

        let dn_title = extract_magnet_dn(&magnet);
        if !publish_target {
            if let Some(hash) = extract_infohash_from_magnet(&magnet) {
                let init_title = dn_title.unwrap_or_else(|| hash.clone());
                save_local_unpublished_torrent(&ctrl_cl, &weak, &hash, &init_title, &magnet, "Magnet", None, 0, 0, 0);
                trigger_swarm_scrape(&ctrl_cl, weak.clone());
                ctrl_cl.logger.info(format!("Added magnet locally (unpublished playlist): {hash}"));
                set_torrents_note(&weak, format!("Добавлено локально (скрыто от Lampa): {hash}"));
                scope.finish(torrserver_core::ActivityStatus::Success, format!("Добавлено локально: {init_title}"), "Локальная БД", "");
                push_recent_logs(&ctrl_cl, &weak);
                return;
            }
        }

        let client = ctrl_cl.engine.build_client(&eng);
        match client.add_magnet(&magnet, dn_title.as_deref(), None).await {
            Ok(hash) => {
                let init_title = dn_title.unwrap_or_else(|| hash.clone());
                let merged = {
                    let mut backup = ctrl_cl.engine.backup.lock().unwrap_or_else(|e| e.into_inner());
                    backup.record_added(&hash, &init_title, &magnet, "Magnet", None);
                    let _ = backup.persist(&ctrl_cl.storage.paths.torrserver_dir, ctrl_cl.storage.read_only);
                    let cur = ctrl_cl.engine.live_torrents.lock().map(|g| g.clone()).unwrap_or_default();
                    merge_live_with_backup(&cur, &backup.records)
                };
                if let Ok(mut live) = ctrl_cl.engine.live_torrents.lock() { *live = merged; }
                assign_torrent_to_target_playlist(&ctrl_cl, &weak, &hash);
                let c_lan = Arc::clone(&ctrl_cl);
                let _ = tokio::task::spawn_blocking(move || crate::lan_bridge_app::sync_lan_bridge_state(&c_lan));
                ctrl_cl.details.wake_poster_fetcher();
                trigger_swarm_scrape(&ctrl_cl, weak.clone());
                ctrl_cl.logger.info(format!("Added magnet torrent: {hash}"));
                set_torrents_note(&weak, format!("Added torrent ({hash})"));
                scope.finish(torrserver_core::ActivityStatus::Success, format!("Раздача добавлена: {init_title}"), "MatriX", hash);
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("Add magnet failed: {err}"));
                set_torrents_note(&weak, format!("Add failed: {err}"));
                scope.finish(torrserver_core::ActivityStatus::Error, "Не удалось добавить magnet", "MatriX", err.to_string());
            }
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub fn paste_and_add_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        match get_clipboard_text() {
            Some(text) if normalize_magnet_or_hash(&text).is_some() => {
                add_magnet_action(&ctrl_cl, weak, text);
            }
            _ => set_torrents_note(&weak, "Clipboard does not contain a magnet link or infohash."),
        }
    });
}

pub fn pick_and_upload_torrent_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        if let Some(path) = pick_torrent_file() {
            upload_torrent_paths_action(&ctrl_cl, weak, vec![path]);
        }
    });
}

pub fn upload_torrent_paths_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    paths: Vec<PathBuf>,
) {
    if paths.is_empty() {
        return;
    }
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let eng = ctrl_cl
            .settings
            .lock()
            .map(|s| s.engine.clone())
            .unwrap_or_default();
        let client = ctrl_cl.engine.build_client(&eng);
        let mut uploaded = 0usize;

        for path in paths {
            match client.upload_torrent_file(&path).await {
                Ok(hash) => {
                    uploaded += 1;
                    let saved_name = if !ctrl_cl.storage.read_only && !hash.is_empty() {
                        let fname = format!("{hash}.torrent");
                        let dest = ctrl_cl.storage.paths.torrents_dir.join(&fname);
                        let src = path.clone();
                        let _ = tokio::task::spawn_blocking(move || {
                            if let Some(p) = dest.parent() {
                                let _ = fs::create_dir_all(p);
                            }
                            let _ = fs::copy(src, dest);
                        })
                        .await;
                        Some(fname)
                    } else {
                        None
                    };
                    let title = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&hash)
                        .to_string();
                    let magnet = build_magnet_with_trackers(&hash, &title);
                    {
                        let mut backup = ctrl_cl
                            .engine
                            .backup
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        backup.record_added(&hash, &title, &magnet, "Local .torrent", saved_name);
                        let _ = backup.persist(
                            &ctrl_cl.storage.paths.torrserver_dir,
                            ctrl_cl.storage.read_only,
                        );
                    }
                    assign_torrent_to_target_playlist(&ctrl_cl, &weak, &hash);
                    ctrl_cl.logger.info(format!(
                        "Uploaded .torrent {} (hash={hash})",
                        path.display()
                    ));
                }
                Err(err) => {
                    ctrl_cl.logger.warn(format!(
                        "Upload .torrent failed ({}): {err}",
                        path.display()
                    ));
                    set_torrents_note(&weak, format!("Upload failed: {err}"));
                }
            }
        }

        if uploaded > 0 {
            let merged = {
                let b = ctrl_cl.engine.backup.lock().unwrap_or_else(|e| e.into_inner());
                let cur = ctrl_cl.engine.live_torrents.lock().map(|g| g.clone()).unwrap_or_default();
                merge_live_with_backup(&cur, &b.records)
            };
            if let Ok(mut live) = ctrl_cl.engine.live_torrents.lock() {
                *live = merged;
            }
            let c_lan = Arc::clone(&ctrl_cl);
            let _ = tokio::task::spawn_blocking(move || {
                crate::lan_bridge_app::sync_lan_bridge_state(&c_lan);
            });
            let c_ui = Arc::clone(&ctrl_cl);
            let w_ui = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w_ui.upgrade() {
                    re_render_torrents_from_cache(&c_ui, &win);
                }
            });
            ctrl_cl.details.wake_poster_fetcher();
            trigger_swarm_scrape(&ctrl_cl, weak.clone());
            set_torrents_note(&weak, format!("Uploaded {uploaded} .torrent file(s)."));
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub(crate) use crate::torrent_playback::{ensure_torrent_in_matrix, mask_url_credentials};
pub use crate::torrent_playback::play_torrent_action;

pub fn drop_torrent_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>, hash: String) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let eng = ctrl_cl
            .settings
            .lock()
            .map(|s| s.engine.clone())
            .unwrap_or_default();
        let client = ctrl_cl.engine.build_client(&eng);
        match client.drop_torrent(&hash).await {
            Ok(()) => {
                ctrl_cl.logger.info(format!("Dropped cache/peers for {hash}"));
                set_torrents_note(&weak, format!("Cache dropped for {hash}"));
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("Drop failed: {err}"));
                set_torrents_note(&weak, format!("Drop failed: {err}"));
            }
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}

/// Drops RAM cache and active peer sessions for every warm/active torrent in TorrServer
/// without deleting any torrents from the user's list.
pub fn drop_all_cache_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let eng = ctrl_cl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
        let client = ctrl_cl.engine.build_client(&eng);
        let (list, from_live) = match client.list_torrents().await {
            Ok(live) => (live, true),
            Err(_) => (
                ctrl_cl.engine.live_torrents.lock().map(|g| g.clone()).unwrap_or_default(),
                false,
            ),
        };
        let active: Vec<(String, u64)> = list
            .iter()
            .filter(|t| {
                t.cache_bytes > 0
                    || matches!(t.status, TorrentStatus::Active | TorrentStatus::Buffering)
                    || t.down_speed_bps > 0
                    || t.up_speed_bps > 0
                    || (from_live && t.peers > 0)
            })
            .map(|t| (t.hash.clone(), t.cache_bytes))
            .collect();

        if active.is_empty() {
            let msg = "Кэш RAM уже пуст (активных раздач нет).";
            set_torrents_note(&weak, msg);
            show_toast(&ctrl_cl.runtime, &weak, msg);
            return;
        }

        let mut dropped = 0usize;
        let mut freed_bytes = 0u64;
        for (hash, cache_bytes) in active {
            if client.drop_torrent(&hash).await.is_ok() {
                dropped += 1;
                freed_bytes = freed_bytes.saturating_add(cache_bytes);
            }
        }

        if let Ok(fresh) = client.list_torrents().await {
            let merged = {
                let backup = ctrl_cl.engine.backup.lock().unwrap_or_else(|e| e.into_inner());
                merge_live_with_backup(&fresh, &backup.records)
            };
            if let Ok(mut live) = ctrl_cl.engine.live_torrents.lock() {
                *live = merged;
            }
            let c_ui = Arc::clone(&ctrl_cl);
            let w_ui = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w_ui.upgrade() {
                    win.set_telemetry_cache(SharedString::from("0 B"));
                    re_render_torrents_from_cache(&c_ui, &win);
                }
            });
        }

        let msg = if freed_bytes > 0 {
            format!("Кэш RAM сброшен ({dropped} разд., ~{}).", format_bytes(freed_bytes))
        } else {
            format!("Кэш RAM сброшен ({dropped} активн. разд.).")
        };
        ctrl_cl.logger.info(format!("Dropped RAM cache for {dropped} torrent(s)"));
        set_torrents_note(&weak, msg.clone());
        show_toast(&ctrl_cl.runtime, &weak, msg);
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub fn delete_torrent_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let eng = ctrl_cl
            .settings
            .lock()
            .map(|s| s.engine.clone())
            .unwrap_or_default();
        let client = ctrl_cl.engine.build_client(&eng);
        let server_res = client.remove_torrent(&hash).await;
        {
            let mut backup = ctrl_cl
                .engine
                .backup
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            backup.remove_local(
                &hash,
                &ctrl_cl.storage.paths.torrents_dir,
                ctrl_cl.storage.read_only,
            );
            let _ = backup.persist(
                &ctrl_cl.storage.paths.torrserver_dir,
                ctrl_cl.storage.read_only,
            );
        }
        if let Ok(mut live) = ctrl_cl.engine.live_torrents.lock() {
            live.retain(|t| !t.hash.eq_ignore_ascii_case(&hash));
        }
        let c_lan = Arc::clone(&ctrl_cl);
        let _ = tokio::task::spawn_blocking(move || {
            crate::lan_bridge_app::sync_lan_bridge_state(&c_lan);
        });
        match server_res {
            Ok(()) => {
                ctrl_cl.logger.info(format!("Deleted torrent {hash} from server & local backup"));
                set_torrents_note(&weak, format!("Deleted torrent {hash}"));
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("Removed {hash} from local backup (server: {err})"));
                set_torrents_note(&weak, format!("Удалено из библиотеки ({hash})"));
            }
        }
        let ctrl_ui = Arc::clone(&ctrl_cl);
        let weak_ui = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak_ui.upgrade() {
                crate::engine_bridge::re_render_torrents_from_cache(&ctrl_ui, &win);
            }
        });
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub fn copy_magnet_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>, hash: String) {
    let title = ctrl
        .engine
        .find_torrent(&hash)
        .map(|t| t.title)
        .unwrap_or_default();
    let magnet = build_magnet_with_trackers(&hash, &title);
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || match set_clipboard_text(&magnet) {
        Ok(()) => {
            if let Ok(mut last) = ctrl_cl.engine.last_clipboard_magnet.lock() {
                *last = magnet;
            }
            set_torrents_note(&weak, "Magnet copied to clipboard (with public trackers).");
        }
        Err(err) => set_torrents_note(&weak, format!("Clipboard error: {err}")),
    });
}

pub fn download_m3u_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: Option<String>,
) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let eng = ctrl_cl
            .settings
            .lock()
            .map(|s| s.engine.clone())
            .unwrap_or_default();
        let client = ctrl_cl.engine.build_client(&eng);
        match client.fetch_playlist_m3u(hash.as_deref()).await {
            Ok(content) => {
                let fname = match hash {
                    Some(ref h) => format!("{h}.m3u"),
                    None => "all.m3u".to_string(),
                };
                let dest = ctrl_cl.storage.paths.playlists_dir.join(&fname);
                let write_dest = dest.clone();
                let res = tokio::task::spawn_blocking(move || {
                    if let Some(p) = write_dest.parent() {
                        fs::create_dir_all(p)?;
                    }
                    fs::write(write_dest, content)
                })
                .await;
                match res {
                    Ok(Ok(())) => {
                        ctrl_cl.logger.info(format!("Saved playlist: {}", dest.display()));
                        set_torrents_note(&weak, format!("Saved playlist: {}", dest.display()));
                    }
                    _ => set_torrents_note(&weak, "Failed to save .m3u playlist to disk."),
                }
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("Playlist fetch failed: {err}"));
                set_torrents_note(&weak, format!("Playlist error: {err}"));
            }
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub use crate::torrent_import::{export_torrents_json_action, import_torrents_json_action};

pub(crate) fn set_torrents_note(weak: &slint::Weak<MainWindow>, msg: impl Into<String>) {
    let text = msg.into();
    let weak_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = weak_ui.upgrade() {
            win.set_torrents_status_note(SharedString::from(text));
        }
    });
}

pub(crate) fn push_recent_logs(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let logs = ctrl.logger.recent_events();
    let weak_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = weak_ui.upgrade() {
            push_logs_to_ui(&win, &logs);
        }
    });
}
