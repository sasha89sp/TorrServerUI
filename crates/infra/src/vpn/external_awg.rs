//! External Go `awg-proxy` / `wireproxy` backend (default on Windows & macOS for full AWG 2.0/3.0+ support).

use std::fs;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;
use torrserver_core::{AmneziaConfigEntry, VpnBackendKind};

use super::{VpnBackend, VpnStartError};

pub struct ExternalAwgBackend {
    inner: Mutex<ExternalInner>,
}

struct ExternalInner {
    vpn_dir: PathBuf,
    socks_port: u16,
    active_config_id: Option<String>,
    active_config_name: String,
    child: Option<Child>,
}

impl ExternalAwgBackend {
    pub fn new(vpn_dir: PathBuf, socks_port: u16) -> Self {
        let port = if socks_port < 1024 { 10808 } else { socks_port };
        Self {
            inner: Mutex::new(ExternalInner {
                vpn_dir,
                socks_port: port,
                active_config_id: None,
                active_config_name: String::new(),
                child: None,
            }),
        }
    }

    pub fn vpn_dir(&self) -> PathBuf {
        self.inner
            .lock()
            .map(|g| g.vpn_dir.clone())
            .unwrap_or_default()
    }

    pub fn installed_binary_path(&self) -> Option<PathBuf> {
        let dir = self.vpn_dir();
        find_local_proxy_binary(&dir)
    }

    fn is_child_alive(inner: &mut ExternalInner) -> bool {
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

    fn stop_child_locked(inner: &mut ExternalInner) {
        if let Some(mut child) = inner.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl VpnBackend for ExternalAwgBackend {
    fn label(&self) -> &'static str {
        "External awg-proxy"
    }

    fn kind(&self) -> VpnBackendKind {
        VpnBackendKind::External
    }

    fn is_available(&self) -> bool {
        self.installed_binary_path().is_some()
    }

    fn is_running(&self) -> bool {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::is_child_alive(&mut guard)
            || (guard.active_config_id.is_some() && is_loopback_port_open(guard.socks_port))
    }

    fn active_config_id(&self) -> String {
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.active_config_id.clone())
            .unwrap_or_default()
    }

    fn active_config_name(&self) -> String {
        self.inner
            .lock()
            .map(|g| g.active_config_name.clone())
            .unwrap_or_default()
    }

    fn socks5h_url(&self) -> String {
        let port = self
            .inner
            .lock()
            .map(|g| g.socks_port)
            .unwrap_or(10808);
        format!("socks5h://127.0.0.1:{port}")
    }

    fn start_for_config(
        &self,
        entry: &AmneziaConfigEntry,
        prepared_ini: &str,
        unresolved_host: Option<&str>,
    ) -> Result<String, VpnStartError> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let socks_url = format!("socks5h://127.0.0.1:{}", guard.socks_port);

        if guard.active_config_id.as_deref() == Some(&entry.id)
            && (Self::is_child_alive(&mut guard) || is_loopback_port_open(guard.socks_port))
        {
            return Ok(socks_url);
        }

        Self::stop_child_locked(&mut guard);
        let _ = fs::create_dir_all(&guard.vpn_dir);
        let conf_path = guard.vpn_dir.join("active_awg.conf");
        let is_warp = crate::is_cloudflare_warp_config(prepared_ini, &entry.name);
        let proxy_conf = build_wireproxy_config(&entry.name, prepared_ini, guard.socks_port);
        fs::write(&conf_path, proxy_conf)
            .map_err(|e| VpnStartError::Message(format!("Не удалось записать конфиг прокси: {e}")))?;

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
                            return Err(VpnStartError::Message(format_proxy_exit_error(
                                &log_path,
                                status.code(),
                                unresolved_host,
                                is_warp,
                            )));
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    if let Ok(Some(status)) = child.try_wait() {
                        return Err(VpnStartError::Message(format_proxy_exit_error(
                            &log_path,
                            status.code(),
                            unresolved_host,
                            is_warp,
                        )));
                    }
                    guard.child = Some(child);
                    guard.active_config_id = Some(entry.id.clone());
                    guard.active_config_name = entry.name.clone();
                    return Ok(socks_url);
                }
                Err(err) => {
                    return Err(VpnStartError::Message(format!(
                        "Не удалось запустить AmneziaWG прокси ({}): {err}",
                        bin.display()
                    )));
                }
            }
        }

        if is_loopback_port_open(guard.socks_port) {
            guard.active_config_id = Some(entry.id.clone());
            guard.active_config_name = entry.name.clone();
            return Ok(socks_url);
        }

        Err(VpnStartError::Message(format!(
            "Конфиг «{}» сохранён, но бинарник awg-proxy/wireproxy не найден в {} (порт 127.0.0.1:{}).",
            entry.name,
            guard.vpn_dir.display(),
            guard.socks_port
        )))
    }

    fn shutdown(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::stop_child_locked(&mut guard);
        let conf_path = guard.vpn_dir.join("active_awg.conf");
        let _ = fs::remove_file(conf_path);
        guard.active_config_id = None;
        guard.active_config_name.clear();
    }
}

pub fn find_local_proxy_binary(vpn_dir: &Path) -> Option<PathBuf> {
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

pub fn is_loopback_port_open(port: u16) -> bool {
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
