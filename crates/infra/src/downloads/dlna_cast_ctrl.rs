use super::dlna_cast::{
    get_renderer_transport_state, send_avt_soap, send_upnp_soap, soap_envelope, tv_http_client,
    DlnaRendererDevice,
};
use super::dlna_server::extract_xml_tag_ci;

const RENDERING_CONTROL_URN: &str = "urn:schemas-upnp-org:service:RenderingControl:1";

#[derive(Debug, Clone, Default)]
pub struct DlnaPositionInfo {
    pub track_secs: u64,
    pub rel_secs: u64,
    pub transport_state: String,
}

/// Formats seconds as `HH:MM:SS` for UPnP `REL_TIME` and timeline UI.
pub fn format_dlna_hms(total_secs: u64) -> String {
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

/// Parses UPnP `HH:MM:SS` (or `HH:MM:SS.fff` / `NOT_IMPLEMENTED`) into whole seconds.
pub fn parse_dlna_hms(raw: &str) -> u64 {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("NOT_IMPLEMENTED")
        || trimmed.eq_ignore_ascii_case("N/A")
    {
        return 0;
    }
    let no_frac = trimmed.split('.').next().unwrap_or(trimmed);
    let parts: Vec<u64> = no_frac
        .split(':')
        .filter_map(|p| p.trim().parse::<u64>().ok())
        .collect();
    match parts.as_slice() {
        [h, m, s] => h * 3600 + m * 60 + s,
        [m, s] => m * 60 + s,
        [s] => *s,
        _ => 0,
    }
}

pub async fn pause_renderer(device: &DlnaRendererDevice) -> Result<(), String> {
    if device.av_transport_control_url.trim().is_empty() {
        return Err("Нет адреса AVTransport".to_string());
    }
    let body = soap_envelope(
        "<u:Pause xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID></u:Pause>",
    );
    send_avt_soap(
        tv_http_client(),
        &device.av_transport_control_url,
        "Pause",
        body,
        2400,
    )
    .await
    .map(|_| ())
}

pub async fn resume_renderer(device: &DlnaRendererDevice) -> Result<(), String> {
    if device.av_transport_control_url.trim().is_empty() {
        return Err("Нет адреса AVTransport".to_string());
    }
    let body = soap_envelope(
        "<u:Play xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID><Speed>1</Speed></u:Play>",
    );
    send_avt_soap(
        tv_http_client(),
        &device.av_transport_control_url,
        "Play",
        body,
        2400,
    )
    .await
    .map(|_| ())
}

pub async fn seek_renderer(device: &DlnaRendererDevice, target_secs: u64) -> Result<(), String> {
    if device.av_transport_control_url.trim().is_empty() {
        return Err("Нет адреса AVTransport".to_string());
    }
    let hms = format_dlna_hms(target_secs);
    let body = soap_envelope(&format!(
        "<u:Seek xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\">\
         <InstanceID>0</InstanceID><Unit>REL_TIME</Unit><Target>{hms}</Target></u:Seek>"
    ));
    send_avt_soap(
        tv_http_client(),
        &device.av_transport_control_url,
        "Seek",
        body,
        3500,
    )
    .await
    .map(|_| ())
}

pub async fn get_renderer_position_info(
    device: &DlnaRendererDevice,
) -> Result<DlnaPositionInfo, String> {
    if device.av_transport_control_url.trim().is_empty() {
        return Err("Нет адреса AVTransport".to_string());
    }
    let http = tv_http_client();
    let pos_body = soap_envelope(
        "<u:GetPositionInfo xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID></u:GetPositionInfo>",
    );
    let (pos_res, state_res) = tokio::join!(
        send_avt_soap(
            http,
            &device.av_transport_control_url,
            "GetPositionInfo",
            pos_body,
            1800,
        ),
        get_renderer_transport_state(device)
    );
    let xml = pos_res?;
    let track_secs = extract_xml_tag_ci(&xml, "TrackDuration")
        .map(|s| parse_dlna_hms(&s))
        .unwrap_or(0);
    let rel_secs = extract_xml_tag_ci(&xml, "RelTime")
        .map(|s| parse_dlna_hms(&s))
        .unwrap_or(0);
    let transport_state = state_res.unwrap_or_else(|_| "PLAYING".to_string());
    Ok(DlnaPositionInfo {
        track_secs,
        rel_secs,
        transport_state,
    })
}

pub async fn get_renderer_volume(device: &DlnaRendererDevice) -> Result<(u8, bool), String> {
    if device.rendering_control_url.trim().is_empty() {
        return Err("ТВ не поддерживает RenderingControl".to_string());
    }
    let http = tv_http_client();
    let vol_body = soap_envelope(
        "<u:GetVolume xmlns:u=\"urn:schemas-upnp-org:service:RenderingControl:1\">\
         <InstanceID>0</InstanceID><Channel>Master</Channel></u:GetVolume>",
    );
    let mute_body = soap_envelope(
        "<u:GetMute xmlns:u=\"urn:schemas-upnp-org:service:RenderingControl:1\">\
         <InstanceID>0</InstanceID><Channel>Master</Channel></u:GetMute>",
    );
    let (vol_res, mute_res) = tokio::join!(
        send_upnp_soap(
            http,
            &device.rendering_control_url,
            RENDERING_CONTROL_URN,
            "GetVolume",
            vol_body,
            1800,
        ),
        send_upnp_soap(
            http,
            &device.rendering_control_url,
            RENDERING_CONTROL_URN,
            "GetMute",
            mute_body,
            1800,
        )
    );
    let vol_xml = vol_res?;
    let vol = extract_xml_tag_ci(&vol_xml, "CurrentVolume")
        .and_then(|s| s.trim().parse::<u16>().ok())
        .unwrap_or(20)
        .min(100) as u8;
    let muted = mute_res
        .ok()
        .and_then(|x| extract_xml_tag_ci(&x, "CurrentMute"))
        .map(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true"))
        .unwrap_or(false);
    Ok((vol, muted))
}

pub async fn set_renderer_volume(device: &DlnaRendererDevice, vol: u8) -> Result<(), String> {
    if device.rendering_control_url.trim().is_empty() {
        return Err("ТВ не поддерживает управление громкостью по DLNA".to_string());
    }
    let clamped = vol.min(100);
    let body = soap_envelope(&format!(
        "<u:SetVolume xmlns:u=\"urn:schemas-upnp-org:service:RenderingControl:1\">\
         <InstanceID>0</InstanceID><Channel>Master</Channel><DesiredVolume>{clamped}</DesiredVolume></u:SetVolume>"
    ));
    send_upnp_soap(
        tv_http_client(),
        &device.rendering_control_url,
        RENDERING_CONTROL_URN,
        "SetVolume",
        body,
        2200,
    )
    .await
    .map(|_| ())
}

pub async fn set_renderer_mute(device: &DlnaRendererDevice, muted: bool) -> Result<(), String> {
    if device.rendering_control_url.trim().is_empty() {
        return Err("ТВ не поддерживает Mute по DLNA".to_string());
    }
    let val = if muted { "1" } else { "0" };
    let body = soap_envelope(&format!(
        "<u:SetMute xmlns:u=\"urn:schemas-upnp-org:service:RenderingControl:1\">\
         <InstanceID>0</InstanceID><Channel>Master</Channel><DesiredMute>{val}</DesiredMute></u:SetMute>"
    ));
    send_upnp_soap(
        tv_http_client(),
        &device.rendering_control_url,
        RENDERING_CONTROL_URN,
        "SetMute",
        body,
        2200,
    )
    .await
    .map(|_| ())
}
