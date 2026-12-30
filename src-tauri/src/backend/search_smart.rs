//! Smart query normalization, subqueries, fuzzy filtering, and proxy-aware HTTP client builder.

use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use reqwest::Client;
use serde_json::Value;

use crate::backend::process_mgr::ProcessManager;

pub fn clean_tracker_query(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = true;
    for ch in raw.chars() {
        let mapped = match ch {
            'ё' => 'е',
            'Ё' => 'Е',
            ':' | ';' | ',' | '!' | '?' | '"' | '«' | '»' | '(' | ')' | '[' | ']' | '/' | '\\'
            | '—' | '–' | '·' => ' ',
            other => other,
        };
        if mapped.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(mapped);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

pub fn normalize_search_tokens(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                cur.push(if lc == 'ё' { 'е' } else { lc });
            }
        } else if !cur.is_empty() {
            tokens.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

fn is_stop_word(word: &str) -> bool {
    matches!(
        word,
        "и" | "в"
            | "во"
            | "на"
            | "с"
            | "со"
            | "к"
            | "ко"
            | "о"
            | "об"
            | "у"
            | "по"
            | "из"
            | "за"
            | "от"
            | "до"
            | "для"
            | "про"
            | "при"
            | "без"
            | "над"
            | "под"
            | "а"
            | "но"
            | "или"
            | "не"
            | "ни"
            | "the"
            | "and"
            | "of"
            | "in"
            | "a"
            | "an"
            | "to"
            | "for"
            | "on"
            | "at"
            | "by"
            | "with"
            | "from"
            | "or"
    )
}

pub fn significant_tokens(input: &str) -> Vec<String> {
    let all = normalize_search_tokens(input);
    let filtered: Vec<String> = all
        .iter()
        .filter(|w| !is_stop_word(w) && w.chars().count() >= 2)
        .cloned()
        .collect();
    if filtered.is_empty() {
        all
    } else {
        filtered
    }
}

pub fn build_smart_subqueries(raw_query: &str) -> Vec<String> {
    let tokens = significant_tokens(raw_query);
    let mut out: Vec<String> = Vec::new();
    let push_unique = |list: &mut Vec<String>, candidate: String| {
        let c = candidate.trim().to_string();
        if c.chars().count() < 3 {
            return;
        }
        if !list.iter().any(|e| e.eq_ignore_ascii_case(&c)) {
            list.push(c);
        }
    };

    if tokens.len() >= 4 {
        push_unique(&mut out, format!("{} {}", tokens[0], tokens[1]));
        push_unique(
            &mut out,
            format!("{} {}", tokens[tokens.len() - 2], tokens[tokens.len() - 1]),
        );
    } else if tokens.len() == 3 {
        push_unique(&mut out, format!("{} {}", tokens[0], tokens[1]));
        push_unique(&mut out, format!("{} {}", tokens[1], tokens[2]));
    } else if tokens.len() == 2 {
        let mut by_len = tokens.clone();
        by_len.sort_by_key(|t| std::cmp::Reverse(t.chars().count()));
        if by_len[0].chars().count() >= 5 {
            push_unique(&mut out, by_len[0].clone());
        }
    }

    let cleaned = clean_tracker_query(raw_query);
    if !cleaned.eq_ignore_ascii_case(raw_query.trim()) && tokens.len() >= 2 {
        push_unique(&mut out, cleaned);
    }
    out.truncate(2);
    out
}

pub fn token_matches(query_tok: &str, cand_tok: &str) -> bool {
    if query_tok == cand_tok {
        return true;
    }
    if query_tok.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let ql = query_tok.chars().count();
    let cl = cand_tok.chars().count();
    let min_l = ql.min(cl);
    let max_l = ql.max(cl);
    min_l >= 4
        && max_l.saturating_sub(min_l) <= 2
        && (cand_tok.starts_with(query_tok) || query_tok.starts_with(cand_tok))
}

pub fn filter_rows_fuzzy(raw_query: &str, candidates: Vec<Value>) -> Vec<Value> {
    let q_tokens = significant_tokens(raw_query);
    if q_tokens.is_empty() {
        return candidates;
    }
    let required = if q_tokens.len() >= 4 {
        q_tokens.len() - 1
    } else {
        q_tokens.len()
    };

    candidates
        .into_iter()
        .filter(|row| {
            let title = row
                .get("raw_name")
                .or_else(|| row.get("title"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let title_tokens = normalize_search_tokens(title);
            let matched = q_tokens
                .iter()
                .filter(|qt| title_tokens.iter().any(|ct| token_matches(qt, ct)))
                .count();
            matched >= required
        })
        .collect()
}

pub fn build_http_client(proxy_url: Option<&str>, timeout_secs: u64) -> Result<Client, String> {
    let mut builder = Client::builder()
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) TorrServerUI/1.5");

    if let Some(raw) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        let normalized = if let Some(rest) = raw.strip_prefix("socks5://") {
            format!("socks5h://{rest}")
        } else {
            raw.to_string()
        };
        let proxy = reqwest::Proxy::all(&normalized)
            .map_err(|e| format!("Некорректный URL прокси ({normalized}): {e}"))?;
        builder = builder.proxy(proxy);
    }

    builder
        .build()
        .map_err(|e| format!("Ошибка создания HTTP-клиента: {e}"))
}

fn is_local_port_open(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok()
}

#[derive(Debug, Clone)]
pub struct ActiveProxies {
    pub primary: Option<String>,
    pub primary_is_proc: bool,
    pub tor: Option<String>,
    pub tor_is_proc: bool,
}

/// Resolves active local SOCKS5h proxies along with whether they come from managed sidecars or external listeners.
pub fn resolve_active_proxies_detailed(
    userdata_dir: &Path,
    process_mgr: &ProcessManager,
    configured_proxy: &str,
) -> ActiveProxies {
    let mut awg_port = 10808u16;
    let mut tor_port = 10809u16;
    let amz_raw = std::fs::read_to_string(userdata_dir.join("amnezia_settings.json"))
        .or_else(|_| std::fs::read_to_string(userdata_dir.join("vpn_settings.json")));
    if let Ok(raw) = amz_raw {
        if let Ok(v) = serde_json::from_str::<Value>(&raw) {
            if let Some(p) = v.get("local_socks_port").and_then(|x| x.as_u64()) {
                if (1024..=65535).contains(&p) {
                    awg_port = p as u16;
                }
            }
            if let Some(p) = v
                .get("tor")
                .or_else(|| v.get("tor_cfg"))
                .and_then(|t| t.get("local_socks_port"))
                .and_then(|x| x.as_u64())
            {
                if (1024..=65535).contains(&p) {
                    tor_port = p as u16;
                }
            }
        }
    }

    let awg_proc = process_mgr.is_running("amnezia_box");
    let (primary, primary_is_proc) = if awg_proc {
        (Some(format!("socks5h://127.0.0.1:{awg_port}")), true)
    } else if is_local_port_open(awg_port) {
        (Some(format!("socks5h://127.0.0.1:{awg_port}")), false)
    } else if !configured_proxy.trim().is_empty() {
        (Some(configured_proxy.trim().to_string()), false)
    } else {
        (None, false)
    };

    let tor_proc = process_mgr.is_running("tor");
    let (tor, tor_is_proc) = if tor_proc {
        (Some(format!("socks5h://127.0.0.1:{tor_port}")), true)
    } else if is_local_port_open(tor_port) {
        (Some(format!("socks5h://127.0.0.1:{tor_port}")), false)
    } else {
        (None, false)
    };

    ActiveProxies {
        primary,
        primary_is_proc,
        tor,
        tor_is_proc,
    }
}

/// Resolves an active local SOCKS5h proxy (`amnezia_box`, user proxy, or `tor`).
/// Returns `(primary_vpn_proxy, tor_proxy)`.
pub fn resolve_active_proxies(
    userdata_dir: &Path,
    process_mgr: &ProcessManager,
    configured_proxy: &str,
) -> (Option<String>, Option<String>) {
    let d = resolve_active_proxies_detailed(userdata_dir, process_mgr, configured_proxy);
    (d.primary, d.tor)
}
