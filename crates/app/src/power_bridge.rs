use chrono::Utc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use torrserver_core::{
    format_power_remaining, power_minutes_from_index, DownloadStatus, PowerAction, PowerTrigger,
    POWER_COUNTDOWN_WARNING_SECS,
};
use torrserver_platform::{
    execute_power_action, supports_os_power_actions, AudioPlaybackState,
};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, PowerState};

use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

#[derive(Debug, Clone, Default)]
struct PowerRuntimeState {
    trigger: PowerTrigger,
    action: PowerAction,
    minutes_index: i32,
    countdown_deadline_ts: Option<i64>,
    warning_deadline_ts: Option<i64>,
    saw_active_downloads: bool,
    saw_active_media: bool,
}

pub struct PowerContext {
    state: Mutex<PowerRuntimeState>,
}

impl Default for PowerContext {
    fn default() -> Self {
        Self {
            state: Mutex::new(PowerRuntimeState {
                minutes_index: 1, // 30 min default
                ..Default::default()
            }),
        }
    }
}

impl PowerContext {
    pub fn cancel_all(&self) {
        if let Ok(mut g) = self.state.lock() {
            g.trigger = PowerTrigger::Off;
            g.countdown_deadline_ts = None;
            g.warning_deadline_ts = None;
            g.saw_active_downloads = false;
            g.saw_active_media = false;
        }
    }

    pub fn arm_after_downloads_sleep_now(&self) {
        if let Ok(mut g) = self.state.lock() {
            g.trigger = PowerTrigger::AfterDownloads;
            g.action = if supports_os_power_actions() {
                PowerAction::Sleep
            } else {
                PowerAction::StopAndPause
            };
            g.countdown_deadline_ts = None;
            g.saw_active_downloads = false;
            g.warning_deadline_ts = Some(Utc::now().timestamp() + POWER_COUNTDOWN_WARNING_SECS as i64);
        }
    }
}

pub fn sync_power_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let snap = ctrl.power.state.lock().map(|g| g.clone()).unwrap_or_default();
    let now = Utc::now().timestamp();
    let supports_os = supports_os_power_actions();
    let ps = ui.global::<PowerState>();
    ps.set_supports_os_power(supports_os);
    ps.set_trigger_index(snap.trigger.as_index());
    let eff_action = if supports_os {
        snap.action
    } else {
        PowerAction::StopAndPause
    };
    ps.set_action_index(eff_action.as_index());
    ps.set_minutes_index(snap.minutes_index);
    ps.set_active(snap.trigger != PowerTrigger::Off || snap.warning_deadline_ts.is_some());
    ps.set_after_downloads_enabled(snap.trigger == PowerTrigger::AfterDownloads);

    let status_label = if let Some(warn_end) = snap.warning_deadline_ts {
        let rem = (warn_end - now).max(0) as u64;
        format!("{} через {}с", eff_action.short_icon_label(), rem)
    } else {
        match snap.trigger {
            PowerTrigger::Off => String::new(),
            PowerTrigger::Countdown => {
                let rem = snap
                    .countdown_deadline_ts
                    .map(|end| (end - now).max(0) as u64)
                    .unwrap_or(0);
                format!(
                    "{} {}",
                    eff_action.short_icon_label(),
                    format_power_remaining(rem)
                )
            }
            PowerTrigger::AfterDownloads => {
                format!("{} ↓", eff_action.short_icon_label())
            }
            PowerTrigger::AfterMedia => {
                format!("{} ♪", eff_action.short_icon_label())
            }
        }
    };
    ps.set_status_label(SharedString::from(status_label));

    if let Some(warn_end) = snap.warning_deadline_ts {
        let rem = (warn_end - now).max(0) as i32;
        ps.set_countdown_open(true);
        ps.set_countdown_secs(rem);
        ps.set_countdown_title(SharedString::from("Автовыключение по таймеру"));
        ps.set_countdown_action_label(SharedString::from(eff_action.label_ru()));
    } else {
        ps.set_countdown_open(false);
    }
}

pub fn sync_power_ui_async(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            sync_power_ui(&c, &win);
        }
    });
}

fn execute_configured_power_action(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    action: PowerAction,
) {
    ctrl.power.cancel_all();
    ctrl.music.player.pause();
    crate::music_wave::stop_tv_playback_async(ctrl);
    crate::downloads_series::handle_pause_all_downloads(ctrl, weak.clone());
    let _ = ctrl.db.checkpoint_truncate();
    sync_power_ui_async(ctrl, weak);

    let eff_action = if supports_os_power_actions() {
        action
    } else {
        PowerAction::StopAndPause
    };

    if eff_action == PowerAction::StopAndPause {
        show_toast(
            &ctrl.runtime,
            weak,
            "Таймер сработал: плеер и загрузки поставлены на паузу.",
        );
        return;
    }

    ctrl.logger.info(format!(
        "Power timer executing OS action: {}",
        eff_action.label_ru()
    ));
    let c_err = Arc::clone(ctrl);
    let w_err = weak.clone();
    std::thread::spawn(move || {
        if let Err(err) = execute_power_action(eff_action) {
            c_err.logger.warn(format!("Power action failed: {err}"));
            show_toast(&c_err.runtime, &w_err, err);
        }
    });
}

pub fn start_power_timer_loop(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let mut tick_count: u64 = 0;
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            tick_count = tick_count.wrapping_add(1);
            if tick_count % 15 == 0 {
                let idle_min = c
                    .settings
                    .lock()
                    .map(|s| s.amnezia.tor.idle_sleep_minutes)
                    .unwrap_or(15);
                if c.vpn.manager.sleep_tor_if_idle(idle_min) {
                    c.logger
                        .info(format!("Embedded Tor put to sleep after {idle_min}m idle"));
                    let c_tor = Arc::clone(&c);
                    let w_tor = weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = w_tor.upgrade() {
                            crate::vpn_bridge::sync_vpn_ui(&c_tor, &win);
                        }
                    });
                }
            }
            let now = Utc::now().timestamp();
            let mut should_sync = false;
            let mut fire_action: Option<PowerAction> = None;
            let mut triggered_warning: Option<PowerAction> = None;

            let dl_downloading = c
                .downloads
                .records
                .lock()
                .map(|list| {
                    list.iter().any(|r| {
                        matches!(
                            r.status,
                            DownloadStatus::Downloading | DownloadStatus::Queued
                        )
                    })
                })
                .unwrap_or(false);

            let media_playing = c.music.player.snapshot().state == AudioPlaybackState::Playing
                || c.music.tv_cast_enabled.load(std::sync::atomic::Ordering::SeqCst);

            if let Ok(mut g) = c.power.state.lock() {
                if let Some(warn_end) = g.warning_deadline_ts {
                    should_sync = true;
                    if now >= warn_end {
                        fire_action = Some(g.action);
                        g.warning_deadline_ts = None;
                        g.trigger = PowerTrigger::Off;
                        g.countdown_deadline_ts = None;
                    }
                } else {
                    match g.trigger {
                        PowerTrigger::Off => {}
                        PowerTrigger::Countdown => {
                            should_sync = true;
                            if let Some(end) = g.countdown_deadline_ts {
                                if now >= end {
                                    g.warning_deadline_ts =
                                        Some(now + POWER_COUNTDOWN_WARNING_SECS as i64);
                                    triggered_warning = Some(g.action);
                                }
                            }
                        }
                        PowerTrigger::AfterDownloads => {
                            if dl_downloading {
                                g.saw_active_downloads = true;
                            } else if g.saw_active_downloads {
                                g.saw_active_downloads = false;
                                g.warning_deadline_ts =
                                    Some(now + POWER_COUNTDOWN_WARNING_SECS as i64);
                                triggered_warning = Some(g.action);
                                should_sync = true;
                            }
                        }
                        PowerTrigger::AfterMedia => {
                            if media_playing {
                                g.saw_active_media = true;
                            } else if g.saw_active_media {
                                g.saw_active_media = false;
                                g.warning_deadline_ts =
                                    Some(now + POWER_COUNTDOWN_WARNING_SECS as i64);
                                triggered_warning = Some(g.action);
                                should_sync = true;
                            }
                        }
                    }
                }
            }

            if let Some(act) = triggered_warning {
                let eff = if supports_os_power_actions() {
                    act
                } else {
                    PowerAction::StopAndPause
                };
                let msg = format!(
                    "Через 60 сек выполнится: {} (можно отменить)",
                    eff.label_ru()
                );
                crate::diagnostics_autofix::notify_os_if_enabled(&c, "AsrX • Таймер сна", &msg);
                show_toast(&c.runtime, &weak, msg);
            }
            if should_sync {
                sync_power_ui_async(&c, &weak);
            }
            if let Some(act) = fire_action {
                execute_configured_power_action(&c, &weak, act);
            }
        }
    });
}

pub fn wire_power_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    sync_power_ui(ctrl, ui);
    let ps = ui.global::<PowerState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_open_modal(move || {
            if let Some(win) = w.upgrade() {
                sync_power_ui(&c, &win);
                win.global::<PowerState>().set_modal_open(true);
            }
        });
    }
    {
        let w = ui.as_weak();
        ps.on_close_modal(move || {
            if let Some(win) = w.upgrade() {
                win.global::<PowerState>().set_modal_open(false);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_set_trigger(move |idx| {
            if let Ok(mut g) = c.power.state.lock() {
                g.trigger = PowerTrigger::from_index(idx);
            }
            if let Some(win) = w.upgrade() {
                win.global::<PowerState>().set_trigger_index(idx);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_set_action(move |idx| {
            let eff = if supports_os_power_actions() {
                PowerAction::from_index(idx)
            } else {
                PowerAction::StopAndPause
            };
            if let Ok(mut g) = c.power.state.lock() {
                g.action = eff;
            }
            if let Some(win) = w.upgrade() {
                win.global::<PowerState>().set_action_index(eff.as_index());
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_set_minutes(move |idx| {
            if let Ok(mut g) = c.power.state.lock() {
                g.minutes_index = idx.clamp(0, 5);
            }
            if let Some(win) = w.upgrade() {
                win.global::<PowerState>()
                    .set_minutes_index(idx.clamp(0, 5));
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_toggle_after_downloads(move || {
            let mut enabled_now = false;
            if let Ok(mut g) = c.power.state.lock() {
                if g.trigger == PowerTrigger::AfterDownloads {
                    g.trigger = PowerTrigger::Off;
                    g.saw_active_downloads = false;
                    g.warning_deadline_ts = None;
                } else {
                    g.trigger = PowerTrigger::AfterDownloads;
                    g.countdown_deadline_ts = None;
                    g.warning_deadline_ts = None;
                    g.saw_active_downloads = false;
                    if g.action == PowerAction::StopAndPause && supports_os_power_actions() {
                        g.action = PowerAction::Sleep;
                    }
                    enabled_now = true;
                }
            }
            if let Some(win) = w.upgrade() {
                sync_power_ui(&c, &win);
            }
            show_toast(
                &c.runtime,
                &w,
                if enabled_now {
                    "После завершения всех загрузок появится окно (60с) перед действием питания"
                } else {
                    "Автодействие после загрузок отключено"
                },
            );
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_apply_timer(move || {
            let now = Utc::now().timestamp();
            let toast = if let Ok(mut g) = c.power.state.lock() {
                g.warning_deadline_ts = None;
                g.saw_active_downloads = false;
                g.saw_active_media = false;
                match g.trigger {
                    PowerTrigger::Off => {
                        g.countdown_deadline_ts = None;
                        "Таймер питания выключен".to_string()
                    }
                    PowerTrigger::Countdown => {
                        let mins = power_minutes_from_index(g.minutes_index);
                        g.countdown_deadline_ts = Some(now + (mins * 60) as i64);
                        format!("Таймер запущен: {} через {mins} мин", g.action.label_ru())
                    }
                    PowerTrigger::AfterDownloads => {
                        g.countdown_deadline_ts = None;
                        format!("После завершения загрузок: {}", g.action.label_ru())
                    }
                    PowerTrigger::AfterMedia => {
                        g.countdown_deadline_ts = None;
                        format!("После окончания медиа: {}", g.action.label_ru())
                    }
                }
            } else {
                String::new()
            };
            if let Some(win) = w.upgrade() {
                win.global::<PowerState>().set_modal_open(false);
                sync_power_ui(&c, &win);
            }
            if !toast.is_empty() {
                show_toast(&c.runtime, &w, toast);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_cancel_all(move || {
            c.power.cancel_all();
            if let Some(win) = w.upgrade() {
                win.global::<PowerState>().set_modal_open(false);
                win.global::<PowerState>().set_countdown_open(false);
                sync_power_ui(&c, &win);
            }
            show_toast(&c.runtime, &w, "Таймер питания отменён");
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ps.on_confirm_now(move || {
            let act = c.power.state.lock().map(|g| g.action).unwrap_or_default();
            if let Some(win) = w.upgrade() {
                win.global::<PowerState>().set_countdown_open(false);
                win.global::<PowerState>().set_modal_open(false);
            }
            execute_configured_power_action(&c, &w, act);
        });
    }
}
