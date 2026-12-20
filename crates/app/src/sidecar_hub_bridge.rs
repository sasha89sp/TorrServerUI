//! Bridge between the Slint `SidecarHubState` global and `torrserver_infra::sidecar_hub`.
//! Handles non-blocking binary status scans, SHA-256-verified updates, safe rollbacks to bundled
//! binaries inside `UserData/`, folder opening, and On-Demand downloads engine wake-up.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use torrserver_infra::{
    inspect_all_sidecars, rollback_sidecar_override, update_sidecar_with_sha256, SidecarId,
    SidecarLiveSnapshot,
};
use torrserver_platform::{open_directory_in_file_manager, probe_libmpv_library};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, SidecarHubState, SidecarRow};

use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_bridge::resolve_active_vpn_socks5h;

static HUB_BUSY: AtomicBool = AtomicBool::new(false);

fn collect_live_snapshot(ctrl: &AppController) -> SidecarLiveSnapshot {
    let (engine_port, amnezia_cfg) = ctrl
        .settings
        .lock()
        .map(|s| (s.engine.port, s.amnezia.clone()))
        .unwrap_or_default();
    let (matrix_online, matrix_version) = ctrl
        .engine
        .telemetry
        .lock()
        .map(|t| (t.online, t.version_label.clone()))
        .unwrap_or((false, String::new()));
    let vpn_status = ctrl.vpn.manager.status(&amnezia_cfg);
    let libmpv_opt = probe_libmpv_library();
    let rqbit_bin_present =
        torrserver_rqbit::locate_rqbit_binary(&ctrl.storage.paths.rqbit_bin_dir()).is_some()
            || torrserver_rqbit::is_engine_compiled();

    SidecarLiveSnapshot {
        matrix_online,
        matrix_port: engine_port,
        matrix_version,
        rqbit_port: ctrl.downloads.rqbit.active_api_port(),
        rqbit_bin_present,
        tor_running: vpn_status.tor.running,
        tor_port: amnezia_cfg.tor.effective_port(),
        awg_running: vpn_status.running,
        awg_port: if amnezia_cfg.local_socks_port < 1024 {
            10808
        } else {
            amnezia_cfg.local_socks_port
        },
        aria2_port: ctrl.downloads.aria2.active_rpc_port(),
        libmpv_loaded: libmpv_opt.is_some(),
        libmpv_path: libmpv_opt.unwrap_or_default(),
        p2p_port: ctrl.p2p.active_sidecar_port(),
        p2p_embedded: ctrl.p2p.is_embedded_compiled(),
    }
}

pub fn refresh_sidecar_hub_async(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    let paths = ctrl.storage.paths.clone();
    ctrl.runtime.spawn_blocking(move || {
        let snap = collect_live_snapshot(&c);
        let entries = inspect_all_sidecars(&paths, &snap);
        let rows: Vec<SidecarRow> = entries
            .into_iter()
            .map(|e| SidecarRow {
                id: SharedString::from(e.id.as_str()),
                name: SharedString::from(e.name),
                role: SharedString::from(e.role),
                status_kind: e.status_kind,
                status_label: SharedString::from(e.status_label),
                source_label: SharedString::from(e.source.label()),
                version: SharedString::from(e.version),
                binary_path: SharedString::from(e.binary_path),
                folder_path: SharedString::from(e.folder_path),
                can_update: e.can_update,
                can_rollback: e.can_rollback,
            })
            .collect();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                win.global::<SidecarHubState>()
                    .set_rows(ModelRc::new(VecModel::from(rows)));
            }
        });
    });
}

async fn stop_sidecar_for_replace(ctrl: &Arc<AppController>, id: SidecarId) {
    match id {
        SidecarId::Matrix => ctrl.engine.manager.stop_managed_process(),
        SidecarId::Rqbit => ctrl.downloads.rqbit.shutdown_now().await,
        SidecarId::Aria2 => ctrl.downloads.aria2.force_kill_sync(),
        SidecarId::Tor => ctrl.vpn.manager.shutdown_tor(),
        SidecarId::AmneziaWg => ctrl.vpn.manager.shutdown(),
        SidecarId::AsrxP2p => {
            let c = Arc::clone(ctrl);
            let _ = tokio::task::spawn_blocking(move || c.p2p.shutdown()).await;
        }
        SidecarId::YtDlp | SidecarId::Ffmpeg | SidecarId::Libmpv => {}
    }
}

fn set_busy_ui(weak: &slint::Weak<MainWindow>, busy: bool, busy_id: &str, progress: f32, note: &str) {
    let w = weak.clone();
    let bid = busy_id.to_string();
    let msg = note.to_string();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            let hub = win.global::<SidecarHubState>();
            hub.set_busy(busy);
            hub.set_busy_id(SharedString::from(bid));
            hub.set_progress(progress);
            if !msg.is_empty() {
                hub.set_status_note(SharedString::from(msg));
            }
        }
    });
}

pub fn wire_sidecar_hub_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let hub = ui.global::<SidecarHubState>();

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        hub.on_refresh(move || refresh_sidecar_hub_async(&c, w.clone()));
    }

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        hub.on_wake_downloads_engine(move || {
            let dl_cfg = c
                .settings
                .lock()
                .map(|s| s.downloads.clone())
                .unwrap_or_default();
            if !matches!(
                dl_cfg.backend,
                torrserver_core::DownloadBackendKind::Rqbit
                    | torrserver_core::DownloadBackendKind::Hybrid
            ) {
                return;
            }
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn(async move {
                let rq_cfg = crate::downloads_rqbit::build_rqbit_config(&c_bg, &dl_cfg);
                if let Err(err) = c_bg.downloads.rqbit.warm_sidecar_if_idle(&rq_cfg).await {
                    c_bg.logger.warn(format!("rqbit warm-up skipped: {err}"));
                } else {
                    refresh_sidecar_hub_async(&c_bg, w_bg);
                }
            });
        });
    }

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        hub.on_open_folder(move |raw_path| {
            let p = Path::new(raw_path.as_str()).to_path_buf();
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let _ = std::fs::create_dir_all(&p);
                if let Err(err) = open_directory_in_file_manager(&p) {
                    show_toast(&c_bg.runtime, &w_bg, format!("Не удалось открыть папку: {err}"));
                }
            });
        });
    }

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        hub.on_rollback_sidecar(move |raw_id| {
            let Some(id) = SidecarId::from_id(raw_id.as_str()) else {
                return;
            };
            if HUB_BUSY.swap(true, Ordering::SeqCst) {
                show_toast(&c.runtime, &w, "Подождите завершения текущей операции с модулем.");
                return;
            }
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            set_busy_ui(&w_bg, true, id.as_str(), 0.25, "Остановка процесса и откат...");
            c.runtime.spawn(async move {
                stop_sidecar_for_replace(&c_bg, id).await;
                let paths = c_bg.storage.paths.clone();
                let res = tokio::task::spawn_blocking(move || rollback_sidecar_override(id, &paths))
                    .await
                    .unwrap_or_else(|e| Err(format!("Ошибка потока отката: {e}")));
                HUB_BUSY.store(false, Ordering::SeqCst);
                match res {
                    Ok(msg) => {
                        c_bg.logger.info(msg.clone());
                        set_busy_ui(&w_bg, false, "", 0.0, &msg);
                        show_toast(&c_bg.runtime, &w_bg, msg);
                    }
                    Err(err) => {
                        c_bg.logger.warn(err.clone());
                        set_busy_ui(&w_bg, false, "", 0.0, &err);
                        show_toast(&c_bg.runtime, &w_bg, err);
                    }
                }
                refresh_sidecar_hub_async(&c_bg, w_bg);
            });
        });
    }

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        hub.on_update_sidecar(move |raw_id| {
            let Some(id) = SidecarId::from_id(raw_id.as_str()) else {
                return;
            };
            if HUB_BUSY.swap(true, Ordering::SeqCst) {
                show_toast(&c.runtime, &w, "Уже выполняется обновление другого модуля.");
                return;
            }
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            let paths = c.storage.paths.clone();
            let label = id.display_name().to_string();
            set_busy_ui(
                &w_bg,
                true,
                id.as_str(),
                0.04,
                &format!("Загрузка {label} с проверкой SHA-256..."),
            );
            c.runtime.spawn(async move {
                let proxy = resolve_active_vpn_socks5h(&c_bg);
                stop_sidecar_for_replace(&c_bg, id).await;
                let mut last_tick = Instant::now();
                let w_prog = w_bg.clone();
                let bid = id.as_str().to_string();
                let label_clone = label.clone();
                let res = update_sidecar_with_sha256(
                    id,
                    &paths,
                    proxy.as_deref(),
                    move |done, total, speed| {
                        if last_tick.elapsed() < Duration::from_millis(200) && done > 0 {
                            return;
                        }
                        last_tick = Instant::now();
                        let pct = total
                            .filter(|t| *t > 0)
                            .map(|t| (done as f32 / t as f32).clamp(0.03, 0.99))
                            .unwrap_or(0.5);
                        let mb_done = done as f64 / 1_048_576.0;
                        let sp_mb = speed as f64 / 1_048_576.0;
                        let note = match total {
                            Some(t) if t > 0 => format!(
                                "{label_clone}: {mb_done:.1} / {:.1} МБ ({sp_mb:.1} МБ/с)",
                                t as f64 / 1_048_576.0
                            ),
                            _ => format!("{label_clone}: {mb_done:.1} МБ ({sp_mb:.1} МБ/с)"),
                        };
                        set_busy_ui(&w_prog, true, &bid, pct, &note);
                    },
                )
                .await;
                HUB_BUSY.store(false, Ordering::SeqCst);
                match res {
                    Ok(msg) => {
                        c_bg.logger.info(msg.clone());
                        set_busy_ui(&w_bg, false, "", 0.0, &msg);
                        show_toast(&c_bg.runtime, &w_bg, msg);
                    }
                    Err(err) => {
                        c_bg.logger.warn(err.clone());
                        set_busy_ui(&w_bg, false, "", 0.0, &err);
                        show_toast(&c_bg.runtime, &w_bg, err);
                    }
                }
                refresh_sidecar_hub_async(&c_bg, w_bg);
            });
        });
    }
}
