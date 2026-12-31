//! FFmpeg probe & Smart TV MPEG-TS/AAC remux argument builder (for older DLNA TVs).

use std::path::Path;
use std::process::{Command, Stdio};

use serde::Serialize;

use crate::backend::sidecars::find_binary_on_disk;

#[derive(Debug, Clone, Serialize)]
pub struct AudioTrackInfo {
    pub index: usize,
    pub lang: String,
    pub codec: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SubtitleTrackInfo {
    pub index: usize,
    pub lang: String,
    pub codec: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TvProbeResult {
    pub ffmpeg_found: bool,
    pub ffmpeg_path: String,
    pub tracks: Vec<AudioTrackInfo>,
    pub subtitles: Vec<SubtitleTrackInfo>,
    pub raw_summary: String,
}

static TV_PROBE_CACHE: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, (std::time::Instant, TvProbeResult)>>,
> = std::sync::OnceLock::new();

pub fn probe_tv_audio_tracks(userdata_dir: &Path, media_url: &str) -> TvProbeResult {
    let cache = TV_PROBE_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some((at, res)) = g.get(media_url) {
            if at.elapsed() < std::time::Duration::from_secs(600) {
                return res.clone();
            }
        }
    }

    let mut found = find_binary_on_disk(userdata_dir, &["ffmpeg.exe", "libffmpeg.so", "ffmpeg"]);
    if found.is_none() && cfg!(target_os = "android") {
        let ff = crate::platform::android_tools::tools_info().ffmpeg_path;
        if !ff.is_empty() && Path::new(&ff).is_file() {
            found = Some((ff.into(), "Android"));
        }
    }
    let Some((bin_path, _)) = found else {
        return TvProbeResult {
            ffmpeg_found: false,
            ffmpeg_path: String::new(),
            tracks: Vec::new(),
            subtitles: Vec::new(),
            raw_summary: "ffmpeg не найден рядом с AsrX.exe или в UserData/Bin/".to_string(),
        };
    };

    let mut cmd = Command::new(&bin_path);
    cmd.args([
        "-hide_banner",
        "-probesize",
        "10M",
        "-analyzeduration",
        "3000000",
        "-i",
        media_url,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = match cmd.spawn().and_then(|child| {
        crate::platform::process_guard::assign_child(&child, true);
        child.wait_with_output()
    }) {
        Ok(o) => o,
        Err(e) => {
            return TvProbeResult {
                ffmpeg_found: true,
                ffmpeg_path: bin_path.to_string_lossy().to_string(),
                tracks: Vec::new(),
                subtitles: Vec::new(),
                raw_summary: format!("Ошибка запуска ffmpeg: {e}"),
            };
        }
    };

    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut tracks = Vec::new();
    let mut subtitles = Vec::new();
    for line in stderr.lines() {
        if line.contains("Audio:") {
            let idx = tracks.len();
            let lang = line
                .find('(')
                .and_then(|s| line[s + 1..].find(')').map(|e| line[s + 1..s + 1 + e].to_string()))
                .unwrap_or_else(|| format!("track-{idx}"));
            let codec = line
                .split("Audio:")
                .nth(1)
                .and_then(|s| s.split(',').next())
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|| "audio".to_string());
            tracks.push(AudioTrackInfo {
                index: idx,
                lang,
                codec,
                summary: line.trim().to_string(),
            });
        } else if line.contains("Subtitle:") {
            let idx = subtitles.len();
            let lang = line
                .find('(')
                .and_then(|s| line[s + 1..].find(')').map(|e| line[s + 1..s + 1 + e].to_string()))
                .unwrap_or_else(|| format!("sub-{idx}"));
            let codec = line
                .split("Subtitle:")
                .nth(1)
                .and_then(|s| s.split(',').next())
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|| "sub".to_string());
            subtitles.push(SubtitleTrackInfo {
                index: idx,
                lang,
                codec,
                summary: line.trim().to_string(),
            });
        }
    }

    let result = TvProbeResult {
        ffmpeg_found: true,
        ffmpeg_path: bin_path.to_string_lossy().to_string(),
        tracks,
        subtitles,
        raw_summary: stderr.lines().take(12).collect::<Vec<_>>().join("\n"),
    };
    if !result.tracks.is_empty() || !result.subtitles.is_empty() {
        if let Ok(mut g) = cache.lock() {
            if g.len() > 64 {
                g.retain(|_, (at, _)| at.elapsed() < std::time::Duration::from_secs(600));
            }
            g.insert(media_url.to_string(), (std::time::Instant::now(), result.clone()));
        }
    }
    result
}

pub fn build_legacy_tv_remux_args(
    media_url: &str,
    seek_secs: u64,
    audio_idx: usize,
) -> Vec<String> {
    build_legacy_tv_remux_args_ex(media_url, seek_secs, audio_idx, None, "fit")
}

pub fn build_legacy_tv_remux_args_ex(
    media_url: &str,
    seek_secs: u64,
    audio_idx: usize,
    sub_idx: Option<usize>,
    aspect_mode: &str,
) -> Vec<String> {
    let mut args = vec!["-hide_banner".to_string(), "-loglevel".to_string(), "error".to_string()];
    if media_url.starts_with("http://") || media_url.starts_with("https://") {
        args.extend([
            "-reconnect".to_string(),
            "1".to_string(),
            "-reconnect_streamed".to_string(),
            "1".to_string(),
            "-reconnect_delay_max".to_string(),
            "3".to_string(),
        ]);
    }
    if seek_secs > 0 {
        args.push("-ss".to_string());
        args.push(seek_secs.to_string());
    }
    args.extend([
        "-fflags".to_string(),
        "+genpts".to_string(),
        "-i".to_string(),
        media_url.to_string(),
        "-map".to_string(),
        "0:v:0".to_string(),
        "-map".to_string(),
        format!("0:a:{audio_idx}?"),
    ]);

    let aspect = aspect_mode.trim().to_ascii_lowercase();
    let mut vf_parts: Vec<String> = Vec::new();
    match aspect.as_str() {
        "16:9" => {
            vf_parts.push("scale=1280:720:force_original_aspect_ratio=decrease,pad=1280:720:(ow-iw)/2:(oh-ih)/2,setdar=16/9".to_string());
        }
        "4:3" => {
            vf_parts.push("scale=960:720:force_original_aspect_ratio=decrease,pad=960:720:(ow-iw)/2:(oh-ih)/2,setdar=4/3".to_string());
        }
        "crop_16_9" | "fill" => {
            vf_parts.push("scale=1280:720:force_original_aspect_ratio=increase,crop=1280:720,setdar=16/9".to_string());
        }
        _ => {}
    }

    let transcode_video = !vf_parts.is_empty();
    if let Some(s_idx) = sub_idx {
        // For MPEG-TS, copy DVB/text subtitles when possible; otherwise keep subtitle track mapped.
        args.push("-map".to_string());
        args.push(format!("0:s:{s_idx}?"));
        args.push("-c:s".to_string());
        args.push("dvbsub".to_string());
    }

    if transcode_video {
        args.extend([
            "-vf".to_string(),
            vf_parts.join(","),
            "-c:v".to_string(),
            "libx264".to_string(),
            "-preset".to_string(),
            "ultrafast".to_string(),
            "-tune".to_string(),
            "zerolatency".to_string(),
            "-crf".to_string(),
            "23".to_string(),
            "-pix_fmt".to_string(),
            "yuv420p".to_string(),
        ]);
    } else {
        args.extend(["-c:v".to_string(), "copy".to_string()]);
    }

    args.extend([
        "-c:a".to_string(),
        "aac".to_string(),
        "-ac".to_string(),
        "2".to_string(),
        "-b:a".to_string(),
        "192k".to_string(),
        "-mpegts_flags".to_string(),
        "+resend_headers".to_string(),
        "-f".to_string(),
        "mpegts".to_string(),
        "pipe:1".to_string(),
    ]);
    args
}
