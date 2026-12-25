//! Generates and validates `UserData/vpn/amnezia-box.json` for `amnezia-box` (`sing-box` fork with `with_awg`).
//! Supports AWG/WG `.conf`, `vpn://` (AWG + Xray/VLESS), `vless://`, `vmess://`, `trojan://`, `ss://`, `hy2://`,
//! raw JSON profiles, DNS strategies, optional TUN mode, and split-tunneling route rules.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Map, Value};
use torrserver_core::vpn::{
    extract_config_endpoint, replace_endpoint_in_config, split_host_port, AmneziaSettings,
};
use torrserver_core::vpn_types::{VpnRouteMode, VpnRoutingScope};

use crate::backend::awg_config::{
    decode_amnezia_vpn_payload, load_vpn_entries, resolve_endpoint_via_doh_blocking, vpn_log_path,
};
use crate::backend::settings_modules::load_section;
use crate::backend::vpn_parsers::{
    parse_hy2_uri_to_outbound, parse_ss_uri_to_outbound, parse_trojan_uri_to_outbound,
    parse_vless_uri_to_outbound, parse_vmess_uri_to_outbound, xray_json_to_singbox_outbound,
};

const VPN_SETTINGS_FILE: &str = "amnezia_settings.json";

#[derive(Clone, Copy)]
enum AwgSchemaKind {
    EndpointAwgFull,
    EndpointAwgFullStrH,
    EndpointAwgV1,
    EndpointAwgV1StrH,
    EndpointWireGuardWithAwg,
    OutboundAwgFull,
    OutboundAwgV1,
    EndpointWireGuardPlain,
}

impl AwgSchemaKind {
    fn label(self) -> &'static str {
        match self {
            Self::EndpointAwgFull => "endpoint:awg(full)",
            Self::EndpointAwgFullStrH => "endpoint:awg(full,h=str)",
            Self::EndpointAwgV1 => "endpoint:awg(v1)",
            Self::EndpointAwgV1StrH => "endpoint:awg(v1,h=str)",
            Self::EndpointWireGuardWithAwg => "endpoint:wireguard(awg-v1)",
            Self::OutboundAwgFull => "outbound:awg(full)",
            Self::OutboundAwgV1 => "outbound:awg(v1)",
            Self::EndpointWireGuardPlain => "endpoint:wireguard(plain)",
        }
    }
}

fn parse_ini_sections(ini: &str) -> (HashMap<String, String>, HashMap<String, String>) {
    let mut iface = HashMap::new();
    let mut peer = HashMap::new();
    let mut section = "";
    for raw_line in ini.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.eq_ignore_ascii_case("[interface]") {
            section = "i";
            continue;
        }
        if line.eq_ignore_ascii_case("[peer]") {
            section = "p";
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let map = if section == "p" { &mut peer } else { &mut iface };
            map.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    (iface, peer)
}

fn has_awg_params(iface: &HashMap<String, String>) -> bool {
    const AWG_KEYS: &[&str] = &[
        "jc", "jmin", "jmax", "s1", "s2", "s3", "s4", "h1", "h2", "h3", "h4", "i1", "i2", "i3",
        "i4", "i5",
    ];
    AWG_KEYS.iter().any(|k| iface.get(*k).map(|v| !v.trim().is_empty()).unwrap_or(false))
}

fn split_csv_or_lines(raw: &str) -> Vec<String> {
    raw.split(['\n', '\r', ',', ';'])
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .collect()
}

fn insert_awg_fields(
    obj: &mut Map<String, Value>,
    iface: &HashMap<String, String>,
    include_extended: bool,
    force_h_string: bool,
) {
    let pad_keys: &[&str] = if include_extended {
        &["jc", "jmin", "jmax", "s1", "s2", "s3", "s4"]
    } else {
        &["jc", "jmin", "jmax", "s1", "s2"]
    };
    for key in pad_keys {
        if let Some(n) = iface.get(*key).and_then(|v| v.parse::<u64>().ok()) {
            obj.insert((*key).into(), json!(n));
        }
    }
    for key in ["h1", "h2", "h3", "h4"] {
        if let Some(val) = iface.get(key).filter(|s| !s.is_empty()) {
            if force_h_string {
                obj.insert(key.into(), json!(val));
            } else if let Ok(n) = val.parse::<u64>() {
                obj.insert(key.into(), json!(n));
            } else {
                obj.insert(key.into(), json!(val));
            }
        }
    }
    if include_extended {
        for key in ["i1", "i2", "i3", "i4", "i5"] {
            if let Some(val) = iface.get(key).filter(|s| !s.is_empty()) {
                obj.insert(key.into(), json!(val));
            }
        }
    }
}

fn ini_to_singbox_target(ini: &str, schema: AwgSchemaKind, psk_field: &str) -> Result<(Vec<Value>, Vec<Value>), String> {
    let (iface, peer) = parse_ini_sections(ini);
    let priv_key = iface.get("privatekey").ok_or("AWG: отсутствует PrivateKey")?;
    let pub_key = peer.get("publickey").ok_or("AWG: отсутствует PublicKey")?;
    let ep = peer.get("endpoint").ok_or("AWG: отсутствует Endpoint")?;
    let (host, port_s) = split_host_port(ep).ok_or("AWG: некорректный Endpoint host:port")?;
    let port = port_s.parse::<u16>().unwrap_or(51820);
    let addrs: Vec<String> = iface
        .get("address")
        .map(|a| a.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
        .filter(|v: &Vec<String>| !v.is_empty())
        .unwrap_or_else(|| vec!["10.0.0.2/32".to_string()]);
    let mtu = iface.get("mtu").and_then(|s| s.parse::<u64>().ok()).unwrap_or(1360);
    let allowed: Vec<String> = peer
        .get("allowedips")
        .map(|a| a.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
        .filter(|v: &Vec<String>| !v.is_empty())
        .unwrap_or_else(|| vec!["0.0.0.0/0".to_string()]);
    let keepalive = peer.get("persistentkeepalive").and_then(|s| s.parse::<u64>().ok()).unwrap_or(25);

    match schema {
        AwgSchemaKind::OutboundAwgFull | AwgSchemaKind::OutboundAwgV1 => {
            let mut ob = Map::new();
            ob.insert("type".into(), json!("awg"));
            ob.insert("tag".into(), json!("vpn-out"));
            ob.insert("server".into(), json!(host));
            ob.insert("server_port".into(), json!(port));
            ob.insert("local_address".into(), json!(addrs));
            ob.insert("private_key".into(), json!(priv_key));
            ob.insert("peer_public_key".into(), json!(pub_key));
            ob.insert("mtu".into(), json!(mtu));
            if let Some(psk) = peer.get("presharedkey").filter(|s| !s.is_empty()) {
                ob.insert(psk_field.into(), json!(psk));
            }
            insert_awg_fields(&mut ob, &iface, matches!(schema, AwgSchemaKind::OutboundAwgFull), false);
            Ok((Vec::new(), vec![Value::Object(ob)]))
        }
        _ => {
            let kind = match schema {
                AwgSchemaKind::EndpointWireGuardPlain | AwgSchemaKind::EndpointWireGuardWithAwg => "wireguard",
                _ => "awg",
            };
            let mut peer_obj = json!({
                "address": host, "port": port, "public_key": pub_key,
                "allowed_ips": allowed, "persistent_keepalive_interval": keepalive,
            });
            if let Some(psk) = peer.get("presharedkey").filter(|s| !s.is_empty()) {
                peer_obj[psk_field] = json!(psk);
            }
            let mut ep_obj = Map::new();
            ep_obj.insert("type".into(), json!(kind));
            ep_obj.insert("tag".into(), json!("vpn-out"));
            ep_obj.insert("mtu".into(), json!(mtu));
            ep_obj.insert("address".into(), json!(addrs));
            ep_obj.insert("private_key".into(), json!(priv_key));
            ep_obj.insert("peers".into(), json!([peer_obj]));
            match schema {
                AwgSchemaKind::EndpointAwgFull => insert_awg_fields(&mut ep_obj, &iface, true, false),
                AwgSchemaKind::EndpointAwgFullStrH => insert_awg_fields(&mut ep_obj, &iface, true, true),
                AwgSchemaKind::EndpointAwgV1 => insert_awg_fields(&mut ep_obj, &iface, false, false),
                AwgSchemaKind::EndpointAwgV1StrH => insert_awg_fields(&mut ep_obj, &iface, false, true),
                AwgSchemaKind::EndpointWireGuardWithAwg => insert_awg_fields(&mut ep_obj, &iface, false, false),
                AwgSchemaKind::EndpointWireGuardPlain => {}
                _ => {}
            }
            Ok((vec![Value::Object(ep_obj)], Vec::new()))
        }
    }
}

fn build_singbox_config(
    cfg: &AmneziaSettings,
    userdata_dir: &Path,
    endpoints: Vec<Value>,
    mut outbounds: Vec<Value>,
    socks_port: u16,
) -> Value {
    let log_file = vpn_log_path(userdata_dir);
    outbounds.push(json!({ "type": "direct", "tag": "direct" }));
    outbounds.push(json!({ "type": "block", "tag": "block" }));

    let mut inbounds = vec![json!({
        "type": "mixed",
        "tag": "mixed-in",
        "listen": "127.0.0.1",
        "listen_port": socks_port,
        "set_system_proxy": false
    })];
    if cfg.route_mode == VpnRouteMode::Tun {
        let mut tun = json!({
            "type": "tun",
            "tag": "tun-in",
            "interface_name": "asrx-tun0",
            "address": ["172.19.0.1/30"],
            "mtu": 1400,
            "auto_route": true,
            "strict_route": cfg.tun_strict_route,
            "stack": if cfg.tun_stack.is_empty() { "mixed" } else { cfg.tun_stack.as_str() }
        });
        if cfg.bypass_lan {
            tun["route_exclude_address"] = json!(["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16"]);
        }
        inbounds.push(tun);
    }

    let dns_block = match cfg.dns_mode.as_str() {
        "system" => json!({ "servers": [{ "tag": "dns-direct", "type": "local" }] }),
        "udp" => json!({
            "servers": [
                { "tag": "dns-direct", "type": "local" },
                { "tag": "dns-remote", "type": "udp", "server": "8.8.8.8", "server_port": 53, "detour": "vpn-out" }
            ],
            "final": "dns-remote"
        }),
        _ => json!({
            "servers": [
                { "tag": "dns-direct", "type": "local" },
                { "tag": "dns-remote", "type": "https", "server": "1.1.1.1", "server_port": 443, "path": "/dns-query", "detour": "vpn-out" }
            ],
            "final": "dns-remote"
        }),
    };

    let mut rules = vec![json!({ "action": "sniff" }), json!({ "protocol": "dns", "action": "hijack-dns" })];
    if cfg.bypass_lan {
        rules.push(json!({ "ip_is_private": true, "outbound": "direct" }));
    }
    let direct_domains = split_csv_or_lines(&cfg.custom_direct_domains);
    if !direct_domains.is_empty() {
        rules.push(json!({ "domain_suffix": direct_domains, "outbound": "direct" }));
    }
    let proxy_domains = split_csv_or_lines(&cfg.custom_proxy_domains);
    if !proxy_domains.is_empty() {
        rules.push(json!({ "domain_suffix": proxy_domains, "outbound": "vpn-out" }));
    }
    if cfg.routing_scope == VpnRoutingScope::BypassRuLan {
        rules.push(json!({
            "domain_suffix": [".ru", ".xn--p1ai", ".su", ".by", ".kz"],
            "outbound": "direct"
        }));
    }
    let final_out = if cfg.routing_scope == VpnRoutingScope::ProxyListOnly {
        "direct"
    } else {
        "vpn-out"
    };

    let mut root = json!({
        "log": { "level": "info", "output": log_file.to_string_lossy().to_string(), "timestamp": true },
        "dns": dns_block,
        "inbounds": inbounds,
        "outbounds": outbounds,
        "route": {
            "auto_detect_interface": true,
            "default_domain_resolver": "dns-direct",
            "rules": rules,
            "final": final_out
        },
        "experimental": {
            "clash_api": { "external_controller": format!("127.0.0.1:{}", socks_port.saturating_add(4)) }
        }
    });
    if !endpoints.is_empty() {
        root["endpoints"] = Value::Array(endpoints);
    }
    root
}

fn validate_with_binary(bin_path: &Path, conf_path: &Path) -> Result<(), String> {
    let mut cmd = Command::new(bin_path);
    cmd.args(["check", "-c"])
        .arg(conf_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("не удалось запустить проверку amnezia-box check: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let msg = strip_ansi(if !stderr.is_empty() { &stderr } else { &stdout });
    Err(msg.chars().take(280).collect())
}

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for nc in chars.by_ref() {
                if ('@'..='~').contains(&nc) { break; }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn append_check_log(userdata_dir: &Path, lines: &[String]) {
    let path = userdata_dir.join("vpn").join("amnezia-box-check.log");
    if let Ok(mut f) = fs::File::create(&path) {
        let _ = writeln!(f, "{}", lines.join("\n"));
    }
}

/// Builds and validates `UserData/vpn/amnezia-box.json` from the active VPN profile.
pub fn prepare_amnezia_box_conf(
    userdata_dir: &Path,
    bin_path: &Path,
) -> Result<(PathBuf, u16, String, VpnRouteMode), String> {
    let cfg: AmneziaSettings = load_section(userdata_dir, VPN_SETTINGS_FILE, "amnezia");
    let entries = load_vpn_entries(userdata_dir);
    let entry = entries
        .iter()
        .find(|e| !cfg.active_config_id.trim().is_empty() && e.id == cfg.active_config_id)
        .or_else(|| entries.first())
        .ok_or_else(|| "Нет VPN-профилей — добавьте конфиг в Настройки → VPN / Tor".to_string())?;

    let socks_port = if cfg.local_socks_port < 1024 { 10808 } else { cfg.local_socks_port };
    let vpn_dir = userdata_dir.join("vpn");
    fs::create_dir_all(&vpn_dir).map_err(|e| format!("Не удалось создать папку vpn: {e}"))?;
    let conf_path = vpn_dir.join("amnezia-box.json");

    let raw = entry.raw_config.trim();
    let mut ini_opt: Option<String> = None;
    let mut outbound_opt: Option<Value> = None;
    let mut raw_full_json: Option<Value> = None;

    if raw.starts_with("vpn://") {
        let p = decode_amnezia_vpn_payload(raw)?;
        ini_opt = p.ini;
        if let Some(j) = p.xray_or_singbox {
            if j.get("inbounds").is_some() && (j.get("outbounds").is_some() || j.get("endpoints").is_some()) {
                raw_full_json = Some(j);
            } else {
                outbound_opt = Some(xray_json_to_singbox_outbound(&j)?);
            }
        }
    } else if raw.starts_with('{') {
        let j: Value = serde_json::from_str(raw).map_err(|e| format!("JSON error: {e}"))?;
        if j.get("inbounds").is_some() && (j.get("outbounds").is_some() || j.get("endpoints").is_some()) {
            raw_full_json = Some(j);
        } else if j.get("type").is_some() {
            let mut ob = j;
            ob["tag"] = json!("vpn-out");
            outbound_opt = Some(ob);
        } else {
            outbound_opt = Some(xray_json_to_singbox_outbound(&j)?);
        }
    } else if raw.to_ascii_lowercase().starts_with("vless://") {
        outbound_opt = Some(parse_vless_uri_to_outbound(raw)?);
    } else if raw.to_ascii_lowercase().starts_with("vmess://") {
        outbound_opt = Some(parse_vmess_uri_to_outbound(raw)?);
    } else if raw.to_ascii_lowercase().starts_with("trojan://") {
        outbound_opt = Some(parse_trojan_uri_to_outbound(raw)?);
    } else if raw.to_ascii_lowercase().starts_with("ss://") {
        outbound_opt = Some(parse_ss_uri_to_outbound(raw)?);
    } else if raw.to_ascii_lowercase().starts_with("hy2://") || raw.to_ascii_lowercase().starts_with("hysteria2://") {
        outbound_opt = Some(parse_hy2_uri_to_outbound(raw)?);
    } else {
        ini_opt = Some(raw.to_string());
    }

    if let Some(mut full_json) = raw_full_json {
        if let Some(arr) = full_json.get_mut("inbounds").and_then(Value::as_array_mut) {
            if let Some(first) = arr.first_mut() {
                first["listen"] = json!("127.0.0.1");
                first["listen_port"] = json!(socks_port);
            }
        }
        fs::write(&conf_path, serde_json::to_string_pretty(&full_json).unwrap_or_default())
            .map_err(|e| format!("Не удалось записать amnezia-box.json: {e}"))?;
        return Ok((conf_path, socks_port, entry.name.clone(), cfg.route_mode));
    }

    if let Some(mut ini) = ini_opt {
        if let Some(ep) = extract_config_endpoint(&ini) {
            if let Some(resolved) = resolve_endpoint_via_doh_blocking(&ep) {
                ini = replace_endpoint_in_config(&ini, &resolved);
            }
        }
        let (iface, peer) = parse_ini_sections(&ini);
        let is_awg = has_awg_params(&iface);
        let has_psk = peer.get("presharedkey").map(|s| !s.trim().is_empty()).unwrap_or(false);
        let psk_fields: &[&str] = if has_psk { &["preshared_key", "pre_shared_key"] } else { &["preshared_key"] };
        let candidates: &[AwgSchemaKind] = if is_awg {
            &[
                AwgSchemaKind::EndpointAwgFull,
                AwgSchemaKind::EndpointAwgFullStrH,
                AwgSchemaKind::EndpointAwgV1,
                AwgSchemaKind::EndpointAwgV1StrH,
                AwgSchemaKind::EndpointWireGuardWithAwg,
                AwgSchemaKind::OutboundAwgFull,
                AwgSchemaKind::OutboundAwgV1,
            ]
        } else {
            &[AwgSchemaKind::EndpointWireGuardPlain]
        };

        let mut check_log = Vec::new();
        for schema in candidates {
            for psk_field in psk_fields {
                let (eps, obs) = ini_to_singbox_target(&ini, *schema, psk_field)?;
                let doc = build_singbox_config(&cfg, userdata_dir, eps, obs, socks_port);
                fs::write(&conf_path, serde_json::to_string_pretty(&doc).unwrap_or_default())
                    .map_err(|e| format!("Не удалось записать amnezia-box.json: {e}"))?;
                match validate_with_binary(bin_path, &conf_path) {
                    Ok(()) => {
                        check_log.push(format!("[OK] selected schema {} (psk={psk_field})", schema.label()));
                        append_check_log(userdata_dir, &check_log);
                        return Ok((conf_path, socks_port, entry.name.clone(), cfg.route_mode));
                    }
                    Err(reason) => {
                        check_log.push(format!("[FAIL] {} (psk={psk_field}): {reason}", schema.label()));
                        if !reason.contains("unknown field") || !reason.contains("shared_key") {
                            break;
                        }
                    }
                }
            }
        }
        append_check_log(userdata_dir, &check_log);
        let summary = check_log.join(" | ");
        let _ = fs::write(vpn_log_path(userdata_dir), format!("CHECK FAILED:\n{}\n", check_log.join("\n")));
        if is_awg {
            return Err(format!(
                "amnezia-box не принял ни одну AWG-схему (откат на обычный WireGuard отключён, чтобы не терять обфускацию): {summary}"
            ));
        }
        return Err(format!("Ошибка проверки amnezia-box.json: {summary}"));
    }

    if let Some(ob) = outbound_opt {
        let doc = build_singbox_config(&cfg, userdata_dir, Vec::new(), vec![ob], socks_port);
        fs::write(&conf_path, serde_json::to_string_pretty(&doc).unwrap_or_default())
            .map_err(|e| format!("Не удалось записать amnezia-box.json: {e}"))?;
        return Ok((conf_path, socks_port, entry.name.clone(), cfg.route_mode));
    }

    Err("Не удалось подготовить конфигурацию amnezia-box для выбранного профиля".to_string())
}
