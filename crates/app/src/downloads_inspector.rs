use std::path::Path;
use std::sync::Arc;
use torrserver_core::{
    format_bytes, format_files_json, is_ready_to_stream, parse_files_json,
    selected_one_based_indices_csv, DownloadFileEntry,
};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{DownloadFileRow, DownloadsState, MainWindow};

use crate::downloads_bridge::sync_downloads_ui;
use crate::downloads_security::open_local_with_quarantine_check;
use crate::viewmodel::AppController;

pub fn select_inspector_item(
    ctrl: &AppController,
    weak: &slint::Weak<MainWindow>,
    id: &str,
) {
    if let Ok(mut slot) = ctrl.downloads.inspected_id.lock() {
        *slot = Some(id.to_string());
    }
    refresh_inspector_files_from_rqbit(ctrl, id);
    if let Some(win) = weak.upgrade() {
        let ds = win.global::<DownloadsState>();
        ds.set_inspector_tab(0);
        ds.set_inspector_open(true);
        sync_inspector_to_ui(ctrl, &win);
    }
}

fn refresh_inspector_files_from_rqbit(ctrl: &AppController, id: &str) {
    let tid_opt = ctrl
        .downloads
        .rqbit_tasks
        .lock()
        .ok()
        .and_then(|m| m.get(id).copied())
        .map(|(tid, _)| tid);
    let Some(tid) = tid_opt else { return };
    let live_files = ctrl.downloads.rqbit.get_torrent_files(tid);
    if live_files.is_empty() {
        return;
    }
    if let Ok(mut list) = ctrl.downloads.records.lock() {
        if let Some(rec) = list.iter_mut().find(|r| r.id == id) {
            let existing = parse_files_json(&rec.files_json);
            let entries: Vec<DownloadFileEntry> = live_files
                .into_iter()
                .map(|(index, path, size_bytes, selected)| {
                    let prev_watched = existing
                        .iter()
                        .find(|e| e.index == index)
                        .map(|e| e.watched)
                        .unwrap_or(false);
                    DownloadFileEntry {
                        index,
                        path: path.to_string_lossy().to_string(),
                        size_bytes,
                        selected,
                        watched: prev_watched,
                    }
                })
                .collect();
            rec.files_json = format_files_json(&entries);
            let _ = ctrl.db.upsert_offline_download(rec);
        }
    }
}

pub fn sync_inspector_to_ui(ctrl: &AppController, ui: &MainWindow) {
    let selected_id = ctrl
        .downloads
        .inspected_id
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let records = ctrl
        .downloads
        .records
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    let Some(rec) = selected_id
        .as_deref()
        .and_then(|id| records.iter().find(|r| r.id == id))
        .or_else(|| records.first())
    else {
        let ds = ui.global::<DownloadsState>();
        ds.set_insp_id(SharedString::from(""));
        ds.set_insp_title(SharedString::from("Выберите загрузку для инспектора"));
        ds.set_insp_files(ModelRc::new(VecModel::<DownloadFileRow>::default()));
        return;
    };

    let rank = records
        .iter()
        .position(|r| r.id == rec.id)
        .map(|i| (i + 1) as i32)
        .unwrap_or(1);
    let mut files = parse_files_json(&rec.files_json);
    if files.is_empty() && !rec.file_name.trim().is_empty() {
        files.push(DownloadFileEntry {
            index: 0,
            path: rec.file_name.clone(),
            size_bytes: rec.size_bytes,
            selected: true,
            watched: rec.watched,
        });
    }
    let has_next_ep = files.iter().any(|f| f.selected && !f.watched);
    let file_rows: Vec<DownloadFileRow> = files
        .iter()
        .map(|f| DownloadFileRow {
            index: f.index as i32,
            name: SharedString::from(f.path.as_str()),
            size_text: SharedString::from(if f.size_bytes > 0 {
                format_bytes(f.size_bytes)
            } else {
                "—".into()
            }),
            selected: f.selected,
            watched: f.watched,
        })
        .collect();

    let lan_url = if rec.is_on_disk() && Path::new(&rec.save_path).is_file() {
        ctrl.downloads.lan_bridge.build_item_url(&rec.id, &rec.save_path)
    } else {
        String::new()
    };
    let ready = is_ready_to_stream(
        rec.is_on_disk(),
        rec.sequential,
        rec.progress_pct(),
        rec.downloaded_bytes,
    );
    let source = if rec.source_label.trim().is_empty() {
        if rec.torrent_hash.is_empty() { "Локальный файл" } else { "Трекер" }
    } else {
        rec.source_label.as_str()
    };
    let b3_text = if rec.blake3_hex.trim().is_empty() {
        "Не сверен (нажмите Recheck)".to_string()
    } else {
        format!("BLAKE3 ✓ {}…", rec.blake3_hex.chars().take(16).collect::<String>())
    };
    let magnet = if !rec.magnet_uri.trim().is_empty() {
        rec.magnet_uri.clone()
    } else if !rec.torrent_hash.trim().is_empty() {
        torrserver_core::build_magnet_with_trackers(&rec.torrent_hash, &rec.torrent_title)
    } else {
        String::new()
    };

    let ds = ui.global::<DownloadsState>();
    ds.set_insp_id(SharedString::from(rec.id.as_str()));
    ds.set_insp_title(SharedString::from(if rec.torrent_title.trim().is_empty() {
        rec.file_name.as_str()
    } else {
        rec.torrent_title.as_str()
    }));
    ds.set_insp_hash(SharedString::from(rec.torrent_hash.as_str()));
    ds.set_insp_source_label(SharedString::from(source));
    ds.set_insp_blake3_text(SharedString::from(b3_text));
    ds.set_insp_blake3_ok(!rec.blake3_hex.trim().is_empty());
    ds.set_insp_sequential(rec.sequential);
    ds.set_insp_ready_stream(ready);
    ds.set_insp_priority_rank(rank);
    ds.set_insp_lan_url(SharedString::from(lan_url));
    ds.set_insp_magnet(SharedString::from(magnet));
    ds.set_insp_save_path(SharedString::from(rec.save_path.as_str()));
    ds.set_insp_is_search_preview(false);
    ds.set_insp_has_next_episode(has_next_ep);
    ds.set_insp_files(ModelRc::new(VecModel::from(file_rows)));
}

pub fn toggle_insp_file_selected(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    file_index: i32,
) {
    let target_id = ctrl
        .downloads
        .inspected_id
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let Some(id) = target_id else { return };
    let mut updated_entries: Vec<DownloadFileEntry> = Vec::new();
    if let Ok(mut list) = ctrl.downloads.records.lock() {
        if let Some(rec) = list.iter_mut().find(|r| r.id == id) {
            let mut entries = parse_files_json(&rec.files_json);
            if let Some(f) = entries.iter_mut().find(|e| e.index as i32 == file_index) {
                f.selected = !f.selected;
            }
            rec.files_json = format_files_json(&entries);
            let _ = ctrl.db.upsert_offline_download(rec);
            updated_entries = entries;
        }
    }
    if !updated_entries.is_empty() {
        if let Some((tid, _)) = ctrl.downloads.rqbit_tasks.lock().ok().and_then(|m| m.get(&id).copied()) {
            let indices: Vec<usize> = updated_entries
                .iter()
                .filter(|f| f.selected)
                .map(|f| f.index)
                .collect();
            if !indices.is_empty() {
                let c_bg = Arc::clone(ctrl);
                ctrl.runtime.spawn(async move {
                    let _ = c_bg.downloads.rqbit.update_only_files_for_task(tid, &indices).await;
                });
            }
        }
        if let Some(gid) = ctrl.downloads.aria2_gids.lock().ok().and_then(|m| m.get(&id).cloned()) {
            if let Some(csv) = selected_one_based_indices_csv(&updated_entries) {
                let aria2 = ctrl.downloads.aria2.clone();
                ctrl.runtime.spawn(async move {
                    let _ = aria2.change_select_files_csv(&gid, &csv).await;
                });
            }
        }
    }
    if let Some(win) = weak.upgrade() {
        sync_inspector_to_ui(ctrl, &win);
    }
}

pub fn toggle_insp_file_watched(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    file_index: i32,
) {
    let target_id = ctrl
        .downloads
        .inspected_id
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let Some(id) = target_id else { return };
    if let Ok(mut list) = ctrl.downloads.records.lock() {
        if let Some(rec) = list.iter_mut().find(|r| r.id == id) {
            let mut entries = parse_files_json(&rec.files_json);
            if entries.is_empty() && !rec.file_name.trim().is_empty() {
                entries.push(DownloadFileEntry {
                    index: 0,
                    path: rec.file_name.clone(),
                    size_bytes: rec.size_bytes,
                    selected: true,
                    watched: !rec.watched,
                });
                rec.watched = !rec.watched;
            } else if let Some(f) = entries.iter_mut().find(|e| e.index as i32 == file_index) {
                f.watched = !f.watched;
            }
            rec.files_json = format_files_json(&entries);
            let _ = ctrl.db.upsert_offline_download(rec);
        }
    }
    if let Some(win) = weak.upgrade() {
        sync_downloads_ui(ctrl, &win);
        sync_inspector_to_ui(ctrl, &win);
    }
}

pub fn play_next_unwatched_episode(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let target_id = ctrl
        .downloads
        .inspected_id
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let Some(id) = target_id else { return };
    let rec_opt = ctrl
        .downloads
        .records
        .lock()
        .ok()
        .and_then(|l| l.iter().find(|r| r.id == id).cloned());
    let Some(rec) = rec_opt else { return };
    let entries = parse_files_json(&rec.files_json);
    let next_file = entries
        .iter()
        .find(|f| f.selected && !f.watched)
        .or_else(|| entries.first());
    if let Some(entry) = next_file {
        let root = Path::new(&rec.save_path);
        let candidate = if root.is_dir() {
            root.join(&entry.path)
        } else {
            root.to_path_buf()
        };
        if candidate.is_file() {
            open_local_with_quarantine_check(ctrl, weak, candidate.display().to_string());
            return;
        }
    }
    open_local_with_quarantine_check(ctrl, weak, rec.save_path);
}

pub fn inspect_search_result_item(
    ctrl: &AppController,
    weak: &slint::Weak<MainWindow>,
    search_id: &str,
) {
    let item_opt = ctrl
        .downloads
        .universal_search_results
        .lock()
        .ok()
        .and_then(|g| g.iter().find(|r| r.id == search_id).cloned());
    let Some(item) = item_opt else { return };
    let magnet = if !item.magnet.trim().is_empty() {
        item.magnet.clone()
    } else if !item.infohash.trim().is_empty() {
        torrserver_core::build_magnet_with_trackers(&item.infohash, &item.title)
    } else {
        String::new()
    };
    if let Some(win) = weak.upgrade() {
        let ds = win.global::<DownloadsState>();
        ds.set_insp_id(SharedString::from(item.id.as_str()));
        ds.set_insp_title(SharedString::from(item.title.as_str()));
        ds.set_insp_hash(SharedString::from(item.infohash.as_str()));
        ds.set_insp_source_label(SharedString::from(item.provider.label()));
        ds.set_insp_blake3_text(SharedString::from(if item.infohash.is_empty() {
            "Поисковый результат (хеш появится при старте)"
        } else {
            "Инфохеш трекера подтверждён (BLAKE3 после загрузки)"
        }));
        ds.set_insp_blake3_ok(false);
        ds.set_insp_sequential(false);
        ds.set_insp_ready_stream(false);
        ds.set_insp_priority_rank(0);
        ds.set_insp_lan_url(SharedString::from(""));
        ds.set_insp_magnet(SharedString::from(magnet));
        ds.set_insp_save_path(SharedString::from(item.topic_url.as_str()));
        ds.set_insp_is_search_preview(true);
        ds.set_insp_has_next_episode(false);
        ds.set_insp_files(ModelRc::new(VecModel::<DownloadFileRow>::default()));
        ds.set_inspector_tab(0);
        ds.set_inspector_open(true);
    }
}
