//! Core runtime bridge for the embedded `libmpv` player (Option B: Hardware GPU on desktop,
//! adaptive dirty-flagged Software RGBA fallback / Android), playlist auto-advance, and sync.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use torrserver_core::{
    format_player_time, PlaybackPosition, PlayerPlaylistEntry, PlayerRenderMode,
};
use torrserver_platform::{EmbeddedOpenOptions, EmbeddedPlayerSession, EmbeddedRenderBackend};
use torrserver_ui::slint::{self, ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, SharedString};
use torrserver_ui::{EmbeddedPlayerState, MainWindow};

use crate::details_state::now_unix_secs;
use crate::embedded_player_cmds::{
    apply_player_cmd, push_bookmarks_to_ui, push_playlist_to_ui, push_stats_and_cache,
    push_tracks_chapters_devices, LocalUiToggles, PlayerCmd,
};
use crate::embedded_player_gpu::{destroy_gpu_child_on_ui_thread, sync_gpu_viewport_on_ui_thread};
use crate::episode_sync::recompute_card_play_label;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub(crate) struct ActiveMeta {
    pub target: String, pub title: String, pub hash: String, pub file_id: i32,
    pub is_series_hint: bool, pub last_pos_secs: u64, pub playlist: Vec<PlayerPlaylistEntry>,
    pub repeat_mode: i32, pub shuffle: bool, pub stop_after_current: bool,
    pub viewport_w: i32, pub viewport_h: i32, pub scale_factor: f32,
    pub auto_hide_osd_secs: u32, pub last_activity: Instant, pub hud_visible: bool,
}

pub(crate) struct ActiveSessionHandle {
    pub tx: mpsc::Sender<PlayerCmd>,
    pub stop: Arc<AtomicBool>,
    pub meta: Arc<Mutex<ActiveMeta>>,
}

static ACTIVE_PLAYER: OnceLock<Mutex<Option<ActiveSessionHandle>>> = OnceLock::new();
static SHUFFLE_SEED: AtomicUsize = AtomicUsize::new(0x9E37_79B9);

pub(crate) fn active_slot() -> &'static Mutex<Option<ActiveSessionHandle>> {
    ACTIVE_PLAYER.get_or_init(|| Mutex::new(None))
}

pub fn sync_and_wire_embedded_player(ctrl: &Arc<AppController>, ui: &MainWindow) {
    crate::embedded_player_wire::sync_and_wire_embedded_player(ctrl, ui);
}

pub fn stop_embedded_player_if_running() {
    if let Ok(mut guard) = active_slot().lock() {
        if let Some(handle) = guard.take() {
            handle.stop.store(true, Ordering::SeqCst);
            let _ = handle.tx.send(PlayerCmd::Close);
        }
    }
}

pub(crate) fn send_cmd(cmd: PlayerCmd) {
    if let Ok(guard) = active_slot().lock() {
        if let Some(handle) = guard.as_ref() { let _ = handle.tx.send(cmd); }
    }
}

pub(crate) fn note_osd_activity() {
    if let Ok(guard) = active_slot().lock() {
        if let Some(handle) = guard.as_ref() {
            if let Ok(mut m) = handle.meta.lock() { m.last_activity = Instant::now(); m.hud_visible = true; }
        }
    }
}

pub(crate) fn update_viewport_size(w: i32, h: i32) {
    if let Ok(guard) = active_slot().lock() {
        if let Some(handle) = guard.as_ref() {
            if let Ok(mut m) = handle.meta.lock() { m.viewport_w = w.clamp(320, 3840); m.viewport_h = h.clamp(180, 2160); }
        }
    }
}

pub(crate) fn step_playlist(weak: &slint::Weak<MainWindow>, dir: i32) {
    let next_opt = active_slot().lock().ok().and_then(|g| {
        let h = g.as_ref()?;
        let m = h.meta.lock().ok()?;
        if m.playlist.is_empty() {
            return None;
        }
        let cur_idx = m.playlist.iter().position(|e| e.file_id == m.file_id).unwrap_or(0) as i32;
        let len = m.playlist.len() as i32;
        let next_idx = if m.shuffle && len > 1 {
            let mut x = SHUFFLE_SEED.fetch_add(1, Ordering::Relaxed)
                .wrapping_add(now_unix_secs().unsigned_abs() as usize);
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let step = (x % ((len - 1) as usize)) as i32 + 1;
            (cur_idx + step).rem_euclid(len)
        } else {
            let candidate = cur_idx + dir;
            if m.repeat_mode == 2 {
                candidate.rem_euclid(len)
            } else if candidate < 0 || candidate >= len {
                return None;
            } else {
                candidate
            }
        };
        let entry = m.playlist.get(next_idx as usize)?.clone();
        Some((entry, m.playlist.clone()))
    });
    if let Some((entry, list)) = next_opt {
        apply_playlist_switch(weak, entry, list);
    }
}

pub(crate) fn switch_playlist_to_file(weak: &slint::Weak<MainWindow>, file_id: i32) {
    let found = active_slot().lock().ok().and_then(|g| {
        let h = g.as_ref()?;
        let m = h.meta.lock().ok()?;
        let entry = m.playlist.iter().find(|e| e.file_id == file_id)?.clone();
        Some((entry, m.playlist.clone()))
    });
    if let Some((entry, list)) = found {
        apply_playlist_switch(weak, entry, list);
    }
}

fn apply_playlist_switch(
    weak: &slint::Weak<MainWindow>,
    entry: PlayerPlaylistEntry,
    list: Vec<PlayerPlaylistEntry>,
) {
    if let Ok(g) = active_slot().lock() {
        if let Some(h) = g.as_ref() {
            if let Ok(mut m) = h.meta.lock() {
                m.file_id = entry.file_id;
                m.title = entry.title.clone();
                m.target = entry.target.clone();
                m.last_pos_secs = 0;
            }
            let _ = h.tx.send(PlayerCmd::LoadUrl {
                url: entry.target,
                title: entry.title.clone(),
                file_id: entry.file_id,
            });
        }
    }
    push_playlist_to_ui(weak, &list, entry.file_id, "");
    let w_ui = weak.clone();
    let t = entry.title;
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_ui.upgrade() {
            win.global::<EmbeddedPlayerState>().set_title(SharedString::from(t));
        }
    });
}

pub(crate) fn refresh_bookmarks_async(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    hash: &str,
    file_id: i32,
) {
    let db = ctrl.db.clone();
    let h = hash.to_string();
    let w = weak.clone();
    ctrl.runtime.spawn(async move {
        if let Ok(Ok(list)) = tokio::task::spawn_blocking(move || db.list_player_bookmarks(&h, file_id)).await {
            push_bookmarks_to_ui(&w, list);
        }
    });
}

pub fn play_in_embedded_player(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    target: String,
    title: String,
    hash: String,
    file_id: i32,
    is_series_hint: bool,
    start_secs: Option<u64>,
    playlist: Vec<PlayerPlaylistEntry>,
) -> Result<(), String> {
    let p_cfg = ctrl.settings.lock().map(|s| s.player.clone()).unwrap_or_default();
    let render_mode = PlayerRenderMode::from_setting(&p_cfg.render_mode);
    let remember_pos = p_cfg.remember_position;
    let eff_start = if remember_pos { start_secs } else { None };
    let parent_hwnd = ctrl.os_ctx.hwnd();

    let want_gpu = match render_mode {
        PlayerRenderMode::HardwareGpu => true,
        PlayerRenderMode::Software => false,
        PlayerRenderMode::Auto => !cfg!(target_os = "android"),
    };
    // Desktop GPU playback runs in its own standalone top-level window (wid = 0)
    // to prevent Win32/DXGI child-HWND deadlocks from freezing the main Slint UI.
    let is_standalone_desktop = !cfg!(target_os = "android") && want_gpu;
    let effective_parent_hwnd = if is_standalone_desktop { 0 } else { parent_hwnd };
    let precreated_child_hwnd = 0;
    let auth_header = ctrl.settings.lock().ok().and_then(|s| {
        let pass = ctrl.engine.basic_auth_pass.lock().ok().map(|p| p.clone()).unwrap_or_default();
        torrserver_infra::LanBridgeState::basic_auth_header(&s.engine.basic_auth_user, &pass)
    });
    let session = match EmbeddedPlayerSession::open(EmbeddedOpenOptions {
        target: &target,
        media_title: Some(&title),
        start_secs: eff_start,
        render_mode,
        parent_hwnd: effective_parent_hwnd,
        precreated_child_hwnd,
        volume_boost_max: p_cfg.volume_boost_max,
        auth_header: auth_header.as_deref(),
    }) {
        Ok(s) => s,
        Err(e) => {
            destroy_gpu_child_on_ui_thread(precreated_child_hwnd);
            return Err(e);
        }
    };
    let backend = session.backend();
    let is_gpu = backend == EmbeddedRenderBackend::HardwareGpu;
    stop_embedded_player_if_running();

    let (tx, rx) = mpsc::channel::<PlayerCmd>();
    let stop = Arc::new(AtomicBool::new(false));
    let meta = Arc::new(Mutex::new(ActiveMeta {
        target: target.clone(),
        title: title.clone(),
        hash: hash.trim().to_ascii_lowercase(),
        file_id: file_id.max(1),
        is_series_hint,
        last_pos_secs: eff_start.unwrap_or(0),
        playlist: playlist.clone(),
        repeat_mode: 0,
        shuffle: false,
        stop_after_current: false,
        viewport_w: 960,
        viewport_h: 540,
        scale_factor: 1.0,
        auto_hide_osd_secs: p_cfg.auto_hide_osd_secs,
        last_activity: Instant::now(),
        hud_visible: true,
    }));

    if let Ok(mut guard) = active_slot().lock() {
        *guard = Some(ActiveSessionHandle { tx, stop: Arc::clone(&stop), meta: Arc::clone(&meta) });
    }

    if is_standalone_desktop {
        show_toast(
            &ctrl.runtime,
            weak,
            format!("Плеер открыт в отдельном окне: {title}"),
        );
    } else {
        let w_open = weak.clone();
        let title_ui = title.clone();
        let url_ui = target.clone();
        let meta_scale = Arc::clone(&meta);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_open.upgrade() {
                let sf = win.window().scale_factor().max(1.0);
                if let Ok(mut m) = meta_scale.lock() {
                    m.scale_factor = sf;
                }
                let st = win.global::<EmbeddedPlayerState>();
                st.set_open(true); st.set_playing(true); st.set_muted(false);
                st.set_playback_error(false);
                st.set_is_gpu_mode(is_gpu);
                st.set_render_backend_label(SharedString::from(backend.label()));
                st.set_has_frame(false); st.set_hud_visible(true);
                st.set_title(SharedString::from(title_ui));
                st.set_source_url(SharedString::from(url_ui));
                st.set_position_secs(eff_start.unwrap_or(0) as f32);
                st.set_position_text(SharedString::from(format_player_time(eff_start.unwrap_or(0))));
                st.set_duration_secs(0.0); st.set_duration_text(SharedString::from("00:00"));
                st.set_status_note(SharedString::from(if is_gpu {
                    "Аппаратный GPU-поток (vo=gpu) запущен..."
                } else {
                    "Буферизация видеопотока (libmpv SW)..."
                }));
                sync_gpu_viewport_on_ui_thread(&win);
            }
        });
    }

    push_playlist_to_ui(weak, &playlist, file_id.max(1), "");
    refresh_bookmarks_async(ctrl, weak, &hash, file_id.max(1));

    spawn_render_loop(Arc::clone(ctrl), weak.clone(), session, rx, stop, meta, hash, remember_pos)
}

fn spawn_render_loop(
    ctrl: Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    mut session: EmbeddedPlayerSession,
    rx: mpsc::Receiver<PlayerCmd>,
    stop: Arc<AtomicBool>,
    meta: Arc<Mutex<ActiveMeta>>,
    hash: String,
    remember_pos: bool,
) -> Result<(), String> {
    let h_norm = hash.trim().to_ascii_lowercase();
    let is_gpu = session.backend() == EmbeddedRenderBackend::HardwareGpu;
    std::thread::Builder::new()
        .name("asrx-embedded-mpv".to_string())
        .spawn(move || {
            let mut rgba = Vec::new();
            let mut toggles = LocalUiToggles::default();
            let mut last_saved = Instant::now();
            let mut last_saved_pos: u64 = 0;
            let mut last_meta_poll = Instant::now() - Duration::from_secs(10);
            let mut last_stats_poll = Instant::now() - Duration::from_secs(10);

            let started_at = Instant::now();
            let mut had_playback = false;
            let mut got_sw_frame = false;
            let mut ended_with_error = false;

            ctrl.logger.info(format!("Embedded player loop started (gpu={is_gpu}, hash={h_norm})"));
            loop {
                if stop.load(Ordering::Relaxed) || session.poll_shutdown_requested() {
                    ctrl.logger.info("Embedded player shutdown/close requested — terminating session");
                    break;
                }
                while let Ok(cmd) = rx.try_recv() {
                    if matches!(cmd, PlayerCmd::Close) { stop.store(true, Ordering::SeqCst); break; }
                    if let Ok(mut m) = meta.lock() {
                        m.last_activity = Instant::now();
                    }
                    if let PlayerCmd::LoadUrl { .. } = &cmd {
                        last_meta_poll = Instant::now() - Duration::from_secs(10);
                        had_playback = false;
                    }
                    if let Some(msg) = apply_player_cmd(&mut session, &mut toggles, cmd) {
                        show_toast(&ctrl.runtime, &weak, msg);
                    }
                }
                if stop.load(Ordering::Relaxed) { break; }

                let (pos_f, dur_f) = session.position_and_duration();
                if dur_f > 0.5 || pos_f > 1.0 {
                    had_playback = true;
                }
                let pos_secs = pos_f.max(0.0) as u64;
                let dur_secs = dur_f.max(0.0) as u64;
                let (fid, is_series, vw, vh, scale_factor, auto_hide_secs, hud_now) = meta.lock().map(|mut m| {
                    m.last_pos_secs = pos_secs;
                    if !toggles.paused && m.auto_hide_osd_secs > 0 && m.hud_visible
                        && m.last_activity.elapsed() >= Duration::from_secs(u64::from(m.auto_hide_osd_secs))
                    {
                        m.hud_visible = false;
                    }
                    (m.file_id, m.is_series_hint, m.viewport_w, m.viewport_h, m.scale_factor.max(1.0), m.auto_hide_osd_secs, m.hud_visible)
                }).unwrap_or((1, false, 960, 540, 1.0, 0, true));

                let frame_opt = if !is_gpu && session.has_new_sw_frame() {
                    let rw = (vw.clamp(320, 1280) & !1) as u32;
                    let rh = (vh.clamp(180, 720) & !1) as u32;
                    session.render_rgba(rw, rh, &mut rgba).then(|| {
                        got_sw_frame = true;
                        SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&rgba, rw, rh)
                    })
                } else {
                    None
                };
                if cfg!(target_os = "android") && !is_gpu && !got_sw_frame && !had_playback
                    && started_at.elapsed() >= Duration::from_secs(10)
                {
                    ended_with_error = true;
                    break;
                }

                let w_ui = weak.clone();
                let meta_sf = Arc::clone(&meta);
                let playing = !toggles.paused;
                let muted = toggles.muted;
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_ui.upgrade() {
                        let sf = win.window().scale_factor().max(1.0);
                        if (sf - scale_factor).abs() > 0.01 {
                            if let Ok(mut m) = meta_sf.lock() { m.scale_factor = sf; }
                        }
                        let st = win.global::<EmbeddedPlayerState>();
                        if !st.get_open() { return; }
                        if auto_hide_secs > 0 && st.get_hud_visible() != hud_now && !st.get_drawer_open() && !st.get_playback_error() {
                            st.set_hud_visible(hud_now);
                        }
                        if is_gpu { sync_gpu_viewport_on_ui_thread(&win); }
                        if let Some(buf) = frame_opt {
                            st.set_frame(Image::from_rgba8(buf));
                            st.set_has_frame(true);
                        }
                        st.set_playing(playing);
                        st.set_muted(muted);
                        st.set_position_secs(pos_f as f32);
                        st.set_duration_secs(dur_f as f32);
                        st.set_position_text(SharedString::from(format_player_time(pos_secs)));
                        st.set_duration_text(SharedString::from(format_player_time(dur_secs)));
                    }
                });

                if last_meta_poll.elapsed() >= Duration::from_secs(2) {
                    last_meta_poll = Instant::now();
                    push_tracks_chapters_devices(&weak, &session, toggles.secondary_sub_id);
                }
                if last_stats_poll.elapsed() >= Duration::from_millis(800) {
                    last_stats_poll = Instant::now();
                    push_stats_and_cache(&weak, &session, dur_f);
                }

                if remember_pos && pos_secs >= 5 && last_saved.elapsed() >= Duration::from_secs(5) && pos_secs.abs_diff(last_saved_pos) >= 3 {
                    last_saved = Instant::now();
                    last_saved_pos = pos_secs;
                    persist_position(&ctrl, &weak, &h_norm, fid, is_series, pos_secs, dur_secs);
                }

                if session.is_eof() {
                    if !had_playback && started_at.elapsed() < Duration::from_secs(12) && dur_f <= 0.0 && pos_f < 1.0 {
                        ended_with_error = true;
                        break;
                    }
                    let (rep, stop_after, has_next) = meta.lock().map(|m| (m.repeat_mode, m.stop_after_current, m.playlist.len() > 1)).unwrap_or((0, false, false));
                    if rep == 1 {
                        session.seek_abs(0.0);
                        session.set_paused(false);
                    } else if !stop_after && has_next {
                        step_playlist(&weak, 1);
                    } else {
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(if toggles.paused || is_gpu { 60 } else { 24 }));
            }

            let (pos_f, dur_f) = session.position_and_duration();
            if remember_pos && pos_f >= 5.0 {
                let (fid, is_series) = meta.lock().map(|m| (m.file_id, m.is_series_hint)).unwrap_or((1, false));
                persist_position(&ctrl, &weak, &h_norm, fid, is_series, pos_f as u64, dur_f as u64);
            }
            if !ended_with_error { ctrl.logger.info("Embedded player session closed cleanly"); }
            let child_to_destroy = session.take_child_hwnd();
            drop(session);
            destroy_gpu_child_on_ui_thread(child_to_destroy);
            if let Ok(mut guard) = active_slot().lock() {
                if guard.as_ref().map(|h| Arc::ptr_eq(&h.stop, &stop)).unwrap_or(false) { guard.take(); }
            }
            let w_close = weak;
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w_close.upgrade() {
                    let st = win.global::<EmbeddedPlayerState>();
                    st.set_playing(false);
                    if ended_with_error {
                        st.set_hud_visible(true);
                        st.set_playback_error(true);
                        st.set_status_note(SharedString::from(
                            "Не удалось открыть видеопоток (ошибка сети, кодека или пустой файл). Попробуйте внешний плеер.",
                        ));
                    } else {
                        st.set_open(false);
                        st.set_has_frame(false);
                        st.set_playback_error(false);
                    }
                    sync_gpu_viewport_on_ui_thread(&win);
                }
            });
        })
        .map_err(|e| format!("Не удалось запустить поток libmpv: {e}"))?;
    Ok(())
}

fn persist_position(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    hash: &str,
    file_id: i32,
    is_series_hint: bool,
    pos_secs: u64,
    dur_secs: u64,
) {
    let rec = PlaybackPosition {
        hash: hash.to_string(), file_id, position_secs: pos_secs, duration_secs: dur_secs, updated_at: now_unix_secs(),
    };
    ctrl.details.set_playback_position(hash, file_id, pos_secs, dur_secs);
    ctrl.downloads.lan_bridge.record_pc_playback_progress(hash, file_id, pos_secs, dur_secs);
    let changed = recompute_card_play_label(ctrl, hash, is_series_hint);
    let db = ctrl.db.clone();
    ctrl.runtime.spawn(async move {
        let _ = tokio::task::spawn_blocking(move || { let _ = db.upsert_playback_position(&rec); }).await;
    });
    if changed {
        let c_ui = Arc::clone(ctrl);
        let w_ui = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_ui.upgrade() { crate::engine_bridge::re_render_torrents_from_cache(&c_ui, &win); }
        });
    }
}
