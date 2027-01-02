//! UPnP / DLNA MediaServer (`DMS-1.50`) + UDP `:1900` SSDP Responder for older Samsung (Orsay/Tizen) & Philips TVs.

use std::collections::HashSet;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use axum::response::Response;
use reqwest::Client;
use serde_json::json;
use tokio::sync::oneshot;
use torrserver_core::percent_encode_basic;

use crate::backend::lan_axum_helpers::simple_response;
use crate::backend::lan_bridge_http::{
    build_offline_url, collect_offline_media, guess_mime_type, is_media_filename,
    ParsedHttpRequest, DLNA_FLAGS_SEEKABLE,
};
use crate::backend::lan_bridge_sort::{filter_and_sort_matrix_items, load_lampa_sort_context};
use crate::backend::net_lan::{bind_ssdp_multicast_socket, detect_lan_ip_fast, SSDP_MCAST};

static SYSTEM_UPDATE_ID: AtomicU32 = AtomicU32::new(1);
static LAST_OFFLINE_FP: AtomicU64 = AtomicU64::new(0);
static LAST_MATRIX_FP: AtomicU64 = AtomicU64::new(0);

fn sync_part_fp(slot: &AtomicU64, fp: u64) -> u32 {
    let prev = slot.swap(fp, Ordering::Relaxed);
    if prev != 0 && prev != fp {
        SYSTEM_UPDATE_ID.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
    } else {
        SYSTEM_UPDATE_ID.load(Ordering::Relaxed)
    }
}

fn offline_fingerprint(offline: &[crate::backend::lan_bridge_http::OfflineMediaItem]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in offline.len().to_le_bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    for it in offline {
        for b in it.id.bytes() {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
    }
    h
}

fn matrix_fingerprint(matrix: &[serde_json::Value]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in matrix.len().to_le_bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    for t in matrix {
        if let Some(hash) = t.get("hash").and_then(|v| v.as_str()) {
            for b in hash.bytes() {
                h = (h ^ b as u64).wrapping_mul(0x100000001b3);
            }
        }
    }
    h
}

pub fn xml_escape(raw: &str) -> String {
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

pub fn extract_xml_tag_ci(xml: &str, tag: &str) -> Option<String> {
    let low = xml.to_ascii_lowercase();
    let tag_low = tag.to_ascii_lowercase();
    for needle in [
        format!("<{tag_low}>"),
        format!("<{tag_low} "),
        format!(":{tag_low}>"),
        format!(":{tag_low} "),
    ] {
        let Some(pos) = low.find(&needle) else { continue; };
        let Some(gt_rel) = low[pos..].find('>') else { continue; };
        let start = pos + gt_rel + 1;
        let close_plain = format!("</{tag_low}>");
        let close_ns = format!(":{tag_low}>");
        let end_pos = low[start..].find(&close_plain).or_else(|| {
            low[start..]
                .find(&close_ns)
                .and_then(|p| low[start..start + p].rfind("</"))
        })?;
        return Some(xml[start..start + end_pos].trim().to_string());
    }
    None
}

fn deterministic_udn(lan_ip: &str) -> String {
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    for b in format!("AsrX-DLNA-DMS-{lan_ip}").bytes() {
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

fn ssdp_server_token() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS/15 UPnP/1.0 AsrX/1.5"
    } else if cfg!(target_os = "linux") {
        "Linux/6.0 UPnP/1.0 AsrX/1.5"
    } else {
        "Windows/10 UPnP/1.0 AsrX/1.5"
    }
}

pub fn spawn_ssdp_responder(
    dlna_enabled: Arc<AtomicBool>,
    port: u16,
    mut shutdown_rx: oneshot::Receiver<()>,
) {
    tokio::spawn(async move {
        let mcast_addr: SocketAddr = (SSDP_MCAST, 1900).into();
        // Warm LAN interface enumeration off the async worker thread before binding SSDP.
        let _ = tokio::task::spawn_blocking(crate::backend::net_lan::detect_all_lan_ipv4s).await;
        let (mut sock, mut can_listen) = match bind_ssdp_multicast_socket() {
            Ok(s) => (s, true),
            Err(_) => {
                let Ok(s) = tokio::net::UdpSocket::bind("0.0.0.0:0").await else { return; };
                let _ = s.set_multicast_loop_v4(true);
                (s, false)
            }
        };
        let mut last_lan_ip = detect_lan_ip_fast();

        if dlna_enabled.load(Ordering::Relaxed) {
            send_ssdp_notify(&sock, mcast_addr, port, "ssdp:alive").await;
        }

        let mut buf = [0u8; 2048];
        let mut notify_tick = tokio::time::interval(Duration::from_secs(24));
        loop {
            if !can_listen {
                tokio::select! {
                    _ = &mut shutdown_rx => break,
                    _ = notify_tick.tick() => {
                        let cur_ip = detect_lan_ip_fast();
                        if cur_ip != "127.0.0.1" {
                            if let Ok(new_sock) = bind_ssdp_multicast_socket() {
                                sock = new_sock;
                                can_listen = true;
                                last_lan_ip = cur_ip;
                            }
                        }
                        if dlna_enabled.load(Ordering::Relaxed) {
                            send_ssdp_notify(&sock, mcast_addr, port, "ssdp:alive").await;
                        }
                    }
                }
                continue;
            }
            tokio::select! {
                _ = &mut shutdown_rx => break,
                _ = notify_tick.tick() => {
                    // Rejoin SSDP multicast group when LAN IP changes (sleep/wake, Wi-Fi switch, VPN toggle).
                    let cur_ip = detect_lan_ip_fast();
                    if cur_ip != "127.0.0.1" && cur_ip != last_lan_ip {
                        if let Ok(new_sock) = bind_ssdp_multicast_socket() {
                            sock = new_sock;
                            last_lan_ip = cur_ip;
                        }
                    }
                    if dlna_enabled.load(Ordering::Relaxed) {
                        send_ssdp_notify(&sock, mcast_addr, port, "ssdp:alive").await;
                    }
                }
                recv = sock.recv_from(&mut buf) => {
                    let Ok((n, peer)) = recv else { continue; };
                    if !dlna_enabled.load(Ordering::Relaxed) {
                        continue;
                    }
                    let text = String::from_utf8_lossy(&buf[..n]);
                    if !text.starts_with("M-SEARCH") {
                        continue;
                    }
                    let st = text
                        .lines()
                        .find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("st")).map(|(_, v)| v.trim().to_string()))
                        .unwrap_or_default();
                    let lan_ip = detect_lan_ip_fast();
                    if lan_ip == "127.0.0.1" {
                        continue;
                    }
                    let udn = deterministic_udn(&lan_ip);
                    let loc = format!("http://{lan_ip}:{port}/dlna/device.xml");
                    let srv = ssdp_server_token();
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
                            "HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=1800\r\nEXT:\r\nLOCATION: {loc}\r\nSERVER: {srv}\r\nST: {target}\r\nUSN: {usn}\r\n\r\n"
                        );
                        let _ = sock.send_to(pkt.as_bytes(), peer).await;
                    }
                }
            }
        }
        send_ssdp_notify(&sock, mcast_addr, port, "ssdp:byebye").await;
    });
}

async fn send_ssdp_notify(sock: &tokio::net::UdpSocket, mcast_addr: SocketAddr, port: u16, nts: &str) {
    let lan_ip = detect_lan_ip_fast();
    if lan_ip == "127.0.0.1" {
        return;
    }
    let udn = deterministic_udn(&lan_ip);
    let loc = format!("http://{lan_ip}:{port}/dlna/device.xml");
    let srv = ssdp_server_token();
    let nts_list = [
        "upnp:rootdevice".to_string(),
        format!("uuid:{udn}"),
        "urn:schemas-upnp-org:device:MediaServer:1".to_string(),
        "urn:schemas-upnp-org:service:ContentDirectory:1".to_string(),
        "urn:schemas-upnp-org:service:ConnectionManager:1".to_string(),
    ];
    for nt in nts_list {
        let usn = if nt.starts_with("uuid:") { nt.clone() } else { format!("uuid:{udn}::{nt}") };
        let pkt = format!(
            "NOTIFY * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nCACHE-CONTROL: max-age=1800\r\nLOCATION: {loc}\r\nNT: {nt}\r\nNTS: {nts}\r\nSERVER: {srv}\r\nUSN: {usn}\r\n\r\n"
        );
        let _ = sock.send_to(pkt.as_bytes(), mcast_addr).await;
    }
}

pub async fn handle_dlna_request(
    http: &Client,
    matrix_url: &str,
    userdata_dir: &Path,
    lan_ip: &str,
    port: u16,
    dlna_enabled: bool,
    req: &ParsedHttpRequest,
    head_only: bool,
) -> Response {
    if !dlna_enabled {
        return simple_response(StatusCode::NOT_FOUND, "text/plain", b"DLNA disabled".to_vec(), head_only);
    }
    let base = format!("http://{lan_ip}:{port}");
    match req.path.as_str() {
        "/dlna/device.xml" => {
            let udn = deterministic_udn(lan_ip);
            let xml = format!(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
                 <root xmlns=\"urn:schemas-upnp-org:device-1-0\" xmlns:dlna=\"urn:schemas-dlna-org:device-1-0\">\
                 <specVersion><major>1</major><minor>0</minor></specVersion>\
                 <URLBase>{base}</URLBase>\
                 <device>\
                 <deviceType>urn:schemas-upnp-org:device:MediaServer:1</deviceType>\
                 <dlna:X_DLNADOC>DMS-1.50</dlna:X_DLNADOC>\
                 <friendlyName>AsrX LAN</friendlyName>\
                 <manufacturer>AsrX</manufacturer>\
                 <modelName>AsrX MediaServer</modelName>\
                 <modelNumber>1.5</modelNumber>\
                 <UDN>uuid:{udn}</UDN>\
                 <serviceList>\
                 <service><serviceType>urn:schemas-upnp-org:service:ContentDirectory:1</serviceType><serviceId>urn:upnp-org:serviceId:ContentDirectory</serviceId><SCPDURL>/dlna/cds.xml</SCPDURL><controlURL>/dlna/control/cds</controlURL><eventSubURL>/dlna/event/cds</eventSubURL></service>\
                 <service><serviceType>urn:schemas-upnp-org:service:ConnectionManager:1</serviceType><serviceId>urn:upnp-org:serviceId:ConnectionManager</serviceId><SCPDURL>/dlna/cms.xml</SCPDURL><controlURL>/dlna/control/cms</controlURL><eventSubURL>/dlna/event/cms</eventSubURL></service>\
                 </serviceList></device></root>"
            );
            simple_response(StatusCode::OK, "text/xml; charset=\"utf-8\"", xml.into_bytes(), head_only)
        }
        "/dlna/cds.xml" => {
            simple_response(StatusCode::OK, "text/xml; charset=\"utf-8\"", CDS_SCPD_XML.as_bytes().to_vec(), head_only)
        }
        "/dlna/cms.xml" => {
            simple_response(StatusCode::OK, "text/xml; charset=\"utf-8\"", CMS_SCPD_XML.as_bytes().to_vec(), head_only)
        }
        "/dlna/control/cms" => {
            let soap = handle_cms_soap(req);
            simple_response(StatusCode::OK, "text/xml; charset=\"utf-8\"", soap.into_bytes(), head_only)
        }
        "/dlna/control/cds" => {
            let soap = handle_cds_soap(http, matrix_url, userdata_dir, &base, req).await;
            simple_response(StatusCode::OK, "text/xml; charset=\"utf-8\"", soap.into_bytes(), head_only)
        }
        _ => simple_response(StatusCode::OK, "text/plain", Vec::new(), head_only),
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

async fn fetch_matrix_torrents(http: &Client, matrix_url: &str, userdata_dir: &Path) -> Vec<serde_json::Value> {
    let url = format!("{}/torrents", matrix_url.trim_end_matches('/'));
    let mut items = match http.post(&url).timeout(Duration::from_secs(3)).json(&json!({ "action": "list" })).send().await {
        Ok(resp) if resp.status().is_success() => resp.json::<Vec<serde_json::Value>>().await.unwrap_or_default(),
        _ => Vec::new(),
    };
    let sort_ctx = load_lampa_sort_context(userdata_dir);
    filter_and_sort_matrix_items(&mut items, &sort_ctx);
    items
}

fn parse_files_from_torrent(item: &serde_json::Value) -> Vec<(i32, String, u64)> {
    let mut out = Vec::new();
    let collect_arr = |arr: &[serde_json::Value], dst: &mut Vec<(i32, String, u64)>| {
        for (idx, f) in arr.iter().enumerate() {
            let id = f.get("id").and_then(|v| v.as_i64()).unwrap_or((idx + 1) as i64) as i32;
            let path = f.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let len = f.get("length").and_then(|v| v.as_u64()).unwrap_or(0);
            if !path.is_empty() {
                dst.push((id.max(1), path, len));
            }
        }
    };
    if let Some(arr) = item.get("file_stats").and_then(|v| v.as_array()) {
        collect_arr(arr, &mut out);
        if !out.is_empty() {
            return out;
        }
    }
    if let Some(dv) = item.get("data").and_then(|v| v.as_str()).and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()) {
        if let Some(arr) = dv.get("TorrServer").and_then(|t| t.get("Files")).and_then(|v| v.as_array()) {
            collect_arr(arr, &mut out);
        }
    }
    out
}

async fn handle_cds_soap(
    http: &Client,
    matrix_url: &str,
    userdata_dir: &Path,
    base: &str,
    req: &ParsedHttpRequest,
) -> String {
    let action = req.headers.get("soapaction").map(String::as_str).unwrap_or("");
    let body = String::from_utf8_lossy(&req.body);
    if action.contains("GetSearchCapabilities") || body.contains("GetSearchCapabilities") {
        return soap_envelope("<u:GetSearchCapabilitiesResponse xmlns:u=\"urn:schemas-upnp-org:service:ContentDirectory:1\"><SearchCaps></SearchCaps></u:GetSearchCapabilitiesResponse>");
    }
    if action.contains("GetSortCapabilities") || body.contains("GetSortCapabilities") {
        return soap_envelope("<u:GetSortCapabilitiesResponse xmlns:u=\"urn:schemas-upnp-org:service:ContentDirectory:1\"><SortCaps>dc:title</SortCaps></u:GetSortCapabilitiesResponse>");
    }
    if action.contains("GetSystemUpdateID") || body.contains("GetSystemUpdateID") {
        let uid = SYSTEM_UPDATE_ID.load(Ordering::Relaxed);
        return soap_envelope(&format!("<u:GetSystemUpdateIDResponse xmlns:u=\"urn:schemas-upnp-org:service:ContentDirectory:1\"><Id>{uid}</Id></u:GetSystemUpdateIDResponse>"));
    }
    if action.contains("X_GetFeatureList") || body.contains("X_GetFeatureList") {
        return soap_envelope("<u:X_GetFeatureListResponse xmlns:u=\"urn:schemas-upnp-org:service:ContentDirectory:1\"><FeatureList></FeatureList></u:X_GetFeatureListResponse>");
    }

    let obj_id = extract_xml_tag_ci(&body, "ObjectID").unwrap_or_else(|| "0".into());
    let browse_flag = extract_xml_tag_ci(&body, "BrowseFlag").unwrap_or_else(|| "BrowseDirectChildren".into());
    let start_idx: usize = extract_xml_tag_ci(&body, "StartingIndex").and_then(|s| s.parse().ok()).unwrap_or(0);
    let req_cnt: usize = extract_xml_tag_ci(&body, "RequestedCount").and_then(|s| s.parse().ok()).unwrap_or(200);
    let req_cnt = if req_cnt == 0 { 500 } else { req_cnt.min(500) };

    if !browse_flag.eq_ignore_ascii_case("BrowseMetadata")
        && (obj_id == "0" || obj_id == "matrix" || obj_id.starts_with("torrent:"))
    {
        let _ = crate::backend::matrix_ensure::ensure_matrix_for_lan_request(
            userdata_dir,
            &format!("dlna_browse:{obj_id}"),
        )
        .await;
    }

    let mut nodes: Vec<String> = Vec::new();
    let mut current_update_id = SYSTEM_UPDATE_ID.load(Ordering::Relaxed);
    if browse_flag.eq_ignore_ascii_case("BrowseMetadata") {
        let title = match obj_id.as_str() {
            "offline" => "На диске (Офлайн)",
            "matrix" => "Библиотека MatriX",
            _ => "AsrX LAN",
        };
        nodes.push(didl_container(&obj_id, "0", title, 2, ""));
    } else if obj_id == "0" {
        let dir_clone = userdata_dir.to_path_buf();
        let (offline_items, matrix_items) = tokio::join!(
            async move {
                tokio::task::spawn_blocking(move || collect_offline_media(&dir_clone))
                    .await
                    .unwrap_or_default()
            },
            fetch_matrix_torrents(http, matrix_url, userdata_dir)
        );
        let _ = sync_part_fp(&LAST_OFFLINE_FP, offline_fingerprint(&offline_items));
        current_update_id = sync_part_fp(&LAST_MATRIX_FP, matrix_fingerprint(&matrix_items));
        nodes.push(didl_container("offline", "0", "На диске (Офлайн)", offline_items.len(), ""));
        nodes.push(didl_container("matrix", "0", "Библиотека MatriX", matrix_items.len(), ""));
    } else if obj_id == "offline" {
        let dir_clone = userdata_dir.to_path_buf();
        let offline_items = tokio::task::spawn_blocking(move || collect_offline_media(&dir_clone))
            .await
            .unwrap_or_default();
        current_update_id = sync_part_fp(&LAST_OFFLINE_FP, offline_fingerprint(&offline_items));
        let mut seen = HashSet::new();
        for item in offline_items {
            if !seen.insert(item.id.clone()) {
                continue;
            }
            let url = build_offline_url(base, &item);
            nodes.push(didl_item(&format!("off:{}", item.id), "offline", &item.title, &url, item.mime, item.size_bytes, ""));
        }
    } else if obj_id == "matrix" {
        let dir_clone = userdata_dir.to_path_buf();
        let (matrix_items, label_map) = tokio::join!(
            fetch_matrix_torrents(http, matrix_url, userdata_dir),
            async move {
                tokio::task::spawn_blocking(move || {
                    crate::backend::dlna_labels::load_media_label_map(&dir_clone)
                })
                .await
                .unwrap_or_default()
            }
        );
        current_update_id = sync_part_fp(&LAST_MATRIX_FP, matrix_fingerprint(&matrix_items));
        let mut marked = 0usize;
        let total_items = matrix_items.len();
        for t in matrix_items {
            let hash = t.get("hash").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
            if hash.is_empty() {
                continue;
            }
            let title = t.get("title").or_else(|| t.get("name")).and_then(|v| v.as_str()).unwrap_or(&hash).trim();
            let poster = t.get("poster").and_then(|v| v.as_str()).unwrap_or("");
            let files = parse_files_from_torrent(&t);
            let media_files: Vec<_> = files.iter().filter(|(_, p, _)| is_media_filename(p)).collect();
            let picked = if media_files.is_empty() { files.iter().collect::<Vec<_>>() } else { media_files };
            let st = label_map.get(&hash);
            if picked.len() <= 1 {
                let (fid, path, sz) = picked.first().map(|(i, p, l)| (*i, p.as_str(), *l)).unwrap_or((1, "video.mkv", 0));
                let short = Path::new(path).file_name().and_then(|s| s.to_str()).unwrap_or("video.mkv");
                let url = format!("{base}/stream/{}?link={hash}&index={fid}&play", percent_encode_basic(short));
                let mime = guess_mime_type(Path::new(short));
                let (display_title, is_marked) = crate::backend::dlna_labels::format_media_item_title(title, st);
                if is_marked {
                    marked += 1;
                }
                nodes.push(didl_item(&format!("file:{hash}:{fid}"), "matrix", &display_title, &url, mime, sz, poster));
            } else {
                let (display_title, is_marked) = crate::backend::dlna_labels::format_series_folder_title(title, picked.len(), st);
                if is_marked {
                    marked += 1;
                }
                nodes.push(didl_container(&format!("torrent:{hash}"), "matrix", &display_title, picked.len(), poster));
            }
        }
        crate::backend::dlna_labels::log_browse_labels_throttled("matrix", total_items, marked);
    } else if let Some(hash) = obj_id.strip_prefix("torrent:") {
        let dir_clone = userdata_dir.to_path_buf();
        let hash_clone = hash.to_ascii_lowercase();
        let (matrix_items, ep_map) = tokio::join!(
            fetch_matrix_torrents(http, matrix_url, userdata_dir),
            async move {
                tokio::task::spawn_blocking(move || {
                    crate::backend::dlna_labels::load_episode_label_map(&dir_clone, &hash_clone)
                })
                .await
                .unwrap_or_default()
            }
        );
        if let Some(t) = matrix_items.into_iter().find(|it| {
            it.get("hash").and_then(|v| v.as_str()).map(|h| h.eq_ignore_ascii_case(hash)).unwrap_or(false)
        }) {
            let poster = t.get("poster").and_then(|v| v.as_str()).unwrap_or("");
            let files = parse_files_from_torrent(&t);
            let has_media = files.iter().any(|(_, p, _)| is_media_filename(p));
            let mut total_eps = 0usize;
            let mut marked = 0usize;
            for (fid, path, sz) in files {
                if has_media && !is_media_filename(&path) {
                    continue;
                }
                total_eps += 1;
                let short = Path::new(&path).file_name().and_then(|s| s.to_str()).unwrap_or(&path);
                let url = format!("{base}/stream/{}?link={}&index={fid}&play", percent_encode_basic(short), hash.to_ascii_lowercase());
                let mime = guess_mime_type(Path::new(short));
                let (display_title, is_marked) = crate::backend::dlna_labels::format_episode_title(short, ep_map.get(&(fid as i64)));
                if is_marked {
                    marked += 1;
                }
                nodes.push(didl_item(&format!("file:{hash}:{fid}"), &obj_id, &display_title, &url, mime, sz, poster));
            }
            let scope = format!("torrent:{}", hash.chars().take(8).collect::<String>());
            crate::backend::dlna_labels::log_browse_labels_throttled(&scope, total_eps, marked);
        }
    }

    let total = nodes.len();
    let sliced: String = nodes.into_iter().skip(start_idx).take(req_cnt).collect::<Vec<_>>().join("");
    let returned = if start_idx >= total { 0 } else { (total - start_idx).min(req_cnt) };
    let didl = format!(
        "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" xmlns:dlna=\"urn:schemas-dlna-org:metadata-1-0/\">{sliced}</DIDL-Lite>"
    );
    soap_envelope(&format!(
        "<u:BrowseResponse xmlns:u=\"urn:schemas-upnp-org:service:ContentDirectory:1\"><Result>{}</Result><NumberReturned>{returned}</NumberReturned><TotalMatches>{total}</TotalMatches><UpdateID>{current_update_id}</UpdateID></u:BrowseResponse>",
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
    let eff_mime = if mime == "application/octet-stream" { "video/x-matroska" } else { mime };
    let size_attr = if size > 0 { format!(" size=\"{size}\"") } else { String::new() };
    format!(
        "<item id=\"{}\" parentID=\"{}\" restricted=\"1\"><dc:title>{}</dc:title><upnp:class>{upnp_class}</upnp:class>{art}<res protocolInfo=\"http-get:*:{eff_mime}:{DLNA_FLAGS_SEEKABLE}\"{size_attr}>{}</res></item>",
        xml_escape(id),
        xml_escape(parent),
        xml_escape(title),
        xml_escape(url),
    )
}

const CDS_SCPD_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?><scpd xmlns="urn:schemas-upnp-org:service-1-0"><specVersion><major>1</major><minor>0</minor></specVersion><actionList><action><name>Browse</name><argumentList><argument><name>ObjectID</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_ObjectID</relatedStateVariable></argument><argument><name>BrowseFlag</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_BrowseFlag</relatedStateVariable></argument><argument><name>Filter</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_Filter</relatedStateVariable></argument><argument><name>StartingIndex</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_Index</relatedStateVariable></argument><argument><name>RequestedCount</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_Count</relatedStateVariable></argument><argument><name>SortCriteria</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_SortCriteria</relatedStateVariable></argument><argument><name>Result</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_Result</relatedStateVariable></argument><argument><name>NumberReturned</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_Count</relatedStateVariable></argument><argument><name>TotalMatches</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_Count</relatedStateVariable></argument><argument><name>UpdateID</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_UpdateID</relatedStateVariable></argument></argumentList></action><action><name>GetSearchCapabilities</name><argumentList><argument><name>SearchCaps</name><direction>out</direction><relatedStateVariable>SearchCapabilities</relatedStateVariable></argument></argumentList></action><action><name>GetSortCapabilities</name><argumentList><argument><name>SortCaps</name><direction>out</direction><relatedStateVariable>SortCapabilities</relatedStateVariable></argument></argumentList></action><action><name>GetSystemUpdateID</name><argumentList><argument><name>Id</name><direction>out</direction><relatedStateVariable>SystemUpdateID</relatedStateVariable></argument></argumentList></action></actionList><serviceStateTable><stateVariable sendEvents="no"><name>A_ARG_TYPE_ObjectID</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_BrowseFlag</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_Filter</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_Index</name><dataType>ui4</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_Count</name><dataType>ui4</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_SortCriteria</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_Result</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_UpdateID</name><dataType>ui4</dataType></stateVariable><stateVariable sendEvents="no"><name>SearchCapabilities</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>SortCapabilities</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="yes"><name>SystemUpdateID</name><dataType>ui4</dataType></stateVariable></serviceStateTable></scpd>"#;

const CMS_SCPD_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?><scpd xmlns="urn:schemas-upnp-org:service-1-0"><specVersion><major>1</major><minor>0</minor></specVersion><actionList><action><name>GetProtocolInfo</name><argumentList><argument><name>Source</name><direction>out</direction><relatedStateVariable>SourceProtocolInfo</relatedStateVariable></argument><argument><name>Sink</name><direction>out</direction><relatedStateVariable>SinkProtocolInfo</relatedStateVariable></argument></argumentList></action><action><name>GetCurrentConnectionIDs</name><argumentList><argument><name>ConnectionIDs</name><direction>out</direction><relatedStateVariable>CurrentConnectionIDs</relatedStateVariable></argument></argumentList></action><action><name>GetCurrentConnectionInfo</name><argumentList><argument><name>ConnectionID</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_ConnectionID</relatedStateVariable></argument><argument><name>RcsID</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_RcsID</relatedStateVariable></argument><argument><name>AVTransportID</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_AVTransportID</relatedStateVariable></argument><argument><name>ProtocolInfo</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_ProtocolInfo</relatedStateVariable></argument><argument><name>PeerConnectionManager</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_ConnectionManager</relatedStateVariable></argument><argument><name>PeerConnectionID</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_ConnectionID</relatedStateVariable></argument><argument><name>Direction</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_Direction</relatedStateVariable></argument><argument><name>Status</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_ConnectionStatus</relatedStateVariable></argument></argumentList></action></actionList><serviceStateTable><stateVariable sendEvents="yes"><name>SourceProtocolInfo</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="yes"><name>SinkProtocolInfo</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="yes"><name>CurrentConnectionIDs</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_ConnectionStatus</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_ConnectionManager</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_Direction</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_ProtocolInfo</name><dataType>string</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_ConnectionID</name><dataType>i4</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_AVTransportID</name><dataType>i4</dataType></stateVariable><stateVariable sendEvents="no"><name>A_ARG_TYPE_RcsID</name><dataType>i4</dataType></stateVariable></serviceStateTable></scpd>"#;
