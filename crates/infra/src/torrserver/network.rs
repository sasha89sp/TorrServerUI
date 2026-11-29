use std::net::UdpSocket;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkEndpoints {
    pub local_url: String,
    pub lan_url: Option<String>,
}

/// Detects the machine's primary LAN IPv4 address using a non-transmitting UDP route probe.
pub fn detect_network_endpoints(port: u16) -> NetworkEndpoints {
    let local_url = format!("http://127.0.0.1:{port}");
    let lan_ip = probe_lan_ipv4();
    let lan_url = lan_ip.map(|ip| format!("http://{ip}:{port}"));
    NetworkEndpoints { local_url, lan_url }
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
