//! UPnP/DLNA remote playback controls: position polling, seek, volume/mute, and ffmpeg remux recast.

use serde::Serialize;
use torrserver_core::percent_encode_basic;

use crate::backend::dlna_cast::{is_dlna_transition_701, send_set_uri_and_play, soap_call};
use crate::backend::dlna_server::extract_xml_tag_ci;
use crate::backend::net_lan::{detect_lan_ip_fast, rewrite_loopback_to_lan};

const AVT_URN: &str = "urn:schemas-upnp-org:service:AVTransport:1";
const RC_URN: &str = "urn:schemas-upnp-org:service:RenderingControl:1";

#[derive(Debug, Clone, Serialize, Default)]
pub struct DlnaPositionInfo {
    pub transport_state: String,
    pub rel_time_secs: u64,
    pub duration_secs: u64,
    pub rel_time_text: String,
    pub duration_text: String,
    pub track_uri: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DlnaVolumeInfo {
    pub supported: bool,
    pub volume: u8,
    pub muted: bool,
}

pub fn parse_hhmmss_to_secs(raw: &str) -> u64 {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("NOT_IMPLEMENTED") {
        return 0;
    }
    let clean = trimmed.split('.').next().unwrap_or(trimmed);
    let parts: Vec<&str> = clean.split(':').collect();
    match parts.as_slice() {
        [h, m, s] => {
            let hh = h.trim().parse::<u64>().unwrap_or(0);
            let mm = m.trim().parse::<u64>().unwrap_or(0);
            let ss = s.trim().parse::<u64>().unwrap_or(0);
            hh.saturating_mul(3600)
                .saturating_add(mm.saturating_mul(60))
                .saturating_add(ss)
        }
        [m, s] => {
            let mm = m.trim().parse::<u64>().unwrap_or(0);
            let ss = s.trim().parse::<u64>().unwrap_or(0);
            mm.saturating_mul(60).saturating_add(ss)
        }
        [s] => s.trim().parse::<u64>().unwrap_or(0),
        _ => 0,
    }
}

pub fn format_secs_hhmmss(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

pub async fn get_position_info(control_url: &str) -> Result<DlnaPositionInfo, String> {
    let pos_body = format!(
        "<u:GetPositionInfo xmlns:u=\"{AVT_URN}\"><InstanceID>0</InstanceID></u:GetPositionInfo>"
    );
    let state_body = format!(
        "<u:GetTransportInfo xmlns:u=\"{AVT_URN}\"><InstanceID>0</InstanceID></u:GetTransportInfo>"
    );
    // Run both SOAP queries in parallel so worst-case poll time drops from 5.4 s to 3.2 s.
    let (pos_res, state_res) = tokio::join!(
        soap_call(control_url, AVT_URN, "GetPositionInfo", pos_body, 3200),
        soap_call(control_url, AVT_URN, "GetTransportInfo", state_body, 2200)
    );
    let pos_xml = pos_res?;

    let rel_raw = extract_xml_tag_ci(&pos_xml, "RelTime").unwrap_or_default();
    let dur_raw = extract_xml_tag_ci(&pos_xml, "TrackDuration").unwrap_or_default();
    let track_uri = extract_xml_tag_ci(&pos_xml, "TrackURI").unwrap_or_default();

    let rel_time_secs = parse_hhmmss_to_secs(&rel_raw);
    let duration_secs = parse_hhmmss_to_secs(&dur_raw);

    let transport_state = state_res
        .ok()
        .and_then(|xml| extract_xml_tag_ci(&xml, "CurrentTransportState"))
        .unwrap_or_else(|| "UNKNOWN".to_string());

    Ok(DlnaPositionInfo {
        transport_state,
        rel_time_secs,
        duration_secs,
        rel_time_text: format_secs_hhmmss(rel_time_secs),
        duration_text: format_secs_hhmmss(duration_secs),
        track_uri,
    })
}

pub async fn seek_tv(control_url: &str, target_secs: u64) -> Result<u8, String> {
    let target = format_secs_hhmmss(target_secs);
    let body = format!(
        "<u:Seek xmlns:u=\"{AVT_URN}\"><InstanceID>0</InstanceID><Unit>REL_TIME</Unit><Target>{target}</Target></u:Seek>"
    );
    let retry_delays = [500u64, 900];
    let mut attempt = 0usize;
    loop {
        match soap_call(control_url, AVT_URN, "Seek", body.clone(), 4000).await {
            Ok(_) => return Ok((attempt + 1) as u8),
            Err(err) if is_dlna_transition_701(&err) && attempt < retry_delays.len() => {
                let state_body = format!(
                    "<u:GetTransportInfo xmlns:u=\"{AVT_URN}\"><InstanceID>0</InstanceID></u:GetTransportInfo>"
                );
                let state_upper = soap_call(control_url, AVT_URN, "GetTransportInfo", state_body, 1800)
                    .await
                    .ok()
                    .and_then(|xml| extract_xml_tag_ci(&xml, "CurrentTransportState"))
                    .map(|s| s.trim().to_ascii_uppercase())
                    .unwrap_or_default();
                // Retry only when the renderer is actually transitioning/buffering; if steady state rejects Seek, fail fast.
                if !state_upper.is_empty() && !state_upper.contains("TRANSITION") {
                    return Err(format!("{err} [state={state_upper}]"));
                }
                tokio::time::sleep(std::time::Duration::from_millis(retry_delays[attempt])).await;
                attempt += 1;
            }
            Err(err) => return Err(err),
        }
    }
}

pub async fn get_volume(rendering_control_url: &str) -> DlnaVolumeInfo {
    if rendering_control_url.trim().is_empty() {
        return DlnaVolumeInfo::default();
    }
    let vol_body = format!(
        "<u:GetVolume xmlns:u=\"{RC_URN}\"><InstanceID>0</InstanceID><Channel>Master</Channel></u:GetVolume>"
    );
    let Ok(vol_xml) = soap_call(rendering_control_url, RC_URN, "GetVolume", vol_body, 2400).await else {
        return DlnaVolumeInfo::default();
    };
    let volume = extract_xml_tag_ci(&vol_xml, "CurrentVolume")
        .and_then(|v| v.trim().parse::<u16>().ok())
        .map(|v| v.min(100) as u8)
        .unwrap_or(50);

    let mute_body = format!(
        "<u:GetMute xmlns:u=\"{RC_URN}\"><InstanceID>0</InstanceID><Channel>Master</Channel></u:GetMute>"
    );
    let muted = soap_call(rendering_control_url, RC_URN, "GetMute", mute_body, 1800)
        .await
        .ok()
        .and_then(|xml| extract_xml_tag_ci(&xml, "CurrentMute"))
        .map(|v| {
            let low = v.trim().to_ascii_lowercase();
            low == "1" || low == "true"
        })
        .unwrap_or(false);

    DlnaVolumeInfo {
        supported: true,
        volume,
        muted,
    }
}

pub async fn set_volume(rendering_control_url: &str, volume: u8) -> Result<(), String> {
    if rendering_control_url.trim().is_empty() {
        return Err("Телевизор не поддерживает управление громкостью по DLNA".to_string());
    }
    let vol = volume.min(100);
    let body = format!(
        "<u:SetVolume xmlns:u=\"{RC_URN}\"><InstanceID>0</InstanceID><Channel>Master</Channel><DesiredVolume>{vol}</DesiredVolume></u:SetVolume>"
    );
    soap_call(rendering_control_url, RC_URN, "SetVolume", body, 3000)
        .await
        .map(|_| ())
}

pub async fn set_mute(rendering_control_url: &str, muted: bool) -> Result<(), String> {
    if rendering_control_url.trim().is_empty() {
        return Err("Телевизор не поддерживает Mute по DLNA".to_string());
    }
    let flag = if muted { "1" } else { "0" };
    let body = format!(
        "<u:SetMute xmlns:u=\"{RC_URN}\"><InstanceID>0</InstanceID><Channel>Master</Channel><DesiredMute>{flag}</DesiredMute></u:SetMute>"
    );
    soap_call(rendering_control_url, RC_URN, "SetMute", body, 3000)
        .await
        .map(|_| ())
}

#[allow(clippy::too_many_arguments)]
pub async fn recast_with_remux(
    control_url: &str,
    lan_base: &str,
    media_url: &str,
    title: &str,
    poster_url: Option<&str>,
    seek_secs: u64,
    audio_idx: usize,
    audio_codec: Option<&str>,
    sub_idx: Option<usize>,
    sub_codec: Option<&str>,
    aspect_mode: &str,
    video_h264: bool,
    audio_mode: &str,
    encoder_mode: &str,
    is_samsung: bool,
    tonemap_hdr: bool,
) -> Result<String, String> {
    let lan_ip = detect_lan_ip_fast();
    let effective_url = rewrite_loopback_to_lan(media_url, &lan_ip);
    if !crate::backend::lan_security::is_allowed_remux_url(&effective_url) {
        return Err("Внешняя ссылка HTTPS не перепаковывается через локальный LAN remux".to_string());
    }
    let safe_amode = crate::backend::tv_remux_video::parse_audio_mode(audio_mode);
    let safe_enc = crate::backend::tv_remux_video::parse_encoder_mode(encoder_mode);
    let mut qs = format!(
        "url={}&ss={seek_secs}&audio={audio_idx}&amode={safe_amode}&enc={safe_enc}&samsung={}",
        percent_encode_basic(&effective_url),
        if is_samsung { "1" } else { "0" }
    );
    if video_h264 {
        qs.push_str("&vh264=1");
    }
    if video_h264 && tonemap_hdr {
        qs.push_str("&tm=1");
    }
    if let Some(ac) = audio_codec.map(str::trim).filter(|s| !s.is_empty()) {
        qs.push_str(&format!("&acodec={}", percent_encode_basic(ac)));
    }
    let mut subtitle_url: Option<String> = None;
    if let Some(sub) = sub_idx {
        qs.push_str(&format!("&sub={sub}"));
        let sc = sub_codec.unwrap_or("").trim();
        if !sc.is_empty() {
            qs.push_str(&format!("&scodec={}", percent_encode_basic(sc)));
        }
        if is_samsung && (sc.is_empty() || crate::backend::tv_remux::is_text_subtitle_codec(sc)) {
            subtitle_url = Some(format!(
                "{}/tv-sub/sub.srt?url={}&sub={sub}&ss={seek_secs}",
                lan_base.trim_end_matches('/'),
                percent_encode_basic(&effective_url)
            ));
        }
    }
    let aspect = aspect_mode.trim().to_ascii_lowercase();
    if !aspect.is_empty() && aspect != "fit" && aspect != "auto" {
        qs.push_str(&format!("&aspect={}", percent_encode_basic(&aspect)));
    }
    let remux_url = format!("{}/tv-remux/stream.ts?{qs}", lan_base.trim_end_matches('/'));
    let stop_body = format!(
        "<u:Stop xmlns:u=\"{AVT_URN}\"><InstanceID>0</InstanceID></u:Stop>"
    );
    if soap_call(control_url, AVT_URN, "Stop", stop_body, 2000).await.is_ok() {
        tokio::time::sleep(std::time::Duration::from_millis(220)).await;
    }
    send_set_uri_and_play(
        control_url,
        &remux_url,
        title,
        "video/mp2t",
        poster_url,
        true,
        subtitle_url.as_deref(),
    )
    .await?;
    Ok(remux_url)
}
