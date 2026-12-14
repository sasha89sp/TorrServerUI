use chrono::Utc;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use torrserver_core::{
    deduplicate_search_results, is_onion_url, parse_mirror_list, SearchResult, SearchSettings,
    SearchTopPeriod, DEFAULT_RUTOR_MIRRORS,
};

use super::{
    build_search_client, jacred, run_top24_fetch_with_proxies, rutor, SearchAggregateOutcome,
};

const TOP_CACHE_TTL_SECS: u64 = 20 * 60;

static TOP_PERIOD_CACHE: OnceLock<Mutex<HashMap<SearchTopPeriod, (Instant, SearchAggregateOutcome)>>> =
    OnceLock::new();

fn top_cache() -> &'static Mutex<HashMap<SearchTopPeriod, (Instant, SearchAggregateOutcome)>> {
    TOP_PERIOD_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Fetches Top trending torrents for the requested period (`24h`, `Month`, `3M`, `6M`, `Year`)
/// with a 20-minute per-period cache.
pub async fn run_top_period_fetch_with_proxy(
    cfg: &SearchSettings,
    jacred_api_key: &str,
    period: SearchTopPeriod,
    vpn_socks5h_proxy: Option<&str>,
) -> SearchAggregateOutcome {
    run_top_period_fetch_with_proxies(cfg, jacred_api_key, period, vpn_socks5h_proxy, None).await
}

pub async fn run_top_period_fetch_with_proxies(
    cfg: &SearchSettings,
    jacred_api_key: &str,
    period: SearchTopPeriod,
    vpn_socks5h_proxy: Option<&str>,
    tor_socks5h_proxy: Option<&str>,
) -> SearchAggregateOutcome {
    if let Ok(guard) = top_cache().lock() {
        if let Some((cached_at, outcome)) = guard.get(&period) {
            if cached_at.elapsed() < Duration::from_secs(TOP_CACHE_TTL_SECS)
                && !outcome.results.is_empty()
            {
                return outcome.clone();
            }
        }
    }

    let outcome = if period == SearchTopPeriod::Day24h {
        run_top24_fetch_with_proxies(cfg, jacred_api_key, vpn_socks5h_proxy, tor_socks5h_proxy)
            .await
    } else {
        fetch_extended_top_period(
            cfg,
            jacred_api_key,
            period,
            vpn_socks5h_proxy,
            tor_socks5h_proxy,
        )
        .await
    };

    if !outcome.results.is_empty() {
        if let Ok(mut guard) = top_cache().lock() {
            guard.insert(period, (Instant::now(), outcome.clone()));
        }
    }
    outcome
}

async fn fetch_extended_top_period(
    cfg: &SearchSettings,
    jacred_api_key: &str,
    period: SearchTopPeriod,
    vpn_socks5h_proxy: Option<&str>,
    tor_socks5h_proxy: Option<&str>,
) -> SearchAggregateOutcome {
    let timeout_secs = if vpn_socks5h_proxy.is_some() { 11 } else { 9 };
    let client = build_search_client(vpn_socks5h_proxy, timeout_secs);
    let mirrors = parse_mirror_list(&cfg.rutor_url, DEFAULT_RUTOR_MIRRORS);

    let rutor_fut = async {
        if !cfg.enable_rutor || mirrors.is_empty() {
            return None;
        }
        let mut last_err = None;
        for base in &mirrors {
            let active_client = if is_onion_url(base) {
                let Some(tor_url) = tor_socks5h_proxy.map(str::trim).filter(|s| !s.is_empty()) else {
                    last_err = Some("Для .onion зеркала RuTor требуется встроенный Tor.".to_string());
                    continue;
                };
                match crate::vpn_proxy::build_search_http_client(Some(tor_url), 12, 20) {
                    Ok(c) => c,
                    Err(e) => {
                        last_err = Some(e);
                        continue;
                    }
                }
            } else {
                client.clone()
            };
            let urls = [
                format!("{base}/browse/0/1/0/2"),
                format!("{base}/browse/1/1/0/2"),
                format!("{base}/browse/0/5/0/2"),
                format!("{base}/browse/0/4/0/2"),
                format!("{base}/browse/0/16/0/2"),
            ];
            let (u0, u1, u2, u3, u4) = tokio::join!(
                rutor::fetch_and_parse_rutor(&active_client, base, &urls[0]),
                rutor::fetch_and_parse_rutor(&active_client, base, &urls[1]),
                rutor::fetch_and_parse_rutor(&active_client, base, &urls[2]),
                rutor::fetch_and_parse_rutor(&active_client, base, &urls[3]),
                rutor::fetch_and_parse_rutor(&active_client, base, &urls[4]),
            );
            let mut all = Vec::new();
            for res in [u0, u1, u2, u3, u4] {
                match res {
                    Ok(mut items) => all.append(&mut items),
                    Err(e) => {
                        if last_err.is_none() {
                            last_err = Some(e);
                        }
                    }
                }
            }
            if !all.is_empty() {
                return Some(Ok(all));
            }
        }
        if let Some(err) = last_err {
            Some(Err(err))
        } else {
            Some(Ok(Vec::new()))
        }
    };

    let jacred_fut = async {
        if cfg.enable_jacred {
            Some(jacred::fetch_jacred_top24_parallel(&client, &cfg.jacred_url, jacred_api_key).await)
        } else {
            None
        }
    };

    let (rutor_res, jacred_res) = tokio::join!(rutor_fut, jacred_fut);
    let mut combined: Vec<SearchResult> = Vec::new();
    let mut warnings = Vec::new();
    let mut provider_statuses = Vec::new();

    let cutoff_ts = Utc::now().timestamp() - period.max_age_days() * 86_400;

    if let Some(res) = rutor_res {
        match res {
            Ok(items) => {
                let mut within: Vec<SearchResult> = items
                    .iter()
                    .filter(|r| r.published_at >= cutoff_ts)
                    .cloned()
                    .collect();
                if within.len() < 12 {
                    within = items;
                }
                provider_statuses.push(format!("RuTor ({}): {}", period.label(), within.len()));
                combined.extend(within);
            }
            Err(err) => {
                provider_statuses.push("RuTor: ошибка".to_string());
                warnings.push(err);
            }
        }
    }
    if let Some(j_res) = jacred_res {
        match j_res {
            Ok(jr) => {
                let within: Vec<SearchResult> = jr
                    .items
                    .into_iter()
                    .filter(|r| r.published_at == 0 || r.published_at >= cutoff_ts)
                    .collect();
                if !within.is_empty() {
                    provider_statuses.push(format!("JacRed: {}", within.len()));
                }
                combined.extend(within);
            }
            Err(err) => {
                provider_statuses.push("JacRed: ошибка".to_string());
                warnings.push(err);
            }
        }
    }

    let mut results = deduplicate_search_results(combined);
    results.sort_by(|a, b| b.seeds.cmp(&a.seeds));
    results.truncate(150);

    SearchAggregateOutcome {
        results,
        warnings,
        provider_statuses,
        corrected_query: None,
        smart_fallback_used: false,
    }
}
