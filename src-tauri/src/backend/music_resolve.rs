//! Lazy music stream resolvers & SoundCloud / YouTube Music / yt-dlp helpers for Tauri v2.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use reqwest::Client;
use serde_json::{json, Value};
use torrserver_core::percent_encode_basic;

use crate::backend::sidecars::find_binary_on_disk;

pub fn format_dur_mmss(secs: u64) -> String {
    let m = secs / 60;
    let s = secs % 60;
    format!("{m}:{s:02}")
}

pub fn make_music_row(
    id: String,
    title: &str,
    artist: &str,
    album: &str,
    format: &str,
    bitrate: u32,
    dur_secs: u64,
    source: &str,
    stream_url: &str,
    cover_url: &str,
    tint: &str,
    idx: usize,
) -> Value {
    let poster_code: String = artist
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();
    json!({
        "id": id,
        "title": title,
        "year": 2025,
        "type": "Трек",
        "raw_name": format!("{artist} - {title}"),
        "studio": source,
        "tracker": source,
        "playlist": "Музыка",
        "quality": format,
        "hdr": "—",
        "kp": Value::Null,
        "imdb": Value::Null,
        "seeds": 100,
        "leechers": 0,
        "peers": 100,
        "size_gb": 0.01,
        "downloaded_gb": 0.0,
        "speed_dl_mb": 0.0,
        "speed_ul_mb": 0.0,
        "progress": 0,
        "ratio": 0.0,
        "eta": "—",
        "status": if stream_url.is_empty() { "Найден" } else { "Готов" },
        "date_ts": Utc::now().timestamp_millis() - (idx as i64) * 1000,
        "in_lib": false,
        "watched": false,
        "resume": "—",
        "opens": 0,
        "artist": artist,
        "album": album,
        "format": format,
        "bitrate": bitrate,
        "duration": if dur_secs > 0 { format_dur_mmss(dur_secs) } else { "3:30".to_string() },
        "source": source,
        "stream_url": stream_url,
        "rgain": "—",
        "liked": false,
        "offline_state": "online",
        "poster_tint": tint,
        "poster_code": if poster_code.is_empty() { "MU".to_string() } else { poster_code },
        "poster_url": if cover_url.is_empty() { Value::Null } else { json!(cover_url) },
        "infohash": id,
        "note": "",
        "files": [],
        "description": format!("{artist} — {title} · {album} ({source})"),
    })
}

pub fn find_ytdlp_exe(userdata_dir: &Path) -> Option<PathBuf> {
    if cfg!(target_os = "android") {
        return crate::platform::android_tools::ytdlp_available()
            .then(|| userdata_dir.join("youtubedl-android"));
    }
    let names: &[&str] = if cfg!(target_os = "windows") {
        &["yt-dlp.exe"]
    } else {
        &["yt-dlp"]
    };
    find_binary_on_disk(userdata_dir, names).map(|(p, _)| p)
}

fn run_hidden_stdout(exe: &Path, args: &[&str], timeout_ms: u64) -> Option<String> {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    crate::platform::process_guard::assign_child(&child, true);
    let stdout_pipe = child.stdout.take();
    let reader = std::thread::spawn(move || -> Vec<u8> {
        use std::io::Read;
        let mut buf = Vec::new();
        if let Some(mut out) = stdout_pipe {
            let _ = out.read_to_end(&mut buf);
        }
        buf
    });
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(1500));
    let mut ok = false;
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                ok = st.success();
                break;
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(_) => {
                let _ = child.kill();
                break;
            }
        }
    }
    if !ok {
        return None;
    }
    let raw = reader.join().ok()?;
    let s = String::from_utf8_lossy(&raw).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

pub async fn ytdlp_search(exe: &Path, query: &str, limit: usize) -> Vec<Value> {
    if cfg!(target_os = "android") {
        let ud = exe.parent().map(Path::to_path_buf).unwrap_or_default();
        let list = crate::platform::android_tools::search_via_android_ytdlp(&ud, query, Some("youtube"), limit, None)
            .await
            .unwrap_or_default();
        return list
            .into_iter()
            .filter(|it| it.duration_sec <= 900)
            .enumerate()
            .map(|(i, it)| {
                make_music_row(
                    format!("ytm-{}", it.id),
                    &it.title,
                    &it.uploader,
                    "YouTube (yt-dlp)",
                    "M4A",
                    128,
                    it.duration_sec,
                    "yt-dlp",
                    &format!("ytm://{}", it.id),
                    &it.thumbnail,
                    "248, 113, 113",
                    i,
                )
            })
            .collect();
    }
    let bin = exe.to_path_buf();
    let arg = format!("ytsearch{}:{}", limit.clamp(1, 10), query.trim());
    tokio::task::spawn_blocking(move || {
        let args = [
            "--no-warnings",
            "--no-playlist",
            "--ignore-errors",
            "--socket-timeout",
            "6",
            "--extractor-retries",
            "1",
            "--flat-playlist",
            "--dump-json",
            arg.as_str(),
        ];
        let Some(out) = run_hidden_stdout(&bin, &args, 14_000) else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        for (i, line) in out.lines().enumerate() {
            let Ok(v) = serde_json::from_str::<Value>(line) else { continue; };
            let vid = v.get("id").and_then(Value::as_str).unwrap_or("").trim();
            let title = v.get("title").and_then(Value::as_str).unwrap_or("").trim();
            if vid.is_empty() || title.is_empty() { continue; }
            let artist = v
                .get("artist")
                .or_else(|| v.get("uploader"))
                .or_else(|| v.get("channel"))
                .and_then(Value::as_str)
                .unwrap_or("YouTube")
                .trim();
            let dur = v.get("duration").and_then(Value::as_f64).unwrap_or(0.0) as u64;
            if dur > 900 { continue; }
            rows.push(make_music_row(
                format!("ytm-{vid}"),
                title,
                artist,
                "YouTube (yt-dlp)",
                "M4A",
                128,
                dur,
                "yt-dlp",
                &format!("ytm://{vid}"),
                &format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg"),
                "248, 113, 113",
                i,
            ));
        }
        rows
    })
    .await
    .unwrap_or_default()
}

pub async fn ytdlp_resolve_url(exe: &Path, page_url: &str) -> Option<String> {
    if cfg!(target_os = "android") {
        let url = page_url.to_string();
        return tokio::task::spawn_blocking(move || {
            crate::platform::android_tools::resolve_ytdlp_audio_stream_url_sync(&url, None, None)
                .ok()
                .map(|(u, _)| u)
        })
        .await
        .ok()
        .flatten();
    }
    let bin = exe.to_path_buf();
    let url = page_url.to_string();
    tokio::task::spawn_blocking(move || {
        let args = [
            "--no-warnings",
            "--no-playlist",
            "--socket-timeout",
            "6",
            "--extractor-retries",
            "1",
            "-f",
            "bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]/bestaudio",
            "--get-url",
            url.as_str(),
        ];
        let out = run_hidden_stdout(&bin, &args, 14_000)?;
        let line = out.lines().next()?.trim();
        if line.starts_with("http://") || line.starts_with("https://") {
            Some(line.to_string())
        } else {
            None
        }
    })
    .await
    .ok()
    .flatten()
}

fn sc_cid_cache() -> &'static RwLock<Option<(String, Instant)>> {
    static CACHE: OnceLock<RwLock<Option<(String, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(None))
}

fn extract_sc_client_id_from_js(js: &str) -> Option<String> {
    for needle in [
        "\"client_id\":\"",
        "\"client_id\": \"",
        "client_id:\"",
        "client_id: \"",
        "client_id=\"",
        "client_id:'",
        "client_id: '",
    ] {
        let mut rest = js;
        while let Some(idx) = rest.find(needle) {
            let after = &rest[idx + needle.len()..];
            let q = needle.chars().last().unwrap_or('"');
            if let Some(end) = after.find(q) {
                let cand = after[..end].trim();
                if (20..=48).contains(&cand.len())
                    && cand.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                {
                    return Some(cand.to_string());
                }
            }
            let mut step = 1.min(after.len());
            while step < after.len() && !after.is_char_boundary(step) {
                step += 1;
            }
            rest = &after[step..];
        }
    }
    None
}

async fn soundcloud_client_id(http: &Client) -> Option<String> {
    if let Ok(g) = sc_cid_cache().read() {
        if let Some((ref id, ts)) = *g {
            if ts.elapsed() < Duration::from_secs(3600) {
                return Some(id.clone());
            }
        }
    }
    let mut html = String::new();
    for page in ["https://soundcloud.com/discover", "https://soundcloud.com"] {
        let Ok(resp) = http
            .get(page)
            .header("User-Agent", crate::backend::metadata_match::BROWSER_UA)
            .timeout(Duration::from_secs(6))
            .send()
            .await
        else {
            continue;
        };
        if resp.status().is_success() {
            if let Ok(body) = resp.text().await {
                if !body.is_empty() {
                    html = body;
                    break;
                }
            }
        }
    }
    if html.is_empty() {
        return None;
    }
    if let Some(direct) = extract_sc_client_id_from_js(&html) {
        if let Ok(mut g) = sc_cid_cache().write() {
            *g = Some((direct.clone(), Instant::now()));
        }
        return Some(direct);
    }
    let mut urls = Vec::new();
    let mut rest = html.as_str();
    while let Some(pos) = rest.find("https://a-v2.sndcdn.com/assets/") {
        let sub = &rest[pos..];
        let mut fallback_end = sub.len().min(220);
        while fallback_end > 0 && !sub.is_char_boundary(fallback_end) {
            fallback_end -= 1;
        }
        let end = sub.find('"').or_else(|| sub.find('\'')).unwrap_or(fallback_end);
        let cand = sub[..end].split('?').next().unwrap_or(&sub[..end]);
        if cand.ends_with(".js") && !urls.iter().any(|u| u == cand) {
            urls.push(cand.to_string());
        }
        let mut next_off = end.max(1).min(sub.len());
        while next_off < sub.len() && !sub.is_char_boundary(next_off) {
            next_off += 1;
        }
        rest = &sub[next_off..];
    }
    for js_url in urls.into_iter().rev().take(10) {
        let Ok(resp) = http
            .get(&js_url)
            .header("User-Agent", crate::backend::metadata_match::BROWSER_UA)
            .timeout(Duration::from_secs(5))
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(js) = resp.text().await else { continue; };
        if let Some(cand) = extract_sc_client_id_from_js(&js) {
            if let Ok(mut g) = sc_cid_cache().write() {
                *g = Some((cand.clone(), Instant::now()));
            }
            return Some(cand);
        }
    }
    None
}

pub async fn search_soundcloud(http: &Client, query: &str, limit: usize) -> Result<Vec<Value>, String> {
    let cid = soundcloud_client_id(http).await.ok_or_else(|| "SoundCloud client_id не найден".to_string())?;
    let url = format!(
        "https://api-v2.soundcloud.com/search/tracks?q={}&client_id={cid}&limit={}&offset=0",
        percent_encode_basic(query),
        limit.clamp(1, 20)
    );
    let resp = http.get(&url).timeout(Duration::from_secs(8)).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("SoundCloud HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let Some(coll) = val.get("collection").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut rows = Vec::new();
    for (i, item) in coll.iter().take(limit).enumerate() {
        let Some(title) = item.get("title").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) else { continue; };
        let id = item.get("id").and_then(Value::as_u64).unwrap_or(i as u64);
        let artist = item.get("user").and_then(|u| u.get("username")).and_then(Value::as_str).unwrap_or("SoundCloud").trim();
        let dur = item.get("duration").and_then(Value::as_u64).unwrap_or(0) / 1000;
        let cover = item.get("artwork_url").and_then(Value::as_str).map(|s| s.replace("-large", "-t300x300")).unwrap_or_default();
        let prog_url = item
            .get("media")
            .and_then(|m| m.get("transcodings"))
            .and_then(Value::as_array)
            .and_then(|arr| {
                arr.iter().find(|t| {
                    t.get("format")
                        .and_then(|f| f.get("protocol"))
                        .and_then(Value::as_str)
                        == Some("progressive")
                })
            })
            .and_then(|t| t.get("url"))
            .and_then(Value::as_str);
        let Some(trans_url) = prog_url else { continue; };
        rows.push(make_music_row(
            format!("sc-{id}"),
            title,
            artist,
            "SoundCloud",
            "MP3",
            128,
            dur,
            "SoundCloud",
            &format!("sc-resolve://{trans_url}"),
            &cover,
            "251, 146, 60",
            i,
        ));
    }
    Ok(rows)
}

pub async fn search_youtube_music(http: &Client, query: &str, limit: usize) -> Result<Vec<Value>, String> {
    let body = json!({
        "context": { "client": { "clientName": "WEB_REMIX", "clientVersion": "1.20250317.01.00", "hl": "ru", "gl": "RU" } },
        "query": query,
        "params": "EgWKAQIIAWoMEAMQBBAJEAoQBRAV"
    });
    let resp = http
        .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header("Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .json(&body)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("YouTube Music HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    collect_ytm_rows(&val, &mut rows, limit);
    Ok(rows)
}

fn collect_ytm_rows(node: &Value, out: &mut Vec<Value>, limit: usize) {
    if out.len() >= limit { return; }
    match node {
        Value::Object(map) => {
            if let Some(r) = map.get("musicResponsiveListItemRenderer") {
                if let Some(vid) = r.pointer("/playlistItemData/videoId").and_then(Value::as_str) {
                    let title = r.pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/text").and_then(Value::as_str).unwrap_or("").trim();
                    let artist = r.pointer("/flexColumns/1/musicResponsiveListItemFlexColumnRenderer/text/runs/0/text").and_then(Value::as_str).unwrap_or("YouTube Music").trim();
                    if !vid.is_empty() && !title.is_empty() {
                        out.push(make_music_row(
                            format!("ytm-{vid}"),
                            title,
                            artist,
                            "YouTube Music",
                            "M4A",
                            128,
                            0,
                            "YouTube Music",
                            &format!("ytm://{vid}"),
                            &format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg"),
                            "248, 113, 113",
                            out.len(),
                        ));
                    }
                }
            }
            for v in map.values() {
                if out.len() >= limit { break; }
                collect_ytm_rows(v, out, limit);
            }
        }
        Value::Array(arr) => {
            for v in arr {
                if out.len() >= limit { break; }
                collect_ytm_rows(v, out, limit);
            }
        }
        _ => {}
    }
}

pub async fn resolve_music_stream_url(
    http: &Client,
    userdata_dir: &Path,
    process_mgr: &crate::backend::process_mgr::ProcessManager,
    raw: &str,
) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return crate::backend::music_stream_proxy::proxy_verified_http_stream(
            http,
            userdata_dir,
            process_mgr,
            trimmed,
        )
        .await;
    }
    if let Some(vid) = trimmed.strip_prefix("ytm://") {
        if let Ok(resolved) =
            crate::backend::hum_ytm::hum_resolve_stream(userdata_dir, process_mgr, http, vid).await
        {
            return Ok(resolved.url);
        }
        let exe = find_ytdlp_exe(userdata_dir)
            .ok_or_else(|| "Для потоков YouTube Music требуется yt-dlp или доступ к YouTube".to_string())?;
        let page = format!("https://music.youtube.com/watch?v={vid}");
        let direct = ytdlp_resolve_url(&exe, &page)
            .await
            .ok_or_else(|| "Не удалось получить ссылку на аудиопоток YouTube Music".to_string())?;
        return crate::backend::music_stream_proxy::proxy_verified_http_stream(
            http,
            userdata_dir,
            process_mgr,
            &direct,
        )
        .await;
    }
    if let Some(trans_url) = trimmed.strip_prefix("sc-resolve://") {
        let (clients, _) =
            crate::backend::hum_ytm::resolve_module_clients(userdata_dir, process_mgr, http, "music", "https://soundcloud.com");
        let mut resolved_sc: Option<String> = None;
        for (_, client, _) in clients {
            let Some(cid) = soundcloud_client_id(&client).await else { continue; };
            let sep = if trans_url.contains('?') { '&' } else { '?' };
            let Ok(resp) = client
                .get(format!("{trans_url}{sep}client_id={cid}"))
                .timeout(Duration::from_secs(7))
                .send()
                .await
            else {
                continue;
            };
            if let Ok(val) = resp.json::<Value>().await {
                if let Some(u) = val.get("url").and_then(Value::as_str) {
                    if u.starts_with("http") {
                        resolved_sc = Some(u.to_string());
                        break;
                    }
                }
            }
        }
        let direct = resolved_sc.ok_or_else(|| "SoundCloud: поток не найден".to_string())?;
        return crate::backend::music_stream_proxy::proxy_verified_http_stream(
            http,
            userdata_dir,
            process_mgr,
            &direct,
        )
        .await;
    }
    if let Some(ident) = trimmed.strip_prefix("archive-resolve://") {
        let meta_url = format!("https://archive.org/metadata/{}", percent_encode_basic(ident));
        let resp = http.get(&meta_url).timeout(Duration::from_secs(8)).send().await.map_err(|e| e.to_string())?;
        let val: Value = resp.json().await.map_err(|e| e.to_string())?;
        let files = val.get("files").and_then(Value::as_array).ok_or_else(|| "Archive: нет файлов".to_string())?;
        for ext in ["mp3", "m4a", "ogg", "flac"] {
            for f in files {
                let Some(name) = f.get("name").and_then(Value::as_str) else { continue; };
                if name.to_ascii_lowercase().ends_with(&format!(".{ext}")) {
                    let enc = name.split('/').map(percent_encode_basic).collect::<Vec<_>>().join("/");
                    let direct = format!("https://archive.org/download/{}/{enc}", percent_encode_basic(ident));
                    return crate::backend::music_stream_proxy::proxy_verified_http_stream(
                        http,
                        userdata_dir,
                        process_mgr,
                        &direct,
                    )
                    .await;
                }
            }
        }
        return Err("Archive: аудиофайлы не найдены".to_string());
    }
    Err("Неподдерживаемая ссылка аудиопотока".to_string())
}
