//! Full-window F9 screenshot capture with black-frame validation,
//! Real-Time Monitor integration, and single-or-collage OS clipboard export.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::backend::activity::{emit_activity_detailed, emit_activity_with_screenshot};
use crate::backend::screenshot_png::{decode_png_to_rgba, encode_rgba_to_png, stitch_rgba_vertical};
use crate::backend::vpn_failover::emit_app_notification;

const MAX_SAVED_SCREENSHOTS: usize = 30;
static SESSION_SHOTS: OnceLock<Mutex<Vec<SessionScreenshotMeta>>> = OnceLock::new();

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ScreenshotContext {
    pub active_tab: Option<String>,
    pub settings_sub_tab: Option<String>,
    pub active_playlist: Option<String>,
    pub rows_total: Option<usize>,
    pub rows_visible: Option<usize>,
    pub search_query: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionScreenshotMeta {
    pub id: String,
    pub path: String,
    pub file_name: String,
    pub timestamp_ms: i64,
    pub width: u32,
    pub height: u32,
    pub capture_method: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenshotCopyResult {
    pub count: usize,
    pub width: u32,
    pub height: u32,
    pub stitched: bool,
    pub message: String,
}

fn shots_store() -> &'static Mutex<Vec<SessionScreenshotMeta>> {
    SESSION_SHOTS.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn screenshots_dir(userdata_dir: &Path) -> PathBuf {
    userdata_dir.join("Logs").join("screenshots")
}

/// Checks that the captured RGBA frame is neither uniform black/solid nor blank.
pub fn is_frame_blank_or_black(rgba: &[u8], w: u32, h: u32) -> bool {
    if w < 16 || h < 16 || rgba.len() < (w as usize) * (h as usize) * 4 {
        return true;
    }
    let step_x = (w / 24).max(1);
    let step_y = (h / 24).max(1);
    let mut total = 0usize;
    let mut non_black = 0usize;
    let mut min_luma = 255u16;
    let mut max_luma = 0u16;
    let mut first_rgb: Option<[u8; 3]> = None;
    let mut varied = 0usize;

    let mut y = 4;
    while y + 4 < h {
        let mut x = 4;
        while x + 4 < w {
            let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
            let r = rgba[idx];
            let g = rgba[idx + 1];
            let b = rgba[idx + 2];
            let luma = (r as u16 + g as u16 + b as u16) / 3;
            if luma > 8 {
                non_black += 1;
            }
            if luma < min_luma {
                min_luma = luma;
            }
            if luma > max_luma {
                max_luma = luma;
            }
            if let Some(f) = first_rgb {
                if r.abs_diff(f[0]) > 6 || g.abs_diff(f[1]) > 6 || b.abs_diff(f[2]) > 6 {
                    varied += 1;
                }
            } else {
                first_rgb = Some([r, g, b]);
            }
            total += 1;
            x += step_x;
        }
        y += step_y;
    }
    total == 0 || non_black * 100 < total || (max_luma.saturating_sub(min_luma) < 6 && varied < 3)
}

#[cfg(target_os = "windows")]
fn capture_window_with_fallback(app: &AppHandle) -> Result<(u32, u32, Vec<u8>, &'static str), String> {
    use std::ffi::c_void;
    use tauri::Manager;
    use windows_sys::Win32::Foundation::{BOOL, HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        HBITMAP, HDC, HGDIOBJ, RGBQUAD, SRCCOPY,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;

    const PW_RENDERFULLCONTENT: u32 = 2;
    const CAPTUREBLT: u32 = 0x4000_0000;

    #[link(name = "user32")]
    extern "system" {
        fn PrintWindow(hwnd: HWND, hdcblt: HDC, nflags: u32) -> BOOL;
    }

    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Главное окно AsrX не найдено".to_string())?;
    let hwnd_val = win
        .hwnd()
        .map(|h| h.0 as isize)
        .map_err(|e| format!("HWND окна недоступен: {e}"))?;
    if hwnd_val == 0 {
        return Err("HWND главного окна равен 0".to_string());
    }

    unsafe {
        let target = hwnd_val as HWND;
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetWindowRect(target, &mut rect) == 0 {
            return Err("Не удалось получить координаты окна (GetWindowRect)".to_string());
        }
        let width = rect.right.saturating_sub(rect.left);
        let height = rect.bottom.saturating_sub(rect.top);
        if width <= 0 || height <= 0 {
            return Err("Окно свёрнуто или имеет нулевой размер".to_string());
        }

        let read_bmp = |dc: HDC, bmp: HBITMAP| -> Option<Vec<u8>> {
            let byte_len = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
            let mut bgra = vec![0u8; byte_len];
            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [RGBQUAD { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbReserved: 0 }],
            };
            let lines = GetDIBits(dc, bmp, 0, height as u32, bgra.as_mut_ptr() as *mut c_void, &mut bmi, DIB_RGB_COLORS);
            if lines == 0 {
                return None;
            }
            for chunk in bgra.chunks_exact_mut(4) {
                chunk.swap(0, 2);
                chunk[3] = 255;
            }
            Some(bgra)
        };

        // Pass 1: PrintWindow(PW_RENDERFULLCONTENT)
        let win_dc = GetDC(target);
        let mut first_rgba: Option<Vec<u8>> = None;
        if !win_dc.is_null() {
            let mem_dc = CreateCompatibleDC(win_dc);
            if !mem_dc.is_null() {
                let bmp = CreateCompatibleBitmap(win_dc, width, height);
                if !bmp.is_null() {
                    let prev = SelectObject(mem_dc, bmp as HGDIOBJ);
                    if PrintWindow(target, mem_dc, PW_RENDERFULLCONTENT) != 0 {
                        if let Some(rgba) = read_bmp(mem_dc, bmp) {
                            if !is_frame_blank_or_black(&rgba, width as u32, height as u32) {
                                SelectObject(mem_dc, prev);
                                DeleteObject(bmp as HGDIOBJ);
                                DeleteDC(mem_dc);
                                ReleaseDC(target, win_dc);
                                return Ok((width as u32, height as u32, rgba, "PrintWindow"));
                            }
                            first_rgba = Some(rgba);
                        }
                    }
                    SelectObject(mem_dc, prev);
                    DeleteObject(bmp as HGDIOBJ);
                }
                DeleteDC(mem_dc);
            }
            ReleaseDC(target, win_dc);
        }

        // Pass 2 fallback: Screen DC BitBlt at GetWindowRect bounds (bypasses WebView2 GPU black frame)
        let screen_dc = GetDC(std::ptr::null_mut());
        if !screen_dc.is_null() {
            let mem_dc = CreateCompatibleDC(screen_dc);
            if !mem_dc.is_null() {
                let bmp = CreateCompatibleBitmap(screen_dc, width, height);
                if !bmp.is_null() {
                    let prev = SelectObject(mem_dc, bmp as HGDIOBJ);
                    let ok = BitBlt(mem_dc, 0, 0, width, height, screen_dc, rect.left, rect.top, SRCCOPY | CAPTUREBLT) != 0;
                    let res = if ok { read_bmp(mem_dc, bmp) } else { None };
                    SelectObject(mem_dc, prev);
                    DeleteObject(bmp as HGDIOBJ);
                    DeleteDC(mem_dc);
                    ReleaseDC(std::ptr::null_mut(), screen_dc);
                    if let Some(rgba) = res {
                        if !is_frame_blank_or_black(&rgba, width as u32, height as u32) {
                            return Ok((width as u32, height as u32, rgba, "ScreenDC-BitBlt"));
                        }
                    }
                } else {
                    DeleteDC(mem_dc);
                    ReleaseDC(std::ptr::null_mut(), screen_dc);
                }
            } else {
                ReleaseDC(std::ptr::null_mut(), screen_dc);
            }
        }

        let _ = first_rgba;
        Err("Получен чёрный или пустой кадр при захвате окна (проверьте, что окно AsrX видимо)".to_string())
    }
}

#[cfg(target_os = "macos")]
fn capture_window_with_fallback(app: &AppHandle) -> Result<(u32, u32, Vec<u8>, &'static str), String> {
    use std::process::Command;
    use tauri::Manager;
    let hint = "Проверьте разрешение: Системные настройки → Конфиденциальность и безопасность → Запись экрана → AsrX.";
    let win = app.get_webview_window("main").ok_or_else(|| "Главное окно AsrX не найдено".to_string())?;
    let pos = win.outer_position().map_err(|e| format!("Позиция окна недоступна: {e}"))?;
    let size = win.outer_size().map_err(|e| format!("Размер окна недоступен: {e}"))?;
    let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
    let (x, y) = ((pos.x as f64 / scale).round() as i32, (pos.y as f64 / scale).round() as i32);
    let (w, h) = ((size.width as f64 / scale).round() as i32, (size.height as f64 / scale).round() as i32);
    if w <= 0 || h <= 0 {
        return Err("Окно свёрнуто или имеет нулевой размер".to_string());
    }
    let tmp = std::env::temp_dir().join(format!("asrx-f9-{}-{}.png", std::process::id(), chrono::Utc::now().timestamp_millis()));
    let out = Command::new("/usr/sbin/screencapture")
        .args(["-x", "-R", &format!("{x},{y},{w},{h}")])
        .arg(&tmp)
        .output()
        .map_err(|e| format!("Не удалось запустить screencapture: {e}"))?;
    let png_res = fs::read(&tmp);
    let _ = fs::remove_file(&tmp);
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let detail = if stderr.is_empty() { format!("код {:?}", out.status.code()) } else { stderr };
        return Err(format!("screencapture: {detail}. {hint}"));
    }
    let png = png_res.map_err(|e| format!("Не удалось прочитать PNG screencapture: {e}"))?;
    if png.is_empty() {
        return Err(format!("Получен пустой PNG от screencapture. {hint}"));
    }
    let (pw, ph, rgba) = decode_png_to_rgba(&png)?;
    if is_frame_blank_or_black(&rgba, pw, ph) {
        return Err(format!("Получен чёрный или пустой кадр. {hint}"));
    }
    Ok((pw, ph, rgba, "screencapture"))
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn capture_window_with_fallback(_app: &AppHandle) -> Result<(u32, u32, Vec<u8>, &'static str), String> {
    Err("Скриншот окна по F9 сейчас поддерживается на Windows и macOS".to_string())
}

fn prune_old_screenshots(dir: &Path) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut files: Vec<(String, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("png") {
                Some((e.file_name().to_string_lossy().to_string(), p))
            } else {
                None
            }
        })
        .collect();
    if files.len() <= MAX_SAVED_SCREENSHOTS {
        return;
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let drop_n = files.len() - MAX_SAVED_SCREENSHOTS;
    for (_, p) in files.into_iter().take(drop_n) {
        let _ = fs::remove_file(p);
    }
}

pub fn capture_and_record_screenshot(
    app: &AppHandle,
    userdata_dir: &Path,
    ctx: ScreenshotContext,
) -> Result<SessionScreenshotMeta, String> {
    let (w, h, rgba, method) = capture_window_with_fallback(app)?;
    let png = encode_rgba_to_png(w, h, &rgba)?;
    let dir = screenshots_dir(userdata_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("Не удалось создать папку скриншотов: {e}"))?;

    let now_ms = chrono::Utc::now().timestamp_millis();
    let stamp = Local::now().format("%Y%m%d_%H%M%S");
    let file_name = format!("shot_{stamp}_{}.png", now_ms % 1000);
    let out_path = dir.join(&file_name);
    fs::write(&out_path, &png).map_err(|e| format!("Не удалось сохранить PNG: {e}"))?;
    prune_old_screenshots(&dir);

    let tab = ctx.active_tab.as_deref().unwrap_or("-");
    let sub = ctx.settings_sub_tab.as_deref().unwrap_or("");
    let tab_full = if sub.is_empty() { tab.to_string() } else { format!("{tab}/{sub}") };
    let pl = ctx.active_playlist.as_deref().unwrap_or("-");
    let vis = ctx.rows_visible.unwrap_or(0);
    let tot = ctx.rows_total.unwrap_or(0);
    let q = ctx.search_query.as_deref().unwrap_or("").trim();
    let summary = format!(
        "{w}x{h} ({method}) | вкладка={tab_full} | список={pl} ({vis}/{tot}){}",
        if q.is_empty() { String::new() } else { format!(" | поиск='{q}'") }
    );
    let path_str = out_path.to_string_lossy().to_string();
    let meta = SessionScreenshotMeta {
        id: format!("shot-{now_ms}"),
        path: path_str.clone(),
        file_name: file_name.clone(),
        timestamp_ms: now_ms,
        width: w,
        height: h,
        capture_method: method.to_string(),
        summary: summary.clone(),
    };
    if let Ok(mut g) = shots_store().lock() {
        g.push(meta.clone());
    }

    emit_activity_with_screenshot(
        app,
        userdata_dir,
        "Скриншот",
        "ok",
        "Скриншот F9",
        &format!("{file_name} ({w}x{h})"),
        method,
        0,
        None,
        Some(summary.clone()),
        None,
        Some(path_str),
    );
    emit_app_notification(
        app,
        "Скриншот",
        "ok",
        "Скриншот сессии сохранён (F9)",
        &format!("{file_name} · {w}x{h} ({method})"),
    );
    Ok(meta)
}

pub fn list_session_screenshots(since_ms: Option<i64>) -> Vec<SessionScreenshotMeta> {
    let cutoff = since_ms.unwrap_or(0);
    shots_store()
        .lock()
        .map(|g| {
            g.iter()
                .filter(|s| s.timestamp_ms >= cutoff && Path::new(&s.path).is_file())
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

pub fn copy_session_screenshots_to_clipboard(
    app: &AppHandle,
    userdata_dir: &Path,
    since_ms: Option<i64>,
) -> Result<ScreenshotCopyResult, String> {
    use tauri_plugin_clipboard_manager::ClipboardExt;

    let shots = list_session_screenshots(since_ms);
    if shots.is_empty() {
        let msg = "За текущую сессию ещё нет скриншотов (нажмите F9)".to_string();
        emit_activity_detailed(
            app,
            userdata_dir,
            "Скриншот",
            "info",
            "Скриншотов сессии пока нет",
            &msg,
            "Clipboard",
            0,
            None,
            None,
            None,
        );
        return Ok(ScreenshotCopyResult {
            count: 0,
            width: 0,
            height: 0,
            stitched: false,
            message: msg,
        });
    }

    let mut frames: Vec<(String, u32, u32, Vec<u8>)> = Vec::with_capacity(shots.len());
    for (idx, meta) in shots.iter().enumerate() {
        let bytes = fs::read(&meta.path)
            .map_err(|e| format!("Не удалось прочитать {}: {e}", meta.file_name))?;
        let (w, h, rgba) = decode_png_to_rgba(&bytes)?;
        let ts_label = Local
            .timestamp_millis_opt(meta.timestamp_ms)
            .single()
            .map(|dt| dt.format("%H:%M:%S").to_string())
            .unwrap_or_else(|| "00:00:00".to_string());
        let label = format!("#{} {ts_label} | {w}X{h}", idx + 1);
        frames.push((label, w, h, rgba));
    }

    let count = frames.len();
    let stitched = count > 1;
    let (out_w, out_h, out_rgba) = stitch_rgba_vertical(&frames)?;
    let img = tauri::image::Image::new_owned(out_rgba, out_w, out_h);
    app.clipboard()
        .write_image(&img)
        .map_err(|e| format!("Ошибка записи скриншота в буфер обмена: {e}"))?;

    let msg = if stitched {
        format!("Склейка {count} скриншотов сессии ({out_w}x{out_h}) скопирована в буфер")
    } else {
        format!("Скриншот сессии ({out_w}x{out_h}) скопирован в буфер")
    };
    emit_activity_detailed(
        app,
        userdata_dir,
        "Скриншот",
        "ok",
        "Копирование скриншотов сессии",
        &msg,
        "Clipboard",
        0,
        None,
        None,
        None,
    );
    Ok(ScreenshotCopyResult { count, width: out_w, height: out_h, stitched, message: msg })
}

pub fn read_screenshot_data_url_safe(userdata_dir: &Path, file_path: &str) -> Result<String, String> {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;

    let dir = fs::canonicalize(screenshots_dir(userdata_dir))
        .unwrap_or_else(|_| screenshots_dir(userdata_dir));
    let target = fs::canonicalize(Path::new(file_path))
        .map_err(|_| "Файл скриншота не найден".to_string())?;
    if !target.starts_with(&dir) {
        return Err("Доступ запрещён (путь вне папки скриншотов)".to_string());
    }
    let bytes = fs::read(&target).map_err(|e| format!("Ошибка чтения PNG: {e}"))?;
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
}
