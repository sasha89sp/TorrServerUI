//! DLNA protocol profile names (`DLNA.ORG_PN`), `contentFeatures.dlna.org` builder,
//! `ConnectionManager:1#GetProtocolInfo` capability probing/caching, and TV self-check report.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::backend::dlna_cast::soap_call;
use crate::backend::dlna_server::extract_xml_tag_ci;
use crate::backend::dlna_ssdp::decode_xml_entities;
use crate::backend::lan_bridge_http::DLNA_FLAGS_SEEKABLE;

pub const DLNA_FLAGS_LIVE_TS_BASE: &str =
    "DLNA.ORG_OP=00;DLNA.ORG_CI=1;DLNA.ORG_FLAGS=01700000000000000000000000000000";
const DLNA_FLAGS_UNSEEKABLE_BASE: &str =
    "DLNA.ORG_OP=00;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000";
const CM_URN: &str = "urn:schemas-upnp-org:service:ConnectionManager:1";

/// Returns a strict `DLNA.ORG_PN` profile name when safe and widely accepted by Smart TVs.
/// Intentionally returns `None` for MKV/HLS/FLAC where sending an invented PN causes rejections.
pub fn dlna_profile_name(mime: &str, live_remux: bool, audio_plan: Option<&str>) -> Option<&'static str> {
    let base = mime.split(';').next().unwrap_or(mime).trim().to_ascii_lowercase();
    match base.as_str() {
        "video/mp2t" => {
            if live_remux {
                match audio_plan.unwrap_or("auto").to_ascii_lowercase().as_str() {
                    "aac" => Some("AVC_TS_MP_HD_AAC_ISO"),
                    _ => Some("AVC_TS_MP_HD_AC3_ISO"),
                }
            } else {
                Some("AVC_TS_MP_HD_AC3_ISO")
            }
        }
        "video/mp4" => Some("AVC_MP4_HP_HD_AAC"),
        "video/mpeg" => Some("MPEG_PS_PAL"),
        "video/x-msvideo" | "video/avi" => Some("AVI"),
        "audio/mpeg" => Some("MP3"),
        "audio/mp4" => Some("AAC_ISO"),
        _ => None,
    }
}

/// Builds a strict `contentFeatures.dlna.org` / protocolInfo fourth-field string.
pub fn build_dlna_content_features(
    mime: &str,
    seekable: bool,
    live_remux: bool,
    audio_plan: Option<&str>,
) -> String {
    let tail = if live_remux {
        DLNA_FLAGS_LIVE_TS_BASE
    } else if seekable {
        DLNA_FLAGS_SEEKABLE
    } else {
        DLNA_FLAGS_UNSEEKABLE_BASE
    };
    if let Some(pn) = dlna_profile_name(mime, live_remux, audio_plan) {
        format!("DLNA.ORG_PN={pn};{tail}")
    } else {
        tail.to_string()
    }
}

/// Formats seconds as `H:MM:SS` for the DIDL-Lite `<res duration="...">` attribute.
pub fn format_dlna_duration(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{h}:{m:02}:{s:02}")
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DlnaProtocolCaps {
    pub fetched: bool,
    pub supported_count: usize,
    pub raw_sample: Vec<String>,
    pub supports_mkv: bool,
    pub supports_mp4: bool,
    pub supports_mpegts: bool,
    pub supports_hls: bool,
    pub supports_hevc: bool,
    pub supports_ac3: bool,
    pub supports_eac3: bool,
    pub supports_dts: bool,
    pub supports_aac: bool,
    pub supports_mp3: bool,
    pub supports_flac: bool,
    pub error: Option<String>,
}

/// Parses a `ConnectionManager:GetProtocolInfo` SOAP response or raw comma-separated `Sink` list.
pub fn parse_protocol_info_sink(raw_xml_or_sink: &str) -> DlnaProtocolCaps {
    let sink_raw = extract_xml_tag_ci(raw_xml_or_sink, "Sink")
        .map(|s| decode_xml_entities(&s))
        .unwrap_or_else(|| raw_xml_or_sink.to_string());
    let entries: Vec<String> = sink_raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.contains(':'))
        .map(str::to_string)
        .collect();
    let low_all = sink_raw.to_ascii_lowercase();
    let sample: Vec<String> = entries
        .iter()
        .filter_map(|e| {
            let mut parts = e.split(':');
            let _proto = parts.next()?;
            let _net = parts.next()?;
            let mime = parts.next()?.trim();
            (!mime.is_empty() && mime != "*").then(|| mime.to_string())
        })
        .take(16)
        .collect();
    let fetched = !entries.is_empty();
    DlnaProtocolCaps {
        fetched,
        supported_count: entries.len(),
        raw_sample: sample,
        supports_mkv: low_all.contains("matroska") || low_all.contains("x-mkv") || low_all.contains("http-get:*:*:*"),
        supports_mp4: low_all.contains("video/mp4") || low_all.contains("http-get:*:*:*"),
        supports_mpegts: low_all.contains("mp2t") || low_all.contains("mpegts") || low_all.contains("vnd.dlna.mpeg-tts") || low_all.contains("http-get:*:*:*"),
        supports_hls: low_all.contains("mpegurl") || low_all.contains("x-mpegurl"),
        supports_hevc: low_all.contains("hevc") || low_all.contains("h265") || low_all.contains("hev1") || low_all.contains("hvc1"),
        supports_ac3: low_all.contains("ac3") || low_all.contains("dolby-digital") || low_all.contains("a52"),
        supports_eac3: low_all.contains("eac3") || low_all.contains("ec-3") || low_all.contains("enhanced-ac3"),
        supports_dts: low_all.contains("dts"),
        supports_aac: low_all.contains("aac") || low_all.contains("audio/mp4"),
        supports_mp3: low_all.contains("audio/mpeg") || low_all.contains("mp3"),
        supports_flac: low_all.contains("flac"),
        error: None,
    }
}

static CAPS_CACHE: OnceLock<Mutex<HashMap<String, (Instant, DlnaProtocolCaps)>>> = OnceLock::new();

pub fn get_cached_protocol_caps(key: &str) -> Option<DlnaProtocolCaps> {
    let cache = CAPS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let guard = cache.lock().ok()?;
    let (at, caps) = guard.get(key)?;
    if at.elapsed() < Duration::from_secs(900) {
        Some(caps.clone())
    } else {
        None
    }
}

fn store_cached_protocol_caps(key: &str, caps: &DlnaProtocolCaps) {
    if key.is_empty() {
        return;
    }
    let cache = CAPS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key.to_string(), (Instant::now(), caps.clone()));
    }
}

fn find_cm_control_url_in_xml(xml: &str, base_location: &str) -> Option<String> {
    let low = xml.to_ascii_lowercase();
    let mut offset = 0usize;
    while let Some(rel_start) = low[offset..].find("<service") {
        let start = offset + rel_start;
        let Some(rel_end) = low[start..].find("</service>") else {
            break;
        };
        let block = &xml[start..start + rel_end + 10];
        if block.to_ascii_lowercase().contains("connectionmanager") {
            if let Some(ctrl) = extract_xml_tag_ci(block, "controlURL") {
                let c = ctrl.trim();
                if !c.is_empty() {
                    if c.starts_with("http://") || c.starts_with("https://") {
                        return Some(c.to_string());
                    }
                    let url_base = extract_xml_tag_ci(xml, "URLBase").filter(|u| u.starts_with("http"));
                    let base_ref = url_base.as_deref().unwrap_or(base_location);
                    if let Ok(base) = url::Url::parse(base_ref) {
                        if let Ok(joined) = base.join(c) {
                            return Some(joined.to_string());
                        }
                    }
                    return Some(c.to_string());
                }
            }
        }
        offset = start + rel_end + 10;
    }
    None
}

async fn resolve_cm_url_from_location(location: &str) -> Option<String> {
    let loc = location.trim();
    if !(loc.starts_with("http://") || loc.starts_with("https://")) {
        return None;
    }
    let cli = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_millis(2200))
        .build()
        .ok()?;
    let resp = cli.get(loc).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let xml = resp.text().await.ok()?;
    find_cm_control_url_in_xml(&xml, loc)
}

/// Fetches (or returns cached) `ConnectionManager:GetProtocolInfo` capabilities for a DLNA TV.
/// `cache_key` should be the TV's AVTransport `control_url`.
pub async fn probe_tv_protocol_info(
    cache_key: &str,
    cm_control_url: Option<&str>,
    location: Option<&str>,
    force_refresh: bool,
) -> DlnaProtocolCaps {
    if !force_refresh {
        if let Some(cached) = get_cached_protocol_caps(cache_key) {
            return cached;
        }
    }
    let mut cm_url = cm_control_url
        .map(str::trim)
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
        .map(str::to_string);
    if cm_url.is_none() {
        if let Some(loc) = location {
            cm_url = resolve_cm_url_from_location(loc).await;
        }
    }
    let Some(target) = cm_url else {
        return DlnaProtocolCaps {
            error: Some("ConnectionManager controlURL не найден у ТВ".to_string()),
            ..Default::default()
        };
    };
    let body = format!("<u:GetProtocolInfo xmlns:u=\"{CM_URN}\"></u:GetProtocolInfo>");
    match soap_call(&target, CM_URN, "GetProtocolInfo", body, 3000).await {
        Ok(xml) => {
            let caps = parse_protocol_info_sink(&xml);
            store_cached_protocol_caps(cache_key, &caps);
            caps
        }
        Err(err) => {
            let caps = DlnaProtocolCaps {
                error: Some(err),
                ..Default::default()
            };
            store_cached_protocol_caps(cache_key, &caps);
            caps
        }
    }
}

/// Calls `AVTransport:1#GetTransportInfo` and returns `CurrentTransportState` (e.g. `PLAYING`, `STOPPED`).
pub async fn get_tv_transport_state(control_url: &str) -> Result<String, String> {
    let body = "<u:GetTransportInfo xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID></u:GetTransportInfo>".to_string();
    let xml = soap_call(
        control_url,
        "urn:schemas-upnp-org:service:AVTransport:1",
        "GetTransportInfo",
        body,
        2400,
    )
    .await?;
    Ok(extract_xml_tag_ci(&xml, "CurrentTransportState")
        .unwrap_or_else(|| "OK".to_string())
        .trim()
        .to_string())
}

#[derive(Debug, Clone, Serialize)]
pub struct DlnaSelfCheckReport {
    pub lan_ip: String,
    pub lan_preferred: bool,
    pub lan_is_virtual: bool,
    pub physical_ifaces: Vec<String>,
    pub bridge_running: bool,
    pub bridge_url: String,
    pub bridge_echo_ok: bool,
    pub bridge_echo_ms: u64,
    pub ffmpeg_found: bool,
    pub ffmpeg_path: String,
    pub tv_reachable: bool,
    pub tv_transport_state: String,
    pub protocol_caps: Option<DlnaProtocolCaps>,
    pub recommended_mode: String,
    pub recommendations: Vec<String>,
}

/// Recommends the best starting TV mode (`direct` / `mpegts` / `hls`) from capabilities + TV flags.
pub fn recommend_tv_mode(
    caps: Option<&DlnaProtocolCaps>,
    is_legacy_tv: bool,
    is_samsung: bool,
    ffmpeg_found: bool,
) -> (&'static str, Vec<String>) {
    let mut hints = Vec::new();
    if let Some(c) = caps.filter(|x| x.fetched) {
        if !c.supports_mkv && c.supports_hls && ffmpeg_found {
            hints.push("ТВ не заявляет MKV, но поддерживает HLS — рекомендуется режим HLS (.m3u8)".to_string());
            return ("hls", hints);
        }
        if !c.supports_mkv && c.supports_mpegts && ffmpeg_found {
            hints.push("ТВ не заявляет MKV, но поддерживает MPEG-TS — рекомендуется Remux (MPEG-TS)".to_string());
            return ("mpegts", hints);
        }
        if c.supports_mkv {
            hints.push("ТВ заявляет поддержку MKV — начинайте с Direct (быстрый старт и перемотка)".to_string());
        }
        if !c.supports_ac3 && !c.supports_eac3 && !c.supports_dts && c.supports_aac {
            hints.push("ТВ заявляет только AAC звук — включите аудио «AAC 2.0»".to_string());
        } else if !c.supports_eac3 && c.supports_ac3 && !is_samsung {
            hints.push("ТВ не заявляет EAC3 — в режиме «Авто» звук переводится в AC3 5.1".to_string());
        }
        if is_legacy_tv && !is_samsung && ffmpeg_found {
            if c.supports_hls {
                hints.push("Для старого ТВ при сбросах попробуйте HLS (.m3u8)".to_string());
            }
            return (if c.supports_mpegts { "mpegts" } else { "direct" }, hints);
        }
        return ("direct", hints);
    }
    if is_legacy_tv && !is_samsung && ffmpeg_found {
        hints.push("Старый ТВ (без ответа GetProtocolInfo) — начните с MPEG-TS, при сбросе автооткат в HLS".to_string());
        return ("mpegts", hints);
    }
    ("direct", hints)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_protocol_info_and_builds_pn() {
        let xml = "<Sink>http-get:*:video/mp4:DLNA.ORG_PN=AVC_MP4_HP_HD_AAC,http-get:*:video/mp2t:DLNA.ORG_PN=AVC_TS_MP_HD_AC3_ISO,http-get:*:application/vnd.apple.mpegurl:*,http-get:*:audio/mpeg:DLNA.ORG_PN=MP3</Sink>";
        let caps = parse_protocol_info_sink(xml);
        assert!(caps.fetched);
        assert_eq!(caps.supported_count, 4);
        assert!(caps.supports_mp4);
        assert!(caps.supports_mpegts);
        assert!(caps.supports_hls);
        assert!(!caps.supports_mkv);
        assert!(caps.supports_mp3);
        let cf = build_dlna_content_features("video/mp2t", false, true, Some("aac"));
        assert!(cf.starts_with("DLNA.ORG_PN=AVC_TS_MP_HD_AAC_ISO;"));
        assert_eq!(format_dlna_duration(3725), "1:02:05");
    }
}
