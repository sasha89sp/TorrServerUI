//! Lightweight RuTor topic URL auto-recovery for library torrents lacking `topic_url`.
//! Recovers the exact RuTor topic page by infohash or strict title+year match so direct KP/IMDb IDs
//! and Russian descriptions work without relying on Wikidata search.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use torrserver_core::percent_encode_basic;

use crate::backend::metadata_match::{title_match_score, year_matches, BROWSER_UA};
use crate::backend::search_rutor::parse_rutor_html;

const HIT_TTL_SECS: i64 = 14 * 86_400;
const MISS_TTL_SECS: i64 = 6 * 3600;
const MAX_CACHE_ENTRIES: usize = 800;

static TOPIC_CACHE: OnceLock<Mutex<HashMap<String, (Option<String>, i64)>>> = OnceLock::new();

fn cache_get(key: &str) -> Option<Option<String>> {
    let now = Utc::now().timestamp();
    let map = TOPIC_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let guard = map.lock().ok()?;
    let (val, ts) = guard.get(key)?;
    let ttl = if val.is_some() { HIT_TTL_SECS } else { MISS_TTL_SECS };
    if now - *ts <= ttl {
        Some(val.clone())
    } else {
        None
    }
}

fn cache_set(key: String, val: Option<String>) {
    let now = Utc::now().timestamp();
    let map = TOPIC_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = map.lock() {
        if guard.len() >= MAX_CACHE_ENTRIES {
            let cutoff = now - MISS_TTL_SECS;
            guard.retain(|_, (v, ts)| v.is_some() || *ts >= cutoff);
        }
        guard.insert(key, (val, now));
    }
}

/// Attempts to find a matching RuTor topic page URL by infohash or strict title+year match.
/// Returns `None` on miss/error and caches misses for 6h so startup queues stay gentle.
pub async fn recover_rutor_topic_url(
    clients: &[(String, Client)],
    query_title: &str,
    infohash: Option<&str>,
    year_hint: Option<u16>,
) -> Option<String> {
    let clean_q = query_title.trim();
    if clean_q.chars().count() < 2 {
        return None;
    }
    let ih_norm = infohash
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()));
    let cache_key = ih_norm
        .clone()
        .map(|h| format!("ih:{h}"))
        .unwrap_or_else(|| format!("t:{}|{}", clean_q.to_lowercase(), year_hint.unwrap_or(0)));
    if let Some(hit) = cache_get(&cache_key) {
        return hit;
    }

    let encoded = percent_encode_basic(clean_q);
    let mirrors = ["https://rutor.info", "https://rutor.is"];
    let mut found: Option<String> = None;
    let mut reached_any = false;

    'outer: for (_, client) in clients {
        for base in mirrors {
            let url = format!("{base}/search/0/0/100/2/{encoded}");
            let Ok(resp) = client
                .get(&url)
                .header("User-Agent", BROWSER_UA)
                .header("Accept", "text/html,application/xhtml+xml")
                .header("Accept-Language", "ru-RU,ru;q=0.9,en;q=0.8")
                .timeout(Duration::from_secs(5))
                .send()
                .await
            else {
                continue;
            };
            if !resp.status().is_success() {
                continue;
            }
            let Ok(html) = resp.text().await else {
                continue;
            };
            reached_any = true;
            let rows = parse_rutor_html(&html, base);
            let mut best_score = 0i32;
            let mut best_url: Option<String> = None;
            for row in rows.iter().take(12) {
                let t_url = row
                    .get("topic_url")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| s.starts_with("http"));
                let Some(t_url) = t_url else { continue; };
                let row_ih = row
                    .get("infohash")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_ascii_lowercase());
                if let (Some(want), Some(got)) = (ih_norm.as_deref(), row_ih.as_deref()) {
                    if want == got {
                        found = Some(t_url.to_string());
                        break 'outer;
                    }
                }
                let row_title = row.get("title").and_then(|v| v.as_str()).unwrap_or("");
                let row_year = row
                    .get("year")
                    .and_then(|v| v.as_u64())
                    .map(|y| y as u16)
                    .filter(|&y| y > 1900);
                let sim = title_match_score(clean_q, row_title);
                let y_ok = year_matches(row_year, year_hint, 1);
                if sim >= 88 && y_ok && sim > best_score {
                    best_score = sim;
                    best_url = Some(t_url.to_string());
                }
            }
            if best_url.is_some() {
                found = best_url;
                break 'outer;
            }
            break;
        }
    }

    if reached_any || found.is_some() {
        cache_set(cache_key, found.clone());
    }
    found
}
