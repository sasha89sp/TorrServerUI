//! Smart LAN Bridge (`:8091`) for Lampa, MSX, UPnP/DLNA MediaServer, and Smart TV streaming.
//! Serves `/dlna/*`, `/offline/*`, `/offline.m3u`, `/all.m3u`, `/msx/*`, `/tv-remux/stream.ts`,
//! and directly reverse-proxies `/stream` + `/play/` to MatriX without `302` redirects.

use std::path::Path;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;
use tokio::sync::{Mutex, RwLock};
use torrserver_core::percent_encode_basic;

use crate::backend::dlna_server::{handle_dlna_request, spawn_ssdp_responder};
use crate::backend::lan_bridge_http::{
    build_offline_url, collect_offline_media, percent_decode_basic, proxy_matrix_stream,
    read_http_request, stream_local_file, write_simple_response, ParsedHttpRequest,
};
use crate::backend::net_lan::detect_lan_ip_fast;
use crate::backend::sidecars::find_binary_on_disk;
use crate::backend::tv_remux::{
    build_legacy_tv_remux_args_v4, extract_srt_subtitle, is_text_subtitle_codec,
};

#[derive(Debug, Clone, Serialize)]
pub struct LanBridgeStatus {
    pub running: bool,
    pub port: u16,
    pub lan_ip: String,
    pub base_url: String,
    pub m3u_url: String,
    pub msx_url: String,
    pub lampa_plugin_url: String,
    pub dlna_enabled: bool,
    pub dlna_xml_url: String,
}

pub struct LanBridgeState {
    running: AtomicBool,
    dlna_enabled: Arc<AtomicBool>,
    port: AtomicU16,
    shutdown_tx: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    ssdp_shutdown_tx: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
}

impl Default for LanBridgeState {
    fn default() -> Self {
        Self {
            running: AtomicBool::new(false),
            dlna_enabled: Arc::new(AtomicBool::new(true)),
            port: AtomicU16::new(8091),
            shutdown_tx: Mutex::new(None),
            ssdp_shutdown_tx: Mutex::new(None),
        }
    }
}

pub fn detect_lan_ip() -> String {
    detect_lan_ip_fast()
}

impl LanBridgeState {
    pub fn set_dlna_enabled(&self, enabled: bool) {
        self.dlna_enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn active_port(&self) -> u16 {
        self.port.load(Ordering::Relaxed)
    }

    pub fn status(&self) -> LanBridgeStatus {
        let ip = detect_lan_ip_fast();
        let port = self.port.load(Ordering::Relaxed);
        let base = format!("http://{ip}:{port}");
        LanBridgeStatus {
            running: self.running.load(Ordering::Relaxed),
            port,
            lan_ip: ip,
            m3u_url: format!("{base}/all.m3u"),
            msx_url: format!("{base}/msx/start.json"),
            lampa_plugin_url: format!("{base}/lampa-sync.js"),
            dlna_enabled: self.dlna_enabled.load(Ordering::Relaxed),
            dlna_xml_url: format!("{base}/dlna/device.xml"),
            base_url: base,
        }
    }

    pub async fn start(
        self: &Arc<Self>,
        matrix_url: Arc<RwLock<String>>,
        userdata_dir: PathBuf,
        dlna_enabled: bool,
    ) -> Result<LanBridgeStatus, String> {
        self.dlna_enabled.store(dlna_enabled, Ordering::Relaxed);
        if self.running.load(Ordering::Relaxed) {
            return Ok(self.status());
        }
        let mut bound: Option<(u16, TcpListener)> = None;
        let mut last_err = String::new();
        for cand_port in 8091u16..=8096 {
            match TcpListener::bind(("0.0.0.0", cand_port)).await {
                Ok(l) => {
                    bound = Some((cand_port, l));
                    break;
                }
                Err(e) => {
                    last_err = format!("{e}");
                }
            }
        }
        let Some((port, listener)) = bound else {
            return Err(format!("Не удалось открыть порт 8091–8096: {last_err}"));
        };
        if port != 8091 {
            crate::backend::hum_audio_proxy::log_module_event(
                "LAN-мост",
                "warn",
                "Порт 8091 занят — выбран резервный",
                &format!("Используется порт :{port} (обновите URL в Lampa, если был закреплён :8091)"),
                None,
            );
        }
        self.port.store(port, Ordering::Relaxed);
        let (tx, mut rx) = tokio::sync::oneshot::channel::<()>();
        *self.shutdown_tx.lock().await = Some(tx);

        let (ssdp_tx, ssdp_rx) = tokio::sync::oneshot::channel::<()>();
        *self.ssdp_shutdown_tx.lock().await = Some(ssdp_tx);
        spawn_ssdp_responder(self.dlna_enabled.clone(), port, ssdp_rx);

        self.running.store(true, Ordering::Relaxed);
        let me = self.clone();
        let http = reqwest::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap_or_default();

        tauri::async_runtime::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut rx => break,
                    accept_res = listener.accept() => {
                        let stream = match accept_res {
                            Ok((s, _)) => s,
                            Err(err) => {
                                crate::backend::hum_audio_proxy::log_module_event(
                                    "Smart TV",
                                    "warn",
                                    "Ошибка accept() LAN-моста",
                                    &err.to_string(),
                                    None,
                                );
                                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                                continue;
                            }
                        };
                        let mtx_lock = matrix_url.clone();
                        let udir = userdata_dir.clone();
                        let cli = http.clone();
                        let dlna_flag = me.dlna_enabled.clone();
                        let active_port = port;
                        tokio::spawn(async move {
                            let mtx = mtx_lock.read().await.clone();
                            let _ = handle_conn(stream, &mtx, &udir, &cli, active_port, dlna_flag).await;
                        });
                    }
                }
            }
            me.running.store(false, Ordering::Relaxed);
        });

        Ok(self.status())
    }

    pub async fn stop(&self) {
        if let Some(tx) = self.ssdp_shutdown_tx.lock().await.take() {
            let _ = tx.send(());
        }
        if let Some(tx) = self.shutdown_tx.lock().await.take() {
            let _ = tx.send(());
        }
        self.running.store(false, Ordering::Relaxed);
    }
}

async fn serve_tv_subtitle(
    stream: &mut TcpStream,
    userdata_dir: &Path,
    query_str: &str,
    head_only: bool,
) -> std::io::Result<()> {
    let t0 = Instant::now();
    let mut media_url = String::new();
    let mut sub_idx: Option<usize> = None;
    let mut seek_secs = 0u64;
    if let Ok(parsed) = url::Url::parse(&format!("http://localhost/?{query_str}")) {
        for (k, v) in parsed.query_pairs() {
            match k.as_ref() {
                "url" => media_url = v.into_owned(),
                "sub" => sub_idx = v.parse::<usize>().ok(),
                "ss" => seek_secs = v.parse::<u64>().unwrap_or(0),
                _ => {}
            }
        }
    }
    if !crate::backend::lan_security::is_allowed_remux_url(&media_url) {
        return write_simple_response(
            stream,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            b"Subtitle allowed only for local/LAN stream URLs",
            head_only,
        )
        .await;
    }
    let Some(s_idx) = sub_idx else {
        return write_simple_response(
            stream,
            "400 Bad Request",
            "text/plain; charset=utf-8",
            b"Missing numeric sub index",
            head_only,
        )
        .await;
    };
    if head_only {
        let head = "HTTP/1.1 200 OK\r\n\
                    Content-Type: application/x-subrip; charset=utf-8\r\n\
                    transferMode.dlna.org: Interactive\r\n\
                    X-Content-Type-Options: nosniff\r\n\
                    Access-Control-Allow-Origin: *\r\n\
                    Cache-Control: no-cache\r\n\
                    Connection: close\r\n\r\n";
        stream.write_all(head.as_bytes()).await?;
        return stream.flush().await;
    }
    match extract_srt_subtitle(userdata_dir, &media_url, s_idx, seek_secs).await {
        Ok(bytes) => {
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "ok",
                "Субтитры SRT отданы ТВ",
                &format!(
                    "sub={s_idx} · ss={seek_secs}s · {} байт · {} мс",
                    bytes.len(),
                    t0.elapsed().as_millis()
                ),
                None,
            );
            let head = format!(
                "HTTP/1.1 200 OK\r\n\
                 Content-Type: application/x-subrip; charset=utf-8\r\n\
                 Content-Length: {}\r\n\
                 transferMode.dlna.org: Interactive\r\n\
                 X-Content-Type-Options: nosniff\r\n\
                 Access-Control-Allow-Origin: *\r\n\
                 Cache-Control: no-cache\r\n\
                 Connection: close\r\n\r\n",
                bytes.len()
            );
            stream.write_all(head.as_bytes()).await?;
            stream.write_all(&bytes).await?;
            stream.flush().await
        }
        Err(err) => {
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "warn",
                "Ошибка извлечения субтитров SRT",
                &format!("sub={s_idx} · ss={seek_secs}s · {err}"),
                None,
            );
            write_simple_response(
                stream,
                "422 Unprocessable Entity",
                "text/plain; charset=utf-8",
                err.as_bytes(),
                false,
            )
            .await
        }
    }
}

async fn stream_ffmpeg_remux(
    stream: &mut TcpStream,
    userdata_dir: &Path,
    base_url: &str,
    query_str: &str,
    head_only: bool,
) -> std::io::Result<()> {
    let mut media_url = String::new();
    let mut seek_secs = 0u64;
    let mut audio_idx = 0usize;
    let mut audio_codec = String::new();
    let mut sub_idx: Option<usize> = None;
    let mut sub_codec = String::new();
    let mut aspect_mode = "fit".to_string();
    let mut force_h264_1080p = false;
    let mut tonemap_hdr = false;
    let mut audio_mode = "auto".to_string();
    let mut encoder_mode = "auto".to_string();
    let mut is_samsung = false;
    if let Ok(parsed) = url::Url::parse(&format!("http://localhost/?{query_str}")) {
        for (k, v) in parsed.query_pairs() {
            match k.as_ref() {
                "url" => media_url = v.into_owned(),
                "ss" => seek_secs = v.parse::<u64>().unwrap_or(0),
                "audio" => audio_idx = v.parse::<usize>().unwrap_or(0),
                "acodec" => audio_codec = v.into_owned(),
                "sub" => sub_idx = v.parse::<usize>().ok(),
                "scodec" => sub_codec = v.into_owned(),
                "aspect" => {
                    let a = v.trim().to_ascii_lowercase();
                    aspect_mode = match a.as_str() {
                        "16:9" | "4:3" | "crop_16_9" | "fill" => a,
                        _ => "fit".to_string(),
                    };
                }
                "vh264" => force_h264_1080p = matches!(v.as_ref(), "1" | "true"),
                "tm" => tonemap_hdr = matches!(v.as_ref(), "1" | "true"),
                "amode" => audio_mode = crate::backend::tv_remux_video::parse_audio_mode(&v).to_string(),
                "enc" => encoder_mode = crate::backend::tv_remux_video::parse_encoder_mode(&v).to_string(),
                "samsung" => is_samsung = matches!(v.as_ref(), "1" | "true"),
                _ => {}
            }
        }
    }
    if !crate::backend::lan_security::is_allowed_remux_url(&media_url) {
        return write_simple_response(
            stream,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            b"Remux allowed only for local/LAN stream URLs",
            head_only,
        )
        .await;
    }
    let bin_path = find_binary_on_disk(userdata_dir, &["ffmpeg.exe", "libffmpeg.so", "ffmpeg"])
        .map(|(p, _)| p)
        .or_else(|| {
            let ff = crate::platform::android_tools::tools_info().ffmpeg_path;
            let p = PathBuf::from(ff);
            (!p.as_os_str().is_empty() && p.is_file()).then_some(p)
        });
    let Some(bin_path) = bin_path else {
        return write_simple_response(stream, "503 Service Unavailable", "text/plain; charset=utf-8", b"ffmpeg not found", head_only).await;
    };

    let caption_hdr = match sub_idx {
        Some(s_idx) if is_samsung && (sub_codec.is_empty() || is_text_subtitle_codec(&sub_codec)) => {
            let sub_url = format!(
                "{}/tv-sub/sub.srt?url={}&sub={s_idx}&ss={seek_secs}",
                base_url.trim_end_matches('/'),
                percent_encode_basic(&media_url)
            );
            format!("CaptionInfo.sec: {sub_url}\r\n")
        }
        _ => String::new(),
    };
    let header = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: video/mp2t\r\n\
         transferMode.dlna.org: Streaming\r\n\
         contentFeatures.dlna.org: DLNA.ORG_OP=00;DLNA.ORG_CI=1;DLNA.ORG_FLAGS=01700000000000000000000000000000\r\n\
         realTimeInfo.dlna.org: DLNA.ORG_TLAG=*\r\n\
         {caption_hdr}\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Private-Network: true\r\n\
         Cache-Control: no-cache\r\n\
         Connection: close\r\n\r\n"
    );
    if head_only {
        stream.write_all(header.as_bytes()).await?;
        return stream.flush().await;
    }

    let Ok(Ok(_remux_permit)) = tokio::time::timeout(
        Duration::from_millis(2500),
        crate::backend::lan_security::remux_semaphore().acquire(),
    )
    .await
    else {
        return write_simple_response(
            stream,
            "429 Too Many Requests",
            "text/plain; charset=utf-8",
            b"Too many concurrent ffmpeg remux streams",
            head_only,
        )
        .await;
    };

    let transcodes_video = force_h264_1080p || aspect_mode != "fit";
    let (primary_enc, can_tonemap) = if transcodes_video {
        let bin_c = bin_path.clone();
        let enc_m = encoder_mode.clone();
        let want_tm = tonemap_hdr;
        tokio::task::spawn_blocking(move || {
            let enc = crate::backend::tv_remux_video::select_h264_encoder(&bin_c, &enc_m);
            let tm = want_tm && crate::backend::tv_remux_video::supports_hdr_tonemap(&bin_c);
            (enc, tm)
        })
        .await
        .unwrap_or(("libx264", false))
    } else {
        ("copy", false)
    };
    let mut encoder_plan: Vec<(&'static str, bool)> = Vec::new();
    if transcodes_video && can_tonemap {
        encoder_plan.push((primary_enc, true));
        if primary_enc != "libx264" {
            encoder_plan.push(("libx264", true));
        }
        encoder_plan.push(("libx264", false));
    } else if transcodes_video && primary_enc != "libx264" {
        encoder_plan.push((primary_enc, false));
        encoder_plan.push(("libx264", false));
    } else {
        encoder_plan.push((primary_enc, false));
    }

    for (attempt, (encoder, use_tm)) in encoder_plan.iter().enumerate() {
        let enc_str: &str = if *encoder == "copy" { "libx264" } else { *encoder };
        let args = build_legacy_tv_remux_args_v4(
            &media_url,
            seek_secs,
            audio_idx,
            if audio_codec.is_empty() { None } else { Some(audio_codec.as_str()) },
            sub_idx,
            if sub_codec.is_empty() { None } else { Some(sub_codec.as_str()) },
            &aspect_mode,
            force_h264_1080p,
            &audio_mode,
            is_samsung,
            enc_str,
            *use_tm,
        );
        let mut cmd = Command::new(&bin_path);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let Ok(mut child) = cmd.spawn() else {
            if attempt + 1 < encoder_plan.len() {
                continue;
            }
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "error",
                "ffmpeg remux: не удалось запустить",
                &format!("ss={seek_secs}s audio={audio_idx} sub={sub_idx:?} enc={encoder}"),
                None,
            );
            return write_simple_response(stream, "500 Internal Server Error", "text/plain; charset=utf-8", b"ffmpeg spawn failed", false).await;
        };
        if let Some(pid) = child.id() {
            crate::platform::process_guard::assign_pid(pid, true);
        }
        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill().await;
            return write_simple_response(stream, "500 Internal Server Error", "text/plain; charset=utf-8", b"ffmpeg stdout failed", false).await;
        };

        let stderr_tail = Arc::new(Mutex::new(Vec::<u8>::new()));
        let stderr_task = child.stderr.take().map(|mut stderr| {
            let tail_ref = stderr_tail.clone();
            tokio::spawn(async move {
                let mut sbuf = [0u8; 1024];
                loop {
                    match stderr.read(&mut sbuf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let mut g = tail_ref.lock().await;
                            g.extend_from_slice(&sbuf[..n]);
                            if g.len() > 2048 {
                                let drop_n = g.len() - 2048;
                                g.drain(..drop_n);
                            }
                        }
                    }
                }
            })
        });

        let t0 = Instant::now();
        let mut bytes_sent = 0u64;
        let mut header_sent = false;
        let mut client_closed = false;
        let mut buf = [0u8; 32768];
        loop {
            match stdout.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if !header_sent {
                        if stream.write_all(header.as_bytes()).await.is_err() {
                            client_closed = true;
                            break;
                        }
                        header_sent = true;
                    }
                    if stream.write_all(&buf[..n]).await.is_err() {
                        client_closed = true;
                        break;
                    }
                    bytes_sent += n as u64;
                }
            }
        }
        let _ = child.kill().await;
        let exit_status = child.wait().await.ok();
        if let Some(t) = stderr_task {
            let _ = tokio::time::timeout(Duration::from_millis(300), t).await;
        }
        let tail_str = {
            let g = stderr_tail.lock().await;
            String::from_utf8_lossy(&g).trim().to_string()
        };
        let elapsed_ms = t0.elapsed().as_millis() as u64;
        let non_zero = !client_closed && exit_status.map(|s| !s.success()).unwrap_or(false);

        if bytes_sent == 0 && !header_sent && !client_closed && attempt + 1 < encoder_plan.len() {
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "warn",
                "Откат кодировщика / фильтра ffmpeg remux",
                &format!("enc={encoder} · tm={use_tm} · ss={seek_secs}s · {elapsed_ms}ms"),
                if tail_str.is_empty() { None } else { Some(tail_str) },
            );
            continue;
        }

        if non_zero || bytes_sent == 0 || (!tail_str.is_empty() && elapsed_ms < 4000) || transcodes_video {
            let audio_plan = crate::backend::tv_remux_video::decide_audio_plan(&audio_codec, &audio_mode, is_samsung);
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                if non_zero || bytes_sent == 0 { "warn" } else { "info" },
                "ffmpeg remux завершён",
                &format!(
                    "ss={seek_secs}s · video={encoder} · tm={use_tm} · audio={audio_idx}({}→{audio_plan}) · sub={sub_idx:?}({}) · samsung={is_samsung} · aspect={aspect_mode} · bytes={bytes_sent} · {elapsed_ms}ms · closed={client_closed}",
                    if audio_codec.is_empty() { "-" } else { &audio_codec },
                    if sub_codec.is_empty() { "-" } else { &sub_codec },
                ),
                if tail_str.is_empty() { None } else { Some(tail_str) },
            );
        }
        if bytes_sent == 0 && !header_sent && !client_closed {
            let _ = stream
                .write_all(
                    b"HTTP/1.1 502 Bad Gateway\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 21\r\nConnection: close\r\n\r\nffmpeg remux failed\n",
                )
                .await;
            let _ = stream.flush().await;
        }
        break;
    }
    Ok(())
}

async fn handle_conn(
    mut stream: TcpStream,
    matrix_url: &str,
    userdata_dir: &Path,
    http: &reqwest::Client,
    port: u16,
    dlna_flag: Arc<AtomicBool>,
) -> std::io::Result<()> {
    let peer_ip = stream.peer_addr().map(|a| a.ip().to_string()).unwrap_or_else(|_| "unknown".to_string());
    let Some(req) = read_http_request(&mut stream).await else {
        return Ok(());
    };
    let head_only = req.method == "HEAD";

    if req.method == "OPTIONS" {
        return write_simple_response(&mut stream, "204 No Content", "text/plain", b"", true).await;
    }

    let ip = detect_lan_ip();
    let base = format!("http://{ip}:{port}");
    let dlna_on = dlna_flag.load(Ordering::Relaxed);

    if handle_dlna_request(&mut stream, http, matrix_url, userdata_dir, &ip, port, dlna_on, &req, head_only).await? {
        return Ok(());
    }

    if let Some(rest) = req.path.strip_prefix("/offline/") {
        let id_raw = rest.split('/').next().unwrap_or("");
        let req_id = percent_decode_basic(id_raw);
        let dir_clone = userdata_dir.to_path_buf();
        let offline = tokio::task::spawn_blocking(move || collect_offline_media(&dir_clone))
            .await
            .unwrap_or_default();
        if let Some(item) = offline.into_iter().find(|it| it.id == req_id) {
            let range = req.headers.get("range").map(String::as_str);
            return stream_local_file(&mut stream, &item.path, range, head_only).await;
        }
        return write_simple_response(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"Offline file not found", head_only).await;
    }

    if req.path == "/echo" || req.path == "/" {
        let body = format!("AsrX LAN Bridge OK ({base}) · DLNA: {}", if dlna_on { "ON" } else { "OFF" });
        return write_simple_response(&mut stream, "200 OK", "text/plain; charset=utf-8", body.as_bytes(), head_only).await;
    }

    if handle_msx_routes(&mut stream, http, matrix_url, userdata_dir, &base, &req, head_only).await? {
        return Ok(());
    }

    if crate::backend::lan_bridge_playback::handle_playback_position_route(&mut stream, userdata_dir, &peer_ip, &req, head_only)
        .await
        .map_err(std::io::Error::other)?
    {
        return Ok(());
    }
    if crate::backend::lan_bridge_playback::handle_viewed_route(&mut stream, http, matrix_url, userdata_dir, &peer_ip, &req, head_only)
        .await
        .map_err(std::io::Error::other)?
    {
        return Ok(());
    }
    if crate::backend::browser_bar::handle_browser_api_route(&mut stream, userdata_dir, &req, head_only)
        .await
        .map_err(std::io::Error::other)?
    {
        return Ok(());
    }

    if crate::backend::poster_proxy::handle_poster_proxy_route(&mut stream, userdata_dir, http, &req, head_only).await? {
        return Ok(());
    }

    let smart_prefs = crate::backend::smart_prefs::load_smart_prefs(userdata_dir);
    let sort_ctx = crate::backend::lan_bridge_sort::load_lampa_sort_context(userdata_dir);
    if req.path == "/lampa-sync.js" {
        crate::backend::lan_bridge_playback::log_lampa_plugin_fetch(userdata_dir, &peer_ip, &req, smart_prefs.publish_lampa);
        if !smart_prefs.publish_lampa {
            return write_simple_response(
                &mut stream,
                "403 Forbidden",
                "text/plain; charset=utf-8",
                "Публикация плейлистов в Lampa отключена в настройках".as_bytes(),
                head_only,
            )
            .await;
        }
        let meta = serde_json::json!({
            "base": base,
            "playlistId": sort_ctx.playlist_id,
            "sortMode": sort_ctx.sort_mode,
            "sortDesc": sort_ctx.sort_desc,
        });
        let js = crate::backend::lan_bridge_playback::build_lampa_sync_js(&meta);
        return write_simple_response(&mut stream, "200 OK", "application/javascript; charset=utf-8", js.as_bytes(), head_only).await;
    }
    if req.path == "/torrents" && req.method == "POST" {
        if !smart_prefs.publish_lampa {
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "warn",
                "Lampa: POST /torrents отклонён (publish_lampa выкл)",
                &format!("peer={peer_ip}"),
                None,
            );
            return write_simple_response(&mut stream, "403 Forbidden", "application/json; charset=utf-8", b"[]", head_only).await;
        }
        let req_body = std::str::from_utf8(&req.body).unwrap_or("{\"action\":\"list\"}");
        let list_url = format!("{}/torrents", matrix_url.trim_end_matches('/'));
        let parsed_body: serde_json::Value = serde_json::from_str(req_body).unwrap_or_else(|_| serde_json::json!({ "action": "list" }));
        let action = parsed_body.get("action").and_then(|v| v.as_str()).unwrap_or("list");
        let is_list = action == "list";
        let is_read_or_play = matches!(action, "list" | "get" | "stat" | "preload");
        let origin = req.headers.get("origin").map(String::as_str);
        if !is_read_or_play && !crate::backend::lan_security::is_trusted_lan_origin(origin) {
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "warn",
                "Lampa: запрос /torrents отклонён (403 Origin)",
                &format!("action={action} · peer={peer_ip} · origin={}", origin.unwrap_or("-")),
                None,
            );
            return write_simple_response(
                &mut stream,
                "403 Forbidden",
                "application/json; charset=utf-8",
                br#"{"error":"Forbidden cross-origin mutation"}"#,
                head_only,
            )
            .await;
        }
        match http.post(&list_url).json(&parsed_body).send().await {
            Ok(resp) => {
                let code = resp.status();
                let status_line = format!(
                    "{} {}",
                    code.as_u16(),
                    code.canonical_reason().unwrap_or("OK")
                );
                if code.as_u16() >= 400 {
                    crate::backend::hum_audio_proxy::log_module_event(
                        "Smart TV",
                        "warn",
                        "Lampa: MatriX вернул ошибку на /torrents",
                        &format!("action={action} · HTTP {} · peer={peer_ip}", code.as_u16()),
                        Some(format!("upstream={list_url}")),
                    );
                }
                if is_list && code.is_success() {
                    if let Ok(mut items) = resp.json::<Vec<serde_json::Value>>().await {
                        let stats = crate::backend::lan_bridge_sort::filter_and_sort_matrix_items_with_stats(&mut items, &sort_ctx);
                        crate::backend::lan_bridge_sort::stamp_monotonic_timestamps(&mut items);
                        log_lampa_torrents_list_if_needed(&peer_ip, &sort_ctx, &stats, &items);
                        let body = serde_json::to_vec(&items).unwrap_or_else(|_| b"[]".to_vec());
                        return write_simple_response(&mut stream, "200 OK", "application/json; charset=utf-8", &body, head_only).await;
                    }
                } else if let Ok(bytes) = resp.bytes().await {
                    return write_simple_response(&mut stream, &status_line, "application/json; charset=utf-8", &bytes, head_only).await;
                }
            }
            Err(err) => {
                crate::backend::hum_audio_proxy::log_module_event(
                    "Smart TV",
                    "error",
                    "Lampa: сбой прокси /torrents → MatriX (502)",
                    &format!("action={action} · peer={peer_ip} · {err}"),
                    Some(format!("upstream={list_url}")),
                );
            }
        }
        return write_simple_response(&mut stream, "502 Bad Gateway", "application/json; charset=utf-8", b"[]", head_only).await;
    }

    if req.path == "/all.m3u" {
        let mut m3u = String::from("#EXTM3U\n");
        let dir_clone = userdata_dir.to_path_buf();
        let off_items = tokio::task::spawn_blocking(move || collect_offline_media(&dir_clone))
            .await
            .unwrap_or_default();
        for off in off_items {
            if off.mime.starts_with("audio/") {
                continue;
            }
            m3u.push_str(&format!("#EXTINF:-1 group-title=\"На диске\",{}\n{}\n", off.title, build_offline_url(&base, &off)));
        }
        let list_url = format!("{}/torrents", matrix_url.trim_end_matches('/'));
        if let Ok(resp) = http.post(&list_url).json(&serde_json::json!({ "action": "list" })).send().await {
            if let Ok(mut items) = resp.json::<Vec<serde_json::Value>>().await {
                crate::backend::lan_bridge_sort::filter_and_sort_matrix_items(&mut items, &sort_ctx);
                for it in items {
                    let title = it.get("title").and_then(|v| v.as_str()).unwrap_or("Video");
                    let hash = it.get("hash").and_then(|v| v.as_str()).unwrap_or("");
                    if !hash.is_empty() {
                        m3u.push_str(&format!("#EXTINF:-1 group-title=\"MatriX\",{title}\n{base}/stream/video.mkv?link={hash}&index=1&play\n"));
                    }
                }
            }
        }
        return write_simple_response(&mut stream, "200 OK", "audio/x-mpegurl; charset=utf-8", m3u.as_bytes(), head_only).await;
    }

    if req.path == "/offline.m3u" {
        let mut m3u = String::from("#EXTM3U\n");
        let dir_clone = userdata_dir.to_path_buf();
        let off_items = tokio::task::spawn_blocking(move || collect_offline_media(&dir_clone))
            .await
            .unwrap_or_default();
        for off in off_items {
            m3u.push_str(&format!("#EXTINF:-1,{}\n{}\n", off.title, build_offline_url(&base, &off)));
        }
        return write_simple_response(&mut stream, "200 OK", "audio/x-mpegurl; charset=utf-8", m3u.as_bytes(), head_only).await;
    }

    if req.path.starts_with("/tv-sub/") {
        return serve_tv_subtitle(&mut stream, userdata_dir, &req.query, head_only).await;
    }

    if req.path.starts_with("/tv-remux/") && req.path.contains("stream.ts") {
        return stream_ffmpeg_remux(&mut stream, userdata_dir, &base, &req.query, head_only).await;
    }

    if req.path.starts_with("/stream") || req.path.starts_with("/play/") {
        crate::backend::lan_bridge_playback::record_stream_hit_from_query(userdata_dir, &peer_ip, &req);
        return proxy_matrix_stream(&mut stream, matrix_url, &req, head_only).await;
    }

    write_simple_response(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"Not Found", head_only).await
}

fn log_lampa_torrents_list_if_needed(
    peer_ip: &str,
    sort_ctx: &crate::backend::lan_bridge_sort::LampaSortContext,
    stats: &crate::backend::lan_bridge_sort::LampaSortStats,
    items: &[serde_json::Value],
) {
    static LAST_LOG: OnceLock<std::sync::Mutex<Option<(String, Instant)>>> = OnceLock::new();
    let dir_str = if sort_ctx.sort_desc { "desc" } else { "asc" };
    let src = if sort_ctx.playlist_id.is_empty() {
        "all"
    } else {
        sort_ctx.playlist_id.as_str()
    };
    let top3: Vec<String> = items
        .iter()
        .take(3)
        .map(|it| {
            let raw = it
                .get("title")
                .or_else(|| it.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("?");
            let (clean, _) = torrserver_core::clean_media_title(raw);
            let t = if clean.trim().is_empty() { raw } else { clean.as_str() };
            t.chars().take(42).collect::<String>()
        })
        .collect();
    let sig = format!(
        "{peer_ip}|{src}|{}:{dir_str}|{}|{}|{}|{}",
        sort_ctx.sort_mode,
        stats.raw_count,
        stats.final_count,
        stats.audio_filtered,
        top3.first().map(String::as_str).unwrap_or("")
    );
    let now = Instant::now();
    let cell = LAST_LOG.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(mut guard) = cell.lock() {
        if let Some((prev_sig, prev_at)) = guard.as_ref() {
            if *prev_sig == sig && now.duration_since(*prev_at) < Duration::from_secs(12) {
                return;
            }
        }
        *guard = Some((sig, now));
    }
    let src_label = if sort_ctx.playlist_id.is_empty() {
        "Все раздачи".to_string()
    } else {
        format!("Плейлист {}", sort_ctx.playlist_id)
    };
    let msg = format!(
        "{src_label} · {}:{} · {}→{} шт (скрыто аудио: {})",
        sort_ctx.sort_mode, dir_str, stats.raw_count, stats.final_count, stats.audio_filtered
    );
    let details = format!(
        "peer={peer_ip}\nsource={src_label}\nafter_playlist={}\naudio_filtered={}\nfinal={}\ntop3={}",
        stats.after_playlist_count,
        stats.audio_filtered,
        stats.final_count,
        if top3.is_empty() {
            "-".to_string()
        } else {
            top3.join(" | ")
        }
    );
    crate::backend::hum_audio_proxy::log_module_event(
        "Smart TV",
        "ok",
        "Lampa: отдан /torrents (list)",
        &msg,
        Some(details),
    );
}

async fn handle_msx_routes(
    stream: &mut TcpStream,
    http: &reqwest::Client,
    matrix_url: &str,
    userdata_dir: &Path,
    base: &str,
    req: &ParsedHttpRequest,
    head_only: bool,
) -> std::io::Result<bool> {
    if req.path == "/msx/start.json" {
        let json_body = serde_json::json!({
            "name": "AsrX Media",
            "version": "1.5.15",
            "parameter": format!("menu:{base}/msx/menu.json"),
        })
        .to_string();
        write_simple_response(stream, "200 OK", "application/json; charset=utf-8", json_body.as_bytes(), head_only).await?;
        return Ok(true);
    }
    if req.path == "/msx/menu.json" {
        let json_body = serde_json::json!({
            "headline": "AsrX Smart TV",
            "menu": [
                { "icon": "folder", "label": "На диске (Офлайн)", "data": format!("{base}/msx/offline.json") },
                { "icon": "movie", "label": "Библиотека MatriX", "data": format!("{base}/msx/library.json") }
            ]
        })
        .to_string();
        write_simple_response(stream, "200 OK", "application/json; charset=utf-8", json_body.as_bytes(), head_only).await?;
        return Ok(true);
    }
    if req.path == "/msx/offline.json" {
        let dir_clone = userdata_dir.to_path_buf();
        let off_items = tokio::task::spawn_blocking(move || collect_offline_media(&dir_clone))
            .await
            .unwrap_or_default();
        let items: Vec<_> = off_items
            .into_iter()
            .map(|e| {
                serde_json::json!({
                    "title": e.title,
                    "titleFooter": format!("На диске · {} МБ", e.size_bytes / (1024 * 1024)),
                    "action": format!("video:{}", build_offline_url(base, &e))
                })
            })
            .collect();
        let body = serde_json::json!({ "type": "list", "headline": "На диске (Офлайн)", "items": items }).to_string();
        write_simple_response(stream, "200 OK", "application/json; charset=utf-8", body.as_bytes(), head_only).await?;
        return Ok(true);
    }
    if req.path == "/msx/library.json" {
        let sort_ctx = crate::backend::lan_bridge_sort::load_lampa_sort_context(userdata_dir);
        let list_url = format!("{}/torrents", matrix_url.trim_end_matches('/'));
        let mut items = match http.post(&list_url).json(&serde_json::json!({ "action": "list" })).send().await {
            Ok(resp) => resp.json::<Vec<serde_json::Value>>().await.unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        crate::backend::lan_bridge_sort::filter_and_sort_matrix_items(&mut items, &sort_ctx);
        let msx_items: Vec<_> = items
            .into_iter()
            .filter_map(|t| {
                let hash = t.get("hash")?.as_str()?.trim().to_string();
                let title = t.get("title").or_else(|| t.get("name")).and_then(|v| v.as_str()).unwrap_or(&hash);
                let poster = t.get("poster").and_then(|v| v.as_str()).unwrap_or("");
                Some(serde_json::json!({
                    "title": title,
                    "image": poster,
                    "action": format!("video:{base}/stream/{}?link={hash}&index=1&play", percent_encode_basic("video.mkv"))
                }))
            })
            .collect();
        let body = serde_json::json!({ "type": "list", "headline": "Библиотека MatriX", "items": msx_items }).to_string();
        write_simple_response(stream, "200 OK", "application/json; charset=utf-8", body.as_bytes(), head_only).await?;
        return Ok(true);
    }
    Ok(false)
}
