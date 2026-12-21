use reqwest::Client;
use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;

use super::dlna_server::{extract_xml_tag_ci, xml_escape};

const SSDP_MCAST: Ipv4Addr = Ipv4Addr::new(239, 255, 255, 250);
const DLNA_FLAGS_SEEKABLE: &str =
    "DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000";
const DLNA_FLAGS_LIVE_TS: &str =
    "DLNA.ORG_OP=00;DLNA.ORG_CI=1;DLNA.ORG_FLAGS=01700000000000000000000000000000";

pub(super) fn tv_http_client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .no_proxy()
            .pool_max_idle_per_host(0)
            .connect_timeout(Duration::from_secs(3))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

/// Returns true if a DLNA error looks like a dead socket, changed TV port, or transient timeout.
pub fn is_dlna_connection_error(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    low.contains("не отвечает")
        || low.contains("error sending request")
        || low.contains("connection")
        || low.contains("timed out")
        || low.contains("broken pipe")
        || low.contains("reset")
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DlnaRendererDevice {
    pub udn: String,
    pub friendly_name: String,
    pub model_name: String,
    pub host_ip: String,
    pub location_url: String,
    pub av_transport_control_url: String,
    pub rendering_control_url: String,
}

impl DlnaRendererDevice {
    pub fn display_label(&self) -> String {
        let model = self.model_name.trim();
        let name = if self.friendly_name.trim().is_empty() {
            "Smart TV"
        } else {
            self.friendly_name.trim()
        };
        if !model.is_empty() && !name.contains(model) {
            format!("{name} ({model}) • {}", self.host_ip)
        } else if !self.host_ip.is_empty() {
            format!("{name} • {}", self.host_ip)
        } else {
            name.to_string()
        }
    }
}

/// Discovers UPnP/DLNA MediaRenderer devices (Samsung, LG, Sony, Android TV, VLC, etc.) via SSDP M-SEARCH.
pub async fn discover_tv_renderers(timeout_ms: u64) -> Vec<DlnaRendererDevice> {
    let http = tv_http_client();
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0").await else {
        return Vec::new();
    };
    let mcast: SocketAddr = (SSDP_MCAST, 1900).into();
    let probes = [
        "urn:schemas-upnp-org:device:MediaRenderer:1",
        "urn:schemas-upnp-org:service:AVTransport:1",
    ];
    for pass in 0..2 {
        for st in &probes {
            let msg = format!(
                "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {st}\r\n\r\n"
            );
            let _ = sock.send_to(msg.as_bytes(), mcast).await;
        }
        if pass == 0 {
            tokio::time::sleep(Duration::from_millis(140)).await;
        }
    }

    let deadline = Instant::now() + Duration::from_millis(timeout_ms.clamp(800, 6000));
    let mut locations: HashMap<String, String> = HashMap::new();
    let mut buf = [0u8; 2048];
    while Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        match tokio::time::timeout(left, sock.recv_from(&mut buf)).await {
            Ok(Ok((n, peer))) => {
                let text = String::from_utf8_lossy(&buf[..n]);
                if let Some(loc) = text.lines().find_map(|l| {
                    l.split_once(':')
                        .filter(|(k, _)| k.trim().eq_ignore_ascii_case("location"))
                        .map(|(_, v)| v.trim().to_string())
                }) {
                    if loc.starts_with("http://") || loc.starts_with("https://") {
                        locations.entry(loc).or_insert_with(|| peer.ip().to_string());
                    }
                }
            }
            _ => break,
        }
    }

    let mut devices = Vec::new();
    let mut seen_keys = HashSet::new();
    for (loc, peer_ip) in locations {
        let Ok(resp) = http.get(&loc).timeout(Duration::from_millis(2200)).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(xml) = resp.text().await else { continue; };
        if let Some(dev) = parse_renderer_xml(&loc, &peer_ip, &xml) {
            let dedup_key = if dev.udn.is_empty() {
                dev.av_transport_control_url.clone()
            } else {
                dev.udn.clone()
            };
            if seen_keys.insert(dedup_key) {
                devices.push(dev);
            }
        }
    }

    devices.sort_by(|a, b| {
        let a_tv = is_samsung_or_tv(a);
        let b_tv = is_samsung_or_tv(b);
        b_tv.cmp(&a_tv)
            .then_with(|| a.friendly_name.to_lowercase().cmp(&b.friendly_name.to_lowercase()))
    });
    devices
}

fn is_samsung_or_tv(d: &DlnaRendererDevice) -> bool {
    let combo = format!("{} {}", d.friendly_name, d.model_name).to_ascii_lowercase();
    combo.contains("samsung") || combo.contains("tv") || combo.contains("ue") || combo.contains("qe")
}

fn parse_renderer_xml(location_url: &str, peer_ip: &str, xml: &str) -> Option<DlnaRendererDevice> {
    let avt_ctrl_rel = find_service_control_url(xml, "avtransport")?;
    let url_base = extract_xml_tag_ci(xml, "URLBase").filter(|u| u.starts_with("http"));
    let base_ref = url_base.as_deref().unwrap_or(location_url);
    let control_url = resolve_http_url(base_ref, &avt_ctrl_rel)?;
    let rendering_control_url = find_service_control_url(xml, "renderingcontrol")
        .and_then(|rel| resolve_http_url(base_ref, &rel))
        .unwrap_or_default();

    let friendly_name = extract_xml_tag_ci(xml, "friendlyName").unwrap_or_else(|| format!("TV ({peer_ip})"));
    let model_name = extract_xml_tag_ci(xml, "modelName").unwrap_or_default();
    let udn = extract_xml_tag_ci(xml, "UDN").unwrap_or_default();
    let host_ip = extract_host_from_url(location_url).unwrap_or_else(|| peer_ip.to_string());

    Some(DlnaRendererDevice {
        udn,
        friendly_name,
        model_name,
        host_ip,
        location_url: location_url.to_string(),
        av_transport_control_url: control_url,
        rendering_control_url,
    })
}

fn find_service_control_url(xml: &str, service_token: &str) -> Option<String> {
    let low = xml.to_ascii_lowercase();
    let needle = service_token.to_ascii_lowercase();
    let mut offset = 0usize;
    while let Some(rel_start) = low[offset..].find("<service>") {
        let start = offset + rel_start;
        let Some(rel_end) = low[start..].find("</service>") else { break; };
        let block = &xml[start..start + rel_end + 10];
        if block.to_ascii_lowercase().contains(&needle) {
            if let Some(ctrl) = extract_xml_tag_ci(block, "controlURL") {
                if !ctrl.trim().is_empty() {
                    return Some(ctrl.trim().to_string());
                }
            }
        }
        offset = start + rel_end + 10;
    }
    None
}

fn extract_host_from_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://"))?;
    let host_port = rest.split('/').next()?;
    Some(host_port.split(':').next()?.to_string())
}

fn resolve_http_url(base_url: &str, rel: &str) -> Option<String> {
    let r = rel.trim();
    if r.starts_with("http://") || r.starts_with("https://") {
        return Some(r.to_string());
    }
    let scheme_end = base_url.find("://")?;
    let after_scheme = &base_url[scheme_end + 3..];
    let authority = after_scheme.split('/').next()?;
    let origin = format!("{}://{authority}", &base_url[..scheme_end]);
    if r.starts_with('/') {
        Some(format!("{origin}{r}"))
    } else {
        let base_dir = base_url
            .rfind('/')
            .filter(|&idx| idx > scheme_end + 3)
            .map(|idx| &base_url[..=idx])
            .unwrap_or(&origin);
        if base_dir.ends_with('/') {
            Some(format!("{base_dir}{r}"))
        } else {
            Some(format!("{base_dir}/{r}"))
        }
    }
}

/// Sends a media URL (local LAN bridge `/offline/...` or `/stream/...`) to a Smart TV via UPnP AVTransport.
pub async fn cast_media_to_renderer(
    device: &DlnaRendererDevice,
    media_url: &str,
    title: &str,
    mime: &str,
    poster_url: Option<&str>,
) -> Result<(), String> {
    cast_media_internal(device, media_url, title, None, mime, poster_url, false).await
}

/// Sends either a seekable VOD stream or a live FFmpeg remux stream to Smart TV.
pub async fn cast_stream_to_renderer(
    device: &DlnaRendererDevice,
    media_url: &str,
    title: &str,
    mime: &str,
    poster_url: Option<&str>,
    live_remux: bool,
) -> Result<(), String> {
    cast_media_internal(device, media_url, title, None, mime, poster_url, live_remux).await
}

/// Sends an audio track with optional artist metadata to a Smart TV / DLNA speaker via UPnP AVTransport.
pub async fn cast_audio_to_renderer(
    device: &DlnaRendererDevice,
    media_url: &str,
    title: &str,
    artist: Option<&str>,
    mime: &str,
    cover_url: Option<&str>,
) -> Result<(), String> {
    cast_media_internal(device, media_url, title, artist, mime, cover_url, false).await
}

async fn cast_media_internal(
    device: &DlnaRendererDevice,
    media_url: &str,
    title: &str,
    artist: Option<&str>,
    mime: &str,
    poster_url: Option<&str>,
    live_remux: bool,
) -> Result<(), String> {
    let http = tv_http_client();
    if device.av_transport_control_url.trim().is_empty() {
        return Err("У выбранного ТВ нет адреса управления AVTransport.".to_string());
    }
    if stop_renderer(device).await.is_ok() {
        // Older Philips/Saphi UPnP stacks often reset port 49153 right after Stop.
        tokio::time::sleep(Duration::from_millis(150)).await;
    }

    let art = poster_url
        .map(str::trim)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .map(|u| format!("<upnp:albumArtURI>{}</upnp:albumArtURI>", xml_escape(u)))
        .unwrap_or_default();
    let artist_xml = artist
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(|a| format!("<upnp:artist>{}</upnp:artist>", xml_escape(a)))
        .unwrap_or_default();
    let upnp_class = if mime.starts_with("audio/") {
        "object.item.audioItem.musicTrack"
    } else {
        "object.item.videoItem"
    };
    let dlna_flags = if live_remux {
        DLNA_FLAGS_LIVE_TS
    } else {
        DLNA_FLAGS_SEEKABLE
    };
    let didl = format!(
        "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" xmlns:dlna=\"urn:schemas-dlna-org:metadata-1-0/\">\
         <item id=\"0\" parentID=\"-1\" restricted=\"1\">\
         <dc:title>{}</dc:title>{artist_xml}<upnp:class>{upnp_class}</upnp:class>{art}\
         <res protocolInfo=\"http-get:*:{mime}:{dlna_flags}\">{}</res>\
         </item></DIDL-Lite>",
        xml_escape(title),
        xml_escape(media_url),
    );

    let set_uri_body = soap_envelope(&format!(
        "<u:SetAVTransportURI xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\">\
         <InstanceID>0</InstanceID><CurrentURI>{}</CurrentURI>\
         <CurrentURIMetaData>{}</CurrentURIMetaData></u:SetAVTransportURI>",
        xml_escape(media_url),
        xml_escape(&didl),
    ));
    send_avt_soap_retry(http, &device.av_transport_control_url, "SetAVTransportURI", set_uri_body, 5500)
        .await?;

    let play_body = soap_envelope(
        "<u:Play xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID><Speed>1</Speed></u:Play>",
    );
    send_avt_soap_retry(http, &device.av_transport_control_url, "Play", play_body, 5500).await?;
    Ok(())
}

/// Sends AVTransport:Stop to a Smart TV / DLNA renderer.
pub async fn stop_renderer(device: &DlnaRendererDevice) -> Result<(), String> {
    if device.av_transport_control_url.trim().is_empty() {
        return Ok(());
    }
    let http = tv_http_client();
    let stop_body = soap_envelope(
        "<u:Stop xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID></u:Stop>",
    );
    send_avt_soap(http, &device.av_transport_control_url, "Stop", stop_body, 1800)
        .await
        .map(|_| ())
}

/// Queries UPnP AVTransport:GetTransportInfo and returns `<CurrentTransportState>` (e.g. `PLAYING`, `STOPPED`).
pub async fn get_renderer_transport_state(device: &DlnaRendererDevice) -> Result<String, String> {
    if device.av_transport_control_url.trim().is_empty() {
        return Err("Нет адреса AVTransport".to_string());
    }
    let http = tv_http_client();
    let body = soap_envelope(
        "<u:GetTransportInfo xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID></u:GetTransportInfo>",
    );
    let xml = send_avt_soap(http, &device.av_transport_control_url, "GetTransportInfo", body, 2200).await?;
    extract_xml_tag_ci(&xml, "CurrentTransportState")
        .map(|s| s.trim().to_ascii_uppercase())
        .ok_or_else(|| "Не удалось прочитать статус ТВ".to_string())
}

pub(super) fn soap_envelope(inner: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\">\
         <s:Body>{inner}</s:Body></s:Envelope>"
    )
}

pub(super) async fn send_avt_soap(
    http: &Client,
    control_url: &str,
    action: &str,
    body: String,
    timeout_ms: u64,
) -> Result<String, String> {
    send_upnp_soap(
        http,
        control_url,
        "urn:schemas-upnp-org:service:AVTransport:1",
        action,
        body,
        timeout_ms,
    )
    .await
}

async fn send_avt_soap_retry(
    http: &Client,
    control_url: &str,
    action: &str,
    body: String,
    timeout_ms: u64,
) -> Result<String, String> {
    match send_avt_soap(http, control_url, action, body.clone(), timeout_ms).await {
        Ok(res) => Ok(res),
        Err(err) if is_dlna_connection_error(&err) => {
            tokio::time::sleep(Duration::from_millis(350)).await;
            send_avt_soap(http, control_url, action, body, timeout_ms).await
        }
        Err(err) => Err(err),
    }
}

pub(super) async fn send_upnp_soap(
    http: &Client,
    control_url: &str,
    service_urn: &str,
    action: &str,
    body: String,
    timeout_ms: u64,
) -> Result<String, String> {
    let soap_action = format!("\"{service_urn}#{action}\"");
    let resp = http
        .post(control_url)
        .timeout(Duration::from_millis(timeout_ms))
        .header("Content-Type", "text/xml; charset=\"utf-8\"")
        .header("SOAPACTION", soap_action)
        .header("Connection", "close")
        .body(body)
        .send()
        .await
        .map_err(|e| format!("ТВ не отвечает ({action}): {e}"))?;

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let err_desc = extract_xml_tag_ci(&text, "errorDescription")
            .or_else(|| extract_xml_tag_ci(&text, "faultstring"))
            .unwrap_or_else(|| format!("HTTP {status}"));
        return Err(format!("ТВ отклонил {action}: {err_desc}"));
    }
    Ok(text)
}
