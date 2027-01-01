//! Real aggregated torrent search & Top24 feed via direct RuTor + 12 JacRed mirrors + MatriX fallback.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde_json::Value;

use crate::backend::search_query_opts::{apply_search_query_options, resolve_effective_search_opts};
use crate::backend::search_rutor::{
    fetch_rutor_top24, search_rutor_direct_opts, SearchQueryOptions,
};
use crate::backend::search_rutracker::search_rutracker_direct;
use crate::backend::search_smart::{build_http_client, build_smart_subqueries, filter_rows_fuzzy};

/// Curated list of 12 public JacRed mirrors with their built-in API keys (ported from Slint infra).
const PUBLIC_JACRED_MIRRORS: &[(&str, &str)] = &[
    ("https://jac.red", ""),
    ("https://ru.jac.black", ""),
    ("https://jac.black", ""),
    ("https://ru.jacred.stream", "pp"),
    ("https://jacred.stream", "pp"),
    ("https://jac-red.ru", ""),
    ("https://jacred.su", ""),
    ("http://jacblack.ru:9117", ""),
    ("https://jr.maxvol.pro", ""),
    ("https://jacred.viewbox.dev", "viewbox"),
    ("https://jac.stull.xyz", ""),
    ("https://nmjc.duckdns.org", ""),
];

const TOP_CACHE_TTL_SECS: u64 = 20 * 60;
static TOP_CACHE: OnceLock<Mutex<HashMap<String, (Instant, (Vec<Value>, String))>>> =
    OnceLock::new();

#[derive(Debug, Clone)]
pub(crate) struct JacRedEndpoint {
    pub(crate) url: String,
    pub(crate) api_key: String,
    pub(crate) host_label: String,
}

#[derive(Debug, Clone)]
pub struct SearchRunConfig {
    pub rutor_url: String,
    pub rutracker_url: String,
    pub rutracker_cookie: String,
    pub jacred_url: String,
    pub enable_rutor: bool,
    pub enable_rutracker: bool,
    pub enable_jacred: bool,
    pub api_key: String,
    pub matrix_url: String,
    pub vpn_proxy: Option<String>,
    pub tor_proxy: Option<String>,
    pub vpn_mode: String,
}

pub(crate) fn extract_host_label(url: &str) -> String {
    url.trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or(url)
        .to_string()
}

fn default_key_for_url(url: &str) -> &'static str {
    let lower = url.to_ascii_lowercase();
    if lower.contains("jacred.stream") {
        "pp"
    } else if lower.contains("viewbox.dev") {
        "viewbox"
    } else {
        ""
    }
}

pub(crate) fn build_jacred_endpoints(raw_input: Option<&str>, user_api_key: &str) -> Vec<JacRedEndpoint> {
    let trimmed = raw_input.unwrap_or("").trim();
    let lower_all = trimmed.to_ascii_lowercase();
    let user_key = user_api_key.trim();

    let use_public_pool = trimmed.is_empty()
        || lower_all == "auto"
        || lower_all == "all"
        || lower_all == "https://jacred.xyz"
        || lower_all == "http://jacred.xyz"
        || lower_all == "jacred.xyz";

    if use_public_pool {
        return PUBLIC_JACRED_MIRRORS
            .iter()
            .map(|(u, builtin_key)| JacRedEndpoint {
                url: (*u).to_string(),
                api_key: if !builtin_key.is_empty() {
                    (*builtin_key).to_string()
                } else {
                    user_key.to_string()
                },
                host_label: extract_host_label(u),
            })
            .collect();
    }

    let mut out = Vec::new();
    for part in trimmed.split([',', ';', '\n']) {
        let m_clean = part.trim().trim_end_matches('/');
        if m_clean.is_empty() {
            continue;
        }
        let url = if m_clean.starts_with("http://") || m_clean.starts_with("https://") {
            m_clean.to_string()
        } else if m_clean.contains(":9117")
            || m_clean.starts_with("127.0.0.1")
            || m_clean.starts_with("localhost")
        {
            format!("http://{m_clean}")
        } else {
            format!("https://{m_clean}")
        };
        if out.iter().any(|e: &JacRedEndpoint| e.url.eq_ignore_ascii_case(&url)) {
            continue;
        }
        out.push(JacRedEndpoint {
            host_label: extract_host_label(&url),
            api_key: if !user_key.is_empty() {
                user_key.to_string()
            } else {
                default_key_for_url(&url).to_string()
            },
            url,
        });
    }
    out
}

use crate::backend::search_parse::{
    fetch_jacred_top24_parallel, rutor_matrix_item_to_row, search_jacred_parallel,
};

fn deduplicate_and_sort_rows(items: Vec<Value>) -> Vec<Value> {
    let mut by_hash: HashMap<String, Value> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for item in items {
        let hash = item
            .get("infohash")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_lowercase();
        let key = if hash.len() >= 32 {
            hash
        } else {
            item.get("raw_name")
                .or_else(|| item.get("title"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase()
        };
        if key.is_empty() {
            continue;
        }
        let seeds = item.get("seeds").and_then(|v| v.as_u64()).unwrap_or(0);
        if let Some(existing) = by_hash.get_mut(&key) {
            let ex_seeds = existing.get("seeds").and_then(|v| v.as_u64()).unwrap_or(0);
            if seeds > ex_seeds {
                *existing = item;
            }
        } else {
            order.push(key.clone());
            by_hash.insert(key, item);
        }
    }

    let mut out: Vec<Value> = order.into_iter().filter_map(|k| by_hash.remove(&k)).collect();
    out.sort_by(|a, b| {
        let sa = a.get("seeds").and_then(|v| v.as_u64()).unwrap_or(0);
        let sb = b.get("seeds").and_then(|v| v.as_u64()).unwrap_or(0);
        sb.cmp(&sa)
    });
    out
}

pub async fn run_search_full(
    default_http: &Client,
    query: &str,
    cfg: &SearchRunConfig,
) -> Result<(Vec<Value>, String), String> {
    run_search_full_opts(default_http, query, cfg, &SearchQueryOptions::default()).await
}

pub async fn run_search_full_opts(
    default_http: &Client,
    query: &str,
    cfg: &SearchRunConfig,
    opts: &SearchQueryOptions,
) -> Result<(Vec<Value>, String), String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok((Vec::new(), "empty".to_string()));
    }
    let eff_opts = resolve_effective_search_opts(trimmed, opts);

    let strict_vpn = cfg.vpn_mode == "vpn";
    let client = match cfg.vpn_proxy.as_deref() {
        Some(px) => build_http_client(Some(px), 10).unwrap_or_else(|_| default_http.clone()),
        None if strict_vpn => {
            return Err("VPN-режим «Только VPN» включён, но локальный прокси (AWG/Tor) не запущен — прямой поиск заблокирован.".to_string());
        }
        None => default_http.clone(),
    };

    let rutor_fut = async {
        if cfg.enable_rutor {
            let res = search_rutor_direct_opts(
                &client,
                &cfg.rutor_url,
                trimmed,
                cfg.tor_proxy.as_deref(),
                &eff_opts,
            )
            .await;
            if res.is_err() && cfg.vpn_proxy.is_some() && cfg.vpn_mode != "vpn" {
                Some(
                    search_rutor_direct_opts(
                        default_http,
                        &cfg.rutor_url,
                        trimmed,
                        cfg.tor_proxy.as_deref(),
                        &eff_opts,
                    )
                    .await,
                )
            } else {
                Some(res)
            }
        } else {
            None
        }
    };
    let jacred_fut = async {
        if cfg.enable_jacred {
            let res = search_jacred_parallel(&client, Some(&cfg.jacred_url), &cfg.api_key, trimmed).await;
            let need_fb = match &res {
                Ok((items, _, _)) => items.is_empty(),
                Err(_) => true,
            };
            if need_fb && cfg.vpn_proxy.is_some() && cfg.vpn_mode != "vpn" {
                Some(search_jacred_parallel(default_http, Some(&cfg.jacred_url), &cfg.api_key, trimmed).await)
            } else {
                Some(res)
            }
        } else {
            None
        }
    };
    let rutracker_fut = async {
        if cfg.enable_rutracker {
            Some(
                search_rutracker_direct(
                    trimmed,
                    &cfg.rutracker_url,
                    &cfg.rutracker_cookie,
                    cfg.vpn_proxy.as_deref(),
                    cfg.tor_proxy.as_deref(),
                    &cfg.vpn_mode,
                )
                .await,
            )
        } else {
            None
        }
    };

    let (rutor_res, jacred_res, rutracker_res) = tokio::join!(rutor_fut, jacred_fut, rutracker_fut);
    let mut combined = Vec::new();
    let mut sources = Vec::new();
    let mut errors = Vec::new();
    let mut primary_ok_providers = Vec::new();

    if let Some(res) = rutor_res {
        match res {
            Ok((mut items, mirror)) => {
                let lbl = format!("RuTor ({})", extract_host_label(&mirror));
                primary_ok_providers.push(lbl.clone());
                if !items.is_empty() {
                    sources.push(lbl);
                    combined.append(&mut items);
                }
            }
            Err(err) => errors.push(err),
        }
    }
    if let Some(res) = jacred_res {
        match res {
            Ok((mut items, ok, total)) => {
                let lbl = format!("JacRed ({ok}/{total})");
                if ok > 0 {
                    primary_ok_providers.push(lbl.clone());
                }
                if !items.is_empty() {
                    sources.push(lbl);
                    combined.append(&mut items);
                }
            }
            Err(err) => errors.push(err),
        }
    }
    if let Some(res) = rutracker_res {
        match res {
            Ok(mut items) => {
                if !items.is_empty() {
                    sources.push(format!("RuTracker ({})", items.len()));
                    combined.append(&mut items);
                }
            }
            Err(err) => errors.push(err),
        }
    }

    // Level 2: smart subqueries with fuzzy filter if primary returned < 3 hits (skip for exact phrase mode)
    if combined.len() < 3 && cfg.enable_jacred && eff_opts.match_mode != "exact" {
        let subqueries = build_smart_subqueries(trimmed);
        if !subqueries.is_empty() {
            let mut broad = Vec::new();
            for sq in subqueries {
                if let Ok((mut items, _, _)) =
                    search_jacred_parallel(&client, Some(&cfg.jacred_url), &cfg.api_key, &sq).await
                {
                    broad.append(&mut items);
                }
            }
            let mut filtered = filter_rows_fuzzy(trimmed, broad);
            if !filtered.is_empty() {
                if sources.is_empty() {
                    sources.push("JacRed (smart)".to_string());
                }
                combined.append(&mut filtered);
            }
        }
    }

    // Supplemental fallback: MatriX /search?query= if few items found
    let mtx = cfg.matrix_url.trim().trim_end_matches('/');
    if combined.len() < 15 && !mtx.is_empty() {
        if let Ok(mut endpoint) = url::Url::parse(&format!("{mtx}/search")) {
            endpoint.query_pairs_mut().append_pair("query", trimmed);
            if let Ok(resp) = default_http.get(endpoint).timeout(Duration::from_secs(5)).send().await {
                if resp.status().is_success() {
                    if let Ok(val) = resp.json::<Value>().await {
                        if let Some(arr) = val.as_array() {
                            let mut added = 0usize;
                            for (i, it) in arr.iter().take(60).enumerate() {
                                combined.push(rutor_matrix_item_to_row(it, i));
                                added += 1;
                            }
                            if added > 0 {
                                sources.push("RuTor (MatriX)".to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    let deduped = deduplicate_and_sort_rows(combined);
    let rows = apply_search_query_options(deduped, trimmed, &eff_opts);
    if !rows.is_empty() || !sources.is_empty() {
        return Ok((rows, sources.join(" + ")));
    }
    if errors.is_empty() {
        Ok((Vec::new(), "RuTor + JacRed".to_string()))
    } else if !primary_ok_providers.is_empty() {
        Ok((
            Vec::new(),
            format!("{} (часть источников недоступна: {})", primary_ok_providers.join(" + "), errors.join(" · ")),
        ))
    } else {
        Err(errors.join(" · "))
    }
}

pub async fn fetch_top24_full(
    default_http: &Client,
    period: &str,
    cfg: &SearchRunConfig,
) -> Result<(Vec<Value>, String), String> {
    let norm_period = if period.trim().is_empty() { "24h" } else { period.trim() };
    let cache = TOP_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some((cached_at, cached)) = guard.get(norm_period) {
            if cached_at.elapsed() < Duration::from_secs(TOP_CACHE_TTL_SECS) && !cached.0.is_empty() {
                return Ok(cached.clone());
            }
        }
    }

    let strict_vpn = cfg.vpn_mode == "vpn";
    let client = match cfg.vpn_proxy.as_deref() {
        Some(px) => build_http_client(Some(px), 10).unwrap_or_else(|_| default_http.clone()),
        None if strict_vpn => {
            return Err("VPN-режим «Только VPN» включён, но локальный прокси (AWG/Tor) не запущен — прямой поиск заблокирован.".to_string());
        }
        None => default_http.clone(),
    };

    let mut errors = Vec::new();
    let mut fallback_note: Option<String> = None;

    if crate::backend::search_rutor_top::is_rutor_top_section_id(norm_period) {
        if !cfg.enable_rutor {
            return Err("Источник RuTor отключён в настройках поиска.".to_string());
        }
        let mut res = crate::backend::search_rutor_top::fetch_rutor_top_section(
            &client,
            &cfg.rutor_url,
            cfg.tor_proxy.as_deref(),
            norm_period,
        )
        .await;
        if res.is_err() && cfg.vpn_proxy.is_some() && cfg.vpn_mode != "vpn" {
            res = crate::backend::search_rutor_top::fetch_rutor_top_section(
                default_http,
                &cfg.rutor_url,
                cfg.tor_proxy.as_deref(),
                norm_period,
            )
            .await;
        }
        return match res {
            Ok(outcome) => {
                let mut rows = deduplicate_and_sort_rows(outcome.rows);
                rows.truncate(150);
                let src_mode = if outcome.from_cache { "cache" } else { "network" };
                let fb_tag = if outcome.fallback_flat { " · fallback:flat" } else { "" };
                let label = format!(
                    "RuTor /top [{norm_period}] ({}, {src_mode}, {} секций{fb_tag})",
                    extract_host_label(&outcome.mirror),
                    outcome.total_sections
                );
                Ok((rows, label))
            }
            Err(err) => Err(err),
        };
    }

    let is_extended_collection = matches!(
        norm_period,
        "month" | "year" | "top_all" | "top_5y" | "top_series" | "top_4k" | "top_ru"
    );

    if is_extended_collection && cfg.enable_rutor {
        match crate::backend::search_tops::fetch_rutor_top_collection(
            &client,
            &cfg.rutor_url,
            cfg.tor_proxy.as_deref(),
            norm_period,
        )
        .await
        {
            Ok((items, mirror)) if !items.is_empty() => {
                let mut rows = deduplicate_and_sort_rows(items);
                rows.truncate(150);
                let label = format!("RuTor {norm_period} ({})", extract_host_label(&mirror));
                let result = (rows, label);
                if let Ok(mut guard) = cache.lock() {
                    guard.insert(norm_period.to_string(), (Instant::now(), result.clone()));
                }
                return Ok(result);
            }
            Ok(_) => {
                fallback_note = Some(format!("fallback:{norm_period}:empty"));
                errors.push(format!("Подборка {norm_period}: пустой ответ, откат на общий Топ"));
            }
            Err(err) => {
                fallback_note = Some(format!("fallback:{norm_period}"));
                errors.push(format!("Подборка {norm_period}: откат на общий Топ ({err})"));
            }
        }
    }

    let rutor_fut = async {
        if cfg.enable_rutor {
            if cfg.vpn_mode == "vpn" && cfg.vpn_proxy.is_none() && cfg.tor_proxy.is_none() {
                return (Some(Err("VPN/Tor не запущен (режим «Только VPN»)".to_string())), 0u128);
            }
            let t0 = Instant::now();
            let res = fetch_rutor_top24(&client, &cfg.rutor_url, cfg.tor_proxy.as_deref()).await;
            let final_res = if res.is_err() && cfg.vpn_proxy.is_some() && cfg.vpn_mode != "vpn" {
                fetch_rutor_top24(default_http, &cfg.rutor_url, cfg.tor_proxy.as_deref()).await
            } else {
                res
            };
            (Some(final_res), t0.elapsed().as_millis())
        } else {
            (None, 0u128)
        }
    };
    let jacred_fut = async {
        if cfg.enable_jacred {
            if cfg.vpn_mode == "vpn" && cfg.vpn_proxy.is_none() {
                return (Some(Err("VPN не запущен (режим «Только VPN»)".to_string())), 0u128);
            }
            let t0 = Instant::now();
            let inner = async {
                let res = fetch_jacred_top24_parallel(&client, Some(&cfg.jacred_url), &cfg.api_key).await;
                let need_fb = match &res {
                    Ok((items, _, _)) => items.is_empty(),
                    Err(_) => true,
                };
                if need_fb && cfg.vpn_proxy.is_some() && cfg.vpn_mode != "vpn" {
                    fetch_jacred_top24_parallel(default_http, Some(&cfg.jacred_url), &cfg.api_key).await
                } else {
                    res
                }
            };
            let res = match tokio::time::timeout(Duration::from_millis(3500), inner).await {
                Ok(r) => r,
                Err(_) => Err("JacRed Top: timeout 3.5s".to_string()),
            };
            (Some(res), t0.elapsed().as_millis())
        } else {
            (None, 0u128)
        }
    };

    let ((rutor_res, rutor_ms), (jacred_res, jacred_ms)) = tokio::join!(rutor_fut, jacred_fut);
    let mut combined = Vec::new();
    let mut sources = Vec::new();
    if let Some(note) = fallback_note {
        sources.push(note);
    }

    if let Some(res) = rutor_res {
        match res {
            Ok((mut items, mirror)) => {
                if !items.is_empty() {
                    sources.push(format!("RuTor Top24 ({}, {}ms)", extract_host_label(&mirror), rutor_ms));
                    combined.append(&mut items);
                }
            }
            Err(err) => errors.push(err),
        }
    }
    if let Some(res) = jacred_res {
        match res {
            Ok((mut items, ok, total)) => {
                if !items.is_empty() {
                    sources.push(format!("JacRed Top ({ok}/{total}, {}ms)", jacred_ms));
                    combined.append(&mut items);
                }
            }
            Err(err) => errors.push(err),
        }
    }

    let mut rows = deduplicate_and_sort_rows(combined);
    rows.truncate(150);

    if !rows.is_empty() {
        let result = (rows, sources.join(" + "));
        let is_fallback = sources.iter().any(|s| s.starts_with("fallback:"));
        if !is_fallback {
            if let Ok(mut guard) = cache.lock() {
                guard.insert(norm_period.to_string(), (Instant::now(), result.clone()));
            }
        }
        return Ok(result);
    }

    Err(if errors.is_empty() {
        "Топ-24 сейчас недоступен (проверьте сеть или включите AWG / Tor)".to_string()
    } else {
        errors.join(" · ")
    })
}

pub async fn run_search(
    http: &Client,
    query: &str,
    custom_mirror: Option<&str>,
    api_key: Option<&str>,
    matrix_url: Option<&str>,
) -> Result<(Vec<Value>, String), String> {
    let cfg = SearchRunConfig {
        rutor_url: "auto".to_string(),
        rutracker_url: "https://rutracker.org".to_string(),
        rutracker_cookie: String::new(),
        jacred_url: custom_mirror.unwrap_or("auto").to_string(),
        enable_rutor: true,
        enable_rutracker: true,
        enable_jacred: true,
        api_key: api_key.unwrap_or("").to_string(),
        matrix_url: matrix_url.unwrap_or("").to_string(),
        vpn_proxy: None,
        tor_proxy: None,
        vpn_mode: "auto".to_string(),
    };
    run_search_full(http, query, &cfg).await
}

pub fn merge_unique_hashes_count(rows: &[Value]) -> usize {
    let set: HashSet<String> = rows
        .iter()
        .filter_map(|r| r.get("infohash").and_then(|v| v.as_str()).map(|s| s.to_lowercase()))
        .collect();
    set.len()
}
