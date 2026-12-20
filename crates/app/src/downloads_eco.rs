use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use torrserver_core::DownloadStatus;
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{DownloadsState, MainWindow, SeriesTrackerState};

use crate::downloads_series::handle_pause_all_downloads;
use crate::downloads_ui::sync_downloads_ui;
use crate::downloads_worker::pump_download_queue;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

static ECO_ACTIVE: AtomicBool = AtomicBool::new(false);
static ECO_SEEDING_WAS_ENABLED: AtomicBool = AtomicBool::new(false);
static ECO_P2P_WAS_ENABLED: AtomicBool = AtomicBool::new(false);
static ECO_PAUSED_IDS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn paused_ids_store() -> &'static Mutex<Vec<String>> {
    ECO_PAUSED_IDS.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn is_downloads_eco_active() -> bool {
    ECO_ACTIVE.load(Ordering::Relaxed)
}

pub fn toggle_eco_contract(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let next = !ECO_ACTIVE.load(Ordering::Relaxed);
    ECO_ACTIVE.store(next, Ordering::Relaxed);

    if next {
        let active_ids: Vec<String> = ctrl
            .downloads
            .records
            .lock()
            .map(|l| {
                l.iter()
                    .filter(|r| matches!(r.status, DownloadStatus::Downloading | DownloadStatus::Queued))
                    .map(|r| r.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        if let Ok(mut g) = paused_ids_store().lock() {
            *g = active_ids;
        }

        let (seeding_was, p2p_was) = ctrl
            .settings
            .lock()
            .map(|s| (s.downloads.seeding_enabled, s.p2p.enabled))
            .unwrap_or((false, false));
        ECO_SEEDING_WAS_ENABLED.store(seeding_was, Ordering::Relaxed);
        ECO_P2P_WAS_ENABLED.store(p2p_was, Ordering::Relaxed);

        handle_pause_all_downloads(ctrl, weak.clone());
        crate::downloads_rqbit::stop_all_seeding_now(ctrl, weak.clone());

        #[cfg(feature = "p2p-community")]
        if p2p_was {
            let _ = ctrl.p2p.send_cmd(asrx_p2p::P2pUiCommand::SetEnabled(false));
        }
        #[cfg(not(feature = "p2p-community"))]
        if p2p_was && ctrl.p2p.is_running() {
            let c_p2p = Arc::clone(ctrl);
            std::thread::spawn(move || { let _ = c_p2p.p2p.send_set_enabled(false); });
        }

        let c_bg = Arc::clone(ctrl);
        ctrl.runtime.spawn(async move {
            c_bg.downloads.aria2.shutdown_now().await;
            c_bg.downloads.rqbit.shutdown_now().await;
        });

        if let Some(win) = weak.upgrade() {
            win.global::<DownloadsState>().set_eco_contract_active(true);
            win.global::<SeriesTrackerState>()
                .set_status_note(SharedString::from("Eco-контракт: фон приостановлен"));
            sync_downloads_ui(ctrl, &win);
        }
        show_toast(
            &ctrl.runtime,
            &weak,
            "Eco-контракт включён: загрузки, сиды и фоновые проверки на паузе",
        );
    } else {
        let restore_ids = paused_ids_store()
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default();

        if !restore_ids.is_empty() {
            if let Ok(mut list) = ctrl.downloads.records.lock() {
                for rec in list.iter_mut() {
                    if restore_ids.contains(&rec.id) && rec.status == DownloadStatus::Paused {
                        rec.status = DownloadStatus::Queued;
                        let _ = ctrl.db.upsert_offline_download(rec);
                    }
                }
            }
        }

        #[cfg(feature = "p2p-community")]
        if ECO_P2P_WAS_ENABLED.swap(false, Ordering::Relaxed) {
            let _ = ctrl.p2p.send_cmd(asrx_p2p::P2pUiCommand::SetEnabled(true));
        }
        #[cfg(not(feature = "p2p-community"))]
        if ECO_P2P_WAS_ENABLED.swap(false, Ordering::Relaxed) && ctrl.p2p.is_running() {
            let c_p2p = Arc::clone(ctrl);
            std::thread::spawn(move || { let _ = c_p2p.p2p.send_set_enabled(true); });
        }
        if ECO_SEEDING_WAS_ENABLED.swap(false, Ordering::Relaxed) {
            crate::lan_bridge_app::auto_resume_seeding_on_startup(ctrl, weak.clone());
        }

        if let Some(win) = weak.upgrade() {
            win.global::<DownloadsState>().set_eco_contract_active(false);
            sync_downloads_ui(ctrl, &win);
        }
        if !restore_ids.is_empty() {
            pump_download_queue(ctrl, weak.clone());
        }
        show_toast(
            &ctrl.runtime,
            &weak,
            "Eco-контракт отключён: очередь загрузок восстановлена",
        );
    }
}
