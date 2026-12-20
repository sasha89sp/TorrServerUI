//! External Tor Expert Bundle sidecar backend (default when `feature = "embedded-tor"` is off).
//! Generates `torrc`, launches `tor` (+ optional `lyrebird` PT), parses `Bootstrapped N%` from stdout,
//! and supports `SIGNAL NEWNYM` circuit rotation via loopback `ControlPort` + cookie authentication.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use torrserver_core::TorSettings;

use super::embedded_tor::TorInner;
use super::embedded_tor_pt::extract_requested_transports;
use super::tor_pt_installer::find_lyrebird_binary;
use super::traffic::pick_free_loopback_port;

pub struct ExternalTorProcess {
    pub child: Child,
    pub control_port: u16,
    pub cookie_path: PathBuf,
    pub socks_port: u16,
    pub bridges_fingerprint: String,
}

impl ExternalTorProcess {
    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        torrserver_platform::unregister_sidecar_pid("tor");
    }
}

impl Drop for ExternalTorProcess {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Discovers `tor` sidecar binary: `UserData/tor` (user updates) → Android `nativeLibraryDir` → beside exe → macOS Resources → `PATH`.
pub fn find_tor_binary(tor_dir: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let names: &[&str] = &["tor.exe"];
    #[cfg(target_os = "android")]
    let names: &[&str] = &["libtor.so", "tor"];
    #[cfg(all(not(target_os = "windows"), not(target_os = "android")))]
    let names: &[&str] = &["tor"];

    if !tor_dir.as_os_str().is_empty() {
        for name in names {
            let p = tor_dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    #[cfg(target_os = "android")]
    if let Some(native_dir) = torrserver_platform::android_native_library_dir() {
        for name in names {
            let p = native_dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }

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
                let res = contents.join("Resources").join("tor");
                if res.is_file() {
                    return Some(res);
                }
            }
        }
    }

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

fn torrc_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn build_torrc(
    tor_dir: &Path,
    data_dir: &Path,
    cookie_path: &Path,
    socks_port: u16,
    control_port: u16,
    cfg: &TorSettings,
) -> Result<(String, bool), String> {
    let mut lines = vec![
        format!("SocksPort 127.0.0.1:{socks_port}"),
        format!("ControlPort 127.0.0.1:{control_port}"),
        "CookieAuthentication 1".to_string(),
        format!("CookieAuthFile {}", torrc_path(cookie_path)),
        format!("DataDirectory {}", torrc_path(data_dir)),
        "Log notice stdout".to_string(),
        "AvoidDiskWrites 1".to_string(),
    ];

    // Attach optional GeoIP files when bundled next to tor binary or inside UserData/tor/data.
    for base in [tor_dir.join("data"), tor_dir.to_path_buf()] {
        let g4 = base.join("geoip");
        let g6 = base.join("geoip6");
        if g4.is_file() {
            lines.push(format!("GeoIPFile {}", torrc_path(&g4)));
            if g6.is_file() {
                lines.push(format!("GeoIPv6File {}", torrc_path(&g6)));
            }
            break;
        }
    }

    let bridge_lines = cfg.bridge_lines();
    let has_bridges = !bridge_lines.is_empty();
    if has_bridges {
        let requested_pts = extract_requested_transports(&bridge_lines);
        if !requested_pts.is_empty() {
            let Some(lyrebird) = find_lyrebird_binary(tor_dir) else {
                return Err(format!(
                    "Для Tor-мостов ({}) не найден модуль lyrebird. Положите его в {} или нажмите «Установить lyrebird».",
                    requested_pts.join(", "),
                    tor_dir.display()
                ));
            };
            let pt_list = requested_pts.join(",");
            lines.push(format!(
                "ClientTransportPlugin {pt_list} exec {}",
                torrc_path(&lyrebird)
            ));
        }
        lines.push("UseBridges 1".to_string());
        for bl in &bridge_lines {
            let trimmed = bl.trim();
            if trimmed.len() > 7 && trimmed[..7].eq_ignore_ascii_case("bridge ") {
                lines.push(format!("Bridge {}", trimmed[7..].trim()));
            } else {
                lines.push(format!("Bridge {trimmed}"));
            }
        }
    }

    Ok((lines.join("\n") + "\n", has_bridges))
}

pub(crate) fn spawn_tor_process(
    tor_dir: &Path,
    cfg: &TorSettings,
    state: Arc<Mutex<TorInner>>,
) -> Result<(ExternalTorProcess, bool), String> {
    let bin = find_tor_binary(tor_dir).ok_or_else(|| {
        format!(
            "Бинарник tor не найден рядом с приложением или в {}.",
            tor_dir.display()
        )
    })?;

    let socks_port = cfg.effective_port();
    let control_port = pick_free_loopback_port(socks_port).unwrap_or(socks_port.saturating_add(1));
    let data_dir = tor_dir.join("state_ext");
    let cookie_path = data_dir.join("control_auth_cookie");
    let torrc_file = tor_dir.join("torrc");
    let _ = fs::create_dir_all(&data_dir);

    let (torrc_content, has_bridges) =
        build_torrc(tor_dir, &data_dir, &cookie_path, socks_port, control_port, cfg)?;
    fs::write(&torrc_file, torrc_content)
        .map_err(|e| format!("Не удалось записать torrc: {e}"))?;

    let mut cmd = Command::new(&bin);
    cmd.arg("-f")
        .arg(&torrc_file)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить tor ({}): {e}", bin.display()))?;
    torrserver_platform::register_sidecar_child("tor", &child, true);

    if let Some(stdout) = child.stdout.take() {
        std::thread::Builder::new()
            .name("asrx-tor-stdout".to_string())
            .spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    if let Some((pct, stage)) = parse_bootstrap_line(&line) {
                        if let Ok(mut g) = state.lock() {
                            if g.bootstrapping || pct == 100 {
                                g.bootstrap_pct = pct;
                                g.bootstrap_stage = stage;
                            }
                        }
                    }
                }
            })
            .ok();
    }

    let proc_handle = ExternalTorProcess {
        child,
        control_port,
        cookie_path,
        socks_port,
        bridges_fingerprint: cfg.bridges_text.trim().to_string(),
    };
    Ok((proc_handle, has_bridges))
}

fn parse_bootstrap_line(line: &str) -> Option<(u8, String)> {
    let idx = line.find("Bootstrapped ")?;
    let rest = &line[idx + "Bootstrapped ".len()..];
    let pct_end = rest.find('%')?;
    let pct = rest[..pct_end].trim().parse::<u8>().ok()?.min(100);
    let stage = if let Some(paren_start) = rest.find("): ") {
        rest[paren_start + 3..].trim().to_string()
    } else if pct >= 100 {
        "Готово (100%)".to_string()
    } else {
        format!("Подключение к сети Tor ({pct}%)...")
    };
    Some((pct, stage))
}

/// Requests a fresh Tor circuit (`SIGNAL NEWNYM`) over local `ControlPort`.
pub async fn send_newnym_signal(control_port: u16, cookie_path: &Path) -> Result<(), String> {
    let cookie = fs::read(cookie_path)
        .map_err(|e| format!("Не удалось прочитать cookie Tor: {e}"))?;
    let hex: String = cookie.iter().map(|b| format!("{b:02X}")).collect();
    let op = async {
        let mut stream = TcpStream::connect(("127.0.0.1", control_port))
            .await
            .map_err(|e| format!("Нет связи с Tor ControlPort: {e}"))?;
        let cmd = format!("AUTHENTICATE {hex}\r\nSIGNAL NEWNYM\r\nQUIT\r\n");
        stream
            .write_all(cmd.as_bytes())
            .await
            .map_err(|e| format!("Ошибка записи в Tor ControlPort: {e}"))?;
        let _ = stream.flush().await;
        let mut buf = [0u8; 256];
        let n = stream.read(&mut buf).await.unwrap_or(0);
        let resp = String::from_utf8_lossy(&buf[..n]);
        if resp.contains("250") {
            Ok(())
        } else {
            Err(format!("Tor ControlPort отклонил SIGNAL NEWNYM: {}", resp.trim()))
        }
    };
    tokio::time::timeout(Duration::from_secs(5), op)
        .await
        .map_err(|_| "Таймаут Tor ControlPort (5 с)".to_string())?
}

pub(crate) fn check_bootstrap_complete(state: &Arc<Mutex<TorInner>>, started: Instant, timeout_secs: u64) -> Option<Result<(), String>> {
    let pct = state.lock().map(|g| g.bootstrap_pct).unwrap_or(0);
    if pct >= 100 {
        return Some(Ok(()));
    }
    if started.elapsed() >= Duration::from_secs(timeout_secs) {
        return Some(Err("timeout".to_string()));
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn ensure_external_tor_started(
    tor_dir: &Path,
    cfg: &TorSettings,
    state: &Arc<Mutex<TorInner>>,
    generation: &Arc<std::sync::atomic::AtomicU64>,
    boot_lock: &Arc<tokio::sync::Mutex<()>>,
    cancel_notify: &Arc<tokio::sync::Notify>,
    honor_cooldown: bool,
    force_rebuild: bool,
) -> Result<String, String> {
    use std::sync::atomic::Ordering;
    use super::embedded_tor::BG_FAIL_COOLDOWN_SECS;
    use super::tor_diag::classify_tor_error;

    if honor_cooldown {
        let g = state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(until) = g.cooldown_until {
            if Instant::now() < until {
                let msg = if g.last_error.is_empty() {
                    "Tor временно недоступен (пауза перед повтором).".to_string()
                } else {
                    g.last_error.clone()
                };
                return Err(msg);
            }
        }
    }

    let _boot_guard = boot_lock.lock().await;
    let port = cfg.effective_port();
    let bridges_fp = cfg.bridges_text.trim().to_string();
    let socks_url = format!("socks5h://127.0.0.1:{port}");

    // Fast path: reuse running sidecar (or send SIGNAL NEWNYM for instant circuit rotation).
    let (should_return_fast, neonym_target) = {
        let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
        let running = g.running;
        let mut fast = false;
        let mut target = None;
        if let Some(ref mut proc_h) = g.ext_proc {
            if proc_h.is_alive() && proc_h.socks_port == port && proc_h.bridges_fingerprint == bridges_fp {
                if !force_rebuild && running {
                    fast = true;
                } else if force_rebuild && running {
                    target = Some((proc_h.control_port, proc_h.cookie_path.clone()));
                }
            }
        }
        if fast {
            g.last_activity = Some(Instant::now());
        }
        (fast, target)
    };

    if should_return_fast {
        return Ok(socks_url);
    }

    if let Some((ctrl_port, cookie_path)) = neonym_target {
        if send_newnym_signal(ctrl_port, &cookie_path).await.is_ok() {
            let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
            g.last_activity = Some(Instant::now());
            g.circuit_epoch = g.circuit_epoch.saturating_add(1);
            return Ok(socks_url);
        }
    }

    if let Ok(mut g) = state.lock() {
        if let Some(mut old) = g.ext_proc.take() {
            old.stop();
        }
        g.running = false;
        g.bootstrapping = true;
        g.bootstrap_pct = 5;
        g.bootstrap_stage = if force_rebuild {
            "Смена цепочки Tor (новый выходной IP)...".to_string()
        } else {
            "Запуск бинарника tor...".to_string()
        };
        g.last_error.clear();
    }

    let my_gen = generation.load(Ordering::SeqCst);
    let (mut proc_h, has_bridges) = match spawn_tor_process(tor_dir, cfg, Arc::clone(state)) {
        Ok(pair) => pair,
        Err(msg) => {
            let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
            g.bootstrapping = false;
            g.running = false;
            g.bootstrap_pct = 0;
            g.bootstrap_stage.clear();
            g.last_error = msg.clone();
            return Err(msg);
        }
    };

    let timeout_secs = if has_bridges { 55 } else { 40 };
    let started = Instant::now();
    loop {
        if generation.load(Ordering::SeqCst) != my_gen {
            proc_h.stop();
            return Err("Подключение к сети Tor отменено.".to_string());
        }
        if let Ok(Some(status)) = proc_h.child.try_wait() {
            let msg = classify_tor_error(&format!("tor exited ({status})"), has_bridges, timeout_secs);
            let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
            g.bootstrapping = false;
            g.running = false;
            g.bootstrap_pct = 0;
            g.last_error = msg.clone();
            g.cooldown_until = Some(Instant::now() + Duration::from_secs(BG_FAIL_COOLDOWN_SECS));
            return Err(msg);
        }
        if let Some(res) = check_bootstrap_complete(state, started, timeout_secs) {
            match res {
                Ok(()) => {
                    let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
                    g.running = true;
                    g.bootstrapping = false;
                    g.bootstrap_pct = 100;
                    g.bootstrap_stage = "Готово (100%)".to_string();
                    g.socks_port = port;
                    g.bridges_fingerprint = bridges_fp;
                    g.last_error.clear();
                    g.cooldown_until = None;
                    g.last_activity = Some(Instant::now());
                    g.circuit_epoch = g.circuit_epoch.saturating_add(1);
                    g.ext_proc = Some(proc_h);
                    return Ok(socks_url);
                }
                Err(raw) => {
                    proc_h.stop();
                    let msg = classify_tor_error(&raw, has_bridges, timeout_secs);
                    let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
                    g.bootstrapping = false;
                    g.running = false;
                    g.bootstrap_pct = 0;
                    g.bootstrap_stage.clear();
                    g.last_error = msg.clone();
                    g.cooldown_until = Some(Instant::now() + Duration::from_secs(BG_FAIL_COOLDOWN_SECS));
                    return Err(msg);
                }
            }
        }
        tokio::select! {
            biased;
            _ = cancel_notify.notified() => {
                proc_h.stop();
                return Err("Подключение к сети Tor отменено.".to_string());
            }
            _ = tokio::time::sleep(Duration::from_millis(300)) => {}
        }
    }
}
