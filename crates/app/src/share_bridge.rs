use std::path::Path;
use std::sync::Arc;
use torrserver_core::{
    build_magnet_with_trackers, classify_downloads_category, format_bytes, percent_encode_basic,
    SearchProvider, SearchResult,
};
use torrserver_infra::fetch_rutracker_topic_magnet;
use torrserver_platform::{open_url_in_browser, set_clipboard_text, try_native_share, PlatformCapabilities};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, ShareState};

use crate::downloads_aria2_helpers::resolve_aria2_magnet;
use crate::downloads_state::{record_path_exists, SharePayload};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_bridge::resolve_proxy_for_url;

pub fn wire_share_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let sh = ui.global::<ShareState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        sh.on_share_torrent(move |hash| share_library_torrent(&c, &w, hash.to_string()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        sh.on_share_search_result(move |id| {
            if let Some(item) = c.search.find_result(id.as_str()) {
                share_search_item_async(&c, w.clone(), item, false);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        sh.on_share_dl_search_result(move |id| {
            let found = c
                .downloads
                .universal_search_results
                .lock()
                .ok()
                .and_then(|g| g.iter().find(|r| r.id == id.as_str()).cloned());
            if let Some(item) = found {
                share_search_item_async(&c, w.clone(), item, true);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        sh.on_share_download(move |id| share_offline_download(&c, &w, id.to_string()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        sh.on_share_music_track(move |id| {
            let tr = c
                .music
                .library
                .lock()
                .ok()
                .and_then(|l| l.iter().find(|t| t.id == id.as_str()).cloned());
            if let Some(track) = tr {
                share_music_track_item(&c, &w, &track);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        sh.on_share_current_music_track(move || {
            let tr = c.music.current_track.lock().ok().and_then(|g| g.clone());
            if let Some(track) = tr {
                share_music_track_item(&c, &w, &track);
            }
        });
    }
    {
        let w = ui.as_weak();
        sh.on_close_modal(move || {
            if let Some(win) = w.upgrade() {
                win.global::<ShareState>().set_modal_open(false);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        sh.on_open_telegram(move || {
            let payload = c.downloads.share_payload.lock().map(|g| g.clone()).unwrap_or_default();
            let tg_url = if !payload.web_url.trim().is_empty() {
                format!(
                    "https://t.me/share/url?url={}&text={}",
                    percent_encode_basic(&payload.web_url),
                    percent_encode_basic(&payload.telegram_text)
                )
            } else {
                format!(
                    "https://t.me/share/url?text={}",
                    percent_encode_basic(&payload.formatted_text)
                )
            };
            match open_url_in_browser(&tg_url) {
                Ok(()) => show_toast(&c.runtime, &w, "Открываем Telegram для отправки..."),
                Err(err) => {
                    let _ = set_clipboard_text(&payload.formatted_text);
                    show_toast(&c.runtime, &w, format!("Браузер недоступен ({err}), карточка скопирована"));
                }
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        sh.on_copy_formatted_card(move || {
            let text = c
                .downloads
                .share_payload
                .lock()
                .map(|g| g.formatted_text.clone())
                .unwrap_or_default();
            if !text.is_empty() && set_clipboard_text(&text).is_ok() {
                show_toast(&c.runtime, &w, "Карточка для отправки скопирована");
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        sh.on_copy_magnet(move || {
            let magnet = c
                .downloads
                .share_payload
                .lock()
                .map(|g| g.magnet.clone())
                .unwrap_or_default();
            if !magnet.is_empty() && set_clipboard_text(&magnet).is_ok() {
                show_toast(&c.runtime, &w, "Magnet-ссылка скопирована");
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        sh.on_copy_lan_url(move || {
            let lan = c
                .downloads
                .share_payload
                .lock()
                .map(|g| g.lan_url.clone())
                .unwrap_or_default();
            if !lan.is_empty() && set_clipboard_text(&lan).is_ok() {
                show_toast(&c.runtime, &w, "LAN HTTP ссылка скопирована");
            }
        });
    }
}

fn present_share_payload(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    payload: SharePayload,
) {
    if PlatformCapabilities::current().is_android
        && try_native_share(&payload.title, &payload.formatted_text)
    {
        return;
    }
    if let Ok(mut slot) = ctrl.downloads.share_payload.lock() {
        *slot = payload.clone();
    }
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            let sh = win.global::<ShareState>();
            sh.set_item_kind_label(SharedString::from(payload.kind_label.as_str()));
            sh.set_share_title(SharedString::from(payload.title.as_str()));
            sh.set_share_meta(SharedString::from(payload.meta.as_str()));
            sh.set_formatted_preview(SharedString::from(payload.formatted_text.as_str()));
            sh.set_magnet_link(SharedString::from(payload.magnet.as_str()));
            sh.set_lan_url(SharedString::from(payload.lan_url.as_str()));
            sh.set_web_url(SharedString::from(payload.web_url.as_str()));
            sh.set_modal_open(true);
        }
    });
}

fn share_library_torrent(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, hash: String) {
    let h = hash.trim().to_ascii_lowercase();
    if h.is_empty() {
        return;
    }
    let live = ctrl.engine.find_torrent(&h);
    let backup = ctrl.engine.backup.lock().ok().and_then(|b| {
        b.records
            .get(&h)
            .or_else(|| b.records.values().find(|r| r.hash.eq_ignore_ascii_case(&h)))
            .cloned()
    });
    let title = live
        .as_ref()
        .map(|t| t.title.clone())
        .or_else(|| backup.as_ref().map(|b| b.title.clone()))
        .unwrap_or_else(|| h.clone());
    let size = live
        .as_ref()
        .map(|t| t.size_bytes)
        .filter(|&s| s > 0)
        .or_else(|| backup.as_ref().map(|b| b.size_bytes))
        .unwrap_or(0);
    let web_url = backup
        .as_ref()
        .map(|b| b.topic_url.clone())
        .unwrap_or_default();
    let magnet = resolve_aria2_magnet(ctrl, &h, &title);
    let lan_url = ctrl
        .downloads
        .records
        .lock()
        .ok()
        .and_then(|list| {
            list.iter()
                .find(|r| r.torrent_hash.eq_ignore_ascii_case(&h) && r.is_on_disk() && record_path_exists(r))
                .map(|r| ctrl.downloads.lan_bridge.build_item_url(&r.id, &r.save_path))
        })
        .unwrap_or_default();
    let kind_label = if torrserver_core::detect_is_series(&title, 0) {
        "Сериал"
    } else {
        "Фильм"
    };
    let meta = if size > 0 {
        format!("Размер: {}", format_bytes(size))
    } else {
        "Библиотека MatriX".to_string()
    };
    let formatted_text = format_share_card("🎬", &title, &meta, &magnet, &lan_url, web_url.as_deref().unwrap_or(""));
    let tg_text = format_share_card("🎬", &title, &meta, &magnet, &lan_url, "");
    present_share_payload(
        ctrl,
        weak,
        SharePayload {
            title,
            kind_label: kind_label.into(),
            meta,
            formatted_text,
            telegram_text: tg_text,
            magnet,
            lan_url,
            web_url: web_url.unwrap_or_default(),
        },
    );
}

fn share_offline_download(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, id: String) {
    let rec_opt = ctrl
        .downloads
        .records
        .lock()
        .ok()
        .and_then(|l| l.iter().find(|r| r.id == id).cloned());
    let Some(rec) = rec_opt else { return };

    let title = if !rec.torrent_title.trim().is_empty() {
        rec.torrent_title.clone()
    } else {
        rec.file_name.clone()
    };
    let size = rec.size_bytes.max(rec.downloaded_bytes);
    let meta = if size > 0 {
        format!("Файл: {} • {}", rec.file_name, format_bytes(size))
    } else {
        rec.file_name.clone()
    };
    let magnet = if !rec.torrent_hash.trim().is_empty() {
        resolve_aria2_magnet(ctrl, &rec.torrent_hash, &title)
    } else {
        String::new()
    };
    let lan_url = if rec.is_on_disk() && Path::new(&rec.save_path).is_file() {
        ctrl.downloads.lan_bridge.build_item_url(&rec.id, &rec.save_path)
    } else {
        String::new()
    };
    let kind_label = classify_downloads_category(&title).badge_label().to_string();
    let formatted_text = format_share_card("📦", &title, &meta, &magnet, &lan_url, "");
    present_share_payload(
        ctrl,
        weak,
        SharePayload {
            title,
            kind_label,
            meta,
            formatted_text: formatted_text.clone(),
            telegram_text: formatted_text,
            magnet,
            lan_url,
            web_url: String::new(),
        },
    );
}

fn share_music_track_item(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    track: &torrserver_core::MusicTrack,
) {
    let title = if track.artist.trim().is_empty() {
        track.title.clone()
    } else {
        format!("{} — {}", track.artist, track.title)
    };
    let meta = track.format_quality_badge();
    let magnet = if !track.magnet.trim().is_empty() {
        track.magnet.clone()
    } else if !track.torrent_hash.trim().is_empty() {
        build_magnet_with_trackers(&track.torrent_hash, &track.torrent_title)
    } else {
        String::new()
    };
    let lan_url = if !track.saved_path.trim().is_empty() && Path::new(&track.saved_path).is_file() {
        ctrl.downloads
            .lan_bridge
            .build_music_url(&track.id, &track.saved_path)
    } else {
        String::new()
    };
    let formatted_text = format_share_card("🎵", &title, &meta, &magnet, &lan_url, "");
    present_share_payload(
        ctrl,
        weak,
        SharePayload {
            title,
            kind_label: "Музыка".into(),
            meta,
            formatted_text: formatted_text.clone(),
            telegram_text: formatted_text,
            magnet,
            lan_url,
            web_url: String::new(),
        },
    );
}

fn share_search_item_async(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    item: SearchResult,
    universal: bool,
) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let mut magnet = item.magnet.clone();
        if magnet.trim().is_empty() && item.provider == SearchProvider::RuTracker {
            let manual = c.settings.lock().map(|s| s.search.rutracker_proxy.clone()).unwrap_or_default();
            let proxy = resolve_proxy_for_url(&c, &item.topic_url, manual).await;
            let cookie = c.search.current_cookie();
            if let Ok(m) = fetch_rutracker_topic_magnet(&proxy, &cookie, &item.topic_url).await {
                magnet = m;
            }
        }
        if magnet.trim().is_empty() && !item.infohash.trim().is_empty() {
            magnet = build_magnet_with_trackers(&item.infohash, &item.title);
        }
        let kind_label = if universal {
            classify_downloads_category(&item.title).badge_label().to_string()
        } else if torrserver_core::detect_is_series(&item.title, 0) {
            "Сериал".to_string()
        } else {
            "Фильм".to_string()
        };
        let meta = format!(
            "{} • {} • сиды: {}",
            item.provider.label(),
            format_bytes(item.size_bytes),
            item.seeds
        );
        let formatted = format_share_card("🎬", &item.title, &meta, &magnet, "", &item.topic_url);
        let tg_text = format_share_card("🎬", &item.title, &meta, &magnet, "", "");
        present_share_payload(
            &c,
            &weak,
            SharePayload {
                title: item.title,
                kind_label,
                meta,
                formatted_text: formatted,
                telegram_text: tg_text,
                magnet,
                lan_url: String::new(),
                web_url: item.topic_url,
            },
        );
    });
}

fn format_share_card(
    emoji: &str,
    title: &str,
    meta: &str,
    magnet: &str,
    lan_url: &str,
    web_url: &str,
) -> String {
    let mut lines = vec![format!("{emoji} {title}")];
    if !meta.trim().is_empty() {
        lines.push(meta.to_string());
    }
    if !magnet.trim().is_empty() {
        lines.push(format!("🧲 {magnet}"));
    }
    if !lan_url.trim().is_empty() {
        lines.push(format!("📡 LAN: {lan_url}"));
    }
    if !web_url.trim().is_empty() {
        lines.push(format!("🔗 {web_url}"));
    }
    lines.join("\n")
}
