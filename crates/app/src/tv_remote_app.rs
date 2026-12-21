use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use torrserver_infra::{
    cast_stream_to_renderer, find_ffmpeg_binary, format_dlna_hms, get_renderer_position_info,
    get_renderer_volume, needs_aac_transcode_for_tv, probe_media_tracks, seek_renderer,
    DlnaRendererDevice, TvRemuxSpec,
};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, TvAudioTrackRow, TvRemoteState};

use crate::downloads_state::TvCastSessionState;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

#[path = "tv_remote_callbacks.rs"]
mod tv_remote_callbacks;
pub use tv_remote_callbacks::wire_tv_remote_callbacks;

pub(crate) const TV_LEGACY_COMPAT_KEY: &str = "tv_legacy_compat";

#[derive(Clone)]
pub struct TvCastStartParams {
    pub device: DlnaRendererDevice,
    pub title: String,
    pub direct_url: String,
    pub direct_mime: String,
    pub poster_url: Option<String>,
    pub remux_source_input: String,
    pub remux_auth_header: Option<String>,
}

pub(crate) fn read_legacy_compat_pref(ctrl: &AppController) -> bool {
    ctrl.settings
        .lock()
        .ok()
        .and_then(|s| s.extra.get(TV_LEGACY_COMPAT_KEY).and_then(|v| v.as_bool()))
        .unwrap_or(false)
}

fn build_remux_spec(
    sess: &TvCastSessionState,
    ffmpeg_exe: PathBuf,
    start_secs: u64,
    audio_idx: usize,
) -> TvRemuxSpec {
    let codec = sess
        .tracks
        .get(audio_idx)
        .map(|t| t.codec.as_str())
        .unwrap_or("");
    let transcode_aac =
        sess.legacy_compat_mode || needs_aac_transcode_for_tv(codec, sess.legacy_compat_mode);
    TvRemuxSpec {
        session_id: sess.session_id.clone(),
        generation: sess.generation,
        ffmpeg_exe,
        source_input: sess.remux_source_input.clone(),
        auth_header: sess.remux_auth_header.clone(),
        start_secs,
        audio_index: Some(audio_idx),
        transcode_aac,
    }
}

pub fn sync_tv_remote_ui(ctrl: &AppController, ui: &MainWindow) {
    let ffmpeg_avail = find_ffmpeg_binary(&ctrl.storage.paths.ffmpeg_dir()).is_some();
    let snap = ctrl
        .downloads
        .tv_remote
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let state = ui.global::<TvRemoteState>();
    state.set_active(snap.active);
    state.set_expanded(snap.expanded);
    state.set_device_name(SharedString::from(snap.device.friendly_name.as_str()));
    state.set_title(SharedString::from(snap.title.as_str()));
    state.set_transport_state(SharedString::from(snap.transport_state.as_str()));
    state.set_is_playing(snap.transport_state == "PLAYING");
    state.set_is_paused(snap.transport_state == "PAUSED_PLAYBACK");
    state.set_is_buffering(snap.transport_state == "TRANSITIONING");
    state.set_position_secs(snap.position_secs.min(i32::MAX as u64) as i32);
    state.set_duration_secs(snap.duration_secs.min(i32::MAX as u64) as i32);
    state.set_position_text(SharedString::from(format_dlna_hms(snap.position_secs)));
    state.set_duration_text(SharedString::from(if snap.duration_secs > 0 {
        format_dlna_hms(snap.duration_secs)
    } else {
        "--:--:--".to_string()
    }));
    state.set_volume(snap.volume as i32);
    state.set_muted(snap.muted);
    state.set_legacy_compat_mode(snap.legacy_compat_mode);
    state.set_remux_active(snap.using_remux);
    state.set_ffmpeg_available(ffmpeg_avail);
    state.set_ffmpeg_installing(snap.ffmpeg_installing);
    state.set_probing_tracks(snap.probing_tracks);
    state.set_selected_audio_index(snap.selected_audio_index as i32);
    let sel_lbl = snap
        .tracks
        .get(snap.selected_audio_index)
        .map(|t| t.display_label())
        .unwrap_or_else(|| "По умолчанию".to_string());
    state.set_selected_audio_label(SharedString::from(sel_lbl));
    let rows: Vec<TvAudioTrackRow> = snap
        .tracks
        .iter()
        .map(|t| TvAudioTrackRow {
            index: t.audio_index as i32,
            label: SharedString::from(t.display_label()),
            selected: t.audio_index == snap.selected_audio_index,
        })
        .collect();
    state.set_audio_tracks(ModelRc::new(VecModel::from(rows)));
    state.set_status_hint(SharedString::from(snap.status_hint.as_str()));
}

pub(crate) fn push_tv_ui_async(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            sync_tv_remote_ui(&c, &win);
        }
    });
}

pub async fn start_tv_cast_session(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    params: TvCastStartParams,
) -> Result<(), String> {
    let legacy = read_legacy_compat_pref(ctrl);
    let ffmpeg_opt = find_ffmpeg_binary(&ctrl.storage.paths.ffmpeg_dir());
    let session_id = format!(
        "tv_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(1)
    );
    let mut initial = TvCastSessionState {
        active: true,
        expanded: false,
        session_id: session_id.clone(),
        generation: 1,
        device: params.device.clone(),
        title: params.title.clone(),
        direct_url: params.direct_url.clone(),
        direct_mime: params.direct_mime.clone(),
        poster_url: params.poster_url.clone(),
        remux_source_input: params.remux_source_input.clone(),
        remux_auth_header: params.remux_auth_header.clone(),
        using_remux: false,
        legacy_compat_mode: legacy,
        remux_offset_secs: 0,
        position_secs: 0,
        duration_secs: 0,
        transport_state: "TRANSITIONING".to_string(),
        volume: 25,
        muted: false,
        selected_audio_index: 0,
        tracks: Vec::new(),
        probing_tracks: ffmpeg_opt.is_some(),
        ffmpeg_installing: false,
        status_hint: String::new(),
    };

    if legacy {
        if let Some(ref exe) = ffmpeg_opt {
            initial.using_remux = true;
            let spec = build_remux_spec(&initial, exe.clone(), 0, 0);
            let remux_url = ctrl.downloads.lan_bridge.set_tv_remux_session(spec);
            cast_stream_to_renderer(
                &params.device,
                &remux_url,
                &params.title,
                "video/mp2t",
                params.poster_url.as_deref(),
                true,
            )
            .await?;
            initial.status_hint = "Совместимый поток TS/AAC для старых ТВ".to_string();
        } else {
            ctrl.downloads.lan_bridge.clear_tv_remux_sync();
            cast_stream_to_renderer(
                &params.device,
                &params.direct_url,
                &params.title,
                &params.direct_mime,
                params.poster_url.as_deref(),
                false,
            )
            .await?;
            initial.status_hint =
                "Установите FFmpeg в «Дорожки / ТВ» для режима Старый ТВ".to_string();
        }
    } else {
        ctrl.downloads.lan_bridge.clear_tv_remux_sync();
        cast_stream_to_renderer(
            &params.device,
            &params.direct_url,
            &params.title,
            &params.direct_mime,
            params.poster_url.as_deref(),
            false,
        )
        .await?;
    }

    initial.transport_state = "PLAYING".to_string();
    if let Ok(mut guard) = ctrl.downloads.tv_remote.lock() {
        *guard = initial;
    }
    push_tv_ui_async(ctrl, weak);

    let c_meta = Arc::clone(ctrl);
    let w_meta = weak.clone();
    let sid_meta = session_id.clone();
    let dev_meta = params.device;
    ctrl.runtime.spawn(async move {
        if let Ok((vol, muted)) = get_renderer_volume(&dev_meta).await {
            if let Ok(mut g) = c_meta.downloads.tv_remote.lock() {
                if g.active && g.session_id == sid_meta {
                    g.volume = vol;
                    g.muted = muted;
                }
            }
            push_tv_ui_async(&c_meta, &w_meta);
        }
        probe_active_session_tracks(&c_meta, &w_meta, &sid_meta).await;
    });
    Ok(())
}

pub(crate) async fn probe_active_session_tracks(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    session_id: &str,
) {
    let Some(exe) = find_ffmpeg_binary(&ctrl.storage.paths.ffmpeg_dir()) else {
        if let Ok(mut g) = ctrl.downloads.tv_remote.lock() {
            if g.session_id == session_id {
                g.probing_tracks = false;
            }
        }
        push_tv_ui_async(ctrl, weak);
        return;
    };
    let (src, auth) = {
        let Ok(mut g) = ctrl.downloads.tv_remote.lock() else { return; };
        if !g.active || g.session_id != session_id {
            return;
        }
        g.probing_tracks = true;
        (g.remux_source_input.clone(), g.remux_auth_header.clone())
    };
    push_tv_ui_async(ctrl, weak);

    let res = probe_media_tracks(&exe, &src, auth.as_deref()).await;
    if let Ok(mut g) = ctrl.downloads.tv_remote.lock() {
        if g.active && g.session_id == session_id {
            g.probing_tracks = false;
            if let Ok(info) = res {
                if info.duration_secs > 0 {
                    g.duration_secs = info.duration_secs;
                }
                if !info.audio_tracks.is_empty() {
                    let def_idx = info
                        .audio_tracks
                        .iter()
                        .position(|t| t.is_default)
                        .unwrap_or(0);
                    if !g.using_remux {
                        g.selected_audio_index = def_idx;
                    }
                    g.tracks = info.audio_tracks;
                }
            }
        }
    }
    push_tv_ui_async(ctrl, weak);
}

pub(crate) async fn restart_stream_with_remux(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    target_secs: u64,
    audio_idx: usize,
    force_legacy_compat: bool,
    hint: String,
) {
    let Some(exe) = find_ffmpeg_binary(&ctrl.storage.paths.ffmpeg_dir()) else {
        show_toast(
            &ctrl.runtime,
            weak,
            "Установите FFmpeg в панели пульта («Дорожки / ТВ»), чтобы менять дорожку или режим Старый ТВ.",
        );
        return;
    };
    let (dev, title, poster, remux_url, sid) = {
        let Ok(mut g) = ctrl.downloads.tv_remote.lock() else { return; };
        if !g.active {
            return;
        }
        g.generation = g.generation.saturating_add(1);
        g.using_remux = true;
        g.legacy_compat_mode = force_legacy_compat;
        g.selected_audio_index = audio_idx;
        g.remux_offset_secs = target_secs;
        g.position_secs = target_secs;
        g.transport_state = "TRANSITIONING".to_string();
        g.status_hint = hint;
        let spec = build_remux_spec(&g, exe, target_secs, audio_idx);
        let url = ctrl.downloads.lan_bridge.set_tv_remux_session(spec);
        (
            g.device.clone(),
            g.title.clone(),
            g.poster_url.clone(),
            url,
            g.session_id.clone(),
        )
    };
    push_tv_ui_async(ctrl, weak);

    match cast_stream_to_renderer(&dev, &remux_url, &title, "video/mp2t", poster.as_deref(), true)
        .await
    {
        Ok(()) => {
            if let Ok(mut g) = ctrl.downloads.tv_remote.lock() {
                if g.active && g.session_id == sid {
                    g.transport_state = "PLAYING".to_string();
                }
            }
        }
        Err(err) => {
            if let Ok(mut g) = ctrl.downloads.tv_remote.lock() {
                if g.active && g.session_id == sid {
                    g.status_hint = err.clone();
                }
            }
            show_toast(&ctrl.runtime, weak, err);
        }
    }
    push_tv_ui_async(ctrl, weak);
}

pub(crate) async fn seek_tv_to(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, raw_secs: i32) {
    let target_u64 = raw_secs.max(0) as u64;
    let (dev, sid, using_remux, target_clamped, audio_idx, legacy, tracks) = {
        let Ok(mut g) = ctrl.downloads.tv_remote.lock() else { return; };
        if !g.active {
            return;
        }
        let clamped = if g.duration_secs > 0 {
            target_u64.min(g.duration_secs.saturating_sub(2))
        } else {
            target_u64
        };
        g.position_secs = clamped;
        g.status_hint = format!("Перемотка на {}...", format_dlna_hms(clamped));
        (
            g.device.clone(),
            g.session_id.clone(),
            g.using_remux,
            clamped,
            g.selected_audio_index,
            g.legacy_compat_mode,
            g.tracks.clone(),
        )
    };
    push_tv_ui_async(ctrl, weak);

    if using_remux {
        let tr_lbl = tracks
            .get(audio_idx)
            .map(|t| t.display_label())
            .unwrap_or_else(|| format!("Дорожка #{}", audio_idx + 1));
        let hint = if legacy {
            format!("Старый ТВ (TS/AAC) • {tr_lbl}")
        } else {
            format!("Поток FFmpeg • {tr_lbl}")
        };
        restart_stream_with_remux(ctrl, weak, target_clamped, audio_idx, legacy, hint).await;
        return;
    }

    match seek_renderer(&dev, target_clamped).await {
        Ok(()) => {
            if let Ok(mut g) = ctrl.downloads.tv_remote.lock() {
                if g.active && g.session_id == sid {
                    g.position_secs = target_clamped;
                    g.status_hint.clear();
                }
            }
            push_tv_ui_async(ctrl, weak);
        }
        Err(err) => {
            if find_ffmpeg_binary(&ctrl.storage.paths.ffmpeg_dir()).is_some() {
                show_toast(
                    &ctrl.runtime,
                    weak,
                    "ТВ не принял прямую перемотку — переключено на совместимый поток FFmpeg",
                );
                restart_stream_with_remux(
                    ctrl,
                    weak,
                    target_clamped,
                    audio_idx,
                    legacy,
                    "Перемотка через FFmpeg-поток".to_string(),
                )
                .await;
            } else {
                if let Ok(mut g) = ctrl.downloads.tv_remote.lock() {
                    if g.active && g.session_id == sid {
                        g.status_hint =
                            "ТВ отклонил перемотку — установите FFmpeg в «Дорожки / ТВ»".to_string();
                    }
                }
                push_tv_ui_async(ctrl, weak);
                show_toast(&ctrl.runtime, weak, err);
            }
        }
    }
}

pub fn start_tv_remote_poller(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(1200)).await;
            let wake_on = c.settings.lock().map(|s| s.downloads.wake_lock_enabled).unwrap_or(true);
            c.downloads.update_wake_lock(wake_on);
            let snap = c.downloads.tv_remote.lock().ok().and_then(|g| {
                if g.active {
                    Some((
                        g.session_id.clone(),
                        g.generation,
                        g.device.clone(),
                        g.using_remux,
                        g.remux_offset_secs,
                        g.duration_secs,
                        g.position_secs,
                    ))
                } else {
                    None
                }
            });
            let Some((sid, gen_id, dev, using_remux, offset, prev_dur, prev_pos)) = snap else {
                continue;
            };
            let Ok(info) = get_renderer_position_info(&dev).await else {
                continue;
            };
            let mut changed = false;
            if let Ok(mut g) = c.downloads.tv_remote.lock() {
                if g.active && g.session_id == sid && g.generation == gen_id {
                    let eff_pos = if using_remux {
                        offset.saturating_add(info.rel_secs)
                    } else if info.rel_secs > 0 {
                        info.rel_secs
                    } else {
                        prev_pos
                    };
                    if eff_pos != g.position_secs {
                        g.position_secs = eff_pos;
                        changed = true;
                    }
                    if prev_dur == 0 && info.track_secs > 0 {
                        g.duration_secs = info.track_secs;
                        changed = true;
                    }
                    if !info.transport_state.is_empty() && info.transport_state != g.transport_state {
                        g.transport_state = info.transport_state;
                        changed = true;
                    }
                }
            }
            if changed {
                push_tv_ui_async(&c, &weak);
            }
        }
    });
}
