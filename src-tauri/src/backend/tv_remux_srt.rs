//! Cached SRT subtitle extraction and pure-Rust timestamp shifting for DLNA seek/remux.

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::backend::sidecars::find_binary_on_disk;

static SRT_EXTRACT_CACHE: OnceLock<Mutex<HashMap<String, (Instant, Vec<u8>)>>> = OnceLock::new();

fn srt_extract_semaphore() -> &'static tokio::sync::Semaphore {
    static SEM: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
    SEM.get_or_init(|| tokio::sync::Semaphore::new(2))
}

fn parse_srt_ts_ms(raw: &str) -> Option<i64> {
    let clean = raw.trim();
    let (hms, ms_str) = clean.split_once(',').or_else(|| clean.split_once('.'))?;
    let mut parts = hms.split(':');
    let h: i64 = parts.next()?.trim().parse().ok()?;
    let m: i64 = parts.next()?.trim().parse().ok()?;
    let s: i64 = parts.next()?.trim().parse().ok()?;
    let ms_digits: String = ms_str.chars().take_while(|c| c.is_ascii_digit()).collect();
    if ms_digits.is_empty() {
        return None;
    }
    let ms_norm = match ms_digits.len() {
        1 => format!("{ms_digits}00"),
        2 => format!("{ms_digits}0"),
        _ => ms_digits[..3].to_string(),
    };
    let ms: i64 = ms_norm.parse().ok()?;
    Some(((h * 3600 + m * 60 + s) * 1000) + ms)
}

fn format_srt_ts_ms(total_ms: i64) -> String {
    let clamped = total_ms.max(0);
    let h = clamped / 3_600_000;
    let m = (clamped % 3_600_000) / 60_000;
    let s = (clamped % 60_000) / 1000;
    let ms = clamped % 1000;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

/// Shifts a full UTF-8 SRT file backwards by `seek_secs` so one cached extraction serves every seek.
pub fn shift_srt_timestamps(raw: &[u8], seek_secs: u64) -> Vec<u8> {
    if seek_secs == 0 {
        return raw.to_vec();
    }
    let offset_ms = (seek_secs as i64).saturating_mul(1000);
    let text = String::from_utf8_lossy(raw);
    let normalized = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut out_blocks = Vec::new();
    let mut cue_idx = 1usize;

    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block.lines().collect();
        let Some(ts_pos) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let ts_line = lines[ts_pos];
        let Some((start_raw, end_rest)) = ts_line.split_once("-->") else {
            continue;
        };
        let end_tokens: Vec<&str> = end_rest.trim().split_whitespace().collect();
        let Some(end_raw) = end_tokens.first() else {
            continue;
        };
        let (Some(start_ms), Some(end_ms)) = (parse_srt_ts_ms(start_raw), parse_srt_ts_ms(end_raw)) else {
            continue;
        };
        let new_end = end_ms - offset_ms;
        if new_end <= 0 {
            continue;
        }
        let new_start = (start_ms - offset_ms).max(0);
        let extra = if end_tokens.len() > 1 {
            format!(" {}", end_tokens[1..].join(" "))
        } else {
            String::new()
        };
        let payload = &lines[ts_pos + 1..];
        if payload.is_empty() {
            continue;
        }
        out_blocks.push(format!(
            "{cue_idx}\n{} --> {}{extra}\n{}",
            format_srt_ts_ms(new_start),
            format_srt_ts_ms(new_end),
            payload.join("\n")
        ));
        cue_idx += 1;
    }

    if out_blocks.is_empty() {
        raw.to_vec()
    } else {
        let mut out = out_blocks.join("\n\n");
        out.push('\n');
        out.into_bytes()
    }
}

/// Extracts a text subtitle track once (cached per `media_url|sub={sub_idx}` for 10 min)
/// and shifts cue timestamps in memory when `seek_secs > 0`.
pub async fn extract_srt_subtitle(
    userdata_dir: &Path,
    media_url: &str,
    sub_idx: usize,
    seek_secs: u64,
) -> Result<Vec<u8>, String> {
    let cache_key = format!("{media_url}|sub={sub_idx}");
    let cache = SRT_EXTRACT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some((at, bytes)) = g.get(&cache_key) {
            if at.elapsed() < Duration::from_secs(600) {
                return Ok(shift_srt_timestamps(bytes, seek_secs));
            }
        }
    }

    let _permit = srt_extract_semaphore()
        .try_acquire()
        .map_err(|_| "Слишком много параллельных извлечений субтитров".to_string())?;

    let mut found = find_binary_on_disk(userdata_dir, &["ffmpeg.exe", "libffmpeg.so", "ffmpeg"]);
    if found.is_none() && cfg!(target_os = "android") {
        let ff = crate::platform::android_tools::tools_info().ffmpeg_path;
        if !ff.is_empty() && Path::new(&ff).is_file() {
            found = Some((ff.into(), "Android"));
        }
    }
    let Some((bin_path, _)) = found else {
        return Err("ffmpeg не найден для извлечения субтитров".to_string());
    };

    let mut cmd = tokio::process::Command::new(&bin_path);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-i",
        media_url,
        "-map",
        &format!("0:s:{sub_idx}"),
        "-c:s",
        "srt",
        "-f",
        "srt",
        "pipe:1",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let fut = async {
        let output = cmd.output().await.map_err(|e| format!("ffmpeg spawn failed: {e}"))?;
        if !output.status.success() {
            let err_tail = String::from_utf8_lossy(&output.stderr);
            let compact: String = err_tail.trim().chars().take(400).collect();
            return Err(if compact.is_empty() {
                format!("ffmpeg завершился с кодом {:?}", output.status.code())
            } else {
                format!("ffmpeg субтитры: {compact}")
            });
        }
        const MAX_SRT_BYTES: usize = 8 * 1024 * 1024;
        if output.stdout.len() > MAX_SRT_BYTES {
            return Err("Файл субтитров превышает лимит 8 МБ".to_string());
        }
        if output.stdout.is_empty() {
            return Err("Пустая дорожка субтитров".to_string());
        }
        Ok(output.stdout)
    };

    let full_bytes = tokio::time::timeout(Duration::from_secs(20), fut)
        .await
        .map_err(|_| "Таймаут извлечения субтитров (20 с)".to_string())??;

    if let Ok(mut g) = cache.lock() {
        if g.len() > 8 {
            g.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(600));
            if g.len() > 8 {
                if let Some(oldest_key) = g
                    .iter()
                    .min_by_key(|(_, (at, _))| *at)
                    .map(|(k, _)| k.clone())
                {
                    g.remove(&oldest_key);
                }
            }
        }
        g.insert(cache_key, (Instant::now(), full_bytes.clone()));
    }

    Ok(shift_srt_timestamps(&full_bytes, seek_secs))
}
