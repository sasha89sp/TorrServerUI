//! Open/keyless rating & ID fetchers: Kinopoisk XML, IMDb suggest, IMDb JSON-LD HTML, and Cinemeta.
//! Every function returns a compact diagnostic string so Real-Time Monitor shows why a rating hit or missed.

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::Client;

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

static IMDB_SG_DIRECT_COOLDOWN: AtomicI64 = AtomicI64::new(0);
static CINEMETA_DIRECT_COOLDOWN: AtomicI64 = AtomicI64::new(0);
static IMDB_PG_WAF_COOLDOWN: OnceLock<Mutex<HashMap<String, i64>>> = OnceLock::new();
const DIRECT_COOLDOWN_SECS: i64 = 120;
const IMDB_WAF_COOLDOWN_SECS: i64 = 180;

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn is_imdb_pg_cooling_down(label: &str) -> bool {
    let now = now_unix_secs();
    IMDB_PG_WAF_COOLDOWN
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|m| m.get(label).copied())
        .map(|until| now < until)
        .unwrap_or(false)
}

fn mark_imdb_pg_waf(label: &str) {
    if let Ok(mut m) = IMDB_PG_WAF_COOLDOWN.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        m.insert(label.to_string(), now_unix_secs() + IMDB_WAF_COOLDOWN_SECS);
    }
}

fn is_on_cooldown(slot: &AtomicI64, label: &str) -> bool {
    (label == "Прямое" || label == "Direct") && now_unix_secs() < slot.load(Ordering::Relaxed)
}

fn mark_cooldown(slot: &AtomicI64, label: &str) {
    if label == "Прямое" || label == "Direct" {
        slot.store(now_unix_secs() + DIRECT_COOLDOWN_SECS, Ordering::Relaxed);
    }
}
use serde_json::Value;
use torrserver_core::percent_encode_basic;

use crate::backend::metadata_match::{
    is_bogus_poster_url, title_match_score, year_matches, BROWSER_UA,
};

fn round_one(val: f64) -> f64 {
    (val * 10.0).round() / 10.0
}

fn clean_meta_description(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    let normalized = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = normalized.trim();
    if trimmed.chars().count() < 12 {
        return None;
    }
    Some(trimmed.chars().take(360).collect())
}

fn extract_xml_tag_f64(xml: &str, tag: &str) -> Option<f64> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let rest = &xml[xml.find(&open)? + open.len()..];
    let body = &rest[rest.find('>')? + 1..];
    body[..body.find(&close)?]
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|&v| v > 0.0 && v <= 10.0)
        .map(round_one)
}

pub async fn fetch_kp_xml_ratings(
    clients: &[(String, Client)],
    kp_id: u64,
) -> (Option<f64>, Option<f64>, String) {
    let url = format!("https://rating.kinopoisk.ru/{kp_id}.xml");
    let mut notes: Vec<String> = Vec::new();
    let mut saw_empty_200 = false;
    for (label, http) in clients {
        if label == "Tor" && saw_empty_200 {
            notes.push("Tor:skip(empty_200)".to_string());
            continue;
        }
        for attempt in 0..2 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            let resp = match http
                .get(&url)
                .header("User-Agent", BROWSER_UA)
                .timeout(Duration::from_secs(4))
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    notes.push(format!("{label}:err({e})"));
                    break;
                }
            };
            let code = resp.status().as_u16();
            if !resp.status().is_success() {
                notes.push(format!("{label}:HTTP {code}"));
                break;
            }
            let xml = match resp.text().await {
                Ok(t) => t,
                Err(e) => {
                    notes.push(format!("{label}:body({e})"));
                    break;
                }
            };
            let kp_r = extract_xml_tag_f64(&xml, "kp_rating");
            let imdb_r = extract_xml_tag_f64(&xml, "imdb_rating");
            if kp_r.is_none() && imdb_r.is_none() {
                if attempt == 0 {
                    // rating.kinopoisk.ru intermittently returns empty XML with HTTP 200; retry once.
                    continue;
                }
                saw_empty_200 = true;
                notes.push(format!("{label}:empty({code})"));
                break;
            }
            let kp_s = kp_r.map(|v| format!("{v:.1}")).unwrap_or_else(|| "-".into());
            let im_s = imdb_r.map(|v| format!("{v:.1}")).unwrap_or_else(|| "-".into());
            let retry_tag = if attempt > 0 { ",r1" } else { "" };
            return (kp_r, imdb_r, format!("kp_xml({label},{kp_id},{code}{retry_tag}):{kp_s}/{im_s}"));
        }
    }
    (None, None, format!("kp_xml({kp_id}):fail({})", notes.join("|")))
}

fn parse_ld_json_rating(html: &str) -> (Option<f64>, Option<String>, Option<String>) {
    let low = html.to_ascii_lowercase();
    let mut rating: Option<f64> = None;
    let mut image: Option<String> = None;
    let mut description: Option<String> = None;
    let mut cursor = 0usize;

    while let Some(rel) = low[cursor..].find("ld+json") {
        let pos = cursor + rel;
        let Some(gt_rel) = html[pos..].find('>') else { break; };
        let body_start = pos + gt_rel + 1;
        let Some(end_rel) = low[body_start..].find("</script>") else { break; };
        let raw_json = html[body_start..body_start + end_rel].trim();
        cursor = body_start + end_rel + 9;

        if let Ok(val) = serde_json::from_str::<Value>(raw_json) {
            if rating.is_none() {
                rating = val
                    .pointer("/aggregateRating/ratingValue")
                    .and_then(|v| {
                        v.as_f64()
                            .or_else(|| v.as_str().and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok()))
                    })
                    .filter(|&r| (1.0..=10.0).contains(&r))
                    .map(round_one);
            }
            if image.is_none() {
                image = val
                    .get("image")
                    .and_then(Value::as_str)
                    .filter(|u| !is_bogus_poster_url(u))
                    .map(|s| s.replace("_V1_.", "_V1_UX360_."));
            }
            if description.is_none() {
                description = val
                    .get("description")
                    .and_then(Value::as_str)
                    .and_then(clean_meta_description);
            }
            if rating.is_some() && image.is_some() && description.is_some() {
                break;
            }
        }
    }
    (rating, image, description)
}

/// Fetches open IMDb title HTML (`https://www.imdb.com/title/{tt}/`) and extracts JSON-LD rating/poster/description.
pub async fn fetch_imdb_page_rating(
    clients: &[(String, Client)],
    imdb_id: &str,
) -> (Option<f64>, Option<String>, Option<String>, String) {
    let url = format!("https://www.imdb.com/title/{imdb_id}/");
    let mut notes: Vec<String> = Vec::new();
    let mut saw_waf_202 = false;
    for (label, client) in clients {
        if label == "Tor" && saw_waf_202 {
            notes.push("Tor:skip(waf_202)".to_string());
            continue;
        }
        if is_imdb_pg_cooling_down(label) {
            notes.push(format!("{label}:waf_cooldown"));
            continue;
        }
        let resp = match client
            .get(&url)
            .header("User-Agent", BROWSER_UA)
            .header("Accept", "text/html,application/xhtml+xml")
            .header("Accept-Language", "en-US,en;q=0.9")
            .timeout(Duration::from_secs(4))
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                notes.push(format!("{label}:err({e})"));
                continue;
            }
        };
        let code = resp.status().as_u16();
        if code == 202 {
            saw_waf_202 = true;
            mark_imdb_pg_waf(label);
            notes.push(format!("{label}:waf_202"));
            continue;
        }
        if !resp.status().is_success() {
            notes.push(format!("{label}:HTTP {code}"));
            continue;
        }
        let html = match resp.text().await {
            Ok(t) => t,
            Err(e) => {
                notes.push(format!("{label}:body({e})"));
                continue;
            }
        };
        let (rating, poster, desc) = parse_ld_json_rating(&html);
        let len_kb = html.len() / 1024;
        if rating.is_some() || poster.is_some() || desc.is_some() {
            let r_s = rating.map(|v| format!("{v:.1}")).unwrap_or_else(|| "-".into());
            return (rating, poster, desc, format!("imdb_pg({label},{imdb_id},{code},{len_kb}KB):{r_s}"));
        }
        notes.push(format!("{label}:{code},{len_kb}KB,no_ld_rating"));
    }
    (None, None, None, format!("imdb_pg({imdb_id}):fail({})", notes.join("|")))
}

pub async fn lookup_imdb_id_suggest(
    clients: &[(String, Client)],
    term: &str,
    year_hint: Option<u16>,
    strict_year: bool,
) -> (Option<String>, String) {
    let clean_words: Vec<String> = term
        .to_lowercase()
        .split_whitespace()
        .filter(|w| {
            let stripped: String = w.chars().filter(|c| c.is_alphanumeric()).collect();
            !stripped.is_empty() && stripped.chars().all(|c| c.is_ascii_alphanumeric())
        })
        .map(|w| w.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>())
        .filter(|w| !w.is_empty())
        .collect();
    let trimmed_owned = clean_words.join(" ");
    let trimmed = trimmed_owned.trim();
    if trimmed.chars().filter(|c| c.is_ascii_alphabetic()).count() < 3 {
        return (None, "imdb_sg:skip_non_latin".into());
    }
    let Some(first) = trimmed.chars().next() else {
        return (None, "imdb_sg:empty".into());
    };
    let encoded = trimmed.replace(' ', "_");
    let url = format!("https://v3.sg.media-imdb.com/suggestion/{first}/{encoded}.json");
    let mut notes: Vec<String> = Vec::new();
    for (label, http) in clients {
        if is_on_cooldown(&IMDB_SG_DIRECT_COOLDOWN, label) {
            notes.push(format!("{label}:cooldown"));
            continue;
        }
        let resp = match http
            .get(&url)
            .header("User-Agent", BROWSER_UA)
            .timeout(Duration::from_secs(6))
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                mark_cooldown(&IMDB_SG_DIRECT_COOLDOWN, label);
                notes.push(format!("{label}:err({e})"));
                continue;
            }
        };
        let code = resp.status().as_u16();
        if !resp.status().is_success() {
            notes.push(format!("{label}:HTTP {code}"));
            continue;
        }
        let Ok(val) = resp.json::<Value>().await else {
            notes.push(format!("{label}:{code}:json_err"));
            continue;
        };
        let mut best: Option<(i32, String)> = None;
        let total = val.get("d").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
        if let Some(arr) = val.get("d").and_then(Value::as_array) {
            for cand in arr {
                let id = cand.get("id").and_then(Value::as_str).unwrap_or("");
                let qid = cand.get("qid").and_then(Value::as_str).unwrap_or("");
                if !id.starts_with("tt") || id.len() < 6 {
                    continue;
                }
                if !qid.is_empty()
                    && !matches!(qid, "movie" | "tvSeries" | "tvMiniSeries" | "tvMovie" | "video" | "short")
                {
                    continue;
                }
                let label_str = cand.get("l").and_then(Value::as_str).unwrap_or("");
                let cy = cand.get("y").and_then(Value::as_u64).map(|y| y as u16);
                let sim = title_match_score(term, label_str);
                let max_y_diff = crate::backend::metadata_parse::max_year_diff_for_query(trimmed);
                let year_ok = year_matches(cy, year_hint, max_y_diff);
                if sim < 48 || (strict_year && (cy.is_none() || !year_ok)) {
                    continue;
                }
                if !strict_year && !year_ok && sim < 68 {
                    continue;
                }
                let mut score = sim + if cy == year_hint && year_hint.is_some() { 30 } else { 0 };
                if !year_ok {
                    score -= 20;
                }
                if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                    best = Some((score, id.to_string()));
                }
            }
        }
        return match best.map(|(_, id)| id) {
            Some(id) => (Some(id.clone()), format!("imdb_sg({label}):{id}")),
            None => (None, format!("imdb_sg({label}):no_match({total})")),
        };
    }
    (None, format!("imdb_sg:fail({})", notes.join("|")))
}

fn parse_cinemeta_rating(obj: &Value) -> Option<f64> {
    obj.get("imdbRating")
        .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok())))
        .filter(|&r| r > 0.0 && r <= 10.0)
        .map(round_one)
}

pub async fn fetch_cinemeta_by_id(
    clients: &[(String, Client)],
    imdb_id: &str,
    is_series: bool,
    year_hint: Option<u16>,
) -> (Option<f64>, Option<String>, Option<String>, String) {
    let kinds = if is_series { ["series", "movie"] } else { ["movie", "series"] };
    let mut notes = Vec::new();
    for (label, http) in clients {
        if is_on_cooldown(&CINEMETA_DIRECT_COOLDOWN, label) {
            notes.push(format!("{label}:cooldown"));
            continue;
        }
        let mut reachable = false;
        for kind in kinds {
            let url = format!("https://v3-cinemeta.strem.io/meta/{kind}/{imdb_id}.json");
            let resp = match http
                .get(&url)
                .header("User-Agent", BROWSER_UA)
                .timeout(Duration::from_secs(4))
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    mark_cooldown(&CINEMETA_DIRECT_COOLDOWN, label);
                    notes.push(format!("{label}/{kind}:err({e})"));
                    break;
                }
            };
            reachable = true;
            let code = resp.status().as_u16();
            if !resp.status().is_success() {
                notes.push(format!("{label}/{kind}:HTTP {code}"));
                continue;
            }
            let Ok(val) = resp.json::<Value>().await else {
                notes.push(format!("{label}/{kind}:json_err"));
                continue;
            };
            let Some(obj) = val.get("meta") else {
                notes.push(format!("{label}/{kind}:empty"));
                continue;
            };
            if let Some(yh) = year_hint.filter(|&y| y > 1900) {
                let iy = obj
                    .get("releaseInfo")
                    .or_else(|| obj.get("year"))
                    .and_then(|v| {
                        v.as_u64()
                            .map(|n| n as u16)
                            .or_else(|| v.as_str().and_then(|s| s.get(0..4)?.parse::<u16>().ok()))
                    });
                if let Some(cy) = iy.filter(|&y| y > 1900) {
                    if cy.abs_diff(yh) > 2 {
                        return (
                            None,
                            None,
                            None,
                            format!("cin({label},{kind},{imdb_id}):rejected(year:{cy}!={yh})"),
                        );
                    }
                }
            }
            let rating = parse_cinemeta_rating(obj);
            let poster = obj
                .get("poster")
                .and_then(Value::as_str)
                .filter(|s| !is_bogus_poster_url(s))
                .map(ToString::to_string);
            let desc = obj
                .get("description")
                .and_then(Value::as_str)
                .and_then(clean_meta_description);
            if rating.is_some() || poster.is_some() || desc.is_some() {
                let r_s = rating.map(|v| format!("{v:.1}")).unwrap_or_else(|| "-".into());
                return (rating, poster, desc, format!("cin({label},{kind},{imdb_id}):{r_s}"));
            }
            notes.push(format!("{label}/{kind}:no_rating"));
        }
        if reachable {
            break;
        }
    }
    (None, None, None, format!("cin({imdb_id}):{}", notes.join("|")))
}

pub async fn search_cinemeta_rating(
    clients: &[(String, Client)],
    term: &str,
    year_hint: Option<u16>,
    strict_year: bool,
    is_series: bool,
) -> (Option<f64>, Option<String>, Option<String>, Option<String>, String) {
    let kinds = if is_series { ["series", "movie"] } else { ["movie", "series"] };
    let mut best: Option<(i32, Option<f64>, Option<String>, Option<String>, Option<String>)> = None;
    let mut notes = Vec::new();
    for (label, http) in clients {
        if is_on_cooldown(&CINEMETA_DIRECT_COOLDOWN, label) {
            notes.push(format!("{label}:cooldown"));
            continue;
        }
        let mut reachable = false;
        for kind in kinds {
            let url = format!(
                "https://v3-cinemeta.strem.io/catalog/{kind}/top/search={}.json",
                percent_encode_basic(term)
            );
            let resp = match http
                .get(&url)
                .header("User-Agent", BROWSER_UA)
                .timeout(Duration::from_secs(4))
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    mark_cooldown(&CINEMETA_DIRECT_COOLDOWN, label);
                    notes.push(format!("{label}/{kind}:err({e})"));
                    break;
                }
            };
            reachable = true;
            if !resp.status().is_success() {
                continue;
            }
            let Ok(val) = resp.json::<Value>().await else { continue; };
            let Some(arr) = val.get("metas").and_then(Value::as_array) else { continue; };
            for item in arr.iter().take(6) {
                let name = item.get("name").and_then(Value::as_str).unwrap_or("");
                let sim = title_match_score(term, name);
                let iy = item
                    .get("releaseInfo")
                    .or_else(|| item.get("year"))
                    .and_then(|v| {
                        v.as_u64()
                            .map(|n| n as u16)
                            .or_else(|| v.as_str().and_then(|s| s.get(0..4)?.parse::<u16>().ok()))
                    });
                let max_y_diff = crate::backend::metadata_parse::max_year_diff_for_query(term);
                let year_ok = year_matches(iy, year_hint, max_y_diff);
                if sim < 48 || (strict_year && (iy.is_none() || !year_ok)) {
                    continue;
                }
                if !strict_year && !year_ok && sim < 68 {
                    continue;
                }
                let tt = item
                    .get("imdb_id")
                    .or_else(|| item.get("id"))
                    .and_then(Value::as_str)
                    .filter(|s| s.starts_with("tt"))
                    .map(ToString::to_string);
                let rating = parse_cinemeta_rating(item);
                let poster = item
                    .get("poster")
                    .and_then(Value::as_str)
                    .filter(|s| !is_bogus_poster_url(s))
                    .map(ToString::to_string);
                let desc = item
                    .get("description")
                    .and_then(Value::as_str)
                    .and_then(clean_meta_description);
                if rating.is_none() && tt.is_none() && desc.is_none() {
                    continue;
                }
                let mut score = sim
                    + if rating.is_some() { 15 } else { 0 }
                    + if iy == year_hint && year_hint.is_some() { 30 } else { 0 };
                if !year_ok {
                    score -= 20;
                }
                if best.as_ref().map(|(s, _, _, _, _)| score > *s).unwrap_or(true) {
                    best = Some((score, rating, tt, poster, desc));
                }
            }
        }
        if reachable {
            break;
        }
    }
    match best {
        Some((_, r, tt, p, d)) => {
            let diag = format!(
                "cin_srch({}):{}",
                tt.as_deref().unwrap_or("-"),
                r.map(|v| format!("{v:.1}")).unwrap_or_else(|| "-".into())
            );
            (r, tt, p, d, diag)
        }
        None => (None, None, None, None, if notes.is_empty() { "cin_srch:none".into() } else { format!("cin_srch:fail({})", notes.join("|")) }),
    }
}
