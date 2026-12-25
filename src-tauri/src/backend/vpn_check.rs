//! Local SOCKS5h proxy probe and external IP check (AmneziaWG / Tor / Direct).

use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use reqwest::{Client, Proxy};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ProxyProbeResult {
    pub reachable: bool,
    pub host_port: String,
    pub external_ip: String,
    pub latency_ms: u64,
    pub error: Option<String>,
}

pub fn probe_tcp_port(port: u16) -> bool {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    TcpStream::connect_timeout(&addr, Duration::from_millis(600)).is_ok()
}

pub async fn check_proxy_external_ip(
    socks_port: Option<u16>,
    service_label: Option<&str>,
) -> ProxyProbeResult {
    let label = service_label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("amnezia-box");
    let is_tor = label.to_ascii_lowercase().contains("tor");
    let host_port = socks_port
        .map(|p| format!("127.0.0.1:{p}"))
        .unwrap_or_else(|| "direct".to_string());
    if let Some(p) = socks_port {
        if !probe_tcp_port(p) {
            return ProxyProbeResult {
                reachable: false,
                host_port,
                external_ip: String::new(),
                latency_ms: 0,
                error: Some(format!(
                    "Локальный порт 127.0.0.1:{p} не слушается ({label} не запущен)"
                )),
            };
        }
    }

    let timeout_secs = if is_tor { 22 } else { 12 };
    let mut builder = Client::builder().timeout(Duration::from_secs(timeout_secs));
    if let Some(p) = socks_port {
        match Proxy::all(format!("socks5h://127.0.0.1:{p}")) {
            Ok(px) => builder = builder.proxy(px),
            Err(e) => {
                return ProxyProbeResult {
                    reachable: false,
                    host_port,
                    external_ip: String::new(),
                    latency_ms: 0,
                    error: Some(e.to_string()),
                };
            }
        }
    }

    let cli = match builder.build() {
        Ok(c) => c,
        Err(e) => {
            return ProxyProbeResult {
                reachable: false,
                host_port,
                external_ip: String::new(),
                latency_ms: 0,
                error: Some(e.to_string()),
            };
        }
    };

    let t0 = Instant::now();
    match cli.get("https://api.ipify.org").send().await {
        Ok(resp) if resp.status().is_success() => {
            let ip = resp.text().await.unwrap_or_default().trim().to_string();
            ProxyProbeResult {
                reachable: true,
                host_port,
                external_ip: ip,
                latency_ms: t0.elapsed().as_millis() as u64,
                error: None,
            }
        }
        Ok(resp) => ProxyProbeResult {
            reachable: false,
            host_port,
            external_ip: String::new(),
            latency_ms: t0.elapsed().as_millis() as u64,
            error: Some(format!("HTTP {}", resp.status())),
        },
        Err(e) => ProxyProbeResult {
            reachable: false,
            host_port,
            external_ip: String::new(),
            latency_ms: t0.elapsed().as_millis() as u64,
            error: Some(e.to_string()),
        },
    }
}
