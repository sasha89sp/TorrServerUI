pub mod jacred;
pub mod jacred_parse;
pub mod rutor;
pub mod rutor_top;
pub mod rutracker;
pub mod smart;

use reqwest::Client;
use std::time::Instant;
use tokio::task::JoinSet;
use torrserver_core::{deduplicate_search_results, ActivityStatus, SearchResult, SearchSettings};

use crate::activity_trace::{trace_step, trace_step_timed};

pub use jacred::{test_jacred_connection, test_jacred_detailed, JacRedTestReport};
pub use rutor_top::{run_top_period_fetch_with_proxies, run_top_period_fetch_with_proxy};
pub use rutracker::fetch_rutracker_topic_magnet;

#[derive(Debug, Clone, Default)]
pub struct SearchAggregateOutcome {
    pub results: Vec<SearchResult>,
    pub warnings: Vec<String>,
    pub provider_statuses: Vec<String>,
    pub corrected_query: Option<String>,
    pub smart_fallback_used: bool,
}

pub fn build_search_client(proxy_url: Option<&str>, timeout_secs: u64) -> Client {
    crate::vpn_proxy::build_search_http_client(proxy_url, 5, timeout_secs)
        .unwrap_or_else(|_| Client::new())
}

/// Runs concurrent searches across all enabled providers (RuTor, RuTracker, JacRed)
/// with 3-level smart fallback and deduplication by infohash / normalized title.
pub async fn run_aggregated_search(
    cfg: &SearchSettings,
    rutracker_cookie: &str,
    jacred_api_key: &str,
    query: &str,
) -> SearchAggregateOutcome {
    run_aggregated_search_with_proxy(cfg, rutracker_cookie, jacred_api_key, query, None).await
}

async fn run_provider_pass(
    client: &Client,
    cfg: &SearchSettings,
    effective_rt_proxy: &str,
    tor_socks5h_proxy: Option<&str>,
    rutracker_cookie: &str,
    jacred_api_key: &str,
    q: &str,
) -> (Vec<SearchResult>, Vec<String>, Vec<String>) {
    let rutor_fut = async {
        if cfg.enable_rutor {
            Some((
                "RuTor",
                rutor::search_rutor_in_category_with_tor(
                    client,
                    &cfg.rutor_url,
                    q,
                    0,
                    tor_socks5h_proxy,
                )
                .await,
            ))
        } else {
            None
        }
    };
    let rutracker_fut = async {
        if cfg.enable_rutracker {
            Some((
                "RuTracker",
                rutracker::search_rutracker_in_forums_with_tor(
                    &cfg.rutracker_url,
                    effective_rt_proxy,
                    tor_socks5h_proxy,
                    rutracker_cookie,
                    q,
                    &[],
                )
                .await,
            ))
        } else {
            None
        }
    };
    let jacred_fut = async {
        if cfg.enable_jacred {
            Some(
                jacred::search_jacred_parallel(client, &cfg.jacred_url, jacred_api_key, q).await,
            )
        } else {
            None
        }
    };

    let t0 = Instant::now();
    let (rutor_res, rutracker_res, jacred_res) = tokio::join!(rutor_fut, rutracker_fut, jacred_fut);
    let pass_ms = t0.elapsed().as_millis() as u64;

    let mut combined = Vec::new();
    let mut warnings = Vec::new();
    let mut provider_statuses = Vec::new();
    for (name, res) in [rutor_res, rutracker_res].into_iter().flatten() {
        match res {
            Ok(mut items) => {
                let st = if items.is_empty() { ActivityStatus::Skipped } else { ActivityStatus::Success };
                trace_step_timed("Поиск", st, format!("Найдено раздач: {}", items.len()), name, pass_ms, q);
                provider_statuses.push(format!("{name}: {}", items.len()));
                combined.append(&mut items);
            }
            Err(err) => {
                trace_step_timed("Поиск", ActivityStatus::Retry, "Ошибка трекера", name, pass_ms, &err);
                provider_statuses.push(format!("{name}: ошибка"));
                warnings.push(err);
            }
        }
    }
    if let Some(j_res) = jacred_res {
        match j_res {
            Ok(mut jr) => {
                let status = if jr.total > 1 {
                    format!("JacRed: {} ({}/{})", jr.items.len(), jr.responded, jr.total)
                } else {
                    format!("JacRed: {}", jr.items.len())
                };
                let st = if jr.items.is_empty() { ActivityStatus::Skipped } else { ActivityStatus::Success };
                trace_step_timed("Поиск", st, format!("Найдено: {} ({}/{})", jr.items.len(), jr.responded, jr.total), "JacRed", pass_ms, q);
                provider_statuses.push(status);
                combined.append(&mut jr.items);
            }
            Err(err) => {
                trace_step_timed("Поиск", ActivityStatus::Retry, "Ошибка индексатора JacRed", "JacRed", pass_ms, &err);
                provider_statuses.push("JacRed: ошибка".to_string());
                warnings.push(err);
            }
        }
    }

    (combined, warnings, provider_statuses)
}

/// Runs concurrent searches through an optional `socks5h://` proxy (AmneziaWG) when active.
/// Automatically applies Level 1 (RuTor all-words), Level 2 (smart sub-queries + local fuzzy filter),
/// and Level 3 (keyless canonical title auto-correction) when exact search finds too few results.
pub async fn run_aggregated_search_with_proxy(
    cfg: &SearchSettings,
    rutracker_cookie: &str,
    jacred_api_key: &str,
    query: &str,
    vpn_socks5h_proxy: Option<&str>,
) -> SearchAggregateOutcome {
    run_aggregated_search_with_proxies(
        cfg,
        rutracker_cookie,
        jacred_api_key,
        query,
        vpn_socks5h_proxy,
        None,
    )
    .await
}

pub async fn run_aggregated_search_with_proxies(
    cfg: &SearchSettings,
    rutracker_cookie: &str,
    jacred_api_key: &str,
    query: &str,
    vpn_socks5h_proxy: Option<&str>,
    tor_socks5h_proxy: Option<&str>,
) -> SearchAggregateOutcome {
    let q = query.trim();
    if q.is_empty() {
        return SearchAggregateOutcome::default();
    }
    let timeout_secs = if vpn_socks5h_proxy.is_some() { 10 } else { 8 };
    let client = build_search_client(vpn_socks5h_proxy, timeout_secs);
    let effective_rt_proxy = vpn_socks5h_proxy
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cfg.rutracker_proxy);

    // Level 1: Primary search across all enabled providers (RuTor uses mode 100 all-words).
    let (mut combined, mut warnings, mut provider_statuses) = run_provider_pass(
        &client,
        cfg,
        effective_rt_proxy,
        tor_socks5h_proxy,
        rutracker_cookie,
        jacred_api_key,
        q,
    )
    .await;

    let mut results = deduplicate_search_results(std::mem::take(&mut combined));
    let mut smart_fallback_used = false;
    let mut corrected_query: Option<String> = None;

    // Level 2: Smart sub-queries + local fuzzy token filter (fixes missing prepositions like "и"
    // on JacRed substring indexes and minor punctuation differences).
    if results.len() < 3 && cfg.enable_jacred {
        trace_step("Поиск", ActivityStatus::Retry, "Мало результатов — запуск умных подзапросов", "SmartSearch", q);
        let subqueries = smart::build_smart_subqueries(q);
        if !subqueries.is_empty() {
            let mut set = JoinSet::new();
            for sq in subqueries {
                let cl = client.clone();
                let j_url = cfg.jacred_url.clone();
                let j_key = jacred_api_key.to_string();
                set.spawn(async move {
                    jacred::search_jacred_parallel(&cl, &j_url, &j_key, &sq)
                        .await
                        .map(|r| r.items)
                        .unwrap_or_default()
                });
            }
            let mut broad = Vec::new();
            while let Some(joined) = set.join_next().await {
                if let Ok(mut items) = joined {
                    broad.append(&mut items);
                }
            }
            let filtered = smart::filter_and_rank_fuzzy(q, deduplicate_search_results(broad));
            if !filtered.is_empty() {
                let prev_len = results.len();
                results.extend(filtered);
                results = deduplicate_search_results(results);
                if results.len() > prev_len {
                    smart_fallback_used = true;
                }
            }
        }
    }

    // Level 3: Canonical title auto-correction via keyless RuWikipedia / iTunes / Wikidata
    // when typos or phrasing prevented trackers from finding enough results.
    if results.len() < 3 {
        if let Some(canonical) = smart::resolve_canonical_title(&client, q).await {
            trace_step("Поиск", ActivityStatus::Retry, format!("Автокоррекция запроса → «{canonical}»"), "CanonicalTitle", q);
            let (mut c_items, c_warns, c_statuses) = run_provider_pass(
                &client,
                cfg,
                effective_rt_proxy,
                tor_socks5h_proxy,
                rutracker_cookie,
                jacred_api_key,
                &canonical,
            )
            .await;
            if !c_items.is_empty() {
                results.append(&mut c_items);
                results = deduplicate_search_results(results);
                corrected_query = Some(canonical);
                provider_statuses = c_statuses;
                if warnings.is_empty() {
                    warnings = c_warns;
                }
            }
        }
    }

    results.sort_by(|a, b| b.seeds.cmp(&a.seeds));
    SearchAggregateOutcome {
        results,
        warnings,
        provider_statuses,
        corrected_query,
        smart_fallback_used,
    }
}

/// Fetches Top 24h trending torrents concurrently from RuTor `/top` and JacRed popular feed
/// with automatic deduplication.
pub async fn run_top24_fetch(cfg: &SearchSettings, jacred_api_key: &str) -> SearchAggregateOutcome {
    run_top24_fetch_with_proxy(cfg, jacred_api_key, None).await
}

/// Fetches Top 24h trending torrents via optional `socks5h://` proxy (AmneziaWG).
pub async fn run_top24_fetch_with_proxy(
    cfg: &SearchSettings,
    jacred_api_key: &str,
    vpn_socks5h_proxy: Option<&str>,
) -> SearchAggregateOutcome {
    run_top24_fetch_with_proxies(cfg, jacred_api_key, vpn_socks5h_proxy, None).await
}

pub async fn run_top24_fetch_with_proxies(
    cfg: &SearchSettings,
    jacred_api_key: &str,
    vpn_socks5h_proxy: Option<&str>,
    tor_socks5h_proxy: Option<&str>,
) -> SearchAggregateOutcome {
    let timeout_secs = if vpn_socks5h_proxy.is_some() { 10 } else { 8 };
    let client = build_search_client(vpn_socks5h_proxy, timeout_secs);

    let rutor_fut = async {
        if cfg.enable_rutor {
            Some((
                "RuTor",
                rutor::fetch_rutor_top24_with_tor(&client, &cfg.rutor_url, tor_socks5h_proxy).await,
            ))
        } else {
            None
        }
    };
    let jacred_fut = async {
        if cfg.enable_jacred {
            Some(
                jacred::fetch_jacred_top24_parallel(&client, &cfg.jacred_url, jacred_api_key).await,
            )
        } else {
            None
        }
    };

    let (rutor_res, jacred_res) = tokio::join!(rutor_fut, jacred_fut);
    let mut combined = Vec::new();
    let mut warnings = Vec::new();
    let mut provider_statuses = Vec::new();
    if let Some((name, res)) = rutor_res {
        match res {
            Ok(mut items) => {
                provider_statuses.push(format!("{name}: {}", items.len()));
                combined.append(&mut items);
            }
            Err(err) => {
                provider_statuses.push(format!("{name}: ошибка"));
                warnings.push(err);
            }
        }
    }
    if let Some(j_res) = jacred_res {
        match j_res {
            Ok(mut jr) => {
                if !jr.items.is_empty() {
                    let status = if jr.total > 1 {
                        format!("JacRed: {} ({}/{})", jr.items.len(), jr.responded, jr.total)
                    } else {
                        format!("JacRed: {}", jr.items.len())
                    };
                    provider_statuses.push(status);
                }
                combined.append(&mut jr.items);
            }
            Err(err) => {
                provider_statuses.push("JacRed: ошибка".to_string());
                warnings.push(err);
            }
        }
    }

    let mut results = deduplicate_search_results(combined);
    results.sort_by(|a, b| b.seeds.cmp(&a.seeds));
    SearchAggregateOutcome {
        results,
        warnings,
        provider_statuses,
        corrected_query: None,
        smart_fallback_used: false,
    }
}

/// Runs music-focused tracker search targeting RuTor category (`c=2` Music) and specific
/// RuTracker music forum IDs, with JacRed in parallel and optional AmneziaWG proxy.
pub async fn run_music_search_with_proxy(
    cfg: &SearchSettings,
    rutracker_cookie: &str,
    jacred_api_key: &str,
    query: &str,
    rutracker_forums: &[u32],
    rutor_category: u32,
    vpn_socks5h_proxy: Option<&str>,
) -> SearchAggregateOutcome {
    run_music_search_with_proxies(
        cfg,
        rutracker_cookie,
        jacred_api_key,
        query,
        rutracker_forums,
        rutor_category,
        vpn_socks5h_proxy,
        None,
    )
    .await
}

pub async fn run_music_search_with_proxies(
    cfg: &SearchSettings,
    rutracker_cookie: &str,
    jacred_api_key: &str,
    query: &str,
    rutracker_forums: &[u32],
    rutor_category: u32,
    vpn_socks5h_proxy: Option<&str>,
    tor_socks5h_proxy: Option<&str>,
) -> SearchAggregateOutcome {
    let q = query.trim();
    if q.is_empty() {
        return SearchAggregateOutcome::default();
    }
    let timeout_secs = if vpn_socks5h_proxy.is_some() { 10 } else { 8 };
    let client = build_search_client(vpn_socks5h_proxy, timeout_secs);
    let effective_rt_proxy = vpn_socks5h_proxy
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cfg.rutracker_proxy);

    let rutor_fut = async {
        if cfg.enable_rutor {
            Some((
                "RuTor",
                rutor::search_rutor_in_category_with_tor(
                    &client,
                    &cfg.rutor_url,
                    q,
                    rutor_category,
                    tor_socks5h_proxy,
                )
                .await,
            ))
        } else {
            None
        }
    };
    let rutracker_fut = async {
        if cfg.enable_rutracker {
            Some((
                "RuTracker",
                rutracker::search_rutracker_in_forums_with_tor(
                    &cfg.rutracker_url,
                    effective_rt_proxy,
                    tor_socks5h_proxy,
                    rutracker_cookie,
                    q,
                    rutracker_forums,
                )
                .await,
            ))
        } else {
            None
        }
    };
    let jacred_fut = async {
        if cfg.enable_jacred {
            Some(jacred::search_jacred_parallel(&client, &cfg.jacred_url, jacred_api_key, q).await)
        } else {
            None
        }
    };

    let (rutor_res, rutracker_res, jacred_res) = tokio::join!(rutor_fut, rutracker_fut, jacred_fut);
    let mut combined = Vec::new();
    let mut warnings = Vec::new();
    let mut provider_statuses = Vec::new();

    for (name, res) in [rutor_res, rutracker_res].into_iter().flatten() {
        match res {
            Ok(mut items) => {
                provider_statuses.push(format!("{name}: {}", items.len()));
                combined.append(&mut items);
            }
            Err(err) => {
                provider_statuses.push(format!("{name}: ошибка"));
                warnings.push(err);
            }
        }
    }
    if let Some(j_res) = jacred_res {
        match j_res {
            Ok(mut jr) => {
                provider_statuses.push(format!("JacRed: {}", jr.items.len()));
                combined.append(&mut jr.items);
            }
            Err(err) => {
                provider_statuses.push("JacRed: ошибка".to_string());
                warnings.push(err);
            }
        }
    }

    let mut results = deduplicate_search_results(combined);
    results.sort_by(|a, b| b.seeds.cmp(&a.seeds));
    SearchAggregateOutcome {
        results,
        warnings,
        provider_statuses,
        corrected_query: None,
        smart_fallback_used: false,
    }
}

