use std::sync::Arc;
use torrserver_platform::{open_rutracker_webview, WebViewEvent};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, SearchState, Theme};

use crate::sync_security_bridge::persist_secret_mutation;
use crate::stage8_helpers::SendWeakMainWindow;
use crate::viewmodel::AppController;
use crate::vpn_bridge::resolve_active_vpn_socks5h;

pub fn launch_rutracker_webview_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let (url, manual_proxy) = ctrl
        .settings
        .lock()
        .map(|s| {
            let first_mirror = torrserver_core::parse_mirror_list(
                &s.search.rutracker_url,
                torrserver_core::DEFAULT_RUTRACKER_MIRRORS,
            )
            .into_iter()
            .next()
            .unwrap_or_else(|| "https://rutracker.org".to_string());
            let p = s.search.rutracker_proxy.trim().to_string();
            (
                format!("{first_mirror}/forum/index.php"),
                if p.is_empty() { None } else { Some(p) },
            )
        })
        .unwrap_or_else(|_| ("https://rutracker.org/forum/index.php".to_string(), None));

    let proxy = if torrserver_core::is_onion_url(&url) {
        let tor_cfg = ctrl
            .settings
            .lock()
            .map(|s| s.amnezia.tor.clone())
            .unwrap_or_default();
        ctrl.runtime
            .block_on(ctrl.vpn.manager.ensure_tor_started(&tor_cfg))
            .ok()
            .or(manual_proxy)
    } else {
        resolve_active_vpn_socks5h(ctrl).or(manual_proxy)
    };

    let is_dark = weak
        .upgrade()
        .map(|w| w.global::<Theme>().get_dark_mode())
        .unwrap_or(true);
    let data_dir = ctrl.storage.paths.webview2_dir.clone();
    let ctrl_cb = Arc::clone(ctrl);
    let weak_cb = SendWeakMainWindow(weak.clone());

    ctrl.logger.info(format!(
        "Launching Built-in Browser (proxy={})",
        proxy.as_deref().unwrap_or("direct")
    ));
    let res = open_rutracker_webview(url, data_dir, proxy, is_dark, move |ev| match ev {
        WebViewEvent::MagnetClicked(magnet) => {
            ctrl_cb
                .logger
                .info("Intercepted magnet link from RuTracker WebView2");
            crate::browser_bridge::open_browser_choice_modal(&weak_cb, false, magnet);
            set_webview_note(
                &weak_cb,
                "Magnet перехвачен — выберите действие в диалоге AsrX.",
            );
        }
        WebViewEvent::TorrentDownloaded { path, .. } => {
            let p_str = path.display().to_string();
            ctrl_cb
                .logger
                .info(format!("Intercepted .torrent download in WebView2: {p_str}"));
            crate::browser_bridge::open_browser_choice_modal(&weak_cb, true, p_str);
            set_webview_note(
                &weak_cb,
                "Файл .torrent сохранён в AsrX — выберите действие в диалоге.",
            );
        }
        WebViewEvent::CookiesHarvested(cookie_header) => {
            if let Ok(mut g) = ctrl_cb.search.rutracker_cookie.lock() {
                *g = cookie_header.clone();
            }
            persist_secret_mutation(&ctrl_cb, |b| b.rutracker_cookie = cookie_header);
            ctrl_cb
                .logger
                .info("Synchronized RuTracker session cookies from Edge WebView2 into SecretStore");
            let w_ui = weak_cb.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w_ui.upgrade() {
                    let ss = win.global::<SearchState>();
                    ss.set_has_rutracker_cookie(true);
                    ss.set_status_note(SharedString::from(
                        "RuTracker WebView2 cookies synced & encrypted.",
                    ));
                }
            });
        }
        WebViewEvent::Error(err) => {
            ctrl_cb.logger.warn(err.clone());
            set_webview_note(&weak_cb, err);
        }
        WebViewEvent::Closed => {
            ctrl_cb.logger.info("Closed RuTracker Edge WebView2 window");
        }
    });

    if let Err(err) = res {
        ctrl.logger.warn(err.clone());
        set_webview_note(&weak, err);
    }
}

fn set_webview_note(weak: &slint::Weak<MainWindow>, msg: impl Into<String>) {
    let text = msg.into();
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            win.global::<SearchState>()
                .set_status_note(SharedString::from(text));
        }
    });
}
