use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use torrserver_core::{
    normalize_update_repo, releases_page_url, AppSettings, LinkOpenMode, DEFAULT_UPDATE_REPO,
};
use torrserver_infra::{fetch_github_release_details_with_channel, AppReleaseDetails};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{DiagnosticsState, MainWindow};

use crate::app_updater_apply::{
    apply_app_update_step2, clear_staged_update, download_app_update_step1,
    open_updates_folder_action, push_open_source_credits_to_ui,
};
use crate::link_opener::open_configured_url;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::{app_running_prerelease, effective_app_version, AppController};

static LAST_RELEASE_DETAILS: OnceLock<Mutex<Option<AppReleaseDetails>>> = OnceLock::new();
static TITLE_UNLOCK_CLICKS: OnceLock<Mutex<Vec<Instant>>> = OnceLock::new();

fn release_cache() -> &'static Mutex<Option<AppReleaseDetails>> {
    LAST_RELEASE_DETAILS.get_or_init(|| Mutex::new(None))
}

pub fn cached_release_details() -> Option<AppReleaseDetails> {
    release_cache().lock().ok().and_then(|g| g.clone())
}

fn version_clicks() -> &'static Mutex<Vec<Instant>> {
    TITLE_UNLOCK_CLICKS.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn sync_appearance_prefs_to_ui(ui: &MainWindow, settings: &AppSettings, unlocked: bool) {
    let ds = ui.global::<DiagnosticsState>();
    ds.set_link_open_mode(settings.link_open_mode.as_index());
    ds.set_custom_title_mode(i32::from(settings.custom_title_mode));
    ds.set_has_custom_heart(settings.has_custom_heart());
    ds.set_effective_app_title(SharedString::from(settings.effective_app_title()));
    ds.set_title_switcher_unlocked(unlocked || settings.custom_title_mode > 0);
}

pub fn effective_include_prereleases(settings: &AppSettings) -> bool {
    settings
        .update_include_prereleases
        .unwrap_or_else(app_running_prerelease)
}

pub fn wire_app_updater_and_appearance(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let settings = ctrl.settings.lock().map(|s| s.clone()).unwrap_or_default();
    sync_appearance_prefs_to_ui(ui, &settings, settings.custom_title_mode > 0);
    push_open_source_credits_to_ui(ui);

    let ds = ui.global::<DiagnosticsState>();
    let saved_repo = if settings
        .update_repo
        .trim()
        .eq_ignore_ascii_case("YouROK/TorrServer")
    {
        DEFAULT_UPDATE_REPO.to_string()
    } else {
        settings.update_repo.trim().to_string()
    };
    ds.set_update_repo(SharedString::from(saved_repo));
    ds.set_update_include_prereleases(effective_include_prereleases(&settings));

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_check_app_updates(move |repo_input| {
            check_app_updates_interactive(&c, w.clone(), repo_input.to_string(), false);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_reset_update_repo(move || {
            let repo = DEFAULT_UPDATE_REPO.to_string();
            c.mutate_settings(|s| s.update_repo = repo.clone());
            if let Ok(mut guard) = release_cache().lock() {
                *guard = None;
            }
            let win_opt = w.upgrade();
            clear_staged_update(&c, win_opt.as_ref());
            if let Some(win) = win_opt {
                let d = win.global::<DiagnosticsState>();
                d.set_update_repo(SharedString::from(repo.as_str()));
                d.set_update_can_install(false);
                d.set_update_available(false);
                d.set_update_notes(SharedString::from(""));
            }
            check_app_updates_interactive(&c, w.clone(), repo, false);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_toggle_update_prereleases(move || {
            let next_settings = c.mutate_settings(|s| {
                let cur = effective_include_prereleases(s);
                s.update_include_prereleases = Some(!cur);
            });
            let enabled = effective_include_prereleases(&next_settings);
            if let Ok(mut guard) = release_cache().lock() {
                *guard = None;
            }
            let win_opt = w.upgrade();
            clear_staged_update(&c, win_opt.as_ref());
            if let Some(win) = win_opt {
                win.global::<DiagnosticsState>()
                    .set_update_include_prereleases(enabled);
            }
            let repo = next_settings.update_repo;
            check_app_updates_interactive(&c, w.clone(), repo, false);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_open_update_release(move || {
            let cached_url = c
                .diag
                .last_update_url
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            let repo = c
                .settings
                .lock()
                .map(|s| s.update_repo.clone())
                .unwrap_or_else(|_| DEFAULT_UPDATE_REPO.to_string());
            let target =
                if cached_url.starts_with("https://") || cached_url.starts_with("http://") {
                    cached_url
                } else {
                    releases_page_url(&repo)
                };
            open_configured_url(&c, Some(w.clone()), target, "Релиз AsrX");
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_install_app_update(move || {
            download_app_update_step1(&c, w.clone());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_apply_app_update(move || {
            apply_app_update_step2(&c, w.clone());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_open_updates_folder(move || {
            open_updates_folder_action(&c, w.clone());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_open_credit_url(move |url, title| {
            let target = url.to_string();
            let caption = title.to_string();
            if target.starts_with("https://") || target.starts_with("http://") {
                open_configured_url(&c, Some(w.clone()), target, &caption);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_version_clicked(move || {
            let now = Instant::now();
            let unlocked_now = {
                let mut clicks = version_clicks().lock().unwrap_or_else(|e| e.into_inner());
                clicks.retain(|t| now.duration_since(*t) <= Duration::from_secs(3));
                clicks.push(now);
                clicks.len() >= 5
            };
            if unlocked_now {
                let updated = c.mutate_settings(|s| {
                    s.webdav.source_backup_unlocked = true;
                });
                if let Some(win) = w.upgrade() {
                    sync_appearance_prefs_to_ui(&win, &updated, true);
                    crate::sync_security_bridge::push_sync_security_to_ui(&c, &win);
                }
                show_toast(
                    &c.runtime,
                    &w,
                    "Скрытые опции открыты: выбор заголовка и бэкап исходного кода GitHub",
                );
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_set_custom_title_mode(move |idx| {
            let mode = idx.clamp(0, 2) as u8;
            let next = c.mutate_settings(|s| s.custom_title_mode = mode);
            if let Some(win) = w.upgrade() {
                sync_appearance_prefs_to_ui(&win, &next, true);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_set_link_open_mode(move |idx| {
            let next = c.mutate_settings(|s| s.link_open_mode = LinkOpenMode::from_index(idx));
            if let Some(win) = w.upgrade() {
                win.global::<DiagnosticsState>()
                    .set_link_open_mode(next.link_open_mode.as_index());
            }
        });
    }
}

pub fn start_silent_startup_update_check(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
) {
    let repo = ctrl
        .settings
        .lock()
        .map(|s| s.update_repo.trim().to_string())
        .unwrap_or_else(|_| DEFAULT_UPDATE_REPO.to_string());
    if repo.is_empty() {
        return;
    }
    let normalized = if repo.eq_ignore_ascii_case("YouROK/TorrServer") {
        DEFAULT_UPDATE_REPO.to_string()
    } else {
        repo
    };
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        tokio::time::sleep(Duration::from_millis(2500)).await;
        check_app_updates_interactive(&c, weak, normalized, true);
    });
}

fn check_app_updates_interactive(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    repo_input: String,
    silent: bool,
) {
    let normalized = match normalize_update_repo(&repo_input) {
        Ok(slug) => slug,
        Err(err) => {
            if !silent {
                if let Some(win) = weak.upgrade() {
                    let s = win.global::<DiagnosticsState>();
                    s.set_update_checking(false);
                    s.set_update_available(false);
                    s.set_update_can_install(false);
                    s.set_update_status(SharedString::from(err));
                }
            }
            return;
        }
    };

    if !silent {
        ctrl.mutate_settings(|s| s.update_repo = normalized.clone());
    }

    if normalized.is_empty() {
        if let Ok(mut guard) = release_cache().lock() {
            *guard = None;
        }
        if !silent {
            let win_opt = weak.upgrade();
            clear_staged_update(ctrl, win_opt.as_ref());
            if let Some(win) = win_opt {
                let s = win.global::<DiagnosticsState>();
                s.set_update_repo(SharedString::from(""));
                s.set_update_checking(false);
                s.set_update_available(false);
                s.set_update_can_install(false);
                s.set_update_notes(SharedString::from(""));
                s.set_update_status(SharedString::from(
                    "Автопроверка обновлений отключена (строка репозитория пуста).",
                ));
            }
        }
        return;
    }

    if !silent {
        if let Some(win) = weak.upgrade() {
            let s = win.global::<DiagnosticsState>();
            s.set_update_repo(SharedString::from(normalized.as_str()));
            s.set_update_checking(true);
            s.set_update_can_install(false);
            s.set_update_status(SharedString::from("Проверка релизов GitHub..."));
        }
    }

    let c_bg = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let include_pre = c_bg
            .settings
            .lock()
            .map(|s| effective_include_prereleases(&s))
            .unwrap_or_else(|_| app_running_prerelease());
        let cur_ver = effective_app_version();
        let res =
            fetch_github_release_details_with_channel(&normalized, &cur_ver, include_pre).await;
        let _ = slint::invoke_from_event_loop(move || match res {
            Ok(details) => {
                if let Ok(mut g) = c_bg.diag.last_update_url.lock() {
                    *g = details.html_url.clone();
                }
                if let Ok(mut g) = release_cache().lock() {
                    *g = Some(details.clone());
                }
                if let Some(win) = weak.upgrade() {
                    let s = win.global::<DiagnosticsState>();
                    s.set_update_checking(false);
                    s.set_update_available(details.info.update_available);
                    s.set_update_can_install(
                        details.info.update_available && details.install_supported,
                    );
                    s.set_update_url(SharedString::from(details.html_url.as_str()));
                    s.set_update_notes(SharedString::from(details.info.notes.as_str()));
                    let status = if details.info.update_available {
                        format!(
                            "Доступно обновление AsrX: {} (текущая {})",
                            details.info.latest_version, details.info.current_version
                        )
                    } else {
                        format!(
                            "Актуальная версия: {} (последний релиз: {})",
                            details.info.current_version, details.info.latest_version
                        )
                    };
                    s.set_update_status(SharedString::from(status));
                }
                if silent && details.info.update_available {
                    show_toast(
                        &c_bg.runtime,
                        &weak,
                        format!(
                            "Доступна новая версия AsrX {} — откройте «О программе»",
                            details.info.latest_version
                        ),
                    );
                }
            }
            Err(err) => {
                if !silent {
                    if let Some(win) = weak.upgrade() {
                        let s = win.global::<DiagnosticsState>();
                        s.set_update_checking(false);
                        s.set_update_available(false);
                        s.set_update_can_install(false);
                        s.set_update_status(SharedString::from(err));
                    }
                }
            }
        });
    });
}
