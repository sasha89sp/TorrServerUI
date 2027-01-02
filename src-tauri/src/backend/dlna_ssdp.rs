//! Non-blocking multi-NIC SSDP MediaRenderer discovery & legacy TV model detection.

use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use reqwest::Client;
use tokio::task::JoinSet;

use crate::backend::dlna_cast::DlnaTvDevice;
use crate::backend::dlna_server::extract_xml_tag_ci;
use crate::backend::net_lan::{bind_ssdp_search_socket, detect_physical_lan_ipv4s};

/// Detects pre-2016 Smart TVs safely without false positives on substrings like "ue"/"un"/"ps"
/// or modern 4K Tizen/Android/Google TV sets.
pub fn detect_legacy_tv_model(name: &str, model: &str, manufacturer: &str) -> bool {
    let combo = format!("{name} {model} {manufacturer}").to_ascii_lowercase();
    if [
        "crystal uhd",
        "neo qled",
        "qled",
        "the frame",
        "the serif",
        "oled",
        "google tv",
        "android tv",
    ]
    .iter()
    .any(|tok| combo.contains(tok))
    {
        return false;
    }
    if [
        "allshare",
        "orsay",
        "nettv",
        "netcast",
        "saphi",
        "dlna 1.0",
        "webos 1",
        "webos 2",
        "bravia internet",
    ]
    .iter()
    .any(|tok| combo.contains(tok))
    {
        return true;
    }
    // Classic Samsung model tokens like UE40H6400, UN55F6300, UE48JU6400, PS51E550:
    // require exact prefix + 2 digits + pre-2016 series letter (B/C/D/E/F/H/J).
    for raw in combo.split(|c: char| !c.is_ascii_alphanumeric()) {
        let rest = raw
            .strip_prefix("ue")
            .or_else(|| raw.strip_prefix("un"))
            .or_else(|| raw.strip_prefix("ps"));
        if let Some(after) = rest {
            let bytes = after.as_bytes();
            if bytes.len() >= 4
                && bytes[0].is_ascii_digit()
                && bytes[1].is_ascii_digit()
                && matches!(bytes[2], b'b' | b'c' | b'd' | b'e' | b'f' | b'h' | b'j')
                && (bytes[3].is_ascii_digit() || matches!(bytes[3], b'u' | b's'))
            {
                return true;
            }
        }
    }
    // Classic Philips TVs from ~2010-2016: e.g. 42PFL6008, 49PUS6501, 32PFH4100.
    // Classic LG pre-webOS3 TVs: e.g. 32LB580, 42LA660, 42LN540, 47LM620, 42LW5500, 32LS560, 32LK430, 42LD420.
    for raw in combo.split(|c: char| !c.is_ascii_alphanumeric()) {
        if raw.len() >= 6 && raw.as_bytes()[0].is_ascii_digit() && raw.as_bytes()[1].is_ascii_digit() {
            let tail = &raw[2..];
            if tail.starts_with("pfl") || tail.starts_with("pfh") || tail.starts_with("pft") || tail.starts_with("pfk") {
                return true;
            }
            if ["la", "lb", "ln", "lm", "lw", "ls", "lk", "ld"]
                .iter()
                .any(|p| tail.starts_with(p) && tail.as_bytes().get(2).map(|b| b.is_ascii_digit()).unwrap_or(false))
            {
                return true;
            }
        }
        // Classic Sony Bravia KDL-* series (~2009-2016): e.g. KDL-40W605, KDL42W705, KDL40EX500.
        if let Some(after_kdl) = raw.strip_prefix("kdl") {
            let bytes = after_kdl.as_bytes();
            if bytes.len() >= 3 && bytes[0].is_ascii_digit() && bytes[1].is_ascii_digit() {
                return true;
            }
        }
    }
    false
}

fn find_service_control_url(xml: &str, service_token: &str) -> Option<String> {
    let low = xml.to_ascii_lowercase();
    let needle = service_token.to_ascii_lowercase();
    let mut offset = 0usize;
    while let Some(rel_start) = low[offset..].find("<service") {
        let start = offset + rel_start;
        let Some(rel_end) = low[start..].find("</service>") else {
            break;
        };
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

pub fn decode_xml_entities(raw: &str) -> String {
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

pub fn parse_renderer_xml(location: &str, peer_ip: &str, xml: &str) -> Option<(String, DlnaTvDevice)> {
    let ctrl_rel = find_service_control_url(xml, "avtransport")?;
    let url_base = extract_xml_tag_ci(xml, "URLBase").filter(|u| u.starts_with("http"));
    let base_ref = url_base.as_deref().unwrap_or(location);
    let control_url = resolve_control_url(base_ref, &ctrl_rel);
    let rendering_control_url = find_service_control_url(xml, "renderingcontrol")
        .map(|rel| resolve_control_url(base_ref, &rel))
        .unwrap_or_default();
    let connection_manager_url = find_service_control_url(xml, "connectionmanager")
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
    let is_samsung = crate::backend::tv_remux_video::is_samsung_tv_identity(&name, &model, &manufacturer);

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
            connection_manager_url,
            is_legacy_tv,
            is_samsung,
            protocol: "dlna".to_string(),
            cast_port: 0,
        },
    ))
}

#[derive(Debug, Clone, Default)]
pub struct SsdpScanStats {
    pub sockets: usize,
    pub probes_sent: usize,
    pub udp_replies: usize,
    pub no_loc_replies: usize,
    pub locations_found: usize,
    pub xml_ok: usize,
    pub loc_diag: Vec<String>,
    pub peer_diag: Vec<String>,
}

fn short_loc_label(loc: &str) -> String {
    if let Ok(u) = url::Url::parse(loc) {
        let host = u.host_str().unwrap_or("?");
        let port = u.port().map(|p| format!(":{p}")).unwrap_or_default();
        let path = u.path();
        let short_path: String = path.chars().take(28).collect();
        return format!("{host}{port}{short_path}");
    }
    loc.chars().take(48).collect()
}

/// Discovers UPnP MediaRenderer devices across all LAN NICs using non-blocking UDP reads
/// and parallel HTTP XML description fetches.
pub async fn discover_tvs_fast(client: &Client, timeout_ms: u64) -> Result<Vec<DlnaTvDevice>, String> {
    let (devs, _) = discover_tvs_with_stats(client, timeout_ms).await?;
    Ok(devs)
}

/// Same as `discover_tvs_fast`, returning low-level UDP/XML scan counters for diagnostics.
pub async fn discover_tvs_with_stats(
    client: &Client,
    timeout_ms: u64,
) -> Result<(Vec<DlnaTvDevice>, SsdpScanStats), String> {
    let (locations, mut stats): (HashMap<String, String>, SsdpScanStats) =
        tokio::task::spawn_blocking(move || {
            let mut st_out = SsdpScanStats::default();
            let mut ifaces = detect_physical_lan_ipv4s();
            // Always keep a 0.0.0.0:0 fallback alongside physical NIC socket(s) to preserve pre-v1.7.15 Windows/multi-NIC behavior while bypassing VPN multicast.
            if !ifaces.contains(&Ipv4Addr::UNSPECIFIED) {
                ifaces.push(Ipv4Addr::UNSPECIFIED);
            }
            let sockets: Vec<std::net::UdpSocket> = ifaces
                .into_iter()
                .filter_map(|ip| {
                    let sock = bind_ssdp_search_socket(ip)?;
                    let _ = sock.set_nonblocking(true);
                    Some(sock)
                })
                .collect();
            st_out.sockets = sockets.len();
            if sockets.is_empty() {
                return (HashMap::new(), st_out);
            }

            let probes = [
                "urn:schemas-upnp-org:device:MediaRenderer:1",
                "urn:schemas-upnp-org:service:AVTransport:1",
                "upnp:rootdevice",
                "ssdp:all",
            ];

            let mut found: HashMap<String, String> = HashMap::new();
            let mut peer_counts: HashMap<String, usize> = HashMap::new();
            let deadline = Instant::now() + Duration::from_millis(timeout_ms.clamp(900, 5000));
            let second_pass_at = Instant::now() + Duration::from_millis(160);
            let mut sent_second = false;
            let mut probes_sent = 0usize;
            let mut send_probes = || {
                for sock in &sockets {
                    for st in &probes {
                        let msg = format!(
                            "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {st}\r\n\r\n"
                        );
                        if sock.send_to(msg.as_bytes(), "239.255.255.250:1900").is_ok() {
                            probes_sent += 1;
                        }
                    }
                }
            };
            send_probes();

            let mut buf = [0u8; 2048];
            while Instant::now() < deadline {
                if !sent_second && Instant::now() >= second_pass_at {
                    send_probes();
                    sent_second = true;
                }
                let mut got_any = false;
                for sock in &sockets {
                    loop {
                        match sock.recv_from(&mut buf) {
                            Ok((n, peer)) => {
                                got_any = true;
                                st_out.udp_replies += 1;
                                *peer_counts.entry(peer.ip().to_string()).or_insert(0) += 1;
                                let text = String::from_utf8_lossy(&buf[..n]);
                                if let Some(loc) = text.lines().find_map(|l| {
                                    l.split_once(':')
                                        .filter(|(k, _)| k.trim().eq_ignore_ascii_case("location"))
                                        .map(|(_, v)| v.trim().to_string())
                                }) {
                                    let low = loc.to_ascii_lowercase();
                                    if low.starts_with("http://") || low.starts_with("https://") {
                                        found.entry(loc).or_insert_with(|| peer.ip().to_string());
                                    } else {
                                        st_out.no_loc_replies += 1;
                                    }
                                } else {
                                    st_out.no_loc_replies += 1;
                                }
                            }
                            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                            Err(_) => break,
                        }
                    }
                }
                if !got_any {
                    std::thread::sleep(Duration::from_millis(15));
                }
            }
            let mut sorted_peers: Vec<(String, usize)> = peer_counts.into_iter().collect();
            sorted_peers.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            st_out.peer_diag = sorted_peers
                .into_iter()
                .take(8)
                .map(|(ip, cnt)| format!("{ip}:{cnt}"))
                .collect();
            st_out.probes_sent = probes_sent;
            st_out.locations_found = found.len();
            (found, st_out)
        })
        .await
        .map_err(|e| e.to_string())?;

    let mut join_set = JoinSet::new();
    for (loc, peer_ip) in locations {
        let cli = client.clone();
        join_set.spawn(async move {
            let lbl = short_loc_label(&loc);
            let resp = match cli.get(&loc).timeout(Duration::from_millis(2400)).send().await {
                Ok(r) => r,
                Err(e) => {
                    let msg: String = e.to_string().chars().take(80).collect();
                    return (format!("{lbl}->err({msg})"), None);
                }
            };
            let status = resp.status();
            if !status.is_success() {
                return (format!("{lbl}->http({})", status.as_u16()), None);
            }
            let xml = match resp.text().await {
                Ok(t) => t,
                Err(e) => {
                    let msg: String = e.to_string().chars().take(60).collect();
                    return (format!("{lbl}->body_err({msg})"), None);
                }
            };
            match parse_renderer_xml(&loc, &peer_ip, &xml) {
                Some(parsed) => {
                    let name = parsed.1.name.chars().take(24).collect::<String>();
                    (format!("{lbl}->ok({name})"), Some(parsed))
                }
                None => {
                    let kind = if xml.to_ascii_lowercase().contains("mediaserver") {
                        "mediaserver"
                    } else if xml.to_ascii_lowercase().contains("internetgateway") {
                        "router_igd"
                    } else {
                        "no_avt"
                    };
                    (format!("{lbl}->{kind}"), None)
                }
            }
        });
    }

    let mut devices = Vec::new();
    let mut seen_keys = HashSet::new();
    let mut loc_diag = Vec::new();
    while let Some(res) = join_set.join_next().await {
        if let Ok((diag, parsed_opt)) = res {
            if loc_diag.len() < 8 {
                loc_diag.push(diag);
            }
            if let Some((dedup_key, dev)) = parsed_opt {
                if seen_keys.insert(dedup_key) {
                    devices.push(dev);
                }
            }
        }
    }
    stats.xml_ok = devices.len();
    stats.loc_diag = loc_diag;

    devices.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok((devices, stats))
}

/// Probes a specific LAN IPv4 address (optionally `ip:port`) for a UPnP/DLNA MediaRenderer
/// via 2-pass unicast SSDP M-SEARCH and concurrent common renderer XML endpoints.
pub async fn probe_dlna_device_by_ip(client: &Client, ip_raw: &str) -> Result<DlnaTvDevice, String> {
    let (ipv4, explicit_port) = crate::backend::net_lan::parse_lan_ip_and_port(ip_raw)?;
    let ip_str = ipv4.to_string();

    let mut candidate_locs: Vec<String> = tokio::task::spawn_blocking(move || {
        let mut locs: Vec<String> = Vec::new();
        let Ok(sock) = std::net::UdpSocket::bind(std::net::SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)) else {
            return locs;
        };
        let _ = sock.set_nonblocking(true);
        let dst = std::net::SocketAddrV4::new(ipv4, 1900);
        let sts = [
            "urn:schemas-upnp-org:device:MediaRenderer:1",
            "urn:schemas-upnp-org:service:AVTransport:1",
            "upnp:rootdevice",
            "ssdp:all",
        ];
        let send_pass = || {
            for st in sts {
                let msg = format!(
                    "M-SEARCH * HTTP/1.1\r\nHOST: {ipv4}:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: {st}\r\n\r\n"
                );
                let _ = sock.send_to(msg.as_bytes(), dst);
            }
        };
        send_pass();
        let second_pass_at = Instant::now() + Duration::from_millis(160);
        let mut sent_second = false;
        let deadline = Instant::now() + Duration::from_millis(1050);
        let mut buf = [0u8; 2048];
        while Instant::now() < deadline {
            if !sent_second && Instant::now() >= second_pass_at {
                send_pass();
                sent_second = true;
            }
            match sock.recv_from(&mut buf) {
                Ok((n, _)) => {
                    let text = String::from_utf8_lossy(&buf[..n]);
                    if let Some(loc) = text.lines().find_map(|l| {
                        l.split_once(':')
                            .filter(|(k, _)| k.trim().eq_ignore_ascii_case("location"))
                            .map(|(_, v)| v.trim().to_string())
                    }) {
                        let low = loc.to_ascii_lowercase();
                        if (low.starts_with("http://") || low.starts_with("https://")) && !locs.contains(&loc) {
                            locs.push(loc);
                        }
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(15)),
                Err(_) => break,
            }
        }
        locs
    })
    .await
    .unwrap_or_default();

    if let Some(p) = explicit_port {
        for path in ["description.xml", "dmr", "dev/desc.xml", "DeviceDescription.xml"] {
            let u = format!("http://{ip_str}:{p}/{path}");
            if !candidate_locs.contains(&u) {
                candidate_locs.push(u);
            }
        }
    }
    for fallback in [
        format!("http://{ip_str}:9197/dmr"),
        format!("http://{ip_str}:1528/dmr"),
        format!("http://{ip_str}:49152/description.xml"),
        format!("http://{ip_str}:49153/description.xml"),
        format!("http://{ip_str}:58645/dev/desc.xml"),
        format!("http://{ip_str}:58645/description.xml"),
        format!("http://{ip_str}:8008/ssdp/device-desc.xml"),
    ] {
        if !candidate_locs.contains(&fallback) {
            candidate_locs.push(fallback);
        }
    }

    let mut join_set = JoinSet::new();
    for (idx, loc) in candidate_locs.into_iter().enumerate() {
        let cli = client.clone();
        let ip_c = ip_str.clone();
        join_set.spawn(async move {
            let Ok(resp) = cli.get(&loc).timeout(Duration::from_millis(1400)).send().await else {
                return (idx, None, false);
            };
            if !resp.status().is_success() {
                return (idx, None, false);
            }
            let Ok(xml) = resp.text().await else {
                return (idx, None, false);
            };
            if let Some((_, dev)) = parse_renderer_xml(&loc, &ip_c, &xml) {
                return (idx, Some(dev), false);
            }
            let is_dial = loc.contains(":8008/") || xml.to_ascii_lowercase().contains("dial");
            (idx, None, is_dial)
        });
    }

    let mut found_dev: Option<(usize, DlnaTvDevice)> = None;
    let mut dial_detected = false;
    while let Some(res) = join_set.join_next().await {
        if let Ok((idx, dev_opt, is_dial)) = res {
            if is_dial {
                dial_detected = true;
            }
            if let Some(dev) = dev_opt {
                if found_dev.as_ref().map(|(best, _)| idx < *best).unwrap_or(true) {
                    found_dev = Some((idx, dev));
                }
            }
        }
    }
    if let Some((_, dev)) = found_dev {
        return Ok(dev);
    }

    if dial_detected {
        return Err(format!(
            "ТВ {ip_str} отвечает по DIAL (:8008), но без DLNA-приёмника и Google Cast (:8009). На YaOS/Яндекс ТВ установите Kodi (вкл. UPnP или HTTP :8080), BubbleUPnP, AirScreen или CastReceiver."
        ));
    }
    Err(format!(
        "На {ip_str} не найдено ни Google Cast (:8009), ни DLNA (AVTransport), ни Kodi (:8080). Проверьте IP, Wi-Fi и настройки приёмника."
    ))
}

#[cfg(test)]
mod tests {
    use super::detect_legacy_tv_model;

    #[test]
    fn detects_legacy_samsung_philips_lg_sony() {
        assert!(detect_legacy_tv_model("Samsung UE40H6400", "", "Samsung"));
        assert!(detect_legacy_tv_model("Philips 42PFL6008", "", "Philips"));
        assert!(detect_legacy_tv_model("LG 32LB580V", "", "LG"));
        assert!(detect_legacy_tv_model("LG 42LA660V", "", "LG"));
        assert!(detect_legacy_tv_model("Sony KDL-40W605B", "", "Sony"));
        assert!(detect_legacy_tv_model("Sony KDL42W705", "", "Sony"));
        assert!(!detect_legacy_tv_model("LG OLED55C1RLA", "", "LG"));
        assert!(!detect_legacy_tv_model("Samsung QE55Q80AAU", "", "Samsung"));
        assert!(!detect_legacy_tv_model("Sony KD-55X85J", "", "Sony"));
        assert!(!detect_legacy_tv_model("Sony XR-65A80K", "", "Sony"));
    }
}
