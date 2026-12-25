//! Keyless Kinopoisk & IMDb rating enrichment for Tauri v2 (open sources only).
//! Chains: RuTor topic HTML (proxy-aware) -> Wikidata (P2603 / P345) -> KP XML
//! -> IMDb Suggest -> Cinemeta -> IMDb page JSON-LD, with v4 cache and full diagnostics.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use torrserver_core::percent_encode_basic;

use crate::backend::hum_ytm::resolve_hum_clients;
use crate::backend::imdb_dataset::lookup_imdb_rating_local;
use crate::backend::metadata_cascade::ResolvedMetadata;
use crate::backend::metadata_match::{
    extract_clean_variants, fetch_rutor_topic_ratings, has_cyrillic, has_latin_word,
    is_bogus_poster_url, title_match_score, year_matches, WIKIDATA_UA,
};
use crate::backend::metadata_open_ratings::{
    fetch_cinemeta_by_id, fetch_imdb_page_rating, fetch_kp_xml_ratings, lookup_imdb_id_suggest,
    search_cinemeta_rating,
};
use crate::backend::process_mgr::ProcessManager;

const RATINGS_HIT_TTL_SECS: i64 = 14 * 86_400;
const RATINGS_MISS_TTL_SECS: i64 = 20 * 60;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CachedRatings {
    pub kp_rating: Option<f64>,
    pub imdb_rating: Option<f64>,
    pub kp_id: Option<u64>,
    pub imdb_id: Option<String>,
    pub poster_url: Option<String>,
    pub fetched_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diag: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct WikidataHit {
    kp_id: Option<u64>,
    imdb_id: Option<String>,
    en_label: Option<String>,
}

fn cache_path(userdata_dir: &Path, key: &str) -> PathBuf {
    let mut h = Sha256::new();
    h.update(key.to_lowercase().trim().as_bytes());
    let hex = format!("{:x}", h.finalize());
    userdata_dir.join("cache").join("ratings").join(format!("{}.json", &hex[..24]))
}

fn read_cache(userdata_dir: &Path, key: &str) -> Option<CachedRatings> {
    let c: CachedRatings = serde_json::from_str(&fs::read_to_string(cache_path(userdata_dir, key)).ok()?).ok()?;
    let ttl = if c.kp_rating.is_some() || c.imdb_rating.is_some() {
        RATINGS_HIT_TTL_SECS
    } else {
        RATINGS_MISS_TTL_SECS
    };
    if Utc::now().timestamp() - c.fetched_at > ttl {
        return None;
    }
    Some(c)
}

fn write_cache(userdata_dir: &Path, key: &str, c: &CachedRatings) {
    let p = cache_path(userdata_dir, key);
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec(c) {
        let _ = fs::write(p, bytes);
    }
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

async fn lookup_wikidata(
    http: &Client,
    term: &str,
    year_hint: Option<u16>,
    lang: &str,
) -> (Option<WikidataHit>, String) {
    let search_url = format!(
        "https://www.wikidata.org/w/api.php?action=wbsearchentities&search={}&language={lang}&uselang={lang}&limit=8&format=json",
        percent_encode_basic(term)
    );
    let resp = match http
        .get(&search_url)
        .header("User-Agent", WIKIDATA_UA)
        .timeout(Duration::from_secs(6))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return (None, format!("wd({lang}):err({e})")),
    };
    let code = resp.status().as_u16();
    if !resp.status().is_success() {
        return (None, format!("wd({lang}):HTTP {code}"));
    }
    let Ok(val) = resp.json::<Value>().await else {
        return (None, format!("wd({lang}):json_err"));
    };
    let Some(arr) = val.get("search").and_then(Value::as_array) else {
        return (None, format!("wd({lang}):empty"));
    };
    let qids: Vec<(String, i32)> = arr
        .iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_str()?.to_string();
            let desc = item.get("description").and_then(Value::as_str).unwrap_or("");
            let label = item.get("label").and_then(Value::as_str).unwrap_or("");
            let sim = title_match_score(term, label);
            if sim < 40 {
                return None;
            }
            let score = sim + if is_media_description(desc) { 25 } else { 0 };
            Some((id, score))
        })
        .collect();
    if qids.is_empty() {
        return (None, format!("wd({lang}):no_sim({})", arr.len()));
    }

    let ids_param = qids.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>().join("|");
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
        return (None, format!("wd({lang}):ent_err"));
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
    for (qid, base_score) in qids {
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
        if !year_matches(ent_year, year_hint, 2) {
            continue;
        }
        let mut score = base_score;
        if kp_id.is_some() { score += 30; }
        if imdb_id.is_some() { score += 20; }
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
    match best.map(|(_, h)| h) {
        Some(h) => {
            let d = format!(
                "wd({lang}):kp={}/tt={}",
                h.kp_id.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
                h.imdb_id.as_deref().unwrap_or("-")
            );
            (Some(h), d)
        }
        None => (None, format!("wd({lang}):no_ids")),
    }
}

fn build_client_list(
    http: &Client,
    userdata_dir: &Path,
    process_mgr: Option<&ProcessManager>,
) -> Vec<(String, Client)> {
    if let Some(pm) = process_mgr {
        let (list, _) = resolve_hum_clients(userdata_dir, pm, http);
        let mapped: Vec<(String, Client)> = list.into_iter().map(|(lbl, c, _)| (lbl, c)).collect();
        if !mapped.is_empty() {
            return mapped;
        }
    }
    vec![("Direct".to_string(), http.clone())]
}

/// Fetches missing Kinopoisk & IMDb ratings keylessly using RuTor HTML, Wikidata, KP XML, IMDb, and Cinemeta.
#[allow(clippy::too_many_arguments)]
pub async fn enrich_metadata_with_ratings(
    http: &Client,
    userdata_dir: &Path,
    process_mgr: Option<&ProcessManager>,
    raw_title: &str,
    year_hint: Option<u16>,
    is_series: bool,
    force_refresh: bool,
    topic_url: Option<&str>,
    existing: Option<ResolvedMetadata>,
) -> Option<ResolvedMetadata> {
    if let Some(ref m) = existing {
        if m.kp_rating.is_some() && m.imdb_rating.is_some() {
            return existing;
        }
    }
    let (variants, parsed_year) = extract_clean_variants(raw_title);
    let primary = variants.first().cloned().unwrap_or_else(|| raw_title.trim().to_string());
    if primary.len() < 2 {
        return existing;
    }
    let y_hint = year_hint.or(parsed_year);
    let key = format!("v4|{}|{}|{}", primary, y_hint.unwrap_or(0), if is_series { "tv" } else { "mv" });

    let ratings = if !force_refresh {
        if let Some(c) = read_cache(userdata_dir, &key) {
            c
        } else {
            fetch_ratings_fresh(
                http,
                userdata_dir,
                process_mgr,
                &key,
                &variants,
                y_hint,
                is_series,
                topic_url,
                existing.as_ref(),
            )
            .await
        }
    } else {
        fetch_ratings_fresh(
            http,
            userdata_dir,
            process_mgr,
            &key,
            &variants,
            y_hint,
            is_series,
            topic_url,
            existing.as_ref(),
        )
        .await
    };

    if let Some(mut meta) = existing {
        if meta.kp_rating.is_none() { meta.kp_rating = ratings.kp_rating; }
        if meta.imdb_rating.is_none() { meta.imdb_rating = ratings.imdb_rating; }
        if meta.imdb_id.is_none() { meta.imdb_id = ratings.imdb_id; }
        if meta.poster_url.as_deref().map(is_bogus_poster_url).unwrap_or(true) {
            meta.poster_url = ratings.poster_url;
        }
        if meta.diag.is_none() {
            meta.diag = ratings.diag;
        } else if let Some(rd) = ratings.diag {
            meta.diag = Some(format!("{} | {rd}", meta.diag.unwrap_or_default()));
        }
        return Some(meta);
    }
    if ratings.kp_rating.is_some() || ratings.imdb_rating.is_some() || ratings.poster_url.is_some() || ratings.diag.is_some() {
        let src = if ratings.kp_rating.is_some() && ratings.imdb_rating.is_some() {
            "RuTor / KP / IMDb"
        } else if ratings.kp_rating.is_some() {
            "Kinopoisk"
        } else if ratings.imdb_rating.is_some() {
            "IMDb / Cinemeta"
        } else {
            "OpenMetadata"
        };
        return Some(ResolvedMetadata {
            title: primary,
            year: y_hint,
            poster_url: ratings.poster_url,
            description: String::new(),
            kp_rating: ratings.kp_rating,
            imdb_rating: ratings.imdb_rating,
            source: src.to_string(),
            cached: false,
            latency_ms: 0,
            fetched_at: Utc::now().timestamp(),
            imdb_id: ratings.imdb_id,
            diag: ratings.diag,
        });
    }
    None
}

#[allow(clippy::too_many_arguments)]
async fn fetch_ratings_fresh(
    http: &Client,
    userdata_dir: &Path,
    process_mgr: Option<&ProcessManager>,
    cache_key: &str,
    variants: &[String],
    y_hint: Option<u16>,
    is_series: bool,
    topic_url: Option<&str>,
    existing: Option<&ResolvedMetadata>,
) -> CachedRatings {
    let mut out = CachedRatings {
        kp_rating: existing.and_then(|m| m.kp_rating),
        imdb_rating: existing.and_then(|m| m.imdb_rating),
        imdb_id: existing.and_then(|m| m.imdb_id.clone()),
        fetched_at: Utc::now().timestamp(),
        ..Default::default()
    };
    let clients = build_client_list(http, userdata_dir, process_mgr);
    let mut diag: Vec<String> = Vec::new();
    diag.push(format!("v={}", variants.join("/")));

    // 0. Direct RuTor topic page (proxy + mirror fallback) yields exact kp_id / imdb_id / ratings.
    if let Some(url) = topic_url.filter(|u| u.starts_with("http")) {
        let rt = fetch_rutor_topic_ratings(&clients, url).await;
        if let Some(d) = rt.diag { diag.push(d); }
        if out.kp_id.is_none() { out.kp_id = rt.kp_id; }
        if out.imdb_id.is_none() { out.imdb_id = rt.imdb_id; }
        if out.kp_rating.is_none() { out.kp_rating = rt.kp_rating; }
        if out.imdb_rating.is_none() { out.imdb_rating = rt.imdb_rating; }
        if out.poster_url.is_none() { out.poster_url = rt.poster_url; }
    } else {
        diag.push("rutor=no_topic_url".into());
    }

    // 1. Wikidata across each clean variant (RU + EN) for P2603 / P345.
    let mut en_query: Option<String> = None;
    if out.kp_id.is_none() || out.imdb_id.is_none() {
        for v in variants {
            let lang = if has_cyrillic(v) { "ru" } else { "en" };
            let (hit_opt, wd_diag) = lookup_wikidata(http, v, y_hint, lang).await;
            diag.push(wd_diag);
            if let Some(hit) = hit_opt {
                if out.kp_id.is_none() { out.kp_id = hit.kp_id; }
                if out.imdb_id.is_none() { out.imdb_id = hit.imdb_id; }
                if en_query.is_none() { en_query = hit.en_label; }
                if out.kp_id.is_some() && out.imdb_id.is_some() { break; }
            }
        }
    }

    // 2. Open Kinopoisk XML returns BOTH kp_rating and imdb_rating keylessly.
    if let Some(kp_id) = out.kp_id {
        if out.kp_rating.is_none() || out.imdb_rating.is_none() {
            let (kp_r, imdb_r, xml_diag) = fetch_kp_xml_ratings(http, kp_id).await;
            diag.push(xml_diag);
            if out.kp_rating.is_none() { out.kp_rating = kp_r; }
            if out.imdb_rating.is_none() { out.imdb_rating = imdb_r; }
        }
        if out.poster_url.is_none() {
            out.poster_url = Some(format!("https://st.kp.yandex.net/images/film_big/{kp_id}.jpg"));
        }
    }

    let latin_candidates: Vec<String> = {
        let mut list = Vec::new();
        if let Some(en) = en_query { list.push(en); }
        for v in variants {
            if has_latin_word(v) && !list.iter().any(|x| x.eq_ignore_ascii_case(v)) {
                list.push(v.clone());
            }
        }
        list
    };

    // 3. Verified IMDb ID via open suggestion API.
    if out.imdb_id.is_none() && out.imdb_rating.is_none() {
        for q in &latin_candidates {
            let (tt_opt, sg_diag) = lookup_imdb_id_suggest(http, q, y_hint).await;
            diag.push(sg_diag);
            if tt_opt.is_some() {
                out.imdb_id = tt_opt;
                break;
            }
        }
    }

    // 3b. Local IMDb TSV dataset lookup (cached compact binary index, keyless & WAF-proof).
    if out.imdb_rating.is_none() {
        if let Some(ref tt) = out.imdb_id {
            let (r, tsv_diag) = lookup_imdb_rating_local(userdata_dir, &clients, tt).await;
            diag.push(tsv_diag);
            out.imdb_rating = r;
        }
    }

    // 4. Stremio Cinemeta direct lookup by IMDb ID.
    if out.imdb_rating.is_none() {
        if let Some(ref tt) = out.imdb_id {
            let (r, poster, cin_diag) = fetch_cinemeta_by_id(http, tt, is_series).await;
            diag.push(cin_diag);
            out.imdb_rating = r;
            if out.poster_url.is_none() { out.poster_url = poster; }
        }
    }

    // 5. Open IMDb title page JSON-LD fallback (works for fresh titles absent from Cinemeta/TSV).
    if out.imdb_rating.is_none() {
        if let Some(ref tt) = out.imdb_id {
            let (r, poster, pg_diag) = fetch_imdb_page_rating(&clients, tt).await;
            diag.push(pg_diag);
            out.imdb_rating = r;
            if out.poster_url.is_none() { out.poster_url = poster; }
        }
    }

    // 6. Verified Cinemeta search fallback + local TSV / IMDb page JSON-LD if tt returned without rating.
    if out.imdb_rating.is_none() {
        for q in &latin_candidates {
            let (r, tt, poster, cs_diag) = search_cinemeta_rating(http, q, y_hint, is_series).await;
            diag.push(cs_diag);
            if r.is_some() || tt.is_some() {
                if out.imdb_rating.is_none() { out.imdb_rating = r; }
                if out.imdb_id.is_none() { out.imdb_id = tt.clone(); }
                if out.poster_url.is_none() { out.poster_url = poster; }
                if out.imdb_rating.is_none() {
                    if let Some(ref found_tt) = tt {
                        let (tr, td) = lookup_imdb_rating_local(userdata_dir, &clients, found_tt).await;
                        diag.push(td);
                        if tr.is_some() { out.imdb_rating = tr; }
                    }
                }
                if out.imdb_rating.is_none() {
                    if let Some(ref found_tt) = tt {
                        let (pr, pp, pd) = fetch_imdb_page_rating(&clients, found_tt).await;
                        diag.push(pd);
                        if out.imdb_rating.is_none() { out.imdb_rating = pr; }
                        if out.poster_url.is_none() { out.poster_url = pp; }
                    }
                }
                if out.imdb_rating.is_some() { break; }
            }
        }
    }

    out.diag = Some(diag.join(" | "));
    write_cache(userdata_dir, cache_key, &out);
    out
}
