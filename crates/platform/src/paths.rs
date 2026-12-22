use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct DataPaths {
    pub root: PathBuf,
    pub settings_json: PathBuf,
    pub design_json: PathBuf,
    pub layout_json: PathBuf,
    pub app_data_db: PathBuf,
    pub secrets_enc: PathBuf,
    pub crash_log: PathBuf,
    pub logs_dir: PathBuf,
    pub log_file: PathBuf,
    pub exports_dir: PathBuf,
    pub backups_dir: PathBuf,
    pub modules_dir: PathBuf,
    pub aria2_dir: PathBuf,
    pub rqbit_state_dir: PathBuf,
    pub vpn_dir: PathBuf,
    pub tor_dir: PathBuf,
    pub p2p_dir: PathBuf,
    pub downloads_dir: PathBuf,
    pub torrserver_dir: PathBuf,
    pub ts_cache_dir: PathBuf,
    pub playlists_dir: PathBuf,
    pub torrents_dir: PathBuf,
    pub torrents_meta_dir: PathBuf,
    pub posters_dir: PathBuf,
    pub webview2_dir: PathBuf,
    pub history_json: PathBuf,
}

#[derive(Debug, Clone)]
pub struct LegacyPaths {
    pub legacy_data_dir: PathBuf,
    pub legacy_config_json: PathBuf,
}

impl DataPaths {
    pub fn from_root(root: PathBuf) -> Self {
        let logs_dir = root.join("Logs");
        let torrserver_dir = root.join("torrserver");
        let modules_dir = root.join("modules");
        let aria2_dir = modules_dir.join("aria2");
        let rqbit_state_dir = root.join("rqbit_state");
        let vpn_dir = root.join("vpn");
        let tor_dir = root.join("tor");
        let p2p_dir = root.join("p2p");
        let downloads_dir = default_downloads_dir(&root);
        Self {
            settings_json: root.join("settings.json"),
            design_json: root.join("design.json"),
            layout_json: root.join("layout.json"),
            app_data_db: root.join("app_data.db"),
            secrets_enc: root.join("secrets.enc"),
            crash_log: root.join("crash.log"),
            log_file: logs_dir.join("torrserver-ui.log"),
            logs_dir,
            exports_dir: root.join("Exports"),
            backups_dir: root.join("Backups"),
            aria2_dir,
            rqbit_state_dir,
            modules_dir,
            vpn_dir,
            tor_dir,
            p2p_dir,
            downloads_dir,
            ts_cache_dir: torrserver_dir.join("ts_cache"),
            playlists_dir: torrserver_dir.join("playlists"),
            torrents_dir: torrserver_dir.join("torrents"),
            torrents_meta_dir: torrserver_dir.join("torrents_meta"),
            posters_dir: torrserver_dir.join("posters"),
            webview2_dir: torrserver_dir.join("webview2"),
            history_json: torrserver_dir.join("history.json"),
            torrserver_dir,
            root,
        }
    }

    pub fn app_root(&self) -> PathBuf {
        self.root
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.root.clone())
    }

    pub fn pids_dir(&self) -> PathBuf {
        self.root.join("pids")
    }

    pub fn ffmpeg_dir(&self) -> PathBuf {
        self.modules_dir.join("ffmpeg")
    }

    pub fn rqbit_bin_dir(&self) -> PathBuf {
        self.root.join("rqbit")
    }

    pub fn ytdlp_dir(&self) -> PathBuf {
        self.modules_dir.join("ytdlp")
    }

    pub fn asrx_p2p_bin_dir(&self) -> PathBuf {
        self.modules_dir.join("asrx-p2p")
    }

    pub fn required_directories(&self) -> [&Path; 16] {
        [
            self.root.as_path(),
            self.logs_dir.as_path(),
            self.exports_dir.as_path(),
            self.backups_dir.as_path(),
            self.modules_dir.as_path(),
            self.aria2_dir.as_path(),
            self.rqbit_state_dir.as_path(),
            self.vpn_dir.as_path(),
            self.tor_dir.as_path(),
            self.downloads_dir.as_path(),
            self.torrserver_dir.as_path(),
            self.ts_cache_dir.as_path(),
            self.playlists_dir.as_path(),
            self.torrents_dir.as_path(),
            self.torrents_meta_dir.as_path(),
            self.posters_dir.as_path(),
        ]
    }
}

fn default_downloads_dir(root: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home).join("Downloads").join("TorrServerUI");
            }
        }
        root.join("Downloads")
    }
    #[cfg(not(target_os = "macos"))]
    {
        root.join("Downloads")
    }
}

pub fn executable_directory() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn default_data_root() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        executable_directory().join("UserData")
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("TorrServerUI");
            }
        }
        executable_directory().join("UserData")
    }
    #[cfg(target_os = "android")]
    {
        if let Some(dir) = crate::android_bridge::android_internal_data_dir() {
            return dir.join("UserData");
        }
        if let Ok(custom) = std::env::var("TORRSERVERUI_DATA_DIR") {
            if !custom.trim().is_empty() {
                return PathBuf::from(custom);
            }
        }
        PathBuf::from("/data/user/0/com.torrserverui.app/files/UserData")
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
    {
        if let Ok(custom) = std::env::var("TORRSERVERUI_DATA_DIR") {
            if !custom.trim().is_empty() {
                return PathBuf::from(custom);
            }
        }
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg).join("TorrServerUI");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("TorrServerUI");
            }
        }
        executable_directory().join("UserData")
    }
}

pub fn resolve_data_paths(cli_override: Option<&Path>) -> (DataPaths, LegacyPaths) {
    let root = match cli_override {
        Some(custom) if !custom.as_os_str().is_empty() => custom.to_path_buf(),
        _ => default_data_root(),
    };
    let base = root
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(executable_directory);
    let legacy = LegacyPaths {
        legacy_data_dir: base.join("data"),
        legacy_config_json: base.join("config.json"),
    };
    (DataPaths::from_root(root), legacy)
}

/// Converts a path inside `base_dir` to a portable `./relative/path` string so moving the
/// application folder across drives/directories preserves every reference.
pub fn to_portable_path(base_dir: &Path, path: &Path) -> String {
    if let Ok(rel) = path.strip_prefix(base_dir) {
        let joined = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        if joined.is_empty() {
            return ".".to_string();
        }
        return format!("./{joined}");
    }
    path.display().to_string()
}

/// Resolves a stored portable or absolute path against `base_dir`.
/// Also automatically rebases legacy absolute paths containing `UserData/` if the portable folder
/// was moved to another drive or directory.
pub fn resolve_portable_path(base_dir: &Path, stored: &str) -> PathBuf {
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return PathBuf::new();
    }
    if let Some(rel) = trimmed
        .strip_prefix("./")
        .or_else(|| trimmed.strip_prefix(".\\"))
    {
        let mut out = base_dir.to_path_buf();
        for seg in rel.split(['/', '\\']).filter(|s| !s.is_empty()) {
            out.push(seg);
        }
        return out;
    }
    let direct = PathBuf::from(trimmed);
    if !direct.is_absolute() {
        return base_dir.join(direct);
    }
    if direct.exists() {
        return direct;
    }
    let lower = trimmed.replace('\\', "/").to_ascii_lowercase();
    if let Some(pos) = lower.find("/userdata/") {
        let suffix = &trimmed[pos + "/userdata/".len()..];
        let mut rebased = base_dir.join("UserData");
        for seg in suffix.split(['/', '\\']).filter(|s| !s.is_empty()) {
            rebased.push(seg);
        }
        if rebased.exists() || rebased.parent().map(Path::exists).unwrap_or(false) {
            return rebased;
        }
    }
    direct
}

/// Checks if `dir` can be created and written to without panicking.
/// Returns `false` when launched from a read-only location so the app enters Read-Only Fallback.
pub fn probe_directory_writable(dir: &Path) -> bool {
    if !dir.exists() && fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe_path = dir.join(format!(".write_probe_{}.tmp", std::process::id()));
    let write_ok = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&probe_path)
        .and_then(|mut f| f.write_all(b"ok"))
        .is_ok();
    let _ = fs::remove_file(&probe_path);
    write_ok
}
