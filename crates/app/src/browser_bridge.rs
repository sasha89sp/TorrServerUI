use std::sync::Arc;

use chrono::Utc;
use torrserver_core::is_onion_url;
use torrserver_infra::{select_ordered_configs, BrowserBookmark};
use torrserver_platform::{open_rutracker_webview, WebViewEvent};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{BrowserBookmarkRow, BrowserState, MainWindow, SearchState};

use crate::stage8_helpers::{show_toast, SendWeakMainWindow};
use crate::sync_security_bridge::persist_secret_mutation;
use crate::torrent_actions::add_magnet_action;
use crate::viewmodel::AppController;
use crate::vpn_bridge::sync_vpn_ui;

fn mode_to_str(mode: i32) -> &'static str {
    match mode {
        1 => "awg",
        2 => "tor",
        3 => "direct",
        _ => "auto",
    }
}

fn str_to_mode(raw: &str) -> i32 {
    match raw.trim().to_ascii_lowercase().as_str() {
        "awg" => 1,
        "tor" => 2,
        "direct" => 3,
        _ => 0,
    }
}

fn badge_for_mode(mode: i32, is_onion: bool) -> &'static str {
    if is_onion || mode == 2 {
        "Tor"
    } else if mode == 1 {
        "AWG"
    } else if mode == 3 {
        "Прямой"
    } else {
        "Авто"
    }
}

pub fn sync_browser_bookmarks_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let rows: Vec<BrowserBookmarkRow> = ctrl
        .db
        .list_browser_bookmarks()
        .unwrap_or_default()
        .into_iter()
        .map(|bm| {
            let mode = str_to_mode(&bm.proxy_mode);
            let onion = is_onion_url(&bm.url);
            BrowserBookmarkRow {
                id: SharedString::from(bm.id),
                title: SharedString::from(bm.title),
                url: SharedString::from(bm.url),
                proxy_mode: mode,
                proxy_badge: SharedString::from(badge_for_mode(mode, onion)),
                is_onion: onion,
            }
        })
        .collect();
    ui.global::<BrowserState>()
        .set_bookmarks(ModelRc::new(VecModel::from(rows)));
}

pub fn wire_browser_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    sync_browser_bookmarks_ui(ctrl, ui);
    let bs = ui.global::<BrowserState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        bs.on_open_modal(move || {
            if let Some(win) = w.upgrade() {
                sync_browser_bookmarks_ui(&c, &win);
                let g = win.global::<BrowserState>();
                g.set_status_note(SharedString::from(""));
                g.set_modal_open(true);
            }
        });
    }
    {
        let w = ui.as_weak();
        bs.on_close_modal(move || {
            if let Some(win) = w.upgrade() {
                win.global::<BrowserState>().set_modal_open(false);
            }
        });
    }
    {
        let w = ui.as_weak();
        bs.on_set_proxy_mode(move |m| {
            if let Some(win) = w.upgrade() {
                win.global::<BrowserState>().set_proxy_mode(m.clamp(0, 3));
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        bs.on_launch_url(move |raw_url, mode| {
            launch_browser_url_action(&c, w.clone(), raw_url.to_string(), mode);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        bs.on_add_bookmark(move |title_raw, url_raw, mode| {
            let mut url = url_raw.trim().to_string();
            if url.is_empty() {
                return;
            }
            if !url.starts_with("http://") && !url.starts_with("https://") {
                url = if is_onion_url(&url) {
                    format!("http://{url}")
                } else {
                    format!("https://{url}")
                };
            }
            let title = if title_raw.trim().is_empty() {
                url.clone()
            } else {
                title_raw.trim().to_string()
            };
            let bm = BrowserBookmark {
                id: format!("bm-{}", Utc::now().timestamp_millis()),
                title,
                url,
                proxy_mode: mode_to_str(mode).to_string(),
                sort_order: 100,
                created_at: Utc::now().timestamp(),
            };
            if let Err(err) = c.db.upsert_browser_bookmark(&bm) {
                show_toast(&c.runtime, &w, format!("Ошибка сохранения закладки: {err}"));
                return;
            }
            if let Some(win) = w.upgrade() {
                sync_browser_bookmarks_ui(&c, &win);
                win.global::<BrowserState>()
                    .set_status_note(SharedString::from("Закладка сохранена"));
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        bs.on_delete_bookmark(move |id| {
            let _ = c.db.delete_browser_bookmark(id.as_str());
            if let Some(win) = w.upgrade() {
                sync_browser_bookmarks_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        bs.on_resolve_choice(move |action| {
            let (is_file, target) = if let Some(win) = w.upgrade() {
                let g = win.global::<BrowserState>();
                let res = (g.get_choice_is_torrent_file(), g.get_choice_target().to_string());
                g.set_choice_open(false);
                g.set_choice_target(SharedString::from(""));
                res
            } else {
                return;
            };
            if target.trim().is_empty() || action == 3 {
                if is_file && action == 3 {
                    show_toast(&c.runtime, &w, format!("Файл сохранён: {target}"));
                }
                return;
            }
            if is_file {
                let path = std::path::PathBuf::from(&target);
                if action == 0 || action == 2 {
                    let eng = c.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
                    let client = c.engine.build_client(&eng);
                    let p_up = path.clone();
                    let c_up = Arc::clone(&c);
                    let w_up = w.clone();
                    c.runtime.spawn(async move {
                        match client.upload_torrent_file(&p_up).await {
                            Ok(_) => show_toast(&c_up.runtime, &w_up, "Торрент добавлен в MatriX."),
                            Err(e) => show_toast(&c_up.runtime, &w_up, format!("Ошибка MatriX: {e}")),
                        }
                    });
                }
                if action == 1 || action == 2 {
                    crate::downloads_intake::handle_dropped_torrent_files(&c, w.clone(), vec![path]);
                }
            } else {
                if action == 0 || action == 2 {
                    add_magnet_action(&c, w.clone(), target.clone());
                }
                if action == 1 || action == 2 {
                    crate::downloads_intake::submit_add_magnet_or_url(&c, w.clone(), target);
                }
            }
        });
    }
}

pub fn open_browser_choice_modal(
    weak: &SendWeakMainWindow,
    is_torrent_file: bool,
    target: String,
) {
    let label = if is_torrent_file {
        let name = std::path::Path::new(&target)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("download.torrent");
        format!("Сохранено в AsrX (UserData/Downloads/torrents_tmp):\n{name}")
    } else {
        let preview: String = target.chars().take(90).collect();
        if target.chars().count() > 90 {
            format!("{preview}…")
        } else {
            preview
        }
    };
    let w_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_ui.upgrade() {
            let bs = win.global::<BrowserState>();
            bs.set_choice_is_torrent_file(is_torrent_file);
            bs.set_choice_label(SharedString::from(label));
            bs.set_choice_target(SharedString::from(target));
            bs.set_choice_open(true);
        }
    });
}

pub fn launch_browser_url_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    raw_url: String,
    requested_mode: i32,
) {
    let mut url = raw_url.trim().to_string();
    if url.is_empty() {
        return;
    }
    if !url.starts_with("http://") && !url.starts_with("https://") {
        url = if is_onion_url(&url) {
            format!("http://{url}")
        } else {
            format!("https://{url}")
        };
    }

    if let Some(win) = weak.upgrade() {
        let bs = win.global::<BrowserState>();
        bs.set_busy(true);
        bs.set_status_note(SharedString::from("Подготовка маршрута (AWG / Tor)…"));
    }

    let c = Arc::clone(ctrl);
    let w = weak.clone();
    ctrl.runtime.spawn(async move {
        let (vpn_cfg, configs) = {
            let amz = c
                .settings
                .lock()
                .map(|s| s.amnezia.clone())
                .unwrap_or_default();
            (amz, c.vpn.snapshot_configs())
        };
        let force_tor = is_onion_url(&url) || requested_mode == 2;
        let force_awg = !force_tor && requested_mode == 1;
        let force_direct = !force_tor && requested_mode == 3;

        let proxy_res: Result<(Option<String>, &'static str), String> = if force_tor {
            set_browser_note(&w, "Запуск встроенного Tor (arti-client, fail-closed)…");
            crate::tor_bridge::spawn_tor_progress_poller(&c, &w);
            c.vpn.manager.touch_tor_activity();
            match c.vpn.manager.ensure_tor_started_interactive(&vpn_cfg.tor).await {
                Ok(_) => {
                    c.vpn.manager.touch_tor_activity();
                    let tor_port = vpn_cfg.tor.effective_port();
                    let mgr = c.vpn.manager.clone();
                    match tokio::task::spawn_blocking(move || mgr.start_browser_http_bridge(tor_port)).await {
                        Ok(Ok(hp)) => Ok((Some(format!("http://127.0.0.1:{hp}")), "Tor (arti-client, fail-closed)")),
                        Ok(Err(e)) => Err(e),
                        Err(e) => Err(format!("Ошибка HTTP-моста Tor: {e}")),
                    }
                }
                Err(e) => Err(format!("Tor недоступен (прямой выход заблокирован): {e}")),
            }
        } else if force_awg {
            let ordered = select_ordered_configs(&vpn_cfg, &configs);
            let Some(first) = ordered.into_iter().next() else {
                finish_browser_error(&c, &w, "Нет импортированных конфигов AmneziaWG.");
                return;
            };
            let mgr = c.vpn.manager.clone();
            let backend = vpn_cfg.backend;
            let awg_port = vpn_cfg.local_socks_port;
            match tokio::task::spawn_blocking(move || {
                mgr.ensure_started_for_config_with_backend(&first, backend)?;
                mgr.start_browser_http_bridge(awg_port)
            })
            .await
            {
                Ok(Ok(hp)) => Ok((Some(format!("http://127.0.0.1:{hp}")), "AmneziaWG")),
                Ok(Err(e)) => Err(format!("Не удалось запустить AmneziaWG: {e}")),
                Err(e) => Err(format!("Ошибка запуска AmneziaWG: {e}")),
            }
        } else if force_direct {
            Ok((None, "Напрямую"))
        } else {
            // Auto: try AWG if active/configured, otherwise direct
            let mgr = c.vpn.manager.clone();
            let cfg_cl = vpn_cfg.clone();
            let list_cl = configs.clone();
            let awg_port = vpn_cfg.local_socks_port;
            let auto_hp = tokio::task::spawn_blocking(move || {
                mgr.browser_proxy_url(&cfg_cl, &list_cl)
                    .and_then(|_| mgr.start_browser_http_bridge(awg_port).ok())
            })
            .await
            .ok()
            .flatten();
            if let Some(hp) = auto_hp {
                Ok((Some(format!("http://127.0.0.1:{hp}")), "Авто → AmneziaWG"))
            } else {
                Ok((None, "Авто → Напрямую"))
            }
        };

        let (proxy, route_label) = match proxy_res {
            Ok(v) => v,
            Err(err) => {
                finish_browser_error(&c, &w, &err);
                return;
            }
        };

        let is_dark = c.appearance.is_dark;
        let data_dir = c.storage.paths.webview2_dir.clone();
        let ctrl_cb = Arc::clone(&c);
        let weak_cb = SendWeakMainWindow(w.clone());
        c.logger.info(format!(
            "Opening Built-in Browser: {url} via {route_label} (proxy={})",
            proxy.as_deref().unwrap_or("direct")
        ));

        let res = open_rutracker_webview(url, data_dir, proxy, is_dark, move |ev| match ev {
            WebViewEvent::MagnetClicked(magnet) => {
                open_browser_choice_modal(&weak_cb, false, magnet);
            }
            WebViewEvent::TorrentDownloaded { path, .. } => {
                open_browser_choice_modal(&weak_cb, true, path.display().to_string());
            }
            WebViewEvent::CookiesHarvested(cookie_header) => {
                if let Ok(mut g) = ctrl_cb.search.rutracker_cookie.lock() {
                    *g = cookie_header.clone();
                }
                persist_secret_mutation(&ctrl_cb, |b| b.rutracker_cookie = cookie_header);
                let w_ui = weak_cb.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_ui.upgrade() {
                        win.global::<SearchState>().set_has_rutracker_cookie(true);
                    }
                });
            }
            WebViewEvent::Error(err) => {
                ctrl_cb.logger.warn(err.clone());
                show_toast(&ctrl_cb.runtime, &weak_cb, err);
            }
            WebViewEvent::Closed => {
                ctrl_cb.vpn.manager.stop_browser_http_bridge();
            }
        });

        let c_ui = Arc::clone(&c);
        let w_ui = w.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_ui.upgrade() {
                let bs = win.global::<BrowserState>();
                bs.set_busy(false);
                match res {
                    Ok(()) => {
                        bs.set_status_note(SharedString::from(format!("Открыто через: {route_label}")));
                        bs.set_modal_open(false);
                    }
                    Err(e) => {
                        bs.set_status_note(SharedString::from(e));
                    }
                }
                sync_vpn_ui(&c_ui, &win);
            }
        });
    });
}

fn set_browser_note(weak: &slint::Weak<MainWindow>, msg: &str) {
    let m = msg.to_string();
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            win.global::<BrowserState>().set_status_note(SharedString::from(m));
        }
    });
}

fn finish_browser_error(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, msg: &str) {
    let m = msg.to_string();
    ctrl.logger.warn(format!("Browser launch failed: {m}"));
    show_toast(&ctrl.runtime, weak, m.clone());
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            let bs = win.global::<BrowserState>();
            bs.set_busy(false);
            bs.set_status_note(SharedString::from(m));
        }
    });
}
