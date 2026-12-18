use std::sync::Arc;
use std::time::Duration;
use torrserver_core::{MobileStatusBarPos, StringsBundle};
use torrserver_platform::{is_android_foreground_service_active, PlatformCapabilities};
use torrserver_ui::slint::{self, ComponentHandle, Model, SharedString};
use torrserver_ui::{
    MainWindow, MiniConsoleState, MobileUiState, PlatformCapsState, PlaylistsState, Strings, Theme,
};

use crate::viewmodel::AppController;

pub fn apply_platform_capabilities(ui: &MainWindow) {
    apply_platform_capabilities_for_mode(ui, 0);
}

pub fn apply_platform_capabilities_for_mode(ui: &MainWindow, preview_mode: i32) {
    let real_caps = PlatformCapabilities::current();
    let mode = if real_caps.is_android {
        0
    } else {
        preview_mode.clamp(0, 2)
    };
    let caps = if mode > 0 {
        PlatformCapabilities::android_preview()
    } else {
        real_caps.clone()
    };
    let p = ui.global::<PlatformCapsState>();
    p.set_can_preview_device(!real_caps.is_android);
    p.set_preview_mode(mode);
    p.set_os_id(SharedString::from(caps.os_id));
    p.set_os_label(SharedString::from(caps.os_label));
    p.set_short_label(SharedString::from(caps.short_label));
    p.set_is_windows(caps.is_windows);
    p.set_is_macos(caps.is_macos);
    p.set_is_android(caps.is_android);
    p.set_supports_tray(caps.supports_tray);
    p.set_supports_win_autostart(caps.supports_win_autostart);
    p.set_supports_simple_autostart(caps.supports_simple_autostart);
    p.set_supports_high_priority(caps.supports_high_priority);
    p.set_supports_workspace(caps.supports_workspace);
    p.set_supports_win_metrics(caps.supports_win_metrics);
    p.set_supports_custom_player_exe(caps.supports_custom_player_exe);
    p.set_supports_aria2(caps.supports_aria2);
    p.set_supports_finder_reveal(caps.supports_finder_reveal);
    p.set_supports_builtin_browser(caps.supports_builtin_browser);
    p.set_native_secret_label(SharedString::from(caps.native_secret_label));
    p.set_shortcut_modifier(SharedString::from(caps.shortcut_modifier));
    p.set_android_fg_active(if mode > 0 {
        true
    } else {
        is_android_foreground_service_active()
    });
    if mode > 0 && ui.get_active_tab() == 4 {
        ui.set_active_tab(0);
    }

    ui.global::<Theme>().set_is_macos(caps.is_macos);
    ui.global::<Strings>()
        .set_security_dpapi(SharedString::from(caps.native_secret_label));
}

pub fn apply_stage8_strings(ui: &MainWindow, b: &StringsBundle) {
    let s = ui.global::<Strings>();
    s.set_nav_downloads(SharedString::from(b.nav_downloads));
    s.set_mobile_downloads(SharedString::from(b.mobile_downloads));
    s.set_btn_save_offline(SharedString::from(b.btn_save_offline));
    s.set_btn_on_disk(SharedString::from(b.btn_on_disk));
    s.set_btn_continue_prefix(SharedString::from(b.btn_continue_prefix));
    s.set_btn_remove_from_playlist(SharedString::from(b.btn_remove_from_playlist));
    s.set_btn_delete_everywhere(SharedString::from(b.btn_delete_everywhere));
    s.set_downloads_title(SharedString::from(b.downloads_title));
    s.set_downloads_empty_title(SharedString::from(b.downloads_empty_title));
    s.set_downloads_empty_hint(SharedString::from(b.downloads_empty_hint));
    s.set_downloads_free_space(SharedString::from(b.downloads_free_space));
    s.set_downloads_wake_lock(SharedString::from(b.downloads_wake_lock));
    s.set_downloads_open_local(SharedString::from(b.downloads_open_local));
    s.set_downloads_reveal_folder(SharedString::from(b.downloads_reveal_folder));
    s.set_vpn_title(SharedString::from(b.vpn_title));
    s.set_vpn_mode_off(SharedString::from(b.vpn_mode_off));
    s.set_vpn_mode_auto(SharedString::from(b.vpn_mode_auto));
    s.set_vpn_mode_always(SharedString::from(b.vpn_mode_always));
    s.set_vpn_fallback_direct(SharedString::from(b.vpn_fallback_direct));
    s.set_vpn_import_conf(SharedString::from(b.vpn_import_conf));
    s.set_vpn_import_clip(SharedString::from(b.vpn_import_clip));
    s.set_storage_manager_title(SharedString::from(b.storage_manager_title));
    s.set_storage_clear_posters(SharedString::from(b.storage_clear_posters));
    s.set_storage_clear_watched(SharedString::from(b.storage_clear_watched));
    s.set_playlist_new_btn(SharedString::from(b.playlist_new_btn));
    s.set_playlist_export_btn(SharedString::from(b.playlist_export_btn));
    s.set_playlist_hide_others(SharedString::from(b.playlist_hide_others));

    // Keep OS-appropriate native SecretStore label (DPAPI / Keychain / Keystore).
    let caps = PlatformCapabilities::current();
    s.set_security_dpapi(SharedString::from(caps.native_secret_label));
}

pub fn show_toast(
    runtime: &tokio::runtime::Handle,
    weak: &slint::Weak<MainWindow>,
    msg: impl Into<String>,
) {
    let text = msg.into();
    let w_set = weak.clone();
    let expected = text.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_set.upgrade() {
            win.global::<MiniConsoleState>()
                .set_toast_message(SharedString::from(text));
        }
    });

    let w_clear = weak.clone();
    runtime.spawn(async move {
        tokio::time::sleep(Duration::from_millis(3500)).await;
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_clear.upgrade() {
                let mc = win.global::<MiniConsoleState>();
                if mc.get_toast_message().as_str() == expected.as_str() {
                    mc.set_toast_message(SharedString::from(""));
                }
            }
        });
    });
}

pub fn extract_lan_short(lan_url: Option<&str>, local_url: &str) -> String {
    let raw = lan_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(local_url);
    raw.trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_end_matches('/')
        .to_string()
}

pub fn sync_mini_console_revision(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let rev = ctrl.settings.lock().map(|s| s.revision).unwrap_or(1);
    ui.global::<MiniConsoleState>()
        .set_webdav_rev_label(SharedString::from(format!("rev. {rev}")));
}

pub fn sync_mobile_ui_props(ctrl: &AppController, ui: &MainWindow) {
    let (hide_nav, sb_pos) = ctrl
        .settings
        .lock()
        .map(|s| (s.mobile_hide_bottom_nav, s.mobile_status_bar_pos.as_index()))
        .unwrap_or((false, 0));
    let m = ui.global::<MobileUiState>();
    m.set_hide_bottom_nav(hide_nav);
    m.set_status_bar_pos(sb_pos);
}

pub fn wire_mobile_ui_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    sync_mobile_ui_props(ctrl, ui);
    let m = ui.global::<MobileUiState>();
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_toggle_hide_bottom_nav(move || {
            let next = c.mutate_settings(|s| {
                s.mobile_hide_bottom_nav = !s.mobile_hide_bottom_nav;
            });
            if let Some(win) = w.upgrade() {
                win.global::<MobileUiState>()
                    .set_hide_bottom_nav(next.mobile_hide_bottom_nav);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        m.on_set_status_bar_pos(move |idx| {
            let pos = MobileStatusBarPos::from_index(idx);
            let next = c.mutate_settings(|s| {
                s.mobile_status_bar_pos = pos;
            });
            if let Some(win) = w.upgrade() {
                win.global::<MobileUiState>()
                    .set_status_bar_pos(next.mobile_status_bar_pos.as_index());
            }
        });
    }

    // Desktop Device Preview switcher (0 = Windows/Desktop, 1 = Tablet 768px, 2 = Android Phone 412px)
    let pc = ui.global::<PlatformCapsState>();
    let initial_tv_mode = ctrl
        .settings
        .lock()
        .ok()
        .and_then(|s| s.extra.get("tv_mode_enabled").and_then(|v| v.as_bool()))
        .unwrap_or_else(torrserver_platform::is_android_tv);
    pc.set_tv_mode(initial_tv_mode);
    pc.set_tv_home_open(initial_tv_mode);
    let initial_os_notify = crate::diagnostics_autofix::os_notifications_enabled(ctrl);
    pc.set_os_notifications_enabled(initial_os_notify);
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        pc.on_toggle_os_notifications(move || {
            let mut next_val = true;
            c.mutate_settings(|s| {
                let cur = s
                    .extra
                    .get("os_notifications_enabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                next_val = !cur;
                s.extra.insert(
                    "os_notifications_enabled".to_string(),
                    serde_json::Value::Bool(next_val),
                );
            });
            if let Some(win) = w.upgrade() {
                win.global::<PlatformCapsState>()
                    .set_os_notifications_enabled(next_val);
            }
            show_toast(
                &c.runtime,
                &w,
                if next_val {
                    "Системные уведомления ОС включены"
                } else {
                    "Системные уведомления ОС отключены"
                },
            );
        });
    }
    {
        let w = ui.as_weak();
        pc.on_set_tv_home_open(move |open| {
            if let Some(win) = w.upgrade() {
                win.global::<PlatformCapsState>().set_tv_home_open(open);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        pc.on_toggle_tv_mode(move || {
            let mut next_tv = false;
            c.mutate_settings(|s| {
                let cur = s
                    .extra
                    .get("tv_mode_enabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or_else(torrserver_platform::is_android_tv);
                next_tv = !cur;
                s.extra.insert(
                    "tv_mode_enabled".to_string(),
                    serde_json::Value::Bool(next_tv),
                );
            });
            if let Some(win) = w.upgrade() {
                let g = win.global::<PlatformCapsState>();
                g.set_tv_mode(next_tv);
                g.set_tv_home_open(next_tv);
            }
            show_toast(
                &c.runtime,
                &w,
                if next_tv {
                    "Включён режим ТВ (пульт D-Pad: ↑ ↓ ← →, OK, Назад)"
                } else {
                    "Режим ТВ выключен"
                },
            );
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        pc.on_set_preview_mode(move |mode| {
            if let Some(win) = w.upgrade() {
                let clamped = mode.clamp(0, 2);
                apply_platform_capabilities_for_mode(&win, clamped);
                if clamped != 2 {
                    win.global::<MobileUiState>().set_drawer_open(false);
                }
                let label = match clamped {
                    1 => "Предпросмотр: Планшет Android (768px)",
                    2 => "Предпросмотр: Смартфон Android (412×860)",
                    _ => "Режим: Стандартный Windows",
                };
                show_toast(&c.runtime, &w, label);
            }
        });
    }

    // Quick sidebar shortcuts: MatriX badge -> Settings/Engine, Playlist badge -> next playlist
    let mc = ui.global::<MiniConsoleState>();
    {
        let w = ui.as_weak();
        mc.on_open_engine_settings(move || {
            if let Some(win) = w.upgrade() {
                win.global::<MiniConsoleState>().set_settings_subtab(1);
                win.set_active_tab(6);
            }
        });
    }
    {
        let w = ui.as_weak();
        mc.on_open_about_tab(move || {
            if let Some(win) = w.upgrade() {
                win.set_active_tab(7);
            }
        });
    }
    {
        let w = ui.as_weak();
        mc.on_cycle_active_playlist(move || {
            if let Some(win) = w.upgrade() {
                let ps = win.global::<PlaylistsState>();
                let ids_model = ps.get_playlist_option_ids();
                let count = ids_model.row_count();
                if count == 0 {
                    return;
                }
                let current = ps.get_active_playlist_id().to_string();
                let mut cur_idx = 0usize;
                for i in 0..count {
                    if let Some(val) = ids_model.row_data(i) {
                        if val.as_str() == current.as_str() {
                            cur_idx = i;
                            break;
                        }
                    }
                }
                let next_idx = (cur_idx + 1) % count;
                if let Some(next_id) = ids_model.row_data(next_idx) {
                    ps.invoke_select_playlist(next_id);
                }
            }
        });
    }
}

#[derive(Clone)]
pub struct SendWeakMainWindow(pub slint::Weak<MainWindow>);
unsafe impl Send for SendWeakMainWindow {}
unsafe impl Sync for SendWeakMainWindow {}

impl SendWeakMainWindow {
    pub fn clone_weak(&self) -> slint::Weak<MainWindow> {
        self.0.clone()
    }

    pub fn upgrade(&self) -> Option<MainWindow> {
        self.0.upgrade()
    }
}

impl std::ops::Deref for SendWeakMainWindow {
    type Target = slint::Weak<MainWindow>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

