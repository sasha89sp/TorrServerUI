use std::fs;
use std::sync::Arc;
use torrserver_core::{build_magnet_with_trackers, select_next_unwatched_file};
use torrserver_infra::fetch_torrent_details;
use torrserver_platform::launch_video_player_with_title;
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::details_state::parse_watched_files_json;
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
    let backup_rec = ctrl
        .engine
        .backup
        .lock()
        .ok()
        .and_then(|b| {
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
    let poster = backup_rec.as_ref().and_then(|r| r.poster.as_deref());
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

        let db = ctrl_cl.db.clone();
        let h_db = hash.to_ascii_lowercase();
        let watched_ids: Vec<i32> = tokio::task::spawn_blocking(move || {
            db.get_torrent_note(&h_db)
                .ok()
                .flatten()
                .map(|n| {
                    parse_watched_files_json(&n.watched_files_json)
                        .into_iter()
                        .collect()
                })
                .unwrap_or_default()
        })
        .await
        .unwrap_or_default();

        let details_opt = ensure_torrent_in_matrix(&ctrl_cl, &client, &hash, &title).await;
        let smart_series_target = details_opt.as_ref().and_then(|details| {
            if details.files.len() > 1 {
                select_next_unwatched_file(&details.files, &watched_ids)
            } else {
                None
            }
        });

        let (target, play_title, preload_file_id) = if let Some(ep) = smart_series_target {
            let label = match ep.episode_tag {
                Some(ref tag) => format!("{title} ({tag})"),
                None => ep.file_name.clone(),
            };
            if ep.is_resume {
                show_toast(&ctrl_cl.runtime, &weak, format!("▶ Продолжить: {label}"));
            }
            (
                client.build_stream_url(&hash, ep.file_id, &ep.file_name),
                label,
                ep.file_id,
            )
        } else if let Some(single) = details_opt
            .as_ref()
            .and_then(|d| d.files.first())
            .filter(|_| details_opt.as_ref().map(|d| d.files.len()).unwrap_or(0) == 1)
        {
            (
                client.build_stream_url(&hash, single.id, &single.path),
                title.clone(),
                single.id,
            )
        } else {
            let url_or_m3u = match client.fetch_playlist_m3u(Some(&hash)).await {
                Ok(m3u_content)
                    if torrserver_infra::TorrServerClient::m3u_has_valid_streams(&m3u_content)
                        && !ctrl_cl.storage.read_only =>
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
            (url_or_m3u, title.clone(), 1)
        };

        client.preload_torrent(&hash, preload_file_id).await;

        let player_label = player_exe
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "system-default".to_string());
        let logged_target = mask_url_credentials(&target);
        ctrl_cl.logger.info(format!(
            "Launching player ({player_label}) -> {logged_target}"
        ));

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
