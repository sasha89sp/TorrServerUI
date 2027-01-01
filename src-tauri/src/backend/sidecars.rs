//! Sidecar Hub inspection, external player launcher, WebDAV probe, rolling snapshots, and `.zip` archive export.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use chrono::Local;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SidecarInfo {
    pub id: String,
    pub label: String,
    pub binary_name: String,
    pub found: bool,
    pub source: String,
    pub path: String,
    pub size_mb: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDavProbeResult {
    pub ok: bool,
    pub status_code: u16,
    pub latency_ms: u64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileSnapshotMeta {
    pub id: String,
    pub label: String,
    pub created_at: i64,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileArchiveResult {
    pub path: String,
    pub files_count: usize,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserModuleInfo {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
}

const MAX_SNAPSHOTS: usize = 5;

pub fn sidecar_specs() -> Vec<(&'static str, &'static str, &'static [&'static str])> {
    if cfg!(target_os = "windows") {
        vec![
            ("matrix", "TorrServer MatriX", &["TorrServer-windows-amd64.exe", "TorrServer.exe"]),
            ("mpv", "Плеер libmpv / mpv", &["mpv.exe"]),
            ("rqbit", "Офлайн-загрузчик rqbit", &["rqbit.exe"]),
            ("tor", "Сеть Tor", &["tor.exe"]),
            ("lyrebird", "Tor obfs4 lyrebird", &["lyrebird.exe"]),
            ("amnezia_box", "VPN amnezia-box", &["amnezia-box.exe"]),
            ("ffmpeg", "Медиа-инструмент ffmpeg", &["ffmpeg.exe"]),
            ("ytdlp", "Видео/Аудио yt-dlp", &["yt-dlp.exe"]),
            ("gallerydl", "Галереи gallery-dl", &["gallery-dl.exe"]),
            ("asrx_p2p", "Сообщество asrx-p2p", &["asrx-p2p.exe"]),
        ]
    } else if cfg!(target_os = "android") {
        vec![
            ("matrix", "TorrServer MatriX", &["libtorrserver.so", "TorrServer"]),
            ("rqbit", "Офлайн-загрузчик rqbit", &["librqbit_bin.so", "rqbit"]),
            ("tor", "Сеть Tor", &["libtor.so", "tor"]),
            ("lyrebird", "Tor obfs4 lyrebird", &["liblyrebird.so", "lyrebird"]),
            ("amnezia_box", "VPN amnezia-box", &["libamneziabox.so", "amnezia-box"]),
            ("ffmpeg", "Медиа-инструмент ffmpeg", &["libffmpeg.so", "ffmpeg"]),
            ("asrx_p2p", "Сообщество asrx-p2p", &["libasrx_p2p.so", "asrx-p2p"]),
        ]
    } else {
        vec![
            ("matrix", "TorrServer MatriX", &["TorrServer", "TorrServer-linux-amd64", "TorrServer-darwin-arm64", "TorrServer-darwin-amd64"]),
            ("mpv", "Плеер libmpv / mpv", &["mpv"]),
            ("rqbit", "Офлайн-загрузчик rqbit", &["rqbit"]),
            ("tor", "Сеть Tor", &["tor"]),
            ("lyrebird", "Tor obfs4 lyrebird", &["lyrebird"]),
            ("amnezia_box", "VPN amnezia-box", &["amnezia-box"]),
            ("ffmpeg", "Медиа-инструмент ffmpeg", &["ffmpeg"]),
            ("ytdlp", "Видео/Аудио yt-dlp", &["yt-dlp"]),
            ("gallerydl", "Галереи gallery-dl", &["gallery-dl"]),
            ("asrx_p2p", "Сообщество asrx-p2p", &["asrx-p2p"]),
        ]
    }
}

pub fn find_binary_on_disk(userdata_dir: &Path, names: &[&str]) -> Option<(PathBuf, &'static str)> {
    #[cfg(target_os = "android")]
    if let Ok(native_dir) = std::env::var("ASRX_NATIVE_LIB_DIR") {
        let dir = PathBuf::from(native_dir);
        for name in names {
            let p = dir.join(name);
            if p.is_file() {
                return Some((p, "Bundled"));
            }
        }
    }
    let user_dirs = [
        userdata_dir.join("Bin"),
        userdata_dir.join("torrserver"),
        userdata_dir.join("rqbit"),
        userdata_dir.join("mpv"),
        userdata_dir.join("Tools"),
        userdata_dir.join("Players"),
    ];
    for dir in &user_dirs {
        for name in names {
            let p = dir.join(name);
            if p.is_file() {
                return Some((p, "UserData"));
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let mut bundled_dirs = vec![
                exe_dir.to_path_buf(), exe_dir.join("sidecars"), exe_dir.join("bin"), exe_dir.join("tools"),
            ];
            if let Some(contents_dir) = exe_dir.parent() {
                bundled_dirs.push(contents_dir.join("Resources"));
                bundled_dirs.push(contents_dir.join("Resources").join("sidecars"));
                bundled_dirs.push(contents_dir.join("lib").join("AsrX").join("sidecars"));
                bundled_dirs.push(contents_dir.join("lib").join("asrx").join("sidecars"));
            }
            for dir in &bundled_dirs {
                for name in names {
                    let p = dir.join(name);
                    if p.is_file() {
                        return Some((p, "Bundled"));
                    }
                }
            }
        }
    }
    #[cfg(unix)]
    for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        let base = Path::new(dir);
        for name in names {
            let p = base.join(name);
            if p.is_file() {
                return Some((p, "System/Brew"));
            }
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in names {
                let p = dir.join(name);
                if p.is_file() {
                    return Some((p, "PATH"));
                }
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn read_macho_minos(path: &Path) -> Option<(u32, u32)> {
    let mut f = File::open(path).ok()?;
    let mut hdr = [0u8; 32];
    f.read_exact(&mut hdr).ok()?;
    let magic = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
    if magic != 0xfeed_facf {
        return None;
    }
    let ncmds = u32::from_le_bytes([hdr[16], hdr[17], hdr[18], hdr[19]]) as usize;
    let sizeofcmds = u32::from_le_bytes([hdr[20], hdr[21], hdr[22], hdr[23]]) as usize;
    if sizeofcmds > 1024 * 1024 {
        return None;
    }
    let mut cmds = vec![0u8; sizeofcmds];
    f.read_exact(&mut cmds).ok()?;
    let mut off = 0usize;
    for _ in 0..ncmds {
        if off + 8 > cmds.len() { break; }
        let cmd = u32::from_le_bytes([cmds[off], cmds[off + 1], cmds[off + 2], cmds[off + 3]]);
        let cmdsize = u32::from_le_bytes([cmds[off + 4], cmds[off + 5], cmds[off + 6], cmds[off + 7]]) as usize;
        if cmdsize < 8 || off + cmdsize > cmds.len() { break; }
        if cmd == 0x32 && cmdsize >= 16 {
            let minos = u32::from_le_bytes([cmds[off + 12], cmds[off + 13], cmds[off + 14], cmds[off + 15]]);
            return Some((minos >> 16, (minos >> 8) & 0xff));
        }
        off += cmdsize;
    }
    None
}

#[cfg(target_os = "macos")]
pub(crate) fn macos_mpv_incompatible_reason(path: &Path) -> Option<String> {
    let req_ver = read_macho_minos(path)?;
    let os_out = Command::new("sw_vers").arg("-productVersion").output().ok()?;
    if !os_out.status.success() { return None; }
    let os_str = String::from_utf8_lossy(&os_out.stdout).trim().to_string();
    let mut it = os_str.split('.');
    let os_ver = (it.next()?.parse::<u32>().ok()?, it.next().and_then(|s| s.parse().ok()).unwrap_or(0));
    if req_ver > os_ver {
        Some(format!("Несовместим (macOS {}.{}, ОС {os_str})", req_ver.0, req_ver.1))
    } else {
        None
    }
}

pub fn inspect_all_sidecars(userdata_dir: &Path) -> Vec<SidecarInfo> {
    let mut list: Vec<SidecarInfo> = sidecar_specs()
        .into_iter()
        .map(|(id, label, names)| {
            if let Some((path, source)) = find_binary_on_disk(userdata_dir, names) {
                let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                #[cfg(target_os = "macos")]
                if id == "mpv" {
                    if let Some(reason) = macos_mpv_incompatible_reason(&path) {
                        return SidecarInfo {
                            id: id.to_string(),
                            label: label.to_string(),
                            binary_name: names[0].to_string(),
                            found: false,
                            source: reason,
                            path: path.to_string_lossy().to_string(),
                            size_mb: ((bytes as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0,
                        };
                    }
                }
                SidecarInfo {
                    id: id.to_string(),
                    label: label.to_string(),
                    binary_name: names[0].to_string(),
                    found: true,
                    source: source.to_string(),
                    path: path.to_string_lossy().to_string(),
                    size_mb: ((bytes as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0,
                }
            } else {
                SidecarInfo {
                    id: id.to_string(),
                    label: label.to_string(),
                    binary_name: names[0].to_string(),
                    found: false,
                    source: "Не найден".to_string(),
                    path: String::new(),
                    size_mb: 0.0,
                }
            }
        })
        .collect();
    if cfg!(target_os = "android") {
        let tools = crate::platform::android_tools::tools_info();
        if let Some(ff) = list.iter_mut().find(|s| s.id == "ffmpeg" && !s.found) {
            if tools.ffmpeg_ready {
                ff.found = true;
                ff.source = "Android Runtime".to_string();
                ff.path = tools.ffmpeg_path.clone();
            }
        }
        list.extend(crate::platform::android_tools::inspect_android_extra_sidecars());
    }
    list
}

pub fn launch_external_player(
    userdata_dir: &Path,
    stream_url: &str,
    custom_player_path: Option<&str>,
) -> Result<String, String> {
    launch_external_player_opts(userdata_dir, stream_url, custom_player_path, false)
}

pub fn launch_external_player_opts(
    userdata_dir: &Path,
    stream_url: &str,
    custom_player_path: Option<&str>,
    skip_bundled_mpv: bool,
) -> Result<String, String> {
    let target_url = stream_url.trim();
    if target_url.is_empty() { return Err("Пустой URL потока".to_string()); }
    if let Some(custom) = custom_player_path.map(str::trim).filter(|s| !s.is_empty()) {
        let p = Path::new(custom);
        if cfg!(target_os = "macos") && p.is_dir() && p.extension().and_then(|e| e.to_str()) == Some("app") {
            Command::new("open").arg("-a").arg(p).arg(target_url).spawn()
                .map_err(|e| format!("Не удалось запустить {}: {e}", p.display()))?;
            return Ok(format!("Запущен внешний плеер: {}", p.display()));
        }
        if p.is_file() {
            let _ = crate::backend::process_mgr::ProcessManager::stop_auxiliary_pid(userdata_dir, "mpv_player", p);
            let child = Command::new(p).arg(target_url).spawn()
                .map_err(|e| format!("Не удалось запустить плеер {}: {e}", p.display()))?;
            crate::platform::process_guard::assign_child(&child, true);
            crate::backend::process_mgr::ProcessManager::record_auxiliary_pid(userdata_dir, "mpv_player", child.id());
            return Ok(format!("Запущен внешний плеер: {}", p.display()));
        }
    }
    let mut mpv_crash_note: Option<String> = None;
    if !skip_bundled_mpv {
        let mpv_names = if cfg!(target_os = "windows") { &["mpv.exe"][..] } else { &["mpv"][..] };
        if let Some((mpv_path, mpv_source)) = find_binary_on_disk(userdata_dir, mpv_names) {
            let _ = crate::backend::process_mgr::ProcessManager::stop_auxiliary_pid(userdata_dir, "mpv_player", &mpv_path);
            let logs_dir = userdata_dir.join("Logs");
            let _ = fs::create_dir_all(&logs_dir);
            let err_file = logs_dir.join("mpv-stderr.log");
            let err_stdio = fs::OpenOptions::new().create(true).write(true).truncate(true).open(&err_file).map(std::process::Stdio::from).unwrap_or_else(|_| std::process::Stdio::null());
            match Command::new(&mpv_path).args(["--force-window=immediate", "--keep-open=no", target_url]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(err_stdio).spawn() {
                Ok(mut child) => {
                    std::thread::sleep(Duration::from_millis(260));
                    if let Ok(Some(st)) = child.try_wait() {
                        let tail = fs::read_to_string(&err_file).ok().map(|s| s.lines().rev().filter(|l| !l.trim().is_empty()).take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ")).unwrap_or_default();
                        mpv_crash_note = Some(format!("mpv [{mpv_source}] завершился ({st}){}", if tail.is_empty() { String::new() } else { format!(": {tail}") }));
                    } else {
                        crate::platform::process_guard::assign_child(&child, true);
                        crate::backend::process_mgr::ProcessManager::record_auxiliary_pid(userdata_dir, "mpv_player", child.id());
                        return Ok(format!("Запущен встроенный mpv [{mpv_source}]: {}", mpv_path.display()));
                    }
                }
                Err(e) => { mpv_crash_note = Some(format!("не удалось запустить mpv [{mpv_source}]: {e}")); }
            }
        }
    }
    #[cfg(target_os = "android")]
    {
        crate::platform::android_bridge::launch_exoplayer(target_url, "", 0, skip_bundled_mpv)?;
        return Ok(if skip_bundled_mpv {
            "Открыто во внешнем плеере Android".to_string()
        } else {
            "Запущен встроенный ExoPlayer (Media3)".to_string()
        });
    }
    #[cfg(not(target_os = "android"))]
    {
        let prefix = mpv_crash_note.map(|m| format!("{m}; откат → ")).unwrap_or_default();
        #[cfg(target_os = "windows")]
        {
            if target_url.starts_with("https://") || target_url.starts_with("http://") {
                if crate::backend::os_url::open_web_url_windows(target_url).is_ok() { return Ok(format!("{prefix}Открыто в браузере")); }
            }
            use std::os::windows::process::CommandExt;
            let mut cmd = Command::new("rundll32");
            cmd.args(["url.dll,FileProtocolHandler", target_url]).creation_flags(0x0800_0000);
            cmd.spawn().map_err(|e| format!("{prefix}Не удалось открыть системный плеер: {e}"))?;
            return Ok(format!("{prefix}Передано в системный плеер"));
        }
        #[cfg(not(target_os = "windows"))]
        {
            let status = if cfg!(target_os = "macos") { Command::new("open").arg(target_url).spawn() } else { Command::new("xdg-open").arg(target_url).spawn() };
            status.map_err(|e| format!("{prefix}Не удалось открыть системный плеер: {e}"))?;
            return Ok(format!("{prefix}Передано в системный плеер"));
        }
    }
}

pub async fn probe_webdav(
    http: &Client,
    url: &str,
    username: Option<&str>,
    password: Option<&str>,
) -> WebDavProbeResult {
    let trimmed = url.trim().trim_end_matches('/');
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return WebDavProbeResult {
            ok: false,
            status_code: 0,
            latency_ms: 0,
            message: "Укажите корректный URL WebDAV (http/https)".to_string(),
        };
    }
    let t0 = Instant::now();
    let method = reqwest::Method::from_bytes(b"PROPFIND").unwrap_or(reqwest::Method::OPTIONS);
    let mut req = http
        .request(method, trimmed)
        .header("Depth", "0")
        .timeout(Duration::from_secs(6));
    if let Some(user) = username.filter(|s| !s.trim().is_empty()) {
        req = req.basic_auth(user.trim(), password);
    }
    match req.send().await {
        Ok(resp) => {
            let code = resp.status().as_u16();
            let ms = t0.elapsed().as_millis() as u64;
            let ok = (200..300).contains(&code) || code == 207;
            WebDavProbeResult {
                ok,
                status_code: code,
                latency_ms: ms,
                message: if ok {
                    format!("WebDAV доступен (HTTP {code}, {ms} мс)")
                } else {
                    format!("Ответ сервера WebDAV: HTTP {code}")
                },
            }
        }
        Err(err) => WebDavProbeResult {
            ok: false,
            status_code: 0,
            latency_ms: t0.elapsed().as_millis() as u64,
            message: format!("Ошибка подключения WebDAV: {err}"),
        },
    }
}

pub fn snapshots_dir(userdata_dir: &Path) -> PathBuf {
    userdata_dir.join("Backups").join("argus_snapshots")
}

pub fn save_snapshot(userdata_dir: &Path, label: &str, design: Value, layout: Value) -> Result<ProfileSnapshotMeta, String> {
    let dir = snapshots_dir(userdata_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("Cannot create snapshots dir: {e}"))?;
    let now_ms = chrono::Utc::now().timestamp_millis();
    let id = format!("snap_{now_ms}");
    let path = dir.join(format!("{id}.json"));
    let payload = serde_json::json!({
        "id": id,
        "label": label,
        "created_at": now_ms,
        "design": design,
        "layout": layout,
    });
    let encoded = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    fs::write(&path, encoded.as_bytes()).map_err(|e| e.to_string())?;

    // Prune older snapshots beyond MAX_SNAPSHOTS
    let mut entries: Vec<_> = fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("json"))
        .collect();
    entries.sort_by_key(|e| e.file_name());
    while entries.len() > MAX_SNAPSHOTS {
        let oldest = entries.remove(0);
        let _ = fs::remove_file(oldest.path());
    }

    Ok(ProfileSnapshotMeta {
        id,
        label: label.to_string(),
        created_at: now_ms,
        size_bytes: encoded.len() as u64,
    })
}

pub fn list_snapshots(userdata_dir: &Path) -> Vec<ProfileSnapshotMeta> {
    let dir = snapshots_dir(userdata_dir);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                out.push(ProfileSnapshotMeta {
                    id: v.get("id").and_then(|x| x.as_str()).unwrap_or("snap").to_string(),
                    label: v.get("label").and_then(|x| x.as_str()).unwrap_or("Снимок").to_string(),
                    created_at: v.get("created_at").and_then(|x| x.as_i64()).unwrap_or(0),
                    size_bytes: raw.len() as u64,
                });
            }
        }
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    out
}

pub fn load_snapshot_payload(userdata_dir: &Path, id: &str) -> Result<Value, String> {
    let safe_id: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let path = snapshots_dir(userdata_dir).join(format!("{safe_id}.json"));
    let raw = fs::read_to_string(&path).map_err(|e| format!("Снимок не найден: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("Некорректный JSON снимка: {e}"))
}

pub fn delete_snapshot(userdata_dir: &Path, id: &str) -> Result<Vec<ProfileSnapshotMeta>, String> {
    let safe_id: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let path = snapshots_dir(userdata_dir).join(format!("{safe_id}.json"));
    if path.is_file() {
        fs::remove_file(&path).map_err(|e| format!("Не удалось удалить снимок: {e}"))?;
    }
    Ok(list_snapshots(userdata_dir))
}

pub fn scan_user_modules(userdata_dir: &Path) -> Vec<UserModuleInfo> {
    let dir = userdata_dir.join("modules");
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        if name.is_empty() || name.starts_with('.') {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        #[cfg(target_os = "windows")]
        let include = ext == "exe";
        #[cfg(not(target_os = "windows"))]
        let include = matches!(ext.as_str(), "" | "bin" | "sh" | "appimage" | "exe");
        if !include {
            continue;
        }
        let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        out.push(UserModuleInfo {
            name,
            path: path.to_string_lossy().to_string(),
            size_bytes,
        });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

pub fn export_profile_zip(userdata_dir: &Path) -> Result<ProfileArchiveResult, String> {
    let backups_dir = userdata_dir.join("Backups");
    fs::create_dir_all(&backups_dir).map_err(|e| e.to_string())?;
    let stamp = Local::now().format("%Y%m%d_%H%M%S");
    let zip_path = backups_dir.join(format!("AsrX_profile_{stamp}.zip"));
    let file = File::create(&zip_path).map_err(|e| format!("Cannot create archive: {e}"))?;
    let mut writer = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let files = [
        "design.json",
        "layout.json",
        "settings.json",
        "table_v2_tabs.json",
        "header_config.json",
    ];
    let mut count = 0usize;
    for name in files {
        let p = userdata_dir.join(name);
        if !p.is_file() {
            continue;
        }
        let mut buf = Vec::new();
        if File::open(&p).and_then(|mut f| f.read_to_end(&mut buf)).is_ok() {
            if writer.start_file(name, opts).is_ok() && writer.write_all(&buf).is_ok() {
                count += 1;
            }
        }
    }
    writer.finish().map_err(|e| format!("ZIP finish error: {e}"))?;
    let size_bytes = fs::metadata(&zip_path).map(|m| m.len()).unwrap_or(0);
    Ok(ProfileArchiveResult {
        path: zip_path.to_string_lossy().to_string(),
        files_count: count,
        size_bytes,
    })
}
