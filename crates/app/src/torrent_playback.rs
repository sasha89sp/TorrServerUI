use std::collections::HashSet;
use std::fs;
use std::sync::Arc;
use torrserver_core::{
    build_magnet_with_trackers, extract_episode_code, format_mmss, select_next_unwatched_file,
    PlaybackPosition, TorrentFile, TorrentNote,
};
use torrserver_infra::fetch_torrent_details;
use torrserver_platform::{launch_video_player_with_ipc, PlayerLaunchRequest};
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::details_state::{format_watched_files_json, now_unix_secs, parse_watched_files_json};
use crate::downloads_bridge::notify_playback_started;
use crate::history_bridge::record_playback_in_history;
use crate::stage8_helpers::show_toast;
use crate::torrent_actions::{push_recent_logs, set_torrents_note};
use crate::viewmodel::AppController;

pub(crate) async fn ensure_torrent_in_matrix(
    ctrl: &Arc<AppController>,
    client: &torrserver_infra::TorrServerClient,
    hash: &str,
    title: &str,
) -> Option<torrserver_core::TorrentDetailsData> {
    if let Ok(details) = fetch_torrent_details(client, hash).await {
        if !details.hash.is_empty() || !details.files.is_empty() {
            return Some(details);
        }
    }
    let backup_rec = ctrl.engine.backup.lock().ok().and_then(|b| {
        b.records
            .get(&hash.to_ascii_lowercase())
            .or_else(|| b.records.values().find(|r| r.hash.eq_ignore_ascii_case(hash)))
            .cloned()
    });
    let magnet = backup_rec
        .as_ref()
        .map(|r| r.magnet.clone())
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| build_magnet_with_trackers(hash, title));
    let poster = backup_rec
        .as_ref()
        .and_then(|r| r.poster.as_deref())
        .filter(|p| p.starts_with("http://") || p.starts_with("https://"));
    let eff_title = backup_rec
        .as_ref()
        .map(|r| r.title.as_str())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or(title);
    match client.add_magnet(&magnet, Some(eff_title), poster).await {
        Ok(_) => {
            ctrl.logger.info(format!(
                "Auto-registered torrent {hash} in MatriX before playback"
            ));
            fetch_torrent_details(client, hash).await.ok()
        }
        Err(err) => {
            ctrl.logger
                .warn(format!("Pre-play MatriX register skipped for {hash}: {err}"));
            None
        }
    }
}

pub(crate) fn mask_url_credentials(raw: &str) -> String {
    if let Some(scheme_end) = raw.find("://") {
        let rest = &raw[scheme_end + 3..];
        if let Some(at_pos) = rest.find('@') {
            let slash_pos = rest.find('/').unwrap_or(rest.len());
            if at_pos < slash_pos {
                return format!("{}://***@{}", &raw[..scheme_end], &rest[at_pos + 1..]);
            }
        }
    }
    raw.to_string()
}

/// Builds an `.m3u` playlist containing ALL video episodes of a series, ordered starting from
/// `start_file_id` (so every player automatically starts on the next unwatched episode while
/// still exposing the full season with `[✓]` tags on watched episodes for Next/Prev navigation).
fn build_series_m3u_playlist(
    client: &torrserver_infra::TorrServerClient,
    hash: &str,
    files: &[TorrentFile],
    watched: &HashSet<i32>,
    start_file_id: i32,
) -> String {
    let mut videos: Vec<&TorrentFile> = files.iter().filter(|f| f.is_video).collect();
    if videos.is_empty() {
        videos = files.iter().collect();
    }
    videos.sort_by(|a, b| {
        let ka = extract_episode_code(&a.path);
        let kb = extract_episode_code(&b.path);
        match (ka, kb) {
            (Some(ea), Some(eb)) => ea.cmp(&eb).then_with(|| a.id.cmp(&b.id)),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.path.to_lowercase().cmp(&b.path.to_lowercase()),
        }
    });

    let start_pos = videos
        .iter()
        .position(|f| f.id == start_file_id)
        .unwrap_or(0);

    let mut ordered = Vec::with_capacity(videos.len());
    ordered.extend_from_slice(&videos[start_pos..]);
    ordered.extend_from_slice(&videos[..start_pos]);

    let mut out = String::from("#EXTM3U\n");
    for f in ordered {
        let short_name = f
            .path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&f.path)
            .replace(['\r', '\n'], " ");
        let prefix = if f.id == start_file_id {
            "▶ "
        } else if watched.contains(&f.id) || f.watched {
            "[✓] "
        } else {
            ""
        };
        let label = match extract_episode_code(&f.path) {
            Some(code) => format!("{prefix}{code} — {short_name}"),
            None => format!("{prefix}{short_name}"),
        };
        let url = client.build_stream_url(hash, f.id, &f.path);
        out.push_str(&format!("#EXTINF:-1,{label}\n{url}\n"));
    }
    out
}

pub fn play_torrent_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>, hash: String) {
    notify_playback_started(ctrl, &weak);
    let ctrl_cl = Arc::clone(ctrl);
    let init_t = ctrl_cl.engine.find_torrent(&hash).map(|t| t.title).unwrap_or_else(|| "Видео".to_string());
    crate::activity_traces::spawn_traced(ctrl, "Плеер", format!("Запуск: {init_t}"), "Видеоплеер", move |scope| async move {
        let settings = ctrl_cl.settings.lock().map(|s| s.clone()).unwrap_or_default();
        let client = ctrl_cl.engine.build_client(&settings.engine);
        let player_exe = ctrl_cl.engine.resolve_selected_player_exe(&settings.player);
        let custom_args = settings.player.custom_args.clone();
        let title = init_t;
        if player_exe.is_none()
            && crate::simple_mode_bridge::maybe_prompt_macos_player(&ctrl_cl, &weak, &title)
        {
            scope.finish(torrserver_core::ActivityStatus::Skipped, "Выбор внешнего плеера", "Плеер", "");
            return;
        }
        scope.step(torrserver_core::ActivityStatus::Running, "Подготовка потока MatriX", "MatriX", &title);

        let db = ctrl_cl.db.clone();
        let h_db = hash.to_ascii_lowercase();
        let (existing_note, mut watched_set): (String, HashSet<i32>) =
            tokio::task::spawn_blocking(move || {
                db.get_torrent_note(&h_db)
                    .ok()
                    .flatten()
                    .map(|n| (n.note, parse_watched_files_json(&n.watched_files_json)))
                    .unwrap_or_default()
            })
            .await
            .unwrap_or_default();

        // Merge viewed episodes stored on TorrServer MatriX (`/viewed`) for LAN sync.
        if let Ok(remote_viewed) = client.list_viewed(&hash).await {
            for id in remote_viewed {
                watched_set.insert(id);
            }
        }
        let watched_vec: Vec<i32> = watched_set.iter().copied().collect();

        let details_opt = ensure_torrent_in_matrix(&ctrl_cl, &client, &hash, &title).await;
        let video_count = details_opt
            .as_ref()
            .map(|d| d.files.iter().filter(|f| f.is_video).count())
            .unwrap_or(0);
        let smart_series_target = details_opt.as_ref().and_then(|details| {
            if details.files.len() > 1 {
                select_next_unwatched_file(&details.files, &watched_vec)
            } else {
                None
            }
        });

        let mut auto_marked_file_id: Option<i32> = None;
        let (target, play_title) = if let (Some(ep), Some(details)) =
            (smart_series_target, details_opt.as_ref())
        {
            let label = match ep.episode_tag {
                Some(ref tag) => format!("{title} ({tag})"),
                None => ep.file_name.clone(),
            };
            auto_marked_file_id = Some(ep.file_id);
            if ep.is_resume {
                show_toast(&ctrl_cl.runtime, &weak, format!("▶ Продолжить: {label}"));
            }
            if video_count > 1 && !ctrl_cl.storage.read_only && !cfg!(target_os = "android") {
                let m3u_body =
                    build_series_m3u_playlist(&client, &hash, &details.files, &watched_set, ep.file_id);
                let m3u_path = ctrl_cl
                    .storage
                    .paths
                    .playlists_dir
                    .join(format!("{hash}_series.m3u"));
                let wp = m3u_path.clone();
                let write_ok = tokio::task::spawn_blocking(move || {
                    if let Some(p) = wp.parent() {
                        let _ = fs::create_dir_all(p);
                    }
                    fs::write(wp, m3u_body)
                })
                .await
                .ok()
                .and_then(Result::ok)
                .is_some();
                if write_ok {
                    (m3u_path.display().to_string(), label)
                } else {
                    (client.build_stream_url(&hash, ep.file_id, &ep.file_name), label)
                }
            } else {
                (client.build_stream_url(&hash, ep.file_id, &ep.file_name), label)
            }
        } else if let Some(single) = details_opt
            .as_ref()
            .and_then(|d| d.files.first())
            .filter(|_| details_opt.as_ref().map(|d| d.files.len()).unwrap_or(0) == 1)
        {
            auto_marked_file_id = Some(single.id);
            (
                client.build_stream_url(&hash, single.id, &single.path),
                title.clone(),
            )
        } else {
            let url_or_m3u = match client.fetch_playlist_m3u(Some(&hash)).await {
                Ok(m3u_content)
                    if torrserver_infra::TorrServerClient::m3u_has_valid_streams(&m3u_content)
                        && !ctrl_cl.storage.read_only
                        && !cfg!(target_os = "android") =>
                {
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

        let active_file_id = auto_marked_file_id.unwrap_or(1);
        let is_series_hint = details_opt
            .as_ref()
            .map(|d| d.files.len() > 1)
            .unwrap_or(false);
        let resume_secs = ctrl_cl
            .details
            .get_playback_position(&hash, active_file_id)
            .and_then(|(pos, dur)| {
                let probe = PlaybackPosition {
                    hash: String::new(),
                    file_id: active_file_id,
                    position_secs: pos,
                    duration_secs: dur,
                    updated_at: 0,
                };
                probe.should_resume().then_some(pos)
            });
        if let Some(sec) = resume_secs {
            show_toast(
                &ctrl_cl.runtime,
                &weak,
                format!("▶ Продолжить с {} — {play_title}", format_mmss(sec)),
            );
        }

        let player_label = player_exe
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "system-default".to_string());
        let logged_target = mask_url_credentials(&target);
        ctrl_cl.logger.info(format!(
            "Launching player ({player_label}) -> {logged_target}"
        ));
        crate::music_bridge::pause_music_for_video_if_enabled(&ctrl_cl, &weak);

        let has_bundled_mpv_exe = !cfg!(target_os = "android")
            && player_exe
                .as_deref()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .map(|n| n.eq_ignore_ascii_case("mpv.exe") || n.eq_ignore_ascii_case("mpv"))
                .unwrap_or(false);
        let embedded_ok = if settings.player.use_embedded_player
            && !cfg!(target_os = "android")
            && !has_bundled_mpv_exe
        {
            let mut playlist_entries: Vec<torrserver_core::PlayerPlaylistEntry> = Vec::new();
            let mut initial_url = target.clone();
            if let Some(ref d) = details_opt {
                let mut vids: Vec<&TorrentFile> = d.files.iter().filter(|f| f.is_video).collect();
                if vids.is_empty() {
                    vids = d.files.iter().collect();
                }
                vids.sort_by(|a, b| {
                    extract_episode_code(&a.path)
                        .cmp(&extract_episode_code(&b.path))
                        .then_with(|| a.id.cmp(&b.id))
                });
                for f in vids {
                    let url = client.build_stream_url(&hash, f.id, &f.path);
                    if f.id == active_file_id {
                        initial_url = url.clone();
                    }
                    let short = f.path.rsplit(['/', '\\']).next().unwrap_or(&f.path).to_string();
                    let label = match extract_episode_code(&f.path) {
                        Some(code) => format!("{code} — {short}"),
                        None => short,
                    };
                    playlist_entries.push(torrserver_core::PlayerPlaylistEntry {
                        file_id: f.id,
                        title: label,
                        target: url,
                        watched: watched_set.contains(&f.id) || f.watched,
                        ready_hint: "Поток MatriX (Range HTTP)".to_string(),
                    });
                }
            }
            let c_ep = Arc::clone(&ctrl_cl);
            let w_ep = weak.clone();
            let title_ep = play_title.clone();
            let h_ep = hash.clone();
            match tokio::task::spawn_blocking(move || {
                crate::embedded_player_bridge::play_in_embedded_player(
                    &c_ep,
                    &w_ep,
                    initial_url,
                    title_ep,
                    h_ep,
                    active_file_id,
                    is_series_hint,
                    resume_secs,
                    playlist_entries,
                )
            })
            .await
            {
                Ok(Ok(())) => {
                    ctrl_cl.logger.info(format!("Started embedded libmpv player -> {logged_target}"));
                    scope.finish(torrserver_core::ActivityStatus::Success, format!("Запущен встроенный libmpv: {play_title}"), "libmpv", "");
                    true
                }
                Ok(Err(err)) => {
                    ctrl_cl.logger.warn(format!("Embedded libmpv unavailable, falling back to external player: {err}"));
                    scope.step(torrserver_core::ActivityStatus::Retry, "Встроенный libmpv недоступен — внешний плеер", "libmpv", &err);
                    false
                }
                Err(err) => {
                    ctrl_cl.logger.warn(format!("Embedded libmpv spawn_blocking failed, falling back: {err}"));
                    false
                }
            }
        } else {
            let _ = &scope;
            false
        };

        let title_for_player = play_title.clone();
        let launch_res = if embedded_ok {
            Ok(Ok(None))
        } else {
            tokio::task::spawn_blocking(move || {
                launch_video_player_with_ipc(PlayerLaunchRequest {
                    player_exe: player_exe.as_deref(),
                    custom_args: &custom_args,
                    target: &target,
                    media_title: Some(&title_for_player),
                    start_secs: resume_secs,
                })
            })
            .await
        };

        match launch_res {
            Ok(Ok(ipc_handle_opt)) => {
                if let Some(ipc_handle) = ipc_handle_opt {
                    crate::playback_ipc::spawn_player_position_monitor(
                        &ctrl_cl,
                        weak.clone(),
                        ipc_handle,
                        hash.clone(),
                        active_file_id,
                        is_series_hint,
                    );
                }
                if let Some(ref d) = details_opt {
                    ctrl_cl.details.set_files_for_hash(&hash, &d.files);
                }
                // Mark started episode as watched locally and on MatriX `/viewed`
                if let Some(fid) = auto_marked_file_id {
                    ctrl_cl.details.clear_recently_unwatched(&hash, fid);
                    watched_set.insert(fid);
                    ctrl_cl.details.set_watched_for_hash(&hash, &watched_set);
                    crate::episode_sync::recompute_card_play_label(&ctrl_cl, &hash, details_opt.as_ref().map(|d| d.files.len() > 1).unwrap_or(false));
                    if ctrl_cl.details.current_selected_hash().eq_ignore_ascii_case(&hash) {
                        if let Ok(mut g) = ctrl_cl.details.watched_ids.lock() {
                            *g = watched_set.clone();
                        }
                    }
                    let rec = TorrentNote {
                        hash: hash.to_ascii_lowercase(),
                        note: existing_note,
                        watched_files_json: format_watched_files_json(&watched_set),
                        updated_at: now_unix_secs(),
                    };
                    let db2 = ctrl_cl.db.clone();
                    let c_lan = Arc::clone(&ctrl_cl);
                    let w_ui = weak.clone();
                    let h_ui = hash.to_ascii_lowercase();
                    let w_snap = watched_set.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        let _ = db2.upsert_torrent_note(&rec);
                        crate::lan_bridge_app::sync_lan_bridge_state(&c_lan);
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(win) = w_ui.upgrade() {
                                if c_lan.details.current_selected_hash().eq_ignore_ascii_case(&h_ui) {
                                    let files = c_lan.details.snapshot_files();
                                    let vo = c_lan.details.video_only();
                                    crate::details_ui::push_files_to_ui(&c_lan, &win, &h_ui, &files, &w_snap, vo);
                                }
                                crate::engine_bridge::re_render_torrents_from_cache(&c_lan, &win);
                            }
                        });
                    })
                    .await;
                    let _ = client.mark_file_viewed(&hash, fid).await;
                }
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
                set_torrents_note(&weak, format!("Playing: {play_title}"));
            }
            Ok(Err(err)) => {
                ctrl_cl.logger.warn(format!("Player launch failed: {err}"));
                set_torrents_note(&weak, format!("Player error: {err}"));
                show_toast(&ctrl_cl.runtime, &weak, format!("Ошибка плеера: {err}"));
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("Player task failed: {err}"));
            }
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}
