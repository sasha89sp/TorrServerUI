//! Subtitle, video filter, window control, screenshot, chapter, and bookmark callbacks
//! for `EmbeddedPlayerState`.

use std::sync::Arc;

use chrono::Utc;
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{EmbeddedPlayerState, MainWindow};

use crate::embedded_player_bridge::{
    active_slot, refresh_bookmarks_async, send_cmd, update_viewport_size,
};
use crate::embedded_player_cmds::PlayerCmd;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub(crate) fn wire_sub_and_video_callbacks(
    ctrl: &Arc<AppController>,
    ui: &MainWindow,
    ep: &EmbeddedPlayerState<'_>,
) {
    ep.on_select_sub_track(|id| send_cmd(PlayerCmd::SetSubTrack(id as i64)));
    ep.on_select_secondary_sub(|id| send_cmd(PlayerCmd::SetSecondarySub(id as i64)));
    let c_es = Arc::clone(ctrl);
    ep.on_pick_external_sub(move || {
        c_es.runtime.spawn(async move {
            if let Ok(Some(path)) = tokio::task::spawn_blocking(torrserver_platform::pick_any_file).await {
                send_cmd(PlayerCmd::AddExternalSub(path.display().to_string()));
            }
        });
    });
    let w_sd = ui.as_weak();
    ep.on_set_sub_delay_ms(move |ms| {
        let v = ms.clamp(-10000.0, 10000.0);
        send_cmd(PlayerCmd::SetSubDelayMs(v as f64));
        if let Some(win) = w_sd.upgrade() { win.global::<EmbeddedPlayerState>().set_sub_delay_ms(v); }
    });
    let w_ss = ui.as_weak();
    ep.on_set_sub_scale(move |sc| {
        send_cmd(PlayerCmd::SetSubScale(sc as f64));
        if let Some(win) = w_ss.upgrade() { win.global::<EmbeddedPlayerState>().set_sub_scale(sc); }
    });
    let w_sp = ui.as_weak();
    ep.on_set_sub_pos(move |pos| {
        send_cmd(PlayerCmd::SetSubPos(pos as i32));
        if let Some(win) = w_sp.upgrade() { win.global::<EmbeddedPlayerState>().set_sub_pos(pos); }
    });
    let w_sb = ui.as_weak();
    ep.on_toggle_sub_box(move || {
        if let Some(win) = w_sb.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            let next = !st.get_sub_box();
            st.set_sub_box(next);
            send_cmd(PlayerCmd::SetSubBox(next));
        }
    });

    let w_as = ui.as_weak();
    ep.on_set_aspect_preset(move |idx| {
        send_cmd(PlayerCmd::SetAspectPreset(idx));
        if let Some(win) = w_as.upgrade() { win.global::<EmbeddedPlayerState>().set_aspect_preset(idx); }
    });
    let w_zm = ui.as_weak();
    ep.on_set_video_zoom(move |z| {
        send_cmd(PlayerCmd::SetVideoZoom(z as f64));
        if let Some(win) = w_zm.upgrade() { win.global::<EmbeddedPlayerState>().set_video_zoom(z); }
    });
    let w_ps = ui.as_weak();
    ep.on_set_video_panscan(move |p| {
        send_cmd(PlayerCmd::SetVideoPanscan(p as f64));
        if let Some(win) = w_ps.upgrade() { win.global::<EmbeddedPlayerState>().set_video_panscan(p); }
    });
    let w_rt = ui.as_weak();
    ep.on_rotate_video_90(move || {
        if let Some(win) = w_rt.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            let deg = (st.get_video_rotate() + 90) % 360;
            st.set_video_rotate(deg);
            send_cmd(PlayerCmd::SetRotate(deg));
        }
    });
    let w_hf = ui.as_weak();
    ep.on_toggle_hflip(move || {
        send_cmd(PlayerCmd::ToggleHflip);
        if let Some(win) = w_hf.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            st.set_video_hflip(!st.get_video_hflip());
        }
    });
    let w_ce = ui.as_weak();
    ep.on_set_color_eq(move |idx, val| {
        send_cmd(PlayerCmd::SetColorEq(idx, val as i32));
        if let Some(win) = w_ce.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            match idx {
                1 => st.set_contrast(val), 2 => st.set_saturation(val),
                3 => st.set_gamma(val), _ => st.set_brightness(val),
            }
        }
    });
    let w_rf = ui.as_weak();
    ep.on_reset_video_filters(move || {
        send_cmd(PlayerCmd::ResetVideoFilters);
        if let Some(win) = w_rf.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            st.set_aspect_preset(0); st.set_video_zoom(0.0); st.set_video_panscan(0.0);
            st.set_video_rotate(0); st.set_video_hflip(false); st.set_deinterlace(false);
            st.set_denoise(false); st.set_sharpen(false);
            st.set_brightness(0.0); st.set_contrast(0.0); st.set_saturation(0.0); st.set_gamma(0.0);
        }
    });
    let w_di = ui.as_weak();
    ep.on_toggle_deinterlace(move || {
        if let Some(win) = w_di.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            let n = !st.get_deinterlace(); st.set_deinterlace(n); send_cmd(PlayerCmd::SetDeinterlace(n));
        }
    });
    let w_dn = ui.as_weak();
    ep.on_toggle_denoise(move || {
        send_cmd(PlayerCmd::ToggleDenoise);
        if let Some(win) = w_dn.upgrade() { let st = win.global::<EmbeddedPlayerState>(); st.set_denoise(!st.get_denoise()); }
    });
    let w_sr = ui.as_weak();
    ep.on_toggle_sharpen(move || {
        send_cmd(PlayerCmd::ToggleSharpen);
        if let Some(win) = w_sr.upgrade() { let st = win.global::<EmbeddedPlayerState>(); st.set_sharpen(!st.get_sharpen()); }
    });
    let w_hw = ui.as_weak();
    ep.on_toggle_hwdec(move || {
        if let Some(win) = w_hw.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            let n = !st.get_hwdec_enabled(); st.set_hwdec_enabled(n); send_cmd(PlayerCmd::SetHwdec(n));
        }
    });
}

pub(crate) fn wire_window_and_bookmark_callbacks(
    ctrl: &Arc<AppController>,
    ui: &MainWindow,
    ep: &EmbeddedPlayerState<'_>,
) {
    let w_fs = ui.as_weak();
    ep.on_toggle_fullscreen(move || {
        if let Some(win) = w_fs.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            let n = !st.get_fullscreen(); st.set_fullscreen(n);
            win.window().set_fullscreen(n);
            send_cmd(PlayerCmd::SetFullscreen(n));
        }
    });
    let w_ot = ui.as_weak();
    ep.on_toggle_ontop(move || {
        if let Some(win) = w_ot.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            let n = !st.get_ontop(); st.set_ontop(n);
            send_cmd(PlayerCmd::SetOntop(n));
        }
    });
    let w_bl = ui.as_weak();
    ep.on_toggle_borderless(move || {
        if let Some(win) = w_bl.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            let n = !st.get_borderless(); st.set_borderless(n);
            send_cmd(PlayerCmd::SetBorderless(n));
        }
    });
    let w_pip = ui.as_weak();
    ep.on_toggle_pip(move || {
        if let Some(win) = w_pip.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            let n = !st.get_pip_mode(); st.set_pip_mode(n); st.set_ontop(n);
            send_cmd(PlayerCmd::SetOntop(n));
        }
    });
    let w_vr = ui.as_weak();
    ep.on_viewport_resized(move |w, h| {
        update_viewport_size(w, h);
        if let Some(win) = w_vr.upgrade() {
            crate::embedded_player_gpu::sync_gpu_viewport_on_ui_thread(&win);
        }
    });

    let c_sc = Arc::clone(ctrl);
    ep.on_take_screenshot(move || {
        let dir = c_sc.storage.paths.downloads_dir.join("Screenshots");
        let file = dir.join(format!("asrx_shot_{}.png", Utc::now().format("%Y%m%d_%H%M%S")));
        send_cmd(PlayerCmd::Screenshot(file));
    });

    ep.on_select_chapter(|idx| send_cmd(PlayerCmd::SetChapter(idx)));

    let c_bm = Arc::clone(ctrl);
    let w_bm = ui.as_weak();
    ep.on_add_bookmark(move |label| {
        let snap = active_slot().lock().ok().and_then(|g| {
            g.as_ref()?.meta.lock().ok().map(|m| (m.hash.clone(), m.file_id, m.last_pos_secs))
        });
        let Some((hash, fid, pos)) = snap else { return; };
        let db = c_bm.db.clone();
        let lbl = if label.trim().is_empty() {
            format!("Метка {}", torrserver_core::format_player_time(pos))
        } else {
            label.trim().to_string()
        };
        let c_ref = Arc::clone(&c_bm);
        let w_ref = w_bm.clone();
        c_bm.runtime.spawn(async move {
            let h2 = hash.clone();
            let _ = tokio::task::spawn_blocking(move || db.add_player_bookmark(&h2, fid, pos, &lbl)).await;
            refresh_bookmarks_async(&c_ref, &w_ref, &hash, fid);
            let w_clear = w_ref.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w_clear.upgrade() {
                    win.global::<EmbeddedPlayerState>().set_bookmark_label_input(SharedString::from(""));
                }
            });
            show_toast(&c_ref.runtime, &w_ref, "Закладка сохранена");
        });
    });

    ep.on_jump_bookmark(|pos| send_cmd(PlayerCmd::SeekTo(pos as f64)));

    let c_bd = Arc::clone(ctrl);
    let w_bd = ui.as_weak();
    ep.on_delete_bookmark(move |id| {
        let snap = active_slot().lock().ok().and_then(|g| {
            g.as_ref()?.meta.lock().ok().map(|m| (m.hash.clone(), m.file_id))
        });
        let Some((hash, fid)) = snap else { return; };
        let db = c_bd.db.clone();
        let c_ref = Arc::clone(&c_bd);
        let w_ref = w_bd.clone();
        c_bd.runtime.spawn(async move {
            let _ = tokio::task::spawn_blocking(move || db.delete_player_bookmark(id as i64)).await;
            refresh_bookmarks_async(&c_ref, &w_ref, &hash, fid);
        });
    });
}
