use chrono::Local;
use std::sync::Arc;
use std::time::Duration;
use torrserver_core::{
    build_ai_markdown_snapshot, format_bytes, DiagnosticSnapshotInput, SelfCheckItem,
    SelfCheckStatus,
};
use torrserver_infra::inspect_crash_log;
use torrserver_platform::{os_summary, ProcessProfiler};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{DiagnosticsState, MainWindow, SelfCheckRow};

use crate::diagnostics_bridge::apply_crash_status_to_ui;
use crate::viewmodel::{AppController, APP_VERSION};

pub fn run_self_check_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let settings = c.settings.lock().map(|s| s.clone()).unwrap_or_default();
        let engine_online = c
            .engine
            .telemetry
            .lock()
            .map(|t| t.online)
            .unwrap_or(false);
        let players_count = c.engine.players.lock().map(|g| g.len()).unwrap_or(0);
        let crash_path = c.storage.paths.crash_log.clone();
        let crash = tokio::task::spawn_blocking(move || inspect_crash_log(&crash_path))
            .await
            .unwrap_or_default();
        if let Ok(mut g) = c.diag.last_crash.lock() {
            *g = crash.clone();
        }

        let checks = vec![
            SelfCheckItem {
                id: "storage".into(),
                title: "Portable Storage (UserData/)".into(),
                status: if c.storage.read_only {
                    SelfCheckStatus::Warn
                } else {
                    SelfCheckStatus::Ok
                },
                detail: if c.storage.read_only {
                    format!("Read-Only fallback ({})", c.storage.paths.root.display())
                } else {
                    format!("Writable ({})", c.storage.paths.root.display())
                },
            },
            SelfCheckItem {
                id: "sqlite".into(),
                title: "SQLite app_data.db".into(),
                status: if c.db.is_read_only() {
                    SelfCheckStatus::Warn
                } else {
                    SelfCheckStatus::Ok
                },
                detail: if c.db.is_read_only() {
                    "Opened in ?immutable=1 mode".into()
                } else {
                    "WAL mode active (busy_timeout=5000)".into()
                },
            },
            SelfCheckItem {
                id: "engine".into(),
                title: "TorrServer Engine".into(),
                status: if engine_online {
                    SelfCheckStatus::Ok
                } else {
                    SelfCheckStatus::Warn
                },
                detail: format!(
                    "{} ({})",
                    settings.engine.effective_base_url(),
                    if engine_online {
                        "online"
                    } else {
                        "offline / idle"
                    }
                ),
            },
            SelfCheckItem {
                id: "players".into(),
                title: "Video Players".into(),
                status: if players_count > 0 || !settings.player.custom_exe_path.is_empty() {
                    SelfCheckStatus::Ok
                } else {
                    SelfCheckStatus::Warn
                },
                detail: format!("{players_count} auto-discovered (+ .m3u fallback)"),
            },
            SelfCheckItem {
                id: "secrets".into(),
                title: "SecretStore (secrets.enc)".into(),
                status: if c.sync_sec.is_unlocked() {
                    SelfCheckStatus::Ok
                } else {
                    SelfCheckStatus::Warn
                },
                detail: c.sync_sec.status_summary(),
            },
            SelfCheckItem {
                id: "webdav".into(),
                title: "WebDAV Cloud Sync".into(),
                status: SelfCheckStatus::Ok,
                detail: c.sync_sec.webdav_status(),
            },
            SelfCheckItem {
                id: "crash".into(),
                title: "Crash Report (crash.log)".into(),
                status: if crash.exists {
                    SelfCheckStatus::Warn
                } else {
                    SelfCheckStatus::Ok
                },
                detail: if crash.exists {
                    format!("Present ({})", format_bytes(crash.size_bytes))
                } else {
                    "No crash reports".into()
                },
            },
        ];

        if let Ok(mut g) = c.diag.last_checks.lock() {
            *g = checks.clone();
        }
        let ok_cnt = checks
            .iter()
            .filter(|ch| ch.status == SelfCheckStatus::Ok)
            .count();
        let warn_cnt = checks
            .iter()
            .filter(|ch| ch.status == SelfCheckStatus::Warn)
            .count();
        let fail_cnt = checks
            .iter()
            .filter(|ch| ch.status == SelfCheckStatus::Fail)
            .count();
        let checks_summary = format!("OK: {ok_cnt}  •  WARN: {warn_cnt}  •  FAIL: {fail_cnt}");
        let checks_text = format_self_checks_text(&checks);
        let rows: Vec<SelfCheckRow> = checks
            .iter()
            .map(|ch| SelfCheckRow {
                id: SharedString::from(ch.id.as_str()),
                title: SharedString::from(ch.title.as_str()),
                status: SharedString::from(ch.status.code()),
                detail: SharedString::from(ch.detail.as_str()),
            })
            .collect();
        let w = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w.upgrade() {
                let ds = win.global::<DiagnosticsState>();
                ds.set_checking(false);
                ds.set_checks(ModelRc::new(VecModel::from(rows)));
                ds.set_checks_summary(SharedString::from(checks_summary));
                ds.set_checks_text(SharedString::from(checks_text));
                apply_crash_status_to_ui(&win, &crash);
            }
        });
    });
}

pub fn format_self_checks_text(checks: &[SelfCheckItem]) -> String {
    checks
        .iter()
        .map(|ch| format!("[{}] {}: {}", ch.status.code(), ch.title, ch.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn check_app_updates_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    repo_slug: String,
) {
    let slug = repo_slug.trim().to_string();
    let slug = if slug.is_empty() {
        "sasha89sp/TorrServerUI".to_string()
    } else {
        slug
    };
    ctrl.mutate_settings(|s| s.update_repo = slug.clone());
    if let Some(win) = weak.upgrade() {
        let s = win.global::<DiagnosticsState>();
        s.set_update_repo(SharedString::from(slug.as_str()));
        s.set_update_checking(true);
        s.set_update_status(SharedString::from("Проверка релизов GitHub..."));
    }
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak;
    ctrl.runtime.spawn(async move {
        let res = torrserver_infra::check_github_app_update(&slug, APP_VERSION).await;
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_bg.upgrade() {
                let s = win.global::<DiagnosticsState>();
                s.set_update_checking(false);
                match res {
                    Ok(info) => {
                        if let Ok(mut g) = c_bg.diag.last_update_url.lock() {
                            *g = info.release_url.clone();
                        }
                        s.set_update_available(info.update_available);
                        s.set_update_url(SharedString::from(info.release_url));
                        s.set_update_notes(SharedString::from(info.notes));
                        let status = if info.update_available {
                            format!(
                                "Доступно обновление TorrServerUI: {} (текущая {})",
                                info.latest_version, info.current_version
                            )
                        } else {
                            format!(
                                "Актуальная версия: {} (последний релиз: {})",
                                info.current_version, info.latest_version
                            )
                        };
                        s.set_update_status(SharedString::from(status));
                    }
                    Err(err) => {
                        s.set_update_available(false);
                        s.set_update_status(SharedString::from(err));
                    }
                }
            }
        });
    });
}

pub fn check_matrix_updates_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    repo_slug: String,
) {
    let slug = repo_slug.trim().to_string();
    let slug = if slug.is_empty() {
        "YouROK/TorrServer".to_string()
    } else {
        slug
    };
    ctrl.mutate_settings(|s| {
        s.extra.insert(
            "matrix_update_repo".to_string(),
            serde_json::Value::String(slug.clone()),
        );
    });
    let current_matrix = ctrl
        .engine
        .telemetry
        .lock()
        .map(|t| t.version_label.clone())
        .unwrap_or_else(|_| "MatriX".to_string());
    if let Some(win) = weak.upgrade() {
        let s = win.global::<DiagnosticsState>();
        s.set_matrix_update_repo(SharedString::from(slug.as_str()));
        s.set_matrix_update_checking(true);
        s.set_matrix_update_status(SharedString::from("Проверка релизов MatriX на GitHub..."));
    }
    let c_bg = Arc::clone(ctrl);
    let w_bg = weak;
    ctrl.runtime.spawn(async move {
        let res = torrserver_infra::check_github_app_update(&slug, &current_matrix).await;
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_bg.upgrade() {
                let s = win.global::<DiagnosticsState>();
                s.set_matrix_update_checking(false);
                match res {
                    Ok(info) => {
                        if let Ok(mut g) = c_bg.diag.last_matrix_update_url.lock() {
                            *g = info.release_url.clone();
                        }
                        s.set_matrix_update_available(info.update_available);
                        s.set_matrix_update_url(SharedString::from(info.release_url));
                        s.set_matrix_update_notes(SharedString::from(info.notes));
                        let status = if info.update_available {
                            format!(
                                "Доступен новый релиз MatriX: {} (установлен: {})",
                                info.latest_version, info.current_version
                            )
                        } else {
                            format!(
                                "Установлен: {} (последний релиз GitHub: {})",
                                info.current_version, info.latest_version
                            )
                        };
                        s.set_matrix_update_status(SharedString::from(status));
                    }
                    Err(err) => {
                        s.set_matrix_update_available(false);
                        s.set_matrix_update_status(SharedString::from(err));
                    }
                }
            }
        });
    });
}

/// Starts the 2-second Live Profiler background ticker sampling Windows CPU/Memory/Handles/GDI/USER.
pub fn start_live_profiler_loop(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let mut profiler = ProcessProfiler::new();
        let mut tick = tokio::time::interval(Duration::from_secs(2));
        loop {
            tick.tick().await;
            let ts = Local::now().format("%H:%M:%S").to_string();
            let sample = profiler.sample(ts);
            if let Ok(mut g) = c.diag.last_profiler.lock() {
                *g = sample.clone();
            }
            let w = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w.upgrade() {
                    let ds = win.global::<DiagnosticsState>();
                    ds.set_cpu_text(SharedString::from(format!("{:.1}%", sample.cpu_percent)));
                    ds.set_ws_text(SharedString::from(format_bytes(sample.working_set_bytes)));
                    ds.set_private_text(SharedString::from(format_bytes(sample.private_bytes)));
                    ds.set_handles_text(SharedString::from(sample.handle_count.to_string()));
                    ds.set_gdi_text(SharedString::from(sample.gdi_objects.to_string()));
                    ds.set_user_text(SharedString::from(sample.user_objects.to_string()));
                    ds.set_profiler_updated_at(SharedString::from(sample.timestamp));
                }
            });
        }
    });
}

pub fn compose_markdown_snapshot(ctrl: &Arc<AppController>) -> String {
    let settings = ctrl.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let (online, version) = ctrl
        .engine
        .telemetry
        .lock()
        .map(|t| (t.online, t.version_label.clone()))
        .unwrap_or_else(|_| (false, "MatriX Idle".to_string()));
    let torrents_count = ctrl
        .engine
        .live_torrents
        .lock()
        .map(|g| g.len())
        .unwrap_or(0);
    let checks = ctrl
        .diag
        .last_checks
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let profiler = ctrl
        .diag
        .last_profiler
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let crash = inspect_crash_log(&ctrl.storage.paths.crash_log);
    let logs = ctrl.logger.recent_events();
    let os = os_summary();
    let data_dir = ctrl.storage.paths.root.display().to_string();
    let endpoint = settings.engine.effective_base_url();
    let mode_str = format!("{:?}", settings.engine.mode);
    let webdav_st = ctrl.sync_sec.webdav_status();
    let sec_st = ctrl.sync_sec.status_summary();

    build_ai_markdown_snapshot(&DiagnosticSnapshotInput {
        app_version: APP_VERSION,
        os_summary: &os,
        data_dir: &data_dir,
        read_only: ctrl.storage.read_only,
        engine_mode: &mode_str,
        engine_endpoint: &endpoint,
        engine_online: online,
        engine_version: &version,
        torrents_count,
        webdav_status: &webdav_st,
        secret_store_status: &sec_st,
        checks: &checks,
        profiler: &profiler,
        crash: &crash,
        logs: &logs,
    })
}
