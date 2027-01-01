//! Shared stderr log capture, fast-exit verification, and Unix process-tree cleanup for sidecars.

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::Duration;

pub fn sidecar_log_path(userdata_dir: &Path, id: &str) -> PathBuf {
    let dir = userdata_dir.join("Logs");
    let _ = fs::create_dir_all(&dir);
    dir.join(format!("{id}-stderr.log"))
}

pub fn open_sidecar_log_stdio(userdata_dir: &Path, id: &str) -> (Stdio, Stdio) {
    let log_path = sidecar_log_path(userdata_dir, id);
    match OpenOptions::new().create(true).write(true).truncate(true).open(&log_path) {
        Ok(file) => {
            let err = file.try_clone().map(Stdio::from).unwrap_or_else(|_| Stdio::null());
            (Stdio::from(file), err)
        }
        Err(_) => (Stdio::null(), Stdio::null()),
    }
}

pub fn read_sidecar_log_tail(userdata_dir: &Path, id: &str) -> String {
    let path = sidecar_log_path(userdata_dir, id);
    fs::read_to_string(&path)
        .ok()
        .map(|s| {
            s.lines()
                .rev()
                .filter(|l| !l.trim().is_empty())
                .take(4)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join(" | ")
                .chars()
                .take(360)
                .collect()
        })
        .unwrap_or_default()
}

pub fn verify_fast_exit(
    child: &mut Child,
    userdata_dir: &Path,
    id: &str,
    label: &str,
) -> Result<(), String> {
    std::thread::sleep(Duration::from_millis(220));
    if let Ok(Some(status)) = child.try_wait() {
        let tail = read_sidecar_log_tail(userdata_dir, id);
        return if tail.is_empty() {
            Err(format!("{label} завершился сразу после запуска ({status})"))
        } else {
            Err(format!("{label} завершился сразу после запуска ({status}): {tail}"))
        };
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn kill_unix_tree(pid: u32) {
    use std::process::Command;
    let p = pid.to_string();
    let _ = Command::new("pkill")
        .args(["-TERM", "-P", &p])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = Command::new("kill")
        .args(["-TERM", &p])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn wait_or_kill_child(child: &mut Child) {
    #[cfg(not(target_os = "windows"))]
    {
        for _ in 0..8 {
            if let Ok(Some(_)) = child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(target_os = "macos")]
pub fn ensure_macos_tun_allowed(route_mode: torrserver_core::vpn_types::VpnRouteMode) -> Result<(), String> {
    if route_mode != torrserver_core::vpn_types::VpnRouteMode::Tun {
        return Ok(());
    }
    let is_root = std::process::Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
        .unwrap_or(false);
    if !is_root {
        return Err(
            "Режим TUN (utun) на macOS требует прав администратора (root). Переключите режим VPN на «Системный прокси» или «Только прокси-порт».".to_string()
        );
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn ensure_macos_tun_allowed(_route_mode: torrserver_core::vpn_types::VpnRouteMode) -> Result<(), String> {
    Ok(())
}
