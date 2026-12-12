use chrono::Local;
use std::sync::Arc;
use std::time::Duration;
use torrserver_core::{
    analyze_bottlenecks, build_ai_markdown_snapshot, format_bytes, DiagnosticSnapshotInput,
    SelfCheckItem, SelfCheckStatus,
};
use torrserver_infra::inspect_crash_log;
use torrserver_platform::{os_summary, sample_pid_memory_bytes, ProcessProfiler};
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

/// Starts the 2-second Live Profiler background ticker sampling UI + MatriX RAM, CPU, handles, and bottlenecks.
pub fn start_live_profiler_loop(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let mut profiler = ProcessProfiler::new();
        let mut tick = tokio::time::interval(Duration::from_secs(2));
        loop {
            tick.tick().await;
            let ts = Local::now().format("%H:%M:%S").to_string();
            let mut sample = profiler.sample(ts);
            if let Some(pid) = c.engine.manager.managed_pid() {
                sample.matrix_rss_bytes = tokio::task::spawn_blocking(move || sample_pid_memory_bytes(pid))
                    .await
                    .unwrap_or(0);
            }
            if let Ok(mut g) = c.diag.last_profiler.lock() {
                *g = sample.clone();
            }
            let peak_cpu = c
                .diag
                .peak_cpu
                .lock()
                .map(|mut p| {
                    if sample.cpu_percent > *p {
                        *p = sample.cpu_percent;
                    }
                    *p
                })
                .unwrap_or(sample.cpu_percent);
            let peak_ui = c
                .diag
                .peak_ui_ram
                .lock()
                .map(|mut p| {
                    if sample.working_set_bytes > *p {
                        *p = sample.working_set_bytes;
                    }
                    *p
                })
                .unwrap_or(sample.working_set_bytes);
            let peak_mx = c
                .diag
                .peak_matrix_ram
                .lock()
                .map(|mut p| {
                    if sample.matrix_rss_bytes > *p {
                        *p = sample.matrix_rss_bytes;
                    }
                    *p
                })
                .unwrap_or(sample.matrix_rss_bytes);
            let slow_ops = c.diag.snapshot_slow_ops();
            let t_cnt = c.engine.live_torrents.lock().map(|g| g.len()).unwrap_or(0);
            let report = analyze_bottlenecks(&sample, peak_cpu, peak_ui, peak_mx, &slow_ops, t_cnt);
            let details_text = report.format_multiline(&slow_ops);
            let level_i32 = report.level.as_i32();
            let summary_text = report.summary.clone();
            let slow_cnt = report.slow_ops_count as i32;
            if let Ok(mut g) = c.diag.last_bottleneck.lock() {
                *g = Some(report);
            }
            let matrix_ram_text = if sample.matrix_rss_bytes > 0 {
                format_bytes(sample.matrix_rss_bytes)
            } else {
                "Внешний / выкл".to_string()
            };
            let w = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w.upgrade() {
                    let ds = win.global::<DiagnosticsState>();
                    ds.set_cpu_text(SharedString::from(format!("{:.1}%", sample.cpu_percent)));
                    ds.set_ws_text(SharedString::from(format_bytes(sample.working_set_bytes)));
                    ds.set_private_text(SharedString::from(format_bytes(sample.private_bytes)));
                    ds.set_matrix_ram_text(SharedString::from(matrix_ram_text));
                    ds.set_handles_text(SharedString::from(sample.handle_count.to_string()));
                    ds.set_gdi_text(SharedString::from(sample.gdi_objects.to_string()));
                    ds.set_user_text(SharedString::from(sample.user_objects.to_string()));
                    ds.set_profiler_updated_at(SharedString::from(sample.timestamp));
                    ds.set_bottleneck_level(level_i32);
                    ds.set_bottleneck_summary(SharedString::from(summary_text));
                    ds.set_bottleneck_details(SharedString::from(details_text));
                    ds.set_slow_ops_count(slow_cnt);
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
    let slow_ops = ctrl.diag.snapshot_slow_ops();
    let bottleneck = ctrl
        .diag
        .last_bottleneck
        .lock()
        .ok()
        .and_then(|g| g.clone());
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
        slow_ops: &slow_ops,
        bottleneck: bottleneck.as_ref(),
        crash: &crash,
        logs: &logs,
    })
}
