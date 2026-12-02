use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use torrserver_core::{
    format_bytes, format_speed, select_next_unwatched_file, PeerInfo, TorrentFile, TorrentItem,
    TorrentMetadata, TorrentNote, SPEED_HISTORY_POINTS,
};
use torrserver_platform::resolve_portable_path;
use torrserver_ui::slint::{self, ComponentHandle, Image, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    DetailsState, FrameThumbRow, MainWindow, PeerRow, SpeedPoint, TorrentFileRow,
};

use crate::details_state::now_unix_secs;
use crate::ui_sync::push_logs_to_ui;
use crate::viewmodel::AppController;

pub fn init_details_speed_graph(ui: &MainWindow) {
    let empty: Vec<SpeedPoint> = (0..SPEED_HISTORY_POINTS)
        .map(|_| SpeedPoint { ratio: 0.06 })
        .collect();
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
    let smart_label = match select_next_unwatched_file(files, &watched_vec) {
        Some(target) if target.is_resume => match target.episode_tag {
            Some(ep) => format!("▶ Продолжить {ep}"),
            None => "▶ Продолжить".to_string(),
        },
        Some(target) if files.len() > 1 => match target.episode_tag {
            Some(ep) => format!("▶ Смотреть {ep}"),
            None => "▶ Смотреть".to_string(),
        },
        _ => "▶ Смотреть".to_string(),
    };
    ds.set_smart_play_label(SharedString::from(smart_label));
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

pub fn push_metadata_and_frames_to_ui(ui: &MainWindow, meta: &TorrentMetadata) {
    let ds = ui.global::<DetailsState>();
    ds.set_meta_loading(false);
    ds.set_meta_title(SharedString::from(meta.title.as_str()));
    ds.set_meta_original_title(SharedString::from(meta.original_title.as_str()));

    let mut sub_parts = Vec::new();
    if let Some(y) = meta.year {
        sub_parts.push(y.to_string());
    }
    if !meta.countries.is_empty() {
        sub_parts.push(meta.countries.join(", "));
    }
    if let Some(mins) = meta.runtime_min {
        sub_parts.push(format!("{mins} min"));
    }
    ds.set_meta_subtitle(SharedString::from(sub_parts.join(" • ")));

    let mut rating_parts = Vec::new();
    if let Some(kp) = meta.rating_kp {
        rating_parts.push(format!("KP {kp:.1}"));
    }
    if let Some(imdb) = meta.rating_imdb {
        rating_parts.push(format!("IMDb {imdb:.1}"));
    }
    ds.set_meta_ratings(SharedString::from(rating_parts.join("  •  ")));
    ds.set_meta_genres(SharedString::from(meta.genres.join(", ")));
    ds.set_meta_synopsis(SharedString::from(meta.synopsis.as_str()));
    ds.set_meta_source(SharedString::from(meta.source.label()));
    ds.set_meta_tracker_url(SharedString::from(
        meta.tracker_url.as_deref().unwrap_or(""),
    ));

    match meta.poster_local_path.as_deref().and_then(load_slint_image) {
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
            let (has_image, img) = match f.local_path.as_deref().and_then(load_slint_image) {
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
        match frame.local_path.as_deref().and_then(load_slint_image) {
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

fn load_slint_image(path_str: &str) -> Option<Image> {
    let path = Path::new(path_str);
    if path.is_file() {
        return Image::load_from_path(path).ok();
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(root) = exe.parent() {
            let rebased = resolve_portable_path(root, path_str);
            if rebased.is_file() {
                return Image::load_from_path(&rebased).ok();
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
    ctrl.runtime.spawn_blocking(move || {
        let msg = match db.upsert_torrent_note(&record) {
            Ok(()) => {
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
