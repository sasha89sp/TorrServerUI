//! Local SOCKS5h proxy probe and external IP check (AmneziaWG / Tor / Direct).

use std::error::Error;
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

fn format_error_chain(err: &(dyn Error + 'static)) -> String {
    let mut parts = vec![err.to_string()];
    let mut cur = err.source();
    while let Some(src) = cur {
        let s = src.to_string();
        if !parts.iter().any(|p| p == &s) {
            parts.push(s);
        }
        cur = src.source();
    }
    parts.join(" -> ")
}

async fn run_ip_probe(
    proxy_url: Option<&str>,
    target_url: &str,
    timeout_secs: u64,
) -> Result<(String, u64), String> {
    let mut builder = Client::builder().timeout(Duration::from_secs(timeout_secs));
    if let Some(pu) = proxy_url {
        let px = Proxy::all(pu).map_err(|e| format!("proxy({pu}): {}", format_error_chain(&e)))?;
        builder = builder.proxy(px);
    }
    let cli = builder
        .build()
        .map_err(|e| format!("client_build: {}", format_error_chain(&e)))?;
    let t0 = Instant::now();
    match cli.get(target_url).send().await {
        Ok(resp) if resp.status().is_success() => {
            let ip = resp.text().await.unwrap_or_default().trim().to_string();
            if ip.is_empty() {
                Err("empty response body".to_string())
            } else {
                Ok((ip, t0.elapsed().as_millis() as u64))
            }
        }
        Ok(resp) => Err(format!("HTTP {}", resp.status())),
        Err(e) => Err(format_error_chain(&e)),
    }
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
    let attempts: Vec<(Option<String>, &str, &str)> = match socks_port {
        Some(p) if !is_tor => vec![
            (Some(format!("socks5h://127.0.0.1:{p}")), "https://api.ipify.org", "socks5h/https"),
            (Some(format!("http://127.0.0.1:{p}")), "https://api.ipify.org", "http/https"),
            (Some(format!("http://127.0.0.1:{p}")), "http://api.ipify.org", "http/http"),
        ],
        Some(p) => vec![
            (Some(format!("socks5h://127.0.0.1:{p}")), "https://api.ipify.org", "tor-socks5h"),
        ],
        None => vec![(None, "https://api.ipify.org", "direct")],
    };

    let mut errors: Vec<String> = Vec::new();
    for (proxy_url, target_url, tag) in attempts {
        match run_ip_probe(proxy_url.as_deref(), target_url, timeout_secs).await {
            Ok((ip, ms)) => {
                return ProxyProbeResult {
                    reachable: true,
                    host_port,
                    external_ip: ip,
                    latency_ms: ms,
                    error: None,
                };
            }
            Err(err) => errors.push(format!("[{tag}] {err}")),
        }
    }

    ProxyProbeResult {
        reachable: false,
        host_port,
        external_ip: String::new(),
        latency_ms: 0,
        error: Some(errors.join(" | ")),
    }
}
