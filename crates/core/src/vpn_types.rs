use serde::{Deserialize, Serialize};

/// Engine selector for the AmneziaWG local proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VpnBackendKind {
    /// External Go `awg-proxy` / `wireproxy` binary (full AWG 2.0/3.0+ support).
    External,
    /// Built-in pure-Rust engine (`boringtun` + AWG 1.0/1.5 + `smoltcp` SOCKS5h, zero external files).
    EmbeddedRust,
    /// Automatic selection: prefers External if installed on desktop, EmbeddedRust on Android or when missing.
    Auto,
}

impl Default for VpnBackendKind {
    fn default() -> Self {
        Self::External
    }
}

impl VpnBackendKind {
    pub fn as_index(self) -> i32 {
        match self {
            Self::External => 0,
            Self::EmbeddedRust => 1,
            Self::Auto => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::EmbeddedRust,
            2 => Self::Auto,
            _ => Self::External,
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::External => "Внешний модуль (по умолчанию)",
            Self::EmbeddedRust => "Встроенный (Rust, без внешних файлов)",
            Self::Auto => "Авто",
        }
    }

    pub fn label_en(self) -> &'static str {
        match self {
            Self::External => "External module (default)",
            Self::EmbeddedRust => "Built-in (Rust, no external files)",
            Self::Auto => "Auto",
        }
    }
}

/// On-Demand embedded Tor (`arti-client`) settings stored inside `AmneziaSettings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TorSettings {
    /// Enables On-Demand Tor fallback (tier 2 in Auto mode) and `.onion` mirror routing.
    pub enabled: bool,
    /// Loopback SOCKS5h port for the embedded Tor client.
    pub local_socks_port: u16,
    /// Optional newline-separated Tor bridge lines (`obfs4`, `snowflake`, `webtunnel`, vanilla).
    pub bridges_text: String,
    /// Auto-sleep embedded Tor after N idle minutes (0 = never sleep, default 15).
    pub idle_sleep_minutes: u32,
}

impl Default for TorSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            local_socks_port: 10809,
            bridges_text: String::new(),
            idle_sleep_minutes: 15,
        }
    }
}

impl TorSettings {
    pub fn effective_port(&self) -> u16 {
        if self.local_socks_port < 1024 {
            10809
        } else {
            self.local_socks_port
        }
    }

    pub fn socks5h_url(&self) -> String {
        format!("socks5h://127.0.0.1:{}", self.effective_port())
    }

    pub fn bridge_lines(&self) -> Vec<String> {
        self.bridges_text
            .lines()
            .flat_map(|l| l.split(';'))
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(ToOwned::to_owned)
            .collect()
    }
}

/// Upstream SOCKS5h tunnel shared via the optional Windows System HTTP Proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SysProxyTarget {
    #[default]
    Awg,
    Tor,
}

impl SysProxyTarget {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Awg => 0,
            Self::Tor => 1,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        if idx == 1 {
            Self::Tor
        } else {
            Self::Awg
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Awg => "Amnezia-Box",
            Self::Tor => "Tor",
        }
    }
}

/// Traffic capture & routing entry mode for `amnezia-box`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VpnRouteMode {
    /// Local `mixed` SOCKS5h/HTTP proxy only (no admin/UAC required).
    #[default]
    Proxy,
    /// Local `mixed` proxy + automatic OS system proxy toggle.
    SystemProxy,
    /// Full-device virtual TUN interface (`tun-in`), optional elevated mode on Windows.
    Tun,
}

/// Split-tunneling rule preset inside `amnezia-box`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VpnRoutingScope {
    /// Send all non-LAN traffic through the active VPN outbound.
    #[default]
    All,
    /// Bypass `.ru`/`.рф`/`.su`/`.by`/`.kz` domains and LAN directly; tunnel everything else.
    BypassRuLan,
    /// Direct by default; tunnel only custom proxy domains and tracker rules.
    ProxyListOnly,
}

/// AmneziaWG 1.0/1.5 wire-level obfuscation parameters supported by the embedded Rust backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AwgObfsParams {
    pub jc: u16,
    pub jmin: u16,
    pub jmax: u16,
    pub s1: u16,
    pub s2: u16,
    pub h1: u32,
    pub h2: u32,
    pub h3: u32,
    pub h4: u32,
}

impl Default for AwgObfsParams {
    fn default() -> Self {
        Self {
            jc: 0,
            jmin: 0,
            jmax: 0,
            s1: 0,
            s2: 0,
            h1: 1,
            h2: 2,
            h3: 3,
            h4: 4,
        }
    }
}

impl AwgObfsParams {
    pub fn is_standard_wg(&self) -> bool {
        self.jc == 0
            && self.s1 == 0
            && self.s2 == 0
            && self.h1 == 1
            && self.h2 == 2
            && self.h3 == 3
            && self.h4 == 4
    }
}

/// Parses AmneziaWG 1.0/1.5 obfuscation keys (`Jc`, `Jmin`, `Jmax`, `S1`, `S2`, `H1`..`H4`).
pub fn parse_awg_obfs_params(raw_ini: &str) -> AwgObfsParams {
    let mut p = AwgObfsParams::default();
    for line in raw_ini.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') || l.starts_with('[') {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match key.as_str() {
            "jc" => {
                if let Ok(n) = val.parse::<u16>() {
                    p.jc = n.min(64);
                }
            }
            "jmin" => {
                if let Ok(n) = val.parse::<u16>() {
                    p.jmin = n.min(1280);
                }
            }
            "jmax" => {
                if let Ok(n) = val.parse::<u16>() {
                    p.jmax = n.min(1280);
                }
            }
            "s1" => {
                if let Ok(n) = val.parse::<u16>() {
                    p.s1 = n.min(1132);
                }
            }
            "s2" => {
                if let Ok(n) = val.parse::<u16>() {
                    p.s2 = n.min(1188);
                }
            }
            "h1" => {
                if let Ok(n) = val.parse::<u32>() {
                    p.h1 = n;
                }
            }
            "h2" => {
                if let Ok(n) = val.parse::<u32>() {
                    p.h2 = n;
                }
            }
            "h3" => {
                if let Ok(n) = val.parse::<u32>() {
                    p.h3 = n;
                }
            }
            "h4" => {
                if let Ok(n) = val.parse::<u32>() {
                    p.h4 = n;
                }
            }
            _ => {}
        }
    }
    if p.jmax < p.jmin {
        p.jmax = p.jmin;
    }
    p
}

/// Detects AWG 2.0/3.0+ keys (`I1`–`I5`, `S3`, `S4`) not supported by the embedded AWG 1.5 engine.
/// Returns the list of detected unsupported key names (empty if compatible with EmbeddedRust).
pub fn detect_awg2_unsupported_params(raw_ini: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in raw_ini.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') || l.starts_with('[') {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else {
            continue;
        };
        let key_orig = k.trim();
        let key = key_orig.to_ascii_lowercase();
        let val = v.trim();
        if val.is_empty() || val == "0" {
            continue;
        }
        if matches!(key.as_str(), "i1" | "i2" | "i3" | "i4" | "i5" | "s3" | "s4") {
            let tag = key_orig.to_ascii_uppercase();
            if !found.contains(&tag) {
                found.push(tag);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_awg15_and_awg2_params() {
        let awg15 = "[Interface]\nJc = 4\nJmin = 40\nJmax = 70\nS1 = 30\nS2 = 50\nH1 = 10001\nH2 = 10002\nH3 = 10003\nH4 = 10004\n";
        let p = parse_awg_obfs_params(awg15);
        assert_eq!(p.jc, 4);
        assert_eq!(p.s1, 30);
        assert_eq!(p.h4, 10004);
        assert!(detect_awg2_unsupported_params(awg15).is_empty());

        let awg2 = "[Interface]\nS3 = 12\nI1 = <b 0xc700000001>\nI2 = <r 16>\n";
        let unsupported = detect_awg2_unsupported_params(awg2);
        assert_eq!(unsupported, vec!["S3", "I1", "I2"]);
    }

    #[test]
    fn parses_tor_bridge_lines() {
        let tor = TorSettings {
            enabled: true,
            local_socks_port: 10809,
            bridges_text: "# comment\nBridge obfs4 1.2.3.4:443 ABC\n\nsnowflake 192.0.2.3:80 DEF\n"
                .to_string(),
            idle_sleep_minutes: 15,
        };
        let lines = tor.bridge_lines();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("obfs4"));
        assert!(lines[1].contains("snowflake"));
    }
}
