#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::path::PathBuf;
use torrserver_core::AutostartMode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutostartStatus {
    pub mode: AutostartMode,
    pub needs_repair: bool,
    pub recorded_target: Option<String>,
    pub current_exe: String,
}

pub fn inspect_autostart(configured_mode: AutostartMode) -> AutostartStatus {
    let current_exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    #[cfg(target_os = "windows")]
    {
        inspect_windows_autostart(configured_mode, current_exe)
    }

    #[cfg(target_os = "macos")]
    {
        inspect_macos_autostart(configured_mode, current_exe)
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        AutostartStatus {
            mode: configured_mode,
            needs_repair: false,
            recorded_target: None,
            current_exe,
        }
    }
}

pub fn apply_autostart(
    mode: AutostartMode,
    start_minimized: bool,
) -> Result<AutostartStatus, String> {
    #[cfg(target_os = "windows")]
    {
        apply_windows_autostart(mode, start_minimized)?;
        Ok(inspect_autostart(mode))
    }

    #[cfg(target_os = "macos")]
    {
        apply_macos_autostart(mode, start_minimized)?;
        Ok(inspect_autostart(mode))
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = start_minimized;
        Ok(inspect_autostart(mode))
    }
}

#[cfg(target_os = "windows")]
const REG_RUN_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(target_os = "windows")]
const REG_VALUE_NAME: &str = "AsrX";
#[cfg(target_os = "windows")]
const LEGACY_REG_VALUE_NAME: &str = "TorrServerUI";

#[cfg(target_os = "windows")]
fn startup_dir_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup"),
    )
}

#[cfg(target_os = "windows")]
fn startup_shortcut_path() -> Option<PathBuf> {
    Some(startup_dir_path()?.join("AsrX.lnk"))
}

#[cfg(target_os = "windows")]
fn normalize_win_path(raw: &str) -> String {
    raw.trim()
        .trim_matches('"')
        .replace('/', "\\")
        .to_lowercase()
}

#[cfg(target_os = "windows")]
fn extract_exe_from_command(cmd: &str) -> String {
    let trimmed = cmd.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return rest[..end].to_string();
        }
    }
    trimmed
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_string()
}

#[cfg(target_os = "windows")]
fn read_registry_target() -> Option<String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu.open_subkey(REG_RUN_PATH).ok()?;
    let cmd: String = key
        .get_value(REG_VALUE_NAME)
        .or_else(|_| key.get_value(LEGACY_REG_VALUE_NAME))
        .ok()?;
    Some(extract_exe_from_command(&cmd))
}

#[cfg(target_os = "windows")]
fn read_shortcut_target(lnk_path: &std::path::Path) -> Option<String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    if !lnk_path.exists() {
        return None;
    }

    let script = "$ws = New-Object -ComObject WScript.Shell; $s = $ws.CreateShortcut($env:TSUI_LNK); Write-Output $s.TargetPath";
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", script])
        .env("TSUI_LNK", lnk_path)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }
    let target = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if target.is_empty() {
        None
    } else {
        Some(target)
    }
}

#[cfg(target_os = "windows")]
fn inspect_windows_autostart(configured_mode: AutostartMode, current_exe: String) -> AutostartStatus {
    let current_norm = normalize_win_path(&current_exe);

    match configured_mode {
        AutostartMode::Off => AutostartStatus {
            mode: AutostartMode::Off,
            needs_repair: false,
            recorded_target: None,
            current_exe,
        },
        AutostartMode::Registry => {
            let recorded = read_registry_target();
            let needs_repair = match &recorded {
                Some(t) => normalize_win_path(t) != current_norm,
                None => true,
            };
            AutostartStatus {
                mode: AutostartMode::Registry,
                needs_repair,
                recorded_target: recorded,
                current_exe,
            }
        }
        AutostartMode::Shortcut => {
            let recorded = startup_shortcut_path()
                .and_then(|p| read_shortcut_target(&p))
                .or_else(|| {
                    startup_dir_path()
                        .map(|d| d.join("TorrServerUI.lnk"))
                        .and_then(|p| read_shortcut_target(&p))
                });
            let needs_repair = match &recorded {
                Some(t) => normalize_win_path(t) != current_norm,
                None => true,
            };
            AutostartStatus {
                mode: AutostartMode::Shortcut,
                needs_repair,
                recorded_target: recorded,
                current_exe,
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn remove_registry_entry() {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_WRITE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey_with_flags(REG_RUN_PATH, KEY_WRITE) {
        let _ = key.delete_value(REG_VALUE_NAME);
        let _ = key.delete_value(LEGACY_REG_VALUE_NAME);
    }
}

#[cfg(target_os = "windows")]
fn remove_shortcut_entry() {
    if let Some(lnk) = startup_shortcut_path() {
        if lnk.exists() {
            let _ = std::fs::remove_file(lnk);
        }
    }
    if let Some(legacy) = startup_dir_path().map(|d| d.join("TorrServerUI.lnk")) {
        if legacy.exists() {
            let _ = std::fs::remove_file(legacy);
        }
    }
}

#[cfg(target_os = "windows")]
fn apply_windows_autostart(mode: AutostartMode, start_minimized: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let exe = std::env::current_exe().map_err(|e| format!("Cannot resolve exe path: {e}"))?;
    let exe_str = exe.to_string_lossy().to_string();
    let args = if start_minimized { "--minimized" } else { "" };

    // Always remove the opposite/legacy mechanism so only one entry exists cleanly.
    remove_registry_entry();
    remove_shortcut_entry();

    match mode {
        AutostartMode::Off => Ok(()),
        AutostartMode::Registry => {
            let hkcu = RegKey::predef(HKEY_CURRENT_USER);
            let (key, _) = hkcu
                .create_subkey(REG_RUN_PATH)
                .map_err(|e| format!("Failed to open HKCU Run key: {e}"))?;
            let value = if args.is_empty() {
                format!("\"{exe_str}\"")
            } else {
                format!("\"{exe_str}\" {args}")
            };
            key.set_value(REG_VALUE_NAME, &value)
                .map_err(|e| format!("Failed to write HKCU Run value: {e}"))?;
            Ok(())
        }
        AutostartMode::Shortcut => {
            let lnk = startup_shortcut_path()
                .ok_or_else(|| "APPDATA Startup folder is unavailable".to_string())?;
            if let Some(parent) = lnk.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to prepare Startup folder: {e}"))?;
            }
            let workdir = exe
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();

            let script = "$ws = New-Object -ComObject WScript.Shell; \
                          $s = $ws.CreateShortcut($env:TSUI_LNK); \
                          $s.TargetPath = $env:TSUI_TARGET; \
                          $s.Arguments = $env:TSUI_ARGS; \
                          $s.WorkingDirectory = $env:TSUI_WORKDIR; \
                          $s.Save()";

            let status = Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", script])
                .env("TSUI_LNK", &lnk)
                .env("TSUI_TARGET", &exe_str)
                .env("TSUI_ARGS", args)
                .env("TSUI_WORKDIR", workdir)
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("Failed to run WScript.Shell shortcut creation: {e}"))?;

            if !status.success() {
                return Err(format!("Shortcut creation failed with exit code {:?}", status.code()));
            }
            Ok(())
        }
    }
}

#[cfg(target_os = "macos")]
fn macos_launch_agent_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join("Library")
            .join("LaunchAgents")
            .join("com.torrserverui.app.plist"),
    )
}

#[cfg(target_os = "macos")]
fn inspect_macos_autostart(configured_mode: AutostartMode, current_exe: String) -> AutostartStatus {
    if configured_mode == AutostartMode::Off {
        return AutostartStatus {
            mode: AutostartMode::Off,
            needs_repair: false,
            recorded_target: None,
            current_exe,
        };
    }
    let plist = macos_launch_agent_path();
    let content = plist.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
    let needs_repair = match &content {
        Some(raw) => !raw.contains(&current_exe),
        None => true,
    };
    AutostartStatus {
        mode: configured_mode,
        needs_repair,
        recorded_target: plist.map(|p| p.to_string_lossy().to_string()),
        current_exe,
    }
}

#[cfg(target_os = "macos")]
fn apply_macos_autostart(mode: AutostartMode, start_minimized: bool) -> Result<(), String> {
    let plist_path = macos_launch_agent_path()
        .ok_or_else(|| "HOME directory is unavailable for macOS LaunchAgent".to_string())?;
    if mode == AutostartMode::Off {
        if plist_path.exists() {
            let _ = std::fs::remove_file(&plist_path);
        }
        return Ok(());
    }
    if let Some(parent) = plist_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create LaunchAgents directory: {e}"))?;
    }
    let exe = std::env::current_exe().map_err(|e| format!("Cannot resolve exe path: {e}"))?;
    let exe_str = exe.to_string_lossy();
    let min_arg = if start_minimized {
        "\n    <string>--minimized</string>"
    } else {
        ""
    };
    let plist_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>com.torrserverui.app</string>
  <key>ProgramArguments</key>
  <array>
    <string>{exe_str}</string>{min_arg}
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
"#
    );
    std::fs::write(&plist_path, plist_xml)
        .map_err(|e| format!("Failed to write macOS LaunchAgent plist: {e}"))
}
