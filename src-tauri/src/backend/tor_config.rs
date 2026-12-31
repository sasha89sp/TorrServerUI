//! Tor configuration (`torrc`), log capture, startup verification, and ControlPort NEWNYM helper.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::Duration;

use crate::backend::awg_config::is_loopback_port_open;
use crate::backend::sidecars::find_binary_on_disk;

pub fn tor_dir(userdata_dir: &Path) -> PathBuf {
    let preferred = userdata_dir.join("tor");
    #[cfg(target_os = "windows")]
    {
        if !preferred.to_string_lossy().is_ascii() && windows_short_path(&preferred).is_none() {
            if let Ok(pub_dir) = std::env::var("PUBLIC") {
                let ascii_fb = PathBuf::from(pub_dir).join("AsrX").join("tor");
                if ascii_fb.to_string_lossy().is_ascii() && fs::create_dir_all(&ascii_fb).is_ok() {
                    return ascii_fb;
                }
            }
            let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
            let fb = PathBuf::from(format!("{drive}\\AsrX_tor"));
            if fb.to_string_lossy().is_ascii() && fs::create_dir_all(&fb).is_ok() {
                return fb;
            }
        }
    }
    let _ = fs::create_dir_all(&preferred);
    preferred
}

pub fn tor_log_path(userdata_dir: &Path) -> PathBuf {
    tor_dir(userdata_dir).join("tor.log")
}

pub fn read_tor_settings(userdata_dir: &Path) -> (u16, String) {
    let mut tor_port = 10809u16;
    let mut bridges = String::new();
    if let Ok(raw) = fs::read_to_string(userdata_dir.join("amnezia_settings.json")) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(t) = v.get("tor") {
                if let Some(p) = t.get("local_socks_port").and_then(|x| x.as_u64()) {
                    if (1024..=65535).contains(&p) {
                        tor_port = p as u16;
                    }
                }
                if let Some(b) = t.get("bridges_text").and_then(|x| x.as_str()) {
                    bridges = b.to_string();
                }
            }
        }
    }
    (tor_port, bridges)
}

#[cfg(target_os = "windows")]
fn windows_short_path(path: &Path) -> Option<String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    #[link(name = "kernel32")]
    extern "system" {
        fn GetShortPathNameW(lpsz_long_path: *const u16, lpsz_short_path: *mut u16, cch_buffer: u32) -> u32;
    }
    let wide: Vec<u16> = OsStr::new(path).encode_wide().chain(std::iter::once(0)).collect();
    let needed = unsafe { GetShortPathNameW(wide.as_ptr(), std::ptr::null_mut(), 0) };
    if needed == 0 {
        return None;
    }
    let mut buf = vec![0u16; needed as usize];
    let written = unsafe { GetShortPathNameW(wide.as_ptr(), buf.as_mut_ptr(), needed) };
    if written == 0 || written >= needed {
        return None;
    }
    let short = std::ffi::OsString::from_wide(&buf[..written as usize]);
    let s = short.to_string_lossy().to_string();
    if s.is_ascii() { Some(s) } else { None }
}

/// Formats a filesystem path for `torrc`. On Windows, converts non-ASCII (e.g. Cyrillic) paths
/// to ASCII 8.3 short paths and normalizes `\` → `/` so Tor's parser never treats `\U`/`\t` as escapes.
fn format_torrc_path(path: &Path) -> String {
    #[cfg(target_os = "windows")]
    {
        let raw = windows_short_path(path).unwrap_or_else(|| path.to_string_lossy().to_string());
        let slash = raw.replace('\\', "/").replace('"', "\\\"");
        return format!("\"{slash}\"");
    }
    #[cfg(not(target_os = "windows"))]
    {
        let s = path.to_string_lossy().replace('\\', "/").replace('"', "\\\"");
        format!("\"{s}\"")
    }
}

fn find_tor_data_file(userdata_dir: &Path, tor_work_dir: &Path, file_name: &str) -> Option<PathBuf> {
    let mut dirs = vec![
        tor_work_dir.to_path_buf(),
        userdata_dir.join("Bin"),
        userdata_dir.join("tor"),
    ];
    if let Ok(fd) = std::env::var("ASRX_FILES_DIR") {
        dirs.push(PathBuf::from(fd).join("UserData").join("tor"));
    }
    if let Ok(nb) = std::env::var("ASRX_NO_BACKUP_DIR") {
        dirs.push(PathBuf::from(nb));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            dirs.push(exe_dir.to_path_buf());
            dirs.push(exe_dir.join("sidecars"));
            if let Some(contents_dir) = exe_dir.parent() {
                dirs.push(contents_dir.join("Resources").join("data"));
                dirs.push(contents_dir.join("Resources").join("sidecars"));
                dirs.push(contents_dir.join("Resources"));
            }
        }
    }
    for d in dirs {
        let p = d.join(file_name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn prepare_torrc(userdata_dir: &Path) -> Result<(PathBuf, u16), String> {
    let dir = tor_dir(userdata_dir);
    let (tor_port, bridges) = read_tor_settings(userdata_dir);
    let ctrl_port = tor_port.saturating_add(10);

    let mut torrc = format!(
        "SocksPort 127.0.0.1:{tor_port}\n\
         ControlPort 127.0.0.1:{ctrl_port}\n\
         CookieAuthentication 1\n\
         DataDirectory .\n\
         Log notice stdout\n\
         AvoidDiskWrites 1\n",
    );

    for (key, fname) in [("GeoIPFile", "geoip"), ("GeoIPv6File", "geoip6")] {
        if let Some(p) = find_tor_data_file(userdata_dir, &dir, fname) {
            torrc.push_str(&format!("{key} {}\n", format_torrc_path(&p)));
        }
    }

    let bridge_lines: Vec<&str> = bridges
        .split(['\n', '\r', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .collect();

    if !bridge_lines.is_empty() {
        let needs_pt = bridge_lines.iter().any(|l| {
            let low = l.strip_prefix("Bridge ").unwrap_or(l).trim().to_ascii_lowercase();
            low.starts_with("obfs4 ") || low.starts_with("snowflake ") || low.starts_with("webtunnel ")
        });
        if let Some((lb_path, _)) =
            find_binary_on_disk(userdata_dir, &["lyrebird.exe", "liblyrebird.so", "lyrebird"])
        {
            #[cfg(target_os = "windows")]
            let effective_lb = {
                let is_ascii = lb_path.to_string_lossy().is_ascii() || windows_short_path(&lb_path).is_some();
                if !is_ascii {
                    let dst = dir.join(lb_path.file_name().unwrap_or_default());
                    if (!dst.exists() || fs::metadata(&dst).ok().map(|m| m.len()) != fs::metadata(&lb_path).ok().map(|m| m.len()))
                        && fs::copy(&lb_path, &dst).is_ok()
                    {
                        dst
                    } else if dst.exists() {
                        dst
                    } else {
                        lb_path
                    }
                } else {
                    lb_path
                }
            };
            #[cfg(not(target_os = "windows"))]
            let effective_lb = lb_path;
            torrc.push_str("UseBridges 1\n");
            torrc.push_str(&format!(
                "ClientTransportPlugin obfs4,snowflake,webtunnel exec {}\n",
                format_torrc_path(&effective_lb)
            ));
        } else if needs_pt {
            return Err(
                "Для мостов obfs4/snowflake/webtunnel требуется бинарник lyrebird (не найден рядом с AsrX.exe или в UserData/Bin/)"
                    .to_string(),
            );
        } else {
            torrc.push_str("UseBridges 1\n");
        }
        for line in bridge_lines {
            let clean = line.strip_prefix("Bridge ").unwrap_or(line).trim();
            torrc.push_str(&format!("Bridge {clean}\n"));
        }
    }

    let torrc_path = dir.join("torrc");
    fs::write(&torrc_path, torrc).map_err(|e| format!("Не удалось записать torrc: {e}"))?;
    Ok((torrc_path, tor_port))
}

pub fn open_tor_log_stdio(userdata_dir: &Path) -> (Stdio, Stdio) {
    let log_path = tor_log_path(userdata_dir);
    match fs::File::create(&log_path) {
        Ok(file) => {
            let err = file.try_clone().map(Stdio::from).unwrap_or_else(|_| Stdio::null());
            (Stdio::from(file), err)
        }
        Err(_) => (Stdio::null(), Stdio::null()),
    }
}

fn run_tor_verify_probe(bin_path: &Path, torrc_path: &Path) -> String {
    let mut cmd = std::process::Command::new(bin_path);
    cmd.args(["--verify-config", "-f"])
        .arg(torrc_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = torrc_path.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    match cmd.output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let all_text = format!("{stdout}\n{stderr}");
            let err_lines = all_text
                .lines()
                .map(str::trim)
                .filter(|l| l.contains("[err]") || l.contains("[warn]") || l.contains("Error") || l.contains("failed") || l.contains("Could not"))
                .collect::<Vec<_>>()
                .join(" | ");
            if !err_lines.is_empty() {
                return err_lines.chars().take(480).collect();
            }
            let combined = [stdout, stderr]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" | ");
            if !combined.is_empty() {
                return combined.chars().take(480).collect();
            }
            if !out.status.success() {
                return format!("verify-config exit={:?}", out.status.code());
            }
            "verify-config ok (empty output)".to_string()
        }
        Err(e) => format!("verify-config spawn err: {e}"),
    }
}

fn inspect_tor_env_hint(userdata_dir: &Path, bin_path: Option<&Path>, tor_port: u16) -> String {
    let mut hints: Vec<String> = Vec::new();
    let ctrl_port = tor_port.saturating_add(10);
    if is_loopback_port_open(tor_port) {
        hints.push(format!("порт {tor_port} уже занят"));
    }
    if is_loopback_port_open(ctrl_port) {
        hints.push(format!("ControlPort {ctrl_port} уже занят"));
    }
    if let Some(bp) = bin_path {
        let size_kb = fs::metadata(bp).map(|m| m.len() / 1024).unwrap_or(0);
        let dir_dlls = bp
            .parent()
            .and_then(|d| fs::read_dir(d).ok())
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        if name.to_ascii_lowercase().ends_with(".dll") { Some(name) } else { None }
                    })
                    .take(8)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        hints.push(format!(
            "bin={} ({size_kb}KB, dlls=[{}])",
            bp.file_name().and_then(|n| n.to_str()).unwrap_or("tor"),
            if dir_dlls.is_empty() { "нет .dll".to_string() } else { dir_dlls.join(",") }
        ));
        let torrc = tor_dir(userdata_dir).join("torrc");
        hints.push(run_tor_verify_probe(bp, &torrc));
    }
    hints.join("; ")
}

pub fn read_last_tor_error_with_bin(
    userdata_dir: &Path,
    bin_path: Option<&Path>,
    tor_port: u16,
    exit_code: Option<i32>,
) -> String {
    let log_path = tor_log_path(userdata_dir);
    let tail = fs::read_to_string(&log_path)
        .ok()
        .and_then(|txt| {
            txt.lines()
                .rev()
                .map(str::trim)
                .find(|l| {
                    !l.is_empty()
                        && (l.contains("[err]") || l.contains("[warn]") || l.contains("Failed"))
                })
                .or_else(|| txt.lines().rev().map(str::trim).find(|l| !l.is_empty()))
                .map(|s| s.chars().take(220).collect::<String>())
        })
        .unwrap_or_default();
    let code_str = exit_code.map(|c| c.to_string()).unwrap_or_else(|| "?".to_string());
    let has_explicit_err = tail.contains("[err]") || tail.contains("Failed") || tail.contains("[warn]");
    if tail.is_empty() || (!has_explicit_err && tail.len() < 80) {
        let diag = inspect_tor_env_hint(userdata_dir, bin_path, tor_port);
        if diag.is_empty() && tail.is_empty() {
            format!("Tor завершился сразу (код {code_str}). Проверьте права доступа, порт и tor.log.")
        } else if tail.is_empty() {
            format!("Tor завершился сразу (код {code_str}): {diag}")
        } else if diag.is_empty() {
            format!("Tor завершился (код {code_str}): {tail}")
        } else {
            format!("Tor завершился (код {code_str}): {tail} | {diag}")
        }
    } else {
        format!("Tor завершился (код {code_str}): {tail}")
    }
}

pub fn read_last_tor_error(userdata_dir: &Path, exit_code: Option<i32>) -> String {
    let (tor_port, _) = read_tor_settings(userdata_dir);
    read_last_tor_error_with_bin(userdata_dir, None, tor_port, exit_code)
}

pub fn verify_tor_child(
    child: &mut Child,
    userdata_dir: &Path,
    bin_path: &Path,
    tor_port: u16,
) -> Result<(), String> {
    for _ in 0..16 {
        if is_loopback_port_open(tor_port) {
            return Ok(());
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(read_last_tor_error_with_bin(
                userdata_dir,
                Some(bin_path),
                tor_port,
                status.code(),
            ));
        }
        std::thread::sleep(Duration::from_millis(125));
    }
    if let Ok(Some(status)) = child.try_wait() {
        return Err(read_last_tor_error_with_bin(
            userdata_dir,
            Some(bin_path),
            tor_port,
            status.code(),
        ));
    }
    Ok(())
}

pub fn read_tor_log_tail_text(userdata_dir: &Path, max_lines: usize) -> String {
    let path = tor_log_path(userdata_dir);
    let text = fs::read_to_string(&path).unwrap_or_default();
    let limit = max_lines.clamp(10, 400);
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(limit);
    lines[start..].join("\n")
}

/// Sends `SIGNAL NEWNYM` to Tor's local ControlPort using `control_auth_cookie` when present.
pub fn request_tor_newnym(userdata_dir: &Path) -> Result<String, String> {
    let (tor_port, _) = read_tor_settings(userdata_dir);
    let ctrl_port = tor_port.saturating_add(10);
    let addr: SocketAddr = ([127, 0, 0, 1], ctrl_port).into();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
        .map_err(|_| format!("ControlPort Tor 127.0.0.1:{ctrl_port} недоступен — сначала запустите Tor"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

    let cookie_path = tor_dir(userdata_dir).join("control_auth_cookie");
    let auth_cmd = match fs::read(&cookie_path) {
        Ok(bytes) if !bytes.is_empty() => {
            let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            format!("AUTHENTICATE {hex}\r\n")
        }
        _ => "AUTHENTICATE\r\n".to_string(),
    };

    let mut reader = BufReader::new(
        stream
            .try_clone()
            .map_err(|e| format!("Ошибка сокета ControlPort: {e}"))?,
    );
    stream
        .write_all(auth_cmd.as_bytes())
        .map_err(|e| format!("Ошибка отправки AUTHENTICATE: {e}"))?;
    let mut auth_resp = String::new();
    let _ = reader.read_line(&mut auth_resp);
    if !auth_resp.starts_with("250") {
        return Err(format!("Tor отклонил авторизацию ControlPort: {}", auth_resp.trim()));
    }

    stream
        .write_all(b"SIGNAL NEWNYM\r\nQUIT\r\n")
        .map_err(|e| format!("Ошибка отправки SIGNAL NEWNYM: {e}"))?;
    let mut sig_resp = String::new();
    let _ = reader.read_line(&mut sig_resp);
    if !sig_resp.starts_with("250") {
        return Err(format!("Tor отклонил смену цепочки: {}", sig_resp.trim()));
    }
    Ok(format!("Новая цепочка Tor запрошена (NEWNYM · :{ctrl_port})"))
}
