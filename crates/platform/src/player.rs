use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedPlayer {
    pub id: String,
    pub name: String,
    pub exe_path: PathBuf,
    pub source: &'static str,
}

struct PlayerSpec {
    id: &'static str,
    name: &'static str,
    exe_names: &'static [&'static str],
    relative_paths: &'static [&'static str],
}

const KNOWN_PLAYERS: &[PlayerSpec] = &[
    PlayerSpec {
        id: "potplayer",
        name: "PotPlayer",
        exe_names: &["PotPlayerMini64.exe", "PotPlayerMini.exe", "PotPlayer64.exe"],
        relative_paths: &[
            r"DAUM\PotPlayer\PotPlayerMini64.exe",
            r"DAUM\PotPlayer\PotPlayerMini.exe",
            r"PotPlayer\PotPlayerMini64.exe",
        ],
    },
    PlayerSpec {
        id: "mpv",
        name: "MPV / mpv.net",
        exe_names: &["mpv.exe", "mpvnet.exe"],
        relative_paths: &[r"mpv\mpv.exe", r"mpv.net\mpvnet.exe"],
    },
    PlayerSpec {
        id: "vlc",
        name: "VLC",
        exe_names: &["vlc.exe"],
        relative_paths: &[r"VideoLAN\VLC\vlc.exe"],
    },
    PlayerSpec {
        id: "mpc_be",
        name: "MPC-BE",
        exe_names: &["mpc-be64.exe", "mpc-be.exe"],
        relative_paths: &[r"MPC-BE x64\mpc-be64.exe", r"MPC-BE\mpc-be.exe"],
    },
    PlayerSpec {
        id: "mpc_hc",
        name: "MPC-HC",
        exe_names: &["mpc-hc64.exe", "mpc-hc.exe"],
        relative_paths: &[
            r"MPC-HC\mpc-hc64.exe",
            r"MPC-HC\mpc-hc.exe",
            r"K-Lite Codec Pack\MPC-HC64\mpc-hc64.exe",
        ],
    },
    PlayerSpec {
        id: "kmplayer",
        name: "KMPlayer",
        exe_names: &["KMPlayer64.exe", "KMPlayer.exe"],
        relative_paths: &[r"KMPlayer 64X\KMPlayer64.exe", r"The KMPlayer\KMPlayer.exe"],
    },
    PlayerSpec {
        id: "smplayer",
        name: "SMPlayer",
        exe_names: &["smplayer.exe"],
        relative_paths: &[r"SMPlayer\smplayer.exe"],
    },
    PlayerSpec {
        id: "kodi",
        name: "Kodi",
        exe_names: &["kodi.exe"],
        relative_paths: &[r"Kodi\kodi.exe"],
    },
    PlayerSpec {
        id: "light_alloy",
        name: "Light Alloy",
        exe_names: &["LA.exe"],
        relative_paths: &[r"Light Alloy\LA.exe"],
    },
    PlayerSpec {
        id: "gom",
        name: "GOM Player",
        exe_names: &["GOM.exe", "GOM64.exe"],
        relative_paths: &[r"GOM\GOMPlayer\GOM.exe", r"GRETECH\GOMPlayer\GOM.exe"],
    },
    PlayerSpec {
        id: "ace_player",
        name: "Ace Player",
        exe_names: &["ace_player.exe"],
        relative_paths: &[r"ACEStream\player\ace_player.exe"],
    },
    PlayerSpec {
        id: "jellyfin",
        name: "Jellyfin Media Player",
        exe_names: &["JellyfinMediaPlayer.exe"],
        relative_paths: &[r"Jellyfin\Jellyfin Media Player\JellyfinMediaPlayer.exe"],
    },
    PlayerSpec {
        id: "wmp",
        name: "Windows Media Player",
        exe_names: &["wmplayer.exe"],
        relative_paths: &[r"Windows Media Player\wmplayer.exe"],
    },
];

/// Auto-discovers installed video players across standard paths, Scoop/Choco/WinGet/WindowsApps,
/// Windows Registry (`App Paths`, `Uninstall`), and media file associations (`.mkv/.mp4/.avi/.m3u`).
pub fn discover_video_players() -> Vec<DetectedPlayer> {
    let mut found = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    if let Some(bundled) = crate::bundled_player::find_bundled_mpv_exe() {
        seen_ids.insert(crate::bundled_player::BUNDLED_MPV_ID.to_string());
        found.push(DetectedPlayer {
            id: crate::bundled_player::BUNDLED_MPV_ID.to_string(),
            name: "MPV (встроенный)".to_string(),
            exe_path: bundled,
            source: "bundled",
        });
    }

    let search_roots = collect_install_roots();
    for spec in KNOWN_PLAYERS {
        if let Some((path, source)) = locate_spec_player(spec, &search_roots) {
            if seen_ids.insert(spec.id.to_string()) {
                found.push(DetectedPlayer {
                    id: spec.id.to_string(),
                    name: spec.name.to_string(),
                    exe_path: path,
                    source,
                });
            }
        }
    }

    #[cfg(target_os = "windows")]
    discover_from_file_associations(&mut found, &mut seen_ids);

    #[cfg(target_os = "macos")]
    discover_macos_players(&mut found, &mut seen_ids);

    found
}

#[cfg(target_os = "macos")]
fn discover_macos_players(found: &mut Vec<DetectedPlayer>, seen_ids: &mut HashSet<String>) {
    let home_apps = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Applications"));
    let candidates: &[(&str, &str, &[&str])] = &[
        ("iina", "IINA", &["IINA.app/Contents/MacOS/iina-cli", "IINA.app/Contents/MacOS/IINA"]),
        ("vlc", "VLC", &["VLC.app/Contents/MacOS/VLC"]),
        ("mpv", "MPV", &["/opt/homebrew/bin/mpv", "/usr/local/bin/mpv", "mpv.app/Contents/MacOS/mpv"]),
    ];
    for (id, name, paths) in candidates {
        let mut resolved = Vec::new();
        for raw in *paths {
            if raw.starts_with('/') {
                resolved.push(PathBuf::from(raw));
            } else {
                resolved.push(PathBuf::from("/Applications").join(raw));
                if let Some(ref ha) = home_apps {
                    resolved.push(ha.join(raw));
                }
            }
        }
        if let Some(p) = resolved.into_iter().find(|p| p.is_file()) {
            if seen_ids.insert((*id).to_string()) {
                found.push(DetectedPlayer {
                    id: (*id).to_string(),
                    name: (*name).to_string(),
                    exe_path: p,
                    source: "macos-apps",
                });
            }
        }
    }
}

fn collect_install_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Ok(val) = std::env::var(var) {
            let p = PathBuf::from(val);
            roots.push(p.clone());
            roots.push(p.join("Programs"));
            roots.push(p.join("Microsoft").join("WindowsApps"));
            roots.push(p.join("Microsoft").join("WinGet").join("Links"));
        }
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let base = PathBuf::from(profile);
        roots.push(base.join("scoop").join("shims"));
        roots.push(base.join("scoop").join("apps"));
    }
    if let Ok(choco) = std::env::var("ChocolateyInstall") {
        roots.push(PathBuf::from(choco).join("bin"));
    } else {
        roots.push(PathBuf::from(r"C:\ProgramData\chocolatey\bin"));
    }
    roots
}

fn locate_spec_player(spec: &PlayerSpec, roots: &[PathBuf]) -> Option<(PathBuf, &'static str)> {
    for root in roots {
        for rel in spec.relative_paths {
            let candidate = root.join(rel);
            if candidate.is_file() {
                return Some((candidate, "filesystem"));
            }
        }
        for exe in spec.exe_names {
            let candidate = root.join(exe);
            if candidate.is_file() {
                return Some((candidate, "package-manager"));
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        for exe in spec.exe_names {
            if let Some(reg_path) = lookup_app_path_registry(exe) {
                return Some((reg_path, "registry-app-paths"));
            }
        }
        if let Some(uninst) = lookup_uninstall_registry(spec.name, spec.exe_names) {
            return Some((uninst, "registry-uninstall"));
        }
    }

    None
}

#[cfg(target_os = "windows")]
fn lookup_app_path_registry(exe_name: &str) -> Option<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let subkey = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}");
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let hive = RegKey::predef(root);
        if let Ok(key) = hive.open_subkey(&subkey) {
            if let Ok(raw) = key.get_value::<String, _>("") {
                let p = PathBuf::from(raw.trim().trim_matches('"'));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn lookup_uninstall_registry(display_hint: &str, exe_names: &[&str]) -> Option<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let hint_lower = display_hint.to_lowercase();
    let paths = [
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_CURRENT_USER, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    ];

    for (hive_id, sub) in paths {
        let Ok(key) = RegKey::predef(hive_id).open_subkey(sub) else {
            continue;
        };
        for name in key.enum_keys().flatten() {
            let Ok(app) = key.open_subkey(name) else {
                continue;
            };
            let Ok(display_name) = app.get_value::<String, _>("DisplayName") else {
                continue;
            };
            if !display_name.to_lowercase().contains(&hint_lower) {
                continue;
            }
            if let Ok(loc) = app.get_value::<String, _>("InstallLocation") {
                let dir = PathBuf::from(loc.trim().trim_matches('"'));
                for exe in exe_names {
                    let cand = dir.join(exe);
                    if cand.is_file() {
                        return Some(cand);
                    }
                }
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn discover_from_file_associations(found: &mut Vec<DetectedPlayer>, seen_ids: &mut HashSet<String>) {
    use winreg::enums::HKEY_CLASSES_ROOT;
    use winreg::RegKey;

    let hkcr = RegKey::predef(HKEY_CLASSES_ROOT);
    for ext in [".mkv", ".mp4", ".avi", ".m3u"] {
        let Ok(ext_key) = hkcr.open_subkey(ext) else {
            continue;
        };
        let Ok(prog_id) = ext_key.get_value::<String, _>("") else {
            continue;
        };
        let cmd_path = format!(r"{prog_id}\shell\open\command");
        let Ok(cmd_key) = hkcr.open_subkey(cmd_path) else {
            continue;
        };
        let Ok(raw_cmd) = cmd_key.get_value::<String, _>("") else {
            continue;
        };
        if let Some(exe) = parse_exe_path_from_command(&raw_cmd) {
            if !exe.is_file() {
                continue;
            }
            let stem = exe
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("system-player")
                .to_string();
            let id = format!("assoc_{}", stem.to_lowercase());
            if seen_ids.insert(id.clone()) {
                found.push(DetectedPlayer {
                    id,
                    name: format!("{stem} ({ext})"),
                    exe_path: exe,
                    source: "file-association",
                });
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn parse_exe_path_from_command(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return Some(PathBuf::from(&rest[..end]));
        }
    }
    trimmed.split_whitespace().next().map(PathBuf::from)
}

/// Launches a stream URL or `.m3u` playlist in the chosen player (with optional CLI args),
/// or falls back to opening a `.m3u` file with the OS default media handler.
pub fn launch_video_player(
    player_exe: Option<&Path>,
    custom_args: &str,
    stream_url_or_m3u: &str,
) -> Result<(), String> {
    launch_video_player_with_title(player_exe, custom_args, stream_url_or_m3u, None)
}

/// Launches a media stream or local file with an optional media title and brings macOS players to focus.
pub fn launch_video_player_with_title(
    player_exe: Option<&Path>,
    custom_args: &str,
    stream_url_or_m3u: &str,
    media_title: Option<&str>,
) -> Result<(), String> {
    if let Some(exe) = player_exe {
        if exe.is_file() {
            let mut cmd = Command::new(exe);
            if let Some(parent) = exe.parent().filter(|p| p.is_dir()) {
                cmd.current_dir(parent);
            }
            cmd.stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());

            let exe_lower = exe.to_string_lossy().to_ascii_lowercase();
            let parsed_custom = split_cli_args(custom_args);
            if let Some(title) = media_title.map(str::trim).filter(|t| !t.is_empty()) {
                if exe_lower.contains("mpv") || exe_lower.contains("iina") {
                    cmd.arg(format!("--force-media-title={title}"));
                }
            }
            for arg in parsed_custom {
                cmd.arg(arg);
            }
            cmd.arg(stream_url_or_m3u);
            let mut child = cmd
                .spawn()
                .map_err(|e| format!("Failed to launch {}: {e}", exe.display()))?;
            crate::process_guard::register_sidecar_child("player", &child, false);
            std::thread::sleep(std::time::Duration::from_millis(160));
            if let Ok(Some(status)) = child.try_wait() {
                if !status.success() {
                    return Err(format!(
                        "{} exited immediately (code {:?})",
                        exe.display(),
                        status.code()
                    ));
                }
            }
            #[cfg(target_os = "macos")]
            focus_macos_player(&exe_lower);
            return Ok(());
        }
    }

    // System fallback via OS shell association (for .m3u files, local files, or stream URLs).
    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW;

        let mut verb: Vec<u16> = "open".encode_utf16().collect();
        verb.push(0);
        let mut target: Vec<u16> = stream_url_or_m3u.encode_utf16().collect();
        target.push(0);

        let res = ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOW,
        );
        if (res as isize) <= 32 {
            return Err("System player fallback failed via ShellExecuteW".to_string());
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let _ = (custom_args, media_title);
        Command::new("open").arg(stream_url_or_m3u).spawn().map_err(|e| format!("macOS open failed: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "android")]
    {
        let _ = custom_args;
        if crate::android_video::prefer_builtin_android_player() {
            crate::android_video::open_builtin_video_player(
                stream_url_or_m3u,
                media_title.unwrap_or(""),
                0,
            )
        } else {
            crate::android_bridge::open_video_intent(stream_url_or_m3u, media_title.unwrap_or(""))
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
    {
        let _ = (custom_args, media_title);
        let _ = Command::new("xdg-open").arg(stream_url_or_m3u).spawn();
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn focus_macos_player(exe_lower: &str) {
    let app = if exe_lower.contains("iina") { Some("IINA") }
        else if exe_lower.contains("vlc") { Some("VLC") }
        else if exe_lower.contains("mpv") { Some("mpv") }
        else { None };
    if let Some(a) = app {
        let _ = Command::new("/usr/bin/osascript").args(["-e", &format!("tell application \"{a}\" to activate")]).spawn();
    }
}

fn split_cli_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in raw.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() { args.push(std::mem::take(&mut current)); }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() { args.push(current); }
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splits_quoted_player_cli_arguments() {
        let args = split_cli_args(r#"--fullscreen --title="My Movie" --cache=yes"#);
        assert_eq!(args, vec!["--fullscreen", "--title=My Movie", "--cache=yes"]);
    }
}
