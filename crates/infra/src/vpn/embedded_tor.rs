//! Embedded On-Demand Tor client (`arti-client`, `feature = "embedded-tor"`).
//! Stores state/cache in `UserData/tor/`, supports optional user bridges (`obfs4`/`Snowflake`/`WebTunnel`),
//! tracks bootstrap progress (0-100%), auto-sleeps on idle, supports circuit rotation, and enforces cooldown.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use torrserver_core::TorSettings;

use super::tor_diag::format_tor_status_note;
pub use super::tor_diag::TorRuntimeStatus;
use super::tor_pt_installer::is_lyrebird_installed;
use super::traffic::VpnTrafficCounter;

#[cfg(feature = "embedded-tor")]
use super::embedded_tor_pt::build_pt_configs;
#[cfg(feature = "embedded-tor")]
use super::tor_diag::{bootstrap_stage_for_elapsed, classify_tor_error};
#[cfg(feature = "embedded-tor")]
use arti_client::config::{BridgeConfigBuilder, TorClientConfigBuilder};
#[cfg(feature = "embedded-tor")]
use arti_client::TorClient;
#[cfg(feature = "embedded-tor")]
use tokio::net::TcpListener;

pub(crate) const BG_FAIL_COOLDOWN_SECS: u64 = 90;

pub struct EmbeddedTorBackend {
    tor_dir: PathBuf,
    #[allow(dead_code)]
    traffic: Arc<VpnTrafficCounter>,
    state: Arc<Mutex<TorInner>>,
    generation: Arc<AtomicU64>,
    boot_lock: Arc<tokio::sync::Mutex<()>>,
    cancel_notify: Arc<tokio::sync::Notify>,
}

pub(crate) struct TorInner {
    pub(crate) running: bool,
    pub(crate) bootstrapping: bool,
    pub(crate) bootstrap_pct: u8,
    pub(crate) bootstrap_stage: String,
    pub(crate) socks_port: u16,
    #[allow(dead_code)]
    pub(crate) bridges_fingerprint: String,
    pub(crate) last_error: String,
    pub(crate) cooldown_until: Option<Instant>,
    pub(crate) last_activity: Option<Instant>,
    pub(crate) circuit_epoch: u64,
    #[cfg(feature = "embedded-tor")]
    pub(crate) server_abort: Option<tokio::task::AbortHandle>,
    #[cfg(not(feature = "embedded-tor"))]
    pub(crate) ext_proc: Option<super::external_tor::ExternalTorProcess>,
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
                bootstrap_pct: 0,
                bootstrap_stage: String::new(),
                socks_port: port,
                bridges_fingerprint: String::new(),
                last_error: String::new(),
                cooldown_until: None,
                last_activity: None,
                circuit_epoch: 0,
                #[cfg(feature = "embedded-tor")]
                server_abort: None,
                #[cfg(not(feature = "embedded-tor"))]
                ext_proc: None,
            })),
            generation: Arc::new(AtomicU64::new(0)),
            boot_lock: Arc::new(tokio::sync::Mutex::new(())),
            cancel_notify: Arc::new(tokio::sync::Notify::new()),
        }
    }

    pub fn is_compiled_in() -> bool {
        #[cfg(feature = "embedded-tor")]
        {
            true
        }
        #[cfg(not(feature = "embedded-tor"))]
        {
            super::external_tor::find_tor_binary(std::path::Path::new("")).is_some()
        }
    }

    pub fn tor_dir(&self) -> PathBuf {
        self.tor_dir.clone()
    }

    /// Marks Tor as recently active to postpone idle auto-sleep.
    pub fn touch_activity(&self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.last_activity = Some(Instant::now());
        }
    }

    /// Shuts down Tor gracefully if idle longer than `idle_minutes` (returns `true` if put to sleep).
    pub fn sleep_if_idle(&self, idle_minutes: u32) -> bool {
        if idle_minutes == 0 {
            return false;
        }
        let should_sleep = self
            .state
            .lock()
            .ok()
            .map(|g| {
                g.running
                    && !g.bootstrapping
                    && g.last_activity
                        .map(|t| t.elapsed() >= Duration::from_secs(idle_minutes as u64 * 60))
                        .unwrap_or(false)
            })
            .unwrap_or(false);
        if should_sleep {
            self.shutdown();
            if let Ok(mut g) = self.state.lock() {
                g.bootstrap_stage = format!("Уснул по простою ({idle_minutes} мин)");
                g.bootstrap_pct = 0;
            }
            return true;
        }
        false
    }

    pub fn status(&self, cfg: &TorSettings) -> TorRuntimeStatus {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let bridges_count = cfg.bridge_lines().len();
        let pt_installed = is_lyrebird_installed(&self.tor_dir);
        let socks5h_url = format!("socks5h://127.0.0.1:{}", cfg.effective_port());
        let idle_secs = guard
            .last_activity
            .map(|t| t.elapsed().as_secs())
            .unwrap_or(0);
        #[cfg(feature = "embedded-tor")]
        let available = true;
        #[cfg(not(feature = "embedded-tor"))]
        let available = super::external_tor::find_tor_binary(&self.tor_dir).is_some();

        let status_note = format_tor_status_note(
            available,
            cfg,
            guard.bootstrapping,
            guard.bootstrap_pct,
            &guard.bootstrap_stage,
            &guard.last_error,
            guard.running,
            guard.socks_port,
            guard.circuit_epoch,
            bridges_count,
        );

        TorRuntimeStatus {
            compiled_in: available,
            enabled: cfg.enabled,
            running: guard.running,
            bootstrapping: guard.bootstrapping,
            bootstrap_pct: if guard.running { 100 } else { guard.bootstrap_pct },
            bootstrap_stage: guard.bootstrap_stage.clone(),
            pt_installed,
            circuit_epoch: guard.circuit_epoch,
            idle_secs,
            socks5h_url,
            bridges_count,
            status_note,
        }
    }

    pub fn cancel_bootstrap(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if guard.bootstrapping {
                guard.bootstrapping = false;
                guard.bootstrap_pct = 0;
                guard.bootstrap_stage.clear();
                guard.last_error = "Подключение к Tor отменено.".to_string();
            }
        }
        self.cancel_notify.notify_waiters();
    }

    pub fn clear_cooldown(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.cooldown_until = None;
        if !guard.bootstrapping {
            guard.last_error.clear();
        }
    }

    /// Background On-Demand startup used by automatic search/Wave failover (honors 90s cooldown).
    pub async fn ensure_started(&self, cfg: &TorSettings) -> Result<String, String> {
        self.ensure_started_inner(cfg, true, false).await
    }

    /// Interactive startup triggered explicitly by the user or Built-in Browser.
    pub async fn ensure_started_interactive(&self, cfg: &TorSettings) -> Result<String, String> {
        self.clear_cooldown();
        if self.state.lock().map(|g| g.bootstrapping).unwrap_or(false) {
            self.cancel_bootstrap();
        }
        self.ensure_started_inner(cfg, false, false).await
    }

    /// Forces a brand-new Tor circuit and fresh exit IP by rebuilding the Tor client session.
    pub async fn rotate_circuit(&self, cfg: &TorSettings) -> Result<String, String> {
        self.clear_cooldown();
        if self.state.lock().map(|g| g.bootstrapping).unwrap_or(false) {
            self.cancel_bootstrap();
        }
        self.ensure_started_inner(cfg, false, true).await
    }

    async fn ensure_started_inner(
        &self,
        cfg: &TorSettings,
        honor_cooldown: bool,
        force_rebuild: bool,
    ) -> Result<String, String> {
        if !cfg.enabled {
            return Err("Встроенный Tor отключён в настройках.".to_string());
        }

        #[cfg(not(feature = "embedded-tor"))]
        {
            return super::external_tor::ensure_external_tor_started(
                &self.tor_dir,
                cfg,
                &self.state,
                &self.generation,
                &self.boot_lock,
                &self.cancel_notify,
                honor_cooldown,
                force_rebuild,
            )
            .await;
        }

        #[cfg(feature = "embedded-tor")]
        {
            if honor_cooldown {
                let g = self.state.lock().unwrap_or_else(|e| e.into_inner());
                if g.cooldown_until.map(|u| Instant::now() < u).unwrap_or(false) {
                    let msg = if g.last_error.is_empty() { "Tor временно недоступен (пауза перед повтором).".to_string() } else { g.last_error.clone() };
                    return Err(msg);
                }
            }
            let _boot_guard = self.boot_lock.lock().await;
            let port = cfg.effective_port();
            let bridges_fp = cfg.bridges_text.trim().to_string();
            let socks_url = format!("socks5h://127.0.0.1:{port}");
            {
                let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
                if !force_rebuild && g.running && g.socks_port == port && g.bridges_fingerprint == bridges_fp {
                    g.last_activity = Some(Instant::now());
                    return Ok(socks_url);
                }
                if honor_cooldown && g.cooldown_until.map(|u| Instant::now() < u).unwrap_or(false) {
                    return Err(g.last_error.clone());
                }
            }

            self.stop_running_server();
            let my_gen = self.generation.load(Ordering::SeqCst);
            {
                let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                guard.bootstrapping = true;
                guard.bootstrap_pct = 5;
                guard.bootstrap_stage = if force_rebuild {
                    "Смена цепочки Tor (новый выходной IP)...".to_string()
                } else {
                    "Инициализация кэша UserData/tor/...".to_string()
                };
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

            let timeout_secs = if has_bridges { 50 } else { 38 };
            if self.generation.load(Ordering::SeqCst) != my_gen {
                self.record_boot_error("Подключение к сети Tor отменено.", false);
                return Err("Подключение к сети Tor отменено.".to_string());
            }

            // Phased progress ticker runs concurrently with `create_bootstrapped`.
            let state_prog = Arc::clone(&self.state);
            let gen_prog = Arc::clone(&self.generation);
            let prog_task = tokio::spawn(async move {
                let started = Instant::now();
                loop {
                    tokio::time::sleep(Duration::from_millis(800)).await;
                    if gen_prog.load(Ordering::SeqCst) != my_gen {
                        break;
                    }
                    let (pct, stage) =
                        bootstrap_stage_for_elapsed(started.elapsed().as_secs(), has_bridges);
                    let mut g = state_prog.lock().unwrap_or_else(|e| e.into_inner());
                    if !g.bootstrapping {
                        break;
                    }
                    g.bootstrap_pct = pct;
                    g.bootstrap_stage = stage.to_string();
                }
            });

            let boot_res = tokio::select! {
                biased;
                _ = self.cancel_notify.notified() => {
                    prog_task.abort();
                    self.record_boot_error("Подключение к сети Tor отменено.", false);
                    return Err("Подключение к сети Tor отменено.".to_string());
                }
                res = tokio::time::timeout(
                    Duration::from_secs(timeout_secs),
                    TorClient::create_bootstrapped(config),
                ) => res,
            };
            prog_task.abort();

            if self.generation.load(Ordering::SeqCst) != my_gen {
                self.record_boot_error("Подключение к сети Tor отменено.", false);
                return Err("Подключение к сети Tor отменено.".to_string());
            }

            let tor_client = match boot_res {
                Ok(Ok(client)) => Arc::new(client),
                Ok(Err(err)) => {
                    let msg = classify_tor_error(&err.to_string(), has_bridges, timeout_secs);
                    self.record_boot_error(&msg, true);
                    return Err(msg);
                }
                Err(_) => {
                    let msg = classify_tor_error("timeout", has_bridges, timeout_secs);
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
            let state_srv = Arc::clone(&self.state);
            let server_task = tokio::spawn(async move {
                while let Ok((mut stream, _)) = listener.accept().await {
                    if let Ok(mut g) = state_srv.lock() {
                        g.last_activity = Some(Instant::now());
                    }
                    let client = Arc::clone(&tor_client);
                    let cnt = Arc::clone(&traffic_srv);
                    let conn_state = Arc::clone(&state_srv);
                    tokio::spawn(async move {
                        use super::socks5::{accept_socks5_connect, send_socks5_reply};
                        let Ok(target) = accept_socks5_connect(&mut stream).await else {
                            return;
                        };
                        let (host, port) = target.host_and_port();
                        let is_onion = host.to_ascii_lowercase().ends_with(".onion");
                        let timeout_dur = Duration::from_secs(if is_onion { 60 } else { 25 });
                        let attempts = if is_onion { 2 } else { 1 };
                        let mut connected = None;
                        let mut last_err = String::new();
                        for i in 0..attempts {
                            match tokio::time::timeout(timeout_dur, client.connect((host.as_str(), port))).await {
                                Ok(Ok(s)) => { connected = Some(s); break; }
                                Ok(Err(e)) => last_err = format!("{e}"),
                                Err(_) => last_err = format!("timeout {}s", timeout_dur.as_secs()),
                            }
                            if i + 1 < attempts { tokio::time::sleep(Duration::from_millis(1500)).await; }
                        }
                        let Some(tor_stream) = connected else {
                            let note = format!("Tor SOCKS5 connect {host}:{port} -> {last_err}");
                            eprintln!("[embedded-tor] {note}");
                            if let Ok(mut g) = conn_state.lock() { g.last_error = note; }
                            let _ = send_socks5_reply(&mut stream, 0x04).await;
                            return;
                        };
                        if send_socks5_reply(&mut stream, 0x00).await.is_ok() {
                            super::traffic::copy_bidirectional_counted(stream, tor_stream, cnt).await;
                        }
                    });
                }
            });

            {
                let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                guard.running = true;
                guard.bootstrapping = false;
                guard.bootstrap_pct = 100;
                guard.bootstrap_stage = "Готово (100%)".to_string();
                guard.socks_port = port;
                guard.bridges_fingerprint = bridges_fp;
                guard.last_error.clear();
                guard.cooldown_until = None;
                guard.last_activity = Some(Instant::now());
                guard.circuit_epoch = guard.circuit_epoch.saturating_add(1);
                guard.server_abort = Some(server_task.abort_handle());
            }

            Ok(socks_url)
        }
    }

    #[cfg(feature = "embedded-tor")]
    fn record_boot_error(&self, msg: &str, with_cooldown: bool) {
        let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        g.bootstrapping = false; g.running = false; g.bootstrap_pct = 0; g.bootstrap_stage.clear();
        g.last_error = msg.to_string();
        if with_cooldown { g.cooldown_until = Some(Instant::now() + Duration::from_secs(BG_FAIL_COOLDOWN_SECS)); }
    }

    #[cfg(feature = "embedded-tor")]
    fn stop_running_server(&self) {
        let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(h) = g.server_abort.take() { h.abort(); }
        g.running = false;
    }

    pub fn shutdown(&self) {
        self.cancel_bootstrap();
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(feature = "embedded-tor")]
        if let Some(h) = guard.server_abort.take() {
            h.abort();
        }
        #[cfg(not(feature = "embedded-tor"))]
        if let Some(mut proc_h) = guard.ext_proc.take() {
            proc_h.stop();
        }
        guard.running = false;
        guard.bootstrapping = false;
        guard.bootstrap_pct = 0;
        guard.bootstrap_stage.clear();
        guard.last_activity = None;
    }
}
