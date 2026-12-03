use reqwest::Client;
use std::collections::HashSet;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::{TcpStream, UdpSocket};
use tokio::task::JoinHandle;
use torrserver_core::percent_encode_basic;

use super::lan_bridge::LanBridgeState;
use super::lan_bridge_http::{guess_mime_type, write_simple_response, ParsedHttpRequest};
use super::lan_bridge_msx::{build_offline_file_url, fetch_tv_catalog, is_video_or_audio_name};

const SSDP_MCAST: Ipv4Addr = Ipv4Addr::new(239, 255, 255, 250);
const DLNA_FLAGS: &str = "DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000";

pub(super) fn xml_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 16);
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

pub(super) fn extract_xml_tag_ci(xml: &str, tag: &str) -> Option<String> {
    let low = xml.to_ascii_lowercase();
    let tag_low = tag.to_ascii_lowercase();
    for needle in [format!("<{tag_low}>"), format!("<{tag_low} "), format!(":{tag_low}>"), format!(":{tag_low} ")] {
        let Some(pos) = low.find(&needle) else { continue; };
        let Some(gt_rel) = low[pos..].find('>') else { continue; };
        let start = pos + gt_rel + 1;
        let close_plain = format!("</{tag_low}>");
        let close_ns = format!(":{tag_low}>");
        let end_pos = low[start..].find(&close_plain).or_else(|| {
            low[start..].find(&close_ns).and_then(|p| low[start..start + p].rfind("</"))
        })?;
        return Some(xml[start..start + end_pos].trim().to_string());
    }
    None
}

fn deterministic_udn(lan_ip: &str) -> String {
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    for b in format!("TorrServerUI-DMS-{lan_ip}").bytes() {
        h1 = (h1 ^ (b as u64)).wrapping_mul(0x100000001b3);
        h2 = (h2 ^ (b as u64)).wrapping_mul(0x9e3779b97f4a7c15);
    }
    format!(
        "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
        (h1 >> 32) as u32,
        ((h1 >> 16) & 0xffff) as u16,
        (h1 & 0x0fff) as u16,
        ((h2 >> 48) & 0x0fff) as u16,
        h2 & 0xffff_ffff_ffff
    )
}

pub fn spawn_dlna_ssdp_responder(state_arc: Arc<Mutex<LanBridgeState>>, enabled: bool) -> Option<JoinHandle<()>> {
    if !enabled {
        return None;
    }
    Some(tokio::spawn(async move {
        let mcast_addr: SocketAddr = (SSDP_MCAST, 1900).into();
        let (sock, can_listen) = match UdpSocket::bind("0.0.0.0:1900").await {
            Ok(s) => {
                let _ = s.join_multicast_v4(SSDP_MCAST, Ipv4Addr::UNSPECIFIED);
                let _ = s.set_multicast_loop_v4(true);
                (s, true)
            }
            Err(_) => {
                let Ok(s) = UdpSocket::bind("0.0.0.0:0").await else { return; };
                (s, false)
            }
        };

        let mut buf = [0u8; 2048];
        let mut notify_tick = tokio::time::interval(Duration::from_secs(24));
        loop {
            if !can_listen {
                notify_tick.tick().await;
                send_ssdp_notify(&sock, mcast_addr, &state_arc).await;
                continue;
            }
            tokio::select! {
                _ = notify_tick.tick() => {
                    send_ssdp_notify(&sock, mcast_addr, &state_arc).await;
                }
                recv = sock.recv_from(&mut buf) => {
                    let Ok((n, peer)) = recv else { continue; };
                    let text = String::from_utf8_lossy(&buf[..n]);
                    if !text.starts_with("M-SEARCH") {
                        continue;
                    }
                    let (dlna_on, lan_ip, port) = state_arc
                        .lock()
                        .map(|s| (s.dlna_enabled, s.lan_ip.clone(), s.port))
                        .unwrap_or((false, "127.0.0.1".into(), 8091));
                    if !dlna_on {
                        continue;
                    }
                    let st = text
                        .lines()
                        .find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("st")).map(|(_, v)| v.trim().to_string()))
                        .unwrap_or_default();
                    let udn = deterministic_udn(&lan_ip);
                    let loc = format!("http://{lan_ip}:{port}/dlna/device.xml");
                    let targets: Vec<String> = if st.eq_ignore_ascii_case("ssdp:all") {
                        vec![
                            "upnp:rootdevice".into(),
                            format!("uuid:{udn}"),
                            "urn:schemas-upnp-org:device:MediaServer:1".into(),
                            "urn:schemas-upnp-org:service:ContentDirectory:1".into(),
                            "urn:schemas-upnp-org:service:ConnectionManager:1".into(),
                        ]
                    } else if matches!(
                        st.as_str(),
                        "upnp:rootdevice"
                            | "urn:schemas-upnp-org:device:MediaServer:1"
                            | "urn:schemas-upnp-org:service:ContentDirectory:1"
                            | "urn:schemas-upnp-org:service:ConnectionManager:1"
                    ) || st == format!("uuid:{udn}") {
                        vec![st]
                    } else {
                        Vec::new()
                    };
                    for target in targets {
                        let usn = if target.starts_with("uuid:") { target.clone() } else { format!("uuid:{udn}::{target}") };
                        let pkt = format!(
                            "HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=1800\r\nEXT:\r\nLOCATION: {loc}\r\nSERVER: Windows/10 UPnP/1.0 TorrServerUI/1.1\r\nST: {target}\r\nUSN: {usn}\r\n\r\n"
                        );
                        let _ = sock.send_to(pkt.as_bytes(), peer).await;
                    }
                }
            }
        }
    }))
}

async fn send_ssdp_notify(sock: &UdpSocket, mcast_addr: SocketAddr, state_arc: &Arc<Mutex<LanBridgeState>>) {
    let (dlna_on, lan_ip, port) = state_arc
        .lock()
        .map(|s| (s.dlna_enabled, s.lan_ip.clone(), s.port))
        .unwrap_or((false, "127.0.0.1".into(), 8091));
    if !dlna_on {
        return;
    }
    let udn = deterministic_udn(&lan_ip);
    let loc = format!("http://{lan_ip}:{port}/dlna/device.xml");
    let nts = [
        "upnp:rootdevice".to_string(),
        format!("uuid:{udn}"),
        "urn:schemas-upnp-org:device:MediaServer:1".to_string(),
        "urn:schemas-upnp-org:service:ContentDirectory:1".to_string(),
        "urn:schemas-upnp-org:service:ConnectionManager:1".to_string(),
    ];
    for nt in nts {
        let usn = if nt.starts_with("uuid:") { nt.clone() } else { format!("uuid:{udn}::{nt}") };
        let pkt = format!(
            "NOTIFY * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nCACHE-CONTROL: max-age=1800\r\nLOCATION: {loc}\r\nNT: {nt}\r\nNTS: ssdp:alive\r\nSERVER: Windows/10 UPnP/1.0 TorrServerUI/1.1\r\nUSN: {usn}\r\n\r\n"
        );
        let _ = sock.send_to(pkt.as_bytes(), mcast_addr).await;
    }
}

pub(super) async fn handle_dlna_request(
    stream: &mut TcpStream,
    http: &Client,
    snap: &LanBridgeState,
    req: &ParsedHttpRequest,
    head_only: bool,
) -> bool {
    if !req.path.starts_with("/dlna/") {
        return false;
    }
    if !snap.dlna_enabled {
        write_simple_response(stream, "404 Not Found", "text/plain", b"DLNA disabled", head_only).await;
        return true;
    }
    let base = format!("http://{}:{}", snap.lan_ip, snap.port);
    match req.path.as_str() {
        "/dlna/device.xml" => {
            let udn = deterministic_udn(&snap.lan_ip);
            let xml = format!(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
                 <root xmlns=\"urn:schemas-upnp-org:device-1-0\" xmlns:dlna=\"urn:schemas-dlna-org:device-1-0\">\
                 <specVersion><major>1</major><minor>0</minor></specVersion>\
                 <URLBase>{base}</URLBase>\
                 <device>\
                 <deviceType>urn:schemas-upnp-org:device:MediaServer:1</deviceType>\
                 <dlna:X_DLNADOC>DMS-1.50</dlna:X_DLNADOC>\
                 <friendlyName>TorrServerUI LAN</friendlyName>\
                 <manufacturer>TorrServerUI</manufacturer>\
                 <modelName>TorrServerUI MediaServer</modelName>\
                 <modelNumber>1.1</modelNumber>\
                 <UDN>uuid:{udn}</UDN>\
                 <serviceList>\
                 <service><serviceType>urn:schemas-upnp-org:service:ContentDirectory:1</serviceType><serviceId>urn:upnp-org:serviceId:ContentDirectory</serviceId><SCPDURL>/dlna/cds.xml</SCPDURL><controlURL>/dlna/control/cds</controlURL><eventSubURL>/dlna/event/cds</eventSubURL></service>\
                 <service><serviceType>urn:schemas-upnp-org:service:ConnectionManager:1</serviceType><serviceId>urn:upnp-org:serviceId:ConnectionManager</serviceId><SCPDURL>/dlna/cms.xml</SCPDURL><controlURL>/dlna/control/cms</controlURL><eventSubURL>/dlna/event/cms</eventSubURL></service>\
                 </serviceList></device></root>"
            );
            write_simple_response(stream, "200 OK", "text/xml; charset=\"utf-8\"", xml.as_bytes(), head_only).await;
            true
        }
        "/dlna/cds.xml" => {
            write_simple_response(stream, "200 OK", "text/xml; charset=\"utf-8\"", CDS_SCPD_XML.as_bytes(), head_only).await;
            true
        }
        "/dlna/cms.xml" => {
            write_simple_response(stream, "200 OK", "text/xml; charset=\"utf-8\"", CMS_SCPD_XML.as_bytes(), head_only).await;
            true
        }
        "/dlna/control/cms" => {
            let soap = handle_cms_soap(req);
            write_simple_response(stream, "200 OK", "text/xml; charset=\"utf-8\"", soap.as_bytes(), head_only).await;
            true
        }
        "/dlna/control/cds" => {
            let soap = handle_cds_soap(http, snap, &base, req).await;
            write_simple_response(stream, "200 OK", "text/xml; charset=\"utf-8\"", soap.as_bytes(), head_only).await;
            true
        }
        _ => {
            write_simple_response(stream, "200 OK", "text/plain", b"", head_only).await;
            true
        }
    }
}

fn soap_envelope(body_inner: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\">\
         <s:Body>{body_inner}</s:Body></s:Envelope>"
    )
}

fn handle_cms_soap(req: &ParsedHttpRequest) -> String {
    let action = req.headers.get("soapaction").map(String::as_str).unwrap_or("");
    let body = String::from_utf8_lossy(&req.body);
    if action.contains("GetCurrentConnectionIDs") || body.contains("GetCurrentConnectionIDs") {
        return soap_envelope("<u:GetCurrentConnectionIDsResponse xmlns:u=\"urn:schemas-upnp-org:service:ConnectionManager:1\"><ConnectionIDs>0</ConnectionIDs></u:GetCurrentConnectionIDsResponse>");
    }
    if action.contains("GetCurrentConnectionInfo") || body.contains("GetCurrentConnectionInfo") {
        return soap_envelope("<u:GetCurrentConnectionInfoResponse xmlns:u=\"urn:schemas-upnp-org:service:ConnectionManager:1\"><RcsID>-1</RcsID><AVTransportID>-1</AVTransportID><ProtocolInfo></ProtocolInfo><PeerConnectionManager></PeerConnectionManager><PeerConnectionID>-1</PeerConnectionID><Direction>Output</Direction><Status>OK</Status></u:GetCurrentConnectionInfoResponse>");
    }
    let protocols = [
        "http-get:*:video/x-matroska:DLNA.ORG_OP=01;DLNA.ORG_CI=0",
        "http-get:*:video/mp4:DLNA.ORG_OP=01;DLNA.ORG_CI=0",
        "http-get:*:video/x-msvideo:DLNA.ORG_OP=01;DLNA.ORG_CI=0",
        "http-get:*:video/avi:DLNA.ORG_OP=01;DLNA.ORG_CI=0",
        "http-get:*:video/mpeg:DLNA.ORG_OP=01;DLNA.ORG_CI=0",
        "http-get:*:video/mp2t:DLNA.ORG_OP=01;DLNA.ORG_CI=0",
        "http-get:*:video/quicktime:DLNA.ORG_OP=01;DLNA.ORG_CI=0",
        "http-get:*:video/webm:DLNA.ORG_OP=01;DLNA.ORG_CI=0",
        "http-get:*:audio/mpeg:DLNA.ORG_OP=01;DLNA.ORG_CI=0",
        "http-get:*:audio/flac:DLNA.ORG_OP=01;DLNA.ORG_CI=0",
    ]
    .join(",");
    soap_envelope(&format!(
        "<u:GetProtocolInfoResponse xmlns:u=\"urn:schemas-upnp-org:service:ConnectionManager:1\"><Source>{protocols}</Source><Sink></Sink></u:GetProtocolInfoResponse>"
    ))
}

async fn handle_cds_soap(http: &Client, snap: &LanBridgeState, base: &str, req: &ParsedHttpRequest) -> String {
    let action = req.headers.get("soapaction").map(String::as_str).unwrap_or("");
    let body = String::from_utf8_lossy(&req.body);
    if action.contains("GetSearchCapabilities") || body.contains("GetSearchCapabilities") {
        return soap_envelope("<u:GetSearchCapabilitiesResponse xmlns:u=\"urn:schemas-upnp-org:service:ContentDirectory:1\"><SearchCaps></SearchCaps></u:GetSearchCapabilitiesResponse>");
    }
    if action.contains("GetSortCapabilities") || body.contains("GetSortCapabilities") {
        return soap_envelope("<u:GetSortCapabilitiesResponse xmlns:u=\"urn:schemas-upnp-org:service:ContentDirectory:1\"><SortCaps>dc:title</SortCaps></u:GetSortCapabilitiesResponse>");
    }
    if action.contains("GetSystemUpdateID") || body.contains("GetSystemUpdateID") {
        return soap_envelope("<u:GetSystemUpdateIDResponse xmlns:u=\"urn:schemas-upnp-org:service:ContentDirectory:1\"><Id>1</Id></u:GetSystemUpdateIDResponse>");
    }

    let obj_id = extract_xml_tag_ci(&body, "ObjectID").unwrap_or_else(|| "0".into());
    let browse_flag = extract_xml_tag_ci(&body, "BrowseFlag").unwrap_or_else(|| "BrowseDirectChildren".into());
    let start_idx: usize = extract_xml_tag_ci(&body, "StartingIndex").and_then(|s| s.parse().ok()).unwrap_or(0);
    let req_cnt: usize = extract_xml_tag_ci(&body, "RequestedCount").and_then(|s| s.parse().ok()).unwrap_or(200);
    let req_cnt = if req_cnt == 0 { 500 } else { req_cnt.min(500) };

    let mut nodes: Vec<String> = Vec::new();
    if browse_flag.eq_ignore_ascii_case("BrowseMetadata") {
        let title = match obj_id.as_str() {
            "offline" => "На диске (Офлайн)",
            "matrix" => "Библиотека MatriX",
            _ => "TorrServerUI LAN",
        };
        nodes.push(didl_container(&obj_id, "0", title, 2, ""));
    } else if obj_id == "0" {
        let off_cnt = snap.offline_files.iter().filter(|e| Path::new(&e.save_path).is_file()).count();
        nodes.push(didl_container("offline", "0", "На диске (Офлайн)", off_cnt, ""));
        nodes.push(didl_container("matrix", "0", "Библиотека MatriX", 1, ""));
    } else if obj_id == "offline" {
        let mut seen = HashSet::new();
        for e in &snap.offline_files {
            if !Path::new(&e.save_path).is_file() || !seen.insert(e.id.clone()) {
                continue;
            }
            let title = if e.file_name.trim().is_empty() {
                e.torrent_title.clone()
            } else if e.torrent_title.trim().is_empty() {
                e.file_name.clone()
            } else {
                format!("{} — {}", e.torrent_title, e.file_name)
            };
            let url = build_offline_file_url(base, e);
            let mime = guess_mime_type(Path::new(&e.save_path));
            nodes.push(didl_item(&format!("off:{}", e.id), "offline", &title, &url, mime, e.size_bytes, &e.poster_url));
        }
    } else if obj_id == "matrix" {
        let catalog = fetch_tv_catalog(http, snap).await;
        for t in catalog {
            if t.files.len() == 1 {
                let f = &t.files[0];
                nodes.push(didl_item(&format!("file:{}:{}", t.hash, f.file_id), "matrix", &t.title, &f.url, f.mime, f.size_bytes, &t.poster_url));
            } else {
                nodes.push(didl_container(&format!("torrent:{}", t.hash), "matrix", &t.title, t.files.len(), &t.poster_url));
            }
        }
    } else if let Some(hash) = obj_id.strip_prefix("torrent:") {
        let catalog = fetch_tv_catalog(http, snap).await;
        if let Some(t) = catalog.into_iter().find(|t| t.hash.eq_ignore_ascii_case(hash)) {
            for f in t.files {
                nodes.push(didl_item(&format!("file:{}:{}", t.hash, f.file_id), &obj_id, &f.name, &f.url, f.mime, f.size_bytes, &t.poster_url));
            }
        }
    }

    let total = nodes.len();
    let sliced: String = nodes.into_iter().skip(start_idx).take(req_cnt).collect::<Vec<_>>().join("");
    let returned = if start_idx >= total { 0 } else { (total - start_idx).min(req_cnt) };
    let didl = format!(
        "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" xmlns:dlna=\"urn:schemas-dlna-org:metadata-1-0/\">{sliced}</DIDL-Lite>"
    );
    soap_envelope(&format!(
        "<u:BrowseResponse xmlns:u=\"urn:schemas-upnp-org:service:ContentDirectory:1\"><Result>{}</Result><NumberReturned>{returned}</NumberReturned><TotalMatches>{total}</TotalMatches><UpdateID>1</UpdateID></u:BrowseResponse>",
        xml_escape(&didl)
    ))
}

fn didl_container(id: &str, parent: &str, title: &str, child_count: usize, poster: &str) -> String {
    let art = if poster.starts_with("http") {
        format!("<upnp:albumArtURI>{}</upnp:albumArtURI>", xml_escape(poster))
    } else {
        String::new()
    };
    format!(
        "<container id=\"{}\" parentID=\"{}\" restricted=\"1\" childCount=\"{child_count}\"><dc:title>{}</dc:title><upnp:class>object.container.storageFolder</upnp:class>{art}</container>",
        xml_escape(id),
        xml_escape(parent),
        xml_escape(title),
    )
}

fn didl_item(id: &str, parent: &str, title: &str, url: &str, mime: &str, size: u64, poster: &str) -> String {
    let upnp_class = if mime.starts_with("audio/") { "object.item.audioItem.musicTrack" } else { "object.item.videoItem" };
    let art = if poster.starts_with("http") {
        format!("<upnp:albumArtURI>{}</upnp:albumArtURI>", xml_escape(poster))
    } else {
        String::new()
    };
    let eff_mime = if mime == "application/octet-stream" && is_video_or_audio_name(title) { "video/x-matroska" } else { mime };
    let size_attr = if size > 0 { format!(" size=\"{size}\"") } else { String::new() };
    format!(
        "<item id=\"{}\" parentID=\"{}\" restricted=\"1\"><dc:title>{}</dc:title><upnp:class>{upnp_class}</upnp:class>{art}<res protocolInfo=\"http-get:*:{eff_mime}:{DLNA_FLAGS}\"{size_attr}>{}</res></item>",
        xml_escape(id),
        xml_escape(parent),
        xml_escape(title),
        xml_escape(url),
    )
}

const CDS_SCPD_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?><scpd xmlns="urn:schemas-upnp-org:service-1-0"><specVersion><major>1</major><minor>0</minor></specVersion><actionList><action><name>Browse</name><argumentList><argument><name>ObjectID</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_ObjectID</relatedStateVariable></argument><argument><name>BrowseFlag</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_BrowseFlag</relatedStateVariable></argument><argument><name>Filter</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_Filter</relatedStateVariable></argument><argument><name>StartingIndex</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_Index</relatedStateVariable></argument><argument><name>RequestedCount</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_Count</relatedStateVariable></argument><argument><name>SortCriteria</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_SortCriteria</relatedStateVariable></argument><argument><name>Result</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_Result</relatedStateVariable></argument><argument><name>NumberReturned</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_Count</relatedStateVariable></argument><argument><name>TotalMatches</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_Count</relatedStateVariable></argument><argument><name>UpdateID</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_UpdateID</relatedStateVariable></argument></argumentList></action><action><name>GetSearchCapabilities</name><argumentList><argument><name>SearchCaps</name><direction>out</direction><relatedStateVariable>SearchCapabilities</relatedStateVariable></argument></argumentList></action><action><name>GetSortCapabilities</name><argumentList><argument><name>SortCaps</name><direction>out</direction><relatedStateVariable>SortCapabilities</relatedStateVariable></argument></argumentList></action><action><name>GetSystemUpdateID</name><argumentList><argument><name>Id</name><direction>out</direction><relatedStateVariable>SystemUpdateID</relatedStateVariable></argument></argumentList></action></actionList><serviceStateTable><stateVariable sendEvents="no"><name>A_ARG_TYPE_ObjectID</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_BrowseFlag</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_Filter</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_Index</name><dataType>ui4</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_Count</name><dataType>ui4</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_SortCriteria</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_Result</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_UpdateID</name><dataType>ui4</dataType></stateVariable><stateVariable sendEvents="no"><name>SearchCapabilities</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>SortCapabilities</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="yes"><name>SystemUpdateID</name><dataType>ui4</dataType></stateVariable></serviceStateTable></scpd>"#;

const CMS_SCPD_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?><scpd xmlns="urn:schemas-upnp-org:service-1-0"><specVersion><major>1</major><minor>0</minor></specVersion><actionList><action><name>GetProtocolInfo</name><argumentList><argument><name>Source</name><direction>out</direction><relatedStateVariable>SourceProtocolInfo</relatedStateVariable></argument><argument><name>Sink</name><direction>out</direction><relatedStateVariable>SinkProtocolInfo</relatedStateVariable></argument></argumentList></action><action><name>GetCurrentConnectionIDs</name><argumentList><argument><name>ConnectionIDs</name><direction>out</direction><relatedStateVariable>CurrentConnectionIDs</relatedStateVariable></argument></argumentList></action><action><name>GetCurrentConnectionInfo</name><argumentList><argument><name>ConnectionID</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_ConnectionID</relatedStateVariable></argument><argument><name>RcsID</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_RcsID</relatedStateVariable></argument><argument><name>AVTransportID</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_AVTransportID</relatedStateVariable></argument><argument><name>ProtocolInfo</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_ProtocolInfo</relatedStateVariable></argument><argument><name>PeerConnectionManager</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_ConnectionManager</relatedStateVariable></argument><argument><name>PeerConnectionID</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_ConnectionID</relatedStateVariable></argument><argument><name>Direction</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_Direction</relatedStateVariable></argument><argument><name>Status</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_ConnectionStatus</relatedStateVariable></argument></argumentList></action></actionList><serviceStateTable><stateVariable sendEvents="yes"><name>SourceProtocolInfo</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="yes"><name>SinkProtocolInfo</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="yes"><name>CurrentConnectionIDs</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_ConnectionStatus</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_ConnectionManager</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_Direction</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_ProtocolInfo</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_ConnectionID</name><dataType>i4</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_AVTransportID</name><dataType>i4</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_RcsID</name><dataType>i4</dataType></stateVariable></serviceStateTable></scpd>"#;
