//! Multi-NIC SSDP MediaRenderer discovery & UPnP AVTransport:1 cast for Smart TVs.
//! Hardened for 10-year-old Samsung (Orsay / early Tizen) and Philips (NetTV / Saphi / Android) on Windows & macOS.

use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use torrserver_core::percent_encode_basic;

use crate::backend::dlna_protocol::{
    build_dlna_content_features, format_dlna_duration, get_cached_protocol_caps,
};
use crate::backend::dlna_server::{extract_xml_tag_ci, xml_escape};
use crate::backend::lan_bridge_http::guess_mime_from_url;
use crate::backend::net_lan::{detect_lan_ip_fast, rewrite_loopback_to_lan};
use crate::backend::tv_remux_video::resolve_ffmpeg_binary;

fn default_dlna_protocol() -> String {
    "dlna".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DlnaTvDevice {
    pub name: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub manufacturer: String,
    #[serde(default)]
    pub host_ip: String,
    pub location: String,
    pub control_url: String,
    #[serde(default)]
    pub rendering_control_url: String,
    #[serde(default)]
    pub connection_manager_url: String,
    #[serde(default)]
    pub is_legacy_tv: bool,
    #[serde(default)]
    pub is_samsung: bool,
    #[serde(default = "default_dlna_protocol")]
    pub protocol: String,
    #[serde(default)]
    pub cast_port: u16,
}

#[derive(Debug, Clone)]
pub struct CastTvCompatOptions {
    pub remux_mode: String,
    pub video_mode: String,
    pub audio_mode: String,
    pub encoder_mode: String,
    pub is_legacy_tv: bool,
    pub is_samsung: bool,
}

impl Default for CastTvCompatOptions {
    fn default() -> Self {
        Self {
            remux_mode: "auto".to_string(),
            video_mode: "auto".to_string(),
            audio_mode: "auto".to_string(),
            encoder_mode: "auto".to_string(),
            is_legacy_tv: false,
            is_samsung: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CastTvOutcome {
    pub mode: String,
    pub start_secs: u64,
    pub duration_secs: u64,
    pub video_transcode: bool,
    pub is_hdr: bool,
    pub tonemapped: bool,
    pub audio_plan: String,
    pub detail: String,
}

pub(crate) fn tv_http_client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .no_proxy()
            .pool_max_idle_per_host(0)
            .connect_timeout(Duration::from_secs(3))
            .user_agent(concat!("AsrX/", env!("CARGO_PKG_VERSION"), " UPnP/1.0 DLNADOC/1.50"))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

fn is_dlna_connection_error(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    low.contains("не отвечает")
        || low.contains("error sending request")
        || low.contains("connection")
        || low.contains("timed out")
        || low.contains("broken pipe")
        || low.contains("reset")
}

pub(super) fn is_dlna_transition_701(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    low.contains("701") || low.contains("transition not available")
}

fn is_legacy_codec_rejection(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    low.contains("714")
        || low.contains("716")
        || low.contains("704")
        || low.contains("mime")
        || low.contains("format")
        || low.contains("resource not found")
        || low.contains("not supported")
}

pub async fn discover_tvs(_http: &Client, timeout_ms: u64) -> Result<Vec<DlnaTvDevice>, String> {
    crate::backend::dlna_ssdp::discover_tvs_fast(tv_http_client(), timeout_ms).await
}

pub(super) async fn soap_call(control_url: &str, service_urn: &str, action: &str, body_xml: String, timeout_ms: u64) -> Result<String, String> {
    let envelope = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\">\
         <s:Body>{body_xml}</s:Body></s:Envelope>"
    );
    let resp = tv_http_client()
        .post(control_url)
        .header("Content-Type", "text/xml; charset=\"utf-8\"")
        .header("SOAPACTION", format!("\"{service_urn}#{action}\""))
        .header("Connection", "close")
        .body(envelope)
        .timeout(Duration::from_millis(timeout_ms))
        .send()
        .await
        .map_err(|e| format!("ТВ не отвечает ({action}): {e}"))?;

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let err_code = extract_xml_tag_ci(&text, "errorCode").unwrap_or_default();
        let err_desc = extract_xml_tag_ci(&text, "errorDescription")
            .or_else(|| extract_xml_tag_ci(&text, "faultstring"))
            .unwrap_or_else(|| format!("HTTP {status}"));
        return Err(if err_code.is_empty() {
            format!("DLNA {action}: {err_desc}")
        } else {
            format!("DLNA {action} ({err_code}): {err_desc}")
        });
    }
    Ok(text)
}

async fn soap_avt_retry(control_url: &str, action: &str, body_xml: String, timeout_ms: u64) -> Result<String, String> {
    let urn = "urn:schemas-upnp-org:service:AVTransport:1";
    match soap_call(control_url, urn, action, body_xml.clone(), timeout_ms).await {
        Ok(res) => Ok(res),
        Err(err) if is_dlna_connection_error(&err) => {
            tokio::time::sleep(Duration::from_millis(320)).await;
            soap_call(control_url, urn, action, body_xml, timeout_ms).await
        }
        Err(err) => Err(err),
    }
}

/// Sends UPnP Stop and polls briefly until TVs stuck in TRANSITIONING settle.
pub async fn stop_and_wait_ready(control_url: &str) {
    let urn = "urn:schemas-upnp-org:service:AVTransport:1";
    let stop_body = "<u:Stop xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID></u:Stop>".to_string();
    let state_body = "<u:GetTransportInfo xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID></u:GetTransportInfo>".to_string();
    if soap_call(control_url, urn, "Stop", stop_body, 2000).await.is_ok() {
        tokio::time::sleep(Duration::from_millis(260)).await;
    }
    for _ in 0..4 {
        let Ok(xml) = soap_call(control_url, urn, "GetTransportInfo", state_body.clone(), 1200).await else {
            break;
        };
        let st = extract_xml_tag_ci(&xml, "CurrentTransportState").unwrap_or_default();
        if !st.trim().eq_ignore_ascii_case("TRANSITIONING") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(280)).await;
    }
}

pub async fn send_set_uri_and_play(
    control_url: &str,
    stream_url: &str,
    title: &str,
    mime: &str,
    poster_url: Option<&str>,
    live_remux: bool,
    subtitle_url: Option<&str>,
) -> Result<(), String> {
    send_set_uri_and_play_ext(control_url, stream_url, title, mime, poster_url, live_remux, subtitle_url, 0, None).await
}

#[allow(clippy::too_many_arguments)]
pub async fn send_set_uri_and_play_ext(
    control_url: &str,
    stream_url: &str,
    title: &str,
    mime: &str,
    poster_url: Option<&str>,
    live_remux: bool,
    subtitle_url: Option<&str>,
    duration_secs: u64,
    audio_plan: Option<&str>,
) -> Result<(), String> {
    let art = poster_url
        .map(str::trim)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .map(|u| format!("<upnp:albumArtURI>{}</upnp:albumArtURI>", xml_escape(u)))
        .unwrap_or_default();
    let caption = subtitle_url
        .map(str::trim)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .map(|u| {
            let esc = xml_escape(u);
            format!(
                "<sec:CaptionInfoEx sec:type=\"srt\">{esc}</sec:CaptionInfoEx>\
                 <sec:CaptionInfo sec:type=\"srt\">{esc}</sec:CaptionInfo>"
            )
        })
        .unwrap_or_default();
    let sec_ns = if caption.is_empty() { "" } else { " xmlns:sec=\"http://www.sec.co.kr/\"" };
    let upnp_class = if mime.starts_with("audio/") { "object.item.audioItem.musicTrack" } else { "object.item.videoItem" };
    let dlna_flags = build_dlna_content_features(mime, !live_remux, live_remux, audio_plan);
    let dur_attr = if duration_secs > 0 {
        format!(" duration=\"{}\"", format_dlna_duration(duration_secs))
    } else {
        String::new()
    };
    let didl = format!(
        "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" xmlns:dlna=\"urn:schemas-dlna-org:metadata-1-0/\"{sec_ns}>\
         <item id=\"0\" parentID=\"-1\" restricted=\"1\">\
         <dc:title>{}</dc:title><upnp:class>{upnp_class}</upnp:class>{art}{caption}\
         <res protocolInfo=\"http-get:*:{mime}:{dlna_flags}\"{dur_attr}>{}</res>\
         </item></DIDL-Lite>",
        xml_escape(title),
        xml_escape(stream_url),
    );
    let set_body = format!(
        "<u:SetAVTransportURI xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\">\
         <InstanceID>0</InstanceID><CurrentURI>{}</CurrentURI>\
         <CurrentURIMetaData>{}</CurrentURIMetaData></u:SetAVTransportURI>",
        xml_escape(stream_url),
        xml_escape(&didl),
    );
    let set_delays = [400u64, 700, 1000];
    let mut set_attempt = 0usize;
    loop {
        match soap_avt_retry(control_url, "SetAVTransportURI", set_body.clone(), 6000).await {
            Ok(_) => break,
            Err(err) if is_dlna_transition_701(&err) && set_attempt < set_delays.len() => {
                if set_attempt == 0 {
                    stop_and_wait_ready(control_url).await;
                } else {
                    tokio::time::sleep(Duration::from_millis(set_delays[set_attempt])).await;
                }
                set_attempt += 1;
            }
            Err(err) => return Err(err),
        }
    }

    let play_body = "<u:Play xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID><Speed>1</Speed></u:Play>".to_string();
    let state_body = "<u:GetTransportInfo xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID></u:GetTransportInfo>".to_string();
    let play_delays = [350u64, 650, 1000];
    let mut attempt = 0usize;
    loop {
        match soap_avt_retry(control_url, "Play", play_body.clone(), 6000).await {
            Ok(_) => break,
            Err(err) if is_dlna_transition_701(&err) && attempt < play_delays.len() => {
                if let Ok(xml) = soap_call(control_url, "urn:schemas-upnp-org:service:AVTransport:1", "GetTransportInfo", state_body.clone(), 2000).await {
                    if extract_xml_tag_ci(&xml, "CurrentTransportState").map(|s| s.trim().eq_ignore_ascii_case("PLAYING")).unwrap_or(false) {
                        break;
                    }
                }
                tokio::time::sleep(Duration::from_millis(play_delays[attempt])).await;
                attempt += 1;
            }
            Err(err) => return Err(err),
        }
    }
    // Some Philips/Sony/LG TVs acknowledge Play=200 OK while staying in STOPPED/PAUSED; nudge once.
    if let Ok(xml) = soap_call(control_url, "urn:schemas-upnp-org:service:AVTransport:1", "GetTransportInfo", state_body, 1800).await {
        let st = extract_xml_tag_ci(&xml, "CurrentTransportState").unwrap_or_default().trim().to_ascii_uppercase();
        if st == "PAUSED_PLAYBACK" || st == "STOPPED" {
            tokio::time::sleep(Duration::from_millis(300)).await;
            let _ = soap_call(control_url, "urn:schemas-upnp-org:service:AVTransport:1", "Play", play_body, 4000).await;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn cast_url_to_tv(
    _http: &Client,
    userdata_dir: &Path,
    control_url: &str,
    media_url: &str,
    title: &str,
    poster_url: Option<&str>,
    compat: &CastTvCompatOptions,
    lan_bridge_base: Option<&str>,
    start_secs: Option<u64>,
) -> Result<CastTvOutcome, String> {
    let lan_ip = detect_lan_ip_fast();
    let effective_url = rewrite_loopback_to_lan(media_url, &lan_ip);
    let mime = guess_mime_from_url(&effective_url);
    let is_audio = mime.starts_with("audio/");
    let ffmpeg_bin = resolve_ffmpeg_binary(userdata_dir);
    let has_ffmpeg = ffmpeg_bin.is_some();
    let cached_caps = get_cached_protocol_caps(control_url);
    let remux_allowed_url = crate::backend::lan_security::is_allowed_remux_url(&effective_url);

    let remux_mode = match compat.remux_mode.trim().to_ascii_lowercase().as_str() {
        "always" => "always",
        "off" => "off",
        _ => "auto",
    };
    let video_mode = crate::backend::tv_remux_video::parse_video_mode(&compat.video_mode);
    let audio_mode = crate::backend::tv_remux_video::parse_audio_mode(&compat.audio_mode);
    let encoder_mode = crate::backend::tv_remux_video::parse_encoder_mode(&compat.encoder_mode);

    // Fast preflight on MatriX/LAN stream URL so dead torrents (HTTP 500 / no seeds)
    // fail immediately without sending Stop/SetAVTransportURI to the TV and hanging UPnP.
    if !is_audio && remux_allowed_url && !effective_url.contains("/tv-remux/") {
        if let Ok(resp) = tv_http_client()
            .get(&effective_url)
            .header("Range", "bytes=0-1")
            .timeout(Duration::from_millis(4500))
            .send()
            .await
        {
            let status = resp.status();
            if status.is_client_error() || status.is_server_error() {
                return Err(format!(
                    "MatriX вернул HTTP {} — раздача недоступна или нет сидов (ТВ не затронут)",
                    status.as_u16()
                ));
            }
        }
    }

    stop_and_wait_ready(control_url).await;

    let should_probe = !is_audio
        && has_ffmpeg
        && remux_allowed_url
        && remux_mode != "off"
        && !effective_url.contains("/tv-remux/")
        && (remux_mode == "always"
            || video_mode != "off"
            || matches!(audio_mode, "ac3" | "aac")
            || (audio_mode == "auto" && compat.is_legacy_tv && !compat.is_samsung));

    let probed = if should_probe {
        let dir = userdata_dir.to_path_buf();
        let url_clone = effective_url.clone();
        tokio::task::spawn_blocking(move || crate::backend::tv_remux::probe_tv_audio_tracks(&dir, &url_clone))
            .await
            .ok()
    } else {
        None
    };

    let duration_secs = probed.as_ref().map(|p| p.duration_secs).unwrap_or(0);
    let video_info = probed.as_ref().and_then(|p| p.video.as_ref());
    let first_audio = probed.as_ref().and_then(|p| p.tracks.first());
    let audio_hint = first_audio
        .map(|t| {
            if crate::backend::tv_remux::is_multichannel_audio_summary(&t.summary)
                && !crate::backend::tv_remux::is_multichannel_audio_summary(&t.codec)
            {
                format!("{} 5.1", t.codec)
            } else {
                t.codec.clone()
            }
        })
        .unwrap_or_default();
    let mut audio_plan = crate::backend::tv_remux_video::decide_audio_plan(&audio_hint, audio_mode, compat.is_samsung);
    if audio_mode == "auto" {
        if let Some(caps) = cached_caps.as_ref().filter(|c| c.fetched) {
            if audio_plan == "ac3" && !caps.supports_ac3 && caps.supports_aac {
                audio_plan = "aac";
            } else if audio_plan == "copy" && audio_hint.to_ascii_lowercase().contains("dts") && !caps.supports_dts {
                audio_plan = if caps.supports_ac3 { "ac3" } else { "aac" };
            }
        }
    }
    let need_audio_transcode = !audio_hint.is_empty() && audio_plan != "copy";
    let caps_reject_mkv = cached_caps
        .as_ref()
        .filter(|c| c.fetched)
        .map(|c| mime == "video/x-matroska" && !c.supports_mkv && c.supports_mpegts)
        .unwrap_or(false);
    let is_hdr = video_info.map(|v| v.is_hdr).unwrap_or(false);
    let is_legacy_non_samsung =
        compat.is_legacy_tv && !compat.is_samsung && !cfg!(target_os = "android");
    // Direct-first for Samsung & modern TVs on HEVC/4K/HDR; always transcode universal-legacy codecs (mpeg4/avi/wmv3/vc1).
    let need_video_transcode = match video_mode {
        "off" => false,
        "always" => video_info.map(|v| v.needs_legacy_transcode).unwrap_or(false),
        _ => {
            !cfg!(target_os = "android")
                && video_info
                    .map(|v| {
                        v.needs_universal_h264 || (is_legacy_non_samsung && v.needs_legacy_transcode)
                    })
                    .unwrap_or_else(|| {
                        let low_u = effective_url.to_ascii_lowercase();
                        low_u.contains(".avi") || low_u.contains(".wmv") || low_u.contains(".flv")
                    })
        }
    };
    let fallback_video_transcode = match video_mode {
        "off" => false,
        _ => video_info.map(|v| v.needs_legacy_transcode).unwrap_or(true),
    };

    let tonemap_hdr = if (need_video_transcode || fallback_video_transcode) && is_hdr {
        if let Some(bin) = ffmpeg_bin.clone() {
            tokio::task::spawn_blocking(move || crate::backend::tv_remux_video::supports_hdr_tonemap(&bin))
                .await
                .unwrap_or(false)
        } else {
            false
        }
    } else {
        false
    };

    let build_remux_url = |base: &str, ss: u64, force_video_h264: bool| -> String {
        let mut qs = format!("url={}", percent_encode_basic(&effective_url));
        if ss >= 5 {
            qs.push_str(&format!("&ss={ss}"));
        }
        if !audio_hint.is_empty() {
            qs.push_str(&format!("&acodec={}", percent_encode_basic(&audio_hint)));
        }
        if force_video_h264 {
            qs.push_str("&vh264=1");
        }
        if force_video_h264 && tonemap_hdr {
            qs.push_str("&tm=1");
        }
        qs.push_str(&format!("&amode={audio_mode}&enc={encoder_mode}"));
        qs.push_str(if compat.is_samsung { "&samsung=1" } else { "&samsung=0" });
        format!("{}/tv-remux/stream.ts?{qs}", base.trim_end_matches('/'))
    };

    let auto_remux_triggered = remux_mode == "always"
        || (remux_mode == "auto"
            && (need_video_transcode
                || caps_reject_mkv
                || (compat.is_legacy_tv && !compat.is_samsung && need_audio_transcode)));
    let used_ss = start_secs.filter(|&s| s >= 5).unwrap_or(0);

    if auto_remux_triggered && !is_audio && has_ffmpeg && remux_allowed_url && !effective_url.contains("/tv-remux/") {
        if let Some(base) = lan_bridge_base {
            let remux_url = build_remux_url(base, used_ss, need_video_transcode);
            send_set_uri_and_play_ext(control_url, &remux_url, title, "video/mp2t", poster_url, true, None, duration_secs, Some(audio_plan)).await?;
            return Ok(CastTvOutcome {
                mode: "remux".to_string(),
                start_secs: used_ss,
                duration_secs,
                video_transcode: need_video_transcode,
                is_hdr,
                tonemapped: need_video_transcode && tonemap_hdr,
                audio_plan: audio_plan.to_string(),
                detail: format!(
                    "remux({}) · {} · звук={} · tm={} · samsung={}",
                    remux_mode,
                    crate::backend::tv_remux_video::format_video_summary(video_info),
                    audio_plan,
                    need_video_transcode && tonemap_hdr,
                    compat.is_samsung
                ),
            });
        }
    }

    match send_set_uri_and_play_ext(control_url, &effective_url, title, mime, poster_url, false, None, duration_secs, None).await {
        Ok(()) => Ok(CastTvOutcome {
            mode: "direct".to_string(),
            start_secs: 0,
            duration_secs,
            video_transcode: false,
            is_hdr,
            tonemapped: false,
            audio_plan: "direct".to_string(),
            detail: format!(
                "direct ({mime}){} · {}",
                if !remux_allowed_url && remux_mode == "always" { " · внешний URL без remux" } else { "" },
                crate::backend::tv_remux_video::format_video_summary(video_info)
            ),
        }),
        Err(err) if !is_audio && has_ffmpeg && remux_allowed_url && remux_mode != "off" && is_legacy_codec_rejection(&err) => {
            if let Some(base) = lan_bridge_base {
                let remux_url = build_remux_url(base, used_ss, fallback_video_transcode);
                send_set_uri_and_play_ext(control_url, &remux_url, title, "video/mp2t", poster_url, true, None, duration_secs, Some(audio_plan)).await?;
                Ok(CastTvOutcome {
                    mode: "remux_fallback".to_string(),
                    start_secs: used_ss,
                    duration_secs,
                    video_transcode: fallback_video_transcode,
                    is_hdr,
                    tonemapped: fallback_video_transcode && tonemap_hdr,
                    audio_plan: audio_plan.to_string(),
                    detail: format!(
                        "автооткат после ошибки ТВ ({err}) · звук={audio_plan} · vh264={fallback_video_transcode} · tm={}",
                        fallback_video_transcode && tonemap_hdr
                    ),
                })
            } else {
                Err(err)
            }
        }
        Err(err) if !remux_allowed_url && is_legacy_codec_rejection(&err) => {
            Err(format!("{err} (внешняя ссылка HTTPS не перепаковывается через LAN remux)"))
        }
        Err(err) => Err(err),
    }
}

pub async fn control_tv(_http: &Client, control_url: &str, action: &str) -> Result<(), String> {
    let (name, body) = match action {
        "pause" => ("Pause", "<u:Pause xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID></u:Pause>"),
        "play" => ("Play", "<u:Play xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID><Speed>1</Speed></u:Play>"),
        "stop" => ("Stop", "<u:Stop xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID></u:Stop>"),
        _ => return Err(format!("Неизвестная команда ТВ: {action}")),
    };
    soap_call(control_url, "urn:schemas-upnp-org:service:AVTransport:1", name, body.to_string(), 4000).await.map(|_| ())
}
