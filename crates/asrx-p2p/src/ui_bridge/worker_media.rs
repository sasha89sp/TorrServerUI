//! Backward-compatible P2P chat markers for lightweight emoji reactions (`asrx-react:v1:`)
//! and E2EE inline image sharing (`asrx-img:v1:`). Never modifies `postcard` enum order.

use std::fs;
use std::path::Path;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;

pub const REACT_MARKER_PREFIX: &str = "asrx-react:v1:";
pub const IMG_MARKER_PREFIX: &str = "asrx-img:v1:";
pub const IMG_DISPLAY_PREFIX: &str = "🖼 Фото: ";
pub const MAX_INLINE_IMAGE_BYTES: usize = 160 * 1024;

pub fn sanitize_media_name(raw: &str) -> String {
    let base = Path::new(raw.trim())
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("photo.png");
    let clean: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    if clean.is_empty() {
        "photo.png".to_string()
    } else {
        clean
    }
}

pub fn encode_p2p_reaction_marker(target_msg_id: &str, emoji: &str) -> String {
    format!("{REACT_MARKER_PREFIX}{}:{}", target_msg_id.trim(), emoji.trim())
}

pub fn parse_p2p_reaction_marker(raw: &str) -> Option<(&str, &str)> {
    let rest = raw.trim().strip_prefix(REACT_MARKER_PREFIX)?;
    let (target_id, emoji) = rest.split_once(':')?;
    let tid = target_id.trim();
    let em = emoji.trim();
    if tid.is_empty() || em.is_empty() || em.chars().count() > 4 {
        return None;
    }
    Some((tid, em))
}

pub fn encode_p2p_image_marker(file_name: &str, bytes: &[u8]) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("Файл изображения пуст.".to_string());
    }
    if bytes.len() > MAX_INLINE_IMAGE_BYTES {
        return Err(
            "Изображение больше 160 КБ — отправьте его через билет файла (скрепка).".to_string(),
        );
    }
    let clean = sanitize_media_name(file_name);
    let b64 = URL_SAFE_NO_PAD.encode(bytes);
    Ok(format!("{IMG_MARKER_PREFIX}{clean}:{b64}"))
}

/// Decodes an `asrx-img:v1:<name>:<b64>` wire payload and writes it safely into `blobs_dir/p2p_images/`.
/// Returns the compact display text stored in SQLite (`🖼 Фото: <name> | <local_path>`).
pub fn decode_and_save_p2p_image(blobs_dir: &Path, msg_id: &str, raw: &str) -> Option<String> {
    let rest = raw.trim().strip_prefix(IMG_MARKER_PREFIX)?;
    let (raw_name, b64) = rest.split_once(':')?;
    let bytes = URL_SAFE_NO_PAD.decode(b64.trim()).ok()?;
    if bytes.is_empty() || bytes.len() > MAX_INLINE_IMAGE_BYTES {
        return None;
    }
    let clean_name = sanitize_media_name(raw_name);
    let dir = blobs_dir.join("p2p_images");
    fs::create_dir_all(&dir).ok()?;
    let id_prefix: String = msg_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(10)
        .collect();
    let prefix = if id_prefix.is_empty() { "img" } else { id_prefix.as_str() };
    let dst = dir.join(format!("{prefix}_{clean_name}"));
    fs::write(&dst, &bytes).ok()?;
    Some(format!("{IMG_DISPLAY_PREFIX}{clean_name} | {}", dst.display()))
}

pub fn parse_p2p_image_display(body: &str) -> Option<(String, String)> {
    let rest = body.trim().strip_prefix(IMG_DISPLAY_PREFIX)?;
    let (name, path) = rest.split_once(" | ")?;
    let clean_name = name.trim().to_string();
    let clean_path = path.trim().to_string();
    if clean_name.is_empty() || clean_path.is_empty() {
        return None;
    }
    Some((clean_name, clean_path))
}
