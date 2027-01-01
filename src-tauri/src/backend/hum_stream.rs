//! Verified InnerTube / yt-dlp audio stream resolver routed through `hum_audio_proxy`.
//! Filters out codecs WebView2 cannot decode (`ac-3`, `ec-3`, `alac`, `flac`), prefers AAC-LC
//! (`mp4a.40.2`) and Opus (`audio/webm`), and annotates the selected codec & itag for Monitor logs.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use reqwest::Client;
use serde_json::{json, Value};

use crate::backend::hum_audio_proxy::{probe_audio_stream_detailed, register_proxied_audio};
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

fn extract_codec(mime_raw: &str) -> String {
    let low = mime_raw.to_ascii_lowercase();
    if let Some(pos) = low.find("codecs=") {
        let rest = &mime_raw[pos + 7..];
        return rest.trim_matches('"').split('"').next().unwrap_or("").trim().to_string();
    }
    String::new()
}

/// Returns preference bonus for HTML5/WebView2 compatibility, or `None` if codec is unsupported.
fn webview_audio_score(mime_raw: &str, bitrate: u32) -> Option<(u32, String)> {
    let low = mime_raw.to_ascii_lowercase();
    if !low.starts_with("audio/") {
        return None;
    }
    let codec = extract_codec(mime_raw);
    let clow = codec.to_ascii_lowercase();
    if clow.contains("ac-3") || clow.contains("ec-3") || clow.contains("alac") || clow.contains("flac") || clow.contains("dtsc") {
        return None;
    }
    let compat_bonus = if low.contains("webm") && clow.contains("opus") {
        // Opus/WebM plays reliably across Chromium/WebView2 on Windows even without proprietary AAC codecs.
        65_000
    } else if low.contains("mp4") && clow.contains("mp4a.40.2") {
        55_000
    } else if low.contains("mp4") && clow.contains("mp4a") {
        35_000
    } else if low.contains("webm") {
        25_000
    } else if low.contains("mpeg") {
        20_000
    } else {
        10_000
    };
    Some((bitrate.saturating_add(compat_bonus), if codec.is_empty() { "unknown".to_string() } else { codec }))
}

struct AudioCandidate {
    score: u32,
    bitrate_kbps: u32,
    url: String,
    clean_mime: String,
    codec: String,
    itag: u64,
    dur_sec: u64,
}

async fn resolve_via_innertube_player(
    clients: &[(String, Client, Option<String>)],
    video_id: &str,
) -> (Option<HumStreamResult>, Option<HumStreamResult>, Vec<String>) {
    let profiles = [
        ("ANDROID_VR", "1.60.19", "com.google.android.apps.youtube.vr.oculus/1.60.19 (Linux; U; Android 12L; Quest 3 Build/SQ3A.220605.009.A1)"),
        ("TVHTML5_SIMPLY_EMBEDDED_PLAYER", "2.0", "Mozilla/5.0 (SMART-TV; Linux; Tizen 6.0) AppleWebKit/537.36 (KHTML, like Gecko) SamsungBrowser/4.0 Chrome/76.0.3809.109 TV Safari/537.36"),
        ("IOS", "20.03.02", "com.google.ios.youtube/20.03.02 (iPhone16,2; U; CPU iOS 18_2 like Mac OS X;)"),
    ];
    let url = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
    let mut notes = Vec::new();
    let mut ios_fallback: Option<HumStreamResult> = None;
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
            let resp = match client
                .post(url)
                .header("User-Agent", ua)
                .json(&body)
                .timeout(Duration::from_secs(10))
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    if notes.len() < 8 { notes.push(format!("{cname}/{proxy_label}: {e}")); }
                    continue;
                }
            };
            if !resp.status().is_success() {
                if notes.len() < 8 { notes.push(format!("{cname}/{proxy_label}: HTTP {}", resp.status().as_u16())); }
                continue;
            }
            let Ok(val) = resp.json::<Value>().await else { continue; };
            let player_dur = extract_player_duration(&val);
            let Some(formats) = val
                .get("streamingData")
                .and_then(|s| s.get("adaptiveFormats"))
                .and_then(Value::as_array)
            else {
                if notes.len() < 8 { notes.push(format!("{cname}/{proxy_label}: no adaptiveFormats")); }
                continue;
            };

            let mut candidates: Vec<AudioCandidate> = Vec::new();
            for f in formats {
                let mime = f.get("mimeType").and_then(Value::as_str).unwrap_or("");
                let br = f.get("bitrate").and_then(Value::as_u64).unwrap_or(128_000) as u32;
                let Some((score, codec)) = webview_audio_score(mime, br) else { continue; };
                let Some(surl) = f.get("url").and_then(Value::as_str).filter(|u| u.starts_with("http")) else { continue; };
                let itag = f.get("itag").and_then(Value::as_u64).unwrap_or(0);
                let dur_ms = f
                    .get("approxDurationMs")
                    .and_then(Value::as_str)
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                let clean_mime = mime.split(';').next().unwrap_or("audio/mp4").trim().to_string();
                candidates.push(AudioCandidate {
                    score,
                    bitrate_kbps: (br / 1000).max(48),
                    url: surl.to_string(),
                    clean_mime,
                    codec,
                    itag,
                    dur_sec: player_dur.max(dur_ms / 1000),
                });
            }
            candidates.sort_by(|a, b| b.score.cmp(&a.score));

            for cand in candidates.into_iter().take(5) {
                let probed_mime = match probe_audio_stream_detailed(client, &cand.url, ua, None).await {
                    Ok(m) => m,
                    Err(err) => {
                        if notes.len() < 8 {
                            notes.push(format!("{cname}/it{}/{}: {err}", cand.itag, cand.codec));
                        }
                        continue;
                    }
                };
                if let Err(err1m) = probe_googlevideo_past_1mib(client, &cand.url, ua, cand.dur_sec).await {
                    if notes.len() < 8 {
                        notes.push(format!("{cname}/it{}/{}: {err1m}", cand.itag, cand.codec));
                    }
                    // On tracks > 50s, YouTube throttles desktop c=IOS at ~1 MiB and <audio> aborts mid-playback.
                    if err1m == "IOS_1MiB_throttled" && cand.dur_sec > 0 && cand.dur_sec <= 50 && ios_fallback.is_none() {
                        let final_mime = if probed_mime.starts_with("audio/") { probed_mime.clone() } else { cand.clean_mime.clone() };
                        if let Ok(local_url) = register_proxied_audio(
                            cand.url.clone(),
                            ua.to_string(),
                            None,
                            final_mime.clone(),
                            client.clone(),
                        ).await {
                            ios_fallback = Some(HumStreamResult {
                                video_id: video_id.to_string(),
                                url: local_url,
                                mime_type: final_mime,
                                bitrate: cand.bitrate_kbps,
                                duration_sec: cand.dur_sec,
                                client_used: format!("{cname}/{}/it{}", cand.codec, cand.itag),
                                proxy_used: proxy_label.clone(),
                            });
                        }
                    }
                    continue;
                }
                let final_mime = if probed_mime.starts_with("audio/") { probed_mime } else { cand.clean_mime };
                let Ok(local_url) = register_proxied_audio(
                    cand.url,
                    ua.to_string(),
                    None,
                    final_mime.clone(),
                    client.clone(),
                )
                .await
                else { continue; };
                return (
                    Some(HumStreamResult {
                        video_id: video_id.to_string(),
                        url: local_url,
                        mime_type: final_mime,
                        bitrate: cand.bitrate_kbps,
                        duration_sec: cand.dur_sec,
                        client_used: format!("{cname}/{}/it{}", cand.codec, cand.itag),
                        proxy_used: proxy_label.clone(),
                    }),
                    None,
                    notes,
                );
            }
        }
    }
    (None, ios_fallback, notes)
}

async fn probe_googlevideo_past_1mib(
    client: &Client,
    url: &str,
    ua: &str,
    dur_sec: u64,
) -> Result<(), String> {
    if !crate::backend::hum_audio_chunk::is_googlevideo_url(url) {
        return Ok(());
    }
    let low = url.to_lowercase();
    // Desktop requests with c=IOS are throttled/aborted at byte 1,048,576 with HTTP 403 on Google CDN
    if low.contains("c=ios") || low.contains("client=ios") {
        return Err("IOS_1MiB_throttled".to_string());
    }
    let clen = crate::backend::hum_audio_chunk::extract_clen_from_url(url).unwrap_or(0);
    if clen > 0 && clen <= 1_100_000 {
        return Ok(());
    }
    if clen == 0 && dur_sec > 0 && dur_sec <= 45 {
        return Ok(());
    }
    let resp = client
        .get(url)
        .header("User-Agent", ua)
        .header("Accept-Encoding", "identity")
        .header("Range", "bytes=1048576-1572863")
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .map_err(|e| format!("1MiB_err:{e}"))?;
    let code = resp.status().as_u16();
    if code == 200 || code == 206 {
        Ok(())
    } else {
        Err(format!("HTTP {code}@1MiB"))
    }
}

fn run_ytdlp_stream_once(
    bin: &Path,
    page_url: &str,
    proxy: Option<&str>,
    extractor_args: Option<&str>,
) -> Result<(String, u64), (String, bool)> {
    let mut cmd = Command::new(bin);
    cmd.args([
        "--no-warnings", "--no-playlist", "--force-ipv4", "--socket-timeout", "6",
        "--user-agent", YTDLP_UA,
        "-f", "bestaudio[acodec=opus]/bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]/bestaudio",
        "--print", "%(duration)s\t%(url)s",
    ]);
    if let Some(ea) = extractor_args { cmd.args(["--extractor-args", ea]); }
    if let Some(p) = proxy { cmd.args(["--proxy", p]); }
    cmd.arg(page_url);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| (format!("spawn: {e}"), false))?;
    crate::platform::process_guard::assign_child(&child, true);
    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();
    let reader = std::thread::spawn(move || -> String {
        use std::io::Read;
        let mut buf = Vec::new();
        if let Some(mut o) = out_pipe { let _ = o.read_to_end(&mut buf); }
        String::from_utf8_lossy(&buf).to_string()
    });
    let err_reader = std::thread::spawn(move || -> String {
        use std::io::Read;
        let mut buf = Vec::new();
        if let Some(e) = err_pipe { let _ = e.take(16 * 1024).read_to_end(&mut buf); }
        String::from_utf8_lossy(&buf).to_string()
    });
    let deadline = Instant::now() + Duration::from_secs(9);
    let ok_exit = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st.success(),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(45)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                let _ = err_reader.join();
                return Err(("timeout(9s)".to_string(), false));
            }
        }
    };
    let txt = reader.join().unwrap_or_default();
    let err_txt = err_reader.join().unwrap_or_default();
    if !ok_exit {
        return Err(crate::backend::hum_stream_cache::summarize_ytdlp_error(&err_txt));
    }
    for line in txt.lines().map(str::trim) {
        if let Some((dur_raw, url_raw)) = line.split_once('\t') {
            let u = url_raw.trim();
            if u.starts_with("http://") || u.starts_with("https://") {
                let dur = dur_raw.trim().parse::<f64>().unwrap_or(0.0).max(0.0) as u64;
                return Ok((u.to_string(), dur));
            }
        }
        if line.starts_with("http://") || line.starts_with("https://") {
            return Ok((line.to_string(), 0));
        }
    }
    Err(crate::backend::hum_stream_cache::summarize_ytdlp_error(&err_txt))
}

fn run_ytdlp_stream_sync(bin: &Path, page_url: &str, proxy: Option<&str>) -> Result<(String, u64), (String, bool)> {
    // Prefer TV/Android-SDKless/Web client chain first (resilient past 1 MiB).
    match run_ytdlp_stream_once(bin, page_url, proxy, Some("youtube:player_client=tv,android_sdkless,web")) {
        Ok(hit) => Ok(hit),
        // Immediately abort fallback retry on the same proxy when YouTube flags bot-check.
        Err((msg, true)) => Err((msg, true)),
        Err(_) => run_ytdlp_stream_once(bin, page_url, proxy, None),
    }
}

async fn resolve_via_ytdlp_fast(
    userdata_dir: &Path,
    vid: &str,
    plan: &crate::backend::youtube_route::YoutubeRoutePlan,
    notes: &mut Vec<String>,
) -> (Option<HumStreamResult>, bool) {
    let Some(ytdlp) = find_ytdlp_exe(userdata_dir) else { return (None, false); };
    let page_url = format!("https://music.youtube.com/watch?v={vid}");
    if plan.cooldown_active { notes.push("yt-dlp/AWG: cooldown(15m)".to_string()); }
    let mut saw_bot = false;
    for (label, client, proxy_opt) in &plan.clients {
        let step_t0 = Instant::now();
        let (bin, pu, p_str) = (ytdlp.clone(), page_url.clone(), proxy_opt.clone());
        let ytdlp_res = tokio::task::spawn_blocking(move || {
            if cfg!(target_os = "android") {
                crate::platform::android_tools::resolve_ytdlp_audio_stream_url_sync(
                    &pu,
                    p_str.as_deref(),
                    Some("youtube:player_client=tv,android_sdkless,web"),
                )
                .or_else(|_| crate::platform::android_tools::resolve_ytdlp_audio_stream_url_sync(&pu, p_str.as_deref(), None))
                .map_err(|msg| {
                    let is_bot = msg.to_ascii_lowercase().contains("sign in") || msg.contains("bot");
                    (msg, is_bot)
                })
            } else {
                run_ytdlp_stream_sync(&bin, &pu, p_str.as_deref())
            }
        })
        .await;
        let (resolved, dur_sec) = match ytdlp_res {
            Ok(Ok(hit)) => hit,
            Ok(Err((reason, is_bot))) => {
                if is_bot && proxy_opt.is_some() {
                    saw_bot = true;
                    crate::backend::youtube_route::record_youtube_bot_check(&plan.profile_id);
                }
                if notes.len() < 8 {
                    let tag = if is_bot { "bot_check" } else { reason.as_str() };
                    notes.push(format!("yt-dlp/{label}: {tag} ({}ms)", step_t0.elapsed().as_millis()));
                }
                continue;
            }
            Err(_) => {
                if notes.len() < 8 { notes.push(format!("yt-dlp/{label}: join_err ({}ms)", step_t0.elapsed().as_millis())); }
                continue;
            }
        };
        let mime = probe_audio_stream_detailed(client, &resolved, YTDLP_UA, Some("https://music.youtube.com/"))
            .await.unwrap_or_else(|_| "audio/mp4".to_string());
        if let Err(err1m) = probe_googlevideo_past_1mib(client, &resolved, YTDLP_UA, dur_sec).await {
            if notes.len() < 8 { notes.push(format!("yt-dlp/{label}: {err1m}")); }
            continue;
        }
        if let Ok(local_url) = register_proxied_audio(resolved, YTDLP_UA.to_string(), Some("https://music.youtube.com/".to_string()), mime.clone(), client.clone()).await {
            return (Some(HumStreamResult {
                video_id: vid.to_string(), url: local_url, mime_type: mime, bitrate: 160,
                duration_sec: dur_sec, client_used: "yt-dlp".to_string(), proxy_used: label.clone(),
            }), saw_bot);
        }
    }
    (None, saw_bot)
}

pub async fn hum_resolve_stream(
    userdata_dir: &Path,
    process_mgr: &ProcessManager,
    fallback_http: &Client,
    video_id: &str,
) -> Result<HumStreamResult, String> {
    let vid = video_id.trim();
    if vid.is_empty() { return Err("Пустой video_id".to_string()); }
    if let Some(cached) = crate::backend::hum_stream_cache::get_cached_hum_stream(vid) { return Ok(cached); }
    let Some(_flight_guard) = crate::backend::hum_stream_cache::begin_hum_inflight(vid).await else {
        if let Some(cached) = crate::backend::hum_stream_cache::get_cached_hum_stream(vid) { return Ok(cached); }
        if let Some(outcome) = crate::backend::hum_stream_cache::get_last_hum_outcome(vid) { return outcome; }
        return Err(format!("Параллельный запрос потока {vid} не вернул результат"));
    };
    if let Some(cached) = crate::backend::hum_stream_cache::get_cached_hum_stream(vid) { return Ok(cached); }

    let t0 = Instant::now();
    let (clients, _) = resolve_hum_clients(userdata_dir, process_mgr, fallback_http);
    let plan = crate::backend::youtube_route::order_youtube_clients(userdata_dir, &clients);
    if plan.clients.is_empty() && plan.mode == "vpn_only" {
        return Err("YouTube настроен на режим «Только через VPN», но VPN не запущен".to_string());
    }
    let mut notes = Vec::new();
    let app_opt = crate::backend::hum_audio_proxy::get_relay_app_handle();

    let (yt_stream, saw_bot) = resolve_via_ytdlp_fast(userdata_dir, vid, &plan, &mut notes).await;
    if let Some(stream) = yt_stream {
        if saw_bot && stream.proxy_used == "Прямое" {
            crate::backend::youtube_route::maybe_emit_youtube_bot_notice(app_opt.as_ref(), userdata_dir, "Hum", &plan.profile_id, &plan.profile_name, &plan.mode, true);
        }
        crate::backend::hum_stream_cache::put_cached_hum_stream(vid, &stream);
        crate::backend::hum_audio_proxy::log_module_event(
            "Hum", "ok", "Подбор клиента Hum (yt-dlp)",
            &format!("{vid}: {} ({}, {}ms)", stream.mime_type, stream.proxy_used, t0.elapsed().as_millis()),
            if notes.is_empty() { None } else { Some(notes.join(" | ")) },
        );
        return Ok(stream);
    }

    let (stream_opt, ios_fallback, it_notes) = resolve_via_innertube_player(&plan.clients, vid).await;
    for n in it_notes { if notes.len() < 10 { notes.push(n); } }
    if let Some(stream) = stream_opt {
        if saw_bot && stream.proxy_used == "Прямое" {
            crate::backend::youtube_route::maybe_emit_youtube_bot_notice(app_opt.as_ref(), userdata_dir, "Hum", &plan.profile_id, &plan.profile_name, &plan.mode, true);
        }
        crate::backend::hum_stream_cache::put_cached_hum_stream(vid, &stream);
        crate::backend::hum_audio_proxy::log_module_event(
            "Hum", "retry", "Подбор клиента Hum (InnerTube)",
            &format!("{vid}: выбран {} ({}, {}ms)", stream.client_used, stream.proxy_used, t0.elapsed().as_millis()),
            if notes.is_empty() { None } else { Some(notes.join(" | ")) },
        );
        return Ok(stream);
    }
    if saw_bot {
        crate::backend::youtube_route::maybe_emit_youtube_bot_notice(app_opt.as_ref(), userdata_dir, "Hum", &plan.profile_id, &plan.profile_name, &plan.mode, false);
    }
    if let Some(ios) = ios_fallback {
        crate::backend::hum_stream_cache::put_last_hum_outcome(vid, Ok(ios.clone()));
        crate::backend::hum_audio_proxy::log_module_event(
            "Hum", "warn", "Fallback на IOS (сбой yt-dlp)",
            &format!("{vid}: выбран {} (возможен обрыв на 1МБ)", ios.client_used),
            Some(notes.join(" | ")),
        );
        return Ok(ios);
    }
    let reason = if notes.is_empty() { String::new() } else { format!(" [{}]", notes.join("; ")) };
    let has_ios_throttle = notes.iter().any(|n| n.contains("IOS_1MiB_throttled"));
    let err_msg = if has_ios_throttle {
        format!("YouTube ограничивает прямой поток после ~1 МБ (IOS throttle) — включите AWG или Tor для Hum{reason}")
    } else {
        format!("Не удалось получить устойчивый аудиопоток трека (yt-dlp/InnerTube){reason}")
    };
    crate::backend::hum_stream_cache::put_last_hum_outcome(vid, Err(err_msg.clone()));
    Err(err_msg)
}
