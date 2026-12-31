//! Proxy-aware Wikidata (P2603 / P345) and RuWikipedia EN-langlink lookup for keyless ratings.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use serde_json::Value;
use torrserver_core::percent_encode_basic;

use crate::backend::metadata_match::{title_match_score, year_matches, WIKIDATA_UA};

const WD_COOLDOWN_TIERS_MS: [u64; 3] = [
    5 * 60_000,  // 5 min on 1st 429
    15 * 60_000, // 15 min on 2nd consecutive 429
    45 * 60_000, // 45 min on 3rd+ consecutive 429
];
const WD_MIN_PACE_MS: u64 = 240;

static WIKIDATA_429_BY_CLIENT: OnceLock<Mutex<HashMap<String, (u64, u8)>>> = OnceLock::new();
static WIKIDATA_NEXT_SLOT_MS: OnceLock<tokio::sync::Mutex<u64>> = OnceLock::new();
static WIKIDATA_SEM: OnceLock<tokio::sync::Semaphore> = OnceLock::new();

fn wd_429_map() -> &'static Mutex<HashMap<String, (u64, u8)>> {
    WIKIDATA_429_BY_CLIENT.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_ms() -> u64 {
    Utc::now().timestamp_millis().max(0) as u64
}

pub fn is_wikidata_route_cooling_down(client_label: &str) -> bool {
    let now = now_ms();
    wd_429_map()
        .lock()
        .ok()
        .and_then(|m| m.get(client_label).copied())
        .map(|(until, _)| now < until)
        .unwrap_or(false)
}

pub fn is_wikidata_cooling_down(clients: &[(String, Client)]) -> bool {
    !clients.is_empty() && clients.iter().all(|(lbl, _)| is_wikidata_route_cooling_down(lbl))
}

fn record_wikidata_429_with_secs(client_label: &str) -> u64 {
    let mut cooldown_ms = WD_COOLDOWN_TIERS_MS[0];
    if let Ok(mut m) = wd_429_map().lock() {
        let strikes = m
            .get(client_label)
            .map(|(_, s)| s.saturating_add(1))
            .unwrap_or(1);
        let idx = (strikes.saturating_sub(1) as usize).min(WD_COOLDOWN_TIERS_MS.len() - 1);
        cooldown_ms = WD_COOLDOWN_TIERS_MS[idx];
        let until = now_ms().saturating_add(cooldown_ms);
        m.insert(client_label.to_string(), (until, strikes));
    }
    cooldown_ms / 1000
}

fn clear_wikidata_429_for(client_label: &str) {
    if let Ok(mut m) = wd_429_map().lock() {
        m.remove(client_label);
    }
}

pub fn record_wikidata_429_for(client_label: &str) {
    let _ = record_wikidata_429_with_secs(client_label);
}

async fn pace_wikidata_request() {
    let slot = WIKIDATA_NEXT_SLOT_MS.get_or_init(|| tokio::sync::Mutex::new(0));
    let wait_ms = {
        let mut next = slot.lock().await;
        let now = now_ms();
        if now < *next {
            let wait = *next - now;
            *next = next.saturating_add(WD_MIN_PACE_MS);
            wait
        } else {
            *next = now.saturating_add(WD_MIN_PACE_MS);
            0
        }
    };
    if wait_ms > 0 {
        tokio::time::sleep(Duration::from_millis(wait_ms.min(1200))).await;
    }
}

#[derive(Debug, Clone, Default)]
pub struct WikidataHit {
    pub kp_id: Option<u64>,
    pub imdb_id: Option<String>,
    pub en_label: Option<String>,
}

fn is_media_description(desc: &str) -> bool {
    let low = desc.to_lowercase();
    let ok_kw = [
        "фильм", "сериал", "мультфильм", "аниме", "кино", "картина", "мини-сериал",
        "film", "movie", "series", "television", "tv", "animated", "anime", "sitcom", "drama",
    ];
    let bad_kw = [
        "песня", "альбом", "сингл", "роман", "книга", "повесть", "город", "река", "группа",
        "song", "album", "novel", "book", "city", "river", "band", "video game", "компьютерная игра",
    ];
    if bad_kw.iter().any(|k| low.contains(k)) && !ok_kw.iter().any(|k| low.contains(k)) {
        return false;
    }
    ok_kw.iter().any(|k| low.contains(k))
}

fn extract_wikidata_year(entity: &Value) -> Option<u16> {
    for prop in ["P577", "P580"] {
        if let Some(arr) = entity.pointer(&format!("/claims/{prop}")).and_then(Value::as_array) {
            for claim in arr {
                if let Some(t) = claim.pointer("/mainsnak/datavalue/value/time").and_then(Value::as_str) {
                    if let Some(y) = t.trim_start_matches('+').get(0..4).and_then(|s| s.parse::<u16>().ok()) {
                        if (1900..=2100).contains(&y) {
                            return Some(y);
                        }
                    }
                }
            }
        }
    }
    None
}

pub async fn lookup_wikidata(
    clients: &[(String, Client)],
    term: &str,
    year_hint: Option<u16>,
    strict_year: bool,
    lang: &str,
) -> (Option<WikidataHit>, String) {
    let search_url = format!(
        "https://www.wikidata.org/w/api.php?action=wbsearchentities&search={}&language={lang}&uselang={lang}&limit=8&format=json",
        percent_encode_basic(term)
    );
    let _sem_permit = WIKIDATA_SEM
        .get_or_init(|| tokio::sync::Semaphore::new(2))
        .acquire()
        .await
        .ok();
    let mut notes: Vec<String> = Vec::new();
    let mut tried_any = false;
    for (client_label, http) in clients {
        if is_wikidata_route_cooling_down(client_label) {
            notes.push(format!("{client_label}:cooldown_429"));
            continue;
        }
        tried_any = true;
        pace_wikidata_request().await;
        let resp = match http
            .get(&search_url)
            .header("User-Agent", WIKIDATA_UA)
            .timeout(Duration::from_secs(5))
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                notes.push(format!("{client_label}:err({e})"));
                continue;
            }
        };
        let code = resp.status().as_u16();
        if code == 429 {
            let secs = record_wikidata_429_with_secs(client_label);
            let mins = secs / 60;
            notes.push(format!("{client_label}:HTTP 429(cooldown {mins}m)"));
            continue;
        }
        if !resp.status().is_success() {
            notes.push(format!("{client_label}:HTTP {code}"));
            continue;
        }
        clear_wikidata_429_for(client_label);
        let Ok(val) = resp.json::<Value>().await else {
            return (None, format!("wd({lang}):json_err"));
        };
        let Some(arr) = val.get("search").and_then(Value::as_array) else {
            return (None, format!("wd({lang}):empty"));
        };
        let qids: Vec<(String, i32, bool)> = arr
            .iter()
            .filter_map(|item| {
                let id = item.get("id")?.as_str()?.to_string();
                let desc = item.get("description").and_then(Value::as_str).unwrap_or("");
                let label = item.get("label").and_then(Value::as_str).unwrap_or("");
                let sim = title_match_score(term, label);
                let is_media = is_media_description(desc);
                let min_sim = if is_media { 32 } else { 40 };
                if sim < min_sim {
                    return None;
                }
                let score = sim + if is_media { 28 } else { 0 };
                Some((id, score, is_media))
            })
            .collect();
        if qids.is_empty() {
            return (None, format!("wd({lang}):no_sim({})", arr.len()));
        }

        let ids_param = qids.iter().map(|(id, _, _)| id.as_str()).collect::<Vec<_>>().join("|");
        let ent_url = format!(
            "https://www.wikidata.org/w/api.php?action=wbgetentities&ids={ids_param}&props=claims|labels&languages=en|ru&format=json"
        );
        let Ok(ent_resp) = http
            .get(&ent_url)
            .header("User-Agent", WIKIDATA_UA)
            .timeout(Duration::from_secs(6))
            .send()
            .await
        else {
            notes.push(format!("{client_label}:ent_err"));
            continue;
        };
        if ent_resp.status().as_u16() == 429 {
            let secs = record_wikidata_429_with_secs(client_label);
            let mins = secs / 60;
            notes.push(format!("{client_label}:ent_HTTP 429(cooldown {mins}m)"));
            continue;
        }
        if !ent_resp.status().is_success() {
            return (None, format!("wd({lang}):ent_HTTP {}", ent_resp.status().as_u16()));
        }
        let Ok(ent_val) = ent_resp.json::<Value>().await else {
            return (None, format!("wd({lang}):ent_json"));
        };
        let Some(entities) = ent_val.get("entities").and_then(Value::as_object) else {
            return (None, format!("wd({lang}):ent_empty"));
        };

        let mut best: Option<(i32, WikidataHit)> = None;
        for (qid, base_score, is_media) in qids {
            let Some(ent) = entities.get(&qid) else { continue; };
            let kp_id = ent
                .pointer("/claims/P2603/0/mainsnak/datavalue/value")
                .and_then(Value::as_str)
                .and_then(|s| s.trim().parse::<u64>().ok());
            let imdb_id = ent
                .pointer("/claims/P345/0/mainsnak/datavalue/value")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| s.starts_with("tt"))
                .map(ToString::to_string);
            if kp_id.is_none() && imdb_id.is_none() {
                continue;
            }
            let ent_year = extract_wikidata_year(ent);
            let y_ok = year_matches(ent_year, year_hint, 2);
            if strict_year && !y_ok {
                continue;
            }
            if !strict_year && !y_ok && !is_media {
                continue;
            }
            let mut score = base_score;
            if kp_id.is_some() { score += 30; }
            if imdb_id.is_some() { score += 20; }
            if !y_ok { score -= 12; }
            if let (Some(ey), Some(yh)) = (ent_year, year_hint) {
                score += if ey == yh { 25 } else if ey.abs_diff(yh) == 1 { 10 } else { 0 };
            }
            let en_label = ent
                .pointer("/labels/en/value")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let hit = WikidataHit { kp_id, imdb_id, en_label };
            if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                best = Some((score, hit));
            }
        }
        return match best.map(|(_, h)| h) {
            Some(h) => {
                let d = format!(
                    "wd({lang},{client_label}):kp={}/tt={}",
                    h.kp_id.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
                    h.imdb_id.as_deref().unwrap_or("-")
                );
                (Some(h), d)
            }
            None => (None, format!("wd({lang}):no_ids")),
        };
    }
    if !tried_any {
        return (None, format!("wd({lang}):cooldown_429({})", notes.join("|")));
    }
    (None, format!("wd({lang}):fail({})", notes.join("|")))
}

/// Finds the best matching Russian Wikipedia film/series page title via OpenSearch API
/// (handles disambiguations such as `"Фильм (фильм)"` or `"Название (сериал)"`).
pub async fn search_ruwiki_media_title(
    clients: &[(String, Client)],
    term: &str,
) -> Option<String> {
    let url = format!(
        "https://ru.wikipedia.org/w/api.php?action=opensearch&search={}&limit=6&namespace=0&format=json",
        percent_encode_basic(term)
    );
    for (_, http) in clients {
        let Ok(resp) = http
            .get(&url)
            .header("User-Agent", WIKIDATA_UA)
            .timeout(Duration::from_secs(5))
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(val) = resp.json::<Value>().await else { continue; };
        let Some(titles) = val.get(1).and_then(Value::as_array) else { return None; };
        let descs = val.get(2).and_then(Value::as_array);
        let mut best: Option<(i32, String)> = None;
        for (idx, t_val) in titles.iter().enumerate() {
            let Some(cand) = t_val.as_str().map(str::trim).filter(|s| s.len() >= 2) else {
                continue;
            };
            let desc = descs
                .and_then(|d| d.get(idx))
                .and_then(Value::as_str)
                .unwrap_or("");
            let base_cand = cand.split(" (").next().unwrap_or(cand);
            let sim = title_match_score(term, base_cand);
            let low_cand = cand.to_lowercase();
            let low_desc = desc.to_lowercase();
            let media_title = ["(фильм", "(сериал", "(телесериал", "(мультфильм", "(мини-сериал", "(аниме", "(документальн"]
                .iter()
                .any(|k| low_cand.contains(k));
            let media_desc = is_media_description(&low_desc);
            if sim < 45 && !media_title {
                continue;
            }
            let score = sim + if media_title { 45 } else { 0 } + if media_desc { 25 } else { 0 };
            if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                best = Some((score, cand.to_string()));
            }
        }
        return best.map(|(_, t)| t);
    }
    None
}

fn extract_first_year(text: &str) -> Option<u16> {
    let bytes = text.as_bytes();
    if bytes.len() < 4 {
        return None;
    }
    for i in 0..=bytes.len() - 4 {
        if (i == 0 || !bytes[i - 1].is_ascii_digit())
            && (i + 4 == bytes.len() || !bytes[i + 4].is_ascii_digit())
            && bytes[i..i + 4].iter().all(|b| b.is_ascii_digit())
        {
            if let Ok(s) = std::str::from_utf8(&bytes[i..i + 4]) {
                if let Ok(y) = s.parse::<u16>() {
                    if (1920..=2100).contains(&y) {
                        return Some(y);
                    }
                }
            }
        }
    }
    None
}

async fn fetch_ruwiki_langlink_en(
    clients: &[(String, Client)],
    page_title: &str,
    year_hint: Option<u16>,
    require_media_check: bool,
) -> Option<String> {
    let url = format!(
        "https://ru.wikipedia.org/w/api.php?action=query&prop=langlinks|extracts&exintro=1&explaintext=1&exchars=260&lllang=en&redirects=1&titles={}&format=json",
        percent_encode_basic(page_title)
    );
    for (_, http) in clients {
        let Ok(resp) = http
            .get(&url)
            .header("User-Agent", WIKIDATA_UA)
            .timeout(Duration::from_secs(5))
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(val) = resp.json::<Value>().await else { continue; };
        let Some(pages) = val.pointer("/query/pages").and_then(Value::as_object) else {
            return None;
        };
        for page in pages.values() {
            let title_str = page.get("title").and_then(Value::as_str).unwrap_or("");
            let extract = page.get("extract").and_then(Value::as_str).unwrap_or("");
            if require_media_check {
                let low_t = title_str.to_lowercase();
                let media_title = ["(фильм", "(сериал", "(телесериал", "(мультфильм", "(мини-сериал", "(аниме", "(документальн"]
                    .iter()
                    .any(|k| low_t.contains(k));
                if !media_title && !is_media_description(extract) {
                    continue;
                }
            }
            if let Some(yh) = year_hint.filter(|&y| y > 1900) {
                if let Some(ey) = extract_first_year(extract) {
                    if ey.abs_diff(yh) > 2 {
                        continue;
                    }
                }
            }
            if let Some(en) = page
                .pointer("/langlinks/0/*")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                // Strip disambiguation suffix like "Severance (TV series)" -> "Severance"
                let clean = en.split(" (").next().unwrap_or(en).trim();
                if clean.len() >= 2 {
                    return Some(clean.to_string());
                }
            }
        }
        return None;
    }
    None
}

/// Resolves the English Wikipedia title for a Russian-only release (e.g. "Разделение" -> "Severance")
/// so IMDb Suggest, local IMDb TSV, and Cinemeta can match Cyrillic-only titles.
/// Rejects non-media articles (e.g. "Праздники" -> "Holiday") and articles from a different year.
pub async fn lookup_ruwiki_en_title(
    clients: &[(String, Client)],
    ru_title: &str,
    year_hint: Option<u16>,
) -> Option<String> {
    if let Some(en) = fetch_ruwiki_langlink_en(clients, ru_title, year_hint, true).await {
        return Some(en);
    }
    if let Some(cand) = search_ruwiki_media_title(clients, ru_title).await {
        if !cand.eq_ignore_ascii_case(ru_title) {
            return fetch_ruwiki_langlink_en(clients, &cand, year_hint, true).await;
        }
    }
    None
}
