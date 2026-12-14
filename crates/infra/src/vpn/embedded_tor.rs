//! Embedded On-Demand Tor client (`arti-client`, `feature = "embedded-tor"`).
//! Stores state/cache in `UserData/tor/`, supports optional user bridges (`obfs4`/`Snowflake`/`WebTunnel`),
//! enables `.onion` hidden service routing, and exposes a local `127.0.0.1` SOCKS5h listener only on demand.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use torrserver_core::TorSettings;

use super::traffic::VpnTrafficCounter;

#[cfg(feature = "embedded-tor")]
use arti_client::config::{BridgeConfigBuilder, TorClientConfigBuilder};
#[cfg(feature = "embedded-tor")]
use arti_client::TorClient;
#[cfg(feature = "embedded-tor")]
use tokio::net::TcpListener;

#[derive(Debug, Clone)]
pub struct TorRuntimeStatus {
    pub compiled_in: bool,
    pub enabled: bool,
    pub running: bool,
    pub bootstrapping: bool,
    pub socks5h_url: String,
    pub bridges_count: usize,
    pub status_note: String,
}

pub struct EmbeddedTorBackend {
    #[allow(dead_code)]
    tor_dir: PathBuf,
    #[allow(dead_code)]
    traffic: Arc<VpnTrafficCounter>,
    state: Arc<Mutex<TorInner>>,
    #[cfg(feature = "embedded-tor")]
    boot_lock: Arc<tokio::sync::Mutex<()>>,
}

struct TorInner {
    running: bool,
    bootstrapping: bool,
    socks_port: u16,
    #[allow(dead_code)]
    bridges_fingerprint: String,
    last_error: String,
    #[cfg(feature = "embedded-tor")]
    server_abort: Option<tokio::task::AbortHandle>,
}

impl EmbeddedTorBackend {
    pub fn new(tor_dir: PathBuf, default_port: u16, traffic: Arc<VpnTrafficCounter>) -> Self {
        let port = if default_port < 1024 {
            10809
        } else {
            default_port
        };
        Self {
            tor_dir,
            traffic,
            state: Arc::new(Mutex::new(TorInner {
                running: false,
                bootstrapping: false,
                socks_port: port,
                bridges_fingerprint: String::new(),
                last_error: String::new(),
                #[cfg(feature = "embedded-tor")]
                server_abort: None,
            })),
            #[cfg(feature = "embedded-tor")]
            boot_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    pub fn is_compiled_in() -> bool {
        cfg!(feature = "embedded-tor")
    }

    pub fn status(&self, cfg: &TorSettings) -> TorRuntimeStatus {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let bridges_count = cfg.bridge_lines().len();
        let socks5h_url = format!("socks5h://127.0.0.1:{}", cfg.effective_port());
        let status_note = if !Self::is_compiled_in() {
            "Встроенный Tor отключён в сборке (фича embedded-tor).".to_string()
        } else if !cfg.enabled {
            "Tor выключен в настройках".to_string()
        } else if guard.bootstrapping {
            "Подключение к сети Tor (Arti)...".to_string()
        } else if !guard.last_error.is_empty() {
            guard.last_error.clone()
        } else if guard.running {
            if bridges_count > 0 {
                format!(
                    "Tor активен • 127.0.0.1:{} ({bridges_count} мост.)",
                    guard.socks_port
                )
            } else {
                format!("Tor активен • 127.0.0.1:{}", guard.socks_port)
            }
        } else {
            "По требованию (запускается только при .onion или отказе AWG)".to_string()
        };

        TorRuntimeStatus {
            compiled_in: Self::is_compiled_in(),
            enabled: cfg.enabled,
            running: guard.running,
            bootstrapping: guard.bootstrapping,
            socks5h_url,
            bridges_count,
            status_note,
        }
    }

    /// Bootstraps embedded Arti Tor On-Demand and starts its local loopback SOCKS5h proxy.
    pub async fn ensure_started(&self, cfg: &TorSettings) -> Result<String, String> {
        if !cfg.enabled {
            return Err("Встроенный Tor отключён в настройках.".to_string());
        }

        #[cfg(not(feature = "embedded-tor"))]
        {
            return Err(
                "Встроенный Tor отключён при сборке (фича embedded-tor).".to_string(),
            );
        }

        #[cfg(feature = "embedded-tor")]
        {
            let _boot_guard = self.boot_lock.lock().await;
            let port = cfg.effective_port();
            let bridges_fp = cfg.bridges_text.trim().to_string();
            let socks_url = format!("socks5h://127.0.0.1:{port}");

            {
                let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                if guard.running
                    && guard.socks_port == port
                    && guard.bridges_fingerprint == bridges_fp
                {
                    return Ok(socks_url);
                }
            }

            self.shutdown();

            {
                let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                guard.bootstrapping = true;
                guard.last_error.clear();
            }

            let state_dir = self.tor_dir.join("state");
            let cache_dir = self.tor_dir.join("cache");
            let _ = std::fs::create_dir_all(&state_dir);
            let _ = std::fs::create_dir_all(&cache_dir);

            let mut builder = TorClientConfigBuilder::from_directories(&state_dir, &cache_dir);
            builder.address_filter().allow_onion_addrs(true);

            let bridge_lines = cfg.bridge_lines();
            let mut parsed_bridges = 0usize;
            for line in &bridge_lines {
                match line.parse::<BridgeConfigBuilder>() {
                    Ok(bridge) => {
                        builder.bridges().bridges().push(bridge);
                        parsed_bridges += 1;
                    }
                    Err(err) => {
                        let msg = format!("Некорректная строка Tor-моста «{line}»: {err}");
                        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.bootstrapping = false;
                        guard.last_error = msg.clone();
                        return Err(msg);
                    }
                }
            }
            let _ = parsed_bridges;

            let config = match builder.build() {
                Ok(c) => c,
                Err(err) => {
                    let msg = format!("Ошибка конфигурации встроенного Tor (Arti): {err}");
                    let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.bootstrapping = false;
                    guard.last_error = msg.clone();
                    return Err(msg);
                }
            };

            let tor_client = match tokio::time::timeout(
                std::time::Duration::from_secs(45),
                TorClient::create_bootstrapped(config),
            )
            .await
            {
                Ok(Ok(client)) => Arc::new(client),
                Ok(Err(err)) => {
                    let msg = format!(
                        "Не удалось подключиться к сети Tor: {err}. При блокировке Tor добавьте мосты (obfs4/Snowflake/WebTunnel) в настройках."
                    );
                    let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.bootstrapping = false;
                    guard.last_error = msg.clone();
                    return Err(msg);
                }
                Err(_) => {
                    let msg = "Таймаут подключения к сети Tor (45 с). При блокировке добавьте мосты в настройках.".to_string();
                    let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.bootstrapping = false;
                    guard.last_error = msg.clone();
                    return Err(msg);
                }
            };

            let listener = match TcpListener::bind(("127.0.0.1", port)).await {
                Ok(l) => l,
                Err(err) => {
                    let msg = format!("Не удалось открыть локальный Tor SOCKS5 порт 127.0.0.1:{port}: {err}");
                    let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.bootstrapping = false;
                    guard.last_error = msg.clone();
                    return Err(msg);
                }
            };

            let traffic_srv = Arc::clone(&self.traffic);
            let server_task = tokio::spawn(async move {
                while let Ok((mut stream, _)) = listener.accept().await {
                    let client = Arc::clone(&tor_client);
                    let cnt = Arc::clone(&traffic_srv);
                    tokio::spawn(async move {
                        use super::socks5::{accept_socks5_connect, send_socks5_reply};
                        let Ok(target) = accept_socks5_connect(&mut stream).await else {
                            return;
                        };
                        let (host, port) = target.host_and_port();
                        let tor_stream = match tokio::time::timeout(
                            std::time::Duration::from_secs(25),
                            client.connect((host.as_str(), port)),
                        )
                        .await
                        {
                            Ok(Ok(s)) => s,
                            _ => {
                                let _ = send_socks5_reply(&mut stream, 0x04).await;
                                return;
                            }
                        };
                        if send_socks5_reply(&mut stream, 0x00).await.is_ok() {
                            super::traffic::copy_bidirectional_counted(stream, tor_stream, cnt)
                                .await;
                        }
                    });
                }
            });

            {
                let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                guard.running = true;
                guard.bootstrapping = false;
                guard.socks_port = port;
                guard.bridges_fingerprint = bridges_fp;
                guard.last_error.clear();
                guard.server_abort = Some(server_task.abort_handle());
            }

            Ok(socks_url)
        }
    }

    pub fn shutdown(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(feature = "embedded-tor")]
        if let Some(h) = guard.server_abort.take() {
            h.abort();
        }
        guard.running = false;
        guard.bootstrapping = false;
    }
}
