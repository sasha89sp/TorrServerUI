//! Verified InnerTube / yt-dlp audio stream resolver routed through `hum_audio_proxy`.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use reqwest::Client;
use serde_json::{json, Value};

use crate::backend::hum_audio_proxy::{probe_audio_stream, register_proxied_audio};
use crate::backend::hum_types::HumStreamResult;
use crate::backend::hum_ytm::resolve_hum_clients;
use crate::backend::music_resolve::find_ytdlp_exe;
use crate::backend::process_mgr::ProcessManager;

const YTDLP_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

fn extract_player_duration(val: &Value) -> u64 {
    if let Some(ls) = val.get("videoDetails").and_then(|v| v.get("lengthSeconds")) {
        if let Some(n) = ls.as_u64() {
            return n;
        }
        if let Some(s) = ls.as_str() {
            if let Ok(n) = s.trim().parse::<u64>() {
                return n;
            }
        }
    }
    0
}

async fn resolve_via_innertube_player(
    clients: &[(String, Client, Option<String>)],
    video_id: &str,
) -> Option<HumStreamResult> {
    let profiles = [
        ("ANDROID_VR", "1.60.19", "com.google.android.apps.youtube.vr.oculus/1.60.19 (Linux; U; Android 12L; Quest 3 Build/SQ3A.220605.009.A1)"),
        ("TVHTML5_SIMPLY_EMBEDDED_PLAYER", "2.0", "Mozilla/5.0 (SMART-TV; Linux; Tizen 6.0) AppleWebKit/537.36 (KHTML, like Gecko) SamsungBrowser/4.0 Chrome/76.0.3809.109 TV Safari/537.36"),
        ("IOS", "20.03.02", "com.google.ios.youtube/20.03.02 (iPhone16,2; U; CPU iOS 18_2 like Mac OS X;)"),
    ];
    let url = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
    for (cname, cver, ua) in profiles {
        let mut client_obj = json!({
            "clientName": cname,
            "clientVersion": cver,
            "hl": "ru",
            "gl": "RU"
        });
        if cname == "TVHTML5_SIMPLY_EMBEDDED_PLAYER" {
            if let Some(m) = client_obj.as_object_mut() {
                m.insert("thirdParty".to_string(), json!({ "embedUrl": "https://www.youtube.com/" }));
            }
        }
        let body = json!({
            "context": { "client": client_obj },
            "videoId": video_id,
            "contentCheckOk": true,
            "racyCheckOk": true
        });
        for (proxy_label, client, _) in clients {
            let Ok(resp) = client
                .post(url)
                .header("User-Agent", ua)
                .json(&body)
                .timeout(Duration::from_secs(10))
                .send()
                .await
            else { continue; };
            if !resp.status().is_success() {
                continue;
            }
            let Ok(val) = resp.json::<Value>().await else { continue; };
            let player_dur = extract_player_duration(&val);
            let Some(formats) = val
                .get("streamingData")
                .and_then(|s| s.get("adaptiveFormats"))
                .and_then(Value::as_array)
            else { continue; };

            let mut candidates: Vec<(u32, String, String, u64)> = Vec::new();
            for f in formats {
                let mime = f.get("mimeType").and_then(Value::as_str).unwrap_or("");
                if !mime.starts_with("audio/") {
                    continue;
                }
                let Some(surl) = f.get("url").and_then(Value::as_str).filter(|u| u.starts_with("http")) else {
                    continue;
                };
                let br = f.get("bitrate").and_then(Value::as_u64).unwrap_or(128_000) as u32;
                let dur_ms = f
                    .get("approxDurationMs")
                    .and_then(Value::as_str)
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                let score = br + if mime.contains("mp4") { 40_000 } else { 0 };
                let clean_mime = mime.split(';').next().unwrap_or("audio/mp4").to_string();
                candidates.push((score, surl.to_string(), clean_mime, player_dur.max(dur_ms / 1000)));
            }
            candidates.sort_by(|a, b| b.0.cmp(&a.0));

            for (score, surl, mime, dur_sec) in candidates.into_iter().take(2) {
                let Some(probed_mime) = probe_audio_stream(client, &surl, ua, None).await else {
                    continue;
                };
                let final_mime = if probed_mime.starts_with("audio/") { probed_mime } else { mime };
                let Ok(local_url) = register_proxied_audio(
                    surl,
                    ua.to_string(),
                    None,
                    final_mime.clone(),
                    client.clone(),
                )
                .await
                else { continue; };
                return Some(HumStreamResult {
                    video_id: video_id.to_string(),
                    url: local_url,
                    mime_type: final_mime,
                    bitrate: (score.saturating_sub(if score > 40_000 { 40_000 } else { 0 }) / 1000).max(64),
                    duration_sec: dur_sec,
                    client_used: cname.to_string(),
                    proxy_used: proxy_label.clone(),
                });
            }
        }
    }
    None
}

fn run_ytdlp_stream_sync(bin: &Path, page_url: &str, proxy: Option<&str>) -> Option<(String, u64)> {
    let mut cmd = Command::new(bin);
    cmd.args([
        "--no-warnings",
        "--no-playlist",
        "--force-ipv4",
        "--socket-timeout",
        "8",
        "--user-agent",
        YTDLP_UA,
        "-f",
        "bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]/bestaudio",
        "--print",
        "%(duration)s\t%(url)s",
    ]);
    if let Some(p) = proxy {
        cmd.args(["--proxy", p]);
    }
    cmd.arg(page_url);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    crate::platform::process_guard::assign_child(&child, true);
    let out_pipe = child.stdout.take();
    let reader = std::thread::spawn(move || -> String {
        use std::io::Read;
        let mut buf = Vec::new();
        if let Some(mut o) = out_pipe {
            let _ = o.read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).to_string()
    });
    let deadline = Instant::now() + Duration::from_secs(16);
    loop {
        match child.try_wait() {
            Ok(Some(st)) if st.success() => break,
            Ok(Some(_)) => return None,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(45)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let txt = reader.join().ok()?;
    for line in txt.lines().map(str::trim) {
        if let Some((dur_raw, url_raw)) = line.split_once('\t') {
            let u = url_raw.trim();
            if u.starts_with("http://") || u.starts_with("https://") {
                let dur = dur_raw.trim().parse::<f64>().unwrap_or(0.0).max(0.0) as u64;
                return Some((u.to_string(), dur));
            }
        }
        if line.starts_with("http://") || line.starts_with("https://") {
            return Some((line.to_string(), 0));
        }
    }
    None
}

pub async fn hum_resolve_stream(
    userdata_dir: &Path,
    process_mgr: &ProcessManager,
    fallback_http: &Client,
    video_id: &str,
) -> Result<HumStreamResult, String> {
    let vid = video_id.trim();
    if vid.is_empty() {
        return Err("Пустой video_id".to_string());
    }
    let (clients, _) = resolve_hum_clients(userdata_dir, process_mgr, fallback_http);
    if let Some(stream) = resolve_via_innertube_player(&clients, vid).await {
        return Ok(stream);
    }
    if let Some(ytdlp) = find_ytdlp_exe(userdata_dir) {
        let page_url = format!("https://music.youtube.com/watch?v={vid}");
        for (label, client, proxy_opt) in clients {
            let bin = ytdlp.clone();
            let pu = page_url.clone();
            let p_str = proxy_opt.clone();
            if let Ok(Some((resolved, dur_sec))) = tokio::task::spawn_blocking(move || {
                run_ytdlp_stream_sync(&bin, &pu, p_str.as_deref())
            })
            .await
            {
                let mime = probe_audio_stream(&client, &resolved, YTDLP_UA, Some("https://music.youtube.com/"))
                    .await
                    .unwrap_or_else(|| "audio/mp4".to_string());
                if let Ok(local_url) = register_proxied_audio(
                    resolved,
                    YTDLP_UA.to_string(),
                    Some("https://music.youtube.com/".to_string()),
                    mime.clone(),
                    client,
                )
                .await
                {
                    return Ok(HumStreamResult {
                        video_id: vid.to_string(),
                        url: local_url,
                        mime_type: mime,
                        bitrate: 160,
                        duration_sec: dur_sec,
                        client_used: "yt-dlp".to_string(),
                        proxy_used: label,
                    });
                }
            }
        }
    }
    Err("Не удалось получить рабочий аудиопоток трека (включите AWG/Tor или установите yt-dlp.exe)".to_string())
}
