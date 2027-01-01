//! Single-request RuWikipedia lookup returning EN title, Wikidata QID, year, poster, and RU summary.
//! Replaces repeated `wbsearchentities` hits against Wikidata so Russian movies resolve even during 429 cooldowns.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use serde_json::Value;
use torrserver_core::percent_encode_basic;

use crate::backend::metadata_match::{is_bogus_poster_url, title_match_score, WIKIDATA_UA};

const RUWIKI_429_COOLDOWN_MS: u64 = 3 * 60_000;
static RUWIKI_429_BY_CLIENT: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();

#[derive(Debug, Clone, Default)]
pub struct RuWikiMeta {
    pub en_title: Option<String>,
    pub wikidata_qid: Option<String>,
    pub year: Option<u16>,
    pub poster_url: Option<String>,
    pub description: Option<String>,
    pub page_title: String,
    pub diag: String,
}

fn now_ms() -> u64 {
    Utc::now().timestamp_millis().max(0) as u64
}

fn ruwiki_cooling_down(label: &str) -> bool {
    let now = now_ms();
    RUWIKI_429_BY_CLIENT
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|m| m.get(label).copied())
        .map(|until| now < until)
        .unwrap_or(false)
}

fn mark_ruwiki_429(label: &str) {
    if let Ok(mut m) = RUWIKI_429_BY_CLIENT.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        m.insert(label.to_string(), now_ms().saturating_add(RUWIKI_429_COOLDOWN_MS));
    }
}

fn clear_ruwiki_429(label: &str) {
    if let Ok(mut m) = RUWIKI_429_BY_CLIENT.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        m.remove(label);
    }
}

pub fn is_media_description(desc: &str) -> bool {
    let low = desc.to_lowercase();
    let strong_non_media = [
        "кинокомпания", "производственная компания", "телекомпания", "киностудия",
        "медиахолдинг", "медиакомпания", "издательство", "лейбл", "франшиза",
        "production company", "film studio", "television company", "entertainment company",
        "media franchise", "media company", "record label",
    ];
    if strong_non_media.iter().any(|k| low.contains(k)) {
        return false;
    }
    let ok_kw = [
        "фильм", "сериал", "телесериал", "мультфильм", "аниме", "кино", "картина", "мини-сериал",
        "кинолент", "кинофильм", "телефильм", "мультсериал", "режиссёр", "режиссер",
        "film", "movie", "series", "television", "tv", "animated", "anime", "sitcom", "drama",
    ];
    let bad_kw = [
        "песня", "альбом", "сингл", "роман", "книга", "повесть", "город", "река", "группа",
        "праздник", "обычай", "song", "album", "novel", "book", "city", "river", "band",
        "video game", "компьютерная игра", "видеоигра",
    ];
    if bad_kw.iter().any(|k| low.contains(k)) && !ok_kw.iter().any(|k| low.contains(k)) {
        return false;
    }
    ok_kw.iter().any(|k| low.contains(k))
}

fn has_company_title_suffix(title: &str) -> bool {
    let low = title.trim().to_lowercase();
    ["entertainment", "productions", "pictures", "studios", "media group"]
        .iter()
        .any(|suf| low.ends_with(suf))
}

pub fn extract_first_year(text: &str) -> Option<u16> {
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
                    if (1920..=2035).contains(&y) {
                        return Some(y);
                    }
                }
            }
        }
    }
    None
}

fn has_media_suffix(title: &str) -> bool {
    let low = title.to_lowercase();
    ["(фильм", "(сериал", "(телесериал", "(мультфильм", "(мини-сериал", "(аниме", "(документальн"]
        .iter()
        .any(|k| low.contains(k))
}

/// Finds the best matching Russian Wikipedia film/series page title via OpenSearch API.
pub async fn search_ruwiki_media_title(
    clients: &[(String, Client)],
    term: &str,
) -> Option<String> {
    let url = format!(
        "https://ru.wikipedia.org/w/api.php?action=opensearch&search={}&limit=6&namespace=0&format=json",
        percent_encode_basic(term)
    );
    for (label, http) in clients {
        if ruwiki_cooling_down(label) {
            continue;
        }
        let Ok(resp) = http
            .get(&url)
            .header("User-Agent", WIKIDATA_UA)
            .timeout(Duration::from_secs(5))
            .send()
            .await
        else {
            continue;
        };
        if resp.status().as_u16() == 429 {
            mark_ruwiki_429(label);
            continue;
        }
        if !resp.status().is_success() {
            continue;
        }
        clear_ruwiki_429(label);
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
            let media_title = has_media_suffix(cand);
            let media_desc = is_media_description(&desc.to_lowercase());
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

async fn fetch_ruwiki_page_meta(
    clients: &[(String, Client)],
    page_title: &str,
    year_hint: Option<u16>,
    original_query: &str,
) -> (Option<RuWikiMeta>, String) {
    let url = format!(
        "https://ru.wikipedia.org/w/api.php?action=query&prop=langlinks|pageprops|extracts|pageimages&ppprop=wikibase_item|disambiguation&piprop=thumbnail&pithumbsize=400&exintro=1&explaintext=1&exchars=360&lllang=en&redirects=1&titles={}&format=json",
        percent_encode_basic(page_title)
    );
    let max_y_diff = crate::backend::metadata_parse::max_year_diff_for_query(original_query);
    let mut saw_cooldown = false;
    let mut saw_429 = false;
    let mut saw_err = false;
    for (label, http) in clients {
        if ruwiki_cooling_down(label) {
            saw_cooldown = true;
            continue;
        }
        let Ok(resp) = http
            .get(&url)
            .header("User-Agent", WIKIDATA_UA)
            .timeout(Duration::from_secs(5))
            .send()
            .await
        else {
            saw_err = true;
            continue;
        };
        if resp.status().as_u16() == 429 {
            mark_ruwiki_429(label);
            saw_429 = true;
            continue;
        }
        if !resp.status().is_success() {
            saw_err = true;
            continue;
        }
        clear_ruwiki_429(label);
        let Ok(val) = resp.json::<Value>().await else {
            saw_err = true;
            continue;
        };
        let Some(pages) = val.pointer("/query/pages").and_then(Value::as_object) else {
            return (None, "rw:miss".to_string());
        };
        for page in pages.values() {
            if page.get("missing").is_some() {
                continue;
            }
            if page.pointer("/pageprops/disambiguation").is_some() {
                continue;
            }
            let title_str = page.get("title").and_then(Value::as_str).unwrap_or("").trim();
            let extract = page.get("extract").and_then(Value::as_str).unwrap_or("").trim();
            if !has_media_suffix(title_str) && !is_media_description(extract) {
                continue;
            }
            let page_year = extract_first_year(extract);
            if let Some(yh) = year_hint.filter(|&y| y > 1900) {
                match page_year {
                    Some(ey) if ey.abs_diff(yh) > max_y_diff => continue,
                    None if !title_str.contains(&yh.to_string()) => continue,
                    _ => {}
                }
            }
            let en_title = page
                .pointer("/langlinks/0/*")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|en| en.split(" (").next().unwrap_or(en).trim().to_string())
                .filter(|s| s.len() >= 2 && !has_company_title_suffix(s));
            if en_title.is_none() && has_company_title_suffix(title_str) && !has_media_suffix(title_str) {
                continue;
            }
            let wikidata_qid = page
                .pointer("/pageprops/wikibase_item")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| s.starts_with('Q') && s.len() >= 2)
                .map(ToString::to_string);
            let poster_url = page
                .pointer("/thumbnail/source")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|u| !is_bogus_poster_url(u))
                .map(ToString::to_string);
            let description = if extract.chars().count() >= 16 {
                Some(extract.chars().take(360).collect::<String>())
            } else {
                None
            };
            let diag = format!(
                "rw({label}):en={}/q={}",
                en_title.as_deref().unwrap_or("-"),
                wikidata_qid.as_deref().unwrap_or("-")
            );
            return (
                Some(RuWikiMeta {
                    en_title,
                    wikidata_qid,
                    year: page_year,
                    poster_url,
                    description,
                    page_title: title_str.to_string(),
                    diag: diag.clone(),
                }),
                diag,
            );
        }
        return (None, "rw:miss".to_string());
    }
    let err_diag = if saw_429 {
        "rw:429"
    } else if saw_cooldown {
        "rw:cooldown_429"
    } else if saw_err {
        "rw:err"
    } else {
        "rw:miss"
    };
    (None, err_diag.to_string())
}

/// Fetches RuWikipedia metadata with diagnostic status (`rw(...)`, `rw:miss`, `rw:cooldown_429`, `rw:429`).
pub async fn lookup_ruwiki_meta_diag(
    clients: &[(String, Client)],
    ru_title: &str,
    year_hint: Option<u16>,
) -> (Option<RuWikiMeta>, String) {
    let (hit0, mut last_diag) = fetch_ruwiki_page_meta(clients, ru_title, year_hint, ru_title).await;
    if let Some(hit) = hit0 {
        let d = hit.diag.clone();
        return (Some(hit), d);
    }
    if last_diag == "rw:429" || last_diag == "rw:cooldown_429" {
        return (None, last_diag);
    }
    if let Some(yh) = year_hint.filter(|&y| y > 1900) {
        for suf in [format!("{ru_title} (фильм, {yh})"), format!("{ru_title} (сериал, {yh})")] {
            let (hit_s, d_s) = fetch_ruwiki_page_meta(clients, &suf, year_hint, ru_title).await;
            last_diag = d_s;
            if let Some(hit) = hit_s {
                let d = hit.diag.clone();
                return (Some(hit), d);
            }
            if last_diag == "rw:429" || last_diag == "rw:cooldown_429" {
                return (None, last_diag);
            }
        }
    }
    if let Some(cand) = search_ruwiki_media_title(clients, ru_title).await {
        if !cand.eq_ignore_ascii_case(ru_title) {
            return fetch_ruwiki_page_meta(clients, &cand, year_hint, ru_title).await;
        }
    }
    (None, last_diag)
}

/// Fetches RuWikipedia metadata (EN langlink, Wikidata QID, year, RU poster & intro) in one request.
/// Falls back to OpenSearch disambiguation (`"Название (фильм)"` / `"(сериал)"`) if direct page misses.
pub async fn lookup_ruwiki_meta(
    clients: &[(String, Client)],
    ru_title: &str,
    year_hint: Option<u16>,
) -> Option<RuWikiMeta> {
    lookup_ruwiki_meta_diag(clients, ru_title, year_hint).await.0
}

/// Convenience wrapper returning only the verified English title from RuWikipedia.
pub async fn lookup_ruwiki_en_title(
    clients: &[(String, Client)],
    ru_title: &str,
    year_hint: Option<u16>,
) -> Option<String> {
    lookup_ruwiki_meta(clients, ru_title, year_hint).await?.en_title
}
