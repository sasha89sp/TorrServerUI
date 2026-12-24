//! Cross-platform OS window/Dock/tray icon updater built on Tauri v2 `Image::new_owned`.

use tauri::AppHandle;
#[cfg(desktop)]
use tauri::image::Image;
#[cfg(desktop)]
use tauri::Manager;

pub const MAIN_TRAY_ID: &str = "main-tray";

pub fn apply_window_and_tray_icon(
    app: &AppHandle,
    taskbar_rgba: &[u8],
    taskbar_size: u32,
    tray_rgba: &[u8],
    tray_size: u32,
) -> Result<(), String> {
    #[cfg(not(desktop))]
    {
        let _ = (app, taskbar_rgba, taskbar_size, tray_rgba, tray_size);
        return Ok(());
    }

    #[cfg(desktop)]
    {
        let expected_taskbar = (taskbar_size as usize) * (taskbar_size as usize) * 4;
        let expected_tray = (tray_size as usize) * (tray_size as usize) * 4;
        if taskbar_rgba.len() < expected_taskbar || tray_rgba.len() < expected_tray {
            return Err("RGBA icon buffer is smaller than expected dimensions".to_string());
        }

        // Windows (HICON taskbar/titlebar), macOS (NSApplication icon), Linux (X11 safe)
        if let Some(window) = app.get_webview_window("main") {
            let img = Image::new_owned(
                taskbar_rgba[..expected_taskbar].to_vec(),
                taskbar_size,
                taskbar_size,
            );
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            {
                if let Err(err) = window.set_icon(img) {
                    return Err(format!("Failed to update window icon: {err}"));
                }
            }
            #[cfg(target_os = "linux")]
            {
                // Wayland compositors may reject dynamic window icons; treat as best-effort.
                let _ = window.set_icon(img);
            }
        }

        if let Some(tray) = app.tray_by_id(MAIN_TRAY_ID) {
            let tray_img = Image::new_owned(
                tray_rgba[..expected_tray].to_vec(),
                tray_size,
                tray_size,
            );
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            {
                tray.set_icon(Some(tray_img))
                    .map_err(|err| format!("Failed to update tray icon: {err}"))?;
            }
            #[cfg(target_os = "linux")]
            {
                let _ = tray.set_icon(Some(tray_img));
            }
        }

        Ok(())
    }
}
