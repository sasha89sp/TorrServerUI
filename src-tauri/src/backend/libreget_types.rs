//! Shared configuration, DTOs, cookie storage, and path helpers for the integrated LibreGet module.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::backend::process_mgr::resolve_downloads_dir;
use crate::backend::sidecars::find_binary_on_disk;

pub const DEFAULT_LIBREGET_BRIDGE_PORT: u16 = 18765;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LibreGetConfig {
    pub save_dir: String,
    pub subfolders_by_type: bool,
    pub default_quality: String,
    pub embed_subs: bool,
    pub embed_thumbnail: bool,
    pub prefer_proxy: bool,
    pub dedup_archive: bool,
    pub bridge_enabled: bool,
    pub bridge_port: u16,
    pub expose_to_lampa_dlna: bool,
}

impl Default for LibreGetConfig {
    fn default() -> Self {
        Self {
            save_dir: String::new(),
            subfolders_by_type: true,
            default_quality: "best".to_string(),
            embed_subs: false,
            embed_thumbnail: true,
            prefer_proxy: true,
            dedup_archive: true,
            bridge_enabled: true,
            bridge_port: DEFAULT_LIBREGET_BRIDGE_PORT,
            expose_to_lampa_dlna: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibreGetFormatOption {
    pub format_id: String,
    pub ext: String,
    pub resolution: String,
    pub vcodec: String,
    pub acodec: String,
    pub fps: Option<f64>,
    pub filesize_mb: Option<f64>,
    pub note: String,
    pub has_video: bool,
    pub has_audio: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibreGetProbeResult {
    pub url: String,
    pub tool: String,
    pub title: String,
    pub uploader: String,
    pub extractor: String,
    pub duration_sec: u64,
    pub duration_str: String,
    pub thumbnail: String,
    pub is_playlist: bool,
    pub playlist_count: usize,
    pub formats: Vec<LibreGetFormatOption>,
    pub subtitles: Vec<String>,
    pub already_downloaded_path: Option<String>,
    pub proxy_used: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibreGetTask {
    pub id: String,
    pub url: String,
    pub tool: String,
    pub title: String,
    pub extractor: String,
    pub quality: String,
    pub ext: String,
    pub status: String,
    pub progress_pct: f64,
    pub speed_text: String,
    pub eta_text: String,
    pub size_bytes: u64,
    pub downloaded_bytes: u64,
    pub file_path: String,
    pub output_dir: String,
    pub thumb_url: String,
    pub cookie_domain: String,
    pub error_msg: String,
    pub created_at: i64,
    pub finished_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LibreGetDownloadRequest {
    pub url: String,
    pub title: Option<String>,
    pub tool: Option<String>,
    pub quality: Option<String>,
    pub format_id: Option<String>,
    pub embed_subs: Option<bool>,
    pub cookies_header: Option<String>,
    pub cookies_netscape: Option<String>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub thumb_url: Option<String>,
    pub extractor: Option<String>,
}

impl Default for LibreGetDownloadRequest {
    fn default() -> Self {
        Self {
            url: String::new(),
            title: None,
            tool: None,
            quality: None,
            format_id: None,
            embed_subs: None,
            cookies_header: None,
            cookies_netscape: None,
            referer: None,
            user_agent: None,
            thumb_url: None,
            extractor: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibreGetBridgeStatus {
    pub running: bool,
    pub port: u16,
    pub endpoint: String,
    pub extension_dir: String,
    pub received_count: u64,
    pub last_received_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibreGetToolsStatus {
    pub ytdlp_found: bool,
    pub ytdlp_path: String,
    pub gallerydl_found: bool,
    pub gallerydl_path: String,
    pub ffmpeg_found: bool,
    pub ffmpeg_path: String,
    pub save_dir: String,
}

pub fn load_libreget_config(userdata_dir: &Path) -> LibreGetConfig {
    let path = userdata_dir.join("libreget_settings.json");
    let mut cfg = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<LibreGetConfig>(&raw).ok())
        .unwrap_or_default();
    if cfg.bridge_port < 1024 {
        cfg.bridge_port = DEFAULT_LIBREGET_BRIDGE_PORT;
    }
    cfg
}

pub fn save_libreget_config_file(userdata_dir: &Path, cfg: &LibreGetConfig) -> Result<(), String> {
    let path = userdata_dir.join("libreget_settings.json");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    let raw = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(&tmp, raw.as_bytes()).map_err(|e| e.to_string())?;
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

pub fn resolve_libreget_save_dir(userdata_dir: &Path, cfg: &LibreGetConfig) -> PathBuf {
    let custom = cfg.save_dir.trim();
    if !custom.is_empty() {
        let p = PathBuf::from(custom);
        if fs::create_dir_all(&p).is_ok() {
            return p;
        }
    }
    let base = resolve_downloads_dir(userdata_dir).join("LibreGet");
    let _ = fs::create_dir_all(&base);
    base
}

pub fn resolve_libreget_target_subdir(base: &Path, cfg: &LibreGetConfig, tool: &str, quality: &str) -> PathBuf {
    if !cfg.subfolders_by_type {
        let _ = fs::create_dir_all(base);
        return base.to_path_buf();
    }
    let sub = if tool == "gallerydl" || quality == "gallery" {
        "Galleries"
    } else if quality.starts_with("audio") {
        "Audio"
    } else {
        "Video"
    };
    let dir = base.join(sub);
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn cookies_root_dir(userdata_dir: &Path) -> PathBuf {
    let dir = userdata_dir.join("libreget").join("cookies");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn domain_from_url(raw_url: &str) -> String {
    url::Url::parse(raw_url.trim())
        .ok()
        .and_then(|u| u.host_str().map(|s| s.trim_start_matches("www.").to_ascii_lowercase()))
        .unwrap_or_else(|| "default".to_string())
}

pub fn sanitize_cookie_domain(domain: &str) -> String {
    let cleaned: String = domain
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect();
    if cleaned.is_empty() {
        "default".to_string()
    } else {
        cleaned
    }
}

pub fn find_cookie_file_for_url(userdata_dir: &Path, raw_url: &str) -> Option<PathBuf> {
    let dom = sanitize_cookie_domain(&domain_from_url(raw_url));
    let root = cookies_root_dir(userdata_dir);
    let exact = root.join(format!("{dom}.txt"));
    if exact.is_file() {
        return Some(exact);
    }
    let parts: Vec<&str> = dom.split('.').collect();
    if parts.len() >= 2 {
        let apex = format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1]);
        let apex_file = root.join(format!("{apex}.txt"));
        if apex_file.is_file() {
            return Some(apex_file);
        }
    }
    None
}

pub fn write_domain_cookies_txt(
    userdata_dir: &Path,
    domain: &str,
    netscape_text: Option<&str>,
    header_cookie: Option<&str>,
) -> Result<PathBuf, String> {
    let safe_dom = sanitize_cookie_domain(domain);
    let root = cookies_root_dir(userdata_dir);
    let path = root.join(format!("{safe_dom}.txt"));

    if let Some(ns) = netscape_text.map(str::trim).filter(|s| !s.is_empty()) {
        let content = if ns.starts_with("# Netscape HTTP Cookie File") {
            ns.to_string()
        } else {
            format!("# Netscape HTTP Cookie File\n{ns}\n")
        };
        fs::write(&path, content.as_bytes()).map_err(|e| format!("Ошибка записи cookies: {e}"))?;
        return Ok(path);
    }

    let hdr = header_cookie.map(str::trim).unwrap_or("");
    if hdr.is_empty() {
        return Err("Пустая строка cookies".to_string());
    }
    let mut out = String::from("# Netscape HTTP Cookie File\n");
    let exp = chrono::Utc::now().timestamp() + 30 * 86400;
    for pair in hdr.split(';') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if key.is_empty() {
            continue;
        }
        out.push_str(&format!(".{safe_dom}\tTRUE\t/\tTRUE\t{exp}\t{key}\t{val}\n"));
    }
    fs::write(&path, out.as_bytes()).map_err(|e| format!("Ошибка сохранения cookies: {e}"))?;
    Ok(path)
}

pub fn inspect_libreget_tools(userdata_dir: &Path) -> LibreGetToolsStatus {
    let cfg = load_libreget_config(userdata_dir);
    let save_dir = resolve_libreget_save_dir(userdata_dir, &cfg);
    let yt_names = if cfg!(target_os = "windows") { &["yt-dlp.exe"][..] } else { &["yt-dlp"][..] };
    let gdl_names = if cfg!(target_os = "windows") { &["gallery-dl.exe"][..] } else { &["gallery-dl"][..] };
    let ff_names = if cfg!(target_os = "windows") { &["ffmpeg.exe"][..] } else { &["libffmpeg.so", "ffmpeg"][..] };

    let yt = find_binary_on_disk(userdata_dir, yt_names);
    let gdl = find_binary_on_disk(userdata_dir, gdl_names);
    let ff = find_binary_on_disk(userdata_dir, ff_names);

    let mut st = LibreGetToolsStatus {
        ytdlp_found: yt.is_some(),
        ytdlp_path: yt.map(|(p, _)| p.to_string_lossy().to_string()).unwrap_or_default(),
        gallerydl_found: gdl.is_some(),
        gallerydl_path: gdl.map(|(p, _)| p.to_string_lossy().to_string()).unwrap_or_default(),
        ffmpeg_found: ff.is_some(),
        ffmpeg_path: ff.map(|(p, _)| p.to_string_lossy().to_string()).unwrap_or_default(),
        save_dir: save_dir.to_string_lossy().to_string(),
    };
    if cfg!(target_os = "android") {
        let at = crate::platform::android_tools::tools_info();
        if at.ytdlp_ready {
            st.ytdlp_found = true;
            if st.ytdlp_path.is_empty() { st.ytdlp_path = at.python_path.clone(); }
        }
        if at.gallerydl_ready {
            st.gallerydl_found = true;
            if st.gallerydl_path.is_empty() { st.gallerydl_path = "Android (Python gallery-dl)".to_string(); }
        }
        if at.ffmpeg_ready {
            st.ffmpeg_found = true;
            if st.ffmpeg_path.is_empty() { st.ffmpeg_path = at.ffmpeg_path; }
        }
    }
    st
}

pub fn canonical_url_key(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_string()
}
