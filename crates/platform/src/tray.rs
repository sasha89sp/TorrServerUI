#[cfg(target_os = "windows")]
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct TrayLabels {
    pub tooltip: String,
    pub open_window: String,
    pub rescue_ui: String,
    pub restart_engine: String,
    pub open_web_ui: String,
    pub exit_app: String,
}

impl Default for TrayLabels {
    fn default() -> Self {
        Self {
            tooltip: "AsrX".to_string(),
            open_window: "Открыть окно".to_string(),
            rescue_ui: "Восстановить интерфейс (Ctrl+Shift+R)".to_string(),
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
    RescueUi,
    RestartEngine,
    OpenWebUi,
    Exit,
}

#[cfg(target_os = "windows")]
const WM_APP_UPDATE_TRAY_ICON: u32 = 0x8000 + 17;

/// Cloneable handle for pushing live RGBA icon updates to the running tray thread.
#[derive(Clone)]
pub struct TrayIconUpdater {
    #[cfg(target_os = "windows")]
    thread_id: u32,
    #[cfg(target_os = "windows")]
    pending_icon: Arc<Mutex<Option<(Vec<u8>, u32, u32)>>>,
}

impl TrayIconUpdater {
    pub fn set_icon_rgba(&self, rgba: Vec<u8>, width: u32, height: u32) {
        #[cfg(target_os = "windows")]
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW;
            if self.thread_id == 0 || width == 0 || height == 0 {
                return;
            }
            if rgba.len() != (width as usize) * (height as usize) * 4 {
                return;
            }
            if let Ok(mut slot) = self.pending_icon.lock() {
                *slot = Some((rgba, width, height));
            }
            let _ = PostThreadMessageW(self.thread_id, WM_APP_UPDATE_TRAY_ICON, 0, 0);
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (rgba, width, height);
        }
    }
}

pub struct TrayHandle {
    #[cfg(target_os = "windows")]
    thread_id: u32,
    #[cfg(target_os = "windows")]
    pending_icon: Arc<Mutex<Option<(Vec<u8>, u32, u32)>>>,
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

    pub fn updater(&self) -> TrayIconUpdater {
        TrayIconUpdater {
            #[cfg(target_os = "windows")]
            thread_id: self.thread_id,
            #[cfg(target_os = "windows")]
            pending_icon: Arc::clone(&self.pending_icon),
        }
    }

    pub fn set_icon_rgba(&self, rgba: Vec<u8>, width: u32, height: u32) {
        self.updater().set_icon_rgba(rgba, width, height);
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
    let pending_icon: Arc<Mutex<Option<(Vec<u8>, u32, u32)>>> = Arc::new(Mutex::new(None));
    let pending_thread = Arc::clone(&pending_icon);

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
        "rescue" => menu_cb(TrayAction::RescueUi),
        "restart" => menu_cb(TrayAction::RestartEngine),
        "web" => menu_cb(TrayAction::OpenWebUi),
        "exit" => menu_cb(TrayAction::Exit),
        _ => {}
    }));

    thread::Builder::new()
        .name("asrx-tray-win32".to_string())
        .spawn(move || {
            let tid = unsafe { GetCurrentThreadId() };
            let menu = Menu::new();
            let item_open = MenuItem::with_id("open", &labels.open_window, true, None);
            let item_rescue = MenuItem::with_id("rescue", &labels.rescue_ui, true, None);
            let item_restart = MenuItem::with_id("restart", &labels.restart_engine, true, None);
            let item_web = MenuItem::with_id("web", &labels.open_web_ui, true, None);
            let item_exit = MenuItem::with_id("exit", &labels.exit_app, true, None);

            if let Err(err) = menu.append_items(&[
                &item_open,
                &item_rescue,
                &item_restart,
                &item_web,
                &PredefinedMenuItem::separator(),
                &item_exit,
            ]) {
                let _ = tx.send(Err(format!("Failed to build tray menu: {err}")));
                return;
            }

            let rgba = load_tray_icon_rgba();
            let icon = match Icon::from_rgba(rgba, 32, 32) {
                Ok(ic) => ic,
                Err(err) => {
                    let _ = tx.send(Err(format!("Failed to create tray icon: {err}")));
                    return;
                }
            };

            let tray = match TrayIconBuilder::new()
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

            // Dedicated Win32 message pump for tray-icon events and live icon updates.
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    if msg.message == WM_APP_UPDATE_TRAY_ICON {
                        let next_icon = pending_thread.lock().ok().and_then(|mut s| s.take());
                        if let Some((buf, w, h)) = next_icon {
                            if let Ok(ic) = Icon::from_rgba(buf, w, h) {
                                let _ = tray.set_icon(Some(ic));
                            }
                        }
                        continue;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        })
        .map_err(|err| format!("Failed to spawn tray thread: {err}"))?;

    match rx.recv() {
        Ok(Ok(thread_id)) => Ok(TrayHandle {
            thread_id,
            pending_icon,
        }),
        Ok(Err(err)) => Err(err),
        Err(_) => Err("Tray thread terminated unexpectedly".to_string()),
    }
}

#[cfg(any(target_os = "windows", test))]
fn load_tray_icon_rgba() -> Vec<u8> {
    include_bytes!("../../app/assets/icon_32.rgba").to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_rgba_has_expected_buffer_size() {
        let buf = load_tray_icon_rgba();
        assert_eq!(buf.len(), 32 * 32 * 4);
    }
}
