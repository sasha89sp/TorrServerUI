//! UI-thread-only Win32 child HWND management for embedded `libmpv` GPU playback.
//!
//! All `CreateWindowExW`, `SetWindowPos`, `ShowWindow`, `GetClientRect`, and `DestroyWindow`
//! calls run exclusively on the Slint UI thread to prevent cross-thread Win32 deadlocks and
//! eliminate stale `960x540` cropping.

use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

use torrserver_platform::{
    create_video_child_hwnd, destroy_video_child_hwnd, get_parent_client_size,
    position_video_child_hwnd,
};
use torrserver_ui::slint::{self, ComponentHandle};
use torrserver_ui::{EmbeddedPlayerState, MainWindow};

#[derive(Clone, Copy, PartialEq, Eq)]
struct ViewportRect {
    hwnd: isize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    visible: bool,
}

static LAST_GPU_STATE: OnceLock<Mutex<(isize, isize, Option<ViewportRect>)>> = OnceLock::new();

fn gpu_state() -> &'static Mutex<(isize, isize, Option<ViewportRect>)> {
    LAST_GPU_STATE.get_or_init(|| Mutex::new((0, 0, None)))
}

/// Computes physical `(x, y, w, h, visible)` for the video stage using `GetClientRect` when available.
fn compute_stage_rect(
    win: &MainWindow,
    parent_hwnd: isize,
    hud_visible: bool,
    drawer_open: bool,
    visible: bool,
) -> (i32, i32, i32, i32, bool) {
    let sf = win.window().scale_factor().max(1.0);
    let top_px = if hud_visible { (44.0 * sf).round() as i32 } else { 0 };
    let bot_px = if hud_visible { (98.0 * sf).round() as i32 } else { 0 };
    let drawer_px = if drawer_open { (332.0 * sf).round() as i32 } else { 0 };

    let (client_w, client_h) = get_parent_client_size(parent_hwnd).unwrap_or_else(|| {
        let size = win.window().size();
        (size.width as i32, size.height as i32)
    });

    let stage_w = (client_w - drawer_px).max(64);
    let stage_h = (client_h - top_px - bot_px).max(64);
    let show = visible && client_w > 64 && client_h > 64;
    (0, top_px, stage_w, stage_h, show)
}

/// Synchronously creates the child HWND on the Slint UI thread (called from worker before `libmpv::open`).
pub(crate) fn create_gpu_child_on_ui_thread(
    weak: &slint::Weak<MainWindow>,
    parent_hwnd: isize,
) -> isize {
    if !cfg!(target_os = "windows") || parent_hwnd == 0 {
        return 0;
    }
    let (tx, rx) = mpsc::sync_channel::<isize>(1);
    let w_ui = weak.clone();
    let posted = slint::invoke_from_event_loop(move || {
        let child = if let Some(win) = w_ui.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            let (_, y, w, h, _) = compute_stage_rect(
                &win,
                parent_hwnd,
                true,
                st.get_drawer_open(),
                true,
            );
            let hwnd = create_video_child_hwnd(parent_hwnd, 0, y, w, h);
            if let Ok(mut g) = gpu_state().lock() {
                *g = (parent_hwnd, hwnd, Some(ViewportRect { hwnd, x: 0, y, w, h, visible: hwnd != 0 }));
            }
            hwnd
        } else {
            0
        };
        let _ = tx.send(child);
    });
    if posted.is_err() {
        return 0;
    }
    rx.recv_timeout(Duration::from_secs(3)).unwrap_or(0)
}

/// Updates the child HWND position/visibility strictly on the UI thread, deduplicating unchanged rects.
pub(crate) fn sync_gpu_viewport_on_ui_thread(win: &MainWindow) {
    if !cfg!(target_os = "windows") {
        return;
    }
    let (parent_hwnd, child_hwnd, last_rect) = match gpu_state().lock() {
        Ok(g) => *g,
        Err(_) => return,
    };
    if child_hwnd == 0 {
        return;
    }
    let st = win.global::<EmbeddedPlayerState>();
    let visible = st.get_open() && st.get_is_gpu_mode() && !st.get_playback_error();
    let (x, y, w, h, show) = compute_stage_rect(
        win,
        parent_hwnd,
        st.get_hud_visible(),
        st.get_drawer_open(),
        visible,
    );
    let next = ViewportRect { hwnd: child_hwnd, x, y, w, h, visible: show };
    if last_rect == Some(next) {
        return;
    }
    position_video_child_hwnd(child_hwnd, x, y, w, h, show);
    if let Ok(mut g) = gpu_state().lock() {
        if g.1 == child_hwnd {
            g.2 = Some(next);
        }
    }
}

/// Destroys a child HWND on the Slint UI thread and clears cached state if it matches.
pub(crate) fn destroy_gpu_child_on_ui_thread(child_hwnd: isize) {
    if !cfg!(target_os = "windows") || child_hwnd == 0 {
        return;
    }
    if let Ok(mut g) = gpu_state().lock() {
        if g.1 == child_hwnd {
            *g = (0, 0, None);
        }
    }
    let _ = slint::invoke_from_event_loop(move || {
        destroy_video_child_hwnd(child_hwnd);
    });
}
