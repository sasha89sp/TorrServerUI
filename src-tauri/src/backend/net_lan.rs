//! Cross-platform LAN IPv4 enumeration & SSDP multicast socket helpers (Windows / macOS / Linux).
//! Prioritizes real physical LAN interfaces (e.g. `192.168.x.x` on Wi-Fi/Ethernet) over VPN tunnels.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use socket2::{Domain, Protocol, SockAddr, Socket, Type};

pub const SSDP_MCAST: Ipv4Addr = Ipv4Addr::new(239, 255, 255, 250);

#[derive(Debug, Clone, serde::Serialize)]
pub struct LanInterfaceInfo {
    pub ip: String,
    pub name: String,
    pub is_virtual: bool,
    pub score: i32,
    pub is_preferred: bool,
}

static LAN_CACHE: OnceLock<Mutex<(Instant, Vec<Ipv4Addr>)>> = OnceLock::new();
static LAN_IFACE_CACHE: OnceLock<Mutex<(Instant, Vec<LanInterfaceInfo>)>> = OnceLock::new();
static PREFERRED_LAN_IP: OnceLock<RwLock<Option<Ipv4Addr>>> = OnceLock::new();

fn preferred_ip_store() -> &'static RwLock<Option<Ipv4Addr>> {
    PREFERRED_LAN_IP.get_or_init(|| RwLock::new(None))
}

fn preferred_lan_file(userdata_dir: &Path) -> PathBuf {
    userdata_dir.join("lan_preferred_ip.txt")
}

pub fn get_preferred_lan_ip() -> Option<Ipv4Addr> {
    preferred_ip_store().read().ok().and_then(|g| *g)
}

pub fn init_preferred_lan_ip(userdata_dir: &Path) {
    let path = preferred_lan_file(userdata_dir);
    let parsed = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| s.trim().parse::<Ipv4Addr>().ok())
        .filter(|ip| is_usable_lan_ipv4(*ip));
    if let Ok(mut g) = preferred_ip_store().write() {
        *g = parsed;
    }
    invalidate_lan_ip_cache();
}

pub fn set_preferred_lan_ip(userdata_dir: &Path, raw: Option<&str>) -> Result<Option<String>, String> {
    let cleaned = raw.unwrap_or("").trim();
    let next_ip = if cleaned.is_empty() || cleaned.eq_ignore_ascii_case("auto") {
        None
    } else {
        let ip = cleaned
            .parse::<Ipv4Addr>()
            .map_err(|_| format!("Некорректный IPv4-адрес LAN: {cleaned}"))?;
        if !is_usable_lan_ipv4(ip) {
            return Err(format!("IPv4-адрес не подходит для LAN: {cleaned}"));
        }
        Some(ip)
    };
    let path = preferred_lan_file(userdata_dir);
    match next_ip {
        Some(ip) => {
            std::fs::write(&path, ip.to_string())
                .map_err(|e| format!("Не удалось сохранить preferred LAN IP: {e}"))?;
        }
        None => {
            let _ = std::fs::remove_file(&path);
        }
    }
    if let Ok(mut g) = preferred_ip_store().write() {
        *g = next_ip;
    }
    invalidate_lan_ip_cache();
    Ok(next_ip.map(|ip| ip.to_string()))
}

pub fn invalidate_lan_ip_cache() {
    if let Ok(mut guard) = LAN_CACHE.get_or_init(|| Mutex::new((Instant::now() - Duration::from_secs(60), Vec::new()))).lock() {
        guard.0 = Instant::now() - Duration::from_secs(60);
    }
    if let Ok(mut guard) = LAN_IFACE_CACHE.get_or_init(|| Mutex::new((Instant::now() - Duration::from_secs(60), Vec::new()))).lock() {
        guard.0 = Instant::now() - Duration::from_secs(60);
    }
}

fn is_virtual_ipv4_range(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    (o[0] == 198 && (18..=19).contains(&o[1]))
        || (o[0] == 100 && (64..=127).contains(&o[1]))
        || (o[0] == 172 && o[1] == 17)
}

fn is_usable_lan_ipv4(ip: Ipv4Addr) -> bool {
    !ip.is_unspecified()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_multicast()
        && !ip.is_broadcast()
        && ip.octets()[0] != 255
}

fn is_virtual_iface_name(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    [
        "utun", "tun", "tap", "wg", "wintun", "wireguard", "amnezia", "awg",
        "awdl", "llw", "bridge", "docker", "veth", "virbr", "vmnet", "vbox",
        "vethernet", "hyper-v", "wsl", "tailscale", "zerotier", "loopback",
        "bluetooth", "gif0", "stf0", "anpi", "ap1",
    ]
    .iter()
    .any(|tok| low.contains(tok))
}

fn score_ipv4(ip: Ipv4Addr, iface_name: &str, preferred_probe: Option<Ipv4Addr>) -> i32 {
    let o = ip.octets();
    let mut score = 0i32;

    if o[0] == 192 && o[1] == 168 {
        score += 120;
    } else if o[0] == 172 && (16..=31).contains(&o[1]) {
        // Docker defaults to 172.17.x.x -> keep below normal LAN ranges
        score += if o[1] == 17 { 10 } else { 75 };
    } else if o[0] == 10 {
        score += 85;
    } else if o[0] == 100 && (64..=127).contains(&o[1]) {
        // CGNAT / Tailscale
        score -= 40;
    } else if o[0] == 198 && (18..=19).contains(&o[1]) {
        // Benchmarking / TUN fake IP space (e.g. clash/v2ray/sing-box)
        score -= 90;
    } else {
        score += 20;
    }

    if !iface_name.is_empty() {
        if is_virtual_iface_name(iface_name) {
            score -= 110;
        } else {
            let low = iface_name.to_ascii_lowercase();
            if low.starts_with("en") || low.starts_with("eth") || low.starts_with("wl") || low.contains("wi-fi") || low.contains("ethernet") || low.contains("беспровод") {
                score += 35;
            }
        }
    }

    if preferred_probe == Some(ip) {
        score += 25;
    }
    score
}

fn udp_probe_local_ipv4(target: &str) -> Option<Ipv4Addr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect(target).ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if is_usable_lan_ipv4(ip) => Some(ip),
        _ => None,
    }
}

fn parse_ipv4_token(tok: &str) -> Option<Ipv4Addr> {
    let cleaned = tok
        .trim_matches(|c: char| !c.is_ascii_digit() && c != '.')
        .trim();
    cleaned.parse::<Ipv4Addr>().ok().filter(|ip| is_usable_lan_ipv4(*ip))
}

#[cfg(target_os = "macos")]
fn collect_os_interfaces() -> Vec<(String, Ipv4Addr)> {
    let mut out = Vec::new();
    let Ok(output) = std::process::Command::new("ifconfig").output() else {
        return out;
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut cur_iface = String::new();
    for line in text.lines() {
        if !line.starts_with('\t') && !line.starts_with(' ') {
            if let Some((name, _)) = line.split_once(':') {
                cur_iface = name.trim().to_string();
            }
        } else if let Some(rest) = line.trim().strip_prefix("inet ") {
            if let Some(ip_tok) = rest.split_whitespace().next() {
                if let Some(ip) = parse_ipv4_token(ip_tok) {
                    out.push((cur_iface.clone(), ip));
                }
            }
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn collect_os_interfaces() -> Vec<(String, Ipv4Addr)> {
    let mut out = Vec::new();
    if let Ok(output) = std::process::Command::new("ip").args(["-4", "-o", "addr", "show", "scope", "global"]).output() {
        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 4 {
                let iface = parts[1].to_string();
                let ip_part = parts[3].split('/').next().unwrap_or("");
                if let Some(ip) = parse_ipv4_token(ip_part) {
                    out.push((iface, ip));
                }
            }
        }
    }
    out
}

#[cfg(target_os = "windows")]
fn collect_os_interfaces() -> Vec<(String, Ipv4Addr)> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut out = Vec::new();
    let mut cmd = std::process::Command::new("netsh");
    cmd.args(["interface", "ipv4", "show", "addresses"]);
    cmd.creation_flags(CREATE_NO_WINDOW);
    if let Ok(output) = cmd.output() {
        let text = String::from_utf8_lossy(&output.stdout);
        let mut cur_iface = String::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !line.starts_with(' ') && !line.starts_with('\t') {
                if let Some(q1) = trimmed.find('"') {
                    if let Some(q2) = trimmed[q1 + 1..].find('"') {
                        cur_iface = trimmed[q1 + 1..q1 + 1 + q2].to_string();
                        continue;
                    }
                }
                cur_iface = trimmed.to_string();
                continue;
            }
            let low = trimmed.to_ascii_lowercase();
            // Skip subnet masks, gateways, and DNS lines regardless of Windows language
            if low.contains("255.") || low.contains("gateway") || low.contains("шлюз") || low.contains("subnet") || low.contains("маск") || low.contains("prefix") || low.contains("metric") || low.contains("метрик") {
                continue;
            }
            if let Some((_, rhs)) = trimmed.split_once(':') {
                let first_tok = rhs.split_whitespace().next().unwrap_or("");
                if let Some(ip) = parse_ipv4_token(first_tok) {
                    out.push((cur_iface.clone(), ip));
                }
            }
        }
    }
    out
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn collect_os_interfaces() -> Vec<(String, Ipv4Addr)> {
    Vec::new()
}

pub fn refresh_all_lan_interfaces() -> Vec<LanInterfaceInfo> {
    let mut scored: HashMap<Ipv4Addr, (i32, String, bool)> = HashMap::new();
    let probe_default = udp_probe_local_ipv4("8.8.8.8:80");
    let preferred = get_preferred_lan_ip();

    for (iface, ip) in collect_os_interfaces() {
        let mut sc = score_ipv4(ip, &iface, probe_default);
        let is_virt = is_virtual_iface_name(&iface) || is_virtual_ipv4_range(ip);
        if preferred == Some(ip) {
            sc += 1000;
        }
        scored
            .entry(ip)
            .and_modify(|prev| {
                if sc > prev.0 {
                    *prev = (sc, iface.clone(), is_virt);
                }
            })
            .or_insert((sc, iface, is_virt));
    }

    for target in ["192.168.1.1:80", "192.168.0.1:80", "192.168.31.1:80", "10.0.0.1:80", "172.16.0.1:80", "8.8.8.8:80"] {
        if let Some(ip) = udp_probe_local_ipv4(target) {
            let mut sc = score_ipv4(ip, "", probe_default);
            let is_virt = is_virtual_ipv4_range(ip);
            if preferred == Some(ip) {
                sc += 1000;
            }
            scored.entry(ip).or_insert((sc, String::new(), is_virt));
        }
    }

    let mut items: Vec<LanInterfaceInfo> = scored
        .into_iter()
        .map(|(ip, (score, name, is_virtual))| LanInterfaceInfo {
            ip: ip.to_string(),
            name,
            is_virtual,
            score,
            is_preferred: preferred == Some(ip),
        })
        .collect();
    items.sort_by(|a, b| {
        b.is_preferred
            .cmp(&a.is_preferred)
            .then_with(|| a.is_virtual.cmp(&b.is_virtual))
            .then_with(|| b.score.cmp(&a.score))
            .then_with(|| a.ip.cmp(&b.ip))
    });

    let ips: Vec<Ipv4Addr> = items
        .iter()
        .filter_map(|info| info.ip.parse::<Ipv4Addr>().ok())
        .collect();

    if let Ok(mut guard) = LAN_IFACE_CACHE.get_or_init(|| Mutex::new((Instant::now(), Vec::new()))).lock() {
        *guard = (Instant::now(), items.clone());
    }
    if let Ok(mut guard) = LAN_CACHE.get_or_init(|| Mutex::new((Instant::now(), Vec::new()))).lock() {
        *guard = (Instant::now(), ips);
    }
    items
}

pub fn list_lan_interfaces() -> Vec<LanInterfaceInfo> {
    if let Ok(guard) = LAN_IFACE_CACHE.get_or_init(|| Mutex::new((Instant::now() - Duration::from_secs(60), Vec::new()))).lock() {
        if guard.0.elapsed() < Duration::from_secs(20) && !guard.1.is_empty() {
            return guard.1.clone();
        }
    }
    refresh_all_lan_interfaces()
}

pub fn refresh_all_lan_ipv4s() -> Vec<Ipv4Addr> {
    refresh_all_lan_interfaces()
        .into_iter()
        .filter_map(|info| info.ip.parse::<Ipv4Addr>().ok())
        .collect()
}

static LAN_REFRESHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn detect_all_lan_ipv4s() -> Vec<Ipv4Addr> {
    if let Ok(guard) = LAN_CACHE.get_or_init(|| Mutex::new((Instant::now() - Duration::from_secs(60), Vec::new()))).lock() {
        if guard.0.elapsed() < Duration::from_secs(30) && !guard.1.is_empty() {
            return guard.1.clone();
        }
    }
    refresh_all_lan_ipv4s()
}

/// Returns physical non-virtual LAN IPv4 addresses (bypassing VPN/TUN/Docker interfaces).
/// If the user explicitly pinned a preferred LAN IP, it is placed first.
/// Falls back to all detected LAN IPv4s only when no physical interfaces are found.
pub fn detect_physical_lan_ipv4s() -> Vec<Ipv4Addr> {
    let preferred = get_preferred_lan_ip();
    let infos = list_lan_interfaces();
    let mut out: Vec<Ipv4Addr> = Vec::new();
    if let Some(pref) = preferred {
        out.push(pref);
    }
    for info in &infos {
        if !info.is_virtual {
            if let Ok(ip) = info.ip.parse::<Ipv4Addr>() {
                if !out.contains(&ip) {
                    out.push(ip);
                }
            }
        }
    }
    if out.is_empty() {
        for info in infos {
            if let Ok(ip) = info.ip.parse::<Ipv4Addr>() {
                if !out.contains(&ip) {
                    out.push(ip);
                }
            }
        }
    }
    out
}

/// Non-blocking LAN IP lookup: returns preferred/cached IP immediately and refreshes stale cache in background.
pub fn detect_lan_ip_fast() -> String {
    if let Some(pref) = get_preferred_lan_ip() {
        return pref.to_string();
    }
    let cached = LAN_CACHE
        .get_or_init(|| Mutex::new((Instant::now() - Duration::from_secs(60), Vec::new())))
        .lock()
        .ok()
        .map(|g| (g.0.elapsed(), g.1.first().copied()));
    if let Some((age, first_opt)) = cached {
        if age >= Duration::from_secs(15) || first_opt.is_none() {
            if !LAN_REFRESHING.swap(true, std::sync::atomic::Ordering::SeqCst) {
                std::thread::spawn(|| {
                    let _ = refresh_all_lan_interfaces();
                    LAN_REFRESHING.store(false, std::sync::atomic::Ordering::SeqCst);
                });
            }
        }
        if let Some(ip) = first_opt {
            return ip.to_string();
        }
    }
    udp_probe_local_ipv4("192.168.1.1:80")
        .or_else(|| udp_probe_local_ipv4("8.8.8.8:80"))
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

pub fn detect_lan_ip() -> String {
    detect_physical_lan_ipv4s()
        .into_iter()
        .next()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

pub fn rewrite_loopback_to_lan(raw_url: &str, lan_ip: &str) -> String {
    let trimmed = raw_url.trim();
    if lan_ip.is_empty() || lan_ip == "127.0.0.1" {
        return trimmed.to_string();
    }
    if let Ok(mut parsed) = url::Url::parse(trimmed) {
        if let Some(host) = parsed.host_str() {
            if host.eq_ignore_ascii_case("127.0.0.1") || host.eq_ignore_ascii_case("localhost") || host == "::1" {
                if parsed.set_host(Some(lan_ip)).is_ok() {
                    return parsed.to_string();
                }
            }
        }
    }
    trimmed.to_string()
}

/// Parses `192.168.1.45` or `192.168.1.45:8009` (optionally prefixed with scheme) into a private/loopback IPv4 and optional port.
pub fn parse_lan_ip_and_port(raw: &str) -> Result<(Ipv4Addr, Option<u16>), String> {
    let mut s = raw.trim();
    for prefix in ["http://", "https://", "cast://", "kodi://"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
            break;
        }
    }
    let host_port = s.split('/').next().unwrap_or(s).trim();
    let (ip_s, port_opt) = if let Some((h, p)) = host_port.split_once(':') {
        let port = p
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|&v| v > 0);
        (h.trim(), port)
    } else {
        (host_port, None)
    };
    let ipv4: Ipv4Addr = ip_s
        .parse()
        .map_err(|_| format!("Некорректный IPv4-адрес: {}", raw.trim()))?;
    if !ipv4.is_private() && !ipv4.is_loopback() {
        return Err("Допускаются только локальные IP-адреса (192.168/10/172.16)".to_string());
    }
    Ok((ipv4, port_opt))
}

/// Opens a `0.0.0.0:1900` SSDP UDP socket with `SO_REUSEADDR` and `SO_REUSEPORT` (macOS/Linux)
/// and joins `239.255.255.250` on all detected local LAN IPv4 interfaces.
pub fn bind_ssdp_multicast_socket() -> Result<tokio::net::UdpSocket, String> {
    let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))
        .map_err(|e| format!("ssdp socket create: {e}"))?;
    let _ = sock.set_reuse_address(true);
    #[cfg(all(unix, not(any(target_os = "solaris", target_os = "illumos"))))]
    let _ = sock.set_reuse_port(true);

    let bind_addr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 1900));
    sock.bind(&SockAddr::from(bind_addr))
        .map_err(|e| format!("ssdp bind 0.0.0.0:1900: {e}"))?;
    let _ = sock.set_multicast_loop_v4(true);
    let _ = sock.set_multicast_ttl_v4(4);
    let phys_ifaces = detect_physical_lan_ipv4s();
    if phys_ifaces.is_empty() {
        let _ = sock.join_multicast_v4(&SSDP_MCAST, &Ipv4Addr::UNSPECIFIED);
    } else {
        let _ = sock.set_multicast_if_v4(&phys_ifaces[0]);
        for ip in phys_ifaces {
            let _ = sock.join_multicast_v4(&SSDP_MCAST, &ip);
        }
    }
    sock.set_nonblocking(true)
        .map_err(|e| format!("ssdp set_nonblocking: {e}"))?;
    let std_sock: UdpSocket = sock.into();
    tokio::net::UdpSocket::from_std(std_sock).map_err(|e| format!("ssdp from_std: {e}"))
}

/// Creates a blocking UDP socket bound to a specific LAN IPv4 interface (`0.0.0.0` if fallback)
/// for sending SSDP `M-SEARCH` multicast packets out the exact physical NIC.
pub fn bind_ssdp_search_socket(iface_ip: Ipv4Addr) -> Option<UdpSocket> {
    let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).ok()?;
    let _ = sock.set_reuse_address(true);
    let bind_addr = SocketAddr::V4(SocketAddrV4::new(iface_ip, 0));
    sock.bind(&SockAddr::from(bind_addr)).ok()?;
    let _ = sock.set_multicast_ttl_v4(4);
    let _ = sock.set_multicast_loop_v4(true);
    if !iface_ip.is_unspecified() {
        let _ = sock.set_multicast_if_v4(&iface_ip);
    }
    let std_sock: UdpSocket = sock.into();
    let _ = std_sock.set_read_timeout(Some(Duration::from_millis(220)));
    Some(std_sock)
}
