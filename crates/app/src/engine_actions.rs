use std::sync::Arc;
use std::time::{Duration, Instant};
use torrserver_core::format_bytes;
use torrserver_infra::{
    detect_network_endpoints, download_matrix_binary, install_local_binary,
};
use torrserver_platform::{discover_video_players, pick_executable_file};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, MiniConsoleState};

use crate::stage8_helpers::show_toast;
use crate::ui_sync::{push_engine_settings_to_ui, push_logs_to_ui, push_players_to_ui};
use crate::viewmodel::AppController;

pub fn download_matrix_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    if ctrl.storage.read_only {
        set_engine_status(&weak, "Read-only mode: cannot download TorrServer binary.");
        return;
    }
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let selected_tag = ctrl_cl
            .settings
            .lock()
            .map(|s| s.engine.selected_release.clone())
            .unwrap_or_else(|_| "auto".to_string());

        let releases = ctrl_cl
            .engine
            .releases
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let release = if selected_tag == "auto" {
            releases.first().cloned()
        } else {
            releases
                .iter()
                .find(|r| r.tag == selected_tag)
                .cloned()
                .or_else(|| releases.first().cloned())
        };
        let Some(rel) = release else {
            set_engine_status(&weak, "No MatriX release available.");
            return;
        };

        set_engine_status(&weak, format!("Downloading {}...", rel.tag));
        ctrl_cl.engine.manager.stop_managed_process();
        let dest = ctrl_cl.engine.manager.default_binary_path();
        let weak_prog = weak.clone();
        let tag_label = rel.tag.clone();
        let mut last_emit = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .unwrap_or_else(Instant::now);

        let res = download_matrix_binary(&rel, &dest, |done, total| {
            if last_emit.elapsed() < Duration::from_millis(150) {
                return;
            }
            last_emit = Instant::now();
            let msg = match total {
                Some(t) if t > 0 => format!(
                    "Downloading {tag_label}: {} / {} ({}%)",
                    format_bytes(done),
                    format_bytes(t),
                    (done.saturating_mul(100) / t).min(100)
                ),
                _ => format!("Downloading {tag_label}: {}", format_bytes(done)),
            };
            set_engine_status(&weak_prog, msg);
        })
        .await;

        match res {
            Ok(bytes) => {
                ctrl_cl.logger.info(format!(
                    "Installed TorrServer {} ({}) to {}",
                    rel.tag,
                    format_bytes(bytes),
                    dest.display()
                ));
                let eng = ctrl_cl
                    .settings
                    .lock()
                    .map(|s| s.engine.clone())
                    .unwrap_or_default();
                let start_msg = match ctrl_cl.engine.manager.restart_local(&eng) {
                    Ok(()) => format!("Installed {} ({}) & started.", rel.tag, format_bytes(bytes)),
                    Err(e) => format!("Installed {}, start warning: {e}", rel.tag),
                };
                set_engine_status(&weak, start_msg);
            }
            Err(err) => {
                ctrl_cl.logger.error(format!("MatriX download failed: {err}"));
                set_engine_status(&weak, format!("Download failed: {err}"));
            }
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub fn pick_local_engine_exe_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let Some(picked) = pick_executable_file() else {
            return;
        };
        let dest = ctrl_cl.engine.manager.default_binary_path();
        ctrl_cl.engine.manager.stop_managed_process();
        let outcome = if ctrl_cl.storage.read_only {
            ctrl_cl.mutate_settings(|s| {
                s.engine.custom_binary_path = picked.display().to_string();
            });
            Ok(0)
        } else {
            install_local_binary(&picked, &dest)
        };
        match outcome {
            Ok(_) => {
                let eng = ctrl_cl
                    .settings
                    .lock()
                    .map(|s| s.engine.clone())
                    .unwrap_or_default();
                let _ = ctrl_cl.engine.manager.restart_local(&eng);
                ctrl_cl
                    .logger
                    .info(format!("Installed local TorrServer binary: {}", picked.display()));
                set_engine_status(&weak, format!("Local binary loaded: {}", picked.display()));
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("Invalid TorrServer binary: {err}"));
                set_engine_status(&weak, format!("Invalid .exe: {err}"));
            }
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub fn restart_engine_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let w_start = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_start.upgrade() {
            win.global::<MiniConsoleState>().set_matrix_restarting(true);
        }
    });

    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let eng = ctrl_cl
            .settings
            .lock()
            .map(|s| s.engine.clone())
            .unwrap_or_default();
        let mgr = ctrl_cl.engine.manager.clone();
        let eng_restart = eng.clone();
        let restart_res = tokio::task::spawn_blocking(move || mgr.restart_local(&eng_restart))
            .await
            .unwrap_or_else(|e| Err(format!("Restart task error: {e}")));

        match restart_res {
            Ok(()) => {
                // Step-by-step readiness probe via /echo (up to 8 checks * 400ms = 3.2s)
                let client = ctrl_cl.engine.build_client(&eng);
                let mut ready = false;
                for _ in 0..8 {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    let probe = client.probe_echo().await;
                    if probe.health == torrserver_core::EngineHealth::Online {
                        ready = true;
                        break;
                    }
                }
                let msg = if ready {
                    "TorrServer MatriX перезапущен (/echo OK)."
                } else {
                    "TorrServer перезапущен (ожидание /echo...)."
                };
                ctrl_cl.logger.info(msg);
                set_engine_status(&weak, msg);
                show_toast(&ctrl_cl.runtime, &weak, msg);
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("Restart TorrServer failed: {err}"));
                set_engine_status(&weak, err.clone());
                show_toast(&ctrl_cl.runtime, &weak, err);
            }
        }
        let w_end = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_end.upgrade() {
                win.global::<MiniConsoleState>().set_matrix_restarting(false);
            }
        });
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub fn push_engine_settings_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let eng = ctrl_cl
            .settings
            .lock()
            .map(|s| s.engine.clone())
            .unwrap_or_default();
        let client = ctrl_cl.engine.build_client(&eng);
        match client.push_settings(&eng).await {
            Ok(()) => {
                ctrl_cl
                    .logger
                    .info("Pushed engine parameters to TorrServer /settings");
                set_engine_status(&weak, "Settings applied to TorrServer.");
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("Push /settings failed: {err}"));
                set_engine_status(&weak, format!("Push failed: {err}"));
            }
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub fn pull_engine_settings_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let eng = ctrl_cl
            .settings
            .lock()
            .map(|s| s.engine.clone())
            .unwrap_or_default();
        let client = ctrl_cl.engine.build_client(&eng);
        match client.get_settings().await {
            Ok(remote) => {
                let updated = ctrl_cl.mutate_settings(|s| {
                    s.engine.cache_size_mb = remote.cache_size_mb;
                    s.engine.preload_pct = remote.preload_pct;
                    s.engine.readahead_pct = remote.readahead_pct;
                    s.engine.connections_limit = remote.connections_limit;
                    s.engine.use_disk_cache = remote.use_disk_cache;
                    s.engine.ipv6 = remote.ipv6;
                    s.engine.dlna = remote.dlna;
                    s.engine.rutor_search = remote.rutor_search;
                });
                let endpoints = detect_network_endpoints(updated.engine.port);
                ctrl_cl.logger.info("Pulled remote TorrServer /settings");
                let weak_ui = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = weak_ui.upgrade() {
                        push_engine_settings_to_ui(&win, &updated, &endpoints);
                        win.set_engine_download_status(SharedString::from(
                            "Settings pulled from TorrServer.",
                        ));
                    }
                });
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("Pull /settings failed: {err}"));
                set_engine_status(&weak, format!("Pull failed: {err}"));
            }
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub fn rescan_players_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let found = discover_video_players();
        ctrl_cl
            .logger
            .info(format!("Auto-discovered {} video player(s)", found.len()));
        if let Ok(mut guard) = ctrl_cl.engine.players.lock() {
            *guard = found.clone();
        }
        let settings = ctrl_cl
            .settings
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        let logs = ctrl_cl.logger.recent_events();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                push_players_to_ui(&win, &found, &settings);
                push_logs_to_ui(&win, &logs);
            }
        });
    });
}

pub fn refresh_endpoints_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let settings = ctrl_cl
            .settings
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        let endpoints = detect_network_endpoints(settings.engine.port);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                push_engine_settings_to_ui(&win, &settings, &endpoints);
            }
        });
    });
}

fn set_engine_status(weak: &slint::Weak<MainWindow>, msg: impl Into<String>) {
    let text = msg.into();
    let weak_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = weak_ui.upgrade() {
            win.set_engine_download_status(SharedString::from(text));
        }
    });
}

fn push_recent_logs(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let logs = ctrl.logger.recent_events();
    let weak_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = weak_ui.upgrade() {
            push_logs_to_ui(&win, &logs);
        }
    });
}
