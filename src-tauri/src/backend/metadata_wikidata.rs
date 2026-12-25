//! Proxy-aware Wikidata (P2603 / P345) and RuWikipedia EN-langlink lookup for keyless ratings.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use serde_json::Value;
use torrserver_core::percent_encode_basic;

use crate::backend::metadata_match::{title_match_score, year_matches, WIKIDATA_UA};

static WIKIDATA_429_UNTIL_TS: AtomicU64 = AtomicU64::new(0);

pub fn is_wikidata_cooling_down() -> bool {
    let now = Utc::now().timestamp_millis() as u64;
    let until = WIKIDATA_429_UNTIL_TS.load(Ordering::Relaxed);
    now < until
}

pub fn record_wikidata_429() {
    let until = (Utc::now().timestamp_millis() as u64).saturating_add(60_000);
    WIKIDATA_429_UNTIL_TS.store(until, Ordering::Relaxed);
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
    if is_wikidata_cooling_down() {
        return (None, format!("wd({lang}):cooldown_429"));
    }
    let search_url = format!(
        "https://www.wikidata.org/w/api.php?action=wbsearchentities&search={}&language={lang}&uselang={lang}&limit=8&format=json",
        percent_encode_basic(term)
    );
    let mut notes: Vec<String> = Vec::new();
    for (client_label, http) in clients {
        let resp = match http
            .get(&search_url)
            .header("User-Agent", WIKIDATA_UA)
            .timeout(Duration::from_secs(6))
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
            record_wikidata_429();
            notes.push(format!("{client_label}:HTTP 429(cooldown)"));
            break;
        }
        if !resp.status().is_success() {
            notes.push(format!("{client_label}:HTTP {code}"));
            continue;
        }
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
    (None, format!("wd({lang}):fail({})", notes.join("|")))
}

/// Resolves the English Wikipedia title for a Russian-only release (e.g. "Разделение" -> "Severance")
/// so IMDb Suggest, local IMDb TSV, and Cinemeta can match Cyrillic-only titles.
pub async fn lookup_ruwiki_en_title(
    clients: &[(String, Client)],
    ru_title: &str,
) -> Option<String> {
    let url = format!(
        "https://ru.wikipedia.org/w/api.php?action=query&prop=langlinks&lllang=en&redirects=1&titles={}&format=json",
        percent_encode_basic(ru_title)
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
