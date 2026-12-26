//! Persistent 10,000-event ring storage, secret redaction, log rotation, and single-file bundle export.

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use chrono::{Local, TimeZone};

use crate::backend::activity::TauriActivityEvent;

pub const MAX_ACTIVITY_RING: usize = 10_000;
const MAX_JSONL_BYTES: u64 = 12 * 1024 * 1024;
const MAX_TEXT_LOG_BYTES: u64 = 8 * 1024 * 1024;
const COMPACT_CHECK_EVERY: usize = 250;

static JSONL_APPEND_COUNT: AtomicUsize = AtomicUsize::new(0);

fn logs_dir(userdata_dir: &Path) -> PathBuf {
    userdata_dir.join("Logs")
}

pub fn ring_jsonl_path(userdata_dir: &Path) -> PathBuf {
    logs_dir(userdata_dir).join("activity-ring.jsonl")
}

pub fn app_text_log_path(userdata_dir: &Path) -> PathBuf {
    logs_dir(userdata_dir).join("torrserver-ui.log")
}

/// Redacts private keys, passwords, cookies, tokens, and full VPN URI payloads before persistence.
pub fn sanitize_log_text(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut out = input.to_string();

    for scheme in ["vpn://", "vless://", "vmess://", "trojan://", "hy2://", "hysteria2://", "ss://"] {
        while let Some(start) = out.find(scheme) {
            let tail = &out[start + scheme.len()..];
            let end_rel = tail
                .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == ')' || c == ']')
                .unwrap_or(tail.len());
            if end_rel <= 12 {
                break;
            }
            let replacement = format!("{scheme}[redacted]");
            out.replace_range(start..start + scheme.len() + end_rel, &replacement);
            // Prevent looping on the inserted marker.
            if out[start..].starts_with(&replacement) {
                break;
            }
        }
    }

    let sensitive_keys = [
        "privatekey",
        "private_key",
        "presharedkey",
        "preshared_key",
        "password",
        "passwd",
        "api_key",
        "apikey",
        "authorization",
        "cookie",
        "set-cookie",
        "access_token",
        "refresh_token",
        "bearer",
    ];
    let lower = out.to_ascii_lowercase();
    for key in sensitive_keys {
        if lower.contains(key) {
            let mut result = String::with_capacity(out.len());
            let mut idx = 0;
            let bytes = out.as_bytes();
            while idx < bytes.len() {
                let rem_lower = out[idx..].to_ascii_lowercase();
                if let Some(pos) = rem_lower.find(key) {
                    let abs = idx + pos;
                    result.push_str(&out[idx..abs + key.len()]);
                    let after = &out[abs + key.len()..];
                    let sep_len = if let Some(ch) = after.chars().next() {
                        if ch == '=' || ch == ':' {
                            1
                        } else if after.starts_with(" =") || after.starts_with(" :") {
                            2
                        } else {
                            0
                        }
                    } else {
                        0
                    };
                    if sep_len > 0 {
                        result.push_str(&after[..sep_len]);
                        let val_start = &after[sep_len..];
                        let trimmed_ws_len = val_start.len() - val_start.trim_start().len();
                        result.push_str(&val_start[..trimmed_ws_len]);
                        let val = &val_start[trimmed_ws_len..];
                        let end_rel = val
                            .find(|c: char| {
                                c == '&' || c == ';' || c == ',' || c == '\n' || c == '\r' || c == ' ' || c == '"'
                            })
                            .unwrap_or(val.len());
                        if !val.starts_with("[redacted]") && end_rel > 0 {
                            result.push_str("[redacted]");
                            idx = abs + key.len() + sep_len + trimmed_ws_len + end_rel;
                            continue;
                        }
                    }
                    idx = abs + key.len();
                } else {
                    result.push_str(&out[idx..]);
                    break;
                }
            }
            out = result;
        }
    }

    if out.chars().count() > 2400 {
        let truncated: String = out.chars().take(2400).collect();
        format!("{truncated}…[truncated]")
    } else {
        out
    }
}

pub fn load_persisted_ring(userdata_dir: &Path) -> VecDeque<TauriActivityEvent> {
    let mut deque = VecDeque::with_capacity(MAX_ACTIVITY_RING.min(1024));
    let path = ring_jsonl_path(userdata_dir);
    let Ok(raw) = fs::read_to_string(&path) else {
        return deque;
    };
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(ev) = serde_json::from_str::<TauriActivityEvent>(trimmed) {
            if deque.len() >= MAX_ACTIVITY_RING {
                deque.pop_front();
            }
            deque.push_back(ev);
        }
    }
    deque
}

fn compact_ring_jsonl(userdata_dir: &Path) {
    let path = ring_jsonl_path(userdata_dir);
    let Ok(meta) = fs::metadata(&path) else {
        return;
    };
    if meta.len() <= MAX_JSONL_BYTES {
        return;
    }
    let kept = load_persisted_ring(userdata_dir);
    let tmp = path.with_extension("jsonl.tmp");
    let Ok(mut file) = fs::File::create(&tmp) else {
        return;
    };
    for ev in &kept {
        if let Ok(json) = serde_json::to_string(ev) {
            let _ = file.write_all(json.as_bytes());
            let _ = file.write_all(b"\n");
        }
    }
    let _ = file.flush();
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    let _ = fs::rename(&tmp, &path);
}

pub(crate) fn append_ring_jsonl_sync(userdata_dir: &Path, ev: &TauriActivityEvent) {
    let dir = logs_dir(userdata_dir);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = ring_jsonl_path(userdata_dir);
    if let Ok(json) = serde_json::to_string(ev) {
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
            let _ = file.write_all(json.as_bytes());
            let _ = file.write_all(b"\n");
        }
    }
    let count = JSONL_APPEND_COUNT.fetch_add(1, Ordering::Relaxed);
    if count % COMPACT_CHECK_EVERY == 0 {
        compact_ring_jsonl(userdata_dir);
    }
}

pub(crate) fn append_text_log_rotated_sync(userdata_dir: &Path, ev: &TauriActivityEvent) {
    let dir = logs_dir(userdata_dir);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let log_path = app_text_log_path(userdata_dir);
    if let Ok(meta) = fs::metadata(&log_path) {
        if meta.len() >= MAX_TEXT_LOG_BYTES {
            let prev = dir.join("torrserver-ui.prev.log");
            let _ = fs::remove_file(&prev);
            let _ = fs::rename(&log_path, &prev);
        }
    }
    let ts = Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
    let detail_part = ev
        .details
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!(" | details: {}", s.replace('\n', " ⏎ ")))
        .unwrap_or_default();
    let line = format!(
        "[{ts}] [{}] [{}] [{}] [{}] {} ({} ms) | {}{}\n",
        ev.status.to_uppercase(),
        ev.module,
        ev.source,
        ev.action_title,
        ev.message,
        ev.duration_ms,
        ev.trace_id,
        detail_part
    );
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = file.write_all(line.as_bytes());
    }
}

pub fn clear_persisted_ring(userdata_dir: &Path) {
    let path = ring_jsonl_path(userdata_dir);
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
}

pub fn read_log_source_lines(userdata_dir: &Path, source: &str, max_lines: usize) -> Vec<String> {
    let limit = max_lines.clamp(10, 2000);
    let path = match source.trim().to_ascii_lowercase().as_str() {
        "vpn" | "amnezia" | "amnezia_box" | "amnezia-box" => {
            crate::backend::awg_config::vpn_log_path(userdata_dir)
        }
        "vpn_check" | "awg_check" | "check" => {
            userdata_dir.join("vpn").join("amnezia-box-check.log")
        }
        "tor" => userdata_dir.join("tor").join("tor.log"),
        "crash" => {
            let p1 = logs_dir(userdata_dir).join("crash.log");
            if p1.is_file() {
                p1
            } else {
                userdata_dir.join("crash.log")
            }
        }
        _ => app_text_log_path(userdata_dir),
    };
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let all: Vec<&str> = raw.lines().collect();
    let start = all.len().saturating_sub(limit);
    all[start..].iter().map(|s| sanitize_log_text(s)).collect()
}

pub fn read_sidecar_tail_text(userdata_dir: &Path, source: &str, max_lines: usize) -> String {
    read_log_source_lines(userdata_dir, source, max_lines).join("\n")
}

fn fmt_event_ts(timestamp_ms: i64) -> String {
    Local
        .timestamp_millis_opt(timestamp_ms)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S%.3f").to_string())
        .unwrap_or_else(|| timestamp_ms.to_string())
}

pub fn write_unified_log_bundle(
    userdata_dir: &Path,
    events: &[TauriActivityEvent],
    header_summary: &str,
) -> Result<(String, usize, u64), String> {
    let dir = logs_dir(userdata_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("Cannot create Logs dir: {e}"))?;
    let stamp = Local::now().format("%Y%m%d_%H%M%S");
    let out_path = dir.join(format!("AsrX_full_log_{stamp}.txt"));

    let mut buf = String::with_capacity(events.len().saturating_mul(160) + 16_384);
    buf.push_str("========================================================================\n");
    buf.push_str(&format!(
        "AsrX Unified Log Bundle | v{} | {} | {}/{}\n",
        env!("CARGO_PKG_VERSION"),
        Local::now().format("%Y-%m-%d %H:%M:%S"),
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    buf.push_str("========================================================================\n");
    if !header_summary.trim().is_empty() {
        buf.push_str(header_summary.trim());
        buf.push_str("\n\n");
    }

    buf.push_str(&format!(
        "=== 1. UNIFIED ACTIVITY MONITOR ({} / {} events) ===\n",
        events.len(),
        MAX_ACTIVITY_RING
    ));
    for ev in events {
        let details = ev
            .details
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!(" | details: {}", s.replace('\n', " ⏎ ")))
            .unwrap_or_default();
        buf.push_str(&format!(
            "[{}] [{}] [{}] [{}] {} — {} ({} ms) | #{}{}\n",
            fmt_event_ts(ev.timestamp_ms),
            ev.status.to_uppercase(),
            ev.module,
            ev.source,
            ev.action_title,
            ev.message,
            ev.duration_ms,
            ev.trace_id,
            details
        ));
    }

    for (title, key, lines) in [
        ("2. AWG / amnezia-box SCHEMA CHECK (amnezia-box-check.log)", "vpn_check", 200),
        ("3. VPN / amnezia-box RUNTIME TAIL (amnezia-box.log)", "vpn", 300),
        ("4. TOR RUNTIME TAIL (tor.log)", "tor", 300),
        ("5. CRASH LOG (crash.log)", "crash", 120),
        ("6. APP FILE LOG TAIL (torrserver-ui.log)", "app", 400),
    ] {
        buf.push_str(&format!("\n=== {title} ===\n"));
        let tail = read_sidecar_tail_text(userdata_dir, key, lines);
        if tail.trim().is_empty() {
            buf.push_str("(пусто или файл отсутствует)\n");
        } else {
            buf.push_str(&tail);
            buf.push('\n');
        }
    }

    let shots_dir = logs_dir(userdata_dir).join("screenshots");
    if let Ok(rd) = fs::read_dir(&shots_dir) {
        let mut shot_names: Vec<String> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) == Some("png") {
                    Some(e.file_name().to_string_lossy().to_string())
                } else {
                    None
                }
            })
            .collect();
        shot_names.sort();
        if !shot_names.is_empty() {
            buf.push_str(&format!("\n=== 7. SESSION SCREENSHOTS ({}) ===\n", shot_names.len()));
            for name in shot_names {
                buf.push_str(&format!("  UserData/Logs/screenshots/{name}\n"));
            }
        }
    }

    fs::write(&out_path, buf.as_bytes()).map_err(|e| format!("Write log bundle failed: {e}"))?;
    let size = buf.len() as u64;
    Ok((out_path.to_string_lossy().to_string(), events.len(), size))
}
