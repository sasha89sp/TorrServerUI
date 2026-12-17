use reqwest::Client;
use serde_json::Value;
use std::time::{Duration, Instant};
use tokio::task::JoinSet;
use torrserver_core::{deduplicate_search_results, percent_encode_basic, SearchResult};

pub use super::jacred_parse::parse_jacred_json;

#[derive(Debug, Clone)]
pub struct JacRedParallelResult {
    pub items: Vec<SearchResult>,
    pub responded: usize,
    pub total: usize,
}

fn build_jacred_url(base: &str, api_key: &str, query_suffix: &str) -> String {
    let key = api_key.trim();
    if key.is_empty() {
        format!("{base}/api/v1.0/torrents?{query_suffix}")
    } else {
        format!(
            "{base}/api/v1.0/torrents?{query_suffix}&apikey={}",
            percent_encode_basic(key)
        )
    }
}

fn build_jackett_v2_url(base: &str, api_key: &str, query: &str) -> String {
    let key = api_key.trim();
    if key.is_empty() {
        format!(
            "{base}/api/v2.0/indexers/all/results?Query={}",
            percent_encode_basic(query)
        )
    } else {
        format!(
            "{base}/api/v2.0/indexers/all/results?apikey={}&Query={}",
            percent_encode_basic(key),
            percent_encode_basic(query)
        )
    }
}

#[derive(Debug, Clone)]
pub struct JacRedTestReport {
    pub total_items: usize,
    pub responded: usize,
    pub total: usize,
    pub elapsed_ms: u32,
    pub ok_hosts: Vec<String>,
    pub failed_hosts: Vec<String>,
}

#[derive(Debug, Clone)]
struct JacRedEndpoint {
    url: String,
    api_key: String,
    host_label: String,
}

/// Curated list of popular public JacRed mirrors with their built-in API keys (when required).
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

fn extract_host_label(url: &str) -> String {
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
    for (mirror, key) in PUBLIC_JACRED_MIRRORS {
        if !key.is_empty() && lower.contains(&extract_host_label(mirror).to_ascii_lowercase()) {
            return key;
        }
    }
    if lower.contains("jacred.stream") {
        "pp"
    } else if lower.contains("viewbox.dev") {
        "viewbox"
    } else {
        ""
    }
}

fn normalize_single_jacred_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Some(trimmed.to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains(":9117") || lower.starts_with("127.0.0.1") || lower.starts_with("localhost") {
        Some(format!("http://{trimmed}"))
    } else {
        Some(format!("https://{trimmed}"))
    }
}

fn build_jacred_endpoints(raw_input: &str, user_api_key: &str) -> Vec<JacRedEndpoint> {
    let trimmed = raw_input.trim();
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
            .map(|(u, builtin_key)| {
                let effective_key = if !builtin_key.is_empty() {
                    (*builtin_key).to_string()
                } else {
                    user_key.to_string()
                };
                JacRedEndpoint {
                    url: (*u).to_string(),
                    api_key: effective_key,
                    host_label: extract_host_label(u),
                }
            })
            .collect();
    }

    let mut out = Vec::new();
    for part in trimmed.split([',', ';', '\n']) {
        let Some(url) = normalize_single_jacred_url(part) else {
            continue;
        };
        if out.iter().any(|e: &JacRedEndpoint| e.url.eq_ignore_ascii_case(&url)) {
            continue;
        }
        let effective_key = if !user_key.is_empty() {
            user_key.to_string()
        } else {
            default_key_for_url(&url).to_string()
        };
        out.push(JacRedEndpoint {
            host_label: extract_host_label(&url),
            url,
            api_key: effective_key,
        });
    }
    out
}

/// Queries all configured / public JacRed mirrors simultaneously (`tokio::task::JoinSet`),
/// merges all responses, and deduplicates by infohash keeping the highest seed count.
pub async fn search_jacred_parallel(
    client: &Client,
    base_url: &str,
    api_key: &str,
    query: &str,
) -> Result<JacRedParallelResult, String> {
    let endpoints = build_jacred_endpoints(base_url, api_key);
    if endpoints.is_empty() {
        return Err("JacRed URL не задан".to_string());
    }
    let total = endpoints.len();
    let started = Instant::now();
    let mut set = JoinSet::new();

    for ep in endpoints {
        let cl = client.clone();
        let q = query.to_string();
        set.spawn(async move {
            let res = tokio::time::timeout(
                Duration::from_secs(5),
                search_jacred_single(&cl, &ep.url, &ep.api_key, &q),
            )
            .await
            .unwrap_or_else(|_| Err(format!("JacRed таймаут ({})", ep.host_label)));
            (ep.host_label, res)
        });
    }

    let mut combined = Vec::new();
    let mut responded = 0usize;
    let mut last_err = String::new();
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok((_host, Ok(mut items))) => {
                responded += 1;
                combined.append(&mut items);
                let enough = responded >= 5
                    || (responded >= 3
                        && combined.len() >= 24
                        && started.elapsed() >= Duration::from_millis(1300));
                if enough {
                    set.abort_all();
                    break;
                }
            }
            Ok((_host, Err(err))) => last_err = err,
            Err(err) => last_err = format!("JacRed задача: {err}"),
        }
    }

    if responded == 0 {
        return Err(if last_err.is_empty() {
            "Ни одно зеркало JacRed не ответило".to_string()
        } else {
            last_err
        });
    }
    let items = deduplicate_search_results(combined);
    Ok(JacRedParallelResult {
        items,
        responded,
        total,
    })
}

pub async fn search_jacred(
    client: &Client,
    base_url: &str,
    api_key: &str,
    query: &str,
) -> Result<Vec<SearchResult>, String> {
    search_jacred_parallel(client, base_url, api_key, query)
        .await
        .map(|r| r.items)
}

async fn search_jacred_single(
    client: &Client,
    base: &str,
    api_key: &str,
    query: &str,
) -> Result<Vec<SearchResult>, String> {
    let url = build_jacred_url(
        base,
        api_key,
        &format!("search={}", percent_encode_basic(query)),
    );
    match fetch_and_parse_jacred(client, &url).await {
        Err(ref e) if e.contains("HTTP 404") => {
            let v2 = build_jackett_v2_url(base, api_key, query);
            fetch_and_parse_jacred(client, &v2).await
        }
        other => other,
    }
}

/// Fetches Top 24h trending torrents across all JacRed mirrors in parallel and deduplicates.
pub async fn fetch_jacred_top24_parallel(
    client: &Client,
    base_url: &str,
    api_key: &str,
) -> Result<JacRedParallelResult, String> {
    let endpoints = build_jacred_endpoints(base_url, api_key);
    if endpoints.is_empty() {
        return Err("JacRed URL не задан".to_string());
    }
    let total = endpoints.len();
    let mut set = JoinSet::new();

    for ep in endpoints {
        let cl = client.clone();
        set.spawn(async move {
            tokio::time::timeout(Duration::from_secs(6), async {
                let url_sid = build_jacred_url(&ep.url, &ep.api_key, "search=&sort=sid");
                let res = fetch_and_parse_jacred(&cl, &url_sid).await;
                match res {
                    Ok(items) if !items.is_empty() => Ok(items),
                    Ok(_) => {
                        let url_alt = build_jacred_url(&ep.url, &ep.api_key, "sort=sid");
                        fetch_and_parse_jacred(&cl, &url_alt).await
                    }
                    Err(e) => Err(e),
                }
            })
            .await
            .unwrap_or_else(|_| Err(format!("JacRed Top24 таймаут ({})", ep.host_label)))
        });
    }

    let mut combined = Vec::new();
    let mut responded = 0usize;
    let mut last_err = String::new();
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok(Ok(mut items)) => {
                responded += 1;
                combined.append(&mut items);
            }
            Ok(Err(err)) => last_err = err,
            Err(err) => last_err = format!("JacRed задача: {err}"),
        }
    }

    if responded == 0 {
        return Err(if last_err.is_empty() {
            "Ни одно зеркало JacRed не ответило".to_string()
        } else {
            last_err
        });
    }
    let items = deduplicate_search_results(combined);
    Ok(JacRedParallelResult {
        items,
        responded,
        total,
    })
}

pub async fn fetch_jacred_top24(
    client: &Client,
    base_url: &str,
    api_key: &str,
) -> Result<Vec<SearchResult>, String> {
    fetch_jacred_top24_parallel(client, base_url, api_key)
        .await
        .map(|r| r.items)
}

/// Tests connectivity against all configured / public JacRed mirrors in parallel
/// and returns a per-mirror health report.
pub async fn test_jacred_detailed(
    client: &Client,
    base_url: &str,
    api_key: &str,
) -> Result<JacRedTestReport, String> {
    let endpoints = build_jacred_endpoints(base_url, api_key);
    if endpoints.is_empty() {
        return Err("Укажите URL JacRed или выберите «auto»".to_string());
    }
    let total = endpoints.len();
    let started = Instant::now();
    let mut set = JoinSet::new();

    for ep in endpoints {
        let cl = client.clone();
        set.spawn(async move {
            let res = tokio::time::timeout(
                Duration::from_secs(6),
                search_jacred_single(&cl, &ep.url, &ep.api_key, "matrix"),
            )
            .await
            .unwrap_or_else(|_| Err("таймаут".to_string()));
            (ep.host_label, res)
        });
    }

    let mut combined = Vec::new();
    let mut ok_hosts = Vec::new();
    let mut failed_hosts = Vec::new();
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok((host, Ok(mut items))) => {
                ok_hosts.push(host);
                combined.append(&mut items);
            }
            Ok((host, Err(_))) => failed_hosts.push(host),
            Err(_) => {}
        }
    }
    ok_hosts.sort();
    failed_hosts.sort();
    let elapsed_ms = started.elapsed().as_millis().min(u32::MAX as u128) as u32;
    if ok_hosts.is_empty() {
        return Err(format!(
            "Ни одно из {total} зеркал не ответило ({elapsed_ms} мс)"
        ));
    }
    let deduped = deduplicate_search_results(combined);
    Ok(JacRedTestReport {
        total_items: deduped.len(),
        responded: ok_hosts.len(),
        total,
        elapsed_ms,
        ok_hosts,
        failed_hosts,
    })
}

/// Tests connectivity against a JacRed / Jackett-compatible endpoint and returns `(results_count, ping_ms)`.
pub async fn test_jacred_connection(
    client: &Client,
    base_url: &str,
    api_key: &str,
) -> Result<(usize, u32), String> {
    let report = test_jacred_detailed(client, base_url, api_key).await?;
    Ok((report.total_items, report.elapsed_ms))
}

/// Lightweight JacRed metadata lookup: races up to 4 fast mirrors (3.5s cap) and aborts
/// remaining tasks as soon as a result matching `infohash_hint` or carrying poster/IDs arrives.
pub async fn lookup_jacred_fast_sample(
    client: &Client,
    query: &str,
    infohash_hint: &str,
) -> Vec<SearchResult> {
    let q = query.trim();
    if q.len() < 2 {
        return Vec::new();
    }
    let endpoints: Vec<JacRedEndpoint> = build_jacred_endpoints("auto", "")
        .into_iter()
        .take(4)
        .collect();
    if endpoints.is_empty() {
        return Vec::new();
    }

    let hash_lc = infohash_hint.trim().to_ascii_lowercase();
    let mut set = JoinSet::new();
    for ep in endpoints {
        let cl = client.clone();
        let q_owned = q.to_string();
        set.spawn(async move {
            tokio::time::timeout(
                Duration::from_millis(3500),
                search_jacred_single(&cl, &ep.url, &ep.api_key, &q_owned),
            )
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default()
        });
    }

    let mut combined = Vec::new();
    while let Some(joined) = set.join_next().await {
        if let Ok(mut items) = joined {
            let has_exact_or_rich = items.iter().any(|it| {
                let hash_hit = !hash_lc.is_empty()
                    && !it.infohash.is_empty()
                    && it.infohash.eq_ignore_ascii_case(&hash_lc);
                let rich = !it.poster_url.is_empty() || it.kp_id.is_some() || !it.imdb_id.is_empty();
                hash_hit || rich
            });
            combined.append(&mut items);
            if has_exact_or_rich {
                set.abort_all();
                break;
            }
        }
    }
    deduplicate_search_results(combined)
}

async fn fetch_and_parse_jacred(client: &Client, url: &str) -> Result<Vec<SearchResult>, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("JacRed сеть: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("JacRed HTTP {}", status.as_u16()));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| format!("JacRed чтение ответа: {e}"))?;
    let trimmed = body.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(Vec::new());
    }
    let val: Value = serde_json::from_str(trimmed).map_err(|e| format!("JacRed JSON: {e}"))?;
    Ok(parse_jacred_json(&val))
}
