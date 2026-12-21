use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use torrserver_core::{
    format_mmss, select_next_unwatched_file, EngineHealth, PlaybackPosition, TorrentFile,
    TorrentNote,
};
use torrserver_infra::fetch_torrent_details;
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::details_state::{format_watched_files_json, now_unix_secs, parse_watched_files_json};
use crate::details_ui::{persist_note_async, push_files_to_ui};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

/// Collects posters, authoritative `added_at` timestamps, and SQLite viewed marks for the LAN Bridge.
pub fn collect_lan_bridge_maps(
    ctrl: &AppController,
) -> (
    HashMap<String, String>,
    HashMap<String, i64>,
    HashMap<String, Vec<i32>>,
) {
    let mut posters_by_hash = HashMap::new();
    let mut added_at_by_hash = HashMap::new();

    if let Ok(live) = ctrl.engine.live_torrents.lock() {
        for t in live.iter() {
            if t.added_at > 0 {
                added_at_by_hash.insert(t.hash.trim().to_ascii_lowercase(), t.added_at);
            }
        }
    }
    if let Ok(backup) = ctrl.engine.backup.lock() {
        for (h, rec) in &backup.records {
            let h_low = h.to_ascii_lowercase();
            if let Some(p) = rec.poster.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                posters_by_hash.insert(h_low.clone(), p.to_string());
            }
            if rec.added_at > 0 {
                added_at_by_hash.insert(h_low, rec.added_at);
            }
        }
    }

    let mut viewed_by_hash: HashMap<String, Vec<i32>> = HashMap::new();
    if let Ok(notes) = ctrl.db.list_all_torrent_notes() {
        for n in notes {
            let set = parse_watched_files_json(&n.watched_files_json);
            if !set.is_empty() {
                let h = n.hash.trim().to_ascii_lowercase();
                if !h.is_empty() {
                    let mut ids: Vec<i32> = set.into_iter().filter(|&x| x > 0).collect();
                    ids.sort_unstable();
                    viewed_by_hash.insert(h, ids);
                }
            }
        }
    }

    (posters_by_hash, added_at_by_hash, viewed_by_hash)
}

/// Computes the exact play button label (e.g. `"▶ Продолжить S01E04 (24:15)"` or `"▶ 18:40"`).
pub fn compute_series_play_label(
    files: &[TorrentFile],
    watched: &HashSet<i32>,
    is_series: bool,
    resume_secs: Option<u64>,
) -> String {
    let time_suffix = resume_secs
        .filter(|&s| s >= 15)
        .map(|s| format!(" ({})", format_mmss(s)))
        .unwrap_or_default();

    if files.is_empty() {
        return if is_series {
            format!("▶ Продолжить{time_suffix}")
        } else if !time_suffix.is_empty() {
            format!("▶{time_suffix}")
        } else {
            "▶".to_string()
        };
    }
    let video_count = files.iter().filter(|f| f.is_video).count();
    let multi = is_series || files.len() > 1 || video_count > 1;
    if !multi {
        return if !time_suffix.is_empty() {
            format!("▶{time_suffix}")
        } else {
            "▶".to_string()
        };
    }
    let watched_vec: Vec<i32> = watched.iter().copied().collect();
    if let Some(target) = select_next_unwatched_file(files, &watched_vec) {
        if let Some(ep) = target.episode_tag {
            return if watched.is_empty() && time_suffix.is_empty() {
                format!("▶ {ep}")
            } else {
                format!("▶ Продолжить {ep}{time_suffix}")
            };
        }
        let ep_ordinal = files
            .iter()
            .filter(|f| f.is_video)
            .position(|f| f.id == target.file_id)
            .map(|i| i + 1)
            .unwrap_or_else(|| target.file_id.max(1) as usize);
        return if watched.is_empty() && time_suffix.is_empty() {
            format!("▶ Серия {ep_ordinal}")
        } else {
            format!("▶ Серия {ep_ordinal}{time_suffix}")
        };
    }
    format!("▶ Продолжить{time_suffix}")
}

fn active_resume_secs_for_torrent(
    ctrl: &AppController,
    hash: &str,
    files: &[TorrentFile],
    watched: &HashSet<i32>,
) -> Option<u64> {
    let watched_vec: Vec<i32> = watched.iter().copied().collect();
    let target_fid = select_next_unwatched_file(files, &watched_vec)
        .map(|t| t.file_id)
        .or_else(|| files.first().map(|f| f.id))
        .unwrap_or(1);
    let (pos, dur) = ctrl.details.get_playback_position(hash, target_fid)?;
    let probe = PlaybackPosition {
        hash: String::new(),
        file_id: target_fid,
        position_secs: pos,
        duration_secs: dur,
        updated_at: 0,
    };
    probe.should_resume().then_some(pos)
}

pub fn recompute_card_play_label(ctrl: &AppController, hash: &str, is_series_hint: bool) -> bool {
    let h = hash.trim().to_ascii_lowercase();
    if h.is_empty() {
        return false;
    }
    let files = ctrl.details.get_files_for_hash(&h).unwrap_or_default();
    let watched = ctrl.details.get_watched_for_hash(&h);
    let resume_secs = active_resume_secs_for_torrent(ctrl, &h, &files, &watched);
    if files.is_empty() && resume_secs.is_none() {
        return false;
    }
    let label = compute_series_play_label(&files, &watched, is_series_hint, resume_secs);
    ctrl.details.set_card_play_label(&h, label)
}

/// Seeds SQLite Lampa timeline rows, saved playback positions, and viewed episode map at startup.
pub fn bootstrap_episode_sync(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let c_db = Arc::clone(&c);
        let _ = tokio::task::spawn_blocking(move || {
            if let Ok(rows) = c_db.db.list_lampa_sync_rows() {
                c_db.downloads.lan_bridge.seed_lampa_sync(rows);
            }
            if let Ok(positions) = c_db.db.list_playback_positions() {
                c_db.details.seed_playback_positions(positions);
            }
            if let Ok(notes) = c_db.db.list_all_torrent_notes() {
                let mut map = HashMap::new();
                let mut notes_map = HashMap::new();
                for n in notes {
                    let h = n.hash.trim().to_ascii_lowercase();
                    let set = parse_watched_files_json(&n.watched_files_json);
                    if !h.is_empty() && !n.note.trim().is_empty() {
                        notes_map.insert(h.clone(), n.note);
                    }
                    if !h.is_empty() && !set.is_empty() {
                        map.insert(h, set);
                    }
                }
                c_db.details.seed_watched_map(map);
                c_db.details.seed_notes_map(notes_map);
            }
        })
        .await;

        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        sync_viewed_and_episodes_tick(&c, weak.clone(), true).await;
    });
}

/// Periodically flushes dirty Lampa sync rows, performs two-way `/viewed` sync with MatriX,
/// and lazily resolves up to 2 uncached series file lists for `"▶ Продолжить S01E04"` labels.
pub async fn sync_viewed_and_episodes_tick(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    sync_matrix_and_series: bool,
) {
    // 1. Flush dirty Lampa timeline entries to SQLite
    let dirty_lampa = ctrl.downloads.lan_bridge.take_dirty_lampa_sync();
    if !dirty_lampa.is_empty() {
        let db = ctrl.db.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let _ = db.upsert_lampa_sync_rows(&dirty_lampa);
        })
        .await;
    }

    if !sync_matrix_and_series {
        return;
    }

    let (eng_cfg, online) = {
        let cfg = ctrl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
        let on = ctrl
            .engine
            .telemetry
            .lock()
            .map(|t| t.online)
            .unwrap_or(false);
        (cfg, on)
    };
    let client = ctrl.engine.build_client(&eng_cfg);
    let server_up = online || client.probe_echo().await.health == EngineHealth::Online;
    if !server_up {
        return;
    }

    let mut ui_dirty = false;
    let mut selected_refresh: Option<(String, HashSet<i32>)> = None;

    // 2. Two-way `/viewed` sync between MatriX and SQLite
    if let Ok(matrix_pairs) = client.list_all_viewed().await {
        let mut matrix_map: HashMap<String, HashSet<i32>> = HashMap::new();
        for (h, fid) in matrix_pairs {
            matrix_map.entry(h).or_default().insert(fid);
        }

        let c_db = Arc::clone(ctrl);
        let matrix_clone = matrix_map.clone();
        let (to_push, sel_update, db_changed) = tokio::task::spawn_blocking(move || {
            let mut db_notes: HashMap<String, TorrentNote> = HashMap::new();
            if let Ok(list) = c_db.db.list_all_torrent_notes() {
                for n in list {
                    db_notes.insert(n.hash.trim().to_ascii_lowercase(), n);
                }
            }

            let mut changed_any = false;
            let mut sel_upd = None;
            let selected_hash = c_db.details.current_selected_hash();

            // Pull new viewed marks from MatriX into SQLite (respecting unwatch grace window)
            for (h, m_ids) in &matrix_clone {
                let mut note = db_notes.get(h).cloned().unwrap_or_else(|| TorrentNote {
                    hash: h.clone(),
                    note: String::new(),
                    watched_files_json: "[]".to_string(),
                    updated_at: now_unix_secs(),
                });
                let mut watched = parse_watched_files_json(&note.watched_files_json);
                let mut added = false;
                for &fid in m_ids {
                    if c_db.details.is_recently_unwatched(h, fid) {
                        continue;
                    }
                    if watched.insert(fid) {
                        added = true;
                    }
                }
                if added {
                    note.watched_files_json = format_watched_files_json(&watched);
                    note.updated_at = now_unix_secs();
                    let _ = c_db.db.upsert_torrent_note(&note);
                    db_notes.insert(h.clone(), note);
                    c_db.details.set_watched_for_hash(h, &watched);
                    changed_any = true;
                    if h.eq_ignore_ascii_case(&selected_hash) {
                        if let Ok(mut g) = c_db.details.watched_ids.lock() {
                            *g = watched.clone();
                        }
                        sel_upd = Some((h.clone(), watched));
                    }
                }
            }

            // Collect SQLite viewed marks missing in MatriX so MatriX stays in sync
            let mut missing_on_matrix = Vec::new();
            for (h, note) in &db_notes {
                let local_ids = parse_watched_files_json(&note.watched_files_json);
                c_db.details.set_watched_for_hash(h, &local_ids);
                let remote_ids = matrix_clone.get(h);
                for fid in local_ids {
                    let on_remote = remote_ids.map(|s| s.contains(&fid)).unwrap_or(false);
                    if !on_remote && fid > 0 {
                        missing_on_matrix.push((h.clone(), fid));
                    }
                }
            }
            missing_on_matrix.truncate(16);

            if changed_any {
                crate::lan_bridge_app::sync_lan_bridge_state(&c_db);
            }
            (missing_on_matrix, sel_upd, changed_any)
        })
        .await
        .unwrap_or_default();

        if db_changed {
            ui_dirty = true;
        }
        if sel_update.is_some() {
            selected_refresh = sel_update;
        }
        for (h, fid) in to_push {
            let _ = client.mark_file_viewed(&h, fid).await;
        }
    }

    // 3. Lazy series file caching (up to 2 torrents per cycle) & card play label updates
    let mut live_list = ctrl
        .engine
        .live_torrents
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    live_list.sort_by(|a, b| b.added_at.cmp(&a.added_at));

    let mut fetched = 0usize;
    for t in &live_list {
        let h = t.hash.trim().to_ascii_lowercase();
        if h.is_empty() {
            continue;
        }
        let has_watched = !ctrl.details.get_watched_for_hash(&h).is_empty();
        if (t.is_series || has_watched) && !ctrl.details.has_files_cached(&h) && fetched < 6 {
            fetched += 1;
            if let Ok(details) = fetch_torrent_details(&client, &h).await {
                if !details.files.is_empty() {
                    ctrl.details.set_files_for_hash(&h, &details.files);
                }
            }
        }
        if recompute_card_play_label(ctrl, &h, t.is_series) {
            ui_dirty = true;
        }
    }

    if ui_dirty || selected_refresh.is_some() {
        let c_ui = Arc::clone(ctrl);
        let w_ui = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_ui.upgrade() {
                if let Some((h, watched)) = selected_refresh {
                    let files = c_ui.details.snapshot_files();
                    let video_only = c_ui.details.video_only();
                    push_files_to_ui(&c_ui, &win, &h, &files, &watched, video_only);
                }
                crate::engine_bridge::re_render_torrents_from_cache(&c_ui, &win);
            }
        });
    }
}

pub fn toggle_file_watched_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
    file_id: i32,
) {
    let h = hash.trim().to_ascii_lowercase();
    if h.is_empty() {
        return;
    }
    let (is_now_watched, watched_snapshot, watched_json) = {
        let mut guard = ctrl.details.watched_ids.lock().unwrap_or_else(|e| e.into_inner());
        let now_watched = if guard.contains(&file_id) {
            guard.remove(&file_id);
            false
        } else {
            guard.insert(file_id);
            true
        };
        (now_watched, guard.clone(), format_watched_files_json(&guard))
    };
    if is_now_watched {
        ctrl.details.clear_recently_unwatched(&h, file_id);
    } else {
        ctrl.details.mark_recently_unwatched(&h, file_id);
    }
    ctrl.details.set_watched_for_hash(&h, &watched_snapshot);
    recompute_card_play_label(ctrl, &h, true);
    let files = ctrl.details.snapshot_files();
    let video_only = ctrl.details.video_only();
    let note = ctrl.details.note();
    if let Some(win) = weak.upgrade() {
        push_files_to_ui(ctrl, &win, &h, &files, &watched_snapshot, video_only);
        crate::engine_bridge::re_render_torrents_from_cache(ctrl, &win);
    }
    persist_note_async(ctrl, weak.clone(), h.clone(), note, watched_json, false);
    let c_v = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let c_sync = Arc::clone(&c_v);
        let _ = tokio::task::spawn_blocking(move || crate::lan_bridge_app::sync_lan_bridge_state(&c_sync)).await;
        let eng = c_v.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
        let client = c_v.engine.build_client(&eng);
        if is_now_watched {
            let _ = client.mark_file_viewed(&h, file_id).await;
        } else {
            let _ = client.remove_file_viewed(&h, file_id).await;
        }
    });
}

pub fn bulk_set_watched_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
    up_to_file_id: Option<i32>,
) {
    let h = hash.trim().to_ascii_lowercase();
    if h.is_empty() {
        return;
    }
    let files = if ctrl.details.current_selected_hash().eq_ignore_ascii_case(&h) {
        ctrl.details.snapshot_files()
    } else {
        ctrl.details.get_files_for_hash(&h).unwrap_or_default()
    };
    let (watched_snapshot, watched_json, added_ids, removed_ids) = {
        let mut guard = ctrl.details.watched_ids.lock().unwrap_or_else(|e| e.into_inner());
        let prev = guard.clone();
        if let Some(target_id) = up_to_file_id {
            let has_video = files.iter().any(|f| f.is_video);
            let mut matched = false;
            for f in &files {
                if !has_video || f.is_video || f.id == target_id {
                    guard.insert(f.id);
                }
                if f.id == target_id {
                    matched = true;
                    break;
                }
            }
            if !matched && target_id > 0 {
                guard.insert(target_id);
            }
        } else {
            guard.clear();
        }
        let added: Vec<i32> = guard.difference(&prev).copied().collect();
        let removed: Vec<i32> = prev.difference(&guard).copied().collect();
        (guard.clone(), format_watched_files_json(&guard), added, removed)
    };
    for &fid in &added_ids {
        ctrl.details.clear_recently_unwatched(&h, fid);
    }
    for &fid in &removed_ids {
        ctrl.details.mark_recently_unwatched(&h, fid);
    }
    ctrl.details.set_watched_for_hash(&h, &watched_snapshot);
    recompute_card_play_label(ctrl, &h, files.len() > 1);
    let video_only = ctrl.details.video_only();
    let note = ctrl.details.note();
    if let Some(win) = weak.upgrade() {
        push_files_to_ui(ctrl, &win, &h, &files, &watched_snapshot, video_only);
        crate::engine_bridge::re_render_torrents_from_cache(ctrl, &win);
    }
    persist_note_async(ctrl, weak.clone(), h.clone(), note, watched_json, false);
    let toast_msg = match up_to_file_id {
        Some(_) => format!("Отмечено до выбранной серии ({} шт.)", watched_snapshot.len()),
        None => "Отметки просмотра сброшены".to_string(),
    };
    show_toast(&ctrl.runtime, &weak, toast_msg);
    let c_v = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let c_sync = Arc::clone(&c_v);
        let _ = tokio::task::spawn_blocking(move || crate::lan_bridge_app::sync_lan_bridge_state(&c_sync)).await;
        let eng = c_v.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
        let client = c_v.engine.build_client(&eng);
        for fid in added_ids {
            let _ = client.mark_file_viewed(&h, fid).await;
        }
        for fid in removed_ids {
            let _ = client.remove_file_viewed(&h, fid).await;
        }
    });
}
