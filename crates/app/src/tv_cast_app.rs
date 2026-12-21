use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use torrserver_core::{
    percent_encode_basic, select_next_unwatched_file, DownloadSettings, TorrentNote,
};
use torrserver_infra::{discover_tv_renderers, is_dlna_connection_error, DlnaRendererDevice, LanBridgeState};
use torrserver_platform::set_clipboard_text;
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{DetailsState, DownloadsState, MainWindow};

use crate::details_state::{format_watched_files_json, now_unix_secs, parse_watched_files_json};
use crate::downloads_ui::sync_downloads_ui;
use crate::lan_bridge_app::{
    build_lan_bridge_state, ensure_lan_bridge_listener, sync_lan_bridge_state,
};
use crate::stage8_helpers::show_toast;
use crate::torrent_playback::ensure_torrent_in_matrix;
use crate::tv_remote_app::{start_tv_cast_session, TvCastStartParams};
use crate::viewmodel::AppController;

fn guess_cast_mime(name: &str) -> &'static str {
    let ext = Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "avi" => "video/x-msvideo",
        "ts" | "m2ts" => "video/mp2t",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mpg" | "mpeg" => "video/mpeg",
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        _ => "video/x-matroska",
    }
}

pub fn push_tv_cast_state_to_ui(
    ctrl: &AppController,
    ui: &MainWindow,
    cfg: &DownloadSettings,
    lan_base_url: &str,
) {
    let ds = ui.global::<DownloadsState>();
    let all_m3u = format!("{}/all.m3u", lan_base_url.trim_end_matches('/'));
    let lampa_plugin = format!("{}/lampa-sync.js", lan_base_url.trim_end_matches('/'));
    let msx_host = lan_base_url
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_end_matches('/')
        .to_string();

    let devices = ctrl
        .downloads
        .tv_devices
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let scanning = ctrl.downloads.tv_scanning.load(Ordering::Relaxed);
    let selected_idx = if devices.is_empty() {
        0
    } else {
        let pref = cfg.preferred_tv_udn.trim();
        devices
            .iter()
            .position(|d| !pref.is_empty() && (d.udn == pref || d.host_ip == pref))
            .unwrap_or(0) as i32
    };
    let labels: Vec<SharedString> = if devices.is_empty() {
        vec![SharedString::from("ТВ не выбраны (нажмите «Найти ТВ»)")]
    } else {
        devices
            .iter()
            .map(|d| SharedString::from(d.display_label()))
            .collect()
    };

    ds.set_dlna_server_enabled(cfg.dlna_server_enabled);
    ds.set_lan_bridge_all_m3u_url(SharedString::from(all_m3u));
    ds.set_lan_bridge_lampa_plugin_url(SharedString::from(lampa_plugin));
    ds.set_lan_bridge_msx_url(SharedString::from(msx_host));
    ds.set_tv_scanning(scanning);
    ds.set_has_tv_devices(!devices.is_empty());
    ds.set_selected_tv_index(selected_idx);
    ds.set_tv_device_labels(ModelRc::new(VecModel::from(labels)));
}

pub fn scan_tv_devices_async(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    announce_toast: bool,
) {
    if ctrl
        .downloads
        .tv_scanning
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let w_start = weak.clone();
    let c_start = Arc::clone(ctrl);
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_start.upgrade() {
            sync_downloads_ui(&c_start, &win);
        }
    });

    let c = Arc::clone(ctrl);
    crate::activity_traces::spawn_traced(ctrl, "Smart TV", "Поиск Smart TV (DLNA/SSDP)", "SSDP", move |scope| async move {
        let found = discover_tv_renderers(2300).await;
        let count = found.len();
        if let Ok(mut guard) = c.downloads.tv_devices.lock() { *guard = found; }
        c.downloads.tv_scanning.store(false, Ordering::SeqCst);

        if announce_toast {
            let msg = if count == 0 {
                "Smart TV с DLNA не найдены в сети. Проверьте Wi-Fi и что ТВ включён.".to_string()
            } else {
                format!("Найдено Smart TV (DLNA): {count}")
            };
            show_toast(&c.runtime, &weak, msg);
        }
        let st = if count > 0 { torrserver_core::ActivityStatus::Success } else { torrserver_core::ActivityStatus::Skipped };
        scope.finish(st, format!("Найдено ТВ: {count}"), "DLNA", "");
        let c_ui = Arc::clone(&c);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() { sync_downloads_ui(&c_ui, &win); }
        });
    });
}

fn resolve_target_tv(ctrl: &AppController) -> Option<DlnaRendererDevice> {
    let pref = ctrl
        .settings
        .lock()
        .map(|s| s.downloads.preferred_tv_udn.trim().to_string())
        .unwrap_or_default();
    let list = ctrl.downloads.tv_devices.lock().ok()?;
    if list.is_empty() {
        return None;
    }
    list.iter()
        .find(|d| !pref.is_empty() && (d.udn == pref || d.host_ip == pref))
        .or_else(|| list.first())
        .cloned()
}

async fn ensure_tv_and_lan_bridge(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
) -> Result<DlnaRendererDevice, String> {
    if !ctrl.downloads.lan_bridge.is_running() {
        let c_snap = Arc::clone(ctrl);
        let st = tokio::task::spawn_blocking(move || build_lan_bridge_state(&c_snap))
            .await
            .unwrap_or_default();
        let port = st.port;
        let dlna = st.dlna_enabled;
        ctrl.downloads.lan_bridge.update_state(st);
        ctrl.downloads
            .lan_bridge
            .sync_listener_with_dlna(true, port, dlna)
            .await
            .map_err(|e| format!("Не удалось запустить LAN-мост для ТВ: {e}"))?;
    }

    if let Some(dev) = resolve_target_tv(ctrl) {
        return Ok(dev);
    }

    let found = discover_tv_renderers(2300).await;
    if let Ok(mut guard) = ctrl.downloads.tv_devices.lock() {
        *guard = found;
    }
    let c_ui = Arc::clone(ctrl);
    let w_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_ui.upgrade() {
            sync_downloads_ui(&c_ui, &win);
        }
    });

    resolve_target_tv(ctrl).ok_or_else(|| {
        "Smart TV (DLNA) не найден в сети. Включите ТВ и проверьте общий Wi-Fi/LAN.".to_string()
    })
}

async fn start_tv_cast_with_rediscover(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    params: TvCastStartParams,
) -> Result<DlnaRendererDevice, String> {
    let prev = params.device.clone();
    match start_tv_cast_session(ctrl, weak, params.clone()).await {
        Ok(()) => Ok(prev),
        Err(err) if is_dlna_connection_error(&err) => {
            ctrl.logger.warn(format!("DLNA Cast: retry after SSDP ({err})"));
            let found = discover_tv_renderers(2300).await;
            let matched = found.iter().find(|d| !prev.udn.is_empty() && d.udn == prev.udn)
                .or_else(|| found.iter().find(|d| d.friendly_name == prev.friendly_name && d.model_name == prev.model_name))
                .or_else(|| found.iter().find(|d| d.host_ip == prev.host_ip))
                .or_else(|| found.first()).cloned();
            if let Ok(mut guard) = ctrl.downloads.tv_devices.lock() { *guard = found; }
            let (c_ui, w_ui) = (Arc::clone(ctrl), weak.clone());
            let _ = slint::invoke_from_event_loop(move || { if let Some(win) = w_ui.upgrade() { sync_downloads_ui(&c_ui, &win); } });
            let Some(fresh) = matched else { return Err(err); };
            let mut retry_params = params;
            retry_params.device = fresh.clone();
            start_tv_cast_session(ctrl, weak, retry_params).await.map(|()| fresh)
        }
        Err(err) => Err(err),
    }
}

pub fn cast_offline_to_tv_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    rec_id: String,
) {
    let rec_opt = ctrl
        .downloads
        .records
        .lock()
        .ok()
        .and_then(|l| l.iter().find(|r| r.id == rec_id).cloned());
    let Some(rec) = rec_opt else {
        show_toast(&ctrl.runtime, &weak, "Файл загрузки не найден.");
        return;
    };
    if !Path::new(&rec.save_path).is_file() {
        show_toast(&ctrl.runtime, &weak, "Файл ещё не скачан на диск.");
        return;
    }

    let c = Arc::clone(ctrl);
    crate::activity_traces::spawn_traced(ctrl, "Smart TV", format!("Отправка на ТВ: {}", rec.file_name), "DLNA", move |scope| async move {
        let tv = match ensure_tv_and_lan_bridge(&c, &weak).await {
            Ok(dev) => dev,
            Err(err) => {
                c.logger.warn(format!("DLNA Cast: {err}"));
                show_toast(&c.runtime, &weak, err.clone());
                scope.finish(torrserver_core::ActivityStatus::Error, "Smart TV недоступен", "DLNA", err);
                return;
            }
        };
        let _ = &scope;
        let url = c.downloads.lan_bridge.build_item_url(&rec.id, &rec.save_path);
        let mime = guess_cast_mime(&rec.save_path);
        let title = if rec.file_name.trim().is_empty() {
            rec.torrent_title.clone()
        } else {
            format!("{} — {}", rec.torrent_title, rec.file_name)
        };
        let poster = c.engine.backup.lock().ok().and_then(|b| {
            b.records
                .get(&rec.torrent_hash.to_ascii_lowercase())
                .and_then(|r| r.poster.clone())
        });

        let params = TvCastStartParams {
            device: tv.clone(),
            title: title.clone(),
            direct_url: url.clone(),
            direct_mime: mime.to_string(),
            poster_url: poster,
            remux_source_input: rec.save_path.clone(),
            remux_auth_header: None,
        };
        match start_tv_cast_with_rediscover(&c, &weak, params).await {
            Ok(used_tv) => {
                c.logger.info(format!("DLNA Cast -> {} ({url})", used_tv.friendly_name));
                show_toast(&c.runtime, &weak, format!("Отправлено на «{}»: {title}", used_tv.friendly_name));
            }
            Err(err) => {
                c.logger.warn(format!("DLNA Cast error: {err}"));
                show_toast(&c.runtime, &weak, err);
            }
        }
    });
}

pub fn cast_torrent_to_tv_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    hash: String,
    file_override: Option<(i32, String)>,
) {
    let h = hash.trim().to_ascii_lowercase();
    if h.is_empty() {
        return;
    }
    let c = Arc::clone(ctrl);
    let weak_spawn = weak.clone();
    ctrl.runtime.spawn(async move {
        let tv = match ensure_tv_and_lan_bridge(&c, &weak_spawn).await {
            Ok(dev) => dev,
            Err(err) => {
                c.logger.warn(format!("DLNA Cast: {err}"));
                show_toast(&c.runtime, &weak, err);
                return;
            }
        };
        let eng_cfg = c.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
        let client = c.engine.build_client(&eng_cfg);
        let (title, poster) = c
            .engine
            .find_torrent(&h)
            .map(|t| {
                let p = c.engine.backup.lock().ok().and_then(|b| {
                    b.records.get(&h).and_then(|r| r.poster.clone())
                });
                (t.title, p)
            })
            .unwrap_or_else(|| ("video.mkv".to_string(), None));

        let db = c.db.clone();
        let h_db = h.clone();
        let (note_text, mut watched_set): (String, HashSet<i32>) =
            tokio::task::spawn_blocking(move || {
                db.get_torrent_note(&h_db)
                    .ok()
                    .flatten()
                    .map(|n| (n.note, parse_watched_files_json(&n.watched_files_json)))
                    .unwrap_or_default()
            })
            .await
            .unwrap_or_default();

        let (file_id, file_name, media_title) = if let Some((fid, fname)) = file_override {
            (fid.max(1), fname.clone(), format!("{title} — {fname}"))
        } else {
            let details_opt = ensure_torrent_in_matrix(&c, &client, &h, &title).await;
            let watched_vec: Vec<i32> = watched_set.iter().copied().collect();
            if let Some(target) = details_opt
                .as_ref()
                .and_then(|d| select_next_unwatched_file(&d.files, &watched_vec))
            {
                let lbl = target
                    .episode_tag
                    .as_ref()
                    .map(|ep| format!("{title} ({ep})"))
                    .unwrap_or_else(|| target.file_name.clone());
                (target.file_id.max(1), target.file_name, lbl)
            } else if let Some(first) = details_opt.as_ref().and_then(|d| d.files.first()) {
                (first.id.max(1), first.path.clone(), title.clone())
            } else {
                (1, format!("{title}.mkv"), title.clone())
            }
        };

        // Prefer instant local disk `/offline/...` URL if this file is already downloaded.
        let offline_hit = c.downloads.records.lock().ok().and_then(|list| {
            list.iter()
                .find(|r| {
                    r.torrent_hash.eq_ignore_ascii_case(&h)
                        && r.file_id == file_id
                        && r.is_on_disk()
                        && Path::new(&r.save_path).is_file()
                })
                .cloned()
        });
        let short_name = Path::new(&file_name)
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("video.mkv");
        let (url, mime, remux_src, remux_auth) = if let Some(rec) = offline_hit {
            (
                c.downloads.lan_bridge.build_item_url(&rec.id, &rec.save_path),
                guess_cast_mime(&rec.save_path),
                rec.save_path.clone(),
                None,
            )
        } else {
            let base = c.downloads.lan_bridge.build_base_url();
            let enc = percent_encode_basic(short_name);
            let up_base = eng_cfg.effective_base_url().trim_end_matches('/').to_string();
            let auth_pass = c.engine.basic_auth_pass.lock().map(|g| g.clone()).unwrap_or_default();
            let auth = LanBridgeState::basic_auth_header(&eng_cfg.basic_auth_user, &auth_pass);
            (
                format!("{base}/stream/{enc}?link={h}&index={file_id}&play"),
                guess_cast_mime(short_name),
                format!("{up_base}/stream/{enc}?link={h}&index={file_id}&play"),
                auth,
            )
        };

        let params = TvCastStartParams {
            device: tv.clone(),
            title: media_title.clone(),
            direct_url: url.clone(),
            direct_mime: mime.to_string(),
            poster_url: poster,
            remux_source_input: remux_src,
            remux_auth_header: remux_auth,
        };
        match start_tv_cast_with_rediscover(&c, &weak, params).await {
            Ok(used_tv) => {
                watched_set.insert(file_id);
                let rec = TorrentNote {
                    hash: h.clone(),
                    note: note_text,
                    watched_files_json: format_watched_files_json(&watched_set),
                    updated_at: now_unix_secs(),
                };
                let db2 = c.db.clone();
                let c_lan = Arc::clone(&c);
                tokio::task::spawn_blocking(move || {
                    let _ = db2.upsert_torrent_note(&rec);
                    sync_lan_bridge_state(&c_lan);
                });
                let _ = client.mark_file_viewed(&h, file_id).await;
                c.logger.info(format!("DLNA Cast -> {} ({url})", used_tv.friendly_name));
                show_toast(&c.runtime, &weak, format!("Отправлено на «{}»: {media_title}", used_tv.friendly_name));
            }
            Err(err) => {
                c.logger.warn(format!("DLNA Cast error: {err}"));
                show_toast(&c.runtime, &weak, err);
            }
        }
    });
}

pub fn wire_tv_cast_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ds = ui.global::<DownloadsState>();
    let det = ui.global::<DetailsState>();

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_toggle_dlna_server(move || {
            let next = c.mutate_settings(|s| s.downloads.dlna_server_enabled = !s.downloads.dlna_server_enabled);
            let msg = if next.downloads.dlna_server_enabled {
                "Встроенный DLNA-сервер для ТВ включён."
            } else {
                "Встроенный DLNA-сервер для ТВ выключен."
            };
            show_toast(&c.runtime, &w, msg);
            ensure_lan_bridge_listener(&c, w.clone());
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_copy_lan_all_m3u_url(move || {
            let url = format!("{}/all.m3u", c.downloads.lan_bridge.build_base_url());
            let _ = set_clipboard_text(&url);
            show_toast(&c.runtime, &w, format!("Общий M3U для ТВ скопирован: {url}"));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_copy_lan_msx_url(move || {
            let base = c.downloads.lan_bridge.build_base_url();
            let host = base.trim_start_matches("http://").trim_start_matches("https://").trim_end_matches('/').to_string();
            let _ = set_clipboard_text(&host);
            show_toast(&c.runtime, &w, format!("Адрес для Media Station X скопирован: {host}"));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_scan_tv_devices(move || scan_tv_devices_async(&c, w.clone(), true));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_select_tv_device(move |idx| {
            let udn = c.downloads.tv_devices.lock().ok()
                .and_then(|l| l.get(idx.max(0) as usize).map(|d| d.udn.clone()))
                .unwrap_or_default();
            if !udn.is_empty() {
                c.mutate_settings(|s| s.downloads.preferred_tv_udn = udn);
            }
            if let Some(win) = w.upgrade() {
                sync_downloads_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ds.on_cast_offline_to_tv(move |id| cast_offline_to_tv_action(&c, w.clone(), id.to_string()));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        det.on_cast_torrent_to_tv(move |hash| cast_torrent_to_tv_action(&c, w.clone(), hash.to_string(), None));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        det.on_cast_file_to_tv(move |hash, fid, fname| {
            cast_torrent_to_tv_action(&c, w.clone(), hash.to_string(), Some((fid, fname.to_string())));
        });
    }
}
