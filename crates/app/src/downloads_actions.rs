use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::format_bytes;
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{DownloadsState, MainWindow};

use crate::downloads_ui::sync_downloads_ui;
use crate::downloads_worker::{pump_download_queue, refresh_storage_usage_async};
use crate::engine_bridge::re_render_torrents_from_cache;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn wire_downloads_extra_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ds = ui.global::<DownloadsState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_set_dl_filter(move |idx| {
            c.downloads
                .active_filter
                .store(idx.clamp(0, 4), Ordering::Relaxed);
            if let Some(win) = w.upgrade() {
                sync_downloads_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_toggle_item_watched(move |id| {
            let id_str = id.to_string();
            let mut new_state: Option<bool> = None;
            if let Ok(mut list) = c.downloads.records.lock() {
                if let Some(rec) = list.iter_mut().find(|r| r.id == id_str) {
                    rec.watched = !rec.watched;
                    new_state = Some(rec.watched);
                    let _ = c.db.upsert_offline_download(rec);
                }
            }
            if let Some(watched) = new_state {
                show_toast(
                    &c.runtime,
                    &w,
                    if watched {
                        "Отмечено как просмотренное."
                    } else {
                        "Отметка «Просмотрено» снята."
                    },
                );
                if let Some(win) = w.upgrade() {
                    sync_downloads_ui(&c, &win);
                }
                refresh_storage_usage_async(&c, w.clone());
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_request_remove_download(move |id| {
            let id_str = id.to_string();
            let target_rec = c
                .downloads
                .records
                .lock()
                .ok()
                .and_then(|list| list.iter().find(|r| r.id == id_str).cloned());
            let Some(rec) = target_rec else {
                return;
            };
            if !rec.is_on_disk() {
                remove_download_now(
                    &c,
                    &w,
                    id_str,
                    false,
                    "Загрузка отменена и временные файлы удалены.",
                );
                return;
            }
            let disk_bytes = fs::metadata(Path::new(&rec.save_path))
                .map(|m| m.len())
                .unwrap_or(rec.size_bytes.max(rec.downloaded_bytes));
            let title = if !rec.file_name.trim().is_empty() {
                rec.file_name.clone()
            } else {
                rec.torrent_title.clone()
            };
            if let Ok(mut slot) = c.downloads.pending_delete_id.lock() {
                *slot = Some(id_str);
            }
            if let Some(win) = w.upgrade() {
                let d = win.global::<DownloadsState>();
                d.set_delete_prompt_title(SharedString::from(title));
                d.set_delete_prompt_path(SharedString::from(rec.save_path.as_str()));
                d.set_delete_prompt_size(SharedString::from(format_bytes(disk_bytes)));
                d.set_delete_prompt_open(true);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_confirm_remove_download(move |choice| {
            if let Some(win) = w.upgrade() {
                win.global::<DownloadsState>().set_delete_prompt_open(false);
            }
            let pending = c
                .downloads
                .pending_delete_id
                .lock()
                .ok()
                .and_then(|mut slot| slot.take());
            let Some(id_str) = pending else {
                return;
            };
            match choice {
                0 => remove_download_now(
                    &c,
                    &w,
                    id_str,
                    false,
                    "Загрузка убрана из списка (файл сохранён на диске).",
                ),
                1 => remove_download_now(
                    &c,
                    &w,
                    id_str,
                    true,
                    "Загрузка и файл на диске удалены.",
                ),
                _ => {}
            }
        });
    }
}

pub fn remove_download_now(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    id_str: String,
    delete_completed_file: bool,
    toast_msg: &'static str,
) {
    crate::downloads_aria2::clear_fallback_mark(&id_str);
    if let Ok(flags) = ctrl.downloads.cancel_pause.lock() {
        if let Some((cancel, _)) = flags.get(&id_str) {
            cancel.store(true, Ordering::Relaxed);
        }
    }
    let removed = {
        let mut list = ctrl
            .downloads
            .records
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        list.iter()
            .position(|r| r.id == id_str)
            .map(|i| list.remove(i))
    };
    let gid = ctrl
        .downloads
        .aria2_gids
        .lock()
        .ok()
        .and_then(|mut g| g.remove(&id_str));
    let (c_bg, w_bg) = (Arc::clone(ctrl), weak.clone());
    ctrl.runtime.spawn(async move {
        if let Some(rec) = removed {
            let target = PathBuf::from(&rec.save_path);
            let part = PathBuf::from(format!("{}.part", rec.save_path));
            let aria2_meta = PathBuf::from(format!("{}.aria2", rec.save_path));
            if let Some(g) = gid {
                if rec.is_on_disk() {
                    c_bg.downloads.aria2.stop_seeding_task(&g).await;
                } else {
                    c_bg.downloads.aria2.cancel_and_cleanup(&g, &target).await;
                }
            }
            let _ = fs::remove_file(&part);
            let _ = fs::remove_file(&aria2_meta);
            if !rec.is_on_disk() || delete_completed_file {
                let _ = fs::remove_file(&target);
            }
            let _ = c_bg.db.delete_offline_download(&rec.id);
            let c_lan = Arc::clone(&c_bg);
            let _ = tokio::task::spawn_blocking(move || {
                crate::lan_bridge_app::sync_lan_bridge_state(&c_lan);
            })
            .await;
        }
        show_toast(&c_bg.runtime, &w_bg, toast_msg);
        pump_download_queue(&c_bg, w_bg.clone());
        refresh_storage_usage_async(&c_bg, w_bg.clone());
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_bg.upgrade() {
                sync_downloads_ui(&c_bg, &win);
                re_render_torrents_from_cache(&c_bg, &win);
            }
        });
    });
}
