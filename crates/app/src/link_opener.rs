use std::sync::Arc;
use torrserver_core::{
    build_youtube_trailer_search_url, clean_media_title, percent_encode_basic, LinkOpenMode,
    ThemeMode,
};
use torrserver_platform::{open_in_app_webview, open_url_in_browser};
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_bridge::resolve_active_vpn_socks5h;

pub fn open_configured_url(
    ctrl: &Arc<AppController>,
    weak: Option<slint::Weak<MainWindow>>,
    url: String,
    title: impl Into<String>,
) {
    let trimmed = url.trim().to_string();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return;
    }
    let page_title = title.into();
    let (open_mode, theme_mode) = ctrl
        .settings
        .lock()
        .map(|s| (s.link_open_mode, s.theme))
        .unwrap_or((LinkOpenMode::DefaultBrowser, ThemeMode::Auto));
    let is_dark = match theme_mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::Auto => ctrl.appearance.is_dark,
    };
    let data_dir = ctrl.storage.paths.webview2_dir.clone();
    let is_onion = torrserver_core::is_onion_url(&trimmed);
    let proxy = if is_onion {
        let tor_cfg = ctrl
            .settings
            .lock()
            .map(|s| s.amnezia.tor.clone())
            .unwrap_or_default();
        ctrl.runtime
            .block_on(ctrl.vpn.manager.ensure_tor_started(&tor_cfg))
            .ok()
    } else {
        resolve_active_vpn_socks5h(ctrl)
    };
    let effective_mode = if is_onion {
        LinkOpenMode::InApp
    } else {
        open_mode
    };
    let logger = ctrl.logger.clone();
    let runtime = ctrl.runtime.clone();

    ctrl.runtime.spawn_blocking(move || {
        let res = match effective_mode {
            LinkOpenMode::InApp => open_in_app_webview(trimmed, page_title, data_dir, proxy, is_dark),
            LinkOpenMode::DefaultBrowser => open_url_in_browser(&trimmed),
        };
        if let Err(err) = res {
            logger.warn(format!("Failed to open link: {err}"));
            if let Some(ref w) = weak {
                show_toast(&runtime, w, format!("Не удалось открыть ссылку: {err}"));
            }
        }
    });
}

fn build_clean_query(raw_title: &str, year_hint: Option<u16>) -> String {
    let (clean, parsed_year) = clean_media_title(raw_title);
    let base = if clean.trim().is_empty() {
        raw_title.trim()
    } else {
        clean.trim()
    };
    match year_hint.or(parsed_year) {
        Some(y) if (1900..=2100).contains(&y) => format!("{base} {y}"),
        _ => base.to_string(),
    }
}

pub fn build_kinopoisk_url(kp_id: Option<u64>, raw_title: &str, year_hint: Option<u16>) -> String {
    if let Some(id) = kp_id.filter(|&v| v > 0) {
        return format!("https://www.kinopoisk.ru/film/{id}/");
    }
    let q = build_clean_query(raw_title, year_hint);
    format!(
        "https://www.kinopoisk.ru/index.php?kp_query={}",
        percent_encode_basic(&q)
    )
}

pub fn build_imdb_url(
    imdb_id: Option<&str>,
    original_title: &str,
    raw_title: &str,
    year_hint: Option<u16>,
) -> String {
    if let Some(id) = imdb_id.map(str::trim).filter(|s| s.starts_with("tt") && s.len() > 2) {
        return format!("https://www.imdb.com/title/{id}/");
    }
    let base = if !original_title.trim().is_empty() {
        original_title
    } else {
        raw_title
    };
    let q = build_clean_query(base, year_hint);
    format!("https://www.imdb.com/find/?q={}", percent_encode_basic(&q))
}

pub fn resolve_trailer_url(raw_url: &str, fallback_title: &str, year_hint: Option<u16>) -> String {
    let trimmed = raw_url.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        build_youtube_trailer_search_url(fallback_title, year_hint)
    }
}

pub fn open_details_kinopoisk(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>, hash: &str) {
    let h = hash.trim().to_ascii_lowercase();
    let meta = ctrl.details.metadata.lock().ok().and_then(|g| g.clone());
    let (kp_id, title, year) = match meta {
        Some(m) => (m.kp_id, m.title, m.year),
        None => {
            let fallback = ctrl
                .engine
                .find_torrent(&h)
                .map(|t| t.title)
                .unwrap_or_else(|| {
                    ctrl.details
                        .selected_title
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default()
                });
            (None, fallback, None)
        }
    };
    let url = build_kinopoisk_url(kp_id, &title, year);
    open_configured_url(ctrl, Some(weak), url, "Кинопоиск");
}

pub fn open_details_imdb(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>, hash: &str) {
    let h = hash.trim().to_ascii_lowercase();
    let meta = ctrl.details.metadata.lock().ok().and_then(|g| g.clone());
    let (orig, title, year) = match meta {
        Some(m) => (m.original_title, m.title, m.year),
        None => {
            let fallback = ctrl
                .engine
                .find_torrent(&h)
                .map(|t| t.title)
                .unwrap_or_else(|| {
                    ctrl.details
                        .selected_title
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default()
                });
            (String::new(), fallback, None)
        }
    };
    let url = build_imdb_url(None, &orig, &title, year);
    open_configured_url(ctrl, Some(weak), url, "IMDb");
}

pub fn open_details_trailer(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    raw_url: &str,
) {
    let meta = ctrl.details.metadata.lock().ok().and_then(|g| g.clone());
    let (title, year) = match meta {
        Some(m) => (m.title, m.year),
        None => (
            ctrl.details
                .selected_title
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default(),
            None,
        ),
    };
    let url = resolve_trailer_url(raw_url, &title, year);
    open_configured_url(ctrl, Some(weak), url, "Трейлер");
}

pub fn open_preview_kinopoisk(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let sel_id = ctrl.search.current_selected_id();
    let item = ctrl.search.find_result(&sel_id);
    let meta = ctrl.search.preview_meta.lock().ok().and_then(|g| g.clone());
    let kp_id = meta.as_ref().and_then(|m| m.kp_id).or_else(|| item.as_ref().and_then(|i| i.kp_id));
    let title = meta
        .as_ref()
        .map(|m| m.title.clone())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| item.map(|i| i.title))
        .unwrap_or_default();
    let year = meta.and_then(|m| m.year);
    let url = build_kinopoisk_url(kp_id, &title, year);
    open_configured_url(ctrl, Some(weak), url, "Кинопоиск");
}

pub fn open_preview_imdb(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let sel_id = ctrl.search.current_selected_id();
    let item = ctrl.search.find_result(&sel_id);
    let meta = ctrl.search.preview_meta.lock().ok().and_then(|g| g.clone());
    let imdb_id = item.as_ref().map(|i| i.imdb_id.as_str());
    let orig = meta.as_ref().map(|m| m.original_title.as_str()).unwrap_or("");
    let title = meta
        .as_ref()
        .map(|m| m.title.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| item.as_ref().map(|i| i.title.as_str()))
        .unwrap_or("");
    let year = meta.as_ref().and_then(|m| m.year);
    let url = build_imdb_url(imdb_id, orig, title, year);
    open_configured_url(ctrl, Some(weak), url, "IMDb");
}

pub fn open_preview_trailer(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    raw_url: &str,
) {
    let sel_id = ctrl.search.current_selected_id();
    let item = ctrl.search.find_result(&sel_id);
    let meta = ctrl.search.preview_meta.lock().ok().and_then(|g| g.clone());
    let title = meta
        .as_ref()
        .map(|m| m.title.clone())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| item.map(|i| i.title))
        .unwrap_or_default();
    let year = meta.and_then(|m| m.year);
    let url = resolve_trailer_url(raw_url, &title, year);
    open_configured_url(ctrl, Some(weak), url, "Трейлер");
}
