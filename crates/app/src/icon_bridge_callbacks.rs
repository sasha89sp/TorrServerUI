//! Slint UI callback wiring for `AsrXIconState` (split from `icon_bridge.rs` to stay under 500 lines).

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use torrserver_core::{
    IconAnimMode, IconHeaderIdleMode, IconMoodPreset, IconStyle, IconSystemConfig,
};
use torrserver_ui::slint::{ComponentHandle, Weak};
use torrserver_ui::{AsrXIconState, MainWindow};

use super::{ensure_timer_state, mutate_icon_cfg, IconRuntime};
use crate::viewmodel::AppController;

pub(super) fn wire_icon_callbacks(
    ctrl: &Arc<AppController>,
    ui: &MainWindow,
    rt_rc: &Rc<RefCell<IconRuntime>>,
    weak: &Weak<MainWindow>,
) {
    let st = ui.global::<AsrXIconState>();

    let (w, r) = (weak.clone(), Rc::clone(rt_rc));
    st.on_dismiss_splash(move || {
        r.borrow_mut().splash_visible = false;
        if let Some(win) = w.upgrade() {
            win.global::<AsrXIconState>().set_splash_visible(false);
        }
        ensure_timer_state(&r, &w);
    });
    let (w, r) = (weak.clone(), Rc::clone(rt_rc));
    st.on_replay_splash(move || {
        {
            let mut rt = r.borrow_mut();
            rt.seed = rt.seed.wrapping_add(1);
            rt.splash_mode_resolved = rt.cfg.splash.mode.resolve_random(rt.seed);
            rt.splash_t = 0.0;
            rt.splash_visible = rt.anim_allowed() && rt.splash_mode_resolved != IconAnimMode::Off;
            if let Some(win) = w.upgrade() {
                win.global::<AsrXIconState>().set_splash_visible(rt.splash_visible);
            }
        }
        ensure_timer_state(&r, &w);
    });
    let (w, r) = (weak.clone(), Rc::clone(rt_rc));
    st.on_header_hover_changed(move |hov| {
        r.borrow_mut().header_hover = hov;
        ensure_timer_state(&r, &w);
    });
    let (w, r) = (weak.clone(), Rc::clone(rt_rc));
    st.on_header_clicked(move || {
        {
            let mut rt = r.borrow_mut();
            if rt.cfg.header.idle_mode == IconHeaderIdleMode::ScatterHover
                && (cfg!(target_os = "android") || rt.cfg.header.hover_click_mode == IconAnimMode::Off)
            {
                rt.header_hover = !rt.header_hover;
            } else {
                rt.header_click_mode = rt.cfg.header.hover_click_mode;
                rt.header_click_t = 0.0;
            }
        }
        ensure_timer_state(&r, &w);
    });
    let (w, r) = (weak.clone(), Rc::clone(rt_rc));
    st.on_preview_hover_changed(move |hov| {
        r.borrow_mut().preview_hover = hov;
        ensure_timer_state(&r, &w);
    });
    let (w, r) = (weak.clone(), Rc::clone(rt_rc));
    st.on_replay_preview(move || {
        {
            let mut rt = r.borrow_mut();
            rt.seed = rt.seed.wrapping_add(1);
            rt.preview_t = 0.0;
        }
        ensure_timer_state(&r, &w);
    });
    let (w, r) = (weak.clone(), Rc::clone(rt_rc));
    st.on_about_opened(move || {
        r.borrow_mut().about_t = 0.0;
        ensure_timer_state(&r, &w);
    });
    let (w, r) = (weak.clone(), Rc::clone(rt_rc));
    st.on_about_clicked(move || {
        {
            let mut rt = r.borrow_mut();
            rt.seed = rt.seed.wrapping_add(1);
            rt.about_t = 0.0;
        }
        ensure_timer_state(&r, &w);
    });
    let (w, r) = (weak.clone(), Rc::clone(rt_rc));
    st.on_wait_visible_changed(move |vis| {
        r.borrow_mut().wait_visible = vis;
        ensure_timer_state(&r, &w);
    });

    // Settings mutations (`design.json -> icon_system`)
    let (c, w) = (Arc::clone(ctrl), weak.clone());
    st.on_toggle_enabled(move || mutate_icon_cfg(&c, &w, false, |g| g.enabled = !g.enabled));
    let (c, w) = (Arc::clone(ctrl), weak.clone());
    st.on_set_grid_size_index(move |idx| {
        mutate_icon_cfg(&c, &w, true, |g| g.grid_size = IconSystemConfig::grid_size_from_index(idx))
    });
    let (c, w) = (Arc::clone(ctrl), weak.clone());
    st.on_set_seam_opacity(move |pct| {
        mutate_icon_cfg(&c, &w, false, |g| g.seam_opacity_pct = pct.clamp(0, 100) as u8)
    });
    let (c, w) = (Arc::clone(ctrl), weak.clone());
    st.on_set_splash_style(move |idx| {
        mutate_icon_cfg(&c, &w, false, |g| g.splash.style = IconStyle::from_index(idx))
    });
    let (c, w) = (Arc::clone(ctrl), weak.clone());
    st.on_set_splash_mode(move |idx| {
        mutate_icon_cfg(&c, &w, true, |g| g.splash.mode = IconAnimMode::from_splash_index(idx))
    });
    let (c, w) = (Arc::clone(ctrl), weak.clone());
    st.on_toggle_splash_glow(move || {
        mutate_icon_cfg(&c, &w, false, |g| g.splash.glow_on_complete = !g.splash.glow_on_complete)
    });
    let (c, w) = (Arc::clone(ctrl), weak.clone());
    st.on_set_header_style(move |idx| {
        mutate_icon_cfg(&c, &w, false, |g| g.header.style = IconStyle::from_index(idx))
    });
    let (c, w) = (Arc::clone(ctrl), weak.clone());
    st.on_set_header_idle_mode(move |idx| {
        mutate_icon_cfg(&c, &w, false, |g| g.header.idle_mode = IconHeaderIdleMode::from_index(idx))
    });
    let (c, w) = (Arc::clone(ctrl), weak.clone());
    st.on_set_header_hover_click_mode(move |idx| {
        mutate_icon_cfg(&c, &w, false, |g| g.header.hover_click_mode = IconAnimMode::from_hover_click_index(idx))
    });
    let (c, w) = (Arc::clone(ctrl), weak.clone());
    st.on_toggle_active_task_live(move || {
        mutate_icon_cfg(&c, &w, false, |g| g.header.active_task_live = !g.header.active_task_live)
    });
    let (c, w) = (Arc::clone(ctrl), weak.clone());
    st.on_set_taskbar_style(move |idx| {
        mutate_icon_cfg(&c, &w, false, |g| {
            g.os_icon.sync_with_header = false;
            g.os_icon.taskbar_style = IconStyle::from_index(idx);
        })
    });
    let (c, w) = (Arc::clone(ctrl), weak.clone());
    st.on_set_tray_style(move |idx| {
        mutate_icon_cfg(&c, &w, false, |g| {
            g.os_icon.sync_with_header = false;
            g.os_icon.tray_style = IconStyle::from_index(idx);
        })
    });
    let (c, w) = (Arc::clone(ctrl), weak.clone());
    st.on_toggle_sync_with_header(move || {
        mutate_icon_cfg(&c, &w, false, |g| g.os_icon.sync_with_header = !g.os_icon.sync_with_header)
    });
    let (c, w) = (Arc::clone(ctrl), weak.clone());
    st.on_apply_mood_preset(move |idx| {
        if let Some(preset) = IconMoodPreset::from_index(idx) {
            mutate_icon_cfg(&c, &w, true, |g| g.apply_preset(preset));
            if let Some(win) = w.upgrade() {
                win.global::<AsrXIconState>().set_active_preset(idx);
            }
        }
    });
}
