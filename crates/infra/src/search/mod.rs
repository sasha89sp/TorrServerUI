pub mod jacred;
pub mod rutor;
pub mod rutracker;

use reqwest::Client;
use torrserver_core::{deduplicate_search_results, SearchResult, SearchSettings};

pub use rutracker::fetch_rutracker_topic_magnet;

#[derive(Debug, Clone, Default)]
pub struct SearchAggregateOutcome {
    pub results: Vec<SearchResult>,
    pub warnings: Vec<String>,
}

fn build_general_client(proxy_url: Option<&str>, timeout_secs: u64) -> Client {
    crate::vpn_proxy::build_search_http_client(proxy_url, 4, timeout_secs)
        .unwrap_or_else(|_| Client::new())
}

/// Runs concurrent searches across all enabled providers (RuTor, RuTracker, JacRed)
/// and deduplicates results by infohash / normalized title.
pub async fn run_aggregated_search(
    cfg: &SearchSettings,
    rutracker_cookie: &str,
    query: &str,
) -> SearchAggregateOutcome {
    run_aggregated_search_with_proxy(cfg, rutracker_cookie, query, None).await
}

/// Runs concurrent searches through an optional `socks5h://` proxy (AmneziaWG) when active.
pub async fn run_aggregated_search_with_proxy(
    cfg: &SearchSettings,
    rutracker_cookie: &str,
    query: &str,
    vpn_socks5h_proxy: Option<&str>,
) -> SearchAggregateOutcome {
    let q = query.trim();
    if q.is_empty() {
        return SearchAggregateOutcome::default();
    }
    let timeout_secs = if vpn_socks5h_proxy.is_some() { 6 } else { 4 };
    let client = build_general_client(vpn_socks5h_proxy, timeout_secs);
    let effective_rt_proxy = vpn_socks5h_proxy
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cfg.rutracker_proxy);

    let rutor_fut = async {
        if cfg.enable_rutor {
            Some(rutor::search_rutor(&client, &cfg.rutor_url, q).await)
        } else {
            None
        }
    };
    let rutracker_fut = async {
        if cfg.enable_rutracker {
            Some(
                rutracker::search_rutracker(
                    &cfg.rutracker_url,
                    effective_rt_proxy,
                    rutracker_cookie,
                    q,
                )
                .await,
            )
        } else {
            None
        }
    };
    let jacred_fut = async {
        if cfg.enable_jacred {
            Some(jacred::search_jacred(&client, &cfg.jacred_url, q).await)
        } else {
            None
        }
    };

    let (rutor_res, rutracker_res, jacred_res) = tokio::join!(rutor_fut, rutracker_fut, jacred_fut);

    let mut combined = Vec::new();
    let mut warnings = Vec::new();
    for res in [rutor_res, rutracker_res, jacred_res].into_iter().flatten() {
        match res {
            Ok(mut items) => combined.append(&mut items),
            Err(err) => warnings.push(err),
        }
    }

    let mut results = deduplicate_search_results(combined);
    results.sort_by(|a, b| b.seeds.cmp(&a.seeds));
    SearchAggregateOutcome { results, warnings }
}

/// Fetches Top 24h trending torrents concurrently from RuTor `/top` and JacRed popular feed
/// with automatic deduplication.
pub async fn run_top24_fetch(cfg: &SearchSettings) -> SearchAggregateOutcome {
    run_top24_fetch_with_proxy(cfg, None).await
}

/// Fetches Top 24h trending torrents via optional `socks5h://` proxy (AmneziaWG).
pub async fn run_top24_fetch_with_proxy(
    cfg: &SearchSettings,
    vpn_socks5h_proxy: Option<&str>,
) -> SearchAggregateOutcome {
    let timeout_secs = if vpn_socks5h_proxy.is_some() { 6 } else { 4 };
    let client = build_general_client(vpn_socks5h_proxy, timeout_secs);

    let rutor_fut = async {
        if cfg.enable_rutor {
            Some(rutor::fetch_rutor_top24(&client, &cfg.rutor_url).await)
        } else {
            None
        }
    };
    let jacred_fut = async {
        if cfg.enable_jacred {
            Some(jacred::fetch_jacred_top24(&client, &cfg.jacred_url).await)
        } else {
            None
        }
    };

    let (rutor_res, jacred_res) = tokio::join!(rutor_fut, jacred_fut);
    let mut combined = Vec::new();
    let mut warnings = Vec::new();
    for res in [rutor_res, jacred_res].into_iter().flatten() {
        match res {
            Ok(mut items) => combined.append(&mut items),
            Err(err) => warnings.push(err),
        }
    }

    let mut results = deduplicate_search_results(combined);
    results.sort_by(|a, b| b.seeds.cmp(&a.seeds));
    SearchAggregateOutcome { results, warnings }
}
