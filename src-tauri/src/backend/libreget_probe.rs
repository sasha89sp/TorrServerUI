//! Link analyzer (yt-dlp + gallery-dl JSON probe) and one-click sidecar installer for LibreGet.

use std::fs;
#[cfg(not(target_os = "android"))]
use std::path::Path;
#[cfg(not(target_os = "android"))]
use std::process::Stdio;
#[cfg(not(target_os = "android"))]
use std::time::Duration;

use serde_json::Value;
#[cfg(not(target_os = "android"))]
use tokio::process::Command;

use crate::backend::libreget_types::{
    load_libreget_config, LibreGetFormatOption, LibreGetProbeResult,
};
#[cfg(not(target_os = "android"))]
use crate::backend::libreget_types::find_cookie_file_for_url;
use crate::backend::search_smart::resolve_active_proxies;
#[cfg(not(target_os = "android"))]
use crate::backend::sidecars::find_binary_on_disk;
use crate::backend::BackendState;

pub fn format_duration_hms(sec: u64) -> String {
    if sec == 0 {
        return "—".to_string();
    }
    let h = sec / 3600;
    let m = (sec % 3600) / 60;
    let s = sec % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub fn looks_like_gallery_url(raw_url: &str) -> bool {
    let low = raw_url.to_ascii_lowercase();
    [
        "pixiv.net",
        "deviantart.com",
        "pinterest.",
        "artstation.com",
        "danbooru.",
        "gelbooru.",
        "rule34.",
        "kemono.",
        "coomer.",
        "flickr.com",
        "imgbb.com",
        "joyreactor.",
        "reactor.cc",
        "mangadex.org",
        "e-hentai.org",
        "exhentai.org",
        "instagram.com/p/",
        "instagram.com/stories/",
    ]
    .iter()
    .any(|dom| low.contains(dom))
}

pub fn resolve_libreget_proxy(backend: &BackendState) -> Option<String> {
    let mod_vpn = crate::backend::module_vpn::load_module_vpn_mode(&backend.userdata_dir, "libreget");
    if mod_vpn == "direct" {
        return None;
    }
    let cfg = load_libreget_config(&backend.userdata_dir);
    if mod_vpn == "auto" && !cfg.prefer_proxy {
        return None;
    }
    let (primary, tor) = resolve_active_proxies(&backend.userdata_dir, &backend.process_mgr, "");
    let picked = primary.or(tor);
    if picked.is_none() && mod_vpn == "vpn" {
        crate::backend::hum_audio_proxy::log_module_event(
            "LibreGet",
            "warn",
            "VPN-режим включён, но локальный прокси не запущен",
            "Включите AWG или Tor, чтобы не отправлять запросы LibreGet напрямую",
            None,
        );
    }
    picked
}

pub fn resolve_libreget_proxy_for_url(backend: &BackendState, url: &str) -> Option<String> {
    let mod_vpn = crate::backend::module_vpn::load_module_vpn_mode(&backend.userdata_dir, "libreget");
    if mod_vpn == "direct" {
        return None;
    }
    if mod_vpn == "auto" {
        let route = crate::backend::vpn_split::resolve_route_detailed(&backend.userdata_dir, url);
        if route.decision == crate::backend::vpn_split::SplitDecision::ForceDirect {
            return None;
        }
    }
    let (primary, tor) = resolve_active_proxies(&backend.userdata_dir, &backend.process_mgr, "");
    let picked = primary.or(tor);
    if picked.is_none() && mod_vpn == "vpn" {
        crate::backend::hum_audio_proxy::log_module_event(
            "LibreGet",
            "warn",
            "VPN-режим включён, но локальный прокси не запущен",
            "Включите AWG или Tor, чтобы не отправлять запросы LibreGet напрямую",
            None,
        );
    }
    picked
}

#[cfg(not(target_os = "android"))]
fn configure_hidden_cmd(cmd: &mut Command) {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

#[cfg(not(target_os = "android"))]
async fn probe_via_ytdlp(
    userdata_dir: &Path,
    bin_path: &Path,
    url: &str,
    proxy: Option<&str>,
) -> Result<LibreGetProbeResult, String> {
    let mut cmd = Command::new(bin_path);
    configure_hidden_cmd(&mut cmd);
    cmd.args(["--dump-single-json", "--flat-playlist", "--no-warnings", "--ignore-config"]);
    if let Some(px) = proxy {
        cmd.args(["--proxy", px]);
    }
    if let Some(ck) = find_cookie_file_for_url(userdata_dir, url) {
        cmd.args(["--cookies", &ck.to_string_lossy()]);
    }
    cmd.arg(url).kill_on_drop(true);

    let out = tokio::time::timeout(Duration::from_secs(35), cmd.output())
        .await
        .map_err(|_| "Таймаут анализа ссылки (yt-dlp > 35 с)".to_string())?
        .map_err(|e| format!("Не удалось запустить yt-dlp: {e}"))?;

    if !out.status.success() {
        let err_txt = String::from_utf8_lossy(&out.stderr);
        let msg = err_txt
            .lines()
            .rfind(|l| !l.trim().is_empty())
            .unwrap_or("yt-dlp не распознал ссылку")
            .trim()
            .to_string();
        return Err(msg);
    }

    parse_ytdlp_probe_json(url, &out.stdout, proxy)
}

pub(crate) fn parse_ytdlp_probe_json(
    url: &str,
    raw: &[u8],
    proxy: Option<&str>,
) -> Result<LibreGetProbeResult, String> {
    let val: Value = serde_json::from_slice(raw)
        .map_err(|e| format!("Некорректный JSON от yt-dlp: {e}"))?;

    let entries = val.get("entries").and_then(|v| v.as_array());
    let is_playlist = entries.is_some();
    let playlist_count = entries.map(|a| a.len()).unwrap_or(0);
    let first_entry = entries.and_then(|a| a.first());

    let title = val
        .get("title")
        .and_then(|v| v.as_str())
        .or_else(|| first_entry.and_then(|e| e.get("title")).and_then(|v| v.as_str()))
        .unwrap_or("Медиафайл")
        .to_string();
    let uploader = val
        .get("uploader")
        .or_else(|| val.get("channel"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let extractor = val
        .get("extractor_key")
        .or_else(|| val.get("extractor"))
        .and_then(|v| v.as_str())
        .unwrap_or("yt-dlp")
        .to_string();
    let duration_sec = val
        .get("duration")
        .and_then(|v| v.as_f64())
        .map(|f| f.max(0.0) as u64)
        .unwrap_or(0);
    let thumbnail = val
        .get("thumbnail")
        .and_then(|v| v.as_str())
        .or_else(|| {
            val.get("thumbnails")
                .and_then(|v| v.as_array())
                .and_then(|a| a.last())
                .and_then(|t| t.get("url"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or("")
        .to_string();

    let mut formats = Vec::new();
    if let Some(arr) = val.get("formats").and_then(|v| v.as_array()) {
        for f in arr {
            let fid = f.get("format_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let ext = f.get("ext").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if fid.is_empty() || ext == "mhtml" {
                continue;
            }
            let vcodec = f.get("vcodec").and_then(|v| v.as_str()).unwrap_or("none").to_string();
            let acodec = f.get("acodec").and_then(|v| v.as_str()).unwrap_or("none").to_string();
            let has_video = vcodec != "none" && !vcodec.is_empty();
            let has_audio = acodec != "none" && !acodec.is_empty();
            if !has_video && !has_audio {
                continue;
            }
            let w = f.get("width").and_then(|v| v.as_u64()).unwrap_or(0);
            let h = f.get("height").and_then(|v| v.as_u64()).unwrap_or(0);
            let resolution = if h > 0 {
                format!("{h}p ({w}x{h})")
            } else if has_video {
                f.get("resolution").and_then(|v| v.as_str()).unwrap_or("video").to_string()
            } else {
                "audio only".to_string()
            };
            let fps = f.get("fps").and_then(|v| v.as_f64());
            let filesize_bytes = f
                .get("filesize")
                .or_else(|| f.get("filesize_approx"))
                .and_then(|v| v.as_u64());
            let filesize_mb = filesize_bytes.map(|b| ((b as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0);
            let note = f.get("format_note").and_then(|v| v.as_str()).unwrap_or("").to_string();

            formats.push(LibreGetFormatOption {
                format_id: fid,
                ext,
                resolution,
                vcodec,
                acodec,
                fps,
                filesize_mb,
                note,
                has_video,
                has_audio,
            });
        }
    }
    formats.reverse();
    formats.truncate(28);

    let mut subtitles = Vec::new();
    for key in ["subtitles", "automatic_captions"] {
        if let Some(obj) = val.get(key).and_then(|v| v.as_object()) {
            for lang in obj.keys() {
                if !subtitles.contains(lang) && subtitles.len() < 16 {
                    subtitles.push(lang.clone());
                }
            }
        }
    }

    Ok(LibreGetProbeResult {
        url: url.to_string(),
        tool: "ytdlp".to_string(),
        title,
        uploader,
        extractor,
        duration_sec,
        duration_str: format_duration_hms(duration_sec),
        thumbnail,
        is_playlist,
        playlist_count,
        formats,
        subtitles,
        already_downloaded_path: None,
        proxy_used: proxy.map(ToString::to_string),
    })
}

#[cfg(not(target_os = "android"))]
async fn probe_via_gallerydl(
    userdata_dir: &Path,
    bin_path: &Path,
    url: &str,
    proxy: Option<&str>,
) -> Result<LibreGetProbeResult, String> {
    let mut cmd = Command::new(bin_path);
    configure_hidden_cmd(&mut cmd);
    cmd.args(["--dump-json", "--range", "1-5", "--no-colors"]);
    if let Some(px) = proxy {
        cmd.args(["--proxy", px]);
    }
    if let Some(ck) = find_cookie_file_for_url(userdata_dir, url) {
        cmd.args(["--cookies", &ck.to_string_lossy()]);
    }
    cmd.arg(url).kill_on_drop(true);

    let out = tokio::time::timeout(Duration::from_secs(30), cmd.output())
        .await
        .map_err(|_| "Таймаут анализа галереи (gallery-dl > 30 с)".to_string())?
        .map_err(|e| format!("Не удалось запустить gallery-dl: {e}"))?;

    if !out.status.success() {
        let err_txt = String::from_utf8_lossy(&out.stderr);
        let msg = err_txt
            .lines()
            .rfind(|l| !l.trim().is_empty())
            .unwrap_or("gallery-dl не распознал ссылку")
            .trim()
            .to_string();
        return Err(msg);
    }

    let raw = String::from_utf8_lossy(&out.stdout);
    Ok(parse_gallerydl_probe_json(url, &raw, proxy))
}

pub(crate) fn parse_gallerydl_probe_json(
    url: &str,
    raw: &str,
    proxy: Option<&str>,
) -> LibreGetProbeResult {
    let parsed: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
    let count = parsed.as_array().map(|a| a.len()).unwrap_or(1);

    let mut title = String::new();
    let mut extractor = "gallery-dl".to_string();
    let mut uploader = String::new();
    let mut thumb = String::new();

    if let Some(arr) = parsed.as_array() {
        for item in arr {
            if let Some(obj) = item.as_array().and_then(|pair| pair.get(2)).and_then(|v| v.as_object())
                .or_else(|| item.as_array().and_then(|pair| pair.get(1)).and_then(|v| v.as_object()))
                .or_else(|| item.as_object())
            {
                if title.is_empty() {
                    title = obj
                        .get("title")
                        .or_else(|| obj.get("description"))
                        .or_else(|| obj.get("filename"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .chars()
                        .take(90)
                        .collect();
                }
                if uploader.is_empty() {
                    uploader = obj
                        .get("uploader")
                        .or_else(|| obj.get("author"))
                        .or_else(|| obj.get("username"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                }
                if let Some(cat) = obj.get("category").and_then(|v| v.as_str()) {
                    extractor = cat.to_string();
                }
            }
            if thumb.is_empty() {
                if let Some(u) = item.as_array().and_then(|pair| pair.get(1)).and_then(|v| v.as_str()) {
                    if u.starts_with("http") {
                        thumb = u.to_string();
                    }
                }
            }
        }
    }

    if title.is_empty() {
        title = format!("Галерея: {}", url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_else(|| "Media".into()));
    }

    LibreGetProbeResult {
        url: url.to_string(),
        tool: "gallerydl".to_string(),
        title,
        uploader,
        extractor,
        duration_sec: 0,
        duration_str: format!("{count}+ файлов"),
        thumbnail: thumb,
        is_playlist: count > 1,
        playlist_count: count,
        formats: Vec::new(),
        subtitles: Vec::new(),
        already_downloaded_path: None,
        proxy_used: proxy.map(ToString::to_string),
    }
}

pub async fn probe_media_url(
    backend: &BackendState,
    raw_url: &str,
    preferred_tool: Option<&str>,
) -> Result<LibreGetProbeResult, String> {
    let trimmed = raw_url.trim();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err("Укажите корректный http:// или https:// URL".to_string());
    }

    let proxy = resolve_libreget_proxy_for_url(backend, trimmed);
    let dup = backend.db.libreget_has_archive(trimmed);

    #[cfg(target_os = "android")]
    {
        return crate::platform::android_tools::probe_via_android_tools(
            &backend.userdata_dir,
            trimmed,
            preferred_tool,
            proxy.as_deref(),
            dup,
        )
        .await;
    }

    #[cfg(not(target_os = "android"))]
    {
        let yt_names = if cfg!(target_os = "windows") { &["yt-dlp.exe"][..] } else { &["yt-dlp"][..] };
        let gdl_names = if cfg!(target_os = "windows") { &["gallery-dl.exe"][..] } else { &["gallery-dl"][..] };
        let yt_bin = find_binary_on_disk(&backend.userdata_dir, yt_names).map(|(p, _)| p);
        let gdl_bin = find_binary_on_disk(&backend.userdata_dir, gdl_names).map(|(p, _)| p);

        let prefer_gdl = preferred_tool == Some("gallerydl")
            || (preferred_tool != Some("ytdlp") && looks_like_gallery_url(trimmed));

        let mut res = if prefer_gdl {
            if let Some(ref gbin) = gdl_bin {
                match probe_via_gallerydl(&backend.userdata_dir, gbin, trimmed, proxy.as_deref()).await {
                    Ok(r) => r,
                    Err(g_err) => {
                        if let Some(ref ybin) = yt_bin {
                            probe_via_ytdlp(&backend.userdata_dir, ybin, trimmed, proxy.as_deref())
                                .await
                                .map_err(|_| g_err)?
                        } else {
                            return Err(g_err);
                        }
                    }
                }
            } else if let Some(ref ybin) = yt_bin {
                probe_via_ytdlp(&backend.userdata_dir, ybin, trimmed, proxy.as_deref()).await?
            } else {
                return Err("Не найдены yt-dlp и gallery-dl в UserData/Bin или папке программы".to_string());
            }
        } else if let Some(ref ybin) = yt_bin {
            match probe_via_ytdlp(&backend.userdata_dir, ybin, trimmed, proxy.as_deref()).await {
                Ok(r) => r,
                Err(y_err) => {
                    if let Some(ref gbin) = gdl_bin {
                        probe_via_gallerydl(&backend.userdata_dir, gbin, trimmed, proxy.as_deref())
                            .await
                            .map_err(|_| y_err)?
                    } else {
                        return Err(y_err);
                    }
                }
            }
        } else if let Some(ref gbin) = gdl_bin {
            probe_via_gallerydl(&backend.userdata_dir, gbin, trimmed, proxy.as_deref()).await?
        } else {
            return Err("Не найдены yt-dlp и gallery-dl. Нажмите «Установить модули».".to_string());
        };

        res.already_downloaded_path = dup;
        Ok(res)
    }
}

pub async fn install_libreget_tool(backend: &BackendState, tool_id: &str) -> Result<String, String> {
    let bin_dir = backend.userdata_dir.join("Bin");
    fs::create_dir_all(&bin_dir).map_err(|e| format!("Не удалось создать UserData/Bin: {e}"))?;

    #[cfg(target_os = "android")]
    {
        let _ = (backend, &bin_dir);
        return match tool_id {
            "ytdlp" => crate::platform::android_tools::update_ytdlp_runtime().await,
            "gallerydl" => Ok("gallery-dl встроен в Android APK (Python runtime)".to_string()),
            _ => Err(format!("Неизвестный инструмент: {tool_id}")),
        };
    }

    #[cfg(not(target_os = "android"))]
    let (url, fname, min_bytes): (String, &'static str, usize) = match tool_id {
        "ytdlp" => {
            if cfg!(target_os = "windows") {
                ("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe".to_string(), "yt-dlp.exe", 2_000_000)
            } else if cfg!(target_os = "macos") {
                ("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos".to_string(), "yt-dlp", 2_000_000)
            } else {
                ("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux".to_string(), "yt-dlp", 2_000_000)
            }
        }
        "gallerydl" => crate::backend::sidecars_update::resolve_gallerydl_download(&backend.http).await?,
        _ => return Err(format!("Неизвестный инструмент: {tool_id}")),
    };

    #[cfg(not(target_os = "android"))]
    {
        let dest = bin_dir.join(fname);
        let tmp_dest = bin_dir.join(format!("{fname}.tmp"));
        let resp = backend
            .http
            .get(&url)
            .timeout(Duration::from_secs(120))
            .send()
            .await
            .map_err(|e| format!("Ошибка загрузки {fname}: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Сервер вернул HTTP {} для {fname}", resp.status().as_u16()));
        }
    let bytes = resp.bytes().await.map_err(|e| format!("Ошибка чтения ответа: {e}"))?;
    if bytes.len() < min_bytes {
        return Err(format!("Скачанный файл {fname} слишком мал ({} байт)", bytes.len()));
    }
    fs::write(&tmp_dest, &bytes).map_err(|e| format!("Ошибка записи временного {fname}: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp_dest, fs::Permissions::from_mode(0o755));
    }
    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }
    fs::rename(&tmp_dest, &dest).map_err(|e| {
        let _ = fs::remove_file(&tmp_dest);
        format!("Ошибка установки {fname} в UserData/Bin: {e}")
    })?;
    Ok(dest.to_string_lossy().to_string())
    }
}
