pub mod jacred;
pub mod jacred_parse;
pub mod rutor;
pub mod rutracker;

use reqwest::Client;
use torrserver_core::{deduplicate_search_results, SearchResult, SearchSettings};

pub use jacred::{test_jacred_connection, test_jacred_detailed, JacRedTestReport};
pub use rutracker::fetch_rutracker_topic_magnet;

#[derive(Debug, Clone, Default)]
pub struct SearchAggregateOutcome {
    pub results: Vec<SearchResult>,
    pub warnings: Vec<String>,
    pub provider_statuses: Vec<String>,
}

pub fn build_search_client(proxy_url: Option<&str>, timeout_secs: u64) -> Client {
    crate::vpn_proxy::build_search_http_client(proxy_url, 5, timeout_secs)
        .unwrap_or_else(|_| Client::new())
}

/// Runs concurrent searches across all enabled providers (RuTor, RuTracker, JacRed)
/// and deduplicates results by infohash / normalized title.
pub async fn run_aggregated_search(
    cfg: &SearchSettings,
    rutracker_cookie: &str,
    jacred_api_key: &str,
    query: &str,
) -> SearchAggregateOutcome {
    run_aggregated_search_with_proxy(cfg, rutracker_cookie, jacred_api_key, query, None).await
}

/// Runs concurrent searches through an optional `socks5h://` proxy (AmneziaWG) when active.
pub async fn run_aggregated_search_with_proxy(
    cfg: &SearchSettings,
    rutracker_cookie: &str,
    jacred_api_key: &str,
    query: &str,
    vpn_socks5h_proxy: Option<&str>,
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
            Some(("RuTor", rutor::search_rutor(&client, &cfg.rutor_url, q).await))
        } else {
            None
        }
    };
    let rutracker_fut = async {
        if cfg.enable_rutracker {
            Some((
                "RuTracker",
                rutracker::search_rutracker(
                    &cfg.rutracker_url,
                    effective_rt_proxy,
                    rutracker_cookie,
                    q,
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
                jacred::search_jacred_parallel(&client, &cfg.jacred_url, jacred_api_key, q).await,
            )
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
                let status = if jr.total > 1 {
                    format!("JacRed: {} ({}/{})", jr.items.len(), jr.responded, jr.total)
                } else {
                    format!("JacRed: {}", jr.items.len())
                };
                provider_statuses.push(status);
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
    let timeout_secs = if vpn_socks5h_proxy.is_some() { 10 } else { 8 };
    let client = build_search_client(vpn_socks5h_proxy, timeout_secs);

    let rutor_fut = async {
        if cfg.enable_rutor {
            Some(("RuTor", rutor::fetch_rutor_top24(&client, &cfg.rutor_url).await))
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
                let status = if jr.total > 1 {
                    format!("JacRed: {} ({}/{})", jr.items.len(), jr.responded, jr.total)
                } else {
                    format!("JacRed: {}", jr.items.len())
                };
                provider_statuses.push(status);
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
    }
}
