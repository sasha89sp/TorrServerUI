use chrono::{Local, Timelike};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use torrserver_core::{infer_download_category_folder, DownloadSettings};

/// Computes the BLAKE3 digest of a local file using buffered streaming I/O (zero full-file RAM load).
pub fn compute_file_blake3_hex(path: &Path) -> Result<String, String> {
    let mut file = File::open(path)
        .map_err(|e| format!("Не удалось открыть файл для проверки BLAKE3: {e}"))?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Ошибка чтения файла при проверке BLAKE3: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

/// Resolves download directory, organizing into category subfolders (`Фильмы`, `Сериалы`, `Музыка`, ...)
/// when `category_folders` is enabled.
pub fn resolve_category_download_dir(
    base_dir: &Path,
    title: &str,
    file_name: &str,
    category_folders: bool,
) -> PathBuf {
    if !category_folders {
        return base_dir.to_path_buf();
    }
    let hint = if title.trim().is_empty() {
        file_name
    } else {
        title
    };
    base_dir.join(infer_download_category_folder(hint))
}

/// Computes the effective download limit (MB/s), applying the daytime quiet schedule (`09:00..23:00`)
/// when `quiet_schedule_enabled` is turned on.
pub fn effective_download_limit_mbps(cfg: &DownloadSettings) -> u32 {
    if !cfg.quiet_schedule_enabled {
        return cfg.speed_limit_mbps;
    }
    let hour = Local::now().hour();
    let is_daytime = (9..23).contains(&hour);
    if !is_daytime {
        return cfg.speed_limit_mbps;
    }
    let quiet = cfg.quiet_limit_mbps.max(1);
    if cfg.speed_limit_mbps == 0 {
        quiet
    } else {
        cfg.speed_limit_mbps.min(quiet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blake3_hash_matches_known_payload() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("asrx_b3_{stamp}.bin"));
        std::fs::write(&path, b"AsrX-BLAKE3-Verify").unwrap();
        let hex = compute_file_blake3_hex(&path).unwrap();
        assert_eq!(hex.len(), 64);
        assert_eq!(hex, blake3::hash(b"AsrX-BLAKE3-Verify").to_hex().to_string());
        let _ = std::fs::remove_file(&path);
    }
}
