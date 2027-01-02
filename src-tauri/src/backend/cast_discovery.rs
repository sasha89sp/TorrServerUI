//! Pure-Rust Chromecast (`_googlecast._tcp.local`) mDNS discovery & manual IP probe.
//! Uses `socket2` + `tokio::net::UdpSocket` (no external mDNS crates, zero OpenSSL).

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::{Duration, Instant};

use socket2::{Domain, Protocol, SockAddr, Socket, Type};

use crate::backend::dlna_cast::DlnaTvDevice;
use crate::backend::net_lan::detect_physical_lan_ipv4s;

const MDNS_MCAST: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const MDNS_PORT: u16 = 5353;
const CAST_DEFAULT_PORT: u16 = 8009;

#[derive(Debug, Default)]
pub struct CastDiscoverStats {
    pub sockets: usize,
    pub replies: usize,
    pub devices_found: usize,
    pub peer_diag: Vec<String>,
}

#[derive(Debug, Default)]
struct ParsedCastRecord {
    friendly_name: String,
    model: String,
    host_ip: String,
    port: u16,
    target_host: String,
    id: String,
}

fn build_mdns_ptr_query(service: &str, unicast_reply: bool) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(64);
    // Transaction ID=0, Flags=0 (standard query), QDCOUNT=1
    pkt.extend_from_slice(&[0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in service.split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            continue;
        }
        pkt.push(bytes.len() as u8);
        pkt.extend_from_slice(bytes);
    }
    pkt.push(0);
    // QTYPE = PTR (12), QCLASS = IN (0x0001) or QU unicast-response (0x8001)
    let qclass = if unicast_reply { 0x80u8 } else { 0x00u8 };
    pkt.extend_from_slice(&[0, 12, qclass, 1]);
    pkt
}

fn read_dns_name(buf: &[u8], mut off: usize) -> Option<(String, usize)> {
    let mut labels = Vec::new();
    let mut jumped = false;
    let mut next_off = 0usize;
    let mut guard = 0usize;
    loop {
        if off >= buf.len() || guard > 64 {
            return None;
        }
        guard += 1;
        let len = buf[off];
        if len == 0 {
            if !jumped {
                next_off = off + 1;
            }
            break;
        }
        if (len & 0xC0) == 0xC0 {
            if off + 1 >= buf.len() {
                return None;
            }
            let ptr = (((len & 0x3F) as usize) << 8) | (buf[off + 1] as usize);
            if !jumped {
                next_off = off + 2;
                jumped = true;
            }
            off = ptr;
            continue;
        }
        let l = len as usize;
        if off + 1 + l > buf.len() {
            return None;
        }
        labels.push(String::from_utf8_lossy(&buf[off + 1..off + 1 + l]).to_string());
        off += 1 + l;
    }
    Some((labels.join("."), next_off))
}

fn parse_mdns_response(buf: &[u8], peer_ip: Ipv4Addr, out: &mut HashMap<String, ParsedCastRecord>) {
    if buf.len() < 12 {
        return;
    }
    let flags = u16::from_be_bytes([buf[2], buf[3]]);
    if (flags & 0x8000) == 0 {
        return; // Not a response
    }
    let qdcount = u16::from_be_bytes([buf[4], buf[5]]) as usize;
    let ancount = u16::from_be_bytes([buf[6], buf[7]]) as usize;
    let nscount = u16::from_be_bytes([buf[8], buf[9]]) as usize;
    let arcount = u16::from_be_bytes([buf[10], buf[11]]) as usize;

    let mut off = 12usize;
    for _ in 0..qdcount {
        let Some((_, n)) = read_dns_name(buf, off) else { return; };
        off = n + 4;
        if off > buf.len() { return; }
    }

    let mut host_ips: HashMap<String, String> = HashMap::new();
    let mut is_googlecast = false;
    let mut srv_instance = String::new();
    let mut srv_host = String::new();
    let mut srv_port = CAST_DEFAULT_PORT;
    let mut txt_map: HashMap<String, String> = HashMap::new();

    let total_rr = ancount + nscount + arcount;
    for _ in 0..total_rr {
        let Some((rr_name, n)) = read_dns_name(buf, off) else { break; };
        if n + 10 > buf.len() { break; }
        let rr_type = u16::from_be_bytes([buf[n], buf[n + 1]]);
        let rdlen = u16::from_be_bytes([buf[n + 8], buf[n + 9]]) as usize;
        let rdata_start = n + 10;
        let rdata_end = rdata_start + rdlen;
        if rdata_end > buf.len() { break; }
        let rr_low = rr_name.to_ascii_lowercase();
        match rr_type {
            // PTR
            12 => {
                if rr_low.contains("_googlecast._tcp.local") {
                    if let Some((ptr, _)) = read_dns_name(buf, rdata_start) {
                        is_googlecast = true;
                        if srv_instance.is_empty() {
                            srv_instance = ptr;
                        }
                    }
                }
            }
            // SRV
            33 if rdlen >= 6 => {
                if rr_low.contains("_googlecast._tcp.local") {
                    is_googlecast = true;
                    srv_instance = rr_name.clone();
                    srv_port = u16::from_be_bytes([buf[rdata_start + 4], buf[rdata_start + 5]]);
                    if let Some((target, _)) = read_dns_name(buf, rdata_start + 6) {
                        srv_host = target;
                    }
                }
            }
            // TXT
            16 => {
                if rr_low.contains("_googlecast._tcp.local") {
                    is_googlecast = true;
                    if srv_instance.is_empty() {
                        srv_instance = rr_name.clone();
                    }
                    let mut p = rdata_start;
                    while p < rdata_end {
                        let sl = buf[p] as usize;
                        p += 1;
                        if sl == 0 || p + sl > rdata_end { break; }
                        let kv = String::from_utf8_lossy(&buf[p..p + sl]);
                        if let Some((k, v)) = kv.split_once('=') {
                            txt_map.insert(k.to_ascii_lowercase(), v.to_string());
                        }
                        p += sl;
                    }
                }
            }
            // A
            1 if rdlen == 4 => {
                let ip = Ipv4Addr::new(buf[rdata_start], buf[rdata_start + 1], buf[rdata_start + 2], buf[rdata_start + 3]);
                host_ips.insert(rr_low, ip.to_string());
            }
            _ => {}
        }
        off = rdata_end;
    }

    if !is_googlecast {
        return;
    }
    let ip_str = if !srv_host.is_empty() {
        host_ips
            .get(&srv_host.to_ascii_lowercase())
            .cloned()
            .unwrap_or_else(|| peer_ip.to_string())
    } else {
        host_ips
            .values()
            .next()
            .cloned()
            .unwrap_or_else(|| peer_ip.to_string())
    };
    let port = if srv_port > 0 { srv_port } else { CAST_DEFAULT_PORT };
    let key = format!("{ip_str}:{port}");
    let rec = out.entry(key).or_default();
    if rec.host_ip.is_empty() {
        rec.host_ip = ip_str;
    }
    rec.port = port;
    if !srv_host.is_empty() {
        rec.target_host = srv_host;
    }
    if let Some(fn_name) = txt_map.get("fn").filter(|s| !s.trim().is_empty()) {
        rec.friendly_name = fn_name.trim().to_string();
    } else if rec.friendly_name.is_empty() && !srv_instance.is_empty() {
        rec.friendly_name = srv_instance
            .split("._googlecast")
            .next()
            .unwrap_or("Chromecast")
            .replace('-', " ")
            .trim()
            .to_string();
    }
    if let Some(md) = txt_map.get("md").filter(|s| !s.trim().is_empty()) {
        rec.model = md.trim().to_string();
    }
    if let Some(id) = txt_map.get("id").filter(|s| !s.trim().is_empty()) {
        rec.id = id.trim().to_string();
    }
}

fn bind_mdns_probe_socket(iface_ip: Ipv4Addr) -> Option<tokio::net::UdpSocket> {
    let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).ok()?;
    let _ = sock.set_reuse_address(true);
    let _ = sock.set_nonblocking(true);
    let bind_addr = SocketAddrV4::new(iface_ip, 0);
    sock.bind(&SockAddr::from(bind_addr)).ok()?;
    let _ = sock.set_multicast_ttl_v4(2);
    if !iface_ip.is_unspecified() {
        let _ = sock.set_multicast_if_v4(&iface_ip);
    }
    let std_sock: std::net::UdpSocket = sock.into();
    tokio::net::UdpSocket::from_std(std_sock).ok()
}

fn bind_mdns_multicast_listener(ifaces: &[Ipv4Addr]) -> Option<tokio::net::UdpSocket> {
    let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).ok()?;
    let _ = sock.set_reuse_address(true);
    #[cfg(unix)]
    let _ = sock.set_reuse_port(true);
    let _ = sock.set_nonblocking(true);
    let bind_addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, MDNS_PORT);
    sock.bind(&SockAddr::from(bind_addr)).ok()?;
    let mut joined = false;
    for ip in ifaces {
        if !ip.is_unspecified() && sock.join_multicast_v4(&MDNS_MCAST, ip).is_ok() {
            joined = true;
        }
    }
    if !joined {
        let _ = sock.join_multicast_v4(&MDNS_MCAST, &Ipv4Addr::UNSPECIFIED);
    }
    let std_sock: std::net::UdpSocket = sock.into();
    tokio::net::UdpSocket::from_std(std_sock).ok()
}

pub fn make_cast_device(host_ip: &str, port: u16, name: &str, model: &str, id: &str) -> DlnaTvDevice {
    let eff_port = if port > 0 { port } else { CAST_DEFAULT_PORT };
    let clean_name = if name.trim().is_empty() {
        format!("Chromecast ({host_ip})")
    } else {
        name.trim().to_string()
    };
    let control_url = format!("cast://{host_ip}:{eff_port}");
    let loc = if id.trim().is_empty() {
        format!("http://{host_ip}:8008/setup/eureka_info")
    } else {
        format!("cast://{host_ip}:{eff_port}/{id}")
    };
    DlnaTvDevice {
        name: clean_name,
        model: model.trim().to_string(),
        manufacturer: "Google Cast".to_string(),
        host_ip: host_ip.to_string(),
        location: loc,
        control_url,
        rendering_control_url: String::new(),
        connection_manager_url: String::new(),
        is_legacy_tv: false,
        is_samsung: false,
        protocol: "cast".to_string(),
        cast_port: eff_port,
    }
}

pub async fn discover_cast_devices(timeout_ms: u64) -> (Vec<DlnaTvDevice>, CastDiscoverStats) {
    let eff_timeout = timeout_ms.clamp(800, 6000);
    let mut targets = tokio::task::spawn_blocking(detect_physical_lan_ipv4s)
        .await
        .unwrap_or_default();
    if !targets.contains(&Ipv4Addr::UNSPECIFIED) {
        targets.push(Ipv4Addr::UNSPECIFIED);
    }

    let mut stats = CastDiscoverStats::default();
    let mut sockets = Vec::new();
    if let Some(mcast_rx) = bind_mdns_multicast_listener(&targets) {
        sockets.push(mcast_rx);
    }
    for ip in targets {
        if let Some(s) = bind_mdns_probe_socket(ip) {
            sockets.push(s);
        }
    }
    stats.sockets = sockets.len();
    if sockets.is_empty() {
        return (Vec::new(), stats);
    }

    // Send QU (0x8001) so Chromecast/Android TV replies unicast to our ephemeral port, plus standard QM (0x0001).
    let query_qu = build_mdns_ptr_query("_googlecast._tcp.local", true);
    let query_qm = build_mdns_ptr_query("_googlecast._tcp.local", false);
    let mcast_addr = SocketAddr::from((MDNS_MCAST, MDNS_PORT));
    for s in &sockets {
        let _ = s.send_to(&query_qu, mcast_addr).await;
        let _ = s.send_to(&query_qm, mcast_addr).await;
    }

    let mut found: HashMap<String, ParsedCastRecord> = HashMap::new();
    let mut peer_counts: HashMap<String, usize> = HashMap::new();
    let mut join_set = tokio::task::JoinSet::new();
    let deadline = Instant::now() + Duration::from_millis(eff_timeout);
    for (idx, sock) in sockets.into_iter().enumerate() {
        let q_qu = query_qu.clone();
        join_set.spawn(async move {
            let mut local: HashMap<String, ParsedCastRecord> = HashMap::new();
            let mut local_peers: HashMap<String, usize> = HashMap::new();
            let mut replies = 0usize;
            let mut buf = [0u8; 4096];
            let mut resent = false;
            loop {
                let remain = deadline.saturating_duration_since(Instant::now());
                if remain.is_zero() {
                    break;
                }
                if !resent && remain.as_millis() < (eff_timeout as u128 / 2) {
                    resent = true;
                    let _ = sock.send_to(&q_qu, mcast_addr).await;
                }
                let step = remain.min(Duration::from_millis(350));
                match tokio::time::timeout(step, sock.recv_from(&mut buf)).await {
                    Ok(Ok((n, SocketAddr::V4(peer)))) => {
                        replies += 1;
                        *local_peers.entry(peer.ip().to_string()).or_insert(0) += 1;
                        parse_mdns_response(&buf[..n], *peer.ip(), &mut local);
                    }
                    _ => {
                        let _ = idx;
                    }
                }
            }
            (local, local_peers, replies)
        });
    }

    while let Some(Ok((local, local_peers, replies))) = join_set.join_next().await {
        stats.replies += replies;
        for (ip, cnt) in local_peers {
            *peer_counts.entry(ip).or_insert(0) += cnt;
        }
        for (k, v) in local {
            let entry = found.entry(k).or_default();
            if entry.host_ip.is_empty() { entry.host_ip = v.host_ip; }
            if entry.port == 0 { entry.port = v.port; }
            if entry.friendly_name.is_empty() { entry.friendly_name = v.friendly_name; }
            if entry.model.is_empty() { entry.model = v.model; }
            if entry.id.is_empty() { entry.id = v.id; }
        }
    }

    let mut sorted_peers: Vec<(String, usize)> = peer_counts.into_iter().collect();
    sorted_peers.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    stats.peer_diag = sorted_peers
        .into_iter()
        .take(6)
        .map(|(ip, cnt)| format!("{ip}:{cnt}"))
        .collect();

    let mut devices: Vec<DlnaTvDevice> = found
        .into_values()
        .filter(|r| !r.host_ip.is_empty())
        .map(|r| make_cast_device(&r.host_ip, r.port, &r.friendly_name, &r.model, &r.id))
        .collect();
    devices.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    stats.devices_found = devices.len();
    (devices, stats)
}

/// Manual Chromecast probe by IP (bypasses multicast restrictions on Android / strict Wi-Fi routers).
pub async fn probe_cast_device_by_ip(ip_raw: &str, port: Option<u16>) -> Result<DlnaTvDevice, String> {
    let ip_str = ip_raw.trim();
    let ipv4: Ipv4Addr = ip_str
        .parse()
        .map_err(|_| format!("Некорректный IPv4-адрес: {ip_str}"))?;
    if !ipv4.is_private() && !ipv4.is_loopback() {
        return Err("Допускаются только локальные IP-адреса (192.168/10/172.16)".to_string());
    }
    let eff_port = port.unwrap_or(CAST_DEFAULT_PORT);
    let tcp_addr = SocketAddr::from((ipv4, eff_port));
    tokio::time::timeout(Duration::from_secs(3), tokio::net::TcpStream::connect(tcp_addr))
        .await
        .map_err(|_| format!("Chromecast {ip_str}:{eff_port} не отвечает (таймаут)"))?
        .map_err(|e| format!("Не удалось подключиться к {ip_str}:{eff_port}: {e}"))?;

    let mut name = format!("Chromecast ({ip_str})");
    let mut model = String::new();
    let mut id = String::new();
    if let Ok(cli) = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_millis(1800))
        .build()
    {
        if let Ok(resp) = cli.get(format!("http://{ip_str}:8008/setup/eureka_info")).send().await {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                if let Some(n) = val.get("name").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
                    name = n.trim().to_string();
                }
                if let Some(m) = val.get("detail").and_then(|d| d.get("model_name")).and_then(|v| v.as_str()) {
                    model = m.trim().to_string();
                }
                if let Some(u) = val.get("ssdp_udn").and_then(|v| v.as_str()) {
                    id = u.trim().to_string();
                }
            }
        }
    }
    Ok(make_cast_device(ip_str, eff_port, &name, &model, &id))
}
