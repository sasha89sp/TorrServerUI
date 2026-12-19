//! Bridge connecting `torrserver_platform::EmbeddedPlayerSession` (libmpv SW render)
//! with Slint `EmbeddedPlayerState`, SQLite `playback_positions`, and Lampa timeline sync.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use torrserver_core::{format_mmss, PlaybackPosition};
use torrserver_platform::{
    launch_video_player_with_ipc, probe_libmpv_library, EmbeddedPlayerSession, PlayerLaunchRequest,
};
use torrserver_ui::slint::{self, ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, SharedString};
use torrserver_ui::{EmbeddedPlayerState, MainWindow};

use crate::details_state::now_unix_secs;
use crate::episode_sync::recompute_card_play_label;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

const RENDER_WIDTH: u32 = 640;
const RENDER_HEIGHT: u32 = 360;

enum PlayerCmd {
    TogglePlay,
    SeekTo(f64),
    SeekRel(f64),
    SetVolume(f64),
    ToggleMute,
    Close,
}

struct ActiveMeta {
    target: String,
    title: String,
    hash: String,
    file_id: i32,
    is_series_hint: bool,
    last_pos_secs: u64,
}

struct ActiveSessionHandle {
    tx: mpsc::Sender<PlayerCmd>,
    stop: Arc<AtomicBool>,
    meta: Arc<Mutex<ActiveMeta>>,
}

static ACTIVE_PLAYER: OnceLock<Mutex<Option<ActiveSessionHandle>>> = OnceLock::new();

fn active_slot() -> &'static Mutex<Option<ActiveSessionHandle>> {
    ACTIVE_PLAYER.get_or_init(|| Mutex::new(None))
}

/// Stops any active embedded player session (called before opening a new one or on exit).
pub fn stop_embedded_player_if_running() {
    if let Ok(mut guard) = active_slot().lock() {
        if let Some(handle) = guard.take() {
            handle.stop.store(true, Ordering::SeqCst);
            let _ = handle.tx.send(PlayerCmd::Close);
        }
    }
}

/// Syncs initial `libmpv` availability and `use_embedded_player` setting to Slint and wires callbacks.
pub fn sync_and_wire_embedded_player(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let use_embedded = ctrl
        .settings
        .lock()
        .map(|s| s.player.use_embedded_player)
        .unwrap_or(true);
    let lib_opt = probe_libmpv_library();
    let available = lib_opt.is_some();
    let lib_label = match lib_opt {
        Some(path) => format!("libmpv подключён: {path}"),
        None => "libmpv не найден — при запуске автоматически используется внешний плеер".to_string(),
    };

    let ep = ui.global::<EmbeddedPlayerState>();
    ep.set_use_embedded_player(use_embedded);
    ep.set_available(available);
    ep.set_library_label(SharedString::from(lib_label));

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ep.on_set_use_embedded_player(move |enabled| {
            c.mutate_settings(|s| {
                s.player.use_embedded_player = enabled;
            });
            if let Some(win) = w.upgrade() {
                win.global::<EmbeddedPlayerState>()
                    .set_use_embedded_player(enabled);
            }
            show_toast(
                &c.runtime,
                &w,
                if enabled {
                    "Выбран встроенный плеер MPV"
                } else {
                    "Выбран внешний плеер"
                },
            );
        });
    }

    ep.on_toggle_play(|| {
        send_cmd(PlayerCmd::TogglePlay);
    });
    ep.on_seek_to(|secs| {
        send_cmd(PlayerCmd::SeekTo(secs as f64));
    });
    ep.on_seek_rel(|delta| {
        send_cmd(PlayerCmd::SeekRel(delta as f64));
    });
    ep.on_set_volume(|vol| {
        send_cmd(PlayerCmd::SetVolume(vol as f64));
    });
    ep.on_toggle_mute(|| {
        send_cmd(PlayerCmd::ToggleMute);
    });

    {
        let w = ui.as_weak();
        ep.on_close_player(move || {
            stop_embedded_player_if_running();
            if let Some(win) = w.upgrade() {
                let st = win.global::<EmbeddedPlayerState>();
                st.set_open(false);
                st.set_playing(false);
                st.set_has_frame(false);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ep.on_open_external(move || {
            let meta_opt = active_slot().lock().ok().and_then(|mut g| {
                let handle = g.take()?;
                handle.stop.store(true, Ordering::SeqCst);
                let _ = handle.tx.send(PlayerCmd::Close);
                handle.meta.lock().ok().map(|m| ActiveMeta {
                    target: m.target.clone(),
                    title: m.title.clone(),
                    hash: m.hash.clone(),
                    file_id: m.file_id,
                    is_series_hint: m.is_series_hint,
                    last_pos_secs: m.last_pos_secs,
                })
            });
            if let Some(win) = w.upgrade() {
                let st = win.global::<EmbeddedPlayerState>();
                st.set_open(false);
                st.set_playing(false);
                st.set_has_frame(false);
            }
            if let Some(meta) = meta_opt {
                let c_bg = Arc::clone(&c);
                let w_bg = w.clone();
                c.runtime.spawn(async move {
                    let settings = c_bg
                        .settings
                        .lock()
                        .map(|s| s.clone())
                        .unwrap_or_default();
                    let player_exe = c_bg.engine.resolve_selected_player_exe(&settings.player);
                    let custom_args = settings.player.custom_args.clone();
                    let target = meta.target.clone();
                    let title = meta.title.clone();
                    let start = (meta.last_pos_secs >= 5).then_some(meta.last_pos_secs);
                    let res = tokio::task::spawn_blocking(move || {
                        launch_video_player_with_ipc(PlayerLaunchRequest {
                            player_exe: player_exe.as_deref(),
                            custom_args: &custom_args,
                            target: &target,
                            media_title: Some(&title),
                            start_secs: start,
                        })
                    })
                    .await;
                    if let Ok(Ok(Some(ipc))) = res {
                        crate::playback_ipc::spawn_player_position_monitor(
                            &c_bg,
                            w_bg,
                            ipc,
                            meta.hash,
                            meta.file_id,
                            meta.is_series_hint,
                        );
                    }
                });
            }
        });
    }
}

fn send_cmd(cmd: PlayerCmd) {
    if let Ok(guard) = active_slot().lock() {
        if let Some(handle) = guard.as_ref() {
            let _ = handle.tx.send(cmd);
        }
    }
}

/// Attempts to open `target` in the embedded `libmpv` overlay.
/// Returns `Err` if `libmpv` is unavailable or fails to initialize, so callers can fall back.
pub fn play_in_embedded_player(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    target: String,
    title: String,
    hash: String,
    file_id: i32,
    is_series_hint: bool,
    start_secs: Option<u64>,
) -> Result<(), String> {
    let mut session = EmbeddedPlayerSession::open(&target, Some(&title), start_secs)?;
    session.set_volume(100.0);

    stop_embedded_player_if_running();

    let (tx, rx) = mpsc::channel::<PlayerCmd>();
    let stop = Arc::new(AtomicBool::new(false));
    let meta = Arc::new(Mutex::new(ActiveMeta {
        target: target.clone(),
        title: title.clone(),
        hash: hash.trim().to_ascii_lowercase(),
        file_id: file_id.max(1),
        is_series_hint,
        last_pos_secs: start_secs.unwrap_or(0),
    }));

    if let Ok(mut guard) = active_slot().lock() {
        *guard = Some(ActiveSessionHandle {
            tx,
            stop: Arc::clone(&stop),
            meta: Arc::clone(&meta),
        });
    }

    let w_open = weak.clone();
    let title_ui = title.clone();
    let url_ui = target.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_open.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            st.set_open(true);
            st.set_playing(true);
            st.set_muted(false);
            st.set_has_frame(false);
            st.set_title(SharedString::from(title_ui));
            st.set_source_url(SharedString::from(url_ui));
            st.set_position_secs(start_secs.unwrap_or(0) as f32);
            st.set_position_text(SharedString::from(format_mmss(start_secs.unwrap_or(0))));
            st.set_duration_secs(0.0);
            st.set_duration_text(SharedString::from("00:00"));
            st.set_status_note(SharedString::from("Буферизация видеопотока (libmpv)..."));
            st.set_volume(100.0);
        }
    });

    let c_thread = Arc::clone(ctrl);
    let w_thread = weak.clone();
    let stop_thread = Arc::clone(&stop);
    let meta_thread = Arc::clone(&meta);
    let h_norm = hash.trim().to_ascii_lowercase();
    let fid = file_id.max(1);

    std::thread::Builder::new()
        .name("asrx-embedded-mpv".to_string())
        .spawn(move || {
            let mut rgba = Vec::new();
            let mut paused = false;
            let mut muted = false;
            let mut last_saved = Instant::now();
            let mut last_saved_pos: u64 = 0;

            loop {
                if stop_thread.load(Ordering::Relaxed) {
                    break;
                }
                while let Ok(cmd) = rx.try_recv() {
                    match cmd {
                        PlayerCmd::TogglePlay => {
                            paused = !paused;
                            session.set_paused(paused);
                        }
                        PlayerCmd::SeekTo(secs) => session.seek_abs(secs),
                        PlayerCmd::SeekRel(delta) => session.seek_rel(delta),
                        PlayerCmd::SetVolume(vol) => session.set_volume(vol),
                        PlayerCmd::ToggleMute => {
                            muted = !muted;
                            session.set_muted(muted);
                        }
                        PlayerCmd::Close => {
                            stop_thread.store(true, Ordering::SeqCst);
                        }
                    }
                }
                if stop_thread.load(Ordering::Relaxed) {
                    break;
                }

                let (pos_f, dur_f) = session.position_and_duration();
                let pos_secs = pos_f.max(0.0) as u64;
                let dur_secs = dur_f.max(0.0) as u64;
                if let Ok(mut m) = meta_thread.lock() {
                    m.last_pos_secs = pos_secs;
                }

                let rendered = session.render_rgba(RENDER_WIDTH, RENDER_HEIGHT, &mut rgba);
                let frame_opt = rendered
                    .then(|| SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&rgba, RENDER_WIDTH, RENDER_HEIGHT));

                let w_ui = w_thread.clone();
                let is_playing = !paused;
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_ui.upgrade() {
                        let st = win.global::<EmbeddedPlayerState>();
                        if !st.get_open() {
                            return;
                        }
                        if let Some(buf) = frame_opt {
                            st.set_frame(Image::from_rgba8(buf));
                            st.set_has_frame(true);
                        }
                        st.set_playing(is_playing);
                        st.set_muted(muted);
                        st.set_position_secs(pos_f as f32);
                        st.set_duration_secs(dur_f as f32);
                        st.set_position_text(SharedString::from(format_mmss(pos_secs)));
                        st.set_duration_text(SharedString::from(format_mmss(dur_secs)));
                    }
                });

                if pos_secs >= 5
                    && last_saved.elapsed() >= Duration::from_secs(5)
                    && pos_secs.abs_diff(last_saved_pos) >= 3
                {
                    last_saved = Instant::now();
                    last_saved_pos = pos_secs;
                    persist_position(&c_thread, &w_thread, &h_norm, fid, is_series_hint, pos_secs, dur_secs);
                }

                if session.is_eof() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(if paused { 160 } else { 40 }));
            }

            let (pos_f, dur_f) = session.position_and_duration();
            let pos_secs = pos_f.max(0.0) as u64;
            let dur_secs = dur_f.max(0.0) as u64;
            if pos_secs >= 5 {
                persist_position(&c_thread, &w_thread, &h_norm, fid, is_series_hint, pos_secs, dur_secs);
            }

            drop(session);

            if let Ok(mut guard) = active_slot().lock() {
                if guard
                    .as_ref()
                    .map(|h| Arc::ptr_eq(&h.stop, &stop_thread))
                    .unwrap_or(false)
                {
                    guard.take();
                }
            }

            let w_close = w_thread;
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w_close.upgrade() {
                    let st = win.global::<EmbeddedPlayerState>();
                    st.set_open(false);
                    st.set_playing(false);
                    st.set_has_frame(false);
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
        hash: hash.to_string(),
        file_id,
        position_secs: pos_secs,
        duration_secs: dur_secs,
        updated_at: now_unix_secs(),
    };
    ctrl.details
        .set_playback_position(hash, file_id, pos_secs, dur_secs);
    ctrl.downloads
        .lan_bridge
        .record_pc_playback_progress(hash, file_id, pos_secs, dur_secs);
    let label_changed = recompute_card_play_label(ctrl, hash, is_series_hint);

    let db = ctrl.db.clone();
    ctrl.runtime.spawn(async move {
        let _ = tokio::task::spawn_blocking(move || {
            let _ = db.upsert_playback_position(&rec);
        })
        .await;
    });

    if label_changed {
        let c_ui = Arc::clone(ctrl);
        let w_ui = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_ui.upgrade() {
                crate::engine_bridge::re_render_torrents_from_cache(&c_ui, &win);
            }
        });
    }
}
