use std::collections::HashSet;
use std::sync::Arc;
use torrserver_core::{
    DownloadBackendKind, DownloadSettings, DownloadStatus, OfflineDownloadRecord, TorrentNote,
};
use torrserver_infra::{match_aria2_file_index, merge_magnet_trackers};
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::details_state::{format_watched_files_json, now_unix_secs, parse_watched_files_json};
use crate::details_ui::push_files_to_ui;
use crate::viewmodel::AppController;

pub fn claim_next_queued_idx(
    list: &[OfflineDownloadRecord],
    kind: DownloadBackendKind,
) -> Option<usize> {
    list.iter()
        .enumerate()
        .filter(|(_, r)| r.backend == kind && r.status == DownloadStatus::Queued)
        .max_by_key(|(_, r)| (r.priority_order, r.updated_at))
        .map(|(i, _)| i)
}

pub fn notify_zero_peers_banner(
    c: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    rec: &OfflineDownloadRecord,
) {
    let label = if rec.file_name.trim().is_empty() {
        rec.torrent_title.as_str()
    } else {
        rec.file_name.as_str()
    };
    crate::downloads_security::set_alert_banner(
        c,
        weak,
        "zero_peers",
        &format!("Нет пиров (0 сидов) у «{label}». Переключить задачу на MatriX?"),
        &rec.id,
    );
}

pub fn resolve_aria2_magnet(ctrl: &AppController, hash: &str, title: &str) -> String {
    let key = hash.trim().to_ascii_lowercase();
    let direct_magnet = ctrl
        .downloads
        .direct_magnets
        .lock()
        .ok()
        .and_then(|m| m.get(&key).cloned())
        .unwrap_or_default();
    if !direct_magnet.trim().is_empty() {
        return merge_magnet_trackers(&direct_magnet, hash, title);
    }
    let saved_magnet = ctrl
        .engine
        .backup
        .lock()
        .ok()
        .and_then(|b| {
            b.records
                .get(&key)
                .or_else(|| b.records.values().find(|r| r.hash.eq_ignore_ascii_case(hash)))
                .map(|r| r.magnet.clone())
        })
        .unwrap_or_default();
    merge_magnet_trackers(&saved_magnet, hash, title)
}

pub async fn transition_followed_by(
    c: &Arc<AppController>,
    rec: &mut OfflineDownloadRecord,
    gid: &mut String,
    child_gid: String,
    applied_select: &mut bool,
) {
    *gid = child_gid.clone();
    if let Ok(mut gids) = c.downloads.aria2_gids.lock() {
        gids.insert(rec.id.clone(), child_gid);
    }
    *applied_select = false;
    if let Ok(child_st) = c.downloads.aria2.tell_status(gid).await {
        if let Some(idx) = match_aria2_file_index(&child_st.files, &rec.file_name) {
            if child_st.files.len() > 1 {
                let _ = c.downloads.aria2.change_select_file(gid, idx).await;
            }
            *applied_select = true;
            if let Some(entry) = child_st.files.iter().find(|f| f.index == idx) {
                if !entry.path.is_empty() && !entry.path.starts_with("[METADATA]") {
                    rec.save_path = entry.path.clone();
                }
                if entry.length > 0 {
                    rec.size_bytes = entry.length;
                }
            }
        }
        if rec.size_bytes == 0 && child_st.total_length > 0 {
            rec.size_bytes = child_st.total_length;
        }
        c.logger.info(format!(
            "aria2c metadata resolved -> followedBy GID={gid} ({})",
            rec.file_name
        ));
    }
}

pub fn flush_lan_viewed_events_to_db(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let events = ctrl.downloads.lan_bridge.drain_viewed_events();
    if events.is_empty() {
        return;
    }
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let mut updated_selected: Option<(String, HashSet<i32>)> = None;
        let selected_hash = c.details.current_selected_hash();

        let mut grouped: std::collections::HashMap<String, Vec<(i32, bool)>> =
            std::collections::HashMap::new();
        for ev in events {
            let h = ev.hash.trim().to_ascii_lowercase();
            if !h.is_empty() && ev.file_id > 0 {
                grouped.entry(h).or_default().push((ev.file_id, ev.viewed));
            }
        }

        for (h, ops) in grouped {
            let existing = c.db.get_torrent_note(&h).ok().flatten();
            let (note_text, mut watched) = match existing {
                Some(row) => (row.note, parse_watched_files_json(&row.watched_files_json)),
                None => (String::new(), HashSet::new()),
            };
            let mut changed = false;
            for (fid, is_viewed) in ops {
                if is_viewed {
                    changed |= watched.insert(fid);
                } else {
                    changed |= watched.remove(&fid);
                }
            }
            if !changed {
                continue;
            }
            let rec = TorrentNote {
                hash: h.clone(),
                note: note_text,
                watched_files_json: format_watched_files_json(&watched),
                updated_at: now_unix_secs(),
            };
            let _ = c.db.upsert_torrent_note(&rec);
            c.details.set_watched_for_hash(&h, &watched);
            crate::episode_sync::recompute_card_play_label(&c, &h, true);
            if h.eq_ignore_ascii_case(&selected_hash) {
                if let Ok(mut guard) = c.details.watched_ids.lock() {
                    *guard = watched.clone();
                }
                updated_selected = Some((h, watched));
            }
        }

        crate::lan_bridge_app::sync_lan_bridge_state(&c);
        let c_ui = Arc::clone(&c);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                if let Some((h, watched)) = updated_selected {
                    let files = c_ui.details.snapshot_files();
                    let video_only = c_ui.details.video_only();
                    push_files_to_ui(&c_ui, &win, &h, &files, &watched, video_only);
                }
                crate::engine_bridge::re_render_torrents_from_cache(&c_ui, &win);
            }
        });
    });
}

pub fn refresh_storage_usage_async(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let dl_cfg = c.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
        let dl_dir = c
            .downloads
            .effective_downloads_dir(&dl_cfg, &c.storage.paths.downloads_dir);
        let music_dir = crate::music_actions::resolve_effective_music_dir(&c);
        let music_cache_dir = c.music.music_cache_dir.clone();
        let records = c.downloads.records.lock().map(|g| g.clone()).unwrap_or_default();
        let music_lib = c.music.library.lock().map(|g| g.clone()).unwrap_or_default();
        let mut usage = torrserver_infra::compute_unified_storage_usage(
            &c.storage.paths,
            &dl_dir,
            &music_dir,
            &music_cache_dir,
            &records,
            &music_lib,
        );
        usage.categories.extend(c.p2p.collect_storage_categories());
        if let Ok(mut g) = c.downloads.storage_usage.lock() {
            *g = usage;
        }
        crate::lan_bridge_app::sync_lan_bridge_state(&c);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                crate::downloads_bridge::sync_downloads_ui(&c, &win);
            }
        });
    });
}

/// Periodic 5-second maintenance loop:
/// - Flushes LAN TV `/viewed` events into SQLite.
/// - Sweeps manually deleted seeding files so librqbit/aria2c never re-download them.
/// - Shuts down On-Demand `rqbit` & `aria2c` after 10 min idle (kept alive while downloading or seeding).
/// - Refreshes unified storage usage, LAN bridge snapshot, and mini-console status.
pub fn start_downloads_maintenance_loop(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    refresh_storage_usage_async(ctrl, weak.clone());
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let mut tick_count: u64 = 0;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            tick_count = tick_count.wrapping_add(1);
            flush_lan_viewed_events_to_db(&c, weak.clone());
            crate::episode_sync::sync_viewed_and_episodes_tick(&c, weak.clone(), tick_count % 3 == 0).await;
            crate::downloads_rqbit::sweep_deleted_seeding_files(&c, weak.clone()).await;
            let has_aria2_work = c.downloads.has_active_aria2_tasks();
            let has_rqbit_work = c.downloads.has_active_rqbit_tasks();
            let has_dl = c.downloads.has_active_downloads();
            c.downloads.aria2.maybe_shutdown_if_idle(has_aria2_work).await;
            c.downloads.rqbit.maybe_shutdown_if_idle(has_rqbit_work).await;
            if tick_count % 6 == 0 {
                let dl_cfg = c.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
                if dl_cfg.quiet_schedule_enabled {
                    crate::downloads_workspace_wire::apply_effective_download_limit_live(&c, &dl_cfg);
                }
            }
            if tick_count % 6 == 0 || has_dl {
                refresh_storage_usage_async(&c, weak.clone());
            } else {
                let c_ui = Arc::clone(&c);
                let w_ui = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_ui.upgrade() {
                        crate::downloads_bridge::sync_downloads_ui(&c_ui, &win);
                    }
                });
            }
        }
    });
}

/// Handles librqbit start or runtime failure in Hybrid / fallback mode:
/// retries via `aria2c` first when `backend == Hybrid` on desktop, otherwise falls back to `MatriX`.
pub fn handle_rqbit_failure_fallback(
    c: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    rec: &mut OfflineDownloadRecord,
    dl_cfg: &DownloadSettings,
    err: String,
) -> bool {
    let allow_fb = dl_cfg.backend == DownloadBackendKind::Hybrid || dl_cfg.aria2_fallback_matrix;
    let fb_key = format!("rq:{}", rec.id);
    if !allow_fb || !crate::downloads_aria2::mark_fallback_once(&fb_key) {
        return false;
    }
    let aria2_ok = dl_cfg.backend == DownloadBackendKind::Hybrid
        && torrserver_platform::PlatformCapabilities::current().supports_aria2
        && c.downloads.aria2.locate_binary(&dl_cfg.aria2_custom_path).is_some();
    rec.backend = if aria2_ok {
        DownloadBackendKind::Aria2
    } else {
        DownloadBackendKind::Matrix
    };
    rec.status = DownloadStatus::Queued;
    rec.speed_bps = 0;
    rec.upload_speed_bps = 0;
    rec.error_message.clear();
    crate::downloads_aria2::update_record_and_ui(c, weak, rec, true);
    let target_lbl = if aria2_ok { "aria2c" } else { "MatriX" };
    c.logger.warn(format!(
        "librqbit failed ({err}); falling back {} -> {target_lbl}",
        rec.file_name
    ));
    crate::stage8_helpers::show_toast(
        &c.runtime,
        weak,
        format!("librqbit сбой — переключаем на {target_lbl}"),
    );
    crate::downloads_worker::pump_download_queue(c, weak.clone());
    true
}
