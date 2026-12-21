//! Persistent storage helpers for Online Monitor logs and F9 PNG screenshots.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

/// Encodes tightly packed RGBA8 pixels and saves them as a PNG file.
pub fn save_rgba_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Не удалось создать папку для скриншотов: {e}"))?;
    }
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| "Некорректный буфер изображения (размер не совпадает).".to_string())?;
    img.save_with_format(path, image::ImageFormat::Png)
        .map_err(|e| format!("Не удалось сохранить PNG: {e}"))
}

/// Appends one UTF-8 line to the session monitor log file (best-effort create parent dir).
pub fn append_monitor_line(log_path: &Path, line: &str) -> Result<(), String> {
    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Не удалось создать папку логов: {e}"))?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
        .map_err(|e| format!("Не удалось открыть session_monitor.log: {e}"))?;
    writeln!(file, "{line}")
        .map_err(|e| format!("Не удалось записать в session_monitor.log: {e}"))
}
