#[cfg(target_os = "windows")]
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct TrayLabels {
    pub tooltip: String,
    pub open_window: String,
    pub restart_engine: String,
    pub open_web_ui: String,
    pub exit_app: String,
}

impl Default for TrayLabels {
    fn default() -> Self {
        Self {
            tooltip: "TorrServerUI".to_string(),
            open_window: "Открыть окно".to_string(),
            restart_engine: "Перезапустить TorrServer".to_string(),
            open_web_ui: "Открыть веб-панель в браузере".to_string(),
            exit_app: "Выход".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ToggleVisibility,
    RestoreForeground,
    RestartEngine,
    OpenWebUi,
    Exit,
}

pub struct TrayHandle {
    #[cfg(target_os = "windows")]
    thread_id: u32,
}

impl TrayHandle {
    pub fn spawn<F>(labels: TrayLabels, on_action: F) -> Result<Self, String>
    where
        F: Fn(TrayAction) + Send + Sync + 'static,
    {
        #[cfg(target_os = "windows")]
        {
            spawn_windows_tray(labels, Arc::new(on_action))
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (labels, on_action);
            Err("System tray unsupported on this platform".to_string())
        }
    }
}

impl Drop for TrayHandle {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
            if self.thread_id != 0 {
                PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn spawn_windows_tray(
    labels: TrayLabels,
    on_action: Arc<dyn Fn(TrayAction) + Send + Sync>,
) -> Result<TrayHandle, String> {
    use std::sync::mpsc;
    use std::thread;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, TranslateMessage, MSG,
    };

    let (tx, rx) = mpsc::channel::<Result<u32, String>>();

    let click_cb = Arc::clone(&on_action);
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| match event {
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } => {
            click_cb(TrayAction::ToggleVisibility);
        }
        TrayIconEvent::DoubleClick {
            button: MouseButton::Left,
            ..
        } => {
            click_cb(TrayAction::RestoreForeground);
        }
        _ => {}
    }));

    let menu_cb = Arc::clone(&on_action);
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| match event.id.0.as_str() {
        "open" => menu_cb(TrayAction::RestoreForeground),
        "restart" => menu_cb(TrayAction::RestartEngine),
        "web" => menu_cb(TrayAction::OpenWebUi),
        "exit" => menu_cb(TrayAction::Exit),
        _ => {}
    }));

    thread::Builder::new()
        .name("tsui-tray-win32".to_string())
        .spawn(move || {
            let tid = unsafe { GetCurrentThreadId() };
            let menu = Menu::new();
            let item_open = MenuItem::with_id("open", &labels.open_window, true, None);
            let item_restart = MenuItem::with_id("restart", &labels.restart_engine, true, None);
            let item_web = MenuItem::with_id("web", &labels.open_web_ui, true, None);
            let item_exit = MenuItem::with_id("exit", &labels.exit_app, true, None);

            if let Err(err) = menu.append_items(&[
                &item_open,
                &item_restart,
                &item_web,
                &PredefinedMenuItem::separator(),
                &item_exit,
            ]) {
                let _ = tx.send(Err(format!("Failed to build tray menu: {err}")));
                return;
            }

            let rgba = generate_tray_icon_rgba(32);
            let icon = match Icon::from_rgba(rgba, 32, 32) {
                Ok(ic) => ic,
                Err(err) => {
                    let _ = tx.send(Err(format!("Failed to create tray icon: {err}")));
                    return;
                }
            };

            let _tray = match TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_tooltip(&labels.tooltip)
                .with_icon(icon)
                .build()
            {
                Ok(t) => t,
                Err(err) => {
                    let _ = tx.send(Err(format!("Failed to create Windows tray icon: {err}")));
                    return;
                }
            };

            let _ = tx.send(Ok(tid));

            // Dedicated Win32 message pump for tray-icon events.
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        })
        .map_err(|err| format!("Failed to spawn tray thread: {err}"))?;

    match rx.recv() {
        Ok(Ok(thread_id)) => Ok(TrayHandle { thread_id }),
        Ok(Err(err)) => Err(err),
        Err(_) => Err("Tray thread terminated unexpectedly".to_string()),
    }
}

/// Generates a crisp 32x32 Fluent Blue rounded-square RGBA icon with a white play glyph.
#[cfg(any(target_os = "windows", test))]
fn generate_tray_icon_rgba(size: u32) -> Vec<u8> {
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    let r = 6.0f32;

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;

            let dx = (fx - s * 0.5).abs() - (s * 0.5 - r);
            let dy = (fy - s * 0.5).abs() - (s * 0.5 - r);
            let inside_round = if dx > 0.0 && dy > 0.0 {
                (dx * dx + dy * dy).sqrt() <= r
            } else {
                true
            };

            let idx = ((y * size + x) * 4) as usize;
            if !inside_round {
                pixels[idx + 3] = 0;
                continue;
            }

            // Centered right-pointing play triangle inside the icon
            let in_play = fx >= s * 0.34
                && fx <= s * 0.74
                && (fy - s * 0.5).abs() <= (s * 0.74 - fx) * 0.65;

            if in_play {
                pixels[idx] = 255;
                pixels[idx + 1] = 255;
                pixels[idx + 2] = 255;
                pixels[idx + 3] = 255;
            } else {
                pixels[idx] = 0x25;
                pixels[idx + 1] = 0x63;
                pixels[idx + 2] = 0xEB;
                pixels[idx + 3] = 255;
            }
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_rgba_has_expected_buffer_size() {
        let buf = generate_tray_icon_rgba(32);
        assert_eq!(buf.len(), 32 * 32 * 4);
    }
}
