//! Video stream probing, H.264 1080p compatibility rules, encoder selection (HW → CPU fallback),
//! and per-TV audio codec planning for legacy DLNA Smart TVs (Philips / Samsung / Sony / LG).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;

/// Unified cross-platform FFmpeg locator (Windows `ffmpeg.exe`, Android `libffmpeg.so` / `android_tools`, macOS/Linux `ffmpeg`).
pub fn resolve_ffmpeg_binary(userdata_dir: &Path) -> Option<PathBuf> {
    crate::backend::sidecars::find_binary_on_disk(userdata_dir, &["ffmpeg.exe", "libffmpeg.so", "ffmpeg"])
        .map(|(p, _)| p)
        .or_else(|| {
            let ff = crate::platform::android_tools::tools_info().ffmpeg_path;
            let p = PathBuf::from(ff);
            (!p.as_os_str().is_empty() && p.is_file()).then_some(p)
        })
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct VideoStreamInfo {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub pix_fmt: String,
    pub is_10bit: bool,
    pub is_hdr: bool,
    pub is_high_res: bool,
    pub needs_legacy_transcode: bool,
    pub needs_universal_h264: bool,
    pub summary: String,
}

pub fn parse_video_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "always" | "on" | "1" | "true" => "always",
        "off" | "never" | "0" | "false" => "off",
        _ => "auto",
    }
}

pub fn parse_audio_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "ac3" => "ac3",
        "aac" => "aac",
        "copy" => "copy",
        _ => "auto",
    }
}

pub fn parse_encoder_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "cpu" | "sw" | "libx264" => "cpu",
        _ => "auto",
    }
}

pub fn is_samsung_tv_identity(name: &str, model: &str, manufacturer: &str) -> bool {
    let combo = format!("{name} {model} {manufacturer}").to_ascii_lowercase();
    combo.contains("samsung")
        || combo.contains("allshare")
        || combo.contains("tizen")
        || combo.contains("orsay")
        || combo.contains("[tv] samsung")
}

fn parse_resolution(line: &str) -> (u32, u32) {
    for part in line.split(',') {
        let token = part.trim().split_whitespace().next().unwrap_or("");
        if let Some((w_s, h_s)) = token.split_once('x') {
            if w_s.chars().all(|c| c.is_ascii_digit())
                && h_s.chars().all(|c| c.is_ascii_digit())
                && !w_s.is_empty()
                && !h_s.is_empty()
            {
                if let (Ok(w), Ok(h)) = (w_s.parse::<u32>(), h_s.parse::<u32>()) {
                    if (64..=16384).contains(&w) && (64..=16384).contains(&h) {
                        return (w, h);
                    }
                }
            }
        }
    }
    (0, 0)
}

pub fn parse_video_stream_line(line: &str) -> Option<VideoStreamInfo> {
    let after = line.split("Video:").nth(1)?.trim();
    if after.is_empty() {
        return None;
    }
    let codec_raw = after.split(',').next().unwrap_or("").trim();
    let codec = codec_raw
        .split(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if codec.is_empty() {
        return None;
    }

    let pix_fmt = after
        .split(',')
        .nth(1)
        .map(|s| s.trim().split(|c: char| c.is_whitespace() || c == '(').next().unwrap_or("").to_ascii_lowercase())
        .unwrap_or_default();

    let (width, height) = parse_resolution(after);
    let low = after.to_ascii_lowercase();
    let is_10bit = pix_fmt.contains("10le")
        || pix_fmt.contains("10be")
        || pix_fmt.contains("p010")
        || pix_fmt.contains("12le")
        || low.contains("main 10")
        || low.contains("high 10")
        || low.contains("hi10");
    let is_hdr = low.contains("bt2020")
        || low.contains("smpte2084")
        || low.contains("arib-std-b67")
        || low.contains("hdr10")
        || low.contains("dolby vision");
    let is_high_res = width > 1920 || height > 1080;
    let needs_universal_h264 = matches!(
        codec.as_str(),
        "mpeg4" | "msmpeg4v3" | "msmpeg4v2" | "msmpeg4v1" | "wmv3" | "vc1" | "vp8" | "flv1" | "theora"
    );
    let incompatible_codec =
        needs_universal_h264 || matches!(codec.as_str(), "hevc" | "h265" | "av1" | "vp9");
    let needs_legacy_transcode = incompatible_codec || is_10bit || is_hdr || is_high_res;

    Some(VideoStreamInfo {
        codec,
        width,
        height,
        pix_fmt,
        is_10bit,
        is_hdr,
        is_high_res,
        needs_legacy_transcode,
        needs_universal_h264,
        summary: line.trim().to_string(),
    })
}

pub fn format_video_summary(video: Option<&VideoStreamInfo>) -> String {
    let Some(v) = video else {
        return "видео=—".to_string();
    };
    let res = if v.width > 0 && v.height > 0 {
        format!("{}x{}", v.width, v.height)
    } else {
        "?".to_string()
    };
    let mut tags = Vec::new();
    if v.is_10bit {
        tags.push("10bit");
    }
    if v.is_hdr {
        tags.push("HDR");
    }
    if v.needs_legacy_transcode {
        tags.push("→H264");
    }
    if tags.is_empty() {
        format!("видео={} {}", v.codec, res)
    } else {
        format!("видео={} {} [{}]", v.codec, res, tags.join(","))
    }
}

pub fn decide_audio_plan(audio_codec: &str, audio_mode: &str, is_samsung: bool) -> &'static str {
    let mode = parse_audio_mode(audio_mode);
    let low = audio_codec.trim().to_ascii_lowercase();
    let base = low
        .split(|c: char| c.is_whitespace() || c == '(' || c == '/')
        .next()
        .unwrap_or("");
    let is_ac3 = base == "ac3";
    let is_eac3 = base == "eac3";
    let is_aac = base == "aac";
    let is_multi = crate::backend::tv_remux::is_multichannel_audio_summary(&low);

    match mode {
        "copy" => "copy",
        "aac" => "aac",
        "ac3" => {
            if is_ac3 {
                "copy"
            } else if is_eac3 || is_multi || matches!(base, "dts" | "dca" | "truehd" | "mlp" | "flac" | "opus") {
                "ac3"
            } else if is_aac {
                "copy"
            } else {
                "aac"
            }
        }
        _ => {
            if is_samsung {
                if is_ac3 || is_eac3 || is_aac {
                    "copy"
                } else if is_multi {
                    "ac3"
                } else {
                    "aac"
                }
            } else {
                // Non-Samsung legacy TVs (e.g. ~2015 Philips NetTV/Saphi) often have silent EAC3 in MPEG-TS.
                if is_ac3 || is_aac {
                    "copy"
                } else if is_eac3 || is_multi {
                    "ac3"
                } else {
                    "aac"
                }
            }
        }
    }
}

pub fn scale_cap_1080p_filter() -> &'static str {
    "scale='min(1920,iw)':'min(1080,ih)':force_original_aspect_ratio=decrease,scale=trunc(iw/2)*2:trunc(ih/2)*2"
}

pub fn hdr_tonemap_filter() -> &'static str {
    "zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,format=yuv420p"
}

fn bin_cache_key(bin_path: &Path) -> String {
    let meta = std::fs::metadata(bin_path).ok();
    let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let mtime = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{}|{len}|{mtime}", bin_path.to_string_lossy())
}

fn run_ffmpeg_query(bin_path: &Path, flag: &str) -> String {
    let mut cmd = Command::new(bin_path);
    cmd.args(["-hide_banner", flag])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.output() {
        Ok(out) => String::from_utf8_lossy(&out.stdout).to_ascii_lowercase(),
        Err(_) => String::new(),
    }
}

fn query_available_encoders(bin_path: &Path) -> String {
    static ENCODERS_CACHE: OnceLock<Mutex<HashMap<String, (Instant, String)>>> = OnceLock::new();
    let key = bin_cache_key(bin_path);
    let cache = ENCODERS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some((at, list)) = g.get(&key) {
            if at.elapsed() < Duration::from_secs(600) {
                return list.clone();
            }
        }
    }
    let list = run_ffmpeg_query(bin_path, "-encoders");
    if let Ok(mut g) = cache.lock() {
        if g.len() > 8 {
            g.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(600));
        }
        g.insert(key, (Instant::now(), list.clone()));
    }
    list
}

/// Returns true if this ffmpeg binary provides both `zscale` and `tonemap` filters (TTL-cached 10 min).
pub fn supports_hdr_tonemap(bin_path: &Path) -> bool {
    static FILTERS_CACHE: OnceLock<Mutex<HashMap<String, (Instant, bool)>>> = OnceLock::new();
    let key = bin_cache_key(bin_path);
    let cache = FILTERS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some((at, ok)) = g.get(&key) {
            if at.elapsed() < Duration::from_secs(600) {
                return *ok;
            }
        }
    }
    let filters = run_ffmpeg_query(bin_path, "-filters");
    let ok = filters.contains(" zscale ") && filters.contains(" tonemap ");
    if let Ok(mut g) = cache.lock() {
        if g.len() > 8 {
            g.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(600));
        }
        g.insert(key, (Instant::now(), ok));
    }
    ok
}

pub fn select_h264_encoder(bin_path: &Path, encoder_mode: &str) -> &'static str {
    if parse_encoder_mode(encoder_mode) == "cpu" {
        return "libx264";
    }
    let list = query_available_encoders(bin_path);
    #[cfg(target_os = "macos")]
    {
        if list.contains("h264_videotoolbox") {
            return "h264_videotoolbox";
        }
    }
    #[cfg(target_os = "windows")]
    {
        for cand in ["h264_nvenc", "h264_qsv", "h264_amf"] {
            if list.contains(cand) {
                return cand;
            }
        }
    }
    let _ = list;
    "libx264"
}

pub fn video_encoder_args(encoder: &str) -> Vec<String> {
    let raw: &[&str] = match encoder {
        "h264_videotoolbox" => &[
            "-c:v", "h264_videotoolbox",
            "-b:v", "6M",
            "-maxrate", "8M",
            "-bufsize", "12M",
            "-profile:v", "high",
            "-level", "4.1",
            "-pix_fmt", "yuv420p",
        ],
        "h264_nvenc" => &[
            "-c:v", "h264_nvenc",
            "-preset", "p2",
            "-tune", "ll",
            "-b:v", "6M",
            "-maxrate", "8M",
            "-bufsize", "12M",
            "-profile:v", "high",
            "-level", "4.1",
            "-pix_fmt", "yuv420p",
        ],
        "h264_qsv" => &[
            "-c:v", "h264_qsv",
            "-preset", "veryfast",
            "-b:v", "6M",
            "-maxrate", "8M",
            "-bufsize", "12M",
            "-profile:v", "high",
            "-level", "4.1",
            "-pix_fmt", "nv12",
        ],
        "h264_amf" => &[
            "-c:v", "h264_amf",
            "-quality", "speed",
            "-b:v", "6M",
            "-maxrate", "8M",
            "-bufsize", "12M",
            "-profile:v", "high",
            "-level", "4.1",
            "-pix_fmt", "yuv420p",
        ],
        _ => &[
            "-c:v", "libx264",
            "-preset", "ultrafast",
            "-tune", "zerolatency",
            "-crf", "23",
            "-maxrate", "8M",
            "-bufsize", "12M",
            "-profile:v", "high",
            "-level", "4.1",
            "-pix_fmt", "yuv420p",
        ],
    };
    raw.iter().map(|s| (*s).to_string()).collect()
}

pub fn probe_ffmpeg_version(userdata_dir: &Path) -> crate::backend::tv_remux::TvProbeResult {
    let Some(bin_path) = resolve_ffmpeg_binary(userdata_dir) else {
        return crate::backend::tv_remux::TvProbeResult {
            ffmpeg_found: false,
            ffmpeg_path: String::new(),
            duration_secs: 0,
            video: None,
            tracks: Vec::new(),
            subtitles: Vec::new(),
            raw_summary: "ffmpeg не найден рядом с AsrX.exe или в UserData/Bin/".to_string(),
        };
    };
    let mut cmd = std::process::Command::new(&bin_path);
    cmd.args(["-hide_banner", "-version"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    match cmd.output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let first = stdout.lines().next().unwrap_or("").trim();
            let summary = if out.status.success() && !first.is_empty() {
                first.to_string()
            } else {
                format!("ffmpeg завершился с кодом {:?}", out.status.code())
            };
            crate::backend::tv_remux::TvProbeResult {
                ffmpeg_found: true,
                ffmpeg_path: bin_path.to_string_lossy().to_string(),
                duration_secs: 0,
                video: None,
                tracks: Vec::new(),
                subtitles: Vec::new(),
                raw_summary: summary,
            }
        }
        Err(e) => crate::backend::tv_remux::TvProbeResult {
            ffmpeg_found: true,
            ffmpeg_path: bin_path.to_string_lossy().to_string(),
            duration_secs: 0,
            video: None,
            tracks: Vec::new(),
            subtitles: Vec::new(),
            raw_summary: format!("Ошибка запуска ffmpeg: {e}"),
        },
    }
}

