use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use torrserver_core::{
    build_magnet_with_trackers, format_bytes, is_quarantine_filename, DownloadStatus,
    OfflineDownloadRecord,
};
use torrserver_infra::{compute_file_blake3_hex, resolve_category_download_dir, resolve_download_target_path};
use torrserver_platform::{free_disk_space_bytes, set_clipboard_text};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{DownloadsState, MainWindow};

use crate::downloads_aria2::update_record_and_ui;
use crate::downloads_bridge::{open_local_downloaded_file, sync_downloads_ui};
use crate::downloads_series::handle_pause_all_downloads;
use crate::downloads_worker::{enqueue_download_record, pump_download_queue};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

#[derive(Debug, Clone)]
pub struct PendingPreflightDownload {
    pub hash: String,
    pub torrent_title: String,
    pub file_id: i32,
    pub file_name: String,
    pub size_bytes: u64,
    pub is_multi: bool,
    pub magnet_uri: String,
    pub source_label: String,
}

static PENDING_DISK_WARN: OnceLock<Mutex<Option<PendingPreflightDownload>>> = OnceLock::new();
static PENDING_QUARANTINE_PATH: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn disk_warn_slot() -> &'static Mutex<Option<PendingPreflightDownload>> {
    PENDING_DISK_WARN.get_or_init(|| Mutex::new(None))
}

fn quarantine_path_slot() -> &'static Mutex<Option<String>> {
    PENDING_QUARANTINE_PATH.get_or_init(|| Mutex::new(None))
}

pub fn set_alert_banner(
    ctrl: &AppController,
    weak: &slint::Weak<MainWindow>,
    kind: &str,
    text: &str,
    action_id: &str,
) {
    if let Ok(mut b) = ctrl.downloads.alert_banner.lock() {
        *b = (kind.to_string(), text.to_string(), action_id.to_string());
    }
    let w = weak.clone();
    let (k, t, a) = (kind.to_string(), text.to_string(), action_id.to_string());
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            let ds = win.global::<DownloadsState>();
            ds.set_alert_banner_kind(SharedString::from(k));
            ds.set_alert_banner_text(SharedString::from(t));
            ds.set_alert_banner_action_label(SharedString::from(a));
        }
    });
}

pub fn dismiss_alert_banner(ctrl: &AppController, weak: &slint::Weak<MainWindow>) {
    set_alert_banner(ctrl, weak, "", "", "");
}

pub fn find_duplicate_record(
    ctrl: &AppController,
    hash: &str,
    blake3_hex: &str,
) -> Option<OfflineDownloadRecord> {
    let h = hash.trim().to_ascii_lowercase();
    let b3 = blake3_hex.trim().to_ascii_lowercase();
    let guard = ctrl.downloads.records.lock().ok()?;
    guard.iter().find(|r| {
        (!h.is_empty() && r.torrent_hash.eq_ignore_ascii_case(&h))
            || (!b3.is_empty() && !r.blake3_hex.is_empty() && r.blake3_hex.eq_ignore_ascii_case(&b3))
    }).cloned()
}

/// Checks deduplication + free disk space before adding a torrent download.
pub fn enqueue_with_preflight_checks(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    req: PendingPreflightDownload,
) {
    if let Some(dup) = find_duplicate_record(ctrl, &req.hash, "") {
        let label = if dup.is_on_disk() {
            format!("Дубликат уже на диске: «{}». Открыть существующий файл?", dup.torrent_title)
        } else {
            format!("Раздача уже в очереди: «{}».", dup.torrent_title)
        };
        set_alert_banner(ctrl, &weak, "dedup", &label, &dup.id);
        crate::downloads_inspector::select_inspector_item(ctrl, &weak, &dup.id);
        show_toast(&ctrl.runtime, &weak, label);
        return;
    }

    let dl_cfg = ctrl.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
    let base_dir = ctrl
        .downloads
        .effective_downloads_dir(&dl_cfg, &ctrl.storage.paths.downloads_dir);
    let target_dir = resolve_category_download_dir(
        &base_dir,
        &req.torrent_title,
        &req.file_name,
        dl_cfg.category_folders,
    );
    let free_bytes = free_disk_space_bytes(&target_dir);
    let reserve_margin = 512 * 1024 * 1024u64;
    if free_bytes > 0 && req.size_bytes > 0 && req.size_bytes.saturating_add(reserve_margin) > free_bytes {
        if let Ok(mut slot) = disk_warn_slot().lock() {
            *slot = Some(req.clone());
        }
        let title = req.torrent_title.clone();
        let needed = format_bytes(req.size_bytes);
        let free_str = format_bytes(free_bytes);
        let w = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w.upgrade() {
                let ds = win.global::<DownloadsState>();
                ds.set_disk_warn_title(SharedString::from(title));
                ds.set_disk_warn_needed_text(SharedString::from(needed));
                ds.set_disk_warn_free_text(SharedString::from(free_str));
                ds.set_disk_warn_open(true);
            }
        });
        return;
    }

    commit_preflight_download(ctrl, weak, req);
}

pub fn confirm_disk_warn(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>, choice: i32) {
    if let Some(win) = weak.upgrade() {
        win.global::<DownloadsState>().set_disk_warn_open(false);
    }
    let pending = disk_warn_slot().lock().ok().and_then(|mut s| s.take());
    let Some(req) = pending else { return };

    match choice {
        1 => {
            if let Ok(mut list) = ctrl.downloads.records.lock() {
                if let Some(r) = list.iter_mut().find(|x| x.torrent_hash.eq_ignore_ascii_case(&req.hash)) {
                    r.status = torrserver_core::DownloadStatus::Paused;
                }
            }
            commit_preflight_download_paused(ctrl, weak.clone(), req);
        }
        2 => commit_preflight_download(ctrl, weak, req),
        _ => {}
    }
}

fn commit_preflight_download_paused(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    req: PendingPreflightDownload,
) {
    commit_preflight_download(ctrl, weak.clone(), req.clone());
    let rec_id = format!("{}:{}", req.hash, req.file_id);
    if let Ok(mut list) = ctrl.downloads.records.lock() {
        if let Some(r) = list.iter_mut().find(|x| x.id == rec_id) {
            r.status = DownloadStatus::Paused;
            let _ = ctrl.db.upsert_offline_download(r);
        }
    }
    crate::downloads_inspector::select_inspector_item(ctrl, &weak, &rec_id);
    if let Some(win) = weak.upgrade() {
        let ds = win.global::<DownloadsState>();
        ds.set_inspector_tab(0);
        ds.set_inspector_open(true);
        sync_downloads_ui(ctrl, &win);
    }
}

fn commit_preflight_download(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    req: PendingPreflightDownload,
) {
    if !req.magnet_uri.trim().is_empty() {
        if let Ok(mut map) = ctrl.downloads.direct_magnets.lock() {
            map.insert(req.hash.clone(), req.magnet_uri.clone());
        }
    }
    enqueue_download_record(
        ctrl,
        weak.clone(),
        req.hash.clone(),
        req.torrent_title.clone(),
        req.file_id,
        req.file_name.clone(),
        req.size_bytes,
        req.is_multi,
    );
    let rec_id = format!("{}:{}", req.hash, req.file_id);
    let dl_cfg = ctrl.settings.lock().map(|s| s.downloads.clone()).unwrap_or_default();
    let base_dir = ctrl
        .downloads
        .effective_downloads_dir(&dl_cfg, &ctrl.storage.paths.downloads_dir);
    let cat_dir = resolve_category_download_dir(
        &base_dir,
        &req.torrent_title,
        &req.file_name,
        dl_cfg.category_folders,
    );
    if let Ok(mut list) = ctrl.downloads.records.lock() {
        if let Some(rec) = list.iter_mut().find(|r| r.id == rec_id) {
            if !req.source_label.is_empty() {
                rec.source_label = req.source_label;
            }
            if !req.magnet_uri.is_empty() {
                rec.magnet_uri = req.magnet_uri;
            }
            if dl_cfg.category_folders && rec.file_id != 0 {
                rec.save_path = resolve_download_target_path(
                    &cat_dir,
                    &rec.torrent_title,
                    &rec.file_name,
                    req.is_multi,
                )
                .display()
                .to_string();
            }
            let _ = ctrl.db.upsert_offline_download(rec);
        }
    }
}

/// Checks Quarantine before executing or opening potentially dangerous archives/binaries.
pub fn open_local_with_quarantine_check(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    save_path: String,
) {
    let rec_opt = ctrl
        .downloads
        .records
        .lock()
        .ok()
        .and_then(|l| l.iter().find(|r| r.save_path == save_path).cloned());
    let file_label = Path::new(&save_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&save_path)
        .to_string();

    if let Some(rec) = rec_opt {
        if is_quarantine_filename(&file_label) && !rec.quarantine_ack {
            if let Ok(mut slot) = quarantine_path_slot().lock() {
                *slot = Some(save_path);
            }
            let source = if rec.source_label.trim().is_empty() {
                "Внешний трекер".to_string()
            } else {
                rec.source_label.clone()
            };
            let hash_status = if rec.blake3_hex.trim().is_empty() {
                "Хеш BLAKE3 не сверен — запустите Recheck перед открытием".to_string()
            } else {
                format!("BLAKE3 ✓ {}…", &rec.blake3_hex.chars().take(12).collect::<String>())
            };
            if let Some(win) = weak.upgrade() {
                let ds = win.global::<DownloadsState>();
                ds.set_quarantine_title(SharedString::from(file_label));
                ds.set_quarantine_path(SharedString::from(format!("{} • {}", source, hash_status)));
                ds.set_quarantine_open(true);
            }
            return;
        }
    }
    open_local_downloaded_file(ctrl, weak, save_path);
}

pub fn confirm_quarantine(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, proceed: bool) {
    if let Some(win) = weak.upgrade() {
        win.global::<DownloadsState>().set_quarantine_open(false);
    }
    let path_opt = quarantine_path_slot().lock().ok().and_then(|mut s| s.take());
    let Some(path) = path_opt else { return };
    if !proceed {
        return;
    }
    if let Ok(mut list) = ctrl.downloads.records.lock() {
        if let Some(rec) = list.iter_mut().find(|r| r.save_path == path) {
            rec.quarantine_ack = true;
            let _ = ctrl.db.upsert_offline_download(rec);
        }
    }
    open_local_downloaded_file(ctrl, weak, path);
}

pub fn recheck_download_integrity(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    id: String,
) {
    let rec_opt = ctrl
        .downloads
        .records
        .lock()
        .ok()
        .and_then(|l| l.iter().find(|r| r.id == id).cloned());
    let Some(mut rec) = rec_opt else { return };
    let path = Path::new(&rec.save_path).to_path_buf();
    if !path.is_file() {
        show_toast(&ctrl.runtime, &weak, "Файл отсутствует на диске для сверки BLAKE3.");
        return;
    }
    show_toast(&ctrl.runtime, &weak, format!("Сверка BLAKE3: {}...", rec.file_name));
    let c_bg = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || match compute_file_blake3_hex(&path) {
        Ok(hex) => {
            let matches_prev = rec.blake3_hex.is_empty() || rec.blake3_hex.eq_ignore_ascii_case(&hex);
            rec.blake3_hex = hex.clone();
            update_record_and_ui(&c_bg, &weak, &rec, true);
            let msg = if matches_prev {
                format!("BLAKE3 ✓ {}…", &hex[..12.min(hex.len())])
            } else {
                "Внимание: контрольная сумма BLAKE3 изменилась!".to_string()
            };
            show_toast(&c_bg.runtime, &weak, msg);
            let c_ui = Arc::clone(&c_bg);
            let w_ui = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w_ui.upgrade() {
                    crate::downloads_inspector::sync_inspector_to_ui(&c_ui, &win);
                }
            });
        }
        Err(err) => show_toast(&c_bg.runtime, &weak, err),
    });
}

pub fn bump_queue_priority(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, id: String) {
    if let Ok(mut list) = ctrl.downloads.records.lock() {
        let max_p = list.iter().map(|r| r.priority_order).max().unwrap_or(0);
        if let Some(rec) = list.iter_mut().find(|r| r.id == id) {
            rec.priority_order = max_p + 1;
            let _ = ctrl.db.upsert_offline_download(rec);
        }
        list.sort_by(|a, b| b.priority_order.cmp(&a.priority_order).then_with(|| b.updated_at.cmp(&a.updated_at)));
    }
    if let Some(win) = weak.upgrade() {
        sync_downloads_ui(ctrl, &win);
        crate::downloads_inspector::sync_inspector_to_ui(ctrl, &win);
    }
    show_toast(&ctrl.runtime, weak, "Приоритет задачи поднят (#1 в очереди).");
    pump_download_queue(ctrl, weak.clone());
}

pub fn toggle_item_sequential(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, id: String) {
    let mut new_seq = false;
    if let Ok(mut list) = ctrl.downloads.records.lock() {
        if let Some(rec) = list.iter_mut().find(|r| r.id == id) {
            rec.sequential = !rec.sequential;
            new_seq = rec.sequential;
            let _ = ctrl.db.upsert_offline_download(rec);
        }
    }
    if let Some(gid) = ctrl.downloads.aria2_gids.lock().ok().and_then(|m| m.get(&id).cloned()) {
        let aria2 = ctrl.downloads.aria2.clone();
        ctrl.runtime.spawn(async move {
            let _ = aria2.change_task_sequential(&gid, new_seq).await;
        });
    }
    if let Some(win) = weak.upgrade() {
        sync_downloads_ui(ctrl, &win);
        crate::downloads_inspector::sync_inspector_to_ui(ctrl, &win);
    }
    show_toast(
        &ctrl.runtime,
        weak,
        if new_seq {
            "Последовательная загрузка включена (для стриминга)"
        } else {
            "Последовательная загрузка выключена"
        },
    );
}

pub fn toggle_select_item(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, id: &str) {
    if let Ok(mut sel) = ctrl.downloads.selected_ids.lock() {
        if !sel.remove(id) {
            sel.insert(id.to_string());
        }
    }
    if let Some(win) = weak.upgrade() {
        sync_downloads_ui(ctrl, &win);
    }
}

pub fn toggle_select_all(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let visible_ids: Vec<String> = ctrl.downloads.records.lock()
        .map(|l| l.iter().map(|r| r.id.clone()).collect()).unwrap_or_default();
    if let Ok(mut sel) = ctrl.downloads.selected_ids.lock() {
        if !visible_ids.is_empty() && visible_ids.iter().all(|id| sel.contains(id)) {
            sel.clear();
        } else {
            for id in visible_ids { sel.insert(id); }
        }
    }
    if let Some(win) = weak.upgrade() { sync_downloads_ui(ctrl, &win); }
}

pub fn clear_selection(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    if let Ok(mut sel) = ctrl.downloads.selected_ids.lock() { sel.clear(); }
    if let Some(win) = weak.upgrade() { sync_downloads_ui(ctrl, &win); }
}

pub fn run_bulk_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>, action: i32) {
    let ids: Vec<String> = ctrl.downloads.selected_ids.lock()
        .map(|g| g.iter().cloned().collect()).unwrap_or_default();
    if ids.is_empty() { return; }
    match action {
        0 => handle_pause_all_downloads(ctrl, weak.clone()),
        1 => {
            for id in &ids {
                if let Some(rec) = ctrl.downloads.records.lock().ok().and_then(|l| l.iter().find(|r| r.id == *id).cloned()) {
                    crate::lan_bridge_app::spawn_aria2_seeding(ctrl, weak.clone(), rec, false);
                }
            }
            show_toast(&ctrl.runtime, &weak, format!("Запущена раздача для выбранных ({})", ids.len()));
        }
        2 => {
            if let Ok(mut list) = ctrl.downloads.records.lock() {
                for rec in list.iter_mut().filter(|r| ids.contains(&r.id)) {
                    rec.watched = true;
                    let _ = ctrl.db.upsert_offline_download(rec);
                }
            }
            show_toast(&ctrl.runtime, &weak, format!("Отмечено просмотренными: {}", ids.len()));
        }
        3 => {
            for id in ids {
                crate::downloads_actions::remove_download_now(
                    ctrl, &weak, id, false, "Выбранные загрузки убраны из очереди (файлы сохранены).",
                );
            }
        }
        _ => {}
    }
    clear_selection(ctrl, &weak);
}

pub fn send_download_to_community(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, id: &str) {
    let rec_opt = ctrl
        .downloads
        .records
        .lock()
        .ok()
        .and_then(|l| l.iter().find(|r| r.id == id).cloned());
    let Some(rec) = rec_opt else { return };
    let magnet = if !rec.magnet_uri.trim().is_empty() {
        rec.magnet_uri.clone()
    } else if !rec.torrent_hash.trim().is_empty() {
        build_magnet_with_trackers(&rec.torrent_hash, &rec.torrent_title)
    } else {
        String::new()
    };

    #[cfg(feature = "p2p-community")]
    {
        let p2p_on = ctrl.settings.lock().map(|s| s.p2p.enabled).unwrap_or(false);
        let p = Path::new(&rec.save_path);
        if p2p_on && p.is_file() {
            let _ = ctrl.p2p.send_cmd(asrx_p2p::P2pUiCommand::CreateFileTicket {
                path: p.to_path_buf(),
                mandatory_kind: None,
            });
            show_toast(&ctrl.runtime, weak, "Создаётся FileTicket для отправки в Сообщество...");
            return;
        }
    }
    #[cfg(not(feature = "p2p-community"))]
    {
        let p2p_on = ctrl.settings.lock().map(|s| s.p2p.enabled).unwrap_or(false);
        let p = Path::new(&rec.save_path);
        if p2p_on && p.is_file() {
            let payload = serde_json::json!({ "cmd": "create_file_ticket", "data": { "path": p, "mandatory_kind": null } });
            crate::p2p_sidecar_ui::dispatch_cmd_async(ctrl, weak, payload);
            show_toast(&ctrl.runtime, weak, "Создаётся FileTicket для отправки в Сообщество...");
            return;
        }
    }

    let _ = set_clipboard_text(&magnet);
    show_toast(&ctrl.runtime, weak, "Magnet скопирован для отправки в Сообщество (вставьте в чат)");
    if let Some(win) = weak.upgrade() {
        win.set_active_tab(4);
    }
}
