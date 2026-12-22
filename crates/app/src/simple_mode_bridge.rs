use std::sync::Arc;
use torrserver_platform::{discover_video_players, open_url_in_browser, DetectedPlayer};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, PlatformCapsState};

use crate::stage8_helpers::show_toast;
use crate::ui_sync::push_players_to_ui;
use crate::viewmodel::AppController;

pub fn sync_simple_mode_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let (simple, custom_exe) = ctrl
        .settings
        .lock()
        .map(|s| (s.simple_mode, s.player.custom_exe_path.trim().to_string()))
        .unwrap_or((cfg!(target_os = "macos"), String::new()));

    let players_empty = ctrl
        .engine
        .players
        .lock()
        .map(|g| g.is_empty())
        .unwrap_or(true);

    let p = ui.global::<PlatformCapsState>();
    p.set_simple_mode(simple);
    p.set_macos_player_missing(
        cfg!(target_os = "macos") && players_empty && custom_exe.is_empty(),
    );

    if simple && matches!(ui.get_active_tab(), 3..=5) {
        ui.set_active_tab(0);
    }
}

pub fn sync_players_after_scan(
    ctrl: &Arc<AppController>,
    ui: &MainWindow,
    found: &[DetectedPlayer],
) {
    let mut settings = ctrl.settings.lock().map(|s| s.clone()).unwrap_or_default();
    if cfg!(target_os = "macos")
        && settings.player.selected_player.trim().is_empty()
        && settings.player.custom_exe_path.trim().is_empty()
        && !found.is_empty()
    {
        if let Some(best) = pick_preferred_macos_player(found) {
            let best_id = best.id.clone();
            settings = ctrl.mutate_settings(|s| s.player.selected_player = best_id);
        }
    }
    push_players_to_ui(ui, found, &settings);

    let custom_empty = settings.player.custom_exe_path.trim().is_empty();
    let p = ui.global::<PlatformCapsState>();
    p.set_macos_player_missing(cfg!(target_os = "macos") && found.is_empty() && custom_empty);
}

pub fn pick_preferred_macos_player(found: &[DetectedPlayer]) -> Option<&DetectedPlayer> {
    for preferred in ["iina", "vlc", "mpv"] {
        if let Some(p) = found.iter().find(|p| p.id == preferred) {
            return Some(p);
        }
    }
    found.first()
}

pub fn wire_simple_mode_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let p = ui.global::<PlatformCapsState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_toggle_simple_mode(move || {
            let next = c.mutate_settings(|s| {
                s.simple_mode = !s.simple_mode;
            });
            if let Some(win) = w.upgrade() {
                sync_simple_mode_ui(&c, &win);
                crate::search_bridge::push_search_results_to_ui(&c, &win);
            }
            crate::icon_bridge::notify_lite_mode(next.simple_mode, &w);
            let msg = if next.simple_mode {
                "Включён Режим Лайт"
            } else {
                "Включён полный режим (все настройки)"
            };
            show_toast(&c.runtime, &w, msg);
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_open_iina_download(move || {
            let logger = c.logger.clone();
            let runtime = c.runtime.clone();
            let weak_ui = w.clone();
            c.runtime.spawn_blocking(move || {
                if let Err(err) = open_url_in_browser("https://iina.io/") {
                    logger.warn(format!("Failed to open iina.io: {err}"));
                    show_toast(&runtime, &weak_ui, format!("Не удалось открыть iina.io: {err}"));
                }
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_rescan_macos_players(move || {
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let found = discover_video_players();
                if let Ok(mut guard) = c_bg.engine.players.lock() {
                    *guard = found.clone();
                }
                let msg = if let Some(first) = pick_preferred_macos_player(&found) {
                    format!("Найден плеер {} — можно смотреть!", first.name)
                } else {
                    "Плеер (IINA / VLC) пока не найден в «Программах»".to_string()
                };
                let has_any = !found.is_empty();
                let c_ui = Arc::clone(&c_bg);
                let w_toast = w_bg.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        sync_players_after_scan(&c_ui, &win, &found);
                        if has_any {
                            win.global::<PlatformCapsState>()
                                .set_player_prompt_open(false);
                        }
                    }
                    show_toast(&c_ui.runtime, &w_toast, msg);
                });
            });
        });
    }

    {
        let w = ui.as_weak();
        p.on_dismiss_player_prompt(move || {
            if let Some(win) = w.upgrade() {
                win.global::<PlatformCapsState>()
                    .set_player_prompt_open(false);
            }
        });
    }
}

pub fn maybe_prompt_macos_player(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    title: &str,
) -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    let has_custom = ctrl
        .settings
        .lock()
        .map(|s| !s.player.custom_exe_path.trim().is_empty())
        .unwrap_or(false);
    let has_detected = ctrl
        .engine
        .players
        .lock()
        .map(|g| g.iter().any(|p| p.exe_path.is_file()))
        .unwrap_or(false);
    if has_custom || has_detected {
        return false;
    }
    let reason = format!("Фильм: {title}");
    let weak_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = weak_ui.upgrade() {
            let p = win.global::<PlatformCapsState>();
            p.set_macos_player_missing(true);
            p.set_player_prompt_reason(SharedString::from(reason));
            p.set_player_prompt_open(true);
        }
    });
    true
}

pub fn auto_download_matrix_on_first_run(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
) {
    ctrl.logger.info(
        "First run without local TorrServer binary: starting automatic MatriX download",
    );
    show_toast(
        &ctrl.runtime,
        weak,
        "Первый запуск: скачиваем движок TorrServer…",
    );
    crate::engine_actions::download_matrix_action(ctrl, weak.clone());
}
