use chrono::Utc;
use reqwest::Client;
use std::fs;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use torrserver_core::{AmneziaConfigEntry, AmneziaMode, AmneziaSettings, TrackerFailCache};

/// Local unprivileged AmneziaWG SOCKS5h proxy controller (no UAC, no system TUN).
/// Strictly used for Search (RuTor, RuTracker, JacRed), `.torrent` downloads, metadata/posters,
/// and the optional Built-in Browser (`--proxy-server`). Never wraps TorrServer streaming or aria2c.
#[derive(Clone)]
pub struct AmneziaProxyManager {
    inner: Arc<Mutex<ProxyInner>>,
}

struct ProxyInner {
    vpn_dir: PathBuf,
    socks_port: u16,
    active_config_id: Option<String>,
    active_config_name: String,
    last_error: String,
    child: Option<Child>,
    fail_cache: TrackerFailCache,
}

#[derive(Debug, Clone)]
pub struct VpnRuntimeStatus {
    pub running: bool,
    pub error: bool,
    pub proxy_installed: bool,
    pub proxy_path_hint: String,
    pub active_config_id: String,
    pub active_config_name: String,
    pub socks5h_url: String,
    pub status_note: String,
}

impl AmneziaProxyManager {
    pub fn new(vpn_dir: PathBuf, socks_port: u16) -> Self {
        let port = if socks_port < 1024 { 10808 } else { socks_port };
        Self {
            inner: Arc::new(Mutex::new(ProxyInner {
                vpn_dir,
                socks_port: port,
                active_config_id: None,
                active_config_name: String::new(),
                last_error: String::new(),
                child: None,
                fail_cache: TrackerFailCache::default(),
            })),
        }
    }

    pub fn vpn_dir(&self) -> PathBuf {
        self.inner
            .lock()
            .map(|g| g.vpn_dir.clone())
            .unwrap_or_default()
    }

    pub fn socks5h_url(&self) -> String {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        format!("socks5h://127.0.0.1:{}", guard.socks_port)
    }

    pub fn status(&self, cfg: &AmneziaSettings) -> VpnRuntimeStatus {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let found_bin = find_local_proxy_binary(&guard.vpn_dir);
        let proxy_installed = found_bin.is_some();
        let proxy_path_hint = found_bin
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| guard.vpn_dir.display().to_string());
        let running = Self::is_child_alive(&mut guard) || is_loopback_port_open(guard.socks_port);
        let socks = format!("socks5h://127.0.0.1:{}", guard.socks_port);
        let error = !guard.last_error.is_empty();
        let status_note = if !guard.last_error.is_empty() {
            guard.last_error.clone()
        } else if cfg.mode == AmneziaMode::Off {
            "AmneziaWG выключен (поиск напрямую)".to_string()
        } else if !proxy_installed && !running {
            "Прокси-модуль awg-proxy не установлен — нажмите «Установить прокси».".to_string()
        } else if running && !guard.active_config_name.is_empty() {
            format!("SOCKS5h 127.0.0.1:{} • {}", guard.socks_port, guard.active_config_name)
        } else if cfg.configs_meta.is_empty() {
            "Нет конфигов AmneziaWG (импортируйте .conf или vpn://)".to_string()
        } else {
            format!(
                "Готов ({} конф.) • SOCKS5h 127.0.0.1:{}",
                cfg.configs_meta.len(),
                guard.socks_port
            )
        };
        VpnRuntimeStatus {
            running,
            error,
            proxy_installed,
            proxy_path_hint,
            active_config_id: guard.active_config_id.clone().unwrap_or_default(),
            active_config_name: guard.active_config_name.clone(),
            socks5h_url: socks,
            status_note,
        }
    }

    pub fn should_skip_direct(&self, host: &str) -> bool {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let now = Utc::now().timestamp();
        guard.fail_cache.prune_expired(now);
        guard.fail_cache.should_skip_direct(host, now)
    }

    pub fn mark_direct_failed(&self, host: &str) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.fail_cache.mark_direct_failed(host, Utc::now().timestamp());
    }

    pub fn set_error(&self, msg: impl Into<String>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.last_error = msg.into();
    }

    pub fn clear_error(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.last_error.clear();
    }

    /// Starts or switches the local unprivileged SOCKS5h proxy process using `entry`.
    /// Looks for `awg-proxy(.exe)` or `wireproxy(.exe)` inside `vpn_dir`.
    pub fn ensure_started_for_config(&self, entry: &AmneziaConfigEntry) -> Result<String, String> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let socks_url = format!("socks5h://127.0.0.1:{}", guard.socks_port);

        if guard.active_config_id.as_deref() == Some(&entry.id)
            && (Self::is_child_alive(&mut guard) || is_loopback_port_open(guard.socks_port))
        {
            guard.last_error.clear();
            return Ok(socks_url);
        }

        Self::stop_child_locked(&mut guard);
        let _ = fs::create_dir_all(&guard.vpn_dir);
        let conf_path = guard.vpn_dir.join("active_awg.conf");
        let (prepared_ini, unresolved_host) =
            match crate::vpn_helpers::prepare_wireproxy_ini(&entry.raw_config) {
                Ok(pair) => pair,
                Err(err) => {
                    guard.last_error = err.clone();
                    return Err(err);
                }
            };
        let is_warp = crate::vpn_helpers::is_cloudflare_warp_config(&prepared_ini, &entry.name);
        let proxy_conf = build_wireproxy_config(&entry.name, &prepared_ini, guard.socks_port);
        fs::write(&conf_path, proxy_conf)
            .map_err(|e| format!("Не удалось записать конфиг прокси: {e}"))?;

        if let Some(bin) = find_local_proxy_binary(&guard.vpn_dir) {
            let log_path = guard.vpn_dir.join("awg-proxy.log");
            let (out_stdio, err_stdio) = open_proxy_log_stdio(&log_path);
            let mut cmd = Command::new(&bin);
            cmd.args(["-c", &conf_path.to_string_lossy()])
                .stdin(Stdio::null())
                .stdout(out_stdio)
                .stderr(err_stdio);
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                cmd.creation_flags(CREATE_NO_WINDOW);
            }
            match cmd.spawn() {
                Ok(mut child) => {
                    let socks_port = guard.socks_port;
                    for _ in 0..15 {
                        if is_loopback_port_open(socks_port) {
                            break;
                        }
                        if let Ok(Some(status)) = child.try_wait() {
                            let msg = format_proxy_exit_error(
                                &log_path,
                                status.code(),
                                unresolved_host.as_deref(),
                                is_warp,
                            );
                            guard.last_error = msg.clone();
                            return Err(msg);
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    if let Ok(Some(status)) = child.try_wait() {
                        let msg = format_proxy_exit_error(
                            &log_path,
                            status.code(),
                            unresolved_host.as_deref(),
                            is_warp,
                        );
                        guard.last_error = msg.clone();
                        return Err(msg);
                    }
                    guard.child = Some(child);
                    guard.active_config_id = Some(entry.id.clone());
                    guard.active_config_name = entry.name.clone();
                    guard.last_error.clear();
                    return Ok(socks_url);
                }
                Err(err) => {
                    let msg = format!(
                        "Не удалось запустить AmneziaWG прокси ({}): {err}",
                        bin.display()
                    );
                    guard.last_error = msg.clone();
                    return Err(msg);
                }
            }
        }

        // If an external local SOCKS5 proxy is already listening on the configured loopback port,
        // attach to it cleanly.
        if is_loopback_port_open(guard.socks_port) {
            guard.active_config_id = Some(entry.id.clone());
            guard.active_config_name = entry.name.clone();
            guard.last_error.clear();
            return Ok(socks_url);
        }

        let msg = format!(
            "Конфиг «{}» сохранён, но бинарник awg-proxy/wireproxy не найден в {} (порт 127.0.0.1:{}).",
            entry.name,
            guard.vpn_dir.display(),
            guard.socks_port
        );
        guard.last_error = msg.clone();
        Err(msg)
    }

    /// Returns the `socks5h://` URL to pass to the Built-in Browser (`--proxy-server`) when active.
    pub fn browser_proxy_url(&self, cfg: &AmneziaSettings, configs: &[AmneziaConfigEntry]) -> Option<String> {
        if cfg.mode == AmneziaMode::Off {
            return None;
        }
        let chosen = select_ordered_configs(cfg, configs).into_iter().next()?;
        self.ensure_started_for_config(&chosen).ok()
    }

    /// Stops the local proxy process cleanly and removes transient config files.
    pub fn shutdown(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::stop_child_locked(&mut guard);
        let conf_path = guard.vpn_dir.join("active_awg.conf");
        let _ = fs::remove_file(conf_path);
        guard.active_config_id = None;
    }

    fn is_child_alive(inner: &mut ProxyInner) -> bool {
        if let Some(ref mut child) = inner.child {
            match child.try_wait() {
                Ok(None) => return true,
                _ => {
                    inner.child = None;
                    return false;
                }
            }
        }
        false
    }

    fn stop_child_locked(inner: &mut ProxyInner) {
        if let Some(mut child) = inner.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Orders configs so the user's preferred config comes first, followed by priority #1 -> #2 -> #3.
pub fn select_ordered_configs(
    cfg: &AmneziaSettings,
    configs: &[AmneziaConfigEntry],
) -> Vec<AmneziaConfigEntry> {
    let mut ordered = configs.to_vec();
    ordered.sort_by_key(|c| {
        let preferred = if !cfg.active_config_id.is_empty() && c.id == cfg.active_config_id {
            0u8
        } else {
            1u8
        };
        (preferred, c.priority)
    });
    ordered
}

/// Builds a `reqwest::Client` that strictly enforces `socks5h://` (DNS over VPN) when a proxy is given.
pub fn build_search_http_client(
    proxy_url: Option<&str>,
    connect_secs: u64,
    total_secs: u64,
) -> Result<Client, String> {
    let mut builder = Client::builder()
        .connect_timeout(Duration::from_secs(connect_secs))
        .timeout(Duration::from_secs(total_secs))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) TorrServerUI/1.1");

    if let Some(raw) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        let normalized = if let Some(rest) = raw.strip_prefix("socks5://") {
            format!("socks5h://{rest}")
        } else {
            raw.to_string()
        };
        let proxy = reqwest::Proxy::all(&normalized)
            .map_err(|e| format!("Invalid proxy URL ({normalized}): {e}"))?;
        builder = builder.proxy(proxy);
    }

    builder
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))
}

/// Verifies real end-to-end traffic through the local `socks5h://` AmneziaWG tunnel using
/// Cloudflare's lightweight `/cdn-cgi/trace` endpoint (returns tunnel IP/country/WARP status).
pub async fn probe_vpn_tunnel(socks5h_url: &str) -> Result<String, String> {
    let client = build_search_http_client(Some(socks5h_url), 5, 7)?;
    let resp = client
        .get("https://1.1.1.1/cdn-cgi/trace")
        .send()
        .await
        .map_err(|e| format!("Туннель не отвечает через {socks5h_url}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Проверка туннеля вернула HTTP {}",
            resp.status().as_u16()
        ));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| format!("Ошибка чтения ответа туннеля: {e}"))?;
    let mut ip = "";
    let mut loc = "";
    let mut warp = "";
    for line in body.lines() {
        if let Some(v) = line.strip_prefix("ip=") {
            ip = v.trim();
        } else if let Some(v) = line.strip_prefix("loc=") {
            loc = v.trim();
        } else if let Some(v) = line.strip_prefix("warp=") {
            warp = v.trim();
        }
    }
    let mut parts = Vec::new();
    if !ip.is_empty() {
        parts.push(ip.to_string());
    }
    if !loc.is_empty() {
        parts.push(loc.to_string());
    }
    if warp == "on" || warp == "plus" {
        parts.push(format!("WARP {warp}"));
    }
    if parts.is_empty() {
        Ok("HTTP 200 OK".to_string())
    } else {
        Ok(parts.join(" • "))
    }
}

fn find_local_proxy_binary(vpn_dir: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let names = ["awg-proxy.exe", "wireproxy.exe", "amneziawg-proxy.exe"];
    #[cfg(not(target_os = "windows"))]
    let names = ["awg-proxy", "wireproxy", "amneziawg-proxy"];

    for name in names {
        let p = vpn_dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn is_loopback_port_open(port: u16) -> bool {
    let addr = format!("127.0.0.1:{port}");
    TcpStream::connect_timeout(
        &addr.parse().unwrap_or_else(|_| ([127, 0, 0, 1], port).into()),
        Duration::from_millis(120),
    )
    .is_ok()
}

fn open_proxy_log_stdio(log_path: &Path) -> (Stdio, Stdio) {
    match fs::File::create(log_path) {
        Ok(file) => {
            let err_stdio = file
                .try_clone()
                .map(Stdio::from)
                .unwrap_or_else(|_| Stdio::null());
            (Stdio::from(file), err_stdio)
        }
        Err(_) => (Stdio::null(), Stdio::null()),
    }
}

fn format_proxy_exit_error(
    log_path: &Path,
    exit_code: Option<i32>,
    unresolved_host: Option<&str>,
    is_warp: bool,
) -> String {
    let code_str = exit_code
        .map(|c| c.to_string())
        .unwrap_or_else(|| "?".to_string());
    let tail = fs::read_to_string(log_path)
        .ok()
        .and_then(|txt| {
            txt.lines()
                .rev()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(|s| s.chars().take(180).collect::<String>())
        })
        .unwrap_or_default();

    let tail_lower = tail.to_ascii_lowercase();
    if tail_lower.contains("no such host") || tail_lower.contains("lookup ") {
        let domain_hint = unresolved_host
            .map(|h| format!(" ({h})"))
            .unwrap_or_default();
        return if is_warp {
            format!(
                "Домен WARP-сервера{domain_hint} недоступен или заблокирован. Нажмите кнопку «WARP IP» рядом с конфигом, чтобы подобрать рабочий прямой IPv4-адрес."
            )
        } else {
            format!(
                "Не удалось разрешить адрес сервера VPN{domain_hint} даже через DoH (1.1.1.1 / dns.google). Замените Endpoint на прямой IP-адрес или обновите конфиг."
            )
        };
    }

    if tail.is_empty() {
        format!(
            "awg-proxy завершился сразу (код {code_str}). Нажмите «Переустановить» для загрузки awg-wireproxy."
        )
    } else {
        format!("awg-proxy завершился (код {code_str}): {tail}")
    }
}

fn build_wireproxy_config(profile_name: &str, prepared_ini: &str, socks_port: u16) -> String {
    let raw = prepared_ini.trim();
    if raw.to_ascii_lowercase().contains("[socks5]") {
        return format!(
            "# TorrServerUI local unprivileged AmneziaWG SOCKS5h proxy (no TUN/UAC)\n\
             # Profile: {}\n\
             {}\n",
            profile_name, raw
        );
    }
    format!(
        "# TorrServerUI local unprivileged AmneziaWG SOCKS5h proxy (no TUN/UAC)\n\
         # Profile: {}\n\
         {}\n\n\
         [Socks5]\n\
         BindAddress = 127.0.0.1:{}\n",
        profile_name, raw, socks_port
    )
}
