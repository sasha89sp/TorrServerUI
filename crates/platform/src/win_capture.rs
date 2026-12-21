//! Native window screenshot capture (`PrintWindow` + GDI `BitBlt` fallback on Windows).

/// Captures a window's pixels as tightly packed RGBA8 (`width`, `height`, `rgba`).
#[cfg(target_os = "windows")]
pub fn capture_window_rgba(hwnd: isize) -> Result<(u32, u32, Vec<u8>), String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{BOOL, HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        HDC, HGDIOBJ, RGBQUAD, SRCCOPY,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;

    const PW_RENDERFULLCONTENT: u32 = 2;

    #[link(name = "user32")]
    extern "system" {
        fn PrintWindow(hwnd: HWND, hdcblt: HDC, nflags: u32) -> BOOL;
    }

    if hwnd == 0 {
        return Err("Окно приложения ещё не инициализировано (HWND = 0).".to_string());
    }

    unsafe {
        let target = hwnd as HWND;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(target, &mut rect) == 0 {
            return Err("Не удалось получить размеры окна (GetWindowRect).".to_string());
        }
        let width = rect.right.saturating_sub(rect.left);
        let height = rect.bottom.saturating_sub(rect.top);
        if width <= 0 || height <= 0 {
            return Err("Окно свёрнуто или имеет нулевой размер.".to_string());
        }

        let win_dc = GetDC(target);
        if win_dc.is_null() {
            return Err("Не удалось получить контекст рисования окна (GetDC).".to_string());
        }
        let mem_dc = CreateCompatibleDC(win_dc);
        if mem_dc.is_null() {
            ReleaseDC(target, win_dc);
            return Err("Не удалось создать буферный DC (CreateCompatibleDC).".to_string());
        }
        let bmp = CreateCompatibleBitmap(win_dc, width, height);
        if bmp.is_null() {
            DeleteDC(mem_dc);
            ReleaseDC(target, win_dc);
            return Err("Не удалось создать bitmap (CreateCompatibleBitmap).".to_string());
        }
        let prev_obj = SelectObject(mem_dc, bmp as HGDIOBJ);

        let mut captured = PrintWindow(target, mem_dc, PW_RENDERFULLCONTENT) != 0;
        if !captured {
            captured = PrintWindow(target, mem_dc, 0) != 0;
        }
        if !captured {
            captured = BitBlt(mem_dc, 0, 0, width, height, win_dc, 0, 0, SRCCOPY) != 0;
        }

        if !captured {
            SelectObject(mem_dc, prev_obj);
            DeleteObject(bmp as HGDIOBJ);
            DeleteDC(mem_dc);
            ReleaseDC(target, win_dc);
            return Err("Не удалось снять изображение окна (PrintWindow / BitBlt).".to_string());
        }

        let pixel_count = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| "Слишком большой размер окна для снимка.".to_string())?;
        let byte_len = pixel_count
            .checked_mul(4)
            .ok_or_else(|| "Переполнение буфера снимка окна.".to_string())?;
        let mut bgra = vec![0u8; byte_len];

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [RGBQUAD {
                rgbBlue: 0,
                rgbGreen: 0,
                rgbRed: 0,
                rgbReserved: 0,
            }],
        };

        let scanlines = GetDIBits(
            mem_dc,
            bmp,
            0,
            height as u32,
            bgra.as_mut_ptr() as *mut c_void,
            &mut bmi,
            DIB_RGB_COLORS,
        );

        SelectObject(mem_dc, prev_obj);
        DeleteObject(bmp as HGDIOBJ);
        DeleteDC(mem_dc);
        ReleaseDC(target, win_dc);

        if scanlines == 0 {
            return Err("Не удалось прочитать пиксели снимка (GetDIBits).".to_string());
        }

        // Convert BGRA -> opaque RGBA.
        for chunk in bgra.chunks_exact_mut(4) {
            chunk.swap(0, 2);
            chunk[3] = 255;
        }
        Ok((width as u32, height as u32, bgra))
    }
}

#[cfg(not(target_os = "windows"))]
pub fn capture_window_rgba(_hwnd: isize) -> Result<(u32, u32, Vec<u8>), String> {
    Err("Скриншот окна по F9 сейчас поддерживается только на Windows.".to_string())
}
