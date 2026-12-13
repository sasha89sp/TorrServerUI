use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use torrserver_core::{
    build_youtube_trailer_search_url, format_bytes, format_mmss, format_speed,
    select_next_unwatched_file, PeerInfo, PlaybackPosition, TorrentFile, TorrentItem,
    TorrentMetadata, TorrentNote, SPEED_HISTORY_POINTS,
};
use torrserver_platform::{
    launch_video_player_with_ipc, resolve_portable_path, PlayerLaunchRequest,
};
use torrserver_ui::slint::{self, ComponentHandle, Image, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    DetailsState, FrameThumbRow, MainWindow, PeerRow, SpeedPoint, TorrentFileRow,
};

use crate::details_state::{format_watched_files_json, now_unix_secs};
use crate::downloads_bridge::notify_playback_started;
use crate::history_bridge::record_playback_in_history;
use crate::ui_sync::push_logs_to_ui;
use crate::viewmodel::AppController;

pub fn init_details_speed_graph(ui: &MainWindow) {
    let empty: Vec<SpeedPoint> = (0..SPEED_HISTORY_POINTS).map(|_| SpeedPoint { ratio: 0.06 }).collect();
    let ds = ui.global::<DetailsState>();
    ds.set_speed_points(ModelRc::new(VecModel::from(empty)));
    ds.set_speed_peak_text(SharedString::from("0 B/s"));
    ds.set_speed_current_text(SharedString::from("0 B/s"));
}

pub fn record_selected_speed_tick(
    ctrl: &Arc<AppController>,
    torrents: &[TorrentItem],
) -> Option<(Vec<f32>, String, String)> {
    let selected = ctrl.details.current_selected_hash();
    if selected.is_empty() {
        return None;
    }
    let current_bps = torrents
        .iter()
        .find(|t| t.hash.eq_ignore_ascii_case(&selected))
        .map(|t| t.down_speed_bps)
        .unwrap_or(0);

    let mut hist = ctrl
        .details
        .speed_history
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    hist.push(current_bps);
    let ratios: Vec<f32> = hist
        .normalized_points()
        .into_iter()
        .map(|(r, _)| r)
        .collect();
    let peak = format_speed(hist.peak_bps());
    let current = format_speed(current_bps);
    Some((ratios, peak, current))
}

pub fn apply_speed_graph_to_ui(
    ui: &MainWindow,
    ratios: &[f32],
    peak_text: &str,
    current_text: &str,
) {
    let pts: Vec<SpeedPoint> = ratios
        .iter()
        .copied()
        .map(|ratio| SpeedPoint { ratio })
        .collect();
    let ds = ui.global::<DetailsState>();
    ds.set_speed_points(ModelRc::new(VecModel::from(pts)));
    ds.set_speed_peak_text(SharedString::from(peak_text));
    ds.set_speed_current_text(SharedString::from(current_text));
}

pub fn push_files_to_ui(
    ctrl: &Arc<AppController>,
    ui: &MainWindow,
    hash: &str,
    files: &[TorrentFile],
    watched: &HashSet<i32>,
    video_only: bool,
) {
    let rows: Vec<TorrentFileRow> = files
        .iter()
        .filter(|f| !video_only || f.is_video)
        .map(|f| {
            let name = f
                .path
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(&f.path)
                .to_string();
            TorrentFileRow {
                id: f.id,
                name: SharedString::from(name),
                path: SharedString::from(f.path.as_str()),
                size_text: SharedString::from(format_bytes(f.size_bytes)),
                codec: SharedString::from(f.codec.as_str()),
                is_video: f.is_video,
                watched: watched.contains(&f.id),
                is_downloaded: ctrl.downloads.is_file_downloaded(hash, f.id),
                is_queued: ctrl.downloads.is_file_queued(hash, f.id),
            }
        })
        .collect();
    let ds = ui.global::<DetailsState>();
    ds.set_files(ModelRc::new(VecModel::from(rows)));
    ds.set_is_downloaded(ctrl.downloads.is_torrent_downloaded(hash));
    ds.set_is_queued(ctrl.downloads.is_torrent_queued(hash));

    let watched_vec: Vec<i32> = watched.iter().copied().collect();
    let target_fid = select_next_unwatched_file(files, &watched_vec)
        .map(|t| t.file_id)
        .or_else(|| files.first().map(|f| f.id))
        .unwrap_or(1);
    let resume_sfx = resume_seconds_for(ctrl, hash, target_fid)
        .map(|p| format!(" ({})", format_mmss(p)))
        .unwrap_or_default();
    let smart_label = match select_next_unwatched_file(files, &watched_vec) {
        Some(target) if target.is_resume || !resume_sfx.is_empty() => match target.episode_tag {
            Some(ep) => format!("▶ Продолжить {ep}{resume_sfx}"),
            None => format!("▶ Продолжить{resume_sfx}"),
        },
        Some(target) if files.len() > 1 => match target.episode_tag {
            Some(ep) => format!("▶ Смотреть {ep}"),
            None => "▶ Смотреть".to_string(),
        },
        _ => format!("▶ Смотреть{resume_sfx}"),
    };
    ds.set_smart_play_label(SharedString::from(smart_label));
}

fn resume_seconds_for(ctrl: &AppController, hash: &str, file_id: i32) -> Option<u64> {
    ctrl.details.get_playback_position(hash, file_id).and_then(|(p, d)| {
        let rec = PlaybackPosition {
            hash: String::new(),
            file_id,
            position_secs: p,
            duration_secs: d,
            updated_at: 0,
        };
        rec.should_resume().then_some(p)
    })
}

pub fn push_peers_to_ui(ui: &MainWindow, peers: &[PeerInfo]) {
    let rows: Vec<PeerRow> = peers
        .iter()
        .map(|p| PeerRow {
            address: SharedString::from(p.address.as_str()),
            client: SharedString::from(p.client.as_str()),
            progress_text: SharedString::from(format!("{}%", p.progress_pct)),
            speed_text: SharedString::from(format_speed(p.speed_bps)),
        })
        .collect();
    ui.global::<DetailsState>()
        .set_peers(ModelRc::new(VecModel::from(rows)));
}

pub fn push_metadata_and_frames_to_ui(
    ui: &MainWindow,
    meta: &TorrentMetadata,
    origin_label: &str,
) {
    let ds = ui.global::<DetailsState>();
    ds.set_meta_loading(false);
    ds.set_meta_title(SharedString::from(meta.title.as_str()));
    ds.set_meta_original_title(SharedString::from(meta.original_title.as_str()));
    ds.set_meta_year(SharedString::from(
        meta.year.map(|y| y.to_string()).unwrap_or_default(),
    ));

    let mut sub_parts = Vec::new();
    let orig = meta.original_title.trim();
    if !orig.is_empty() && !orig.eq_ignore_ascii_case(meta.title.trim()) {
        sub_parts.push(orig.to_string());
    }
    if !meta.countries.is_empty() {
        sub_parts.push(meta.countries.join(", "));
    }
    if let Some(mins) = meta.runtime_min {
        sub_parts.push(format!("{mins} мин"));
    }
    ds.set_meta_subtitle(SharedString::from(sub_parts.join(" • ")));

    ds.set_meta_rating_kp(SharedString::from(
        meta.rating_kp
            .map(|kp| format!("КП {kp:.1}"))
            .unwrap_or_default(),
    ));
    ds.set_meta_rating_imdb(SharedString::from(
        meta.rating_imdb
            .map(|imdb| format!("IMDb {imdb:.1}"))
            .unwrap_or_default(),
    ));
    ds.set_meta_genres(SharedString::from(meta.genres.join(", ")));
    ds.set_meta_genre_tags(crate::search_row_builder::genre_tags_model(&meta.genres));
    ds.set_meta_synopsis(SharedString::from(meta.synopsis.as_str()));
    ds.set_meta_source(SharedString::from(meta.source.label()));
    ds.set_meta_tracker_url(SharedString::from(meta.tracker_url.as_deref().unwrap_or("")));
    ds.set_meta_origin_label(SharedString::from(origin_label));
    let trailer_url = meta
        .trailer_url
        .clone()
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .unwrap_or_else(|| build_youtube_trailer_search_url(&meta.title, meta.year));
    ds.set_meta_trailer_url(SharedString::from(trailer_url));

    match meta
        .poster_local_path
        .as_deref()
        .and_then(|p| load_slint_image_capped(p, 360, 520))
    {
        Some(img) => {
            ds.set_poster_image(img);
            ds.set_has_poster(true);
        }
        None => {
            ds.set_poster_image(Image::default());
            ds.set_has_poster(false);
        }
    }

    let frame_rows: Vec<FrameThumbRow> = meta
        .frames
        .iter()
        .enumerate()
        .map(|(idx, f)| {
            let (has_image, img) = match f
                .local_path
                .as_deref()
                .and_then(|p| load_slint_image_capped(p, 320, 200))
            {
                Some(i) => (true, i),
                None => (false, Image::default()),
            };
            FrameThumbRow {
                index: idx as i32,
                caption: SharedString::from(f.caption.as_str()),
                has_image,
                img,
            }
        })
        .collect();
    ds.set_frames(ModelRc::new(VecModel::from(frame_rows)));
}

pub fn step_lightbox(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, delta: isize) {
    let total = ctrl
        .details
        .metadata
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|m| m.frames.len()))
        .unwrap_or(0);
    if total == 0 {
        return;
    }
    let next_idx = {
        let mut idx = ctrl
            .details
            .lightbox_index
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let shifted = ((*idx as isize) + delta).rem_euclid(total as isize) as usize;
        *idx = shifted;
        shifted
    };
    if let Some(win) = weak.upgrade() {
        push_lightbox_to_ui(ctrl, &win, next_idx, true);
    }
}

pub fn push_lightbox_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow, idx: usize, open: bool) {
    let frame_opt = ctrl
        .details
        .metadata
        .lock()
        .ok()
        .and_then(|g| g.as_ref().and_then(|m| m.frames.get(idx).cloned()));
    let ds = ui.global::<DetailsState>();
    if let Some(frame) = frame_opt {
        ds.set_lightbox_caption(SharedString::from(frame.caption.as_str()));
        match frame
            .local_path
            .as_deref()
            .and_then(|p| load_slint_image_capped(p, 1280, 720))
        {
            Some(img) => {
                ds.set_lightbox_image(img);
                ds.set_lightbox_has_image(true);
            }
            None => {
                ds.set_lightbox_image(Image::default());
                ds.set_lightbox_has_image(false);
            }
        }
        ds.set_lightbox_open(open);
    }
}

pub(crate) fn load_slint_image_capped(path_str: &str, max_w: u32, max_h: u32) -> Option<Image> {
    let resolved = resolve_image_file_path(path_str)?;
    if let Some((w, h, rgba)) = torrserver_infra::load_downscaled_rgba(&resolved, max_w, max_h) {
        let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&rgba, w, h);
        return Some(Image::from_rgba8(buf));
    }
    Image::load_from_path(&resolved).ok()
}

fn resolve_image_file_path(path_str: &str) -> Option<std::path::PathBuf> {
    let path = Path::new(path_str);
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(root) = exe.parent() {
            let rebased = resolve_portable_path(root, path_str);
            if rebased.is_file() {
                return Some(rebased);
            }
        }
    }
    None
}

pub fn persist_note_async(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
    note: String,
    watched_files_json: String,
    announce_in_ui: bool,
) {
    let db = ctrl.db.clone();
    let logger = ctrl.logger.clone();
    let record = TorrentNote {
        hash,
        note,
        watched_files_json,
        updated_at: now_unix_secs(),
    };
    let c_sync = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let msg = match db.upsert_torrent_note(&record) {
            Ok(()) => {
                crate::lan_bridge_app::sync_lan_bridge_state(&c_sync);
                if announce_in_ui {
                    logger.info(format!("Saved note for {}", record.hash));
                }
                Some("Note saved to SQLite.".to_string())
            }
            Err(err) => {
                logger.warn(format!("Failed to persist torrent note: {err}"));
                Some(format!("Note save failed: {err}"))
            }
        };
        if announce_in_ui {
            let logs = logger.recent_events();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = weak.upgrade() {
                    if let Some(text) = msg {
                        win.set_torrents_status_note(SharedString::from(text));
                    }
                    push_logs_to_ui(&win, &logs);
                }
            });
        }
    });
}

pub fn resolve_origin_label(
    live_tracker: &str,
    backup_tracker: &str,
    tracker_url: Option<&str>,
) -> String {
    if let Some(u) = tracker_url {
        let low = u.to_ascii_lowercase();
        if low.contains("rutracker") {
            return "RuTracker".to_string();
        }
        if low.contains("rutor") {
            return "RuTor".to_string();
        }
        if low.contains("jacred") {
            return "JacRed".to_string();
        }
        if low.contains("nnmclub") {
            return "NNM-Club".to_string();
        }
    }
    for candidate in [live_tracker.trim(), backup_tracker.trim()] {
        if !candidate.is_empty() && !matches!(candidate, "TorrServer" | "Библиотека") {
            return candidate.to_string();
        }
    }
    "Magnet".to_string()
}

pub fn play_single_file_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
    file_id: i32,
    file_name: String,
) {
    let hash_norm = hash.trim().to_ascii_lowercase();
    if hash_norm.is_empty() {
        return;
    }

    let (watched_snapshot, watched_json) = {
        let mut guard = ctrl
            .details
            .watched_ids
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.insert(file_id);
        (guard.clone(), format_watched_files_json(&guard))
    };
    let files = ctrl.details.snapshot_files();
    let video_only = ctrl.details.video_only();
    let note = ctrl.details.note();
    if let Some(win) = weak.upgrade() {
        push_files_to_ui(ctrl, &win, &hash_norm, &files, &watched_snapshot, video_only);
    }
    persist_note_async(ctrl, weak.clone(), hash_norm.clone(), note, watched_json, false);
    notify_playback_started(ctrl, &weak);

    let ctrl_bg = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let settings = ctrl_bg.settings.lock().map(|s| s.clone()).unwrap_or_default();
        let client = ctrl_bg.engine.build_client(&settings.engine);
        let player_exe = ctrl_bg.engine.resolve_selected_player_exe(&settings.player);
        let custom_args = settings.player.custom_args.clone();
        let _ = crate::torrent_actions::ensure_torrent_in_matrix(
            &ctrl_bg, &client, &hash_norm, &file_name,
        )
        .await;
        let stream_url = client.build_stream_url(&hash_norm, file_id, &file_name);
        let masked_url = crate::torrent_actions::mask_url_credentials(&stream_url);
        let resume_secs = resume_seconds_for(&ctrl_bg, &hash_norm, file_id);
        let title_arg = file_name.clone();
        let res = tokio::task::spawn_blocking(move || {
            launch_video_player_with_ipc(PlayerLaunchRequest {
                player_exe: player_exe.as_deref(),
                custom_args: &custom_args,
                target: &stream_url,
                media_title: Some(&title_arg),
                start_secs: resume_secs,
            })
        })
        .await;

        let status = match res {
            Ok(Ok(ipc_handle_opt)) => {
                if let Some(ipc_handle) = ipc_handle_opt {
                    let is_series = ctrl_bg.details.get_files_for_hash(&hash_norm).map(|f| f.len() > 1).unwrap_or(false);
                    crate::playback_ipc::spawn_player_position_monitor(
                        &ctrl_bg, weak.clone(), ipc_handle, hash_norm.clone(), file_id, is_series,
                    );
                }
                let _ = client.mark_file_viewed(&hash_norm, file_id).await;
                let (title, tracker, size_bytes) = ctrl_bg
                    .engine
                    .find_torrent(&hash_norm)
                    .map(|t| (t.title, t.tracker, t.size_bytes))
                    .unwrap_or_else(|| (file_name.clone(), String::new(), 0));
                record_playback_in_history(
                    &ctrl_bg, &weak, &hash_norm, &title, "", &tracker, "", size_bytes,
                );
                ctrl_bg.logger.info(format!(
                    "Playing file #{file_id} ({file_name}) -> {masked_url}"
                ));
                format!("Playing: {file_name}")
            }
            Ok(Err(err)) => {
                ctrl_bg.logger.warn(format!("File playback launch failed: {err}"));
                format!("Player error: {err}")
            }
            Err(err) => {
                ctrl_bg.logger.warn(format!("Player task failed: {err}"));
                "Player launch failed".to_string()
            }
        };
        let logs = ctrl_bg.logger.recent_events();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                win.set_torrents_status_note(SharedString::from(status));
                push_logs_to_ui(&win, &logs);
            }
        });
    });
}
