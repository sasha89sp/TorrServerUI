//! Unified hybrid censorship-bypass layer (`VpnBackend`):
//! 1. `ExternalAwgBackend` (Go `awg-proxy`/`wireproxy`, default on desktop, full AWG 2.0/3.0+)
//! 2. `EmbeddedRustAwgBackend` (pure Rust `boringtun` + AWG 1.0/1.5 + `smoltcp` SOCKS5h)
//! 3. `EmbeddedTorBackend` (On-Demand `arti-client` for `.onion` & tier-2 fallback)
//!
//! Strictly wraps Search, `.torrent`, metadata/posters, built-in browser (`wry`), and Phase-2
//! lightweight `DynamicConfig`/`bootstrap.json` fetches. Never wraps TorrServer or `librqbit`/`aria2c`.

pub mod awg_obfs;
pub mod embedded_awg;
#[cfg(feature = "embedded-awg")]
mod embedded_awg_stack;
pub mod embedded_tor;
mod embedded_tor_pt;
pub mod external_awg;
#[cfg(not(feature = "embedded-tor"))]
pub mod external_tor;
pub mod http_proxy;
pub mod socks5;
pub mod tor_bridges;
mod tor_diag;
pub mod tor_pt_installer;
pub mod traffic;

use chrono::Utc;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use torrserver_core::{
    AmneziaConfigEntry, AmneziaMode, AmneziaSettings, TorSettings, TrackerFailCache,
    VpnBackendKind, VpnTrafficStats,
};

pub use embedded_awg::EmbeddedRustAwgBackend;
pub use embedded_tor::{EmbeddedTorBackend, TorRuntimeStatus};
pub use external_awg::ExternalAwgBackend;
pub use traffic::{VpnTrafficCounter, VpnTrafficSnapshot};

#[derive(Debug, Clone)]
pub enum VpnStartError {
    /// Config contains AWG 2.0/3.0+ keys (`I1`–`I5`, `S3`, `S4`) requiring external Go `awg-proxy`.
    Awg2Unsupported(Vec<String>),
    Message(String),
}

impl VpnStartError {
    pub fn into_message(self) -> String {
        match self {
            Self::Awg2Unsupported(keys) => format!(
                "Конфиг содержит параметры AWG 2.0+ ({}), которые не поддерживаются встроенным движком Rust.",
                keys.join(", ")
            ),
            Self::Message(m) => m,
        }
    }
}

/// Unified interface implemented by `ExternalAwgBackend` and `EmbeddedRustAwgBackend`.
pub trait VpnBackend: Send + Sync {
    fn label(&self) -> &'static str;
    fn kind(&self) -> VpnBackendKind;
    fn is_available(&self) -> bool;
    fn is_running(&self) -> bool;
    fn active_config_id(&self) -> String;
    fn active_config_name(&self) -> String;
    fn socks5h_url(&self) -> String;
    fn start_for_config(
        &self,
        entry: &AmneziaConfigEntry,
        prepared_ini: &str,
        unresolved_host: Option<&str>,
    ) -> Result<String, VpnStartError>;
    fn shutdown(&self);
}

#[derive(Debug, Clone)]
pub struct VpnRuntimeStatus {
    pub running: bool,
    pub error: bool,
    pub proxy_installed: bool,
    pub proxy_path_hint: String,
    pub active_config_id: String,
    pub active_config_name: String,
    pub active_backend_label: String,
    pub socks5h_url: String,
    pub status_note: String,
    pub tor: TorRuntimeStatus,
}

#[derive(Clone)]
pub struct HybridVpnManager {
    external: Arc<ExternalAwgBackend>,
    embedded: Arc<EmbeddedRustAwgBackend>,
    tor: Arc<EmbeddedTorBackend>,
    http_bridge: Arc<http_proxy::LocalHttpToSocksBridge>,
    browser_http_bridge: Arc<http_proxy::LocalHttpToSocksBridge>,
    traffic: Arc<VpnTrafficCounter>,
    state: Arc<Mutex<ManagerState>>,
}

struct ManagerState {
    active_kind: Option<VpnBackendKind>,
    last_error: String,
    fallback_notice: String,
    fail_cache: TrackerFailCache,
}

impl HybridVpnManager {
    pub fn new(
        vpn_dir: PathBuf,
        tor_dir: PathBuf,
        socks_port: u16,
        tor_port: u16,
        rt_handle: tokio::runtime::Handle,
    ) -> Self {
        let traffic = Arc::new(VpnTrafficCounter::new());
        Self {
            external: Arc::new(ExternalAwgBackend::new(
                vpn_dir,
                socks_port,
                rt_handle.clone(),
                Arc::clone(&traffic),
            )),
            embedded: Arc::new(EmbeddedRustAwgBackend::new(
                socks_port,
                rt_handle.clone(),
                Arc::clone(&traffic),
            )),
            tor: Arc::new(EmbeddedTorBackend::new(
                tor_dir,
                tor_port,
                Arc::clone(&traffic),
            )),
            http_bridge: Arc::new(http_proxy::LocalHttpToSocksBridge::new(rt_handle.clone())),
            browser_http_bridge: Arc::new(http_proxy::LocalHttpToSocksBridge::new(rt_handle)),
            traffic,
            state: Arc::new(Mutex::new(ManagerState {
                active_kind: None,
                last_error: String::new(),
                fallback_notice: String::new(),
                fail_cache: TrackerFailCache::default(),
            })),
        }
    }

    pub fn load_persisted_traffic(&self, stats: &VpnTrafficStats) {
        self.traffic.load_persisted(stats);
    }

    pub fn traffic_snapshot(&self) -> VpnTrafficSnapshot {
        self.traffic.snapshot()
    }

    pub fn reset_traffic_stats(&self) -> VpnTrafficStats {
        self.traffic.reset(Utc::now().timestamp())
    }

    pub fn vpn_dir(&self) -> PathBuf {
        self.external.vpn_dir()
    }

    pub fn socks5h_url(&self) -> String {
        self.external.socks5h_url()
    }

    pub fn tor_status(&self, tor_cfg: &TorSettings) -> TorRuntimeStatus {
        self.tor.status(tor_cfg)
    }

    pub async fn ensure_tor_started(&self, tor_cfg: &TorSettings) -> Result<String, String> {
        self.tor.ensure_started(tor_cfg).await
    }

    pub async fn ensure_tor_started_interactive(
        &self,
        tor_cfg: &TorSettings,
    ) -> Result<String, String> {
        self.tor.ensure_started_interactive(tor_cfg).await
    }

    pub fn cancel_tor_bootstrap(&self) {
        self.tor.cancel_bootstrap();
    }

    pub fn clear_tor_cooldown(&self) {
        self.tor.clear_cooldown();
    }

    pub fn tor_dir(&self) -> PathBuf {
        self.tor.tor_dir()
    }

    pub async fn rotate_tor_circuit(&self, tor_cfg: &TorSettings) -> Result<String, String> {
        self.tor.rotate_circuit(tor_cfg).await
    }

    pub fn touch_tor_activity(&self) {
        self.tor.touch_activity();
    }

    pub fn sleep_tor_if_idle(&self, idle_minutes: u32) -> bool {
        self.tor.sleep_if_idle(idle_minutes)
    }

    pub fn shutdown_tor(&self) {
        self.tor.shutdown();
    }

    pub fn start_system_http_bridge(
        &self,
        preferred_port: u16,
        upstream_socks_port: u16,
    ) -> Result<u16, String> {
        self.http_bridge.start(preferred_port, upstream_socks_port)
    }

    pub fn stop_system_http_bridge(&self) {
        self.http_bridge.stop();
    }

    pub fn start_browser_http_bridge(&self, upstream_socks_port: u16) -> Result<u16, String> {
        self.browser_http_bridge.start(0, upstream_socks_port)
    }

    pub fn stop_browser_http_bridge(&self) {
        self.browser_http_bridge.stop();
    }

    pub fn system_http_bridge_port(&self) -> Option<u16> {
        self.http_bridge.port()
    }

    pub fn status(&self, cfg: &AmneziaSettings) -> VpnRuntimeStatus {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let found_bin = self.external.installed_binary_path();
        let proxy_installed = found_bin.is_some();
        let proxy_path_hint = found_bin
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| self.external.vpn_dir().display().to_string());

        let ext_running = self.external.is_running();
        let emb_running = self.embedded.is_running();
        let running = ext_running || emb_running;

        let (active_config_id, active_config_name, active_backend_label) = if emb_running {
            (
                self.embedded.active_config_id(),
                self.embedded.active_config_name(),
                self.embedded.label().to_string(),
            )
        } else if ext_running {
            (
                self.external.active_config_id(),
                self.external.active_config_name(),
                self.external.label().to_string(),
            )
        } else {
            let label = match cfg.backend {
                VpnBackendKind::External => self.external.label().to_string(),
                VpnBackendKind::EmbeddedRust => self.embedded.label().to_string(),
                VpnBackendKind::Auto => {
                    if proxy_installed {
                        self.external.label().to_string()
                    } else {
                        self.embedded.label().to_string()
                    }
                }
            };
            (String::new(), String::new(), label)
        };

        let tor_status = self.tor.status(&cfg.tor);
        let socks = self.socks5h_url();
        let error = !guard.last_error.is_empty();

        let status_note = if !guard.last_error.is_empty() {
            guard.last_error.clone()
        } else if !guard.fallback_notice.is_empty() {
            guard.fallback_notice.clone()
        } else if cfg.mode == AmneziaMode::Off {
            "AmneziaWG выключен (поиск напрямую)".to_string()
        } else if cfg.backend == VpnBackendKind::External && !proxy_installed && !running {
            "Внешний awg-proxy не установлен — установите его или выберите «Встроенный (Rust)»."
                .to_string()
        } else if running && !active_config_name.is_empty() {
            format!(
                "{active_backend_label} • {socks} • {active_config_name}"
            )
        } else if cfg.configs_meta.is_empty() {
            if cfg.tor.enabled && EmbeddedTorBackend::is_compiled_in() {
                "Нет конфигов AWG (в режиме Авто сработает резервный встроенный Tor)".to_string()
            } else {
                "Нет конфигов AmneziaWG (импортируйте .conf или vpn://)".to_string()
            }
        } else {
            format!(
                "Готов ({active_backend_label}, {} конф.) • {socks}",
                cfg.configs_meta.len()
            )
        };

        VpnRuntimeStatus {
            running,
            error,
            proxy_installed,
            proxy_path_hint,
            active_config_id,
            active_config_name,
            active_backend_label,
            socks5h_url: socks,
            status_note,
            tor: tor_status,
        }
    }

    pub fn should_skip_direct(&self, host: &str) -> bool {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let now = Utc::now().timestamp();
        guard.fail_cache.prune_expired(now);
        guard.fail_cache.should_skip_direct(host, now)
    }

    pub fn mark_direct_failed(&self, host: &str) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.fail_cache.mark_direct_failed(host, Utc::now().timestamp());
    }

    pub fn set_error(&self, msg: impl Into<String>) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.last_error = msg.into();
    }

    pub fn clear_error(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.last_error.clear();
    }

    pub fn clear_fail_cache(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.fail_cache = TrackerFailCache::default();
        guard.last_error.clear();
        guard.fallback_notice.clear();
    }

    pub fn take_fallback_notice(&self) -> Option<String> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if guard.fallback_notice.is_empty() {
            None
        } else {
            Some(std::mem::take(&mut guard.fallback_notice))
        }
    }

    /// Starts or switches the AmneziaWG proxy using the selected `VpnBackendKind`.
    /// Automatically falls back to `ExternalAwgBackend` when an AWG 2.0+ config (`I1`–`I5`, `S3`/`S4`)
    /// is given to `EmbeddedRustAwgBackend`.
    pub fn ensure_started_for_config_with_backend(
        &self,
        entry: &AmneziaConfigEntry,
        preferred_backend: VpnBackendKind,
    ) -> Result<String, String> {
        let (prepared_ini, unresolved_host) = match crate::prepare_wireproxy_ini(&entry.raw_config) {
            Ok(pair) => pair,
            Err(err) => {
                self.set_error(&err);
                return Err(err);
            }
        };

        let chosen = match preferred_backend {
            VpnBackendKind::External => VpnBackendKind::External,
            VpnBackendKind::EmbeddedRust => VpnBackendKind::EmbeddedRust,
            VpnBackendKind::Auto => {
                if self.external.is_available() {
                    VpnBackendKind::External
                } else if self.embedded.is_available() {
                    VpnBackendKind::EmbeddedRust
                } else {
                    VpnBackendKind::External
                }
            }
        };

        match chosen {
            VpnBackendKind::EmbeddedRust => {
                self.external.shutdown();
                match self.embedded.start_for_config(
                    entry,
                    &prepared_ini,
                    unresolved_host.as_deref(),
                ) {
                    Ok(url) => {
                        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.active_kind = Some(VpnBackendKind::EmbeddedRust);
                        guard.last_error.clear();
                        guard.fallback_notice.clear();
                        Ok(url)
                    }
                    Err(VpnStartError::Awg2Unsupported(keys)) => {
                        let keys_str = keys.join(", ");
                        if self.external.is_available() {
                            let notice = format!(
                                "Конфиг «{}» использует AWG 2.0+ ({keys_str}) — автоматический переход на внешний awg-proxy.",
                                entry.name
                            );
                            match self.external.start_for_config(
                                entry,
                                &prepared_ini,
                                unresolved_host.as_deref(),
                            ) {
                                Ok(url) => {
                                    let mut guard =
                                        self.state.lock().unwrap_or_else(|e| e.into_inner());
                                    guard.active_kind = Some(VpnBackendKind::External);
                                    guard.last_error.clear();
                                    guard.fallback_notice = notice;
                                    Ok(url)
                                }
                                Err(ext_err) => {
                                    let msg = ext_err.into_message();
                                    self.set_error(&msg);
                                    Err(msg)
                                }
                            }
                        } else {
                            let msg = format!(
                                "Конфиг «{}» содержит параметры AWG 2.0+ ({keys_str}), не поддерживаемые встроенным движком Rust. Установите внешний awg-proxy или используйте конфиг AWG 1.5.",
                                entry.name
                            );
                            self.set_error(&msg);
                            Err(msg)
                        }
                    }
                    Err(err) => {
                        let msg = err.into_message();
                        self.set_error(&msg);
                        Err(msg)
                    }
                }
            }
            VpnBackendKind::External | VpnBackendKind::Auto => {
                self.embedded.shutdown();
                match self.external.start_for_config(
                    entry,
                    &prepared_ini,
                    unresolved_host.as_deref(),
                ) {
                    Ok(url) => {
                        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.active_kind = Some(VpnBackendKind::External);
                        guard.last_error.clear();
                        guard.fallback_notice.clear();
                        Ok(url)
                    }
                    Err(err) => {
                        let msg = err.into_message();
                        self.set_error(&msg);
                        Err(msg)
                    }
                }
            }
        }
    }

    pub fn ensure_started_for_config(&self, entry: &AmneziaConfigEntry) -> Result<String, String> {
        self.ensure_started_for_config_with_backend(entry, VpnBackendKind::default())
    }

    /// Returns the `socks5h://` URL to pass to the Built-in Browser (`--proxy-server`) when active.
    pub fn browser_proxy_url(
        &self,
        cfg: &AmneziaSettings,
        configs: &[AmneziaConfigEntry],
    ) -> Option<String> {
        if cfg.mode == AmneziaMode::Off {
            return None;
        }
        let chosen = crate::vpn_proxy::select_ordered_configs(cfg, configs)
            .into_iter()
            .next()?;
        self.ensure_started_for_config_with_backend(&chosen, cfg.backend)
            .ok()
    }

    /// Guaranteed clean shutdown of ALL proxy engines (`ExternalAwg`, `EmbeddedRustAwg`, `EmbeddedTor`, HTTP bridge).
    pub fn shutdown(&self) {
        self.http_bridge.stop();
        self.browser_http_bridge.stop();
        self.external.shutdown();
        self.embedded.shutdown();
        self.tor.shutdown();
        if let Ok(mut guard) = self.state.lock() {
            guard.active_kind = None;
        }
    }
}

pub use crate::vpn_proxy::fetch_text_via_vpn_fallback;
