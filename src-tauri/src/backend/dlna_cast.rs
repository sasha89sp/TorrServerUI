//! Multi-NIC SSDP MediaRenderer discovery & UPnP AVTransport:1 cast for Smart TVs.
//! Hardened for 10-year-old Samsung (Orsay / early Tizen) and Philips (NetTV / Saphi / Android) on Windows & macOS.

use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use torrserver_core::percent_encode_basic;

use crate::backend::dlna_server::{extract_xml_tag_ci, xml_escape};
use crate::backend::lan_bridge_http::{guess_mime_from_url, DLNA_FLAGS_SEEKABLE};
use crate::backend::net_lan::{
    bind_ssdp_search_socket, detect_all_lan_ipv4s, detect_lan_ip, rewrite_loopback_to_lan,
};
use crate::backend::sidecars::find_binary_on_disk;

const DLNA_FLAGS_LIVE_TS: &str =
    "DLNA.ORG_OP=00;DLNA.ORG_CI=1;DLNA.ORG_FLAGS=01700000000000000000000000000000";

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
    pub is_legacy_tv: bool,
}

fn tv_http_client() -> &'static Client {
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

fn find_service_control_url(xml: &str, service_token: &str) -> Option<String> {
    let low = xml.to_ascii_lowercase();
    let needle = service_token.to_ascii_lowercase();
    let mut offset = 0usize;
    while let Some(rel_start) = low[offset..].find("<service") {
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

fn resolve_control_url(base_url: &str, ctrl: &str) -> String {
    let c = ctrl.trim();
    if c.starts_with("http://") || c.starts_with("https://") {
        return c.to_string();
    }
    if let Ok(base) = url::Url::parse(base_url) {
        if let Ok(joined) = base.join(c) {
            return joined.to_string();
        }
    }
    c.to_string()
}

fn detect_legacy_tv_model(name: &str, model: &str, manufacturer: &str) -> bool {
    let combo = format!("{name} {model} {manufacturer}").to_ascii_lowercase();
    combo.contains("samsung")
        || combo.contains("philips")
        || combo.contains("allshare")
        || combo.contains("nettv")
        || combo.contains("saphi")
        || combo.contains("ue")
        || combo.contains("un")
        || combo.contains("ps")
        || combo.contains("bravia")
        || combo.contains("netcast")
}

fn decode_xml_entities(raw: &str) -> String {
    let mut s = raw
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&#X27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    if s.contains("&#") {
        let mut out = String::with_capacity(s.len());
        let mut rest = s.as_str();
        while let Some(pos) = rest.find("&#") {
            out.push_str(&rest[..pos]);
            let after = &rest[pos + 2..];
            if let Some(semi) = after.find(';') {
                let code = &after[..semi];
                let ch = if let Some(hex) = code.strip_prefix('x').or_else(|| code.strip_prefix('X')) {
                    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                } else {
                    code.parse::<u32>().ok().and_then(char::from_u32)
                };
                if let Some(c) = ch {
                    out.push(c);
                    rest = &after[semi + 1..];
                    continue;
                }
            }
            out.push_str("&#");
            rest = after;
        }
        out.push_str(rest);
        s = out;
    }
    s.replace("&amp;", "&").trim().to_string()
}

fn parse_renderer_xml(location: &str, peer_ip: &str, xml: &str) -> Option<(String, DlnaTvDevice)> {
    let ctrl_rel = find_service_control_url(xml, "avtransport")?;
    let url_base = extract_xml_tag_ci(xml, "URLBase").filter(|u| u.starts_with("http"));
    let base_ref = url_base.as_deref().unwrap_or(location);
    let control_url = resolve_control_url(base_ref, &ctrl_rel);
    let rendering_control_url = find_service_control_url(xml, "renderingcontrol")
        .map(|rel| resolve_control_url(base_ref, &rel))
        .unwrap_or_default();

    let name = extract_xml_tag_ci(xml, "friendlyName")
        .map(|s| decode_xml_entities(&s))
        .unwrap_or_else(|| format!("Smart TV ({peer_ip})"));
    let model = extract_xml_tag_ci(xml, "modelName")
        .map(|s| decode_xml_entities(&s))
        .unwrap_or_default();
    let manufacturer = extract_xml_tag_ci(xml, "manufacturer")
        .map(|s| decode_xml_entities(&s))
        .unwrap_or_default();
    let udn = extract_xml_tag_ci(xml, "UDN").unwrap_or_default();
    let host_ip = url::Url::parse(location)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| peer_ip.to_string());
    let is_legacy_tv = detect_legacy_tv_model(&name, &model, &manufacturer);

    let dedup = if udn.is_empty() { control_url.clone() } else { udn };
    Some((
        dedup,
        DlnaTvDevice {
            name,
            model,
            manufacturer,
            host_ip,
            location: location.to_string(),
            control_url,
            rendering_control_url,
            is_legacy_tv,
        },
    ))
}

pub async fn discover_tvs(_http: &Client, timeout_ms: u64) -> Result<Vec<DlnaTvDevice>, String> {
    let locations: HashMap<String, String> = tokio::task::spawn_blocking(move || {
        let mut ifaces = detect_all_lan_ipv4s();
        if !ifaces.contains(&Ipv4Addr::UNSPECIFIED) {
            ifaces.push(Ipv4Addr::UNSPECIFIED);
        }
        let sockets: Vec<std::net::UdpSocket> = ifaces
            .into_iter()
            .filter_map(bind_ssdp_search_socket)
            .collect();
        if sockets.is_empty() {
            return HashMap::new();
        }

        let probes = [
            "urn:schemas-upnp-org:device:MediaRenderer:1",
            "urn:schemas-upnp-org:service:AVTransport:1",
            "upnp:rootdevice",
            "ssdp:all",
        ];

        for pass in 0..2 {
            for sock in &sockets {
                for st in &probes {
                    let msg = format!(
                        "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {st}\r\n\r\n"
                    );
                    let _ = sock.send_to(msg.as_bytes(), "239.255.255.250:1900");
                }
            }
            if pass == 0 {
                std::thread::sleep(Duration::from_millis(140));
            }
        }

        let mut found: HashMap<String, String> = HashMap::new();
        let deadline = Instant::now() + Duration::from_millis(timeout_ms.clamp(900, 5000));
        let mut buf = [0u8; 2048];
        while Instant::now() < deadline {
            for sock in &sockets {
                if let Ok((n, peer)) = sock.recv_from(&mut buf) {
                    let text = String::from_utf8_lossy(&buf[..n]);
                    if let Some(loc) = text.lines().find_map(|l| {
                        l.split_once(':')
                            .filter(|(k, _)| k.trim().eq_ignore_ascii_case("location"))
                            .map(|(_, v)| v.trim().to_string())
                    }) {
                        if loc.starts_with("http://") || loc.starts_with("https://") {
                            found.entry(loc).or_insert_with(|| peer.ip().to_string());
                        }
                    }
                }
            }
        }
        found
    })
    .await
    .map_err(|e| e.to_string())?;

    let client = tv_http_client();
    let mut devices = Vec::new();
    let mut seen_keys = HashSet::new();
    for (loc, peer_ip) in locations {
        let Ok(resp) = client.get(&loc).timeout(Duration::from_millis(2400)).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(xml) = resp.text().await else { continue; };
        if let Some((dedup_key, dev)) = parse_renderer_xml(&loc, &peer_ip, &xml) {
            if seen_keys.insert(dedup_key) {
                devices.push(dev);
            }
        }
    }

    devices.sort_by(|a, b| {
        b.is_legacy_tv
            .cmp(&a.is_legacy_tv)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(devices)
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

pub(super) async fn send_set_uri_and_play(
    control_url: &str,
    stream_url: &str,
    title: &str,
    mime: &str,
    poster_url: Option<&str>,
    live_remux: bool,
    subtitle_url: Option<&str>,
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
    let sec_ns = if caption.is_empty() {
        ""
    } else {
        " xmlns:sec=\"http://www.sec.co.kr/\""
    };
    let upnp_class = if mime.starts_with("audio/") {
        "object.item.audioItem.musicTrack"
    } else {
        "object.item.videoItem"
    };
    let dlna_flags = if live_remux { DLNA_FLAGS_LIVE_TS } else { DLNA_FLAGS_SEEKABLE };
    let didl = format!(
        "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" xmlns:dlna=\"urn:schemas-dlna-org:metadata-1-0/\"{sec_ns}>\
         <item id=\"0\" parentID=\"-1\" restricted=\"1\">\
         <dc:title>{}</dc:title><upnp:class>{upnp_class}</upnp:class>{art}{caption}\
         <res protocolInfo=\"http-get:*:{mime}:{dlna_flags}\">{}</res>\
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
    soap_avt_retry(control_url, "SetAVTransportURI", set_body, 6000).await?;

    let play_body = "<u:Play xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID><Speed>1</Speed></u:Play>".to_string();
    soap_avt_retry(control_url, "Play", play_body, 6000).await?;
    Ok(())
}

pub async fn cast_url_to_tv(
    _http: &Client,
    userdata_dir: &Path,
    control_url: &str,
    media_url: &str,
    title: &str,
    poster_url: Option<&str>,
    remux_legacy: bool,
    lan_bridge_base: Option<&str>,
) -> Result<(), String> {
    let lan_ip = detect_lan_ip();
    let effective_url = rewrite_loopback_to_lan(media_url, &lan_ip);
    let mime = guess_mime_from_url(&effective_url);
    let is_audio = mime.starts_with("audio/");
    let has_ffmpeg = find_binary_on_disk(userdata_dir, &["ffmpeg.exe", "ffmpeg"]).is_some();

    let stop_body = "<u:Stop xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\"><InstanceID>0</InstanceID></u:Stop>".to_string();
    if soap_call(control_url, "urn:schemas-upnp-org:service:AVTransport:1", "Stop", stop_body, 2000).await.is_ok() {
        // Older Philips & Samsung Orsay UPnP stacks often reset their TCP socket right after Stop.
        tokio::time::sleep(Duration::from_millis(220)).await;
    }

    if remux_legacy && !is_audio && has_ffmpeg && !effective_url.contains("/tv-remux/") {
        if let Some(base) = lan_bridge_base {
            let remux_url = format!(
                "{}/tv-remux/stream.ts?url={}",
                base.trim_end_matches('/'),
                percent_encode_basic(&effective_url)
            );
            return send_set_uri_and_play(control_url, &remux_url, title, "video/mp2t", poster_url, true, None).await;
        }
    }

    match send_set_uri_and_play(control_url, &effective_url, title, mime, poster_url, false, None).await {
        Ok(()) => Ok(()),
        Err(err) if !is_audio && has_ffmpeg && is_legacy_codec_rejection(&err) => {
            if let Some(base) = lan_bridge_base {
                let remux_url = format!(
                    "{}/tv-remux/stream.ts?url={}",
                    base.trim_end_matches('/'),
                    percent_encode_basic(&effective_url)
                );
                send_set_uri_and_play(control_url, &remux_url, title, "video/mp2t", poster_url, true, None).await
            } else {
                Err(err)
            }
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
