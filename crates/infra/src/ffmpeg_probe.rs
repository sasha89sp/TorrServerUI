//! Probes audio tracks, codecs, and total duration using the optional `ffmpeg` sidecar
//! (single-binary parsing of `ffmpeg -hide_banner -i ...` stderr output, zero `ffprobe` needed).

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

#[derive(Debug, Clone, Default)]
pub struct MediaAudioTrackInfo {
    pub stream_index: usize,
    pub audio_index: usize,
    pub lang: String,
    pub codec: String,
    pub channels: String,
    pub title: String,
    pub is_default: bool,
}

impl MediaAudioTrackInfo {
    pub fn display_label(&self) -> String {
        let num = self.audio_index + 1;
        let lang_part = if self.lang.trim().is_empty() || self.lang == "und" {
            String::new()
        } else {
            format!(" {}", self.lang.to_ascii_uppercase())
        };
        let codec_up = if self.codec.trim().is_empty() {
            "AUDIO".to_string()
        } else {
            self.codec.to_ascii_uppercase()
        };
        let ch = if self.channels.trim().is_empty() {
            String::new()
        } else {
            format!(" ({})", self.channels.trim())
        };
        let title = self.title.trim();
        let def = if self.is_default { " ★" } else { "" };
        if title.is_empty() {
            format!("#{num}{lang_part} · {codec_up}{ch}{def}")
        } else {
            let short: String = title.chars().take(26).collect();
            format!("#{num}{lang_part} · {codec_up}{ch} — {short}{def}")
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct MediaProbeResult {
    pub duration_secs: u64,
    pub video_codec: String,
    pub audio_tracks: Vec<MediaAudioTrackInfo>,
}

/// Returns `true` if audio must be transcoded to universal stereo AAC for Smart TVs / MPEG-TS.
pub fn needs_aac_transcode_for_tv(codec: &str, legacy_compat: bool) -> bool {
    if legacy_compat {
        return true;
    }
    let low = codec.trim().to_ascii_lowercase();
    !matches!(low.as_str(), "aac" | "mp3" | "ac3" | "mp2")
}

pub async fn probe_media_tracks(
    ffmpeg_exe: &Path,
    input: &str,
    auth_header: Option<&str>,
) -> Result<MediaProbeResult, String> {
    let mut cmd = Command::new(ffmpeg_exe);
    cmd.args(["-hide_banner", "-nostdin"]);
    if input.starts_with("http://") || input.starts_with("https://") {
        if let Some(auth) = auth_header.map(str::trim).filter(|s| !s.is_empty()) {
            cmd.args(["-headers", &format!("Authorization: {auth}\r\n")]);
        }
    }
    cmd.args(["-i", input])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(0x0800_0000);
    }

    let out = tokio::time::timeout(Duration::from_secs(9), cmd.output())
        .await
        .map_err(|_| "Таймаут анализа аудиодорожек (ffmpeg).".to_string())?
        .map_err(|e| format!("Не удалось запустить ffmpeg: {e}"))?;

    let stderr = String::from_utf8_lossy(&out.stderr);
    let parsed = parse_ffmpeg_probe_stderr(&stderr);
    if parsed.duration_secs == 0 && parsed.audio_tracks.is_empty() && parsed.video_codec.is_empty()
    {
        let tail = stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("пустой вывод ffmpeg");
        return Err(format!("Не удалось прочитать потоки медиа: {tail}"));
    }
    Ok(parsed)
}

pub fn parse_ffmpeg_probe_stderr(stderr: &str) -> MediaProbeResult {
    let mut res = MediaProbeResult::default();
    let mut cur_audio: Option<MediaAudioTrackInfo> = None;
    let mut in_stream_metadata = false;

    for raw_line in stderr.lines() {
        let trimmed = raw_line.trim();
        if let Some(after) = trimmed.strip_prefix("Duration:") {
            let hms = after.split(',').next().unwrap_or("").trim();
            let secs = parse_probe_hms(hms);
            if secs > 0 {
                res.duration_secs = secs;
            }
            continue;
        }

        if trimmed.starts_with("Stream #0:") {
            if let Some(track) = cur_audio.take() {
                res.audio_tracks.push(track);
            }
            in_stream_metadata = false;
            if let Some((stream_idx, lang, kind, rest)) = parse_stream_header(trimmed) {
                if kind.eq_ignore_ascii_case("Video") && res.video_codec.is_empty() {
                    res.video_codec = rest
                        .split([',', ' '])
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_ascii_lowercase();
                } else if kind.eq_ignore_ascii_case("Audio") {
                    let audio_index = res.audio_tracks.len();
                    let is_default = trimmed.to_ascii_lowercase().contains("(default)");
                    let (codec, channels) = parse_audio_desc(rest);
                    cur_audio = Some(MediaAudioTrackInfo {
                        stream_index: stream_idx,
                        audio_index,
                        lang,
                        codec,
                        channels,
                        title: String::new(),
                        is_default,
                    });
                }
            }
            continue;
        }

        if cur_audio.is_some() {
            if trimmed.eq_ignore_ascii_case("Metadata:") {
                in_stream_metadata = true;
                continue;
            }
            if in_stream_metadata {
                if let Some((k, v)) = trimmed.split_once(':') {
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.trim();
                    if let Some(ref mut tr) = cur_audio {
                        if key == "title" && tr.title.is_empty() {
                            tr.title = val.to_string();
                        } else if key == "language" && (tr.lang.is_empty() || tr.lang == "und") {
                            tr.lang = normalize_lang(val);
                        }
                    }
                    continue;
                }
            }
            if !trimmed.is_empty() {
                in_stream_metadata = false;
            }
        }
    }
    if let Some(track) = cur_audio.take() {
        res.audio_tracks.push(track);
    }
    res
}

fn parse_probe_hms(raw: &str) -> u64 {
    let no_frac = raw.split('.').next().unwrap_or(raw).trim();
    let nums: Vec<u64> = no_frac
        .split(':')
        .filter_map(|p| p.trim().parse::<u64>().ok())
        .collect();
    match nums.as_slice() {
        [h, m, s] => h * 3600 + m * 60 + s,
        [m, s] => m * 60 + s,
        _ => 0,
    }
}

fn parse_stream_header(line: &str) -> Option<(usize, String, &str, &str)> {
    let after = line.strip_prefix("Stream #0:")?;
    let colon_pos = after.find(": ")?;
    let id_part = &after[..colon_pos];
    let after_colon = &after[colon_pos + 2..];
    let kind_colon = after_colon.find(':')?;
    let kind = after_colon[..kind_colon].trim();
    let rest = after_colon[kind_colon + 1..].trim();

    let digits: String = id_part.chars().take_while(|c| c.is_ascii_digit()).collect();
    let stream_idx = digits.parse::<usize>().ok()?;
    let lang = if let (Some(l), Some(r)) = (id_part.find('('), id_part.find(')')) {
        if r > l + 1 {
            normalize_lang(&id_part[l + 1..r])
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    Some((stream_idx, lang, kind, rest))
}

fn parse_audio_desc(rest: &str) -> (String, String) {
    let parts: Vec<&str> = rest.split(',').map(str::trim).collect();
    let codec = parts
        .first()
        .and_then(|p| p.split_whitespace().next())
        .unwrap_or("")
        .to_ascii_lowercase();
    let channels = parts
        .iter()
        .find(|p| {
            let l = p.to_ascii_lowercase();
            l.contains("stereo") || l.contains("mono") || l.contains("5.1") || l.contains("7.1") || l.contains("channels")
        })
        .map(|s| {
            let l = s.to_ascii_lowercase();
            if l.contains("7.1") {
                "7.1".to_string()
            } else if l.contains("5.1") {
                "5.1".to_string()
            } else if l.contains("stereo") {
                "2.0".to_string()
            } else if l.contains("mono") {
                "1.0".to_string()
            } else {
                s.to_string()
            }
        })
        .unwrap_or_default();
    (codec, channels)
}

fn normalize_lang(raw: &str) -> String {
    let l = raw.trim().to_ascii_lowercase();
    match l.as_str() {
        "rus" | "ru" => "RU".to_string(),
        "eng" | "en" => "EN".to_string(),
        "ukr" | "uk" => "UK".to_string(),
        "jpn" | "ja" => "JP".to_string(),
        "ger" | "deu" | "de" => "DE".to_string(),
        "fre" | "fra" | "fr" => "FR".to_string(),
        "spa" | "es" => "ES".to_string(),
        "ita" | "it" => "IT".to_string(),
        _ => l.chars().take(3).collect::<String>().to_ascii_uppercase(),
    }
}
