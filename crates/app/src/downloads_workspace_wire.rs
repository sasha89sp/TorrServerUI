use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::DownloadsOnCompleteAction;
use torrserver_infra::effective_download_limit_mbps;
use torrserver_platform::set_clipboard_text;
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{DownloadsSearchState, DownloadsState, MainWindow};

use crate::downloads_eco::toggle_eco_contract;
use crate::downloads_inspector::{
    inspect_search_result_item, play_next_unwatched_episode, select_inspector_item,
    toggle_insp_file_selected, toggle_insp_file_watched,
};
use crate::downloads_intake::{
    pick_and_add_torrent_file, submit_add_magnet_or_url, submit_smart_bar_input,
};
use crate::downloads_security::{
    bump_queue_priority, clear_selection, confirm_disk_warn, confirm_quarantine,
    dismiss_alert_banner, recheck_download_integrity, run_bulk_action,
    send_download_to_community, toggle_item_sequential, toggle_select_all, toggle_select_item,
};
use crate::downloads_ui::sync_downloads_ui;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn wire_downloads_workspace_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ds = ui.global::<DownloadsState>();

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_toggle_eco_contract(move || toggle_eco_contract(&c, w.clone()));
    }
    {
        let w = ui.as_weak();
        ds.on_open_inspector_tab(move |tab| {
            if let Some(win) = w.upgrade() {
                let d = win.global::<DownloadsState>();
                d.set_inspector_tab(tab.clamp(0, 3));
                d.set_inspector_open(true);
            }
        });
    }
    {
        let w = ui.as_weak();
        ds.on_toggle_inspector_open(move || {
            if let Some(win) = w.upgrade() {
                let d = win.global::<DownloadsState>();
                d.set_inspector_open(!d.get_inspector_open());
            }
        });
    }
    {
        let w = ui.as_weak();
        ds.on_set_search_mode(move |on| {
            if let Some(win) = w.upgrade() {
                let d = win.global::<DownloadsState>();
                d.set_search_mode(on);
                if on {
                    win.global::<DownloadsSearchState>().set_expanded(true);
                }
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_submit_smart_bar(move |raw| submit_smart_bar_input(&c, w.clone(), raw.to_string()));
    }
    {
        let w = ui.as_weak();
        ds.on_open_add_magnet(move || {
            if let Some(win) = w.upgrade() {
                let d = win.global::<DownloadsState>();
                d.set_add_magnet_input(SharedString::from(""));
                d.set_add_magnet_open(true);
            }
        });
    }
    {
        let w = ui.as_weak();
        ds.on_close_add_magnet(move || {
            if let Some(win) = w.upgrade() {
                win.global::<DownloadsState>().set_add_magnet_open(false);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_submit_add_magnet(move |raw| {
            submit_add_magnet_or_url(&c, w.clone(), raw.to_string());
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_pick_torrent_file_for_download(move || pick_and_add_torrent_file(&c, w.clone()));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_inspect_download(move |id| select_inspector_item(&c, &w, id.as_str()));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_toggle_select_item(move |id| toggle_select_item(&c, &w, id.as_str()));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_toggle_select_all(move || toggle_select_all(&c, &w));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_clear_selection(move || clear_selection(&c, &w));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_bulk_action(move |act| run_bulk_action(&c, w.clone(), act));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_bump_priority(move |id| bump_queue_priority(&c, &w, id.to_string()));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_toggle_item_sequential(move |id| toggle_item_sequential(&c, &w, id.to_string()));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_recheck_item_integrity(move |id| {
            recheck_download_integrity(&c, w.clone(), id.to_string());
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_toggle_insp_file_selected(move |idx| toggle_insp_file_selected(&c, &w, idx));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_toggle_insp_file_watched(move |idx| toggle_insp_file_watched(&c, &w, idx));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_play_next_unwatched_episode(move || play_next_unwatched_episode(&c, &w));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_send_insp_to_community(move || {
            let id = w
                .upgrade()
                .map(|win| win.global::<DownloadsState>().get_insp_id().to_string())
                .unwrap_or_default();
            if !id.is_empty() {
                send_download_to_community(&c, &w, &id);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_copy_text_toast(move |text, label| {
            let val = text.to_string();
            if !val.is_empty() {
                let _ = set_clipboard_text(&val);
                show_toast(&c.runtime, &w, format!("{}: {val}", label.as_str()));
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_confirm_disk_warn(move |choice| confirm_disk_warn(&c, w.clone(), choice));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_confirm_quarantine(move |proceed| confirm_quarantine(&c, &w, proceed));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_dismiss_alert_banner(move || dismiss_alert_banner(&c, &w));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_action_alert_banner(move || handle_alert_banner_action(&c, &w));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_set_on_complete_action(move |idx| {
            let act = DownloadsOnCompleteAction::from_index(idx);
            c.mutate_settings(|s| s.downloads.on_complete_action = act);
            if let Some(win) = w.upgrade() {
                sync_downloads_ui(&c, &win);
            }
            show_toast(&c.runtime, &w, format!("После загрузок: {}", act.label()));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_set_quiet_limit_mbps(move |mbps| {
            let val = mbps.clamp(1, 50) as u32;
            let next = c.mutate_settings(|s| s.downloads.quiet_limit_mbps = val);
            apply_effective_download_limit_live(&c, &next.downloads);
            if let Some(win) = w.upgrade() {
                sync_downloads_ui(&c, &win);
            }
        });
    }

    let search_st = ui.global::<DownloadsSearchState>();
    let (c_sr, w_sr) = (Arc::clone(ctrl), ui.as_weak());
    search_st.on_inspect_search_result(move |id| {
        inspect_search_result_item(&c_sr, &w_sr, id.as_str());
    });
}

pub fn apply_effective_download_limit_live(
    ctrl: &Arc<AppController>,
    dl_cfg: &torrserver_core::DownloadSettings,
) {
    let eff_lim = effective_download_limit_mbps(dl_cfg);
    ctrl.downloads
        .speed_limit_mbps
        .store(eff_lim, Ordering::Relaxed);
    ctrl.downloads
        .rqbit
        .apply_live_limits(eff_lim, dl_cfg.aria2_upload_limit_mbps);
    let aria2 = ctrl.downloads.aria2.clone();
    let up_lim = dl_cfg.aria2_upload_limit_mbps;
    let par = dl_cfg.aria2_parallel;
    ctrl.runtime.spawn(async move {
        let _ = aria2.apply_live_options(eff_lim, up_lim, par).await;
    });
}

fn handle_alert_banner_action(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let (kind, _, action_id) = ctrl
        .downloads
        .alert_banner
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    match kind.as_str() {
        "dedup" => {
            if !action_id.is_empty() {
                let save_path = ctrl
                    .downloads
                    .records
                    .lock()
                    .ok()
                    .and_then(|l| l.iter().find(|r| r.id == action_id).map(|r| r.save_path.clone()))
                    .unwrap_or_default();
                select_inspector_item(ctrl, weak, &action_id);
                if !save_path.is_empty() {
                    crate::downloads_security::open_local_with_quarantine_check(
                        ctrl, weak, save_path,
                    );
                }
            }
            dismiss_alert_banner(ctrl, weak);
        }
        "zero_peers" => {
            if !action_id.is_empty() {
                if let Ok(mut list) = ctrl.downloads.records.lock() {
                    if let Some(rec) = list.iter_mut().find(|r| r.id == action_id) {
                        rec.backend = torrserver_core::DownloadBackendKind::Matrix;
                        rec.status = torrserver_core::DownloadStatus::Queued;
                        rec.error_message.clear();
                        let _ = ctrl.db.upsert_offline_download(rec);
                    }
                }
                crate::downloads_worker::pump_download_queue(ctrl, weak.clone());
                show_toast(&ctrl.runtime, weak, "Задача переключена на MatriX (fallback).");
            }
            dismiss_alert_banner(ctrl, weak);
        }
        _ => dismiss_alert_banner(ctrl, weak),
    }
}
