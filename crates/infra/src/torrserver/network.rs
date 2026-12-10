use reqwest::Client;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkEndpoints {
    pub local_url: String,
    pub lan_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredLanServer {
    pub url: String,
    pub version: String,
    pub is_bridge: bool,
}

/// Detects the machine's primary LAN IPv4 address using a non-transmitting UDP route probe.
pub fn detect_network_endpoints(port: u16) -> NetworkEndpoints {
    let local_url = format!("http://127.0.0.1:{port}");
    let lan_ip = probe_lan_ipv4();
    let lan_url = lan_ip.map(|ip| format!("http://{ip}:{port}"));
    NetworkEndpoints { local_url, lan_url }
}

/// Scans the local `/24` IPv4 subnet for running TorrServer LAN Bridges (`:8091`) and MatriX instances (`:8090`).
pub async fn discover_lan_torrservers(timeout_ms: u64) -> Vec<DiscoveredLanServer> {
    let Some(local_ip_str) = probe_lan_ipv4() else {
        return Vec::new();
    };
    let Ok(local_ip) = local_ip_str.parse::<Ipv4Addr>() else {
        return Vec::new();
    };
    let [a, b, c, self_d] = local_ip.octets();
    let connect_ms = timeout_ms.clamp(150, 1200);
    let http_ms = (connect_ms + 700).min(2200);

    let client = Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_millis(connect_ms))
        .timeout(Duration::from_millis(http_ms))
        .build()
        .unwrap_or_else(|_| Client::new());

    let sem = Arc::new(Semaphore::new(48));
    let mut set: JoinSet<Option<DiscoveredLanServer>> = JoinSet::new();

    for host in 1u8..=254u8 {
        if host == self_d {
            continue;
        }
        let ip = Ipv4Addr::new(a, b, c, host);
        for port in [8091u16, 8090u16] {
            let permit = Arc::clone(&sem);
            let cl = client.clone();
            set.spawn(async move {
                let Ok(_p) = permit.acquire_owned().await else {
                    return None;
                };
                let addr: SocketAddr = (ip, port).into();
                let tcp = tokio::time::timeout(
                    Duration::from_millis(connect_ms),
                    TcpStream::connect(addr),
                )
                .await
                .ok()?
                .ok()?;
                drop(tcp);

                let url = format!("http://{ip}:{port}");
                let echo_url = format!("{url}/echo");
                let resp = cl.get(&echo_url).send().await.ok()?;
                let code = resp.status().as_u16();
                if code == 401 {
                    return Some(DiscoveredLanServer {
                        url,
                        version: "Auth required".to_string(),
                        is_bridge: port == 8091,
                    });
                }
                if !resp.status().is_success() {
                    return None;
                }
                let body = resp.text().await.unwrap_or_default();
                let trimmed = body.trim();
                let low = trimmed.to_ascii_lowercase();
                if low.starts_with("<html") || low.starts_with("<!doctype") {
                    return None;
                }
                let version: String = if trimmed.is_empty() {
                    "MatriX".to_string()
                } else {
                    trimmed.chars().take(64).collect()
                };
                let is_bridge = port == 8091 || low.contains("offlinebridge");
                Some(DiscoveredLanServer {
                    url,
                    version,
                    is_bridge,
                })
            });
        }
    }

    let mut found = Vec::new();
    while let Some(res) = set.join_next().await {
        if let Ok(Some(srv)) = res {
            found.push(srv);
        }
    }
    found.sort_by(|x, y| y.is_bridge.cmp(&x.is_bridge).then_with(|| x.url.cmp(&y.url)));
    found
}

fn probe_lan_ipv4() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    let local_addr = socket.local_addr().ok()?;
    let ip = local_addr.ip();
    if ip.is_ipv4() && !ip.is_loopback() && !ip.is_unspecified() {
        Some(ip.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_local_endpoint_with_port() {
        let ep = detect_network_endpoints(8090);
        assert_eq!(ep.local_url, "http://127.0.0.1:8090");
    }
}
