//! Tor bridge batch extractor and concurrent TCP reachability probe.
//! Cleans pasted bridge dumps from Telegram/email/BridgeDB, probes reachable hosts concurrently,
//! and filters out dead entries before saving.

use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::TcpStream;

#[derive(Debug, Clone)]
pub struct BridgeProbeReport {
    pub alive_lines: Vec<String>,
    pub total_count: usize,
    pub alive_count: usize,
    pub dead_count: usize,
    pub skipped_pt_count: usize,
    pub summary_ru: String,
}

/// Extracts unique, sanitized Tor bridge lines from arbitrary pasted text
/// (supports `Bridge obfs4 ...`, `obfs4 ...`, `webtunnel ...`, `snowflake ...`, or vanilla `IP:PORT`).
pub fn extract_bridge_lines_from_text(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in raw.lines().flat_map(|l| l.split(';')) {
        let mut line = part.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Strip leading "Bridge " keyword (case-insensitive) so arti parses cleanly.
        if let Some(rest) = line.strip_prefix("Bridge ").or_else(|| line.strip_prefix("bridge ")) {
            line = rest.trim();
        } else if line.len() > 7 && line[..7].eq_ignore_ascii_case("bridge ") {
            line = line[7..].trim();
        }
        if looks_like_bridge_line(line) {
            let owned = line.to_string();
            if !out.contains(&owned) {
                out.push(owned);
            }
        }
    }
    out
}

fn looks_like_bridge_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    let known = ["obfs4 ", "webtunnel ", "snowflake ", "meek_lite ", "meek ", "conjure "];
    if known.iter().any(|p| lower.starts_with(p)) {
        return line.split_whitespace().count() >= 2;
    }
    // Vanilla bridge: starts with IP:port or [IPv6]:port
    line.split_whitespace()
        .next()
        .map(|tok| tok.parse::<SocketAddr>().is_ok())
        .unwrap_or(false)
}

/// Extracts the TCP `host:port` endpoint to probe from a bridge line.
/// Returns `None` for Snowflake/WebTunnel URL-based lines that cannot be validated via raw TCP.
fn probe_target_for_bridge(line: &str) -> Option<String> {
    let mut tokens = line.split_whitespace();
    let first = tokens.next()?;
    let lower = first.to_ascii_lowercase();
    if lower == "snowflake" || lower == "meek_lite" || lower == "meek" {
        return None;
    }
    if lower == "webtunnel" {
        // Prefer `url=https://host/...` host:443 if present; fallback to address token.
        let addr_tok = tokens.next();
        for tok in tokens {
            if let Some(url) = tok.strip_prefix("url=").or_else(|| tok.strip_prefix("URL=")) {
                let no_scheme = url
                    .strip_prefix("https://")
                    .or_else(|| url.strip_prefix("http://"))
                    .unwrap_or(url);
                let host = no_scheme.split('/').next().unwrap_or("").trim();
                if !host.is_empty() {
                    return if host.contains(':') {
                        Some(host.to_string())
                    } else {
                        let port = if url.starts_with("http://") { 80 } else { 443 };
                        Some(format!("{host}:{port}"))
                    };
                }
            }
        }
        return addr_tok.map(|s| s.to_string());
    }
    if lower == "obfs4" || lower == "conjure" || lower == "scramblesuit" {
        return tokens.next().map(|s| s.to_string());
    }
    if first.parse::<SocketAddr>().is_ok() {
        return Some(first.to_string());
    }
    None
}

/// Concurrently probes reachability of Tor bridges with a 4s TCP connect timeout.
/// Dead bridges are filtered out; Snowflake/Meek bridges are preserved untouched.
pub async fn probe_bridges_reachability(lines: Vec<String>) -> BridgeProbeReport {
    let total_count = lines.len();
    if total_count == 0 {
        return BridgeProbeReport {
            alive_lines: Vec::new(),
            total_count: 0,
            alive_count: 0,
            dead_count: 0,
            skipped_pt_count: 0,
            summary_ru: "Подходящих строк Tor-мостов не найдено.".to_string(),
        };
    }

    let mut handles = Vec::with_capacity(total_count);
    for line in lines {
        handles.push(tokio::spawn(async move {
            match probe_target_for_bridge(&line) {
                None => (line, true, true),
                Some(addr) => {
                    let ok = tokio::time::timeout(Duration::from_secs(4), TcpStream::connect(&addr))
                        .await
                        .map(|r| r.is_ok())
                        .unwrap_or(false);
                    (line, ok, false)
                }
            }
        }));
    }

    let mut alive_lines = Vec::new();
    let mut alive_count = 0usize;
    let mut dead_count = 0usize;
    let mut skipped_pt_count = 0usize;

    for h in handles {
        if let Ok((line, ok, skipped)) = h.await {
            if skipped {
                skipped_pt_count += 1;
                alive_lines.push(line);
            } else if ok {
                alive_count += 1;
                alive_lines.push(line);
            } else {
                dead_count += 1;
            }
        }
    }

    let summary_ru = if skipped_pt_count > 0 && alive_count == 0 && dead_count == 0 {
        format!("Найдено мостов Snowflake/Meek: {skipped_pt_count} (сохранены без TCP-проверки).")
    } else if dead_count == 0 {
        format!(
            "Проверено мостов: {total_count} • живых: {alive_count}, без TCP-проверки: {skipped_pt_count}."
        )
    } else {
        format!(
            "Проверено: {total_count} • оставлено живых: {alive_count} • отсеяно мёртвых: {dead_count}."
        )
    };

    BridgeProbeReport {
        alive_lines,
        total_count,
        alive_count,
        dead_count,
        skipped_pt_count,
        summary_ru,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_and_deduplicates_bridges() {
        let dump = "
# from bridgedb
Bridge obfs4 1.2.3.4:443 ABC cert=xyz iat-mode=0
obfs4 1.2.3.4:443 ABC cert=xyz iat-mode=0
webtunnel 192.0.2.10:443 DEF url=https://example.org/secret
snowflake 192.0.2.3:80 GHI fingerprint=123
not a bridge line
198.51.100.5:9001 AABBCC
";
        let out = extract_bridge_lines_from_text(dump);
        assert_eq!(out.len(), 4);
        assert_eq!(
            probe_target_for_bridge(&out[1]).as_deref(),
            Some("example.org:443")
        );
        assert!(probe_target_for_bridge(&out[2]).is_none());
        assert_eq!(
            probe_target_for_bridge(&out[3]).as_deref(),
            Some("198.51.100.5:9001")
        );
    }
}
