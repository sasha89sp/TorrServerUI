pub mod jacred;
pub mod rutor;
pub mod rutracker;

use reqwest::Client;
use std::time::Duration;
use torrserver_core::{deduplicate_search_results, SearchResult, SearchSettings};

pub use rutracker::fetch_rutracker_topic_magnet;

#[derive(Debug, Clone, Default)]
pub struct SearchAggregateOutcome {
    pub results: Vec<SearchResult>,
    pub warnings: Vec<String>,
}

fn build_general_client() -> Client {
    Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) TorrServerUI/0.5")
        .build()
        .unwrap_or_else(|_| Client::new())
}

/// Runs concurrent searches across all enabled providers (RuTor, RuTracker, JacRed)
/// and deduplicates results by infohash / normalized title.
pub async fn run_aggregated_search(
    cfg: &SearchSettings,
    rutracker_cookie: &str,
    query: &str,
) -> SearchAggregateOutcome {
    let q = query.trim();
    if q.is_empty() {
        return SearchAggregateOutcome::default();
    }
    let client = build_general_client();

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
                    &cfg.rutracker_proxy,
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
    let client = build_general_client();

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
