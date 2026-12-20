//! Shared SHA-256 verification, progress download, and atomic executable install helpers
//! for all external sidecar updaters (`MatriX`, `rqbit`, `Tor`, `AmneziaWG`, `aria2c`, `yt-dlp`, `ffmpeg`).

use reqwest::Client;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};
use torrserver_core::parse_sha256_checksums;

/// Computes lowercase hex SHA-256 for an in-memory buffer.
pub fn sha256_bytes_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Validates that `bytes` match `expected_hex` (case-insensitive, supports optional `sha256:` prefix).
pub fn verify_sha256_bytes(bytes: &[u8], expected_hex: &str, label: &str) -> Result<String, String> {
    let expected = expected_hex
        .trim()
        .strip_prefix("sha256:")
        .or_else(|| expected_hex.trim().strip_prefix("SHA256:"))
        .unwrap_or(expected_hex.trim())
        .to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("Некорректный формат контрольной суммы SHA-256 для {label}"));
    }
    let actual = sha256_bytes_hex(bytes);
    if actual != expected {
        return Err(format!(
            "Ошибка проверки целостности SHA-256 для {label}: файл повреждён или подменён (ожидалось {}..., получено {}...)",
            &expected[..12],
            &actual[..12]
        ));
    }
    Ok(actual)
}

/// Extracts `sha256:<hex>` from a GitHub Releases REST API asset object (`"digest"` field).
pub fn extract_github_asset_digest(asset_json: &Value) -> Option<String> {
    let raw = asset_json.get("digest")?.as_str()?.trim();
    let hex = raw
        .strip_prefix("sha256:")
        .or_else(|| raw.strip_prefix("SHA256:"))?;
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hex.to_ascii_lowercase())
    } else {
        None
    }
}

/// Fetches a `sha256sums.txt` / `SHA2-256SUMS` / `<file>.sha256` file and looks up `asset_name`.
pub async fn fetch_checksum_for_asset(
    client: &Client,
    checksum_url: &str,
    asset_name: &str,
) -> Option<String> {
    if !checksum_url.starts_with("https://") {
        return None;
    }
    let resp = client
        .get(checksum_url)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let text = resp.text().await.ok()?;
    let target_lower = asset_name.trim().to_ascii_lowercase();
    let map = parse_sha256_checksums(&text);
    if let Some(found) = map.get(&target_lower) {
        return Some(found.clone());
    }
    // Single-hash `.sha256` files sometimes contain only the 64-char hex digest.
    let first_tok = text.split_whitespace().next()?.trim().to_ascii_lowercase();
    if first_tok.len() == 64 && first_tok.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(first_tok);
    }
    None
}

/// Downloads HTTPS URL into memory with streaming progress callbacks and optional SHA-256 check.
/// Rejects corrupted or mismatched payloads before anything on disk is modified.
pub async fn download_bytes_verified<F>(
    client: &Client,
    url: &str,
    label: &str,
    expected_sha256: Option<&str>,
    min_bytes: usize,
    mut on_progress: F,
) -> Result<(Vec<u8>, String), String>
where
    F: FnMut(u64, Option<u64>, u64),
{
    if !url.starts_with("https://") {
        return Err(format!("Небезопасная ссылка загрузки для {label}: требуется HTTPS"));
    }
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Ошибка сети при загрузке {label}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {} при загрузке {label}", resp.status().as_u16()));
    }
    let total = resp.content_length();
    let mut buf = Vec::with_capacity(total.unwrap_or(0).min(64 * 1024 * 1024) as usize);
    let started = Instant::now();
    let mut last_sample = started;
    let mut sample_bytes = 0u64;
    let mut speed_bps = 0u64;

    on_progress(0, total, 0);
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Обрыв загрузки {label}: {e}"))?
    {
        buf.extend_from_slice(&chunk);
        let n = chunk.len() as u64;
        sample_bytes = sample_bytes.saturating_add(n);
        let dt = last_sample.elapsed().as_secs_f64();
        if dt >= 0.2 {
            speed_bps = (sample_bytes as f64 / dt) as u64;
            last_sample = Instant::now();
            sample_bytes = 0;
        } else if speed_bps == 0 {
            speed_bps = (buf.len() as f64 / started.elapsed().as_secs_f64().max(0.05)) as u64;
        }
        on_progress(buf.len() as u64, total, speed_bps);
    }

    if buf.len() < min_bytes {
        return Err(format!(
            "Скачанный файл {label} слишком мал ({} байт, ожидалось >= {min_bytes})",
            buf.len()
        ));
    }

    let hash_hex = if let Some(exp) = expected_sha256.filter(|s| !s.trim().is_empty()) {
        verify_sha256_bytes(&buf, exp, label)?
    } else {
        sha256_bytes_hex(&buf)
    };
    on_progress(buf.len() as u64, total.or(Some(buf.len() as u64)), speed_bps);
    Ok((buf, hash_hex))
}

/// Atomically installs a validated executable binary (`PE`/`Mach-O`/`ELF` + Unix `+x`)
/// via a `.part` temp file so an interrupted write never corrupts the existing binary.
pub fn write_binary_atomic(dest_path: &Path, bytes: &[u8], min_bytes: u64) -> Result<u64, String> {
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Не удалось создать папку {}: {e}", parent.display()))?;
    }
    let part_path = dest_path.with_extension("asrx_part");
    let _ = fs::remove_file(&part_path);
    {
        let mut f = File::create(&part_path)
            .map_err(|e| format!("Ошибка создания временного файла: {e}"))?;
        f.write_all(bytes)
            .map_err(|e| format!("Ошибка записи бинарника: {e}"))?;
        f.sync_all()
            .map_err(|e| format!("Ошибка синхронизации диска: {e}"))?;
    }
    let size = match crate::torrserver::validate_pe_binary(&part_path, min_bytes) {
        Ok(sz) => sz,
        Err(err) => {
            let _ = fs::remove_file(&part_path);
            return Err(err);
        }
    };
    if dest_path.exists() {
        let _ = fs::remove_file(dest_path);
    }
    if let Err(err) = fs::rename(&part_path, dest_path) {
        let _ = fs::remove_file(&part_path);
        return Err(format!("Ошибка замены бинарника: {err}"));
    }
    let _ = torrserver_platform::set_executable_permission(dest_path);
    Ok(size)
}
