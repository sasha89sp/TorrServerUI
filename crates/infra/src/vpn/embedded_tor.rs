//! Embedded On-Demand Tor client (`arti-client`, `feature = "embedded-tor"`).
//! Stores state/cache in `UserData/tor/`, supports optional user bridges (`obfs4`/`Snowflake`/`WebTunnel`),
//! enforces failure cooldown for background failover, and supports instant cancellation.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use torrserver_core::TorSettings;

use super::traffic::VpnTrafficCounter;

#[cfg(feature = "embedded-tor")]
use super::embedded_tor_pt::build_pt_configs;
#[cfg(feature = "embedded-tor")]
use arti_client::config::{BridgeConfigBuilder, TorClientConfigBuilder};
#[cfg(feature = "embedded-tor")]
use arti_client::TorClient;
#[cfg(feature = "embedded-tor")]
use tokio::net::TcpListener;

const BG_FAIL_COOLDOWN_SECS: u64 = 90;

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
    generation: Arc<AtomicU64>,
    #[cfg(feature = "embedded-tor")]
    boot_lock: Arc<tokio::sync::Mutex<()>>,
    #[cfg(feature = "embedded-tor")]
    cancel_notify: Arc<tokio::sync::Notify>,
}

struct TorInner {
    running: bool,
    bootstrapping: bool,
    socks_port: u16,
    #[allow(dead_code)]
    bridges_fingerprint: String,
    last_error: String,
    cooldown_until: Option<Instant>,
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
                cooldown_until: None,
                #[cfg(feature = "embedded-tor")]
                server_abort: None,
            })),
            generation: Arc::new(AtomicU64::new(0)),
            #[cfg(feature = "embedded-tor")]
            boot_lock: Arc::new(tokio::sync::Mutex::new(())),
            #[cfg(feature = "embedded-tor")]
            cancel_notify: Arc::new(tokio::sync::Notify::new()),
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
            "Подключение к сети Tor (Arti)... Нажмите «Отменить Tor» для остановки.".to_string()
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

    /// Cancels an in-flight Tor bootstrap immediately so the UI/user is never blocked.
    pub fn cancel_bootstrap(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if guard.bootstrapping {
                guard.bootstrapping = false;
                guard.last_error = "Подключение к Tor отменено.".to_string();
            }
        }
        #[cfg(feature = "embedded-tor")]
        self.cancel_notify.notify_waiters();
    }

    /// Clears background failure cooldown (called when the user edits bridges or requests a manual test).
    pub fn clear_cooldown(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.cooldown_until = None;
        if !guard.bootstrapping {
            guard.last_error.clear();
        }
    }

    /// Background On-Demand startup used by automatic search/Wave failover (honors 90s failure cooldown).
    pub async fn ensure_started(&self, cfg: &TorSettings) -> Result<String, String> {
        self.ensure_started_inner(cfg, true).await
    }

    /// Interactive startup triggered explicitly by the user («Проверить Tor»).
    /// Clears cooldown and cancels any stale background attempt before acquiring the bootstrap lock.
    pub async fn ensure_started_interactive(&self, cfg: &TorSettings) -> Result<String, String> {
        self.clear_cooldown();
        let was_bootstrapping = self
            .state
            .lock()
            .map(|g| g.bootstrapping)
            .unwrap_or(false);
        if was_bootstrapping {
            self.cancel_bootstrap();
        }
        self.ensure_started_inner(cfg, false).await
    }

    async fn ensure_started_inner(
        &self,
        cfg: &TorSettings,
        honor_cooldown: bool,
    ) -> Result<String, String> {
        if !cfg.enabled {
            return Err("Встроенный Tor отключён в настройках.".to_string());
        }

        #[cfg(not(feature = "embedded-tor"))]
        {
            let _ = honor_cooldown;
            return Err(
                "Встроенный Tor отключён при сборке (фича embedded-tor).".to_string(),
            );
        }

        #[cfg(feature = "embedded-tor")]
        {
            if honor_cooldown {
                let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(until) = guard.cooldown_until {
                    if Instant::now() < until {
                        let msg = if guard.last_error.is_empty() {
                            "Tor временно недоступен (пауза перед повтором).".to_string()
                        } else {
                            guard.last_error.clone()
                        };
                        return Err(msg);
                    }
                }
            }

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
                if honor_cooldown {
                    if let Some(until) = guard.cooldown_until {
                        if Instant::now() < until {
                            return Err(guard.last_error.clone());
                        }
                    }
                }
            }

            // Stop any stale local SOCKS listener without calling cancel_bootstrap(),
            // otherwise self.generation would increment and self-cancel this bootstrap.
            self.stop_running_server();
            let my_gen = self.generation.load(Ordering::SeqCst);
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
            let mut has_bridges = false;
            for line in &bridge_lines {
                match line.parse::<BridgeConfigBuilder>() {
                    Ok(bridge) => {
                        builder.bridges().bridges().push(bridge);
                        has_bridges = true;
                    }
                    Err(err) => {
                        let msg = format!("Некорректная строка Tor-моста «{line}»: {err}");
                        self.record_boot_error(&msg, false);
                        return Err(msg);
                    }
                }
            }

            if has_bridges {
                match build_pt_configs(&bridge_lines, &self.tor_dir) {
                    Ok(pts) => {
                        for pt in pts {
                            builder.bridges().transports().push(pt);
                        }
                    }
                    Err(msg) => {
                        self.record_boot_error(&msg, false);
                        return Err(msg);
                    }
                }
            }

            let config = match builder.build() {
                Ok(c) => c,
                Err(err) => {
                    let msg = format!("Ошибка конфигурации встроенного Tor (Arti): {err}");
                    self.record_boot_error(&msg, false);
                    return Err(msg);
                }
            };

            let timeout_secs = if has_bridges { 45 } else { 35 };
            if self.generation.load(Ordering::SeqCst) != my_gen {
                self.record_boot_error("Подключение к сети Tor отменено.", false);
                return Err("Подключение к сети Tor отменено.".to_string());
            }
            let boot_res = tokio::select! {
                biased;
                _ = self.cancel_notify.notified() => {
                    self.record_boot_error("Подключение к сети Tor отменено.", false);
                    return Err("Подключение к сети Tor отменено.".to_string());
                }
                res = tokio::time::timeout(
                    Duration::from_secs(timeout_secs),
                    TorClient::create_bootstrapped(config),
                ) => res,
            };

            if self.generation.load(Ordering::SeqCst) != my_gen {
                self.record_boot_error("Подключение к сети Tor отменено.", false);
                return Err("Подключение к сети Tor отменено.".to_string());
            }

            let tor_client = match boot_res {
                Ok(Ok(client)) => Arc::new(client),
                Ok(Err(err)) => {
                    let msg = format!(
                        "Tor недоступен: {err}. При блокировке Tor в сети добавьте мосты (WebTunnel/obfs4 + модуль lyrebird) в настройках."
                    );
                    self.record_boot_error(&msg, true);
                    return Err(msg);
                }
                Err(_) => {
                    let msg = format!(
                        "Таймаут подключения к Tor ({timeout_secs} с). Провайдер может блокировать прямые узлы Tor — добавьте мосты или отключите Tor."
                    );
                    self.record_boot_error(&msg, true);
                    return Err(msg);
                }
            };

            let listener = match TcpListener::bind(("127.0.0.1", port)).await {
                Ok(l) => l,
                Err(err) => {
                    let msg = format!("Не удалось открыть локальный Tor SOCKS5 порт 127.0.0.1:{port}: {err}");
                    self.record_boot_error(&msg, false);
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
                            Duration::from_secs(25),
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
                guard.cooldown_until = None;
                guard.server_abort = Some(server_task.abort_handle());
            }

            Ok(socks_url)
        }
    }

    #[cfg(feature = "embedded-tor")]
    fn record_boot_error(&self, msg: &str, with_cooldown: bool) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.bootstrapping = false;
        guard.running = false;
        guard.last_error = msg.to_string();
        if with_cooldown {
            guard.cooldown_until = Some(Instant::now() + Duration::from_secs(BG_FAIL_COOLDOWN_SECS));
        }
    }

    #[cfg(feature = "embedded-tor")]
    fn stop_running_server(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(h) = guard.server_abort.take() {
            h.abort();
        }
        guard.running = false;
    }

    pub fn shutdown(&self) {
        self.cancel_bootstrap();
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(feature = "embedded-tor")]
        if let Some(h) = guard.server_abort.take() {
            h.abort();
        }
        guard.running = false;
        guard.bootstrapping = false;
    }
}
