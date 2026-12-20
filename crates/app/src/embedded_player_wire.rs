//! Callback wiring for all Wave 1 & Wave 2 `EmbeddedPlayerState` controls.

use std::fs;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use torrserver_core::{eq_preset_gains, parse_timecode_to_secs, PlayerRenderMode};
use torrserver_platform::{launch_video_player_with_ipc, probe_libmpv_library, PlayerLaunchRequest};
use torrserver_ui::slint::{ComponentHandle, SharedString};
use torrserver_ui::{EmbeddedPlayerState, MainWindow};

use crate::embedded_player_bridge::{
    active_slot, send_cmd, step_playlist, stop_embedded_player_if_running, switch_playlist_to_file,
};
use crate::embedded_player_cmds::{push_playlist_to_ui, PlayerCmd};
use crate::embedded_player_wire_media::{
    wire_sub_and_video_callbacks, wire_window_and_bookmark_callbacks,
};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn sync_and_wire_embedded_player(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let p_cfg = ctrl.settings.lock().map(|s| s.player.clone()).unwrap_or_default();
    torrserver_platform::set_prefer_builtin_android_player(p_cfg.use_embedded_player);
    let bundled_mpv = torrserver_platform::find_bundled_mpv_exe_with_root(Some(&ctrl.storage.paths.root));
    let lib_opt = probe_libmpv_library();
    let available = cfg!(target_os = "android") || bundled_mpv.is_some() || lib_opt.is_some();
    let lib_label = if cfg!(target_os = "android") {
        "Встроенный плеер: AndroidX Media3 (ExoPlayer) — готов из коробки".to_string()
    } else if let Some(path) = bundled_mpv {
        format!("Встроенный плеер MPV (готовый OSD): {}", path.display())
    } else if let Some(path) = lib_opt {
        format!("libmpv подключён: {path}")
    } else {
        "Встроенный плеер не найден — используется внешний плеер".to_string()
    };

    let ep = ui.global::<EmbeddedPlayerState>();
    ep.set_use_embedded_player(p_cfg.use_embedded_player);
    ep.set_render_mode(PlayerRenderMode::from_setting(&p_cfg.render_mode).as_index());
    ep.set_remember_position(p_cfg.remember_position);
    ep.set_volume_max(p_cfg.volume_boost_max.clamp(100, 200) as f32);
    ep.set_available(available);
    ep.set_library_label(SharedString::from(lib_label));

    wire_settings_callbacks(ctrl, ui, &ep);
    wire_transport_and_playlist(ctrl, ui, &ep);
    wire_audio_callbacks(ctrl, ui, &ep);
    wire_sub_and_video_callbacks(ctrl, ui, &ep);
    wire_window_and_bookmark_callbacks(ctrl, ui, &ep);
}

fn wire_settings_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow, ep: &EmbeddedPlayerState<'_>) {
    let c = Arc::clone(ctrl);
    let w = ui.as_weak();
    ep.on_set_use_embedded_player(move |enabled| {
        torrserver_platform::set_prefer_builtin_android_player(enabled);
        c.mutate_settings(|s| s.player.use_embedded_player = enabled);
        if let Some(win) = w.upgrade() {
            win.global::<EmbeddedPlayerState>().set_use_embedded_player(enabled);
        }
        let msg = if enabled {
            if cfg!(target_os = "android") {
                "Выбран встроенный плеер ExoPlayer (Media3)"
            } else {
                "Выбран встроенный плеер MPV"
            }
        } else {
            "Выбран внешний плеер"
        };
        show_toast(&c.runtime, &w, msg);
    });

    let c2 = Arc::clone(ctrl);
    let w2 = ui.as_weak();
    ep.on_set_render_mode(move |idx| {
        let mode = PlayerRenderMode::from_index(idx);
        c2.mutate_settings(|s| s.player.render_mode = mode.as_setting().to_string());
        if let Some(win) = w2.upgrade() {
            win.global::<EmbeddedPlayerState>().set_render_mode(mode.as_index());
        }
    });

    let c3 = Arc::clone(ctrl);
    let w3 = ui.as_weak();
    ep.on_toggle_remember_position(move || {
        let next = c3.mutate_settings(|s| s.player.remember_position = !s.player.remember_position);
        if let Some(win) = w3.upgrade() {
            win.global::<EmbeddedPlayerState>().set_remember_position(next.player.remember_position);
        }
    });
}

fn wire_transport_and_playlist(ctrl: &Arc<AppController>, ui: &MainWindow, ep: &EmbeddedPlayerState<'_>) {
    ep.on_toggle_play(|| send_cmd(PlayerCmd::TogglePlay));
    ep.on_touch_osd(crate::embedded_player_bridge::note_osd_activity);
    ep.on_seek_to(|s| send_cmd(PlayerCmd::SeekTo(s as f64)));
    ep.on_seek_rel(|d| send_cmd(PlayerCmd::SeekRel(d as f64)));
    ep.on_frame_step(|dir| send_cmd(PlayerCmd::FrameStep(dir)));

    let w_tc = ui.as_weak();
    ep.on_jump_timecode(move |raw| {
        if let Some(secs) = parse_timecode_to_secs(raw.as_str()) {
            send_cmd(PlayerCmd::SeekTo(secs));
            if let Some(win) = w_tc.upgrade() {
                win.global::<EmbeddedPlayerState>().set_timecode_input(SharedString::from(""));
            }
        }
    });

    let w_sp = ui.as_weak();
    ep.on_set_speed(move |sp| {
        let v = sp.clamp(0.25, 4.0);
        send_cmd(PlayerCmd::SetSpeed(v as f64));
        if let Some(win) = w_sp.upgrade() {
            win.global::<EmbeddedPlayerState>().set_speed(v);
        }
    });

    let w_rp = ui.as_weak();
    ep.on_set_repeat_mode(move |m| {
        if let Ok(g) = active_slot().lock() {
            if let Some(h) = g.as_ref() {
                if let Ok(mut meta) = h.meta.lock() { meta.repeat_mode = m; }
            }
        }
        if let Some(win) = w_rp.upgrade() {
            win.global::<EmbeddedPlayerState>().set_repeat_mode(m);
        }
    });

    let w_sh = ui.as_weak();
    ep.on_toggle_shuffle(move || {
        let mut next = false;
        if let Ok(g) = active_slot().lock() {
            if let Some(h) = g.as_ref() {
                if let Ok(mut m) = h.meta.lock() { m.shuffle = !m.shuffle; next = m.shuffle; }
            }
        }
        if let Some(win) = w_sh.upgrade() {
            win.global::<EmbeddedPlayerState>().set_shuffle(next);
        }
    });

    let w_sa = ui.as_weak();
    ep.on_toggle_stop_after(move || {
        let mut next = false;
        if let Ok(g) = active_slot().lock() {
            if let Some(h) = g.as_ref() {
                if let Ok(mut m) = h.meta.lock() { m.stop_after_current = !m.stop_after_current; next = m.stop_after_current; }
            }
        }
        if let Some(win) = w_sa.upgrade() {
            win.global::<EmbeddedPlayerState>().set_stop_after_current(next);
        }
    });

    let w_prev = ui.as_weak();
    ep.on_play_prev(move || step_playlist(&w_prev, -1));
    let w_next = ui.as_weak();
    ep.on_play_next(move || step_playlist(&w_next, 1));
    let w_sel = ui.as_weak();
    ep.on_select_playlist_item(move |fid| switch_playlist_to_file(&w_sel, fid));

    let w_flt = ui.as_weak();
    ep.on_set_playlist_filter(move |q| {
        if let Ok(g) = active_slot().lock() {
            if let Some(h) = g.as_ref() {
                if let Ok(m) = h.meta.lock() {
                    push_playlist_to_ui(&w_flt, &m.playlist, m.file_id, q.as_str());
                }
            }
        }
    });

    let c_m3u = Arc::clone(ctrl);
    let w_m3u = ui.as_weak();
    ep.on_save_playlist_m3u(move || {
        let snap = active_slot().lock().ok().and_then(|g| {
            g.as_ref()?.meta.lock().ok().map(|m| (m.title.clone(), m.playlist.clone()))
        });
        let Some((title, items)) = snap else { return; };
        if items.is_empty() { return; }
        let mut body = String::from("#EXTM3U\n");
        for e in items {
            body.push_str(&format!("#EXTINF:-1,{}\n{}\n", e.title, e.target));
        }
        let safe: String = title.chars().filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-').take(40).collect();
        let dest = c_m3u.storage.paths.playlists_dir.join(format!("{}_embedded.m3u", if safe.is_empty() { "playlist" } else { &safe }));
        if let Some(p) = dest.parent() { let _ = fs::create_dir_all(p); }
        match fs::write(&dest, body) {
            Ok(()) => show_toast(&c_m3u.runtime, &w_m3u, format!("Плейлист сохранён: {}", dest.display())),
            Err(e) => show_toast(&c_m3u.runtime, &w_m3u, format!("Ошибка сохранения: {e}")),
        }
    });

    let w_cl = ui.as_weak();
    ep.on_close_player(move || {
        stop_embedded_player_if_running();
        if let Some(win) = w_cl.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            st.set_open(false);
            st.set_playing(false);
            st.set_has_frame(false);
            crate::embedded_player_gpu::sync_gpu_viewport_on_ui_thread(&win);
        }
    });

    let c_ext = Arc::clone(ctrl);
    let w_ext = ui.as_weak();
    ep.on_open_external(move || {
        let meta_opt = active_slot().lock().ok().and_then(|mut g| {
            let h = g.take()?;
            h.stop.store(true, Ordering::SeqCst);
            let _ = h.tx.send(PlayerCmd::Close);
            h.meta.lock().ok().map(|m| (m.target.clone(), m.title.clone(), m.hash.clone(), m.file_id, m.is_series_hint, m.last_pos_secs))
        });
        if let Some(win) = w_ext.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            st.set_open(false); st.set_playing(false); st.set_has_frame(false);
            crate::embedded_player_gpu::sync_gpu_viewport_on_ui_thread(&win);
        }
        if let Some((target, title, hash, fid, is_series, pos)) = meta_opt {
            let c_bg = Arc::clone(&c_ext);
            let w_bg = w_ext.clone();
            c_ext.runtime.spawn(async move {
                let s = c_bg.settings.lock().map(|x| x.clone()).unwrap_or_default();
                let exe = c_bg.engine.resolve_selected_player_exe(&s.player);
                let args = s.player.custom_args.clone();
                let start = (pos >= 5).then_some(pos);
                let res = tokio::task::spawn_blocking(move || {
                    launch_video_player_with_ipc(PlayerLaunchRequest {
                        player_exe: exe.as_deref(), custom_args: &args, target: &target, media_title: Some(&title), start_secs: start,
                    })
                }).await;
                if let Ok(Ok(Some(ipc))) = res {
                    crate::playback_ipc::spawn_player_position_monitor(&c_bg, w_bg, ipc, hash, fid, is_series);
                }
            });
        }
    });
}

fn wire_audio_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow, ep: &EmbeddedPlayerState<'_>) {
    let w_vol = ui.as_weak();
    ep.on_set_volume(move |v| {
        send_cmd(PlayerCmd::SetVolume(v as f64));
        if let Some(win) = w_vol.upgrade() { win.global::<EmbeddedPlayerState>().set_volume(v); }
    });
    ep.on_toggle_mute(|| send_cmd(PlayerCmd::ToggleMute));
    ep.on_select_audio_track(|id| send_cmd(PlayerCmd::SetAudioTrack(id as i64)));

    let c_ea = Arc::clone(ctrl);
    ep.on_pick_external_audio(move || {
        c_ea.runtime.spawn(async move {
            if let Ok(Some(path)) = tokio::task::spawn_blocking(torrserver_platform::pick_any_file).await {
                send_cmd(PlayerCmd::AddExternalAudio(path.display().to_string()));
            }
        });
    });

    let w_ad = ui.as_weak();
    ep.on_set_audio_delay_ms(move |ms| {
        let v = ms.clamp(-5000.0, 5000.0);
        send_cmd(PlayerCmd::SetAudioDelayMs(v as f64));
        if let Some(win) = w_ad.upgrade() { win.global::<EmbeddedPlayerState>().set_audio_delay_ms(v); }
    });

    let w_eq = ui.as_weak();
    ep.on_toggle_eq(move || {
        send_cmd(PlayerCmd::ToggleEq);
        if let Some(win) = w_eq.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            st.set_eq_enabled(!st.get_eq_enabled());
        }
    });

    let w_ep = ui.as_weak();
    ep.on_apply_eq_preset(move |idx| {
        send_cmd(PlayerCmd::ApplyEqPreset(idx));
        let g = eq_preset_gains(idx);
        if let Some(win) = w_ep.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            st.set_eq_preset(idx); st.set_eq_enabled(idx != 0);
            st.set_eq_b0(g[0]); st.set_eq_b1(g[1]); st.set_eq_b2(g[2]); st.set_eq_b3(g[3]); st.set_eq_b4(g[4]);
            st.set_eq_b5(g[5]); st.set_eq_b6(g[6]); st.set_eq_b7(g[7]); st.set_eq_b8(g[8]); st.set_eq_b9(g[9]);
        }
    });

    let w_eb = ui.as_weak();
    ep.on_set_eq_band(move |idx, gain| {
        if (0..10).contains(&idx) {
            send_cmd(PlayerCmd::SetEqBand(idx as usize, gain));
            if let Some(win) = w_eb.upgrade() {
                let st = win.global::<EmbeddedPlayerState>();
                st.set_eq_enabled(true);
                match idx {
                    0 => st.set_eq_b0(gain), 1 => st.set_eq_b1(gain), 2 => st.set_eq_b2(gain),
                    3 => st.set_eq_b3(gain), 4 => st.set_eq_b4(gain), 5 => st.set_eq_b5(gain),
                    6 => st.set_eq_b6(gain), 7 => st.set_eq_b7(gain), 8 => st.set_eq_b8(gain),
                    _ => st.set_eq_b9(gain),
                }
            }
        }
    });

    let w_nm = ui.as_weak();
    ep.on_toggle_normalize(move || {
        send_cmd(PlayerCmd::ToggleNormalize);
        if let Some(win) = w_nm.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            st.set_audio_normalize(!st.get_audio_normalize());
        }
    });
    let w_st = ui.as_weak();
    ep.on_set_stereo_mode(move |m| {
        send_cmd(PlayerCmd::SetStereoMode(m));
        if let Some(win) = w_st.upgrade() { win.global::<EmbeddedPlayerState>().set_stereo_mode(m); }
    });
    let w_dv = ui.as_weak();
    ep.on_select_audio_device(move |dev| {
        send_cmd(PlayerCmd::SetAudioDevice(dev.to_string()));
        if let Some(win) = w_dv.upgrade() { win.global::<EmbeddedPlayerState>().set_selected_audio_device(dev); }
    });
}
