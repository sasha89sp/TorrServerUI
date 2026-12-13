use reqwest::Client;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use torrserver_core::{media_title_cache_key, TorrentMetadata};

use crate::metadata::providers::is_http_url;

pub const METADATA_CACHE_TTL_SECS: i64 = 14 * 24 * 3600;
pub const METADATA_NEGATIVE_CACHE_TTL_SECS: i64 = 2 * 3600;
const MAX_IMAGE_BYTES: usize = 6 * 1024 * 1024;
const MIN_IMAGE_BYTES: usize = 512;

/// Fast O(1) disk lookup for an already cached poster file (`<hash>_poster.{jpg,png,webp}`).
pub fn find_cached_poster_path(posters_dir: &Path, hash: &str) -> Option<PathBuf> {
    let safe = sanitize_hash_key(hash);
    for ext in ["jpg", "png", "webp"] {
        let p = posters_dir.join(format!("{safe}_poster.{ext}"));
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Returns true when `<hash>.json` is missing or has neither KP nor IMDb ratings stored
/// (e.g. legacy pre-ADR-019 poster cache entries that need a ratings refresh).
pub fn cached_metadata_missing_ratings(posters_dir: &Path, hash: &str) -> bool {
    let safe = sanitize_hash_key(hash);
    let path = posters_dir.join(format!("{safe}.json"));
    let Ok(raw) = fs::read_to_string(path) else {
        return true;
    };
    let Ok(meta) = serde_json::from_str::<TorrentMetadata>(&raw) else {
        return true;
    };
    meta.rating_kp.is_none() && meta.rating_imdb.is_none()
}

/// Scans cached `<hash>.json` metadata files in `UserData/torrserver/posters/` (background thread!)
/// and returns `(rating_kp, rating_imdb)` for instant card badge rendering without UI-thread I/O.
pub fn load_cached_ratings_map(
    posters_dir: &Path,
) -> HashMap<String, (Option<f32>, Option<f32>)> {
    let mut map = HashMap::new();
    let Ok(entries) = fs::read_dir(posters_dir) else {
        return map;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        if let Ok(meta) = serde_json::from_str::<TorrentMetadata>(&raw) {
            if meta.rating_kp.is_some() || meta.rating_imdb.is_some() {
                map.insert(stem.to_ascii_lowercase(), (meta.rating_kp, meta.rating_imdb));
            }
        }
    }
    map
}

/// Scans cached `<hash>.json` metadata files in background and returns stored genres per lowercase hash/key.
pub fn load_cached_genres_map(posters_dir: &Path) -> HashMap<String, Vec<String>> {
    let mut map = HashMap::new();
    let Ok(entries) = fs::read_dir(posters_dir) else {
        return map;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        if let Ok(meta) = serde_json::from_str::<TorrentMetadata>(&raw) {
            if !meta.genres.is_empty() {
                map.insert(stem.to_ascii_lowercase(), meta.genres);
            }
        }
    }
    map
}

pub(crate) fn make_meta_portable(meta: &TorrentMetadata) -> TorrentMetadata {
    let mut out = meta.clone();
    out.poster_local_path = out.poster_local_path.as_deref().map(path_to_portable_name);
    for frame in &mut out.frames {
        frame.local_path = frame.local_path.as_deref().map(path_to_portable_name);
    }
    out
}

fn path_to_portable_name(raw: &str) -> String {
    Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .map(String::from)
        .unwrap_or_else(|| raw.to_string())
}

fn resolve_portable_poster_file(posters_dir: &Path, stored: &str) -> Option<String> {
    let p = Path::new(stored);
    if p.is_file() {
        return Some(p.display().to_string());
    }
    let fname = p.file_name()?.to_str()?;
    let rebased = posters_dir.join(fname);
    if rebased.is_file() {
        Some(rebased.display().to_string())
    } else {
        None
    }
}

pub(crate) fn load_cached_metadata(
    posters_dir: &Path,
    safe_hash: &str,
    now: i64,
) -> Option<TorrentMetadata> {
    let path = posters_dir.join(format!("{safe_hash}.json"));
    let raw = fs::read_to_string(path).ok()?;
    let mut meta: TorrentMetadata = serde_json::from_str(&raw).ok()?;
    if let Some(ref stored) = meta.poster_local_path {
        meta.poster_local_path = resolve_portable_poster_file(posters_dir, stored);
    }
    let has_valid_poster = meta.poster_url.is_some() && meta.poster_local_path.is_some();
    let ttl = if has_valid_poster {
        METADATA_CACHE_TTL_SECS
    } else {
        METADATA_NEGATIVE_CACHE_TTL_SECS
    };
    if now.saturating_sub(meta.fetched_at) > ttl {
        return None;
    }
    for frame in &mut meta.frames {
        if let Some(ref stored) = frame.local_path {
            frame.local_path = resolve_portable_poster_file(posters_dir, stored);
        }
    }
    Some(meta)
}

pub(crate) fn save_cached_metadata(
    posters_dir: &Path,
    safe_hash: &str,
    meta: &TorrentMetadata,
) -> Result<(), String> {
    fs::create_dir_all(posters_dir).map_err(|e| format!("Create posters dir failed: {e}"))?;
    let target = posters_dir.join(format!("{safe_hash}.json"));
    let tmp = posters_dir.join(format!("{safe_hash}.json.tmp"));
    let body = serde_json::to_string_pretty(meta).map_err(|e| format!("Serialize meta: {e}"))?;
    fs::write(&tmp, body.as_bytes()).map_err(|e| format!("Write meta tmp: {e}"))?;
    if fs::rename(&tmp, &target).is_err() {
        let _ = fs::remove_file(&target);
        fs::rename(&tmp, &target).map_err(|e| format!("Rename meta: {e}"))?;
    }
    Ok(())
}

/// Clones cached metadata JSON, poster image, thumbnail, and frames from `from_key` (e.g. Search
/// preview key) onto `to_hash` (e.g. MatriX torrent infohash) so adding a torrent preserves the exact poster.
pub fn clone_cached_metadata_to_hash(
    posters_dir: &Path,
    from_key: &str,
    to_hash: &str,
    raw_title_hint: &str,
) -> Option<TorrentMetadata> {
    let from_safe = sanitize_hash_key(from_key);
    let to_safe = sanitize_hash_key(to_hash);
    if from_safe.is_empty() || to_safe.is_empty() {
        return None;
    }
    let now = chrono::Utc::now().timestamp();
    let mut meta = load_cached_metadata(posters_dir, &from_safe, now)?;
    if from_safe == to_safe {
        return Some(meta);
    }

    for ext in ["jpg", "png", "webp"] {
        let _ = fs::remove_file(posters_dir.join(format!("{to_safe}_poster.{ext}")));
    }
    let _ = fs::remove_file(posters_dir.join(format!("{to_safe}_thumb.jpg")));

    if let Some(ref src_poster) = meta.poster_local_path {
        let src_path = Path::new(src_poster);
        if src_path.is_file() {
            let ext = src_path.extension().and_then(|s| s.to_str()).unwrap_or("jpg");
            let dst_path = posters_dir.join(format!("{to_safe}_poster.{ext}"));
            if fs::copy(src_path, &dst_path).is_ok() {
                meta.poster_local_path = Some(dst_path.display().to_string());
            }
        }
    }

    let from_thumb = posters_dir.join(format!("{from_safe}_thumb.jpg"));
    if from_thumb.is_file() {
        let to_thumb = posters_dir.join(format!("{to_safe}_thumb.jpg"));
        let _ = fs::copy(&from_thumb, &to_thumb);
    }

    for (idx, frame) in meta.frames.iter_mut().take(4).enumerate() {
        if let Some(ref src_frame) = frame.local_path {
            let src_path = Path::new(src_frame);
            if src_path.is_file() {
                let ext = src_path.extension().and_then(|s| s.to_str()).unwrap_or("jpg");
                let dst_path = posters_dir.join(format!("{to_safe}_frame_{idx}.{ext}"));
                if fs::copy(src_path, &dst_path).is_ok() {
                    frame.local_path = Some(dst_path.display().to_string());
                }
            }
        }
    }

    meta.hash = to_safe.clone();
    if meta.title.trim().is_empty() && !raw_title_hint.trim().is_empty() {
        meta.title = raw_title_hint.trim().to_string();
    }
    let portable = make_meta_portable(&meta);
    let _ = save_cached_metadata(posters_dir, &to_safe, &portable);
    Some(meta)
}

/// Attempts to reuse a previously cached rich poster+metadata entry stored under the normalized
/// `media_title_cache_key(raw_title)` and clones it onto `to_hash`.
pub fn try_reuse_cached_by_title(
    posters_dir: &Path,
    raw_title: &str,
    to_hash: &str,
) -> Option<TorrentMetadata> {
    if raw_title.trim().is_empty() {
        return None;
    }
    let title_key = media_title_cache_key(raw_title);
    let now = chrono::Utc::now().timestamp();
    let existing = load_cached_metadata(posters_dir, &title_key, now)?;
    if existing.poster_url.is_none() || existing.poster_local_path.is_none() {
        return None;
    }
    clone_cached_metadata_to_hash(posters_dir, &title_key, to_hash, raw_title)
}

/// Mirrors a successfully resolved metadata entry (with poster) under `media_title_cache_key`
/// so duplicate releases of the same film/series reuse the cached poster instantly.
pub fn save_title_cache_mirror(posters_dir: &Path, raw_title: &str, from_hash: &str) {
    if raw_title.trim().is_empty() {
        return;
    }
    let title_key = media_title_cache_key(raw_title);
    if title_key == sanitize_hash_key(from_hash) {
        return;
    }
    let _ = clone_cached_metadata_to_hash(posters_dir, from_hash, &title_key, raw_title);
}

pub(crate) async fn download_cached_image(
    client: &Client,
    url: &str,
    posters_dir: &Path,
    stem: &str,
) -> Option<PathBuf> {
    if !is_http_url(url) {
        return None;
    }
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.len() < MIN_IMAGE_BYTES || bytes.len() > MAX_IMAGE_BYTES {
        return None;
    }
    let ext = detect_image_extension(&bytes)?;
    let dest = posters_dir.join(format!("{stem}.{ext}"));
    let dest_write = dest.clone();
    let payload = bytes.to_vec();
    tokio::task::spawn_blocking(move || {
        if let Some(p) = dest_write.parent() {
            let _ = fs::create_dir_all(p);
        }
        fs::write(dest_write, payload)
    })
    .await
    .ok()?
    .ok()?;
    Some(dest)
}

pub fn detect_image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some("jpg");
    }
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return Some("png");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    None
}

pub(crate) fn sanitize_hash_key(hash: &str) -> String {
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

/// Compacts `UserData/torrserver/posters/` in place: removes all cached `*_frame_*` images,
/// downscales any heavy `*_poster.{jpg,png,webp}` (> 40 KB or non-JPEG) to compact `180x260` JPEG,
/// and updates portable `<hash>.json` metadata. Returns `(files_processed, bytes_freed)`.
pub fn compact_posters_cache(posters_dir: &Path) -> (usize, u64) {
    let Ok(entries) = fs::read_dir(posters_dir) else {
        return (0, 0);
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    files.sort();

    let mut processed: usize = 0;
    let mut freed_bytes: u64 = 0;

    // 1) Delete all cached backdrop/still frame images (`<hash>_frame_<n>.*`)
    for path in &files {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if name.contains("_frame_") {
            let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            if fs::remove_file(path).is_ok() {
                processed += 1;
                freed_bytes = freed_bytes.saturating_add(size);
            }
        }
    }

    // 2) Downscale heavy full-res posters (`> 40 KB` or `.png`/`.webp`) into compact 180x260 JPEG
    for path in &files {
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
            continue;
        };
        let ext_l = ext.to_ascii_lowercase();
        if !matches!(ext_l.as_str(), "jpg" | "png" | "webp") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(hash_stem) = stem.strip_suffix("_poster") else {
            continue;
        };
        let old_len = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        if ext_l == "jpg" && old_len <= 40_000 {
            continue;
        }
        if let Some(compact) =
            crate::metadata::thumbs::compress_poster_to_compact_jpeg(path, posters_dir, hash_stem)
        {
            let new_len = fs::metadata(&compact).map(|m| m.len()).unwrap_or(0);
            freed_bytes = freed_bytes.saturating_add(old_len.saturating_sub(new_len));
            processed += 1;
            if crate::metadata::thumbs::find_cached_card_thumb_path(posters_dir, hash_stem).is_none()
            {
                let _ = crate::metadata::thumbs::generate_card_thumbnail(
                    &compact,
                    posters_dir,
                    hash_stem,
                );
            }
        }
    }

    // 3) Update `<hash>.json` metadata to clear removed frames and point to compact `.jpg`
    for path in &files {
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Some(hash_stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(raw) = fs::read_to_string(path) else {
            continue;
        };
        let Ok(mut meta) = serde_json::from_str::<TorrentMetadata>(&raw) else {
            continue;
        };
        let mut changed = false;
        if !meta.frames.is_empty() {
            meta.frames.clear();
            changed = true;
        }
        let compact_jpg = format!("{hash_stem}_poster.jpg");
        if posters_dir.join(&compact_jpg).is_file()
            && meta.poster_local_path.as_deref() != Some(compact_jpg.as_str())
        {
            meta.poster_local_path = Some(compact_jpg);
            changed = true;
        }
        if changed {
            let portable = make_meta_portable(&meta);
            let _ = save_cached_metadata(posters_dir, hash_stem, &portable);
        }
    }

    (processed, freed_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_image_magic_bytes() {
        assert_eq!(detect_image_extension(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(
            detect_image_extension(b"\x89PNG\r\n\x1a\nxxxx"),
            Some("png")
        );
        assert_eq!(detect_image_extension(b"<html>404</html>"), None);
    }
}
