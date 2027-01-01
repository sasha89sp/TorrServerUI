//! `sing-box` / `amnezia-box` config JSON builder, DNS/resolve rule synthesis, and CLI validation.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{json, Value};
use torrserver_core::vpn::AmneziaSettings;
use torrserver_core::vpn_types::{VpnRouteMode, VpnRoutingScope};

use crate::backend::awg_config::vpn_log_path;

#[derive(Clone, Copy)]
pub enum ResolveRuleMode {
    /// Resolve proxied domains via `action: "resolve"` with `strategy: "ipv4_only"` before dialing `vpn-out`.
    /// Prevents `outbound/awg[vpn-out]: dial: lookup ...: cannot marshal DNS message` in `amnezia-box`.
    WithStrategy,
    /// Fallback without `strategy` for older `sing-box` forks.
    ServerOnly,
    /// Legacy fallback without explicit `action: "resolve"` rule.
    None,
}

impl ResolveRuleMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::WithStrategy => "resolve(ipv4_only)",
            Self::ServerOnly => "resolve(server)",
            Self::None => "no-resolve-rule",
        }
    }
}

pub fn split_csv_or_lines(raw: &str) -> Vec<String> {
    raw.split(['\n', '\r', ',', ';'])
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .collect()
}

pub fn build_singbox_config(
    cfg: &AmneziaSettings,
    userdata_dir: &Path,
    endpoints: Vec<Value>,
    mut outbounds: Vec<Value>,
    socks_port: u16,
    resolve_mode: ResolveRuleMode,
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
    if cfg.route_mode == VpnRouteMode::Tun && !cfg!(target_os = "android") {
        let mut tun = json!({
            "type": "tun",
            "tag": "tun-in",
            "address": ["172.19.0.1/30"],
            "mtu": 1400,
            "auto_route": true,
            "strict_route": cfg.tun_strict_route,
            "stack": if cfg.tun_stack.is_empty() { "mixed" } else { cfg.tun_stack.as_str() }
        });
        if !cfg!(target_os = "macos") {
            tun["interface_name"] = json!("asrx-tun0");
        }
        if cfg.bypass_lan {
            tun["route_exclude_address"] = json!(["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16"]);
        }
        inbounds.push(tun);
    }

    let direct_domains = split_csv_or_lines(&cfg.custom_direct_domains);
    let proxy_domains = split_csv_or_lines(&cfg.custom_proxy_domains);
    let ru_direct_suffixes = crate::backend::vpn_route_rules::singbox_ru_direct_suffixes();
    let force_vpn_suffixes = crate::backend::vpn_route_rules::singbox_force_vpn_suffixes();

    let mut dns_direct_suffixes: Vec<String> = direct_domains.clone();
    if cfg.routing_scope == VpnRoutingScope::BypassRuLan {
        for s in &ru_direct_suffixes {
            if !dns_direct_suffixes.iter().any(|x| x == s) {
                dns_direct_suffixes.push(s.clone());
            }
        }
    }

    let (mut dns_block, resolve_server) = match cfg.dns_mode.as_str() {
        "system" => (
            json!({
                "servers": [
                    { "tag": "dns-direct", "type": "local" },
                    { "tag": "dns-bootstrap", "type": "udp", "server": "1.1.1.1", "server_port": 53 }
                ],
                "final": "dns-bootstrap"
            }),
            "dns-bootstrap",
        ),
        "udp" => (
            json!({
                "servers": [
                    { "tag": "dns-direct", "type": "local" },
                    { "tag": "dns-bootstrap", "type": "udp", "server": "1.1.1.1", "server_port": 53 },
                    { "tag": "dns-remote", "type": "udp", "server": "8.8.8.8", "server_port": 53, "detour": "vpn-out" }
                ],
                "final": "dns-remote"
            }),
            "dns-remote",
        ),
        _ => (
            json!({
                "servers": [
                    { "tag": "dns-direct", "type": "local" },
                    { "tag": "dns-bootstrap", "type": "udp", "server": "1.1.1.1", "server_port": 53 },
                    { "tag": "dns-remote", "type": "https", "server": "1.1.1.1", "server_port": 443, "path": "/dns-query", "detour": "vpn-out" }
                ],
                "final": "dns-remote"
            }),
            "dns-remote",
        ),
    };
    if cfg.dns_mode != "system"
        && !matches!(resolve_mode, ResolveRuleMode::None)
        && !dns_direct_suffixes.is_empty()
    {
        dns_block["rules"] = json!([
            { "domain_suffix": dns_direct_suffixes, "server": "dns-direct" }
        ]);
    }

    let make_resolve_rule = |domain_suffix: Option<&[String]>| -> Value {
        let mut r = json!({ "action": "resolve", "server": resolve_server });
        if matches!(resolve_mode, ResolveRuleMode::WithStrategy) {
            r["strategy"] = json!("ipv4_only");
        }
        if let Some(ds) = domain_suffix {
            r["domain_suffix"] = json!(ds);
        }
        r
    };

    let mut rules = vec![json!({ "action": "sniff" }), json!({ "protocol": "dns", "action": "hijack-dns" })];
    if cfg.bypass_lan {
        rules.push(json!({ "ip_is_private": true, "outbound": "direct" }));
    }
    if !direct_domains.is_empty() {
        rules.push(json!({ "domain_suffix": direct_domains, "outbound": "direct" }));
    }
    if !proxy_domains.is_empty() {
        if !matches!(resolve_mode, ResolveRuleMode::None) {
            rules.push(make_resolve_rule(Some(&proxy_domains)));
        }
        rules.push(json!({ "domain_suffix": proxy_domains, "outbound": "vpn-out" }));
    }
    if cfg.routing_scope == VpnRoutingScope::BypassRuLan {
        if !force_vpn_suffixes.is_empty() {
            if !matches!(resolve_mode, ResolveRuleMode::None) {
                rules.push(make_resolve_rule(Some(&force_vpn_suffixes)));
            }
            rules.push(json!({ "domain_suffix": force_vpn_suffixes, "outbound": "vpn-out" }));
        }
        rules.push(json!({
            "domain_suffix": ru_direct_suffixes,
            "outbound": "direct"
        }));
    }
    let final_out = if cfg.routing_scope == VpnRoutingScope::ProxyListOnly {
        "direct"
    } else {
        if !matches!(resolve_mode, ResolveRuleMode::None) {
            rules.push(make_resolve_rule(None));
        }
        "vpn-out"
    };

    let mut root = json!({
        "log": { "level": "info", "output": log_file.to_string_lossy().to_string(), "timestamp": true },
        "dns": dns_block,
        "inbounds": inbounds,
        "outbounds": outbounds,
        "route": {
            "auto_detect_interface": true,
            "default_domain_resolver": "dns-bootstrap",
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

pub fn validate_with_binary(bin_path: &Path, conf_path: &Path) -> Result<(), String> {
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
                if ('@'..='~').contains(&nc) {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn append_check_log(userdata_dir: &Path, lines: &[String]) {
    let path = userdata_dir.join("vpn").join("amnezia-box-check.log");
    if let Ok(mut f) = fs::File::create(&path) {
        let _ = writeln!(f, "{}", lines.join("\n"));
    }
}
