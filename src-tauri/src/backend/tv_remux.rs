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
pub struct TvProbeResult {
    pub ffmpeg_found: bool,
    pub ffmpeg_path: String,
    pub tracks: Vec<AudioTrackInfo>,
    pub raw_summary: String,
}

pub fn probe_tv_audio_tracks(userdata_dir: &Path, media_url: &str) -> TvProbeResult {
    let found = find_binary_on_disk(userdata_dir, &["ffmpeg.exe", "ffmpeg"]);
    let Some((bin_path, _)) = found else {
        return TvProbeResult {
            ffmpeg_found: false,
            ffmpeg_path: String::new(),
            tracks: Vec::new(),
            raw_summary: "ffmpeg не найден рядом с AsrX.exe или в UserData/Bin/".to_string(),
        };
    };

    let mut cmd = Command::new(&bin_path);
    cmd.args(["-hide_banner", "-i", media_url])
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
                raw_summary: format!("Ошибка запуска ffmpeg: {e}"),
            };
        }
    };

    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut tracks = Vec::new();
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
        }
    }

    TvProbeResult {
        ffmpeg_found: true,
        ffmpeg_path: bin_path.to_string_lossy().to_string(),
        tracks,
        raw_summary: stderr.lines().take(12).collect::<Vec<_>>().join("\n"),
    }
}

#[allow(dead_code)]
pub fn build_legacy_tv_remux_args(
    media_url: &str,
    seek_secs: u64,
    audio_idx: usize,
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
        "-c:v".to_string(),
        "copy".to_string(),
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
