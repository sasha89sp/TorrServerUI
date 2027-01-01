//! `vpn://` container decoding, DoH IPv4 endpoint resolution, autostart policy,
//! and process verification helpers for `amnezia-box` & `Tor`.

use std::fs;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use flate2::read::ZlibDecoder;
use reqwest::Client;
use serde_json::Value;
use torrserver_core::vpn::{split_host_port, AmneziaConfigEntry, AmneziaMode, AmneziaSettings};

use crate::backend::settings_modules::load_section;

const VPN_SECRETS_FILE: &str = "vpn_configs.local.json";
const VPN_SETTINGS_FILE: &str = "amnezia_settings.json";

pub struct DecodedVpnPayload {
    pub ini: Option<String>,
    pub xray_or_singbox: Option<Value>,
    pub description: Option<String>,
}

pub fn vpn_log_path(userdata_dir: &Path) -> PathBuf {
    let dir = userdata_dir.join("vpn");
    let _ = fs::create_dir_all(&dir);
    dir.join("amnezia-box.log")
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
    let cfg = crate::backend::vpn_state::load_tauri_vpn_settings(userdata_dir);
    if cfg.base.mode == AmneziaMode::Off {
        return None;
    }
    let entries = load_vpn_entries(userdata_dir);
    let enabled = crate::backend::vpn_state::ordered_enabled_entries(&cfg, &entries);
    if enabled.is_empty() {
        return None;
    }
    Some(if cfg.base.local_socks_port < 1024 {
        10808
    } else {
        cfg.base.local_socks_port
    })
}

pub fn should_autostart_tor(userdata_dir: &Path) -> bool {
    let cfg: AmneziaSettings = load_section(userdata_dir, VPN_SETTINGS_FILE, "amnezia");
    cfg.tor.enabled
}

pub fn is_loopback_port_open(port: u16) -> bool {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok()
}

pub fn decode_amnezia_vpn_payload(uri: &str) -> Result<DecodedVpnPayload, String> {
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
    let root: Value = serde_json::from_str(&json_text)
        .map_err(|e| format!("Некорректный JSON внутри vpn://: {e}"))?;
    let description = root
        .get("description")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    if let Some(containers) = root.get("containers").and_then(Value::as_array) {
        for container in containers {
            for proto in ["awg", "wireguard"] {
                if let Some(last_cfg) = container
                    .get(proto)
                    .and_then(|p| p.get("last_config"))
                    .and_then(Value::as_str)
                {
                    if let Ok(inner) = serde_json::from_str::<Value>(last_cfg) {
                        if let Some(cfg) = inner.get("config").and_then(Value::as_str) {
                            let t = cfg.trim();
                            if t.contains("[Interface]") && t.contains("[Peer]") {
                                return Ok(DecodedVpnPayload {
                                    ini: Some(t.to_string()),
                                    xray_or_singbox: None,
                                    description,
                                });
                            }
                        }
                    } else if last_cfg.contains("[Interface]") && last_cfg.contains("[Peer]") {
                        return Ok(DecodedVpnPayload {
                            ini: Some(last_cfg.trim().to_string()),
                            xray_or_singbox: None,
                            description,
                        });
                    }
                }
            }
            for proto in ["xray", "singbox", "sing-box", "vless"] {
                if let Some(last_cfg) = container
                    .get(proto)
                    .and_then(|p| p.get("last_config"))
                    .and_then(Value::as_str)
                {
                    if let Ok(inner) = serde_json::from_str::<Value>(last_cfg) {
                        return Ok(DecodedVpnPayload {
                            ini: None,
                            xray_or_singbox: Some(inner),
                            description,
                        });
                    }
                }
            }
        }
    }
    if let Some(cfg) = root.get("config").and_then(Value::as_str) {
        let t = cfg.trim();
        if t.contains("[Interface]") && t.contains("[Peer]") {
            return Ok(DecodedVpnPayload {
                ini: Some(t.to_string()),
                xray_or_singbox: None,
                description,
            });
        }
    }
    Ok(DecodedVpnPayload {
        ini: None,
        xray_or_singbox: if root.get("outbounds").is_some() || root.get("endpoints").is_some() {
            Some(root)
        } else {
            None
        },
        description,
    })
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
        let Ok(resp) = client
            .get(&url)
            .header("Accept", "application/dns-json")
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(json) = resp.json::<Value>().await else {
            continue;
        };
        if let Some(answers) = json.get("Answer").and_then(Value::as_array) {
            for ans in answers {
                if ans.get("type").and_then(Value::as_u64).unwrap_or(0) == 1 {
                    if let Some(ip) = ans.get("data").and_then(Value::as_str).map(str::trim) {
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

pub fn resolve_endpoint_via_doh_blocking(endpoint: &str) -> Option<String> {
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

pub fn read_last_awg_error(userdata_dir: &Path, exit_code: Option<i32>) -> String {
    let log_path = vpn_log_path(userdata_dir);
    let tail = fs::read_to_string(&log_path)
        .ok()
        .and_then(|txt| {
            txt.lines()
                .rev()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(|s| s.chars().take(200).collect::<String>())
        })
        .unwrap_or_default();
    let code_str = exit_code
        .map(|c| c.to_string())
        .unwrap_or_else(|| "?".to_string());
    if tail.to_ascii_lowercase().contains("access is denied")
        || tail.to_ascii_lowercase().contains("elevation")
        || tail.to_ascii_lowercase().contains("operation not permitted")
    {
        return "Для системного TUN требуются права администратора. Выберите режим «Прокси (без админ-прав)» или запустите AsrX от имени администратора.".to_string();
    }
    if tail.is_empty() {
        format!("amnezia-box завершился сразу (код {code_str}). Проверьте профиль в Настройки → VPN / Tor.")
    } else {
        format!("amnezia-box завершился (код {code_str}): {tail}")
    }
}

pub fn open_awg_log_stdio(userdata_dir: &Path) -> (std::process::Stdio, std::process::Stdio) {
    let log_path = vpn_log_path(userdata_dir);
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
    for _ in 0..25 {
        if is_loopback_port_open(socks_port) {
            return Ok(());
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(read_last_awg_error(userdata_dir, status.code()));
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    if let Ok(Some(status)) = child.try_wait() {
        return Err(read_last_awg_error(userdata_dir, status.code()));
    }
    let _ = child.kill();
    let _ = child.wait();
    let tail = read_last_awg_error(userdata_dir, None);
    Err(format!(
        "Порт 127.0.0.1:{socks_port} не открылся за 3 с. {tail}"
    ))
}
