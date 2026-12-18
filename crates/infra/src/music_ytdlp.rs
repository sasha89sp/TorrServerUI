#[cfg(not(target_os = "android"))]
use reqwest::Client;
#[cfg(not(target_os = "android"))]
use serde_json::Value;
#[cfg(not(target_os = "android"))]
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(not(target_os = "android"))]
use std::process::Command;
#[cfg(not(target_os = "android"))]
use std::time::Duration;
use torrserver_core::MusicTrack;

#[cfg(not(target_os = "android"))]
fn ytdlp_client(proxy_url: Option<&str>) -> Client {
    let mut b = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(90))
        .user_agent("AsrX/1.5");
    if let Some(p) = proxy_url.filter(|s| !s.trim().is_empty()) {
        if let Ok(pr) = reqwest::Proxy::all(p) {
            b = b.proxy(pr);
        }
    }
    b.build().unwrap_or_else(|_| Client::new())
}

pub fn ytdlp_binary_filename() -> &'static str {
    if cfg!(target_os = "windows") {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    }
}

/// Checks if a working `yt-dlp` binary exists in `tools_dir` (`UserData/modules/ytdlp`) or system `PATH`.
pub fn find_ytdlp_binary(ytdlp_dir: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        let _ = ytdlp_dir;
        None
    }
    #[cfg(not(target_os = "android"))]
    {
        let local = ytdlp_dir.join(ytdlp_binary_filename());
        if local.is_file() && fs::metadata(&local).map(|m| m.len() > 200_000).unwrap_or(false) {
            return Some(local);
        }
        let cmd_name = ytdlp_binary_filename();
        let probe = run_hidden_command(Path::new(cmd_name), &["--version"], 3000);
        if probe.is_some() {
            return Some(PathBuf::from(cmd_name));
        }
        None
    }
}

#[cfg(not(target_os = "android"))]
fn run_hidden_command(exe: &Path, args: &[&str], _timeout_hint_ms: u64) -> Option<String> {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if stdout.is_empty() {
        None
    } else {
        Some(stdout)
    }
}

/// Downloads official standalone `yt-dlp` from GitHub Releases into `ytdlp_dir`.
pub async fn download_ytdlp_binary(
    ytdlp_dir: &Path,
    proxy_url: Option<&str>,
) -> Result<PathBuf, String> {
    #[cfg(target_os = "android")]
    {
        let _ = (ytdlp_dir, proxy_url);
        Err("На Android загрузка настольного yt-dlp недоступна".to_string())
    }
    #[cfg(not(target_os = "android"))]
    {
        let url = if cfg!(target_os = "windows") {
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
        } else if cfg!(target_os = "macos") {
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos"
        } else {
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp"
        };

        let resp = ytdlp_client(proxy_url)
            .get(url)
            .send()
            .await
            .map_err(|e| format!("Не удалось скачать yt-dlp: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("GitHub вернул HTTP {} для yt-dlp", resp.status().as_u16()));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Ошибка загрузки yt-dlp: {e}"))?;
        if bytes.len() < 1_000_000 {
            return Err("Скачанный файл yt-dlp слишком мал или повреждён".to_string());
        }

        let dir_owned = ytdlp_dir.to_path_buf();
        let target = dir_owned.join(ytdlp_binary_filename());
        tokio::task::spawn_blocking(move || {
            fs::create_dir_all(&dir_owned)
                .map_err(|e| format!("Не удалось создать папку yt-dlp: {e}"))?;
            let tmp = target.with_extension("tmp");
            fs::write(&tmp, &bytes).map_err(|e| format!("Ошибка записи yt-dlp: {e}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755));
            }
            let _ = fs::remove_file(&target);
            fs::rename(&tmp, &target).map_err(|e| format!("Ошибка сохранения yt-dlp: {e}"))?;
            #[cfg(target_os = "windows")]
            crate::torrserver::validate_pe_binary(&target, 1_000_000)?;
            Ok(target)
        })
        .await
        .map_err(|e| format!("Ошибка задачи установки yt-dlp: {e}"))?
    }
}

/// Resolves direct playable audio stream URL + format (`M4A` / `OPUS`) via `yt-dlp` without console flicker.
pub async fn ytdlp_resolve_audio_url(
    ytdlp_path: &Path,
    page_url: &str,
    proxy_url: Option<&str>,
) -> Option<(String, String)> {
    #[cfg(target_os = "android")]
    {
        let _ = (ytdlp_path, page_url, proxy_url);
        None
    }
    #[cfg(not(target_os = "android"))]
    {
        let exe = ytdlp_path.to_path_buf();
        let url = page_url.to_string();
        let proxy = proxy_url.map(|s| s.to_string());
        tokio::task::spawn_blocking(move || {
            let mut args = vec![
                "--no-warnings",
                "--no-playlist",
                "-f",
                "bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]/bestaudio",
                "--print",
                "%(ext)s\t%(url)s",
            ];
            let proxy_owned;
            if let Some(ref p) = proxy.filter(|s| !s.trim().is_empty()) {
                proxy_owned = p.clone();
                args.push("--proxy");
                args.push(&proxy_owned);
            }
            args.push(&url);
            let out = run_hidden_command(&exe, &args, 12_000)?;
            let line = out.lines().next()?.trim();
            let (ext, direct) = line.split_once('\t')?;
            let direct_clean = direct.trim();
            if direct_clean.starts_with("http://") || direct_clean.starts_with("https://") {
                Some((direct_clean.to_string(), ext.trim().to_ascii_uppercase()))
            } else {
                None
            }
        })
        .await
        .ok()
        .flatten()
    }
}

/// Optional keyless search fallback via `yt-dlp --dump-json ytmsearchN:<query>` when binary is present.
pub async fn ytdlp_search_tracks(
    ytdlp_path: &Path,
    query: &str,
    limit: usize,
    proxy_url: Option<&str>,
) -> Vec<MusicTrack> {
    #[cfg(target_os = "android")]
    {
        let _ = (ytdlp_path, query, limit, proxy_url);
        Vec::new()
    }
    #[cfg(not(target_os = "android"))]
    {
        let exe = ytdlp_path.to_path_buf();
        let search_arg = format!("ytsearch{}:{}", limit.clamp(1, 10), query.trim());
        let proxy = proxy_url.map(|s| s.to_string());
        tokio::task::spawn_blocking(move || {
            let mut args = vec![
                "--no-warnings",
                "--ignore-errors",
                "--flat-playlist",
                "--dump-json",
            ];
            let proxy_owned;
            if let Some(ref p) = proxy.filter(|s| !s.trim().is_empty()) {
                proxy_owned = p.clone();
                args.push("--proxy");
                args.push(&proxy_owned);
            }
            args.push(&search_arg);
            let Some(out) = run_hidden_command(&exe, &args, 14_000) else {
                return Vec::new();
            };
            let mut tracks = Vec::new();
            for line in out.lines() {
                let Ok(v) = serde_json::from_str::<Value>(line) else {
                    continue;
                };
                let vid = v.get("id").and_then(Value::as_str).unwrap_or("").trim();
                let title = v.get("title").and_then(Value::as_str).unwrap_or("").trim();
                if vid.is_empty() || title.is_empty() {
                    continue;
                }
                let artist = v
                    .get("artist")
                    .or_else(|| v.get("uploader"))
                    .or_else(|| v.get("channel"))
                    .and_then(Value::as_str)
                    .unwrap_or("YouTube")
                    .trim()
                    .to_string();
                let dur_secs = v.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
                let dur_ms = (dur_secs.max(0.0) * 1000.0) as u64;
                if dur_ms > 15 * 60 * 1000 {
                    continue;
                }
                tracks.push(MusicTrack {
                    id: format!("ytm:{vid}"),
                    title: title.to_string(),
                    artist,
                    genre: "Поток".to_string(),
                    file_name: format!("{vid}.m4a"),
                    cover_url: format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg"),
                    duration_ms: dur_ms,
                    audio_format: "M4A".to_string(),
                    reason_label: "yt-dlp / YouTube".to_string(),
                    stream_url: format!("ytm://{vid}"),
                    source_provider: "YouTube (yt-dlp)".to_string(),
                    ..Default::default()
                });
            }
            tracks
        })
        .await
        .unwrap_or_default()
    }
}
