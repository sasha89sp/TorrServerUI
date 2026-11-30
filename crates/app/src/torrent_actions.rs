use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use torrserver_core::{
    build_magnet_with_trackers, normalize_magnet_or_hash, select_next_unwatched_file,
};
use torrserver_infra::{fetch_torrent_details, TorrentsBackupStore};
use torrserver_platform::{
    get_clipboard_text, launch_video_player_with_title, pick_json_file, pick_torrent_file,
    set_clipboard_text,
};
use torrserver_ui::slint::{self, SharedString};
use torrserver_ui::MainWindow;

use crate::details_state::parse_watched_files_json;
use crate::downloads_bridge::notify_playback_started;
use crate::history_bridge::record_playback_in_history;
use crate::playlists_bridge::assign_torrent_to_target_playlist;
use crate::stage8_helpers::show_toast;
use crate::ui_sync::push_logs_to_ui;
use crate::viewmodel::AppController;

pub fn add_magnet_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>, raw: String) {
    let Some(magnet) = normalize_magnet_or_hash(&raw) else {
        set_torrents_note(&weak, "Invalid magnet link or infohash.");
        return;
    };
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let eng = ctrl_cl
            .settings
            .lock()
            .map(|s| s.engine.clone())
            .unwrap_or_default();
        let client = ctrl_cl.engine.build_client(&eng);
        match client.add_magnet(&magnet, None, None).await {
            Ok(hash) => {
                {
                    let mut backup = ctrl_cl
                        .engine
                        .backup
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    backup.record_added(&hash, &hash, &magnet, "Magnet", None);
                    let _ = backup.persist(
                        &ctrl_cl.storage.paths.torrserver_dir,
                        ctrl_cl.storage.read_only,
                    );
                }
                assign_torrent_to_target_playlist(&ctrl_cl, &weak, &hash);
                ctrl_cl.logger.info(format!("Added magnet torrent: {hash}"));
                set_torrents_note(&weak, format!("Added torrent ({hash})"));
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("Add magnet failed: {err}"));
                set_torrents_note(&weak, format!("Add failed: {err}"));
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
            set_torrents_note(&weak, format!("Uploaded {uploaded} .torrent file(s)."));
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub fn play_torrent_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>, hash: String) {
    notify_playback_started(ctrl, &weak);
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let settings = ctrl_cl
            .settings
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        let client = ctrl_cl.engine.build_client(&settings.engine);
        let player_exe = ctrl_cl.engine.resolve_selected_player_exe(&settings.player);
        let custom_args = settings.player.custom_args.clone();
        let title = ctrl_cl
            .engine
            .find_torrent(&hash)
            .map(|t| t.title)
            .unwrap_or_else(|| "video.mkv".to_string());

        // Smart Continue: for multi-file series, pick the next unwatched episode.
        let db = ctrl_cl.db.clone();
        let h_db = hash.to_ascii_lowercase();
        let watched_ids: Vec<i32> = tokio::task::spawn_blocking(move || {
            db.get_torrent_note(&h_db)
                .ok()
                .flatten()
                .map(|n| parse_watched_files_json(&n.watched_files_json).into_iter().collect())
                .unwrap_or_default()
        })
        .await
        .unwrap_or_default();

        let smart_series_target = match fetch_torrent_details(&client, &hash).await {
            Ok(details) if details.files.len() > 1 => {
                select_next_unwatched_file(&details.files, &watched_ids)
            }
            _ => None,
        };

        let (target, play_title) = if let Some(ep) = smart_series_target {
            let label = match ep.episode_tag {
                Some(ref tag) => format!("{title} ({tag})"),
                None => ep.file_name.clone(),
            };
            if ep.is_resume {
                show_toast(&ctrl_cl.runtime, &weak, format!("▶ Продолжить: {label}"));
            }
            (client.build_stream_url(&hash, ep.file_id, &ep.file_name), label)
        } else {
            let url_or_m3u = match client.fetch_playlist_m3u(Some(&hash)).await {
                Ok(m3u_content) if !m3u_content.trim().is_empty() && !ctrl_cl.storage.read_only => {
                    let m3u_path = ctrl_cl
                        .storage
                        .paths
                        .playlists_dir
                        .join(format!("{hash}.m3u"));
                    let write_path = m3u_path.clone();
                    let write_ok = tokio::task::spawn_blocking(move || {
                        if let Some(p) = write_path.parent() {
                            let _ = fs::create_dir_all(p);
                        }
                        fs::write(write_path, m3u_content)
                    })
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .is_some();
                    if write_ok {
                        m3u_path.display().to_string()
                    } else {
                        client.build_stream_url(&hash, 1, &title)
                    }
                }
                _ => client.build_stream_url(&hash, 1, &title),
            };
            (url_or_m3u, title.clone())
        };

        let title_for_player = play_title.clone();
        let launch_res = tokio::task::spawn_blocking(move || {
            launch_video_player_with_title(
                player_exe.as_deref(),
                &custom_args,
                &target,
                Some(&title_for_player),
            )
        })
        .await;

        match launch_res {
            Ok(Ok(())) => {
                let (tracker, size_bytes) = ctrl_cl
                    .engine
                    .find_torrent(&hash)
                    .map(|t| (t.tracker, t.size_bytes))
                    .unwrap_or_default();
                let magnet = build_magnet_with_trackers(&hash, &title);
                record_playback_in_history(
                    &ctrl_cl,
                    &weak,
                    &hash,
                    &play_title,
                    &magnet,
                    &tracker,
                    "",
                    size_bytes,
                );
                ctrl_cl.logger.info(format!("Launched playback for {hash}"));
                set_torrents_note(&weak, format!("Playing: {play_title}"));
            }
            Ok(Err(err)) => {
                ctrl_cl.logger.warn(format!("Player launch failed: {err}"));
                set_torrents_note(&weak, format!("Player error: {err}"));
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("Player task failed: {err}"));
            }
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}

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
        match client.remove_torrent(&hash).await {
            Ok(()) => {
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
                ctrl_cl.logger.info(format!("Deleted torrent {hash} from server & local backup"));
                set_torrents_note(&weak, format!("Deleted torrent {hash}"));
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("Delete failed: {err}"));
                set_torrents_note(&weak, format!("Delete failed: {err}"));
            }
        }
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

pub fn export_torrents_json_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let store = ctrl_cl
            .engine
            .backup
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        match store.export_to_json(&ctrl_cl.storage.paths.exports_dir) {
            Ok(path) => {
                ctrl_cl.logger.info(format!("Exported torrents JSON: {}", path.display()));
                set_torrents_note(&weak, format!("Exported: {}", path.display()));
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("JSON export failed: {err}"));
                set_torrents_note(&weak, format!("Export failed: {err}"));
            }
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub fn import_torrents_json_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let Some(path) = pick_json_file() else {
            return;
        };
        let records = match TorrentsBackupStore::parse_import_json(&path) {
            Ok(list) => list,
            Err(err) => {
                ctrl_cl.logger.warn(format!("JSON import parse failed: {err}"));
                set_torrents_note(&weak, format!("Import failed: {err}"));
                return;
            }
        };
        let total = records.len();
        let ctrl_async = Arc::clone(&ctrl_cl);
        let weak_async = weak.clone();
        ctrl_cl.runtime.spawn(async move {
            let eng = ctrl_async
                .settings
                .lock()
                .map(|s| s.engine.clone())
                .unwrap_or_default();
            let client = ctrl_async.engine.build_client(&eng);
            let mut added = 0usize;
            for rec in records {
                if client
                    .add_magnet(&rec.magnet, Some(&rec.title), None)
                    .await
                    .is_ok()
                {
                    added += 1;
                }
            }
            ctrl_async
                .logger
                .info(format!("Imported {added}/{total} torrent(s) from JSON"));
            set_torrents_note(&weak_async, format!("Imported {added}/{total} torrent(s)."));
            push_recent_logs(&ctrl_async, &weak_async);
        });
    });
}

fn set_torrents_note(weak: &slint::Weak<MainWindow>, msg: impl Into<String>) {
    let text = msg.into();
    let weak_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = weak_ui.upgrade() {
            win.set_torrents_status_note(SharedString::from(text));
        }
    });
}

fn push_recent_logs(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let logs = ctrl.logger.recent_events();
    let weak_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = weak_ui.upgrade() {
            push_logs_to_ui(&win, &logs);
        }
    });
}
