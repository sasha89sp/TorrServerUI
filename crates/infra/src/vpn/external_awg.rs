//! External Go `awg-proxy` / `wireproxy` backend (default on Windows & macOS for full AWG 2.0/3.0+ support).

use std::fs;
use std::net::{TcpListener as StdTcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use torrserver_core::{AmneziaConfigEntry, VpnBackendKind};

use super::traffic::{copy_bidirectional_counted, pick_free_loopback_port, VpnTrafficCounter};
use super::{VpnBackend, VpnStartError};

pub struct ExternalAwgBackend {
    rt_handle: tokio::runtime::Handle,
    traffic: Arc<VpnTrafficCounter>,
    inner: Mutex<ExternalInner>,
}

struct ExternalInner {
    vpn_dir: PathBuf,
    socks_port: u16,
    active_config_id: Option<String>,
    active_config_name: String,
    child: Option<Child>,
    forwarder_abort: Option<tokio::task::AbortHandle>,
}

impl ExternalAwgBackend {
    pub fn new(
        vpn_dir: PathBuf,
        socks_port: u16,
        rt_handle: tokio::runtime::Handle,
        traffic: Arc<VpnTrafficCounter>,
    ) -> Self {
        let port = if socks_port < 1024 { 10808 } else { socks_port };
        Self {
            rt_handle,
            traffic,
            inner: Mutex::new(ExternalInner {
                vpn_dir,
                socks_port: port,
                active_config_id: None,
                active_config_name: String::new(),
                child: None,
                forwarder_abort: None,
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
        if let Some(h) = inner.forwarder_abort.take() {
            h.abort();
        }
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

        if let Some(bin) = find_local_proxy_binary(&guard.vpn_dir) {
            let public_port = guard.socks_port;
            let public_listener = bind_loopback_with_retry(public_port);
            let relay_internal_port = public_listener
                .as_ref()
                .ok()
                .and_then(|_| pick_free_loopback_port(public_port));
            let bind_target_port = relay_internal_port.unwrap_or(public_port);

            let proxy_conf =
                build_wireproxy_config(&entry.name, prepared_ini, bind_target_port);
            fs::write(&conf_path, proxy_conf).map_err(|e| {
                VpnStartError::Message(format!("Не удалось записать конфиг прокси: {e}"))
            })?;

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
                    torrserver_platform::register_sidecar_child("wireproxy", &child, true);
                    for _ in 0..15 {
                        if is_loopback_port_open(bind_target_port) {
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

                    if let (Ok(std_listener), Some(backend_port)) =
                        (public_listener, relay_internal_port)
                    {
                        let _ = std_listener.set_nonblocking(true);
                        let cnt = Arc::clone(&self.traffic);
                        let fwd_task = self.rt_handle.spawn(async move {
                            let Ok(listener) = tokio::net::TcpListener::from_std(std_listener) else {
                                return;
                            };
                            while let Ok((client, _)) = listener.accept().await {
                                let c_conn = Arc::clone(&cnt);
                                tokio::spawn(async move {
                                    if let Ok(backend) =
                                        tokio::net::TcpStream::connect(("127.0.0.1", backend_port))
                                            .await
                                    {
                                        copy_bidirectional_counted(client, backend, c_conn).await;
                                    }
                                });
                            }
                        });
                        guard.forwarder_abort = Some(fwd_task.abort_handle());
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

        let proxy_conf = build_wireproxy_config(&entry.name, prepared_ini, guard.socks_port);
        fs::write(&conf_path, proxy_conf)
            .map_err(|e| VpnStartError::Message(format!("Не удалось записать конфиг прокси: {e}")))?;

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
        torrserver_platform::unregister_sidecar_pid("wireproxy");
        let conf_path = guard.vpn_dir.join("active_awg.conf");
        let _ = fs::remove_file(conf_path);
        guard.active_config_id = None;
        guard.active_config_name.clear();
    }
}

pub fn find_local_proxy_binary(vpn_dir: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let names: &[&str] = &["awg-proxy.exe", "wireproxy.exe", "amneziawg-proxy.exe"];
    #[cfg(target_os = "android")]
    let names: &[&str] = &["libawgproxy.so", "libwireproxy.so", "awg-proxy", "wireproxy"];
    #[cfg(all(not(target_os = "windows"), not(target_os = "android")))]
    let names: &[&str] = &["awg-proxy", "wireproxy", "amneziawg-proxy"];

    // 1. User-updated binary inside UserData/vpn takes precedence.
    for name in names {
        let p = vpn_dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }

    // 2. Android W^X nativeLibraryDir.
    #[cfg(target_os = "android")]
    if let Some(native_dir) = torrserver_platform::android_native_library_dir() {
        for name in names {
            let p = native_dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    // 3. Bundled next to current executable or macOS Contents/Resources.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in names {
                let p = dir.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
            #[cfg(target_os = "macos")]
            if let Some(contents) = dir.parent() {
                for name in names {
                    let res = contents.join("Resources").join(name);
                    if res.is_file() {
                        return Some(res);
                    }
                }
            }
        }
    }

    // 4. System PATH fallback.
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            for name in names {
                let p = dir.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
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

fn bind_loopback_with_retry(port: u16) -> std::io::Result<StdTcpListener> {
    let mut last_err = std::io::Error::new(std::io::ErrorKind::AddrInUse, "port busy");
    for _ in 0..10 {
        match StdTcpListener::bind(("127.0.0.1", port)) {
            Ok(l) => return Ok(l),
            Err(err) => {
                last_err = err;
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
    Err(last_err)
}

fn build_wireproxy_config(profile_name: &str, prepared_ini: &str, socks_port: u16) -> String {
    let raw = prepared_ini.trim();
    if raw.to_ascii_lowercase().contains("[socks5]") {
        let rewritten: Vec<String> = raw
            .lines()
            .map(|line| {
                let trimmed = line.trim();
                if let Some((k, _)) = trimmed.split_once('=') {
                    if k.trim().eq_ignore_ascii_case("bindaddress") {
                        return format!("BindAddress = 127.0.0.1:{socks_port}");
                    }
                }
                line.to_string()
            })
            .collect();
        return format!(
            "# TorrServerUI local unprivileged AmneziaWG SOCKS5h proxy (no TUN/UAC)\n\
             # Profile: {}\n\
             {}\n",
            profile_name,
            rewritten.join("\n")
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
