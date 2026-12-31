//! CLI argument builders and progress-line parsers for LibreGet (`yt-dlp` & `gallery-dl`).

use std::path::{Path, PathBuf};

use crate::backend::libreget_probe::looks_like_gallery_url;
use crate::backend::libreget_types::{LibreGetConfig, LibreGetDownloadRequest, LibreGetTask};
use crate::backend::sidecars::find_binary_on_disk;

pub(crate) fn parse_ytdlp_progress_line(line: &str) -> Option<(f64, String, String)> {
    let trimmed = line.trim();
    if !trimmed.starts_with("[download]") {
        return None;
    }
    let pct_pos = trimmed.find('%')?;
    let before = trimmed[..pct_pos].trim();
    let pct_str = before.split_whitespace().last()?;
    let pct = pct_str.parse::<f64>().ok()?.clamp(0.0, 100.0);

    let speed = trimmed
        .split(" at ")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .filter(|s| *s != "Unknown")
        .unwrap_or("")
        .to_string();
    let eta = trimmed
        .split(" ETA ")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .filter(|s| *s != "Unknown")
        .unwrap_or("")
        .to_string();
    Some((pct, speed, eta))
}

pub(crate) fn detect_tool_for_req(userdata_dir: &Path, url: &str, req: &LibreGetDownloadRequest) -> String {
    if let Some(t) = req.tool.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if t == "ytdlp" || t == "gallerydl" {
            return t.to_string();
        }
    }
    if req.quality.as_deref() == Some("gallery") || looks_like_gallery_url(url) {
        let gdl_names = if cfg!(target_os = "windows") {
            &["gallery-dl.exe"][..]
        } else {
            &["gallery-dl"][..]
        };
        if find_binary_on_disk(userdata_dir, gdl_names).is_some()
            || (cfg!(target_os = "android") && crate::platform::android_tools::gallerydl_available())
        {
            return "gallerydl".to_string();
        }
    }
    "ytdlp".to_string()
}

pub(crate) fn build_ytdlp_format_args(quality: &str, format_id: Option<&str>) -> Vec<String> {
    if let Some(fid) = format_id.map(str::trim).filter(|s| !s.is_empty()) {
        return vec![
            "-f".into(),
            format!("{fid}+bestaudio/best/{fid}"),
            "--merge-output-format".into(),
            "mp4".into(),
        ];
    }
    match quality {
        "2160p" | "2160" => vec![
            "-f".into(),
            "bestvideo[height<=2160]+bestaudio/best[height<=2160]/best".into(),
            "--merge-output-format".into(),
            "mp4".into(),
        ],
        "1080p" | "1080" => vec![
            "-f".into(),
            "bestvideo[height<=1080]+bestaudio/best[height<=1080]/best".into(),
            "--merge-output-format".into(),
            "mp4".into(),
        ],
        "720p" | "720" => vec![
            "-f".into(),
            "bestvideo[height<=720]+bestaudio/best[height<=720]/best".into(),
            "--merge-output-format".into(),
            "mp4".into(),
        ],
        "480p" | "480" => vec![
            "-f".into(),
            "bestvideo[height<=480]+bestaudio/best[height<=480]/best".into(),
            "--merge-output-format".into(),
            "mp4".into(),
        ],
        "audio_mp3" => vec![
            "-x".into(),
            "--audio-format".into(),
            "mp3".into(),
            "--audio-quality".into(),
            "0".into(),
        ],
        "audio_m4a" => vec![
            "-x".into(),
            "--audio-format".into(),
            "m4a".into(),
            "--audio-quality".into(),
            "0".into(),
        ],
        "audio_opus" => vec![
            "-x".into(),
            "--audio-format".into(),
            "opus".into(),
            "--audio-quality".into(),
            "0".into(),
        ],
        _ => vec![
            "-f".into(),
            "bv*+ba/b".into(),
            "--merge-output-format".into(),
            "mp4".into(),
        ],
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_runner_args(
    is_gdl: bool,
    target_dir: &Path,
    task: &LibreGetTask,
    cfg: &LibreGetConfig,
    format_id: Option<&str>,
    embed_subs: bool,
    ffmpeg_bin: Option<&PathBuf>,
    proxy: Option<&str>,
    cookies: Option<&PathBuf>,
    referer: Option<&str>,
    user_agent: Option<&str>,
) -> Vec<String> {
    let mut args = Vec::new();
    if is_gdl {
        args.push("-D".into());
        args.push(target_dir.to_string_lossy().to_string());
        args.push("--no-colors".into());
        if let Some(px) = proxy {
            args.push("--proxy".into());
            args.push(px.to_string());
        }
        if let Some(ck) = cookies {
            args.push("--cookies".into());
            args.push(ck.to_string_lossy().to_string());
        }
        if let Some(ua) = user_agent.map(str::trim).filter(|s| !s.is_empty()) {
            args.push("--user-agent".into());
            args.push(ua.to_string());
        }
        args.push(task.url.clone());
        return args;
    }

    args.extend([
        "--newline".into(),
        "--progress".into(),
        "--no-color".into(),
        "--ignore-config".into(),
        "--windows-filenames".into(),
        "--trim-filenames".into(),
        "120".into(),
        "--encoding".into(),
        "utf-8".into(),
        "-P".into(),
        target_dir.to_string_lossy().to_string(),
        "-o".into(),
        "%(title).80s [%(id)s].%(ext)s".into(),
        "--print".into(),
        "after_move:ASRX_FINAL_FILE:%(filepath)s".into(),
        "--print".into(),
        "before_dl:ASRX_META_TITLE:%(title)s".into(),
    ]);
    args.extend(build_ytdlp_format_args(&task.quality, format_id));
    if let Some(ff) = ffmpeg_bin {
        if let Some(parent) = ff.parent() {
            args.push("--ffmpeg-location".into());
            args.push(parent.to_string_lossy().to_string());
        }
    }
    if cfg.embed_thumbnail && ffmpeg_bin.is_some() {
        args.push("--embed-thumbnail".into());
    }
    if embed_subs && ffmpeg_bin.is_some() {
        args.extend([
            "--write-subs".into(),
            "--embed-subs".into(),
            "--sub-langs".into(),
            "ru,en,ru.*,en.*".into(),
        ]);
    }
    if let Some(px) = proxy {
        args.push("--proxy".into());
        args.push(px.to_string());
    }
    if let Some(ck) = cookies {
        args.push("--cookies".into());
        args.push(ck.to_string_lossy().to_string());
    }
    if let Some(rf) = referer.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--referer".into());
        args.push(rf.to_string());
    }
    if let Some(ua) = user_agent.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--user-agent".into());
        args.push(ua.to_string());
    }
    args.push(task.url.clone());
    args
}
