//! AmneziaWG (`wireproxy` / `awg-proxy`) config preparation, `vpn://` URI decoding,
//! DoH endpoint resolution, and startup autostart policy for Tauri v2.

use std::fs;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use flate2::read::ZlibDecoder;
use reqwest::Client;
use torrserver_core::vpn::{
    extract_config_endpoint, is_cloudflare_warp_config, replace_endpoint_in_config,
    split_host_port, AmneziaConfigEntry, AmneziaMode, AmneziaSettings,
};

use crate::backend::settings_modules::load_section;

const VPN_SECRETS_FILE: &str = "vpn_configs.local.json";
const VPN_SETTINGS_FILE: &str = "amnezia_settings.json";

pub fn awg_log_path(userdata_dir: &Path) -> PathBuf {
    let dir = userdata_dir.join("vpn");
    let _ = fs::create_dir_all(&dir);
    dir.join("awg-proxy.log")
}

pub fn load_vpn_entries(userdata_dir: &Path) -> Vec<AmneziaConfigEntry> {
    let path = userdata_dir.join(VPN_SECRETS_FILE);
    let mut list: Vec<AmneziaConfigEntry> = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<AmneziaConfigEntry>>(&raw).ok())
        .unwrap_or_default();
    list.sort_by_key(|c| c.priority);
    list
}

pub fn should_autostart_awg(userdata_dir: &Path) -> Option<u16> {
    let cfg: AmneziaSettings = load_section(userdata_dir, VPN_SETTINGS_FILE, "amnezia");
    if cfg.mode == AmneziaMode::Off {
        return None;
    }
    let entries = load_vpn_entries(userdata_dir);
    if entries.is_empty() {
        return None;
    }
    let port = if cfg.local_socks_port < 1024 {
        10808
    } else {
        cfg.local_socks_port
    };
    Some(port)
}

pub fn should_autostart_tor(userdata_dir: &Path) -> bool {
    let cfg: AmneziaSettings = load_section(userdata_dir, VPN_SETTINGS_FILE, "amnezia");
    cfg.tor.enabled
}

pub fn is_loopback_port_open(port: u16) -> bool {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok()
}

/// Decodes an Amnezia `vpn://...` URI (base64 + 4-byte Qt qCompress header + zlib JSON)
/// into a standard `[Interface] / [Peer]` WireGuard/AmneziaWG INI configuration string.
pub fn decode_amnezia_vpn_uri(uri: &str) -> Result<String, String> {
    let payload = uri
        .trim()
        .strip_prefix("vpn://")
        .ok_or_else(|| "Строка не начинается с vpn://".to_string())?
        .trim();
    let compressed = URL_SAFE_NO_PAD
        .decode(payload)
        .or_else(|_| URL_SAFE.decode(payload))
        .or_else(|_| STANDARD_NO_PAD.decode(payload))
        .or_else(|_| STANDARD.decode(payload))
        .map_err(|e| format!("Не удалось декодировать base64 в vpn://: {e}"))?;
    if compressed.len() < 6 {
        return Err("Слишком короткий пакет vpn://.".to_string());
    }
    let zlib_slice = if compressed[4] == 0x78 {
        &compressed[4..]
    } else {
        &compressed[..]
    };
    let mut decoder = ZlibDecoder::new(zlib_slice);
    let mut json_text = String::new();
    decoder
        .read_to_string(&mut json_text)
        .map_err(|e| format!("Не удалось распаковать zlib из vpn://: {e}"))?;
    let root: serde_json::Value = serde_json::from_str(&json_text)
        .map_err(|e| format!("Некорректный JSON внутри vpn://: {e}"))?;
    if let Some(containers) = root.get("containers").and_then(|v| v.as_array()) {
        for container in containers {
            for proto in ["awg", "wireguard"] {
                if let Some(last_cfg) = container
                    .get(proto)
                    .and_then(|p| p.get("last_config"))
                    .and_then(|v| v.as_str())
                {
                    if let Ok(inner) = serde_json::from_str::<serde_json::Value>(last_cfg) {
                        if let Some(cfg) = inner.get("config").and_then(|v| v.as_str()) {
                            let t = cfg.trim();
                            if t.contains("[Interface]") && t.contains("[Peer]") {
                                return Ok(t.to_string());
                            }
                        }
                    } else if last_cfg.contains("[Interface]") && last_cfg.contains("[Peer]") {
                        return Ok(last_cfg.trim().to_string());
                    }
                }
            }
        }
    }
    if let Some(cfg) = root.get("config").and_then(|v| v.as_str()) {
        let t = cfg.trim();
        if t.contains("[Interface]") && t.contains("[Peer]") {
            return Ok(t.to_string());
        }
    }
    Err("Внутри vpn:// не найден INI-конфиг AmneziaWG/WireGuard.".to_string())
}

async fn query_doh_ipv4(host: &str) -> Option<String> {
    let client = Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(4))
        .build()
        .ok()?;
    let providers = [
        format!("https://1.1.1.1/dns-query?name={host}&type=A"),
        format!("https://1.0.0.1/dns-query?name={host}&type=A"),
        format!("https://dns.google/resolve?name={host}&type=A"),
    ];
    for url in providers {
        let Ok(resp) = client.get(&url).header("Accept", "application/dns-json").send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(json) = resp.json::<serde_json::Value>().await else {
            continue;
        };
        if let Some(answers) = json.get("Answer").and_then(|v| v.as_array()) {
            for ans in answers {
                if ans.get("type").and_then(|v| v.as_u64()).unwrap_or(0) == 1 {
                    if let Some(data) = ans.get("data").and_then(|v| v.as_str()) {
                        let ip = data.trim();
                        if ip.parse::<Ipv4Addr>().is_ok() {
                            return Some(ip.to_string());
                        }
                    }
                }
            }
        }
    }
    None
}

fn resolve_endpoint_via_doh_blocking(endpoint: &str) -> Option<String> {
    let (host, port) = split_host_port(endpoint)?;
    if host.parse::<IpAddr>().is_ok() {
        return None;
    }
    let host_owned = host.to_string();
    let port_owned = port.to_string();
    let resolved_ip = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .ok()
            .and_then(|rt| rt.block_on(query_doh_ipv4(&host_owned)))
    })
    .join()
    .ok()
    .flatten()?;
    Some(format!("{resolved_ip}:{port_owned}"))
}

fn build_wireproxy_ini(profile_name: &str, prepared_ini: &str, socks_port: u16) -> String {
    let raw = prepared_ini.trim();
    if raw.to_ascii_lowercase().contains("[socks5]") {
        let rewritten: Vec<String> = raw
            .lines()
            .map(|line| {
                if let Some((k, _)) = line.trim().split_once('=') {
                    if k.trim().eq_ignore_ascii_case("bindaddress") {
                        return format!("BindAddress = 127.0.0.1:{socks_port}");
                    }
                }
                line.to_string()
            })
            .collect();
        return format!(
            "# AsrX local AmneziaWG SOCKS5h proxy (no TUN/UAC)\n# Profile: {profile_name}\n{}\n",
            rewritten.join("\n")
        );
    }
    format!(
        "# AsrX local AmneziaWG SOCKS5h proxy (no TUN/UAC)\n# Profile: {profile_name}\n{raw}\n\n[Socks5]\nBindAddress = 127.0.0.1:{socks_port}\n"
    )
}

/// Builds `UserData/vpn/active_awg.conf` from the active (or #1) imported profile.
pub fn prepare_wireproxy_conf(userdata_dir: &Path) -> Result<(PathBuf, u16, String), String> {
    let cfg: AmneziaSettings = load_section(userdata_dir, VPN_SETTINGS_FILE, "amnezia");
    let entries = load_vpn_entries(userdata_dir);
    if entries.is_empty() {
        return Err(
            "Нет конфигов AmneziaWG — импортируйте .conf или vpn:// в Настройки → VPN / Tor"
                .to_string(),
        );
    }
    let entry = entries
        .iter()
        .find(|e| !cfg.active_config_id.trim().is_empty() && e.id == cfg.active_config_id)
        .or_else(|| entries.first())
        .ok_or_else(|| "Не найден активный профиль AmneziaWG".to_string())?;

    let trimmed = entry.raw_config.trim();
    let mut ini = if trimmed.starts_with("vpn://") {
        decode_amnezia_vpn_uri(trimmed)?
    } else {
        trimmed.to_string()
    };

    if let Some(endpoint) = extract_config_endpoint(&ini) {
        if let Some(resolved) = resolve_endpoint_via_doh_blocking(&endpoint) {
            ini = replace_endpoint_in_config(&ini, &resolved);
        }
    }

    let socks_port = if cfg.local_socks_port < 1024 {
        10808
    } else {
        cfg.local_socks_port
    };
    let proxy_ini = build_wireproxy_ini(&entry.name, &ini, socks_port);
    let vpn_dir = userdata_dir.join("vpn");
    fs::create_dir_all(&vpn_dir)
        .map_err(|e| format!("Не удалось создать папку vpn: {e}"))?;
    let conf_path = vpn_dir.join("active_awg.conf");
    fs::write(&conf_path, proxy_ini)
        .map_err(|e| format!("Не удалось записать active_awg.conf: {e}"))?;
    Ok((conf_path, socks_port, entry.name.clone()))
}

pub fn read_last_awg_error(userdata_dir: &Path, exit_code: Option<i32>) -> String {
    let log_path = awg_log_path(userdata_dir);
    let tail = fs::read_to_string(&log_path)
        .ok()
        .and_then(|txt| {
            txt.lines()
                .rev()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(|s| s.chars().take(180).collect::<String>())
        })
        .unwrap_or_default();
    let code_str = exit_code
        .map(|c| c.to_string())
        .unwrap_or_else(|| "?".to_string());
    let entries = load_vpn_entries(userdata_dir);
    let is_warp = entries
        .first()
        .map(|e| is_cloudflare_warp_config(&e.raw_config, &e.name))
        .unwrap_or(false);
    if tail.to_ascii_lowercase().contains("no such host") && is_warp {
        return "Домен WARP-сервера недоступен. Обновите Endpoint на прямой IPv4 в Настройки → VPN / Tor.".to_string();
    }
    if tail.is_empty() {
        format!("wireproxy завершился сразу (код {code_str}). Проверьте конфиг AmneziaWG.")
    } else {
        format!("wireproxy завершился (код {code_str}): {tail}")
    }
}

pub fn open_awg_log_stdio(userdata_dir: &Path) -> (std::process::Stdio, std::process::Stdio) {
    let log_path = awg_log_path(userdata_dir);
    match fs::File::create(&log_path) {
        Ok(file) => {
            let err = file
                .try_clone()
                .map(std::process::Stdio::from)
                .unwrap_or_else(|_| std::process::Stdio::null());
            (std::process::Stdio::from(file), err)
        }
        Err(_) => (std::process::Stdio::null(), std::process::Stdio::null()),
    }
}

pub fn verify_awg_child(
    child: &mut std::process::Child,
    userdata_dir: &Path,
    socks_port: u16,
) -> Result<(), String> {
    for _ in 0..8 {
        if is_loopback_port_open(socks_port) {
            return Ok(());
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(read_last_awg_error(userdata_dir, status.code()));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if let Ok(Some(status)) = child.try_wait() {
        return Err(read_last_awg_error(userdata_dir, status.code()));
    }
    Ok(())
}
