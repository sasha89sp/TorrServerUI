//! Unified AsrX icon & 5-mode micro-cube animation bridge (`SharedPixelBuffer<Rgba8Pixel>`).
//! Strict `0.0% CPU` idle discipline: the 60 FPS `slint::Timer` runs ONLY while at least one
//! slot is actively animating AND animations are enabled AND Lite Mode is off AND window is visible.

#[path = "icon_bridge_callbacks.rs"]
mod callbacks;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use torrserver_core::{
    cached_cubes, render_animated_icon_frame, render_settled_slot_rgba, render_static_icon_rgba,
    IconAnimMode, IconHeaderIdleMode, IconStyle, IconSystemConfig,
};
use torrserver_platform::{apply_android_launcher_icon_alias, apply_os_window_icon_rgba};
use torrserver_ui::slint::{
    ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode, Weak,
};
use torrserver_ui::{AsrXIconState, MainWindow, PlatformCapsState};

use crate::design_bridge::persist_design_async;
use crate::viewmodel::AppController;

const SPLASH_PX: u32 = 144;
const HEADER_PX: u32 = 64;
const PREVIEW_LG_PX: u32 = 160;
const PREVIEW_SM_PX: u32 = 64;
const ABOUT_PX: u32 = 160;
const WAIT_PX: u32 = 64;
const ASSEMBLY_DONE_SEC: f64 = 1.38;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ImgCacheKey {
    style: IconStyle,
    grid: u16,
    seams: u8,
    px: u32,
    glow: bool,
}

pub(self) struct IconRuntime {
    pub(self) cfg: IconSystemConfig,
    pub(self) lite_mode: bool,
    pub(self) window_visible: bool,
    pub(self) active_task_busy: bool,
    pub(self) wait_visible: bool,
    pub(self) splash_visible: bool,
    pub(self) splash_mode_resolved: IconAnimMode,
    pub(self) splash_t: f64,
    pub(self) header_hover: bool,
    header_hover_lerp: f64,
    pub(self) header_click_t: f64,
    pub(self) header_click_mode: IconAnimMode,
    pub(self) preview_hover: bool,
    preview_hover_lerp: f64,
    pub(self) preview_t: f64,
    pub(self) about_t: f64,
    global_t: f64,
    last_tick: Instant,
    pub(self) seed: u64,
    last_os_taskbar: Option<(IconStyle, u16, u8)>,
    last_os_tray: Option<(IconStyle, u16, u8)>,
    static_imgs: HashMap<ImgCacheKey, Image>,
    timer: Timer,
}

impl IconRuntime {
    fn new(cfg: IconSystemConfig, lite_mode: bool) -> Self {
        Self {
            cfg,
            lite_mode,
            window_visible: true,
            active_task_busy: false,
            wait_visible: false,
            splash_visible: false,
            splash_mode_resolved: IconAnimMode::Swarm,
            splash_t: 0.0,
            header_hover: false,
            header_hover_lerp: 0.0,
            header_click_t: 9.0,
            header_click_mode: IconAnimMode::Off,
            preview_hover: false,
            preview_hover_lerp: 0.0,
            preview_t: 9.0,
            about_t: 9.0,
            global_t: 0.0,
            last_tick: Instant::now(),
            seed: 1,
            last_os_taskbar: None,
            last_os_tray: None,
            static_imgs: HashMap::new(),
            timer: Timer::default(),
        }
    }

    pub(self) fn anim_allowed(&self) -> bool {
        self.cfg.enabled && !self.lite_mode && self.window_visible
    }

    fn needs_timer(&self) -> bool {
        if !self.anim_allowed() {
            return false;
        }
        let splash_anim = self.splash_visible
            && self.splash_mode_resolved != IconAnimMode::Off
            && self.splash_t < ASSEMBLY_DONE_SEC + 0.25;
        let header_live = (self.active_task_busy && self.cfg.header.active_task_live)
            || (self.header_hover && self.cfg.header.hover_click_mode == IconAnimMode::Live);
        let header_click_anim =
            self.header_click_mode.is_assembly() && self.header_click_t < ASSEMBLY_DONE_SEC;
        let header_scatter_moving = self.cfg.header.idle_mode == IconHeaderIdleMode::ScatterHover
            && ((self.header_hover && self.header_hover_lerp < 0.995)
                || (!self.header_hover && self.header_hover_lerp > 0.005));
        let preview_anim = (self.preview_t < ASSEMBLY_DONE_SEC)
            || (self.cfg.header.idle_mode == IconHeaderIdleMode::ScatterHover
                && ((self.preview_hover && self.preview_hover_lerp < 0.995)
                    || (!self.preview_hover && self.preview_hover_lerp > 0.005)))
            || (self.preview_hover && self.cfg.header.hover_click_mode == IconAnimMode::Live);
        let about_anim = self.about_t < ASSEMBLY_DONE_SEC;
        let wait_anim = self.wait_visible;

        splash_anim
            || header_live
            || header_click_anim
            || header_scatter_moving
            || preview_anim
            || about_anim
            || wait_anim
    }

    fn cached_static_img(&mut self, px: u32, style: IconStyle, glow: bool) -> Image {
        let key = ImgCacheKey {
            style,
            grid: self.cfg.grid_size,
            seams: self.cfg.seam_opacity_pct,
            px,
            glow,
        };
        if let Some(hit) = self.static_imgs.get(&key) {
            return hit.clone();
        }
        let rgba = render_settled_slot_rgba(px, style, key.grid, key.seams, glow);
        let img = rgba_to_slint_image(&rgba, px);
        if self.static_imgs.len() > 48 {
            self.static_imgs.clear();
        }
        self.static_imgs.insert(key, img.clone());
        img
    }
}

thread_local! {
    static ICON_RT: RefCell<Option<Rc<RefCell<IconRuntime>>>> = const { RefCell::new(None) };
}

fn rgba_to_slint_image(rgba: &[u8], px: u32) -> Image {
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(px, px);
    let dst = buf.make_mut_bytes();
    let len = dst.len().min(rgba.len());
    dst[..len].copy_from_slice(&rgba[..len]);
    Image::from_rgba8(buf)
}

fn sync_config_props(ui: &MainWindow, rt: &IconRuntime) {
    let st = ui.global::<AsrXIconState>();
    let c = &rt.cfg;
    st.set_enabled(c.enabled);
    st.set_grid_size(c.grid_size as i32);
    st.set_grid_size_index(IconSystemConfig::grid_size_index(c.grid_size));
    st.set_seam_opacity_pct(c.seam_opacity_pct as i32);
    st.set_splash_style(c.splash.style.as_index());
    st.set_splash_mode(c.splash.mode.to_splash_index());
    st.set_splash_glow(c.splash.glow_on_complete);
    st.set_header_style(c.header.style.as_index());
    st.set_header_idle_mode(c.header.idle_mode.as_index());
    st.set_header_hover_click_mode(c.header.hover_click_mode.to_hover_click_index());
    st.set_active_task_live(c.header.active_task_live);
    st.set_taskbar_style(c.effective_taskbar_style().as_index());
    st.set_tray_style(c.effective_tray_style().as_index());
    st.set_sync_with_header(c.os_icon.sync_with_header);
    let status = if rt.lite_mode {
        "Режим Лайт · статика 0.0% CPU"
    } else if !c.enabled {
        "Анимации выкл · 0.0% CPU"
    } else if rt.needs_timer() {
        "60 FPS · активная анимация"
    } else {
        "В покое · 0.0% CPU"
    };
    st.set_live_status_text(SharedString::from(status));
}

fn slot_idle_img(rt: &mut IconRuntime, px: u32, style: IconStyle, glow: bool, scatter_slot: bool, hovered: bool) -> Image {
    if scatter_slot && rt.anim_allowed() && rt.cfg.header.idle_mode == IconHeaderIdleMode::ScatterHover && !hovered {
        let cubes = cached_cubes(rt.cfg.grid_size);
        let (buf, _) = render_animated_icon_frame(
            px, style, IconAnimMode::ScatterHover, 0.0, 0.0, glow, true, &cubes, rt.cfg.grid_size, rt.cfg.seam_opacity_pct,
        );
        return rgba_to_slint_image(&buf, px);
    }
    rt.cached_static_img(px, style, glow)
}

fn apply_static_all(ui: &MainWindow, rt: &mut IconRuntime) {
    let st = ui.global::<AsrXIconState>();
    let (sp_style, sp_glow, hd_style) = (rt.cfg.splash.style, rt.cfg.splash.glow_on_complete, rt.cfg.header.style);
    let (h_hov, p_hov) = (rt.header_hover, rt.preview_hover);
    st.set_splash_image(rt.cached_static_img(SPLASH_PX, sp_style, sp_glow));
    st.set_header_image(slot_idle_img(rt, HEADER_PX, hd_style, false, true, h_hov));
    st.set_preview_large_image(slot_idle_img(rt, PREVIEW_LG_PX, hd_style, true, true, p_hov));
    st.set_preview_mini_image(slot_idle_img(rt, PREVIEW_SM_PX, hd_style, false, true, p_hov));
    st.set_about_image(rt.cached_static_img(ABOUT_PX, hd_style, true));
    st.set_wait_image(rt.cached_static_img(WAIT_PX, hd_style, false));
    st.set_splash_visible(rt.splash_visible);
    st.set_splash_progress(100);
}

fn apply_os_icons_if_changed(ctrl: &Arc<AppController>, rt: &mut IconRuntime, force: bool) {
    let tb_key = (rt.cfg.effective_taskbar_style(), rt.cfg.grid_size, rt.cfg.seam_opacity_pct);
    if force || rt.last_os_taskbar != Some(tb_key) {
        rt.last_os_taskbar = Some(tb_key);
        let hwnd = ctrl.os_ctx.hwnd();
        let small = render_static_icon_rgba(32, tb_key.0, tb_key.1, tb_key.2);
        let big = render_static_icon_rgba(256, tb_key.0, tb_key.1, tb_key.2);
        apply_os_window_icon_rgba(hwnd, &small, 32, &big, 256);
        let _ = apply_android_launcher_icon_alias(tb_key.0.android_alias_name());
    }
    let tr_key = (rt.cfg.effective_tray_style(), rt.cfg.grid_size, rt.cfg.seam_opacity_pct);
    if force || rt.last_os_tray != Some(tr_key) {
        rt.last_os_tray = Some(tr_key);
        let tray_rgba = render_static_icon_rgba(32, tr_key.0, tr_key.1, tr_key.2);
        ctrl.os_ctx.update_tray_icon_rgba(tray_rgba.as_ref().clone(), 32, 32);
    }
}

fn render_tick(rt_rc: &Rc<RefCell<IconRuntime>>, weak: &Weak<MainWindow>) {
    let Some(win) = weak.upgrade() else {
        if let Ok(rt) = rt_rc.try_borrow() {
            rt.timer.stop();
        }
        return;
    };
    let mut rt = match rt_rc.try_borrow_mut() {
        Ok(g) => g,
        Err(_) => return,
    };
    let now = Instant::now();
    let dt = now.duration_since(rt.last_tick).as_secs_f64().clamp(0.0, 0.05);
    rt.last_tick = now;

    if !rt.anim_allowed() {
        rt.timer.stop();
        apply_static_all(&win, &mut rt);
        sync_config_props(&win, &rt);
        return;
    }

    rt.global_t += dt;
    rt.splash_t += dt;
    rt.header_click_t += dt;
    rt.preview_t += dt;
    rt.about_t += dt;

    let h_tgt = if rt.header_hover { 1.0 } else { 0.0 };
    rt.header_hover_lerp += (h_tgt - rt.header_hover_lerp) * (dt * if rt.header_hover { 9.5 } else { 5.5 }).min(1.0);
    let p_tgt = if rt.preview_hover { 1.0 } else { 0.0 };
    rt.preview_hover_lerp += (p_tgt - rt.preview_hover_lerp) * (dt * if rt.preview_hover { 8.5 } else { 5.0 }).min(1.0);

    let cubes = cached_cubes(rt.cfg.grid_size);
    let grid = rt.cfg.grid_size;
    let seams = rt.cfg.seam_opacity_pct;
    let hd_style = rt.cfg.header.style;
    let st = win.global::<AsrXIconState>();

    // 1. Splash slot
    if rt.splash_visible {
        let (buf, pct) = render_animated_icon_frame(
            SPLASH_PX, rt.cfg.splash.style, rt.splash_mode_resolved, rt.splash_t,
            0.0, rt.cfg.splash.glow_on_complete, true, &cubes, grid, seams,
        );
        st.set_splash_image(rgba_to_slint_image(&buf, SPLASH_PX));
        st.set_splash_progress(pct as i32);
        st.set_splash_status_text(SharedString::from(if pct >= 100 {
            "Готово к работе · Argus Standard"
        } else {
            "Сборка модульного ядра Argus…"
        }));
        if rt.splash_t >= ASSEMBLY_DONE_SEC + 0.25 {
            rt.splash_visible = false;
            st.set_splash_visible(false);
        }
    }

    // 2. Header logo slot (Zone 1)
    let (h_mode, h_t, h_lerp) = if rt.header_click_mode.is_assembly() && rt.header_click_t < ASSEMBLY_DONE_SEC {
        (rt.header_click_mode, rt.header_click_t, 1.0)
    } else if rt.cfg.header.idle_mode == IconHeaderIdleMode::ScatterHover {
        (IconAnimMode::ScatterHover, rt.global_t, rt.header_hover_lerp)
    } else if (rt.active_task_busy && rt.cfg.header.active_task_live) || (rt.header_hover && rt.cfg.header.hover_click_mode == IconAnimMode::Live) {
        (IconAnimMode::Live, rt.global_t, 1.0)
    } else {
        (IconAnimMode::Off, 0.0, 1.0)
    };
    if h_mode == IconAnimMode::Off {
        let img = rt.cached_static_img(HEADER_PX, hd_style, false);
        st.set_header_image(img);
    } else {
        let (buf, _) = render_animated_icon_frame(
            HEADER_PX, hd_style, h_mode, h_t, h_lerp, false, true, &cubes, grid, seams,
        );
        st.set_header_image(rgba_to_slint_image(&buf, HEADER_PX));
    }

    // 3. Settings Preview slot (88x88 + 32x32)
    let (p_mode, p_t, p_lerp) = if rt.preview_t < ASSEMBLY_DONE_SEC {
        let m = rt.cfg.splash.mode.resolve_random(rt.seed);
        (if m == IconAnimMode::Off { IconAnimMode::Swarm } else { m }, rt.preview_t, 1.0)
    } else if rt.cfg.header.idle_mode == IconHeaderIdleMode::ScatterHover {
        (IconAnimMode::ScatterHover, rt.global_t, rt.preview_hover_lerp)
    } else if rt.preview_hover && rt.cfg.header.hover_click_mode == IconAnimMode::Live {
        (IconAnimMode::Live, rt.global_t, 1.0)
    } else {
        (IconAnimMode::Off, 0.0, 1.0)
    };
    if p_mode == IconAnimMode::Off {
        let lg = rt.cached_static_img(PREVIEW_LG_PX, hd_style, true);
        let sm = rt.cached_static_img(PREVIEW_SM_PX, hd_style, false);
        st.set_preview_large_image(lg);
        st.set_preview_mini_image(sm);
    } else {
        let (bl, _) = render_animated_icon_frame(
            PREVIEW_LG_PX, hd_style, p_mode, p_t, p_lerp, true, true, &cubes, grid, seams,
        );
        let (bs, _) = render_animated_icon_frame(
            PREVIEW_SM_PX, hd_style, p_mode, p_t, p_lerp, false, true, &cubes, grid, seams,
        );
        st.set_preview_large_image(rgba_to_slint_image(&bl, PREVIEW_LG_PX));
        st.set_preview_mini_image(rgba_to_slint_image(&bs, PREVIEW_SM_PX));
    }

    // 4. About slot (96x96)
    if rt.about_t < ASSEMBLY_DONE_SEC {
        let m = rt.cfg.splash.mode.resolve_random(rt.seed);
        let sm = if m == IconAnimMode::Off { IconAnimMode::Swarm } else { m };
        let (ba, _) = render_animated_icon_frame(
            ABOUT_PX, hd_style, sm, rt.about_t, 1.0, true, true, &cubes, grid, seams,
        );
        st.set_about_image(rgba_to_slint_image(&ba, ABOUT_PX));
    } else {
        let img = rt.cached_static_img(ABOUT_PX, hd_style, true);
        st.set_about_image(img);
    }

    // 5. Wait / "Моя волна" live indicator
    if rt.wait_visible {
        let (bw, _) = render_animated_icon_frame(
            WAIT_PX, hd_style, IconAnimMode::Live, rt.global_t, 1.0, false, true, &cubes, grid, seams,
        );
        st.set_wait_image(rgba_to_slint_image(&bw, WAIT_PX));
    }

    if !rt.needs_timer() {
        rt.timer.stop();
        sync_config_props(&win, &rt);
    }
}

pub(self) fn ensure_timer_state(rt_rc: &Rc<RefCell<IconRuntime>>, weak: &Weak<MainWindow>) {
    let should_run = rt_rc.borrow().needs_timer();
    if let Some(win) = weak.upgrade() {
        sync_config_props(&win, &rt_rc.borrow());
    }
    if should_run {
        let mut rt = rt_rc.borrow_mut();
        if !rt.timer.running() {
            rt.last_tick = Instant::now();
            let rt_cb = Rc::clone(rt_rc);
            let w_cb = weak.clone();
            rt.timer.start(TimerMode::Repeated, Duration::from_millis(16), move || {
                render_tick(&rt_cb, &w_cb);
            });
        }
    } else {
        let mut rt = rt_rc.borrow_mut();
        rt.timer.stop();
        if let Some(win) = weak.upgrade() {
            apply_static_all(&win, &mut rt);
        }
    }
}

pub(self) fn mutate_icon_cfg<F>(ctrl: &Arc<AppController>, weak: &Weak<MainWindow>, replay_preview: bool, f: F)
where
    F: FnOnce(&mut IconSystemConfig),
{
    let next_design = {
        let mut d = ctrl.design.design.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut d.icon_system);
        d.icon_system = d.icon_system.clone().normalized();
        d.clone()
    };
    persist_design_async(ctrl, next_design.clone());
    ICON_RT.with(|cell| {
        if let Some(rt_rc) = cell.borrow().as_ref() {
            {
                let mut rt = rt_rc.borrow_mut();
                rt.cfg = next_design.icon_system.clone();
                if replay_preview {
                    rt.seed = rt.seed.wrapping_add(1);
                    rt.preview_t = 0.0;
                }
                apply_os_icons_if_changed(ctrl, &mut rt, false);
                if let Some(win) = weak.upgrade() {
                    apply_static_all(&win, &mut rt);
                }
            }
            ensure_timer_state(rt_rc, weak);
        }
    });
}

pub fn notify_active_task_busy(busy: bool, weak: &Weak<MainWindow>) {
    ICON_RT.with(|cell| {
        if let Some(rt_rc) = cell.borrow().as_ref() {
            let changed = {
                let mut rt = rt_rc.borrow_mut();
                if rt.active_task_busy == busy { false } else { rt.active_task_busy = busy; true }
            };
            if changed { ensure_timer_state(rt_rc, weak); }
        }
    });
}

pub fn notify_window_visible(visible: bool, weak: &Weak<MainWindow>) {
    ICON_RT.with(|cell| {
        if let Some(rt_rc) = cell.borrow().as_ref() {
            rt_rc.borrow_mut().window_visible = visible;
            ensure_timer_state(rt_rc, weak);
        }
    });
}

pub fn notify_lite_mode(lite: bool, weak: &Weak<MainWindow>) {
    ICON_RT.with(|cell| {
        if let Some(rt_rc) = cell.borrow().as_ref() {
            rt_rc.borrow_mut().lite_mode = lite;
            ensure_timer_state(rt_rc, weak);
        }
    });
}

pub fn notify_wait_visible(vis: bool, weak: &Weak<MainWindow>) {
    ICON_RT.with(|cell| {
        if let Some(rt_rc) = cell.borrow().as_ref() {
            let changed = {
                let mut rt = rt_rc.borrow_mut();
                if rt.wait_visible == vis { false } else { rt.wait_visible = vis; true }
            };
            if changed { ensure_timer_state(rt_rc, weak); }
        }
    });
}

pub fn apply_os_icons_now(ctrl: &Arc<AppController>) {
    ICON_RT.with(|cell| {
        if let Some(rt_rc) = cell.borrow().as_ref() {
            apply_os_icons_if_changed(ctrl, &mut rt_rc.borrow_mut(), true);
        }
    });
}

pub fn wire_icon_system(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let initial_cfg = ctrl.design.design.lock().map(|d| d.icon_system.clone().normalized()).unwrap_or_default();
    let lite_mode = ui.global::<PlatformCapsState>().get_simple_mode();
    let rt_rc = Rc::new(RefCell::new(IconRuntime::new(initial_cfg, lite_mode)));
    let weak = ui.as_weak();

    {
        let mut rt = rt_rc.borrow_mut();
        apply_os_icons_if_changed(ctrl, &mut rt, true);
        if rt.anim_allowed() && rt.cfg.splash.mode != IconAnimMode::Off {
            rt.splash_mode_resolved = rt.cfg.splash.mode.resolve_random(rt.seed);
            rt.splash_t = 0.0;
            rt.splash_visible = true;
        }
        apply_static_all(ui, &mut rt);
        sync_config_props(ui, &rt);
    }
    ICON_RT.with(|cell| *cell.borrow_mut() = Some(Rc::clone(&rt_rc)));
    ensure_timer_state(&rt_rc, &weak);
    callbacks::wire_icon_callbacks(ctrl, ui, &rt_rc, &weak);
}
