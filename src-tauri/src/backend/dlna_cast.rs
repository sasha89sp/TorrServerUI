//! Minimal SSDP MediaRenderer discovery & UPnP AVTransport:1 cast for Smart TVs.

use std::collections::HashSet;
use std::net::UdpSocket;
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DlnaTvDevice {
    pub name: String,
    pub location: String,
    pub control_url: String,
}

fn extract_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].trim().to_string())
}

fn resolve_control_url(base_location: &str, ctrl: &str) -> String {
    if ctrl.starts_with("http://") || ctrl.starts_with("https://") {
        return ctrl.to_string();
    }
    if let Ok(base) = url::Url::parse(base_location) {
        if let Ok(joined) = base.join(ctrl) {
            return joined.to_string();
        }
    }
    ctrl.to_string()
}

pub async fn discover_tvs(http: &Client, timeout_ms: u64) -> Result<Vec<DlnaTvDevice>, String> {
    let locations: Vec<String> = tokio::task::spawn_blocking(move || {
        let mut found = HashSet::new();
        let sock = match UdpSocket::bind("0.0.0.0:0") {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let _ = sock.set_read_timeout(Some(Duration::from_millis(300)));
        let msg = concat!(
            "M-SEARCH * HTTP/1.1\r\n",
            "HOST: 239.255.255.250:1900\r\n",
            "MAN: \"ssdp:discover\"\r\n",
            "MX: 2\r\n",
            "ST: urn:schemas-upnp-org:device:MediaRenderer:1\r\n\r\n"
        );
        let _ = sock.send_to(msg.as_bytes(), "239.255.255.250:1900");
        let deadline = Instant::now() + Duration::from_millis(timeout_ms.clamp(800, 4000));
        let mut buf = [0u8; 2048];
        while Instant::now() < deadline {
            if let Ok((n, _)) = sock.recv_from(&mut buf) {
                let text = String::from_utf8_lossy(&buf[..n]);
                for line in text.lines() {
                    if line.to_ascii_lowercase().starts_with("location:") {
                        let loc = line[9..].trim().to_string();
                        if loc.starts_with("http") {
                            found.insert(loc);
                        }
                    }
                }
            }
        }
        found.into_iter().collect::<Vec<_>>()
    })
    .await
    .map_err(|e| e.to_string())?;

    let mut devices = Vec::new();
    for loc in locations {
        if let Ok(resp) = http.get(&loc).timeout(Duration::from_secs(3)).send().await {
            if let Ok(xml) = resp.text().await {
                let name = extract_tag(&xml, "friendlyName").unwrap_or_else(|| "Smart TV".to_string());
                let av_pos = xml.find("AVTransport:1").unwrap_or(0);
                let slice = &xml[av_pos..];
                if let Some(ctrl_rel) = extract_tag(slice, "controlURL") {
                    devices.push(DlnaTvDevice {
                        name,
                        control_url: resolve_control_url(&loc, &ctrl_rel),
                        location: loc,
                    });
                }
            }
        }
    }
    Ok(devices)
}

async fn soap_call(http: &Client, control_url: &str, action: &str, body_xml: &str) -> Result<(), String> {
    let envelope = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/">
<s:Body>{body_xml}</s:Body>
</s:Envelope>"#
    );
    let resp = http
        .post(control_url)
        .header("Content-Type", "text/xml; charset=\"utf-8\"")
        .header("SOAPAction", format!("\"urn:schemas-upnp-org:service:AVTransport:1#{action}\""))
        .header("Connection", "close")
        .body(envelope)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .map_err(|e| format!("DLNA {action} ошибка: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("DLNA {action} HTTP {}", resp.status()));
    }
    Ok(())
}

pub async fn cast_url_to_tv(http: &Client, control_url: &str, media_url: &str, title: &str) -> Result<(), String> {
    let _ = soap_call(
        http,
        control_url,
        "Stop",
        r#"<u:Stop xmlns:u="urn:schemas-upnp-org:service:AVTransport:1"><InstanceID>0</InstanceID></u:Stop>"#,
    )
    .await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    let esc_url = media_url.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let esc_title = title.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let lower_u = media_url.to_ascii_lowercase();
    let is_audio = lower_u.contains(".mp3")
        || lower_u.contains(".m4a")
        || lower_u.contains(".ogg")
        || lower_u.contains(".flac")
        || lower_u.contains(".aac")
        || lower_u.contains(".wav")
        || lower_u.contains("audius.co")
        || lower_u.contains("dzcdn.net")
        || lower_u.contains("mzstatic.com");
    let upnp_class = if is_audio {
        "object.item.audioItem.musicTrack"
    } else {
        "object.item.videoItem"
    };
    let meta = format!(
        "&lt;DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\"&gt;&lt;item id=\"0\" parentID=\"-1\" restricted=\"1\"&gt;&lt;dc:title&gt;{esc_title}&lt;/dc:title&gt;&lt;upnp:class&gt;{upnp_class}&lt;/upnp:class&gt;&lt;/item&gt;&lt;/DIDL-Lite&gt;"
    );
    let set_body = format!(
        r#"<u:SetAVTransportURI xmlns:u="urn:schemas-upnp-org:service:AVTransport:1"><InstanceID>0</InstanceID><CurrentURI>{esc_url}</CurrentURI><CurrentURIMetaData>{meta}</CurrentURIMetaData></u:SetAVTransportURI>"#
    );
    soap_call(http, control_url, "SetAVTransportURI", &set_body).await?;
    soap_call(
        http,
        control_url,
        "Play",
        r#"<u:Play xmlns:u="urn:schemas-upnp-org:service:AVTransport:1"><InstanceID>0</InstanceID><Speed>1</Speed></u:Play>"#,
    )
    .await
}

pub async fn control_tv(http: &Client, control_url: &str, action: &str) -> Result<(), String> {
    let xml_action = match action {
        "pause" => (
            "Pause",
            r#"<u:Pause xmlns:u="urn:schemas-upnp-org:service:AVTransport:1"><InstanceID>0</InstanceID></u:Pause>"#,
        ),
        "play" => (
            "Play",
            r#"<u:Play xmlns:u="urn:schemas-upnp-org:service:AVTransport:1"><InstanceID>0</InstanceID><Speed>1</Speed></u:Play>"#,
        ),
        "stop" => (
            "Stop",
            r#"<u:Stop xmlns:u="urn:schemas-upnp-org:service:AVTransport:1"><InstanceID>0</InstanceID></u:Stop>"#,
        ),
        _ => return Err(format!("Неизвестная команда ТВ: {action}")),
    };
    soap_call(http, control_url, xml_action.0, xml_action.1).await
}
