//! Built-in media search engine via `yt-dlp` (`ytsearch`, `scsearch`) for LibreGet.

#[cfg(not(target_os = "android"))]
use std::process::Stdio;
#[cfg(not(target_os = "android"))]
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
#[cfg(not(target_os = "android"))]
use tokio::process::Command;

use crate::backend::libreget_probe::{format_duration_hms, resolve_libreget_proxy};
#[cfg(not(target_os = "android"))]
use crate::backend::libreget_types::find_cookie_file_for_url;
#[cfg(not(target_os = "android"))]
use crate::backend::sidecars::find_binary_on_disk;
use crate::backend::BackendState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibreGetSearchResult {
    pub id: String,
    pub title: String,
    pub uploader: String,
    pub url: String,
    pub duration_sec: u64,
    pub duration_str: String,
    pub thumbnail: String,
    pub view_count: u64,
    pub provider: String,
}

pub async fn search_media_via_ytdlp(
    backend: &BackendState,
    query: &str,
    provider: Option<&str>,
    limit: usize,
) -> Result<Vec<LibreGetSearchResult>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }

    #[cfg(target_os = "android")]
    {
        let proxy = resolve_libreget_proxy(backend);
        return crate::platform::android_tools::search_via_android_ytdlp(
            &backend.userdata_dir,
            q,
            provider,
            limit,
            proxy.as_deref(),
        )
        .await;
    }

    #[cfg(not(target_os = "android"))]
    {
        let yt_names = if cfg!(target_os = "windows") {
            &["yt-dlp.exe"][..]
        } else {
            &["yt-dlp"][..]
        };

        let (yt_bin, _) = find_binary_on_disk(&backend.userdata_dir, yt_names)
            .ok_or_else(|| "Для встроенного поиска по названию требуется модуль yt-dlp. Нажмите «Установить yt-dlp».".to_string())?;

        let lim = limit.clamp(1, 50);
        let prov = provider.unwrap_or("auto").to_ascii_lowercase();

        let (search_arg, provider_label) = match prov.as_str() {
            "soundcloud" | "sc" => (format!("scsearch{lim}:{q}"), "SoundCloud"),
            _ => (format!("ytsearch{lim}:{q}"), "YouTube"),
        };

        let proxy = resolve_libreget_proxy(backend);
        let cookie_file = find_cookie_file_for_url(&backend.userdata_dir, "https://www.youtube.com");

        let mut cmd = Command::new(&yt_bin);
        cmd.arg("--dump-single-json")
            .arg("--flat-playlist")
            .arg("--no-warnings")
            .arg("--ignore-errors")
            .arg("--skip-download")
            .arg("--socket-timeout")
            .arg("15");

        if let Some(ref p) = proxy {
            cmd.arg("--proxy").arg(p);
        }
        if let Some(ref c) = cookie_file {
            cmd.arg("--cookies").arg(c);
        }

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        cmd.arg(&search_arg);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);

        let child = cmd
            .spawn()
            .map_err(|e| format!("Не удалось запустить yt-dlp для поиска: {e}"))?;

        let output = tokio::time::timeout(Duration::from_secs(35), child.wait_with_output())
            .await
            .map_err(|_| "Превышено время ожидания поиска (35 с)".to_string())?
            .map_err(|e| format!("Ошибка выполнения поиска yt-dlp: {e}"))?;

        let stdout_str = String::from_utf8_lossy(&output.stdout);
        if stdout_str.trim().is_empty() {
            let stderr_str = String::from_utf8_lossy(&output.stderr);
            let err_first = stderr_str.lines().next().unwrap_or("Пустой ответ от поисковика");
            return Err(format!("Поиск не вернул результатов: {err_first}"));
        }

        parse_ytdlp_search_output(&stdout_str, provider_label)
    }
}

pub(crate) fn parse_ytdlp_search_output(
    stdout_str: &str,
    provider_label: &str,
) -> Result<Vec<LibreGetSearchResult>, String> {
    let parsed: Value = serde_json::from_str(stdout_str)
        .map_err(|e| format!("Ошибка разбора JSON результатов поиска: {e}"))?;

    let mut results = Vec::new();

    if let Some(entries) = parsed.get("entries").and_then(|v| v.as_array()) {
        for entry in entries {
            if let Some(item) = parse_single_search_entry(entry, provider_label) {
                results.push(item);
            }
        }
    } else if let Some(item) = parse_single_search_entry(&parsed, provider_label) {
        results.push(item);
    }

    Ok(results)
}

fn parse_single_search_entry(entry: &Value, default_provider: &str) -> Option<LibreGetSearchResult> {
    let title = entry.get("title")?.as_str()?.trim();
    if title.is_empty() {
        return None;
    }

    let id = entry
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();

    let uploader = entry
        .get("uploader")
        .or_else(|| entry.get("channel"))
        .or_else(|| entry.get("artist"))
        .or_else(|| entry.get("creator"))
        .and_then(|v| v.as_str())
        .unwrap_or("Неизвестный автор")
        .trim()
        .to_string();

    let url = if let Some(u) = entry.get("url").and_then(|v| v.as_str()) {
        if u.starts_with("http://") || u.starts_with("https://") {
            u.to_string()
        } else if default_provider == "YouTube" && !id.is_empty() {
            format!("https://www.youtube.com/watch?v={id}")
        } else {
            u.to_string()
        }
    } else if let Some(w) = entry.get("webpage_url").and_then(|v| v.as_str()) {
        w.to_string()
    } else if default_provider == "YouTube" && !id.is_empty() {
        format!("https://www.youtube.com/watch?v={id}")
    } else {
        return None;
    };

    let duration_sec = entry
        .get("duration")
        .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|n| n as f64)))
        .map(|d| d.max(0.0) as u64)
        .unwrap_or(0);

    let duration_str = format_duration_hms(duration_sec);

    let thumbnail = if let Some(t) = entry.get("thumbnail").and_then(|v| v.as_str()) {
        t.to_string()
    } else if let Some(thumbs) = entry.get("thumbnails").and_then(|v| v.as_array()) {
        thumbs
            .last()
            .and_then(|t| t.get("url").and_then(|v| v.as_str()))
            .unwrap_or("")
            .to_string()
    } else if default_provider == "YouTube" && !id.is_empty() {
        format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")
    } else {
        String::new()
    };

    let view_count = entry
        .get("view_count")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    Some(LibreGetSearchResult {
        id,
        title: title.to_string(),
        uploader,
        url,
        duration_sec,
        duration_str,
        thumbnail,
        view_count,
        provider: default_provider.to_string(),
    })
}
