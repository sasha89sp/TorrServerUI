use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use torrserver_core::{format_bytes, format_speed};
use torrserver_infra::{
    detect_network_endpoints, download_matrix_binary_with_proxy, fetch_matrix_releases_with_proxy,
    install_local_binary, latest_direct_release, MatriXRelease,
};
use torrserver_platform::{discover_video_players, pick_executable_file};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, MiniConsoleState};

use crate::stage8_helpers::show_toast;
use crate::ui_sync::{push_engine_settings_to_ui, push_logs_to_ui, push_players_to_ui};
use crate::viewmodel::AppController;

fn resolve_optional_vpn_proxy(ctrl: &AppController) -> Option<String> {
    let vpn_cfg = ctrl.settings.lock().map(|s| s.amnezia.clone()).ok()?;
    let configs = ctrl.vpn.snapshot_configs();
    ctrl.vpn.manager.browser_proxy_url(&vpn_cfg, &configs)
}

pub(crate) fn apply_releases_to_ui(
    ctrl: &AppController,
    weak: &slint::Weak<MainWindow>,
    releases: Vec<MatriXRelease>,
) -> String {
    let latest_tag = releases.first().map(|r| r.tag.clone()).unwrap_or_default();
    let tags: Vec<SharedString> = releases
        .iter()
        .take(6)
        .map(|r| SharedString::from(r.tag.as_str()))
        .collect();
    if let Ok(mut guard) = ctrl.engine.releases.lock() {
        *guard = releases;
    }
    let cur_ver = ctrl
        .engine
        .telemetry
        .lock()
        .map(|t| t.version_label.clone())
        .unwrap_or_default();
    let badge = if !latest_tag.is_empty() && !cur_ver.contains(&latest_tag) {
        format!("Доступна {latest_tag}")
    } else {
        String::new()
    };
    let latest_ui = latest_tag.clone();
    let weak_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = weak_ui.upgrade() {
            win.set_matrix_releases(ModelRc::new(VecModel::from(tags)));
            win.set_matrix_latest_tag(SharedString::from(latest_ui));
            if !badge.is_empty() {
                win.global::<MiniConsoleState>()
                    .set_matrix_update_badge(SharedString::from(badge));
            }
        }
    });
    latest_tag
}

pub fn refresh_matrix_releases_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    set_engine_status(&weak, "Запрос списка версий MatriX с GitHub...");
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let proxy = resolve_optional_vpn_proxy(&ctrl_cl);
        match fetch_matrix_releases_with_proxy(proxy.as_deref()).await {
            Ok(releases) => {
                let count = releases.len();
                let latest = apply_releases_to_ui(&ctrl_cl, &weak, releases);
                let msg = format!("Список обновлён: последняя {latest} (найдено {count}).");
                ctrl_cl.logger.info(msg.clone());
                set_engine_status(&weak, msg.clone());
                show_toast(&ctrl_cl.runtime, &weak, msg);
            }
            Err(err) => {
                let msg = format!(
                    "Не удалось получить список с GitHub ({err}). Для скачивания последней версии выберите «Последняя (auto)»."
                );
                ctrl_cl.logger.warn(msg.clone());
                set_engine_status(&weak, msg);
            }
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub fn download_matrix_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    if ctrl.storage.read_only {
        set_engine_status(&weak, "Режим только чтения: невозможно скачать MatriX.");
        return;
    }
    if ctrl
        .engine
        .downloading_matrix
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        set_engine_status(&weak, "Скачивание MatriX уже выполняется...");
        return;
    }

    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        set_download_progress(&weak, true, 0.0, "", "Подготовка к загрузке MatriX...");

        let selected_tag = ctrl_cl
            .settings
            .lock()
            .map(|s| s.engine.selected_release.clone())
            .unwrap_or_else(|_| "auto".to_string());
        let proxy = resolve_optional_vpn_proxy(&ctrl_cl);

        // When `auto` is selected, resolve the true latest release from GitHub API first,
        // or fall back to GitHub's permanent `releases/latest/download` redirect.
        let rel = if selected_tag == "auto" {
            set_download_progress(&weak, true, 0.0, "", "Поиск последней версии MatriX на GitHub...");
            match fetch_matrix_releases_with_proxy(proxy.as_deref()).await {
                Ok(live) if !live.is_empty() => {
                    let chosen = live[0].clone();
                    apply_releases_to_ui(&ctrl_cl, &weak, live);
                    chosen
                }
                _ => latest_direct_release(),
            }
        } else {
            let cached = ctrl_cl
                .engine
                .releases
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            cached
                .into_iter()
                .find(|r| r.tag == selected_tag)
                .unwrap_or_else(latest_direct_release)
        };

        let tag_label = if rel.tag == "latest" {
            "последней версии MatriX".to_string()
        } else {
            rel.tag.clone()
        };
        set_download_progress(&weak, true, 0.0, "0 B/s", format!("Скачивание {tag_label}..."));
        ctrl_cl.engine.manager.stop_managed_process();

        let dest = ctrl_cl.engine.manager.default_binary_path();
        let weak_prog = weak.clone();
        let label_prog = tag_label.clone();
        let mut last_emit = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .unwrap_or_else(Instant::now);

        let res = download_matrix_binary_with_proxy(
            &rel,
            &dest,
            proxy.as_deref(),
            |done, total, speed_bps| {
                let finished = total.map(|t| done >= t && t > 0).unwrap_or(false);
                if !finished && last_emit.elapsed() < Duration::from_millis(150) {
                    return;
                }
                last_emit = Instant::now();
                let (progress, speed_line) = match total {
                    Some(t) if t > 0 => {
                        let pct = (done.saturating_mul(100) / t).min(100);
                        let frac = (done as f32 / t as f32).clamp(0.0, 1.0);
                        (
                            frac,
                            format!(
                                "{}  •  {} / {} ({pct}%)",
                                format_speed(speed_bps),
                                format_bytes(done),
                                format_bytes(t),
                            ),
                        )
                    }
                    _ => (
                        0.0,
                        format!("{}  •  {}", format_speed(speed_bps), format_bytes(done)),
                    ),
                };
                set_download_progress(
                    &weak_prog,
                    true,
                    progress,
                    speed_line,
                    format!("Скачивание {label_prog}..."),
                );
            },
        )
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
                    Ok(()) => {
                        let cl = ctrl_cl.engine.build_client(&eng);
                        for _ in 0..8 {
                            tokio::time::sleep(Duration::from_millis(350)).await;
                            if cl.probe_echo().await.health == torrserver_core::EngineHealth::Online {
                                let _ = cl.push_settings(&eng).await;
                                break;
                            }
                        }
                        format!("Установлен {} ({}) и запущен.", rel.tag, format_bytes(bytes))
                    }
                    Err(e) => format!("Установлен {}, запуск с предупреждением: {e}", rel.tag),
                };
                set_download_progress(&weak, false, 1.0, "", start_msg.clone());
                show_toast(&ctrl_cl.runtime, &weak, start_msg);
            }
            Err(err) => {
                ctrl_cl.logger.error(format!("MatriX download failed: {err}"));
                let msg = format!("Ошибка загрузки MatriX: {err}");
                set_download_progress(&weak, false, 0.0, "", msg.clone());
                show_toast(&ctrl_cl.runtime, &weak, "Не удалось скачать MatriX");
            }
        }
        ctrl_cl.engine.downloading_matrix.store(false, Ordering::SeqCst);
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
            let portable =
                torrserver_platform::to_portable_path(&ctrl_cl.storage.paths.app_root(), &picked);
            ctrl_cl.mutate_settings(|s| {
                s.engine.custom_binary_path = portable;
            });
            Ok(0)
        } else {
            install_local_binary(&picked, &dest)
        };
        match outcome {
            Ok(_) => {
                let eng = ctrl_cl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
                let _ = ctrl_cl.engine.manager.restart_local(&eng);
                ctrl_cl.logger.info(format!("Installed local TorrServer binary: {}", picked.display()));
                set_engine_status(&weak, format!("Установлен локальный файл: {}", picked.display()));
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("Invalid TorrServer binary: {err}"));
                set_engine_status(&weak, format!("Некорректный .exe: {err}"));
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
        let eng = ctrl_cl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
        let mgr = ctrl_cl.engine.manager.clone();
        let eng_restart = eng.clone();
        let restart_res = tokio::task::spawn_blocking(move || mgr.restart_local(&eng_restart))
            .await
            .unwrap_or_else(|e| Err(format!("Restart task error: {e}")));

        match restart_res {
            Ok(()) => {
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
                    if let Err(err) = client.push_settings(&eng).await {
                        ctrl_cl.logger.warn(format!("Post-restart /settings sync: {err}"));
                    }
                    if eng.low_memory_mode {
                        format!(
                            "TorrServer MatriX перезапущен (GOGC=50, лимит {} МБ).",
                            eng.go_memory_limit_mb()
                        )
                    } else {
                        "TorrServer MatriX перезапущен (/echo OK).".to_string()
                    }
                } else {
                    "TorrServer перезапущен (ожидание /echo...).".to_string()
                };
                ctrl_cl.logger.info(msg.clone());
                set_engine_status(&weak, msg.clone());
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
        let eng = ctrl_cl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
        let client = ctrl_cl.engine.build_client(&eng);
        match client.push_settings(&eng).await {
            Ok(()) => {
                ctrl_cl.logger.info("Pushed engine parameters to TorrServer /settings");
                set_engine_status(&weak, "Параметры применены в TorrServer.");
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("Push /settings failed: {err}"));
                set_engine_status(&weak, format!("Ошибка отправки настроек: {err}"));
            }
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub fn sync_engine_settings_bg(ctrl: &Arc<AppController>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let eng = ctrl_cl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
        let client = ctrl_cl.engine.build_client(&eng);
        match client.push_settings(&eng).await {
            Ok(()) => ctrl_cl.logger.info(format!(
                "Auto-synced MatriX /settings (CacheSize={} MB)",
                eng.cache_size_mb
            )),
            Err(err) => ctrl_cl
                .logger
                .warn(format!("Auto-sync MatriX /settings failed: {err}")),
        }
    });
}

pub fn pull_engine_settings_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let eng = ctrl_cl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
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
                        win.set_engine_download_status(SharedString::from("Настройки загружены из TorrServer."));
                    }
                });
            }
            Err(err) => {
                ctrl_cl.logger.warn(format!("Pull /settings failed: {err}"));
                set_engine_status(&weak, format!("Ошибка чтения настроек: {err}"));
            }
        }
        push_recent_logs(&ctrl_cl, &weak);
    });
}

pub fn rescan_players_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let found = discover_video_players();
        ctrl_cl.logger.info(format!("Auto-discovered {} video player(s)", found.len()));
        if let Ok(mut guard) = ctrl_cl.engine.players.lock() {
            *guard = found.clone();
        }
        let settings = ctrl_cl.settings.lock().map(|s| s.clone()).unwrap_or_default();
        let logs = ctrl_cl.logger.recent_events();
        let weak_sc = weak.clone();
        let ctrl_sc = Arc::clone(&ctrl_cl);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                push_players_to_ui(&win, &found, &settings);
                push_logs_to_ui(&win, &logs);
            }
        });
        crate::diagnostics_tasks::run_self_check_action(&ctrl_sc, weak_sc);
    });
}

pub fn refresh_endpoints_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let ctrl_cl = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let settings = ctrl_cl.settings.lock().map(|s| s.clone()).unwrap_or_default();
        let endpoints = detect_network_endpoints(settings.engine.port);
        crate::lan_bridge_app::sync_lan_bridge_state(&ctrl_cl);
        let c_ui = Arc::clone(&ctrl_cl);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                push_engine_settings_to_ui(&win, &settings, &endpoints);
                crate::downloads_bridge::sync_downloads_ui(&c_ui, &win);
            }
        });
    });
}

fn set_download_progress(
    weak: &slint::Weak<MainWindow>,
    downloading: bool,
    progress: f32,
    speed: impl Into<String>,
    status: impl Into<String>,
) {
    let speed_s = speed.into();
    let status_s = status.into();
    let weak_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = weak_ui.upgrade() {
            win.set_engine_downloading(downloading);
            win.set_engine_download_progress(progress);
            win.set_engine_download_speed(SharedString::from(speed_s));
            win.set_engine_download_status(SharedString::from(status_s));
        }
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

pub fn toggle_engine_low_memory_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let next = ctrl.mutate_settings(|s| s.engine.low_memory_mode = !s.engine.low_memory_mode);
    let limit_mb = next.engine.go_memory_limit_mb();
    if let Some(win) = weak.upgrade() {
        let mc = win.global::<MiniConsoleState>();
        mc.set_engine_low_memory(next.engine.low_memory_mode);
        mc.set_engine_mem_limit_hint(SharedString::from(format!("{limit_mb} МБ")));
    }
    let msg = if next.engine.low_memory_mode {
        format!("Экономия ОЗУ MatriX включена (GOGC=50, лимит {limit_mb} МБ). Перезапустите движок.")
    } else {
        "Экономия ОЗУ MatriX выключена. Перезапустите движок для применения.".to_string()
    };
    show_toast(&ctrl.runtime, &weak, msg);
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
