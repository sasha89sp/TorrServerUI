//! Safe cross-platform browser URL launcher.
//! On Windows, resolves the real browser executable from `UserChoice` / `HKCR\https`
//! (falling back to installed browsers) and launches it directly via `Command::new(exe).arg(url)`
//! so we never flash `cmd.exe` and never trigger Windows' modal "Приложение не найдено" dialog.

#[cfg(target_os = "windows")]
use std::path::{Path, PathBuf};
#[cfg(target_os = "windows")]
use std::process::Command;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Opens an `http://` or `https://` URL directly in the user's browser on Windows.
/// Returns `Ok(())` once the browser process is spawned.
#[cfg(target_os = "windows")]
pub fn open_web_url_windows(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err("Разрешены только http:// и https:// ссылки".to_string());
    }
    if trimmed.chars().any(|c| c == '\0' || c == '\r' || c == '\n') {
        return Err("Некорректные символы в ссылке".to_string());
    }

    if let Some(exe) = resolve_registered_browser_exe() {
        if spawn_browser(&exe, trimmed).is_ok() {
            return Ok(());
        }
    }

    for exe in known_installed_browsers() {
        if spawn_browser(&exe, trimmed).is_ok() {
            return Ok(());
        }
    }

    Err(format!(
        "Не найден установленный браузер для открытия ссылки (проверьте браузер по умолчанию в Windows): {trimmed}"
    ))
}

#[cfg(target_os = "windows")]
fn spawn_browser(exe: &Path, url: &str) -> Result<(), String> {
    Command::new(exe)
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{}: {e}", exe.display()))
}

#[cfg(target_os = "windows")]
fn reg_query_value(key: &str, value_name: Option<&str>) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let mut cmd = Command::new("reg");
    cmd.args(["query", key]);
    if let Some(name) = value_name {
        cmd.args(["/v", name]);
    } else {
        cmd.arg("/ve");
    }
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if let Some(idx) = line.find("REG_SZ") {
            let val = line[idx + "REG_SZ".len()..].trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
        if let Some(idx) = line.find("REG_EXPAND_SZ") {
            let val = line[idx + "REG_EXPAND_SZ".len()..].trim();
            if !val.is_empty() {
                return Some(expand_env_vars(val));
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn expand_env_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after_start = &rest[start + 1..];
        if let Some(end) = after_start.find('%') {
            let var_name = &after_start[..end];
            if let Ok(val) = std::env::var(var_name) {
                out.push_str(&val);
            } else {
                out.push('%');
                out.push_str(var_name);
                out.push('%');
            }
            rest = &after_start[end + 1..];
        } else {
            out.push('%');
            rest = after_start;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(target_os = "windows")]
fn extract_exe_from_command(cmd_line: &str) -> Option<PathBuf> {
    let trimmed = cmd_line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if let Some(after_quote) = trimmed.strip_prefix('"') {
        let end = after_quote.find('"')?;
        &after_quote[..end]
    } else {
        // Unquoted path: prefer splitting at `.exe` boundary so paths with spaces still resolve.
        let lower = trimmed.to_ascii_lowercase();
        if let Some(pos) = lower.find(".exe") {
            &trimmed[..pos + 4]
        } else {
            trimmed.split_whitespace().next()?
        }
    };
    let path = PathBuf::from(candidate.trim());
    if path.is_file() {
        Some(path)
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
fn resolve_registered_browser_exe() -> Option<PathBuf> {
    for scheme in ["https", "http"] {
        let choice_key = format!(
            r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\{scheme}\UserChoice"
        );
        if let Some(prog_id) = reg_query_value(&choice_key, Some("ProgId")) {
            let cmd_key = format!(r"HKCR\{prog_id}\shell\open\command");
            if let Some(cmd_line) = reg_query_value(&cmd_key, None) {
                if let Some(exe) = extract_exe_from_command(&cmd_line) {
                    return Some(exe);
                }
            }
            let cur_cmd_key = format!(r"HKCU\Software\Classes\{prog_id}\shell\open\command");
            if let Some(cmd_line) = reg_query_value(&cur_cmd_key, None) {
                if let Some(exe) = extract_exe_from_command(&cmd_line) {
                    return Some(exe);
                }
            }
        }
    }

    for fallback_key in [r"HKCR\https\shell\open\command", r"HKCR\http\shell\open\command"] {
        if let Some(cmd_line) = reg_query_value(fallback_key, None) {
            if let Some(exe) = extract_exe_from_command(&cmd_line) {
                return Some(exe);
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn known_installed_browsers() -> Vec<PathBuf> {
    let pf = std::env::var_os("ProgramFiles").map(PathBuf::from);
    let pf86 = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from);
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);

    let mut candidates: Vec<PathBuf> = Vec::new();
    let push_if = |list: &mut Vec<PathBuf>, base: &Option<PathBuf>, rel: &str| {
        if let Some(b) = base {
            let p = b.join(rel);
            if p.is_file() {
                list.push(p);
            }
        }
    };

    push_if(&mut candidates, &pf, r"Google\Chrome\Application\chrome.exe");
    push_if(&mut candidates, &pf86, r"Google\Chrome\Application\chrome.exe");
    push_if(&mut candidates, &local, r"Google\Chrome\Application\chrome.exe");
    push_if(&mut candidates, &local, r"Yandex\YandexBrowser\Application\browser.exe");
    push_if(&mut candidates, &pf86, r"Yandex\YandexBrowser\Application\browser.exe");
    push_if(&mut candidates, &pf, r"Mozilla Firefox\firefox.exe");
    push_if(&mut candidates, &pf86, r"Mozilla Firefox\firefox.exe");
    push_if(&mut candidates, &pf, r"BraveSoftware\Brave-Browser\Application\brave.exe");
    push_if(&mut candidates, &local, r"BraveSoftware\Brave-Browser\Application\brave.exe");
    push_if(&mut candidates, &local, r"Programs\Opera\opera.exe");
    push_if(&mut candidates, &local, r"Programs\Opera GX\opera.exe");
    push_if(&mut candidates, &local, r"Vivaldi\Application\vivaldi.exe");
    push_if(&mut candidates, &pf, r"Vivaldi\Application\vivaldi.exe");
    push_if(&mut candidates, &pf86, r"Microsoft\Edge\Application\msedge.exe");
    push_if(&mut candidates, &pf, r"Microsoft\Edge\Application\msedge.exe");

    candidates
}
