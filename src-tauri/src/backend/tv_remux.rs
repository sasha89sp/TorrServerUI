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
    pub duration_secs: u64,
    pub video: Option<crate::backend::tv_remux_video::VideoStreamInfo>,
    pub tracks: Vec<AudioTrackInfo>,
    pub subtitles: Vec<SubtitleTrackInfo>,
    pub raw_summary: String,
}

pub use crate::backend::tv_remux_srt::extract_srt_subtitle;

fn parse_ffmpeg_duration_secs(line: &str) -> Option<u64> {
    let after = line.split("Duration:").nth(1)?;
    let token = after.split(',').next()?.trim();
    if token.eq_ignore_ascii_case("N/A") {
        return None;
    }
    let clean = token.split('.').next().unwrap_or(token);
    let mut parts = clean.split(':');
    let h: u64 = parts.next()?.trim().parse().ok()?;
    let m: u64 = parts.next()?.trim().parse().ok()?;
    let s: u64 = parts.next()?.trim().parse().ok()?;
    let total = h.saturating_mul(3600).saturating_add(m.saturating_mul(60)).saturating_add(s);
    if total > 0 { Some(total) } else { None }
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
            duration_secs: 0,
            video: None,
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

    let mut child = match cmd.spawn() {
        Ok(c) => {
            crate::platform::process_guard::assign_child(&c, true);
            c
        }
        Err(e) => {
            return TvProbeResult {
                ffmpeg_found: true,
                ffmpeg_path: bin_path.to_string_lossy().to_string(),
                duration_secs: 0,
                video: None,
                tracks: Vec::new(),
                subtitles: Vec::new(),
                raw_summary: format!("Ошибка запуска ffmpeg: {e}"),
            };
        }
    };

    // Drain stderr on a helper thread so the pipe never deadlocks, and enforce a 12 s probe timeout.
    let stderr_handle = child.stderr.take().map(|mut err| {
        std::thread::spawn(move || {
            use std::io::Read;
            let mut out = Vec::with_capacity(8192);
            let mut buf = [0u8; 4096];
            loop {
                match err.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let remain = (128 * 1024usize).saturating_sub(out.len());
                        if remain == 0 {
                            break;
                        }
                        out.extend_from_slice(&buf[..n.min(remain)]);
                    }
                }
            }
            out
        })
    });

    let probe_deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    let mut timed_out = false;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() >= probe_deadline => {
                timed_out = true;
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(60)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }

    let stderr_bytes = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr = String::from_utf8_lossy(&stderr_bytes);
    let mut duration_secs = 0u64;
    let mut video: Option<crate::backend::tv_remux_video::VideoStreamInfo> = None;
    let mut tracks = Vec::new();
    let mut subtitles = Vec::new();
    for line in stderr.lines() {
        if duration_secs == 0 && line.contains("Duration:") {
            if let Some(d) = parse_ffmpeg_duration_secs(line) {
                duration_secs = d;
            }
        }
        if video.is_none() && line.contains("Video:") {
            video = crate::backend::tv_remux_video::parse_video_stream_line(line);
        } else if line.contains("Audio:") {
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

    let raw_summary = if timed_out && video.is_none() && tracks.is_empty() {
        "Таймаут анализа ffmpeg (12 с)".to_string()
    } else {
        stderr.lines().take(12).collect::<Vec<_>>().join("\n")
    };
    let result = TvProbeResult {
        ffmpeg_found: true,
        ffmpeg_path: bin_path.to_string_lossy().to_string(),
        duration_secs,
        video,
        tracks,
        subtitles,
        raw_summary,
    };
    if result.video.is_some() || !result.tracks.is_empty() || !result.subtitles.is_empty() {
        if let Ok(mut g) = cache.lock() {
            if g.len() > 64 {
                g.retain(|_, (at, _)| at.elapsed() < std::time::Duration::from_secs(600));
            }
            g.insert(media_url.to_string(), (std::time::Instant::now(), result.clone()));
        }
    }
    result
}

pub fn is_text_subtitle_codec(codec: &str) -> bool {
    let tok = codec.trim().to_ascii_lowercase();
    let base = tok.split(|c: char| c.is_whitespace() || c == '(' || c == '/').next().unwrap_or("");
    matches!(
        base,
        "subrip" | "srt" | "ass" | "ssa" | "webvtt" | "vtt" | "mov_text" | "text" | "subviewer" | "microdvd"
    )
}

pub fn is_image_subtitle_codec(codec: &str) -> bool {
    let tok = codec.trim().to_ascii_lowercase();
    let base = tok.split(|c: char| c.is_whitespace() || c == '(' || c == '/').next().unwrap_or("");
    matches!(
        base,
        "hdmv_pgs_subtitle" | "pgs" | "pgssub" | "dvd_subtitle" | "vobsub" | "dvb_subtitle" | "dvbsub" | "xsub"
    )
}

pub fn is_tv_compatible_audio_codec(codec: &str) -> bool {
    let tok = codec.trim().to_ascii_lowercase();
    let base = tok.split(|c: char| c.is_whitespace() || c == '(' || c == '/').next().unwrap_or("");
    matches!(base, "ac3" | "eac3" | "aac")
}

pub fn is_multichannel_audio_summary(summary_or_codec: &str) -> bool {
    let low = summary_or_codec.to_ascii_lowercase();
    low.contains("5.1")
        || low.contains("7.1")
        || low.contains("6.1")
        || low.contains("6 channels")
        || low.contains("8 channels")
        || low.contains("quad")
}

pub fn format_probe_summary(res: &TvProbeResult) -> String {
    if !res.ffmpeg_found {
        return format!("ffmpeg не найден ({})", res.raw_summary);
    }
    let audio_list: Vec<String> = res
        .tracks
        .iter()
        .take(8)
        .map(|t| {
            let short = t.codec.split_whitespace().next().unwrap_or("?");
            format!("#{} {} ({})", t.index + 1, t.lang, short)
        })
        .collect();
    let sub_list: Vec<String> = res
        .subtitles
        .iter()
        .take(8)
        .map(|s| {
            let short = s.codec.split_whitespace().next().unwrap_or("?");
            format!("#{} {} ({})", s.index + 1, s.lang, short)
        })
        .collect();
    let vid_summary = crate::backend::tv_remux_video::format_video_summary(res.video.as_ref());
    format!(
        "{vid_summary} · аудио={} [{}] · субт={} [{}]",
        res.tracks.len(),
        if audio_list.is_empty() { "—".to_string() } else { audio_list.join(", ") },
        res.subtitles.len(),
        if sub_list.is_empty() { "—".to_string() } else { sub_list.join(", ") }
    )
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
    build_legacy_tv_remux_args_v2(media_url, seek_secs, audio_idx, None, sub_idx, None, aspect_mode)
}

#[allow(clippy::too_many_arguments)]
pub fn build_legacy_tv_remux_args_v2(
    media_url: &str,
    seek_secs: u64,
    audio_idx: usize,
    audio_codec: Option<&str>,
    sub_idx: Option<usize>,
    sub_codec: Option<&str>,
    aspect_mode: &str,
) -> Vec<String> {
    build_legacy_tv_remux_args_v3(
        media_url,
        seek_secs,
        audio_idx,
        audio_codec,
        sub_idx,
        sub_codec,
        aspect_mode,
        false,
        "auto",
        true,
        "libx264",
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_legacy_tv_remux_args_v3(
    media_url: &str,
    seek_secs: u64,
    audio_idx: usize,
    audio_codec: Option<&str>,
    sub_idx: Option<usize>,
    sub_codec: Option<&str>,
    aspect_mode: &str,
    force_h264_1080p: bool,
    audio_mode: &str,
    is_samsung: bool,
    encoder: &str,
) -> Vec<String> {
    build_legacy_tv_remux_args_v4(
        media_url,
        seek_secs,
        audio_idx,
        audio_codec,
        sub_idx,
        sub_codec,
        aspect_mode,
        force_h264_1080p,
        audio_mode,
        is_samsung,
        encoder,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_legacy_tv_remux_args_v4(
    media_url: &str,
    seek_secs: u64,
    audio_idx: usize,
    audio_codec: Option<&str>,
    sub_idx: Option<usize>,
    sub_codec: Option<&str>,
    aspect_mode: &str,
    force_h264_1080p: bool,
    audio_mode: &str,
    is_samsung: bool,
    encoder: &str,
    tonemap_hdr: bool,
) -> Vec<String> {
    let mut args = vec!["-hide_banner".to_string(), "-loglevel".to_string(), "warning".to_string()];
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
        _ if force_h264_1080p => {
            vf_parts.push(crate::backend::tv_remux_video::scale_cap_1080p_filter().to_string());
        }
        _ => {}
    }

    let transcode_video = !vf_parts.is_empty();
    if transcode_video && tonemap_hdr {
        vf_parts.push(crate::backend::tv_remux_video::hdr_tonemap_filter().to_string());
    }
    let s_codec = sub_codec.unwrap_or("").trim();
    match sub_idx {
        Some(s_idx) if !s_codec.is_empty() && {
            let low = s_codec.to_ascii_lowercase();
            low.starts_with("dvb_subtitle") || low.starts_with("dvbsub")
        } => {
            args.push("-map".to_string());
            args.push(format!("0:s:{s_idx}?"));
            args.push("-c:s".to_string());
            args.push("copy".to_string());
        }
        _ => {
            args.push("-sn".to_string());
        }
    }

    if transcode_video {
        args.extend(["-vf".to_string(), vf_parts.join(",")]);
        args.extend(crate::backend::tv_remux_video::video_encoder_args(encoder));
    } else {
        args.extend(["-c:v".to_string(), "copy".to_string()]);
    }

    let a_codec = audio_codec.unwrap_or("").trim();
    match crate::backend::tv_remux_video::decide_audio_plan(a_codec, audio_mode, is_samsung) {
        "copy" => args.extend(["-c:a".to_string(), "copy".to_string()]),
        "ac3" => args.extend([
            "-c:a".to_string(),
            "ac3".to_string(),
            "-ac".to_string(),
            "6".to_string(),
            "-b:a".to_string(),
            "448k".to_string(),
        ]),
        _ => args.extend([
            "-c:a".to_string(),
            "aac".to_string(),
            "-ac".to_string(),
            "2".to_string(),
            "-b:a".to_string(),
            "192k".to_string(),
        ]),
    }

    args.extend([
        "-mpegts_flags".to_string(),
        "+resend_headers".to_string(),
        "-f".to_string(),
        "mpegts".to_string(),
        "pipe:1".to_string(),
    ]);
    args
}

