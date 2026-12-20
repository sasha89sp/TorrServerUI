use std::sync::Arc;
use torrserver_infra::{
    cast_stream_to_renderer, download_ffmpeg_binary, pause_renderer, resume_renderer,
    seek_renderer, set_renderer_mute, set_renderer_volume, stop_renderer,
};
use torrserver_ui::slint::ComponentHandle;
use torrserver_ui::{MainWindow, TvRemoteState};

use super::{
    probe_active_session_tracks, push_tv_ui_async, read_legacy_compat_pref,
    restart_stream_with_remux, seek_tv_to, sync_tv_remote_ui, TV_LEGACY_COMPAT_KEY,
};
use crate::downloads_state::TvCastSessionState;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn wire_tv_remote_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    sync_tv_remote_ui(ctrl, ui);
    let tr = ui.global::<TvRemoteState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        tr.on_toggle_expanded(move || {
            if let Ok(mut g) = c.downloads.tv_remote.lock() {
                g.expanded = !g.expanded;
            }
            if let Some(win) = w.upgrade() {
                sync_tv_remote_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        tr.on_toggle_play_pause(move || {
            let c2 = Arc::clone(&c);
            let w2 = w.clone();
            c.runtime.spawn(async move {
                let snap = c2.downloads.tv_remote.lock().ok().and_then(|g| {
                    g.active.then(|| {
                        (
                            g.device.clone(),
                            g.transport_state == "PLAYING",
                            g.session_id.clone(),
                        )
                    })
                });
                let Some((dev, is_playing, sid)) = snap else {
                    return;
                };
                let res = if is_playing {
                    pause_renderer(&dev).await
                } else {
                    resume_renderer(&dev).await
                };
                match res {
                    Ok(()) => {
                        if let Ok(mut g) = c2.downloads.tv_remote.lock() {
                            if g.active && g.session_id == sid {
                                g.transport_state = if is_playing {
                                    "PAUSED_PLAYBACK".to_string()
                                } else {
                                    "PLAYING".to_string()
                                };
                            }
                        }
                    }
                    Err(e) => show_toast(&c2.runtime, &w2, e),
                }
                push_tv_ui_async(&c2, &w2);
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        tr.on_stop_cast(move || {
            let c2 = Arc::clone(&c);
            let w2 = w.clone();
            let dev_opt = c2.downloads.tv_remote.lock().ok().and_then(|mut g| {
                let d = g.active.then(|| g.device.clone());
                *g = TvCastSessionState::default();
                d
            });
            push_tv_ui_async(&c2, &w2);
            c.runtime.spawn(async move {
                c2.downloads.lan_bridge.stop_tv_remux().await;
                if let Some(dev) = dev_opt {
                    let _ = stop_renderer(&dev).await;
                }
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        tr.on_seek_to_secs(move |secs| {
            let c2 = Arc::clone(&c);
            let w2 = w.clone();
            c.runtime.spawn(async move {
                seek_tv_to(&c2, &w2, secs).await;
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        tr.on_seek_relative(move |delta| {
            let cur = c
                .downloads
                .tv_remote
                .lock()
                .map(|g| g.position_secs as i64)
                .unwrap_or(0);
            let target = (cur + delta as i64).max(0) as i32;
            let c2 = Arc::clone(&c);
            let w2 = w.clone();
            c.runtime.spawn(async move {
                seek_tv_to(&c2, &w2, target).await;
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        tr.on_set_volume(move |vol| {
            let v = vol.clamp(0, 100) as u8;
            let c2 = Arc::clone(&c);
            let w2 = w.clone();
            c.runtime.spawn(async move {
                let Some(dev) = c2
                    .downloads
                    .tv_remote
                    .lock()
                    .ok()
                    .and_then(|g| g.active.then(|| g.device.clone()))
                else {
                    return;
                };
                match set_renderer_volume(&dev, v).await {
                    Ok(()) => {
                        if let Ok(mut g) = c2.downloads.tv_remote.lock() {
                            g.volume = v;
                            if v > 0 {
                                g.muted = false;
                            }
                        }
                        push_tv_ui_async(&c2, &w2);
                    }
                    Err(e) => show_toast(&c2.runtime, &w2, e),
                }
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        tr.on_toggle_mute(move || {
            let c2 = Arc::clone(&c);
            let w2 = w.clone();
            c.runtime.spawn(async move {
                let Some((dev, next_mute)) = c2
                    .downloads
                    .tv_remote
                    .lock()
                    .ok()
                    .and_then(|g| g.active.then(|| (g.device.clone(), !g.muted)))
                else {
                    return;
                };
                match set_renderer_mute(&dev, next_mute).await {
                    Ok(()) => {
                        if let Ok(mut g) = c2.downloads.tv_remote.lock() {
                            g.muted = next_mute;
                        }
                        push_tv_ui_async(&c2, &w2);
                    }
                    Err(e) => show_toast(&c2.runtime, &w2, e),
                }
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        tr.on_select_audio_track(move |idx| {
            let c2 = Arc::clone(&c);
            let w2 = w.clone();
            c.runtime.spawn(async move {
                let idx_u = idx.max(0) as usize;
                let snap = c2.downloads.tv_remote.lock().ok().and_then(|g| {
                    g.active.then(|| {
                        (
                            g.position_secs,
                            g.legacy_compat_mode,
                            g.tracks.get(idx_u).map(|t| t.display_label()),
                        )
                    })
                });
                let Some((pos, legacy, lbl_opt)) = snap else {
                    return;
                };
                let lbl = lbl_opt.unwrap_or_else(|| format!("Дорожка #{}", idx_u + 1));
                restart_stream_with_remux(&c2, &w2, pos, idx_u, legacy, format!("Аудио: {lbl}"))
                    .await;
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        tr.on_toggle_legacy_compat(move || {
            let next_legacy = !read_legacy_compat_pref(&c);
            c.mutate_settings(|s| {
                s.extra.insert(
                    TV_LEGACY_COMPAT_KEY.to_string(),
                    serde_json::Value::Bool(next_legacy),
                );
            });
            let c2 = Arc::clone(&c);
            let w2 = w.clone();
            c.runtime.spawn(async move {
                let snap = c2.downloads.tv_remote.lock().ok().and_then(|mut g| {
                    g.legacy_compat_mode = next_legacy;
                    g.active.then(|| {
                        (
                            g.position_secs,
                            g.selected_audio_index,
                            g.device.clone(),
                            g.direct_url.clone(),
                            g.direct_mime.clone(),
                            g.title.clone(),
                            g.poster_url.clone(),
                            g.session_id.clone(),
                        )
                    })
                });
                push_tv_ui_async(&c2, &w2);
                let Some((pos, audio_idx, dev, d_url, d_mime, title, poster, sid)) = snap else {
                    return;
                };
                if next_legacy {
                    restart_stream_with_remux(
                        &c2,
                        &w2,
                        pos,
                        audio_idx,
                        true,
                        "Режим «Старый ТВ» (MPEG-TS + AAC стерео)".to_string(),
                    )
                    .await;
                } else {
                    c2.downloads.lan_bridge.stop_tv_remux().await;
                    if let Ok(mut g) = c2.downloads.tv_remote.lock() {
                        if g.active && g.session_id == sid {
                            g.using_remux = false;
                            g.remux_offset_secs = 0;
                            g.status_hint = "Прямой поток DLNA".to_string();
                        }
                    }
                    push_tv_ui_async(&c2, &w2);
                    if let Err(e) = cast_stream_to_renderer(
                        &dev,
                        &d_url,
                        &title,
                        &d_mime,
                        poster.as_deref(),
                        false,
                    )
                    .await
                    {
                        show_toast(&c2.runtime, &w2, e);
                    } else if pos > 3 {
                        let _ = seek_renderer(&dev, pos).await;
                    }
                }
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        tr.on_rescan_audio_tracks(move || {
            let c2 = Arc::clone(&c);
            let w2 = w.clone();
            c.runtime.spawn(async move {
                let sid = c2
                    .downloads
                    .tv_remote
                    .lock()
                    .ok()
                    .map(|g| g.session_id.clone())
                    .unwrap_or_default();
                if !sid.is_empty() {
                    probe_active_session_tracks(&c2, &w2, &sid).await;
                }
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        tr.on_install_ffmpeg(move || {
            let already = c
                .downloads
                .tv_remote
                .lock()
                .map(|g| g.ffmpeg_installing)
                .unwrap_or(false);
            if already {
                return;
            }
            if let Ok(mut g) = c.downloads.tv_remote.lock() {
                g.ffmpeg_installing = true;
                g.status_hint = "Загрузка FFmpeg для ТВ...".to_string();
            }
            push_tv_ui_async(&c, &w);
            let c2 = Arc::clone(&c);
            let w2 = w.clone();
            c.runtime.spawn(async move {
                let dir = c2.storage.paths.ffmpeg_dir();
                let res = download_ffmpeg_binary(&dir, None, |_, _, _| {}).await;
                let sid = {
                    let Ok(mut g) = c2.downloads.tv_remote.lock() else {
                        return;
                    };
                    g.ffmpeg_installing = false;
                    match &res {
                        Ok((_, ver)) => g.status_hint = format!("FFmpeg {ver} установлен"),
                        Err(e) => g.status_hint = e.clone(),
                    }
                    g.session_id.clone()
                };
                match res {
                    Ok((_, ver)) => {
                        show_toast(
                            &c2.runtime,
                            &w2,
                            format!("FFmpeg {ver} установлен — анализируем дорожки..."),
                        );
                        if !sid.is_empty() {
                            probe_active_session_tracks(&c2, &w2, &sid).await;
                        }
                    }
                    Err(err) => {
                        show_toast(&c2.runtime, &w2, err);
                    }
                }
                push_tv_ui_async(&c2, &w2);
            });
        });
    }
}
