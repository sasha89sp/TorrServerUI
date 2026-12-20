use serde_json::Value;
use std::path::Path;
use torrserver_core::DownloadSettings;

const ARIA2_PUBLIC_TRACKERS: &[&str] = &[
    "udp://tracker.opentrackr.org:1337/announce",
    "udp://open.stealth.si:80/announce",
    "udp://tracker.torrent.eu.org:451/announce",
    "udp://explodie.org:6969/announce",
    "udp://exodus.desync.com:6969/announce",
    "udp://tracker.openbittorrent.com:6969/announce",
    "udp://opentor.net:6969",
    "udp://retracker.lanta-net.ru:2710/announce",
    "http://bt.t-ru.org/ann",
    "http://bt2.t-ru.org/ann",
    "http://bt3.t-ru.org/ann",
    "http://bt4.t-ru.org/ann",
    "http://retracker.local/announce",
];

pub fn merge_magnet_trackers(raw_magnet: &str, hash: &str, title: &str) -> String {
    let trimmed = raw_magnet.trim();
    let mut base = if trimmed.starts_with("magnet:?") {
        trimmed.to_string()
    } else if !hash.trim().is_empty() {
        torrserver_core::build_magnet_with_trackers(hash, title)
    } else {
        trimmed.to_string()
    };
    if !base.starts_with("magnet:?") {
        return base;
    }
    let lower = base.to_ascii_lowercase();
    for tr in ARIA2_PUBLIC_TRACKERS {
        let enc = torrserver_core::percent_encode_basic(tr);
        let enc_low = enc.to_ascii_lowercase();
        let raw_low = tr.to_ascii_lowercase();
        if !lower.contains(&enc_low) && !lower.contains(&raw_low) {
            base.push_str("&tr=");
            base.push_str(&enc);
        }
    }
    base
}

#[derive(Debug, Clone)]
pub struct Aria2FileEntry {
    pub index: i32,
    pub path: String,
    pub length: u64,
    pub selected: bool,
}

#[derive(Debug, Clone)]
pub struct Aria2TaskStatus {
    pub gid: String,
    pub status: String,
    pub total_length: u64,
    pub completed_length: u64,
    pub upload_length: u64,
    pub download_speed: u64,
    pub upload_speed: u64,
    pub is_seeding: bool,
    pub primary_file_path: String,
    pub error_message: String,
    pub followed_by: Vec<String>,
    pub files: Vec<Aria2FileEntry>,
    pub connections: u32,
    pub num_seeders: u32,
}

pub fn build_aria2_spawn_args(
    cfg: &DownloadSettings,
    rpc_port: u16,
    bt_port: u16,
    secret: &str,
    dht_file: &Path,
) -> Vec<String> {
    let file_alloc = if cfg.aria2_file_alloc_trunc {
        "trunc"
    } else {
        "none"
    };
    let parallel = cfg.aria2_parallel.clamp(1, 3);
    let eff_dl = crate::downloads::security::effective_download_limit_mbps(cfg);
    let limit_str = if eff_dl == 0 {
        "0".to_string()
    } else {
        format!("{eff_dl}M")
    };
    let up_limit_str = if cfg.aria2_upload_limit_mbps == 0 {
        "0".to_string()
    } else {
        format!("{}M", cfg.aria2_upload_limit_mbps)
    };
    let trackers_csv = ARIA2_PUBLIC_TRACKERS.join(",");

    let mut args = vec![
        "--enable-rpc=true".to_string(),
        "--rpc-listen-all=false".to_string(),
        format!("--rpc-listen-port={rpc_port}"),
        format!("--rpc-secret={secret}"),
        "--continue=true".to_string(),
        "--async-dns=false".to_string(),
        "--disable-ipv6=true".to_string(),
        "--bt-save-metadata=true".to_string(),
        "--bt-load-saved-metadata=true".to_string(),
        "--follow-torrent=true".to_string(),
        "--bt-enable-lpd=true".to_string(),
        "--bt-max-peers=80".to_string(),
        "--bt-request-peer-speed-limit=10M".to_string(),
        "--bt-tracker-connect-timeout=10".to_string(),
        "--bt-tracker-timeout=10".to_string(),
        "--bt-prioritize-piece=head=32M,tail=16M".to_string(),
        "--peer-id-prefix=-qB4600-".to_string(),
        "--user-agent=qBittorrent/4.6.0".to_string(),
        "--dht-entry-point=router.bittorrent.com:6881".to_string(),
        format!("--bt-tracker={trackers_csv}"),
        format!("--file-allocation={file_alloc}"),
        format!("--max-concurrent-downloads={parallel}"),
        format!("--max-overall-download-limit={limit_str}"),
        format!("--max-overall-upload-limit={up_limit_str}"),
        format!("--listen-port={bt_port}"),
        format!("--dht-listen-port={bt_port}"),
        format!("--dht-file-path={}", dht_file.display()),
        format!("--enable-dht={}", cfg.aria2_dht_pex),
        format!("--enable-peer-exchange={}", cfg.aria2_dht_pex),
        "--bt-remove-unselected-file=true".to_string(),
        "--summary-interval=0".to_string(),
    ];
    match cfg.aria2_seeding_mode.aria2_seed_ratio() {
        Some(ratio) => args.push(format!("--seed-ratio={ratio}")),
        None => args.push("--seed-time=0".to_string()),
    }
    args
}

pub fn parse_tell_status_value(gid: &str, res: &Value) -> Aria2TaskStatus {
    let parse_u64 = |key: &str| -> u64 {
        res.get(key)
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    };
    let mut files = Vec::new();
    if let Some(arr) = res.get("files").and_then(Value::as_array) {
        for item in arr {
            let index = item
                .get("index")
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or((files.len() + 1) as i32);
            let path = item
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let length = item
                .get("length")
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let selected = item.get("selected").and_then(Value::as_str) == Some("true");
            files.push(Aria2FileEntry {
                index,
                path,
                length,
                selected,
            });
        }
    }

    let primary_file_path = files
        .iter()
        .find(|f| f.selected)
        .or_else(|| files.first())
        .map(|f| f.path.clone())
        .unwrap_or_default();

    let followed_by = res
        .get("followedBy")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::trim))
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();

    let total_length = parse_u64("totalLength");
    let completed_length = parse_u64("completedLength");
    let status = res
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("waiting")
        .to_string();
    let seeder_flag = res.get("seeder").and_then(Value::as_str) == Some("true");
    let is_seeding =
        seeder_flag || (status == "active" && total_length > 0 && completed_length >= total_length);

    Aria2TaskStatus {
        gid: gid.to_string(),
        status,
        total_length,
        completed_length,
        upload_length: parse_u64("uploadLength"),
        download_speed: parse_u64("downloadSpeed"),
        upload_speed: parse_u64("uploadSpeed"),
        is_seeding,
        primary_file_path,
        error_message: res
            .get("errorMessage")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        followed_by,
        files,
        connections: parse_u64("connections") as u32,
        num_seeders: parse_u64("numSeeders") as u32,
    }
}

/// Resolves aria2c's 1-based file index matching `target_file_name`, or falls back to the largest video file.
pub fn match_aria2_file_index(files: &[Aria2FileEntry], target_file_name: &str) -> Option<i32> {
    if files.is_empty() {
        return None;
    }
    if files.len() == 1 {
        return Some(files[0].index.max(1));
    }
    let target_base = Path::new(target_file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(target_file_name)
        .trim()
        .to_ascii_lowercase();

    if !target_base.is_empty() {
        if let Some(f) = files.iter().find(|f| {
            let fb = Path::new(&f.path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&f.path)
                .trim()
                .to_ascii_lowercase();
            fb == target_base
        }) {
            return Some(f.index);
        }
        let target_norm: String = target_base
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect();
        if !target_norm.is_empty() {
            if let Some(f) = files.iter().find(|f| {
                let fn_norm: String = f
                    .path
                    .to_ascii_lowercase()
                    .chars()
                    .filter(|c| c.is_alphanumeric())
                    .collect();
                fn_norm.ends_with(&target_norm) || fn_norm.contains(&target_norm)
            }) {
                return Some(f.index);
            }
        }
    }

    files
        .iter()
        .filter(|f| {
            let l = f.path.to_ascii_lowercase();
            [".mkv", ".mp4", ".avi", ".ts", ".m4v", ".mov", ".webm", ".wmv"]
                .iter()
                .any(|ext| l.ends_with(ext))
        })
        .max_by_key(|f| f.length)
        .or_else(|| files.iter().max_by_key(|f| f.length))
        .map(|f| f.index)
}

pub fn generate_random_token() -> String {
    let mut buf = [0u8; 16];
    let _ = getrandom::getrandom(&mut buf);
    let mut out = String::with_capacity(32);
    for b in buf {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn locate_aria2_binary(aria2_dir: &Path, custom_path: &str) -> Option<std::path::PathBuf> {
    let app_root = aria2_dir
        .parent()
        .and_then(|m| m.parent())
        .and_then(|u| u.parent())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| aria2_dir.to_path_buf());
    let trimmed = custom_path.trim();
    if !trimmed.is_empty() {
        let p = torrserver_platform::resolve_portable_path(&app_root, trimmed);
        if p.is_file() {
            return Some(p);
        }
    }

    #[cfg(target_os = "windows")]
    let bin_name = "aria2c.exe";
    #[cfg(not(target_os = "windows"))]
    let bin_name = "aria2c";

    // 1. User-updated binary in UserData/modules/aria2 takes precedence over bundled copy.
    let local_bin = aria2_dir.join(bin_name);
    if local_bin.is_file() {
        return Some(local_bin);
    }

    // 2. Android W^X nativeLibraryDir (`libaria2c.so`).
    #[cfg(target_os = "android")]
    if let Some(native_dir) = torrserver_platform::android_native_library_dir() {
        let bundled = native_dir.join("libaria2c.so");
        if bundled.is_file() {
            return Some(bundled);
        }
    }

    // 3. Bundled next to executable or inside macOS .app/Contents/Resources.
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let sibling = exe_dir.join(bin_name);
            if sibling.is_file() {
                return Some(sibling);
            }
            #[cfg(target_os = "macos")]
            if let Some(contents_dir) = exe_dir.parent() {
                let bundled = contents_dir.join("Resources").join("aria2c");
                if bundled.is_file() {
                    return Some(bundled);
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    for brew in ["/opt/homebrew/bin/aria2c", "/usr/local/bin/aria2c"] {
        let p = std::path::PathBuf::from(brew);
        if p.is_file() {
            return Some(p);
        }
    }

    #[cfg(target_os = "linux")]
    for sys in ["/usr/bin/aria2c", "/usr/local/bin/aria2c"] {
        let p = std::path::PathBuf::from(sys);
        if p.is_file() {
            return Some(p);
        }
    }

    None
}

pub fn read_last_nonempty_line(path: &Path) -> String {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| {
            s.lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .map(String::from)
        })
        .unwrap_or_default()
}
