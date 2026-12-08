use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType};
use std::fs;
use std::path::{Path, PathBuf};

/// 2x HiDPI thumbnail dimensions for 42x58 px torrent cards (~39 KB RGBA in RAM vs ~14 MB full-res).
pub const CARD_THUMB_W: u32 = 84;
pub const CARD_THUMB_H: u32 = 116;

/// Compact detail-panel poster dimensions (~12-20 KB JPEG on disk, tiny RAM footprint).
pub const COMPACT_POSTER_W: u32 = 180;
pub const COMPACT_POSTER_H: u32 = 260;

/// O(1) disk lookup for an existing compact card thumbnail (`<hash>_thumb.jpg`).
pub fn find_cached_card_thumb_path(posters_dir: &Path, hash: &str) -> Option<PathBuf> {
    let safe = sanitize_hash(hash);
    let p = posters_dir.join(format!("{safe}_thumb.jpg"));
    if p.is_file() {
        Some(p)
    } else {
        None
    }
}

/// Generates a compact `84x116` JPEG thumbnail for `src_path` atomically into `<safe>_thumb.jpg`.
/// Returns `Some(thumb_path)` on success. Safe to run on `tokio::task::spawn_blocking`.
pub fn generate_card_thumbnail(
    src_path: &Path,
    posters_dir: &Path,
    hash: &str,
) -> Option<PathBuf> {
    if !src_path.is_file() {
        return None;
    }
    let safe = sanitize_hash(hash);
    let target = posters_dir.join(format!("{safe}_thumb.jpg"));
    let img = image::open(src_path).ok()?;
    let thumb = resize_cover_rgb(&img, CARD_THUMB_W, CARD_THUMB_H);

    fs::create_dir_all(posters_dir).ok()?;
    let tmp = posters_dir.join(format!("{safe}_thumb.jpg.tmp"));
    let mut encoded = Vec::with_capacity(8192);
    let mut encoder = JpegEncoder::new_with_quality(&mut encoded, 82);
    encoder
        .encode(
            thumb.as_raw(),
            thumb.width(),
            thumb.height(),
            ExtendedColorType::Rgb8,
        )
        .ok()?;
    fs::write(&tmp, &encoded).ok()?;
    if fs::rename(&tmp, &target).is_err() {
        let _ = fs::remove_file(&target);
        fs::rename(&tmp, &target).ok()?;
    }
    Some(target)
}

/// Proportionally downscales `src_path` to fit within `180x260` and atomically writes a compact
/// JPEG (`<safe>_poster.jpg`, ~12-20 KB), removing heavy `.png`/`.webp` originals if present.
pub fn compress_poster_to_compact_jpeg(
    src_path: &Path,
    posters_dir: &Path,
    hash: &str,
) -> Option<PathBuf> {
    if !src_path.is_file() {
        return None;
    }
    let safe = sanitize_hash(hash);
    let target = posters_dir.join(format!("{safe}_poster.jpg"));
    let img = image::open(src_path).ok()?;
    let resized = if img.width() > COMPACT_POSTER_W || img.height() > COMPACT_POSTER_H {
        img.resize(COMPACT_POSTER_W, COMPACT_POSTER_H, FilterType::Triangle)
    } else {
        img
    };
    let rgb = resized.to_rgb8();

    fs::create_dir_all(posters_dir).ok()?;
    let tmp = posters_dir.join(format!("{safe}_poster.jpg.tmp"));
    let mut encoded = Vec::with_capacity(16_384);
    let mut encoder = JpegEncoder::new_with_quality(&mut encoded, 82);
    encoder
        .encode(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            ExtendedColorType::Rgb8,
        )
        .ok()?;
    fs::write(&tmp, &encoded).ok()?;
    if fs::rename(&tmp, &target).is_err() {
        let _ = fs::remove_file(&target);
        fs::rename(&tmp, &target).ok()?;
    }
    if src_path != target {
        let _ = fs::remove_file(src_path);
    }
    for ext in ["png", "webp"] {
        let extra = posters_dir.join(format!("{safe}_poster.{ext}"));
        if extra.is_file() {
            let _ = fs::remove_file(extra);
        }
    }
    Some(target)
}

/// Ensures `<hash>_thumb.jpg` exists when `<hash>_poster.{jpg,png,webp}` is already cached on disk.
pub fn ensure_card_thumbnail(posters_dir: &Path, hash: &str) -> Option<PathBuf> {
    if let Some(existing) = find_cached_card_thumb_path(posters_dir, hash) {
        return Some(existing);
    }
    let safe = sanitize_hash(hash);
    for ext in ["jpg", "png", "webp"] {
        let full = posters_dir.join(format!("{safe}_poster.{ext}"));
        if full.is_file() {
            return generate_card_thumbnail(&full, posters_dir, &safe);
        }
    }
    None
}

/// Decodes an image file and downscales it proportionally if it exceeds `(max_w, max_h)`,
/// returning `(width, height, rgba8_bytes)` to prevent huge multi-megapixel posters from
/// spiking Slint RGBA texture RAM.
pub fn load_downscaled_rgba(path: &Path, max_w: u32, max_h: u32) -> Option<(u32, u32, Vec<u8>)> {
    if !path.is_file() {
        return None;
    }
    let img = image::open(path).ok()?;
    let resized = if img.width() > max_w || img.height() > max_h {
        img.resize(max_w, max_h, FilterType::Triangle)
    } else {
        img
    };
    let rgba = resized.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((w, h, rgba.into_raw()))
}

fn resize_cover_rgb(img: &DynamicImage, target_w: u32, target_h: u32) -> image::RgbImage {
    let resized = img.resize_to_fill(target_w, target_h, FilterType::Triangle);
    resized.to_rgb8()
}

fn sanitize_hash(hash: &str) -> String {
    let clean: String = hash
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .take(64)
        .collect();
    if clean.is_empty() {
        "unknown".to_string()
    } else {
        clean
    }
}
