//! OS integration helpers for Tauri v2 (no `wry`/`tao` dependencies):
//! - Windows WinINET user-level system proxy toggle (via `reg.exe`, no admin/UAC)
//! - Windows autostart toggle (`HKCU\...\Run`, off / normal / minimized)

#[cfg(target_os = "windows")]
use std::process::{Command, Stdio};

#[cfg(target_os = "windows")]
fn run_reg(args: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let status = Command::new("reg")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("Ошибка reg.exe: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("reg.exe завершился с кодом {:?}", status.code()))
    }
}

pub fn set_windows_system_proxy(enable: bool, host_port: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";
        if enable {
            let server = host_port.trim();
            if server.is_empty() {
                return Err("Не указан адрес прокси (например 127.0.0.1:10810)".to_string());
            }
            run_reg(&["add", key, "/v", "ProxyServer", "/t", "REG_SZ", "/d", server, "/f"])?;
            run_reg(&["add", key, "/v", "ProxyEnable", "/t", "REG_DWORD", "/d", "1", "/f"])?;
        } else {
            run_reg(&["add", key, "/v", "ProxyEnable", "/t", "REG_DWORD", "/d", "0", "/f"])?;
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (enable, host_port);
        Err("Системный прокси WinINET доступен только на Windows".to_string())
    }
}

pub fn set_windows_autostart(mode: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        let name = "AsrXPortable";
        if mode == "off" {
            let _ = run_reg(&["delete", key, "/v", name, "/f"]);
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let val = if mode == "minimized" {
            format!("\"{}\" --minimized", exe.display())
        } else {
            format!("\"{}\"", exe.display())
        };
        run_reg(&["add", key, "/v", name, "/t", "REG_SZ", "/d", &val, "/f"])
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = mode;
        Err("Автозапуск реестра доступен только на Windows".to_string())
    }
}
