//! Xray JSON -> sing-box outbound translator (VLESS Reality/TLS + WS/gRPC/HTTPUpgrade/HTTP)
//! and VLESS normalization helpers + unit tests.

use serde_json::{json, Map, Value};

pub fn normalize_vless_flow(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(stripped) = trimmed.strip_suffix("-udp443") {
        stripped.to_string()
    } else {
        trimmed.to_string()
    }
}

fn translate_xray_stream_settings(ss: &Value, default_host: &str, ob: &mut Map<String, Value>) {
    let sec = ss
        .get("security")
        .and_then(Value::as_str)
        .unwrap_or("none")
        .trim()
        .to_ascii_lowercase();
    if sec == "reality" {
        let rs = ss.get("realitySettings").unwrap_or(&Value::Null);
        let sni = rs
            .get("serverName")
            .or_else(|| rs.get("serverNames").and_then(|a| a.get(0)))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(default_host);
        let fp = rs
            .get("fingerprint")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("chrome");
        ob.insert(
            "tls".into(),
            json!({
                "enabled": true,
                "server_name": sni,
                "utls": { "enabled": true, "fingerprint": fp },
                "reality": {
                    "enabled": true,
                    "public_key": rs.get("publicKey").and_then(Value::as_str).unwrap_or(""),
                    "short_id": rs.get("shortId").and_then(Value::as_str).unwrap_or(""),
                }
            }),
        );
    } else if sec == "tls" {
        let ts = ss.get("tlsSettings").unwrap_or(&Value::Null);
        let sni = ts
            .get("serverName")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(default_host);
        let mut tls = json!({
            "enabled": true,
            "server_name": sni,
        });
        if ts
            .get("allowInsecure")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            tls["insecure"] = json!(true);
        }
        if let Some(fp) = ts
            .get("fingerprint")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            tls["utls"] = json!({ "enabled": true, "fingerprint": fp });
        }
        if let Some(alpn_arr) = ts.get("alpn").and_then(Value::as_array) {
            let list: Vec<String> = alpn_arr
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect();
            if !list.is_empty() {
                tls["alpn"] = json!(list);
            }
        }
        ob.insert("tls".into(), tls);
    }

    let net = ss
        .get("network")
        .and_then(Value::as_str)
        .unwrap_or("tcp")
        .trim()
        .to_ascii_lowercase();
    match net.as_str() {
        "ws" => {
            let ws = ss.get("wsSettings").unwrap_or(&Value::Null);
            let path = ws
                .get("path")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("/");
            let host = ws
                .pointer("/headers/Host")
                .or_else(|| ws.pointer("/headers/host"))
                .or_else(|| ws.get("host"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let mut tr = json!({ "type": "ws", "path": path });
            if !host.is_empty() {
                tr["headers"] = json!({ "Host": host });
            }
            ob.insert("transport".into(), tr);
        }
        "grpc" => {
            let grpc = ss.get("grpcSettings").unwrap_or(&Value::Null);
            let svc = grpc
                .get("serviceName")
                .or_else(|| grpc.get("service_name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            ob.insert(
                "transport".into(),
                json!({ "type": "grpc", "service_name": svc }),
            );
        }
        "httpupgrade" => {
            let hu = ss.get("httpupgradeSettings").unwrap_or(&Value::Null);
            let path = hu.get("path").and_then(Value::as_str).unwrap_or("/");
            let host = hu.get("host").and_then(Value::as_str).unwrap_or("");
            ob.insert(
                "transport".into(),
                json!({ "type": "httpupgrade", "host": host, "path": path }),
            );
        }
        "tcp" => {
            let hdr_type = ss
                .pointer("/tcpSettings/header/type")
                .and_then(Value::as_str)
                .unwrap_or("");
            if hdr_type.eq_ignore_ascii_case("http") {
                let req = ss.pointer("/tcpSettings/header/request").unwrap_or(&Value::Null);
                let path = req
                    .pointer("/path/0")
                    .and_then(Value::as_str)
                    .unwrap_or("/");
                let hosts: Vec<String> = req
                    .pointer("/headers/Host")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(ToOwned::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                let mut tr = json!({ "type": "http", "path": path });
                if !hosts.is_empty() {
                    tr["host"] = json!(hosts);
                }
                ob.insert("transport".into(), tr);
            }
        }
        _ => {}
    }
}

fn is_non_proxy_tag(proto: &str) -> bool {
    matches!(
        proto.to_ascii_lowercase().as_str(),
        "freedom" | "direct" | "blackhole" | "block" | "dns"
    )
}

pub fn xray_json_to_singbox_outbound(xray: &Value) -> Result<Value, String> {
    if let Some(arr) = xray.get("outbounds").and_then(Value::as_array) {
        for cand in arr {
            let proto = cand
                .get("protocol")
                .or_else(|| cand.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if is_non_proxy_tag(proto) {
                continue;
            }
            if cand.get("type").is_some() && cand.get("server").is_some() {
                let mut cloned = cand.clone();
                cloned["tag"] = json!("vpn-out");
                if let Some(flow) = cloned.get("flow").and_then(Value::as_str).map(normalize_vless_flow) {
                    if flow.is_empty() {
                        if let Some(m) = cloned.as_object_mut() {
                            m.remove("flow");
                        }
                    } else {
                        cloned["flow"] = json!(flow);
                    }
                }
                return Ok(cloned);
            }
            if proto.eq_ignore_ascii_case("vless") {
                if let Some(vnext) = cand.pointer("/settings/vnext/0") {
                    let host = vnext.get("address").and_then(Value::as_str).unwrap_or("");
                    let port = vnext.get("port").and_then(Value::as_u64).unwrap_or(443);
                    let user = vnext.pointer("/users/0");
                    let uuid = user.and_then(|u| u.get("id")).and_then(Value::as_str).unwrap_or("");
                    let flow = normalize_vless_flow(
                        user.and_then(|u| u.get("flow")).and_then(Value::as_str).unwrap_or(""),
                    );
                    let ss = cand.get("streamSettings").unwrap_or(&Value::Null);
                    let mut ob = Map::new();
                    ob.insert("type".into(), json!("vless"));
                    ob.insert("tag".into(), json!("vpn-out"));
                    ob.insert("server".into(), json!(host));
                    ob.insert("server_port".into(), json!(port));
                    ob.insert("uuid".into(), json!(uuid));
                    ob.insert("packet_encoding".into(), json!("xudp"));
                    if !flow.is_empty() {
                        ob.insert("flow".into(), json!(flow));
                    }
                    translate_xray_stream_settings(ss, host, &mut ob);
                    return Ok(Value::Object(ob));
                }
            }
        }
    }
    Err("Не удалось конвертировать Xray JSON в outbound sing-box".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::vpn_parsers::parse_vless_uri_to_outbound;

    #[test]
    fn normalizes_vless_udp443_and_alpn() {
        let uri = "vless://11111111-2222-3333-4444-555555555555@example.com:443?type=tcp&security=reality&pbk=PUBKEY&fp=chrome&sni=yahoo.com&sid=abcd&flow=xtls-rprx-vision-udp443&alpn=h2,http/1.1#MyVLESS";
        let ob = parse_vless_uri_to_outbound(uri).expect("vless parse");
        assert_eq!(ob["flow"], "xtls-rprx-vision");
        assert_eq!(ob["packet_encoding"], "xudp");
        assert_eq!(ob["tls"]["server_name"], "yahoo.com");
        assert_eq!(ob["tls"]["alpn"], json!(["h2", "http/1.1"]));
        assert_eq!(ob["tls"]["reality"]["public_key"], "PUBKEY");
    }

    #[test]
    fn translates_xray_json_skipping_freedom_and_keeping_ws() {
        let x = json!({
            "outbounds": [
                { "protocol": "freedom", "tag": "direct" },
                {
                    "protocol": "vless",
                    "settings": { "vnext": [{ "address": "cdn.example.org", "port": 443, "users": [{ "id": "uuid-1", "flow": "xtls-rprx-vision-udp443" }] }] },
                    "streamSettings": {
                        "network": "ws",
                        "security": "tls",
                        "tlsSettings": { "serverName": "cdn.example.org", "alpn": ["http/1.1"] },
                        "wsSettings": { "path": "/ws", "headers": { "Host": "cdn.example.org" } }
                    }
                }
            ]
        });
        let ob = xray_json_to_singbox_outbound(&x).expect("xray translate");
        assert_eq!(ob["type"], "vless");
        assert_eq!(ob["flow"], "xtls-rprx-vision");
        assert_eq!(ob["transport"]["type"], "ws");
        assert_eq!(ob["transport"]["path"], "/ws");
        assert_eq!(ob["tls"]["alpn"], json!(["http/1.1"]));
    }
}
