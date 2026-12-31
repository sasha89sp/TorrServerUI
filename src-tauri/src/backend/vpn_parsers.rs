//! Multi-protocol VPN profile parser and sing-box/amnezia-box outbound translator.
//! Supports: AWG/WG `.conf`, `vpn://` (AWG, WG, Xray/VLESS, sing-box JSON),
//! `vless://`, `vmess://`, `trojan://`, `ss://`, `hy2://`/`hysteria2://`, and raw sing-box JSON.

use std::collections::HashMap;

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use serde_json::{json, Map, Value};
use torrserver_core::vpn::{extract_config_endpoint, parse_amnezia_import, AmneziaConfigEntry};
use url::Url;

use crate::backend::awg_config::decode_amnezia_vpn_payload;

fn decode_b64_any(raw: &str) -> Option<Vec<u8>> {
    let t = raw.trim();
    URL_SAFE_NO_PAD
        .decode(t)
        .or_else(|_| URL_SAFE.decode(t))
        .or_else(|_| STANDARD_NO_PAD.decode(t))
        .or_else(|_| STANDARD.decode(t))
        .ok()
}

fn parse_query_map(url: &Url) -> HashMap<String, String> {
    url.query_pairs().map(|(k, v)| (k.to_ascii_lowercase(), v.to_string())).collect()
}

fn url_fragment_name(url: &Url, fallback: String) -> String {
    url.fragment().map(|f| percent_decode_lossy(f).trim().to_string()).filter(|s| !s.is_empty()).unwrap_or(fallback)
}

fn percent_decode_lossy(input: &str) -> String {
    let mut bytes = Vec::with_capacity(input.len());
    let raw = input.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' && i + 2 < raw.len() {
            if let Ok(hex) = std::str::from_utf8(&raw[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    bytes.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        bytes.push(if raw[i] == b'+' { b' ' } else { raw[i] });
        i += 1;
    }
    String::from_utf8_lossy(&bytes).to_string()
}

fn detect_ini_tag(ini: &str) -> &'static str {
    for line in ini.lines() {
        let low = line.trim().to_ascii_lowercase();
        if let Some((k, _)) = low.split_once('=') {
            if matches!(
                k.trim(),
                "jc" | "jmin" | "jmax" | "s1" | "s2" | "s3" | "s4" | "h1" | "h2" | "h3" | "h4" | "i1" | "i2"
            ) {
                return "AWG";
            }
        }
    }
    "WG"
}

fn make_entry(
    prefix: &str,
    next_priority: u8,
    name: String,
    endpoint: String,
    raw_config: String,
    source_kind: &str,
) -> AmneziaConfigEntry {
    let id = format!(
        "{prefix}-{:x}-{}",
        chrono::Utc::now().timestamp_millis(),
        next_priority
    );
    AmneziaConfigEntry {
        id,
        name,
        priority: next_priority.max(1),
        endpoint,
        raw_config,
        source_kind: source_kind.to_string(),
    }
}

/// Parses any supported VPN config string (`.conf`, `vpn://`, `vless://`, `vmess://`,
/// `trojan://`, `ss://`, `hy2://`, `hysteria2://`, or `sing-box` JSON).
pub fn parse_universal_vpn_import(
    raw_input: &str,
    suggested_name: Option<&str>,
    next_priority: u8,
) -> Result<AmneziaConfigEntry, String> {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return Err("Вставьте конфиг (.conf, vpn://, vless://, hy2://, trojan://, ss://, vmess:// или JSON)".to_string());
    }
    let custom_name = suggested_name.map(str::trim).filter(|s| !s.is_empty()).map(ToOwned::to_owned);

    if trimmed.starts_with("vpn://") {
        let payload = decode_amnezia_vpn_payload(trimmed)?;
        if let Some(ref ini) = payload.ini {
            let ep = extract_config_endpoint(ini).unwrap_or_else(|| "amnezia-awg".to_string());
            let tag = detect_ini_tag(ini).to_lowercase();
            let def_name = payload.description.clone().filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("{} #{next_priority} ({})", tag.to_uppercase(), ep));
            return Ok(make_entry("vpn", next_priority, custom_name.unwrap_or(def_name), ep, trimmed.to_string(), &format!("vpn_{tag}")));
        }
        if let Some(ref xray_json) = payload.xray_or_singbox {
            let ep = extract_endpoint_from_json_val(xray_json).unwrap_or_else(|| "xray-vless".to_string());
            let proto = detect_json_protocol_label(xray_json);
            let def_name = payload.description.clone().filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("{proto} #{next_priority} ({ep})"));
            return Ok(make_entry("vpn", next_priority, custom_name.unwrap_or(def_name), ep, trimmed.to_string(), &format!("vpn_{}", proto.to_ascii_lowercase())));
        }
        return Err("Внутри vpn:// не найдено поддерживаемых контейнеров (AWG / WG / Xray / sing-box)".to_string());
    }

    if trimmed.starts_with('{') {
        let val: Value = serde_json::from_str(trimmed)
            .map_err(|e| format!("Некорректный JSON конфиг sing-box/amnezia-box: {e}"))?;
        let ep = extract_endpoint_from_json_val(&val).unwrap_or_else(|| "sing-box".to_string());
        let proto = detect_json_protocol_label(&val);
        return Ok(make_entry("json", next_priority, custom_name.unwrap_or_else(|| format!("{proto} #{next_priority} ({ep})")), ep, trimmed.to_string(), &format!("json_{}", proto.to_ascii_lowercase())));
    }

    if let Some(rest) = trimmed.strip_prefix("vmess://") {
        let bytes = decode_b64_any(rest).ok_or_else(|| "Неверный base64 в vmess://".to_string())?;
        let v: Value = serde_json::from_slice(&bytes)
            .map_err(|e| format!("Некорректный JSON внутри vmess://: {e}"))?;
        let add = v.get("add").and_then(Value::as_str).unwrap_or("").trim();
        let port = v.get("port").and_then(|p| p.as_u64().or_else(|| p.as_str().and_then(|s| s.parse().ok()))).unwrap_or(443);
        if add.is_empty() {
            return Err("В vmess:// не найден адрес сервера (add)".to_string());
        }
        let ps = v.get("ps").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let ep = format!("{add}:{port}");
        let name = custom_name.or(if ps.is_empty() { None } else { Some(ps) })
            .unwrap_or_else(|| format!("VMess #{next_priority} ({add})"));
        return Ok(make_entry("vmess", next_priority, name, ep, trimmed.to_string(), "vmess"));
    }

    for (scheme, kind, label) in [
        ("vless://", "vless", "VLESS"),
        ("trojan://", "trojan", "Trojan"),
        ("hy2://", "hy2", "Hysteria2"),
        ("hysteria2://", "hy2", "Hysteria2"),
    ] {
        if trimmed.to_ascii_lowercase().starts_with(scheme) {
            let url = Url::parse(trimmed).map_err(|e| format!("Неверная ссылка {label}: {e}"))?;
            let host = url.host_str().ok_or_else(|| format!("В ссылке {label} не указан хост"))?;
            let port = url.port().unwrap_or(443);
            let ep = format!("{host}:{port}");
            let name = custom_name.unwrap_or_else(|| url_fragment_name(&url, format!("{label} #{next_priority} ({host})")));
            return Ok(make_entry(kind, next_priority, name, ep, trimmed.to_string(), kind));
        }
    }

    if trimmed.to_ascii_lowercase().starts_with("ss://") {
        let out = parse_ss_uri_to_outbound(trimmed)?;
        let srv = out.get("server").and_then(Value::as_str).unwrap_or("ss");
        let port = out.get("server_port").and_then(Value::as_u64).unwrap_or(443);
        let ep = format!("{srv}:{port}");
        let frag = trimmed.split('#').nth(1).map(percent_decode_lossy).unwrap_or_default();
        let name = custom_name
            .or_else(|| if frag.trim().is_empty() { None } else { Some(frag.trim().to_string()) })
            .unwrap_or_else(|| format!("SS #{next_priority} ({srv})"));
        return Ok(make_entry("ss", next_priority, name, ep, trimmed.to_string(), "ss"));
    }

    let mut entry = parse_amnezia_import(trimmed, custom_name.as_deref(), next_priority)?;
    if entry.source_kind == "conf" && detect_ini_tag(&entry.raw_config) == "WG" {
        entry.source_kind = "wg".to_string();
    }
    Ok(entry)
}

fn map_proto_str(t: &str) -> Option<&'static str> {
    match t {
        "vless" => Some("VLESS"),
        "vmess" => Some("VMESS"),
        "trojan" => Some("TROJAN"),
        "shadowsocks" => Some("SS"),
        "hysteria2" => Some("HY2"),
        "awg" => Some("AWG"),
        "wireguard" => Some("WG"),
        _ => None,
    }
}

fn detect_json_protocol_label(v: &Value) -> &'static str {
    if let Some(t) = v.pointer("/endpoints/0/type").and_then(Value::as_str).and_then(map_proto_str) {
        return t;
    }
    if let Some(arr) = v.get("outbounds").and_then(Value::as_array) {
        for ob in arr {
            if let Some(lbl) = ob.get("type").or_else(|| ob.get("protocol")).and_then(Value::as_str).and_then(map_proto_str) {
                return lbl;
            }
        }
    }
    v.get("type").or_else(|| v.get("protocol")).and_then(Value::as_str).and_then(map_proto_str).unwrap_or("JSON")
}

fn extract_endpoint_from_json_val(v: &Value) -> Option<String> {
    if let Some(arr) = v.get("endpoints").and_then(Value::as_array) {
        if let Some(peer) = arr.first().and_then(|e| e.get("peers")).and_then(Value::as_array).and_then(|p| p.first()) {
            if let (Some(a), Some(p)) = (peer.get("address").and_then(Value::as_str), peer.get("port").and_then(Value::as_u64)) {
                return Some(format!("{a}:{p}"));
            }
        }
    }
    if let Some(arr) = v.get("outbounds").and_then(Value::as_array) {
        for ob in arr {
            if let (Some(s), Some(p)) = (ob.get("server").and_then(Value::as_str), ob.get("server_port").and_then(Value::as_u64)) {
                return Some(format!("{s}:{p}"));
            }
            if let Some(vnext) = ob.pointer("/settings/vnext/0") {
                if let (Some(a), Some(p)) = (vnext.get("address").and_then(Value::as_str), vnext.get("port").and_then(Value::as_u64)) {
                    return Some(format!("{a}:{p}"));
                }
            }
        }
    }
    if let (Some(s), Some(p)) = (v.get("server").and_then(Value::as_str), v.get("server_port").and_then(Value::as_u64)) {
        return Some(format!("{s}:{p}"));
    }
    None
}

fn build_tls_from_query(q: &HashMap<String, String>, default_sni: &str, force_tls: bool) -> Option<Value> {
    let sec = q.get("security").map(|s| s.to_ascii_lowercase()).unwrap_or_else(|| if force_tls { "tls".into() } else { "none".into() });
    if sec == "none" || (sec.is_empty() && !force_tls) {
        return None;
    }
    let sni = q.get("sni").filter(|s| !s.is_empty()).map(String::as_str).unwrap_or(default_sni);
    let mut tls = json!({
        "enabled": true,
        "server_name": sni,
    });
    if q.get("allowinsecure").or_else(|| q.get("insecure")).map(|v| v == "1" || v == "true").unwrap_or(false) {
        tls["insecure"] = json!(true);
    }
    if let Some(alpn_raw) = q.get("alpn").filter(|s| !s.trim().is_empty()) {
        let list: Vec<String> = alpn_raw
            .split([',', ';'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        if !list.is_empty() {
            tls["alpn"] = json!(list);
        }
    }
    if let Some(fp) = q.get("fp").filter(|s| !s.is_empty()) {
        tls["utls"] = json!({ "enabled": true, "fingerprint": fp });
    }
    if sec == "reality" {
        let pbk = q.get("pbk").map(String::as_str).unwrap_or("");
        let sid = q.get("sid").map(String::as_str).unwrap_or("");
        tls["reality"] = json!({
            "enabled": true,
            "public_key": pbk,
            "short_id": sid,
        });
        if tls.get("utls").is_none() {
            tls["utls"] = json!({ "enabled": true, "fingerprint": "chrome" });
        }
    }
    Some(tls)
}

fn build_transport_from_query(q: &HashMap<String, String>) -> Option<Value> {
    let kind = q.get("type").map(|s| s.to_ascii_lowercase()).unwrap_or_default();
    match kind.as_str() {
        "ws" => {
            let mut tr = json!({ "type": "ws" });
            if let Some(p) = q.get("path").filter(|s| !s.is_empty()) {
                tr["path"] = json!(p);
            }
            if let Some(h) = q.get("host").filter(|s| !s.is_empty()) {
                tr["headers"] = json!({ "Host": h });
            }
            Some(tr)
        }
        "grpc" => Some(json!({
            "type": "grpc",
            "service_name": q.get("servicename").or_else(|| q.get("service_name")).map(String::as_str).unwrap_or(""),
        })),
        "httpupgrade" => Some(json!({
            "type": "httpupgrade",
            "host": q.get("host").map(String::as_str).unwrap_or(""),
            "path": q.get("path").map(String::as_str).unwrap_or("/"),
        })),
        "tcp" | "http" => {
            let header_type = q.get("headertype").map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            if kind == "http" || header_type == "http" {
                let path = q.get("path").filter(|s| !s.is_empty()).map(String::as_str).unwrap_or("/");
                let mut tr = json!({ "type": "http", "path": path });
                if let Some(h) = q.get("host").filter(|s| !s.is_empty()) {
                    let hosts: Vec<String> = h.split(',').map(str::trim).filter(|s| !s.is_empty()).map(ToOwned::to_owned).collect();
                    if !hosts.is_empty() {
                        tr["host"] = json!(hosts);
                    }
                }
                Some(tr)
            } else {
                None
            }
        }
        _ => None,
    }
}

pub fn parse_vless_uri_to_outbound(uri: &str) -> Result<Value, String> {
    let url = Url::parse(uri.trim()).map_err(|e| format!("VLESS parse error: {e}"))?;
    let host = url.host_str().ok_or("VLESS: missing host")?;
    let port = url.port().unwrap_or(443);
    let uuid = url.username();
    if uuid.is_empty() {
        return Err("VLESS: missing UUID".to_string());
    }
    let q = parse_query_map(&url);
    if let Some(kind) = q.get("type").map(|s| s.to_ascii_lowercase()) {
        if kind == "xhttp" || kind == "splithttp" {
            return Err(format!("VLESS transport '{kind}' не поддерживается встроенным ядром sing-box/amnezia-box"));
        }
    }
    let mut obj = Map::new();
    obj.insert("type".into(), json!("vless"));
    obj.insert("tag".into(), json!("vpn-out"));
    obj.insert("server".into(), json!(host));
    obj.insert("server_port".into(), json!(port));
    obj.insert("uuid".into(), json!(uuid));
    obj.insert("packet_encoding".into(), json!("xudp"));
    if let Some(flow_raw) = q.get("flow").filter(|s| !s.trim().is_empty()) {
        let flow = crate::backend::vpn_xray::normalize_vless_flow(flow_raw);
        if !flow.is_empty() {
            obj.insert("flow".into(), json!(flow));
        }
    }
    if let Some(tls) = build_tls_from_query(&q, host, false) {
        obj.insert("tls".into(), tls);
    }
    if let Some(tr) = build_transport_from_query(&q) {
        obj.insert("transport".into(), tr);
    }
    Ok(Value::Object(obj))
}

pub fn summarize_outbound_diag(ob: &Value) -> String {
    let typ = ob.get("type").and_then(Value::as_str).unwrap_or("?");
    let srv = ob.get("server").and_then(Value::as_str).unwrap_or("?");
    let port = ob.get("server_port").and_then(Value::as_u64).unwrap_or(0);
    let sec = if ob.pointer("/tls/reality/enabled").and_then(Value::as_bool) == Some(true) {
        "reality"
    } else if ob.pointer("/tls/enabled").and_then(Value::as_bool) == Some(true) {
        "tls"
    } else {
        "none"
    };
    let sni = ob.pointer("/tls/server_name").and_then(Value::as_str).unwrap_or("-");
    let tr = ob.pointer("/transport/type").and_then(Value::as_str).unwrap_or("tcp");
    let flow = ob.get("flow").and_then(Value::as_str).unwrap_or("-");
    let alpn = ob
        .pointer("/tls/alpn")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(","))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "-".to_string());
    format!("type={typ}, server={srv}:{port}, sec={sec}, sni={sni}, tr={tr}, alpn={alpn}, flow={flow}")
}

pub fn parse_vmess_uri_to_outbound(uri: &str) -> Result<Value, String> {
    let b64 = uri.trim().strip_prefix("vmess://").ok_or("VMess prefix missing")?;
    let bytes = decode_b64_any(b64).ok_or("VMess: invalid base64")?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| format!("VMess JSON error: {e}"))?;
    let host = v.get("add").and_then(Value::as_str).unwrap_or("").trim();
    let port = v.get("port").and_then(|p| p.as_u64().or_else(|| p.as_str().and_then(|s| s.parse().ok()))).unwrap_or(443);
    let uuid = v.get("id").and_then(Value::as_str).unwrap_or("").trim();
    if host.is_empty() || uuid.is_empty() {
        return Err("VMess: missing add/id".to_string());
    }
    let mut obj = Map::new();
    obj.insert("type".into(), json!("vmess"));
    obj.insert("tag".into(), json!("vpn-out"));
    obj.insert("server".into(), json!(host));
    obj.insert("server_port".into(), json!(port));
    obj.insert("uuid".into(), json!(uuid));
    obj.insert("security".into(), json!(v.get("scy").and_then(Value::as_str).unwrap_or("auto")));
    let aid = v.get("aid").and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0);
    obj.insert("alter_id".into(), json!(aid));
    if v.get("tls").and_then(Value::as_str) == Some("tls") {
        let sni = v.get("sni").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(host);
        obj.insert("tls".into(), json!({ "enabled": true, "server_name": sni }));
    }
    let net = v.get("net").and_then(Value::as_str).unwrap_or("tcp");
    if net == "ws" {
        let path = v.get("path").and_then(Value::as_str).unwrap_or("/");
        let h = v.get("host").and_then(Value::as_str).unwrap_or("");
        obj.insert("transport".into(), json!({ "type": "ws", "path": path, "headers": { "Host": h } }));
    } else if net == "grpc" {
        obj.insert("transport".into(), json!({ "type": "grpc", "service_name": v.get("path").and_then(Value::as_str).unwrap_or("") }));
    }
    Ok(Value::Object(obj))
}

pub fn parse_trojan_uri_to_outbound(uri: &str) -> Result<Value, String> {
    let url = Url::parse(uri.trim()).map_err(|e| format!("Trojan parse error: {e}"))?;
    let host = url.host_str().ok_or("Trojan: missing host")?;
    let port = url.port().unwrap_or(443);
    let raw_user = percent_decode_lossy(url.username());
    let pass = match url.password().map(percent_decode_lossy) {
        Some(p) if !p.is_empty() => format!("{raw_user}:{p}"),
        _ => raw_user,
    };
    let q = parse_query_map(&url);
    let mut obj = Map::new();
    obj.insert("type".into(), json!("trojan"));
    obj.insert("tag".into(), json!("vpn-out"));
    obj.insert("server".into(), json!(host));
    obj.insert("server_port".into(), json!(port));
    obj.insert("password".into(), json!(pass));
    if let Some(tls) = build_tls_from_query(&q, host, true) {
        obj.insert("tls".into(), tls);
    }
    if let Some(tr) = build_transport_from_query(&q) {
        obj.insert("transport".into(), tr);
    }
    Ok(Value::Object(obj))
}

pub fn parse_hy2_uri_to_outbound(uri: &str) -> Result<Value, String> {
    let norm = if uri.trim().to_ascii_lowercase().starts_with("hy2://") {
        format!("hysteria2://{}", &uri.trim()[6..])
    } else {
        uri.trim().to_string()
    };
    let url = Url::parse(&norm).map_err(|e| format!("Hysteria2 parse error: {e}"))?;
    let host = url.host_str().ok_or("Hysteria2: missing host")?;
    let port = url.port().unwrap_or(443);
    let raw_user = percent_decode_lossy(url.username());
    let pass = match url.password().map(percent_decode_lossy) {
        Some(p) if !p.is_empty() => format!("{raw_user}:{p}"),
        _ => raw_user,
    };
    let q = parse_query_map(&url);
    let mut obj = Map::new();
    obj.insert("type".into(), json!("hysteria2"));
    obj.insert("tag".into(), json!("vpn-out"));
    obj.insert("server".into(), json!(host));
    obj.insert("server_port".into(), json!(port));
    obj.insert("password".into(), json!(pass));
    if let Some(tls) = build_tls_from_query(&q, host, true) {
        obj.insert("tls".into(), tls);
    }
    if let Some(obfs) = q.get("obfs").filter(|s| !s.is_empty()) {
        obj.insert("obfs".into(), json!({
            "type": obfs,
            "password": q.get("obfs-password").map(String::as_str).unwrap_or(""),
        }));
    }
    Ok(Value::Object(obj))
}

pub fn parse_ss_uri_to_outbound(uri: &str) -> Result<Value, String> {
    let body = uri.trim().strip_prefix("ss://").ok_or("SS prefix missing")?;
    let no_frag = body.split('#').next().unwrap_or("").split('?').next().unwrap_or("");
    let (method, password, host, port) = if let Some((left, right)) = no_frag.rsplit_once('@') {
        let decoded = decode_b64_any(left)
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_else(|| percent_decode_lossy(left));
        let (m, p) = decoded.split_once(':').ok_or("SS: invalid method:password")?;
        let (h, pt) = right.rsplit_once(':').ok_or("SS: invalid host:port")?;
        (m.to_string(), p.to_string(), h.trim_matches(['[', ']']).to_string(), pt.parse::<u16>().unwrap_or(443))
    } else {
        let decoded = decode_b64_any(no_frag)
            .and_then(|b| String::from_utf8(b).ok())
            .ok_or("SS: invalid legacy base64")?;
        let (mp, hp) = decoded.rsplit_once('@').ok_or("SS: missing @ in legacy link")?;
        let (m, p) = mp.split_once(':').ok_or("SS: invalid method:password")?;
        let (h, pt) = hp.rsplit_once(':').ok_or("SS: invalid host:port")?;
        (m.to_string(), p.to_string(), h.trim_matches(['[', ']']).to_string(), pt.parse::<u16>().unwrap_or(443))
    };
    Ok(json!({
        "type": "shadowsocks",
        "tag": "vpn-out",
        "server": host,
        "server_port": port,
        "method": method,
        "password": password,
    }))
}

pub fn xray_json_to_singbox_outbound(xray: &Value) -> Result<Value, String> {
    crate::backend::vpn_xray::xray_json_to_singbox_outbound(xray)
}
