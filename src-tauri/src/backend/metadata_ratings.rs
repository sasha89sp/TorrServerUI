//! Keyless Kinopoisk & IMDb rating enrichment for Tauri v2 (open sources only).
//! Chains: RuTor topic HTML -> Wikidata (P2603 / P345) -> RuWiki EN -> KP XML
//! -> IMDb Suggest -> Local TSV -> Cinemeta -> IMDb JSON-LD, with proxy fallback & in-flight dedup.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::watch;

use crate::backend::hum_ytm::resolve_module_clients;
use crate::backend::imdb_dataset::lookup_imdb_rating_local;
use crate::backend::metadata_cascade::ResolvedMetadata;
use crate::backend::metadata_match::{
    extract_clean_variants, fetch_rutor_topic_ratings, has_cyrillic, has_latin_word,
    is_bogus_poster_url, RutorTopicMeta,
};
use crate::backend::metadata_parse::{
    build_disambig_key, detect_origin_hint, is_recent_release_year,
};
use crate::backend::metadata_open_ratings::{
    fetch_cinemeta_by_id, fetch_imdb_page_rating, fetch_kp_xml_ratings, lookup_imdb_id_suggest,
    search_cinemeta_rating,
};
use crate::backend::metadata_rutor_lookup::recover_rutor_topic_url;
use crate::backend::metadata_ruwiki::lookup_ruwiki_meta_diag;
use crate::backend::metadata_wikidata::{
    is_wikidata_cooling_down, lookup_wikidata, lookup_wikidata_by_qid,
};
use crate::backend::process_mgr::ProcessManager;

const RATINGS_RECENT_TTL_SECS: i64 = 12 * 3600;
const RATINGS_NO_POSTER_TTL_SECS: i64 = 6 * 3600;
const RATINGS_MISS_TTL_SECS: i64 = 20 * 60;

static INFLIGHT_RATINGS: OnceLock<Mutex<HashMap<String, watch::Receiver<bool>>>> = OnceLock::new();

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CachedRatings {
    pub kp_rating: Option<f64>,
    pub imdb_rating: Option<f64>,
    pub kp_id: Option<u64>,
    pub imdb_id: Option<String>,
    pub poster_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub fetched_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diag: Option<String>,
    #[serde(default)]
    pub from_topic: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic_url: Option<String>,
}

fn cache_allows_topic(c: &CachedRatings, need_topic: bool) -> bool {
    if !need_topic || c.from_topic {
        return true;
    }
    let has_desc = c.description.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false);
    c.kp_rating.is_some() && c.imdb_rating.is_some() && c.poster_url.is_some() && has_desc
}

fn cache_path(userdata_dir: &Path, key: &str) -> PathBuf {
    let mut h = Sha256::new();
    h.update(key.to_lowercase().trim().as_bytes());
    let hex = format!("{:x}", h.finalize());
    userdata_dir.join("cache").join("ratings").join(format!("{}.json", &hex[..24]))
}

fn read_cache(userdata_dir: &Path, key: &str) -> Option<CachedRatings> {
    let hit_ttl = crate::backend::metadata_cache::effective_cache_ttl_secs(userdata_dir);
    if hit_ttl <= 0 {
        return None;
    }
    let c: CachedRatings = serde_json::from_str(&fs::read_to_string(cache_path(userdata_dir, key)).ok()?).ok()?;
    let has_desc = c.description.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false);
    let ttl = if (c.kp_rating.is_some() || c.imdb_rating.is_some()) && c.poster_url.is_some() && has_desc {
        if is_recent_release_year(c.year) && (c.kp_rating.is_none() || c.imdb_rating.is_none()) {
            hit_ttl.min(RATINGS_RECENT_TTL_SECS)
        } else {
            hit_ttl
        }
    } else if c.kp_rating.is_some() || c.imdb_rating.is_some() || c.poster_url.is_some() {
        hit_ttl.min(RATINGS_NO_POSTER_TTL_SECS)
    } else {
        hit_ttl.min(RATINGS_MISS_TTL_SECS)
    };
    if Utc::now().timestamp() - c.fetched_at > ttl {
        return None;
    }
    if let Some(d) = c.diag.as_deref() {
        if d.contains("rejected(year:") && d.contains("imdb_tsv(") && !d.contains("skipped:cin_rejected") {
            return None;
        }
    }
    Some(c)
}

fn mark_cached_diag(mut c: CachedRatings) -> CachedRatings {
    let tagged = match c.diag.take() {
        Some(d) if !d.is_empty() && !d.contains("from=cache") => format!("from=cache | {d}"),
        Some(d) => d,
        None => "from=cache".to_string(),
    };
    c.diag = Some(tagged);
    c
}

fn write_cache(userdata_dir: &Path, key: &str, c: &CachedRatings) {
    if crate::backend::metadata_cache::effective_meta_ttl_days(userdata_dir) == 0 {
        return;
    }
    let p = cache_path(userdata_dir, key);
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec(c) {
        let _ = fs::write(p, bytes);
    }
}

pub fn build_proxy_client_list(
    http: &Client,
    userdata_dir: &Path,
    process_mgr: Option<&ProcessManager>,
) -> Vec<(String, Client)> {
    if let Some(pm) = process_mgr {
        let (list, info) = resolve_module_clients(userdata_dir, pm, http, "movies", "https://www.wikidata.org");
        let mut mapped: Vec<(String, Client)> = list.into_iter().map(|(lbl, c, _)| (lbl, c)).collect();
        let mod_vpn = crate::backend::module_vpn::load_module_vpn_mode(userdata_dir, "movies");
        let wd_route = crate::backend::vpn_split::resolve_route_detailed(userdata_dir, "https://www.wikidata.org");
        let has_proxy_client = mapped.iter().any(|(lbl, _)| lbl.starts_with("AWG") || lbl.starts_with("Tor"));
        if !has_proxy_client
            && info.mode != "never"
            && info.mode != "off"
            && wd_route.decision != crate::backend::vpn_split::SplitDecision::ForceDirect
        {
            let proxies = crate::backend::search_smart::resolve_active_proxies_detailed(userdata_dir, pm, "");
            if let Some(awg) = proxies.primary {
                let lbl = if proxies.primary_is_proc { "AWG" } else { "AWG(ext)" };
                if let Ok(c) = crate::backend::search_smart::build_http_client(Some(&awg), 14) {
                    if mod_vpn == "auto" {
                        mapped.insert(0, (lbl.to_string(), c));
                    } else {
                        // Keep user's direct mode first, but allow seamless fallback on 429/network errors.
                        mapped.push((lbl.to_string(), c));
                    }
                }
            }
        }
        if !mapped.is_empty() {
            return mapped;
        }
    }
    vec![("Direct".to_string(), http.clone())]
}

/// Deduplicates concurrent rating fetches for the same normalized cache key.
#[allow(clippy::too_many_arguments)]
async fn fetch_ratings_dedup(
    http: &Client,
    userdata_dir: &Path,
    process_mgr: Option<&ProcessManager>,
    cache_key: &str,
    variants: &[String],
    y_hint: Option<u16>,
    strict_year: bool,
    is_series: bool,
    topic_url: Option<&str>,
    infohash: Option<&str>,
    existing: Option<&ResolvedMetadata>,
    prefetched_rutor: Option<RutorTopicMeta>,
) -> CachedRatings {
    let map = INFLIGHT_RATINGS.get_or_init(|| Mutex::new(HashMap::new()));
    let (wait_rx, leader_tx) = {
        let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(rx) = guard.get(cache_key) {
            (Some(rx.clone()), None)
        } else {
            let (tx, rx) = watch::channel(false);
            guard.insert(cache_key.to_string(), rx);
            (None, Some(Arc::new(tx)))
        }
    };
    let need_topic = topic_url.map(|u| u.trim().starts_with("http")).unwrap_or(false);
    if let Some(mut rx) = wait_rx {
        let _ = rx.wait_for(|&done| done).await;
        if let Some(c) = read_cache(userdata_dir, cache_key).filter(|c| cache_allows_topic(c, need_topic)) {
            return mark_cached_diag(c);
        }
    }
    let _guard = leader_tx.map(|tx| crate::backend::metadata_cache::InflightNotifyGuard {
        active: true,
        map,
        key: cache_key.to_string(),
        tx,
    });
    fetch_ratings_fresh(
        http, userdata_dir, process_mgr, cache_key, variants, y_hint, strict_year, is_series, topic_url, infohash, existing, prefetched_rutor, false,
    )
    .await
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
    enrich_metadata_with_ratings_with_prefetched(
        http, userdata_dir, process_mgr, raw_title, year_hint, is_series, force_refresh, topic_url, None, existing, None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn enrich_metadata_with_ratings_with_prefetched(
    http: &Client,
    userdata_dir: &Path,
    process_mgr: Option<&ProcessManager>,
    raw_title: &str,
    year_hint: Option<u16>,
    is_series: bool,
    force_refresh: bool,
    topic_url: Option<&str>,
    infohash: Option<&str>,
    existing: Option<ResolvedMetadata>,
    prefetched_rutor: Option<RutorTopicMeta>,
) -> Option<ResolvedMetadata> {
    if !force_refresh {
        if let Some(ref m) = existing {
            let has_valid_poster = m.poster_url.as_deref().map(|u| !is_bogus_poster_url(u)).unwrap_or(false);
            if m.kp_rating.is_some() && m.imdb_rating.is_some() && has_valid_poster && !m.description.trim().is_empty() {
                return existing;
            }
        }
    }
    let (variants, parsed_year) = extract_clean_variants(raw_title);
    let primary = variants.first().cloned().unwrap_or_else(|| raw_title.trim().to_string());
    if primary.len() < 2 {
        return existing;
    }
    let y_hint = parsed_year.or(year_hint);
    let strict_year = y_hint.is_some();
    let cfg = crate::backend::metadata::load_metadata_settings(userdata_dir);
    let flags_mask = format!(
        "{}{}{}{}",
        u8::from(cfg.enable_tracker_html),
        u8::from(cfg.enable_ruwiki),
        u8::from(cfg.enable_kp_xml_rating),
        u8::from(cfg.enable_imdb),
    );
    let disambig = build_disambig_key(&variants);
    let origin_tag = detect_origin_hint(raw_title, &variants).as_str();
    let key = format!(
        "v11|{flags_mask}|{}|{}|{}|{}",
        primary,
        disambig,
        y_hint.unwrap_or(0),
        if is_series { "tv" } else { "mv" }
    );
    let need_topic = topic_url.map(|u| u.trim().starts_with("http")).unwrap_or(false);

    let ratings = if !force_refresh {
        if let Some(c) = read_cache(userdata_dir, &key).filter(|c| cache_allows_topic(c, need_topic)) {
            mark_cached_diag(c)
        } else {
            fetch_ratings_dedup(
                http, userdata_dir, process_mgr, &key, &variants, y_hint, strict_year, is_series, topic_url, infohash, existing.as_ref(), prefetched_rutor,
            )
            .await
        }
    } else {
        fetch_ratings_fresh(
            http, userdata_dir, process_mgr, &key, &variants, y_hint, strict_year, is_series, topic_url, infohash, existing.as_ref(), prefetched_rutor, true,
        )
        .await
    };
    let mut ratings = ratings;
    ratings.diag = Some(match ratings.diag.take() {
        Some(d) if !d.is_empty() && !d.contains("orig=") => format!("orig={origin_tag} | {d}"),
        Some(d) => d,
        None => format!("orig={origin_tag}"),
    });

    if let Some(mut meta) = existing {
        if force_refresh {
            if ratings.kp_rating.is_some() { meta.kp_rating = ratings.kp_rating; }
            if ratings.imdb_rating.is_some() { meta.imdb_rating = ratings.imdb_rating; }
            if ratings.imdb_id.is_some() { meta.imdb_id = ratings.imdb_id; }
            if ratings.kp_id.is_some() { meta.kp_id = ratings.kp_id; }
            if ratings.topic_url.is_some() { meta.topic_url = ratings.topic_url; }
            if ratings.year.is_some() { meta.year = ratings.year; }
            if ratings.poster_url.as_deref().map(|u| !is_bogus_poster_url(u)).unwrap_or(false) {
                meta.poster_url = ratings.poster_url;
            }
            if let Some(d) = ratings.description.clone().filter(|s| !s.trim().is_empty()) {
                meta.description = d;
            }
        } else {
            if meta.kp_rating.is_none() { meta.kp_rating = ratings.kp_rating; }
            if meta.imdb_rating.is_none() { meta.imdb_rating = ratings.imdb_rating; }
            if meta.imdb_id.is_none() { meta.imdb_id = ratings.imdb_id; }
            if meta.kp_id.is_none() { meta.kp_id = ratings.kp_id; }
            if meta.topic_url.is_none() { meta.topic_url = ratings.topic_url; }
            if meta.year.is_none() { meta.year = ratings.year; }
            if meta.poster_url.as_deref().map(is_bogus_poster_url).unwrap_or(true) {
                meta.poster_url = ratings.poster_url;
            }
            if meta.description.trim().is_empty() {
                if let Some(d) = ratings.description.clone().filter(|s| !s.trim().is_empty()) {
                    meta.description = d;
                }
            }
        }
        if meta.diag.is_none() {
            meta.diag = ratings.diag;
        } else if let Some(rd) = ratings.diag {
            let base = meta.diag.unwrap_or_default();
            let clean_rd = if base.contains("orig=") {
                rd.split(" | ")
                    .filter(|p| !p.trim_start().starts_with("orig="))
                    .collect::<Vec<_>>()
                    .join(" | ")
            } else {
                rd
            };
            if clean_rd.is_empty() {
                meta.diag = Some(base);
            } else {
                meta.diag = Some(format!("{base} | {clean_rd}"));
            }
        }
        if meta.source == "TVMaze" && (ratings.from_topic || ratings.kp_rating.is_some()) {
            meta.source = if ratings.kp_rating.is_some() && meta.imdb_rating.is_some() {
                "RuTor / KP / IMDb".to_string()
            } else {
                "RuTor / KP".to_string()
            };
        }
        return Some(meta);
    }
    if ratings.kp_rating.is_some()
        || ratings.imdb_rating.is_some()
        || ratings.poster_url.is_some()
        || ratings.description.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false)
        || ratings.diag.is_some()
    {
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
            year: parsed_year.or(year_hint).or(ratings.year),
            poster_url: ratings.poster_url,
            description: ratings.description.unwrap_or_default(),
            kp_rating: ratings.kp_rating,
            imdb_rating: ratings.imdb_rating,
            source: src.to_string(),
            cached: false,
            latency_ms: 0,
            fetched_at: Utc::now().timestamp(),
            imdb_id: ratings.imdb_id,
            kp_id: ratings.kp_id,
            topic_url: ratings.topic_url,
            diag: ratings.diag,
        });
    }
    None
}

fn apply_rutor_meta(
    out: &mut CachedRatings,
    diag: &mut Vec<String>,
    rt: RutorTopicMeta,
    suffix: &str,
    rutor_html_kp: &mut bool,
    rutor_html_imdb: &mut bool,
) {
    if let Some(d) = rt.diag { diag.push(if suffix.is_empty() { d } else { format!("{d}{suffix}") }); }
    if out.kp_id.is_none() { out.kp_id = rt.kp_id; }
    if let Some(rt_tt) = rt.imdb_id.filter(|s| s.starts_with("tt")) {
        match out.imdb_id.as_deref() {
            None => out.imdb_id = Some(rt_tt),
            Some(old_tt) if !old_tt.eq_ignore_ascii_case(&rt_tt) => {
                diag.push(format!("imdb_id_replaced({old_tt}->{rt_tt},src=rutor)"));
                out.imdb_id = Some(rt_tt);
                if rt.imdb_rating.is_none() {
                    out.imdb_rating = None;
                }
            }
            _ => {}
        }
    }
    if out.kp_rating.is_none() && rt.kp_rating.is_some() {
        out.kp_rating = rt.kp_rating;
        *rutor_html_kp = true;
    }
    if out.imdb_rating.is_none() && rt.imdb_rating.is_some() {
        out.imdb_rating = rt.imdb_rating;
        *rutor_html_imdb = true;
    }
    if out.poster_url.is_none() { out.poster_url = rt.poster_url; }
    if out.description.is_none() { out.description = rt.description; }
}

fn apply_wd_hit(out: &mut CachedRatings, en_query: &mut Option<String>, hit: crate::backend::metadata_wikidata::WikidataHit) {
    if out.kp_id.is_none() { out.kp_id = hit.kp_id; }
    if out.imdb_id.is_none() { out.imdb_id = hit.imdb_id; }
    if en_query.is_none() { *en_query = hit.en_label; }
}

#[allow(clippy::too_many_arguments)]
async fn fetch_ratings_fresh(
    http: &Client,
    userdata_dir: &Path,
    process_mgr: Option<&ProcessManager>,
    cache_key: &str,
    variants: &[String],
    y_hint: Option<u16>,
    strict_year: bool,
    is_series: bool,
    topic_url: Option<&str>,
    infohash: Option<&str>,
    existing: Option<&ResolvedMetadata>,
    prefetched_rutor: Option<RutorTopicMeta>,
    force_refresh: bool,
) -> CachedRatings {
    let has_http_topic = topic_url.map(|u| u.trim().starts_with("http")).unwrap_or(false);
    let mut out = CachedRatings {
        kp_rating: if force_refresh { None } else { existing.and_then(|m| m.kp_rating) },
        imdb_rating: if force_refresh { None } else { existing.and_then(|m| m.imdb_rating) },
        imdb_id: existing.and_then(|m| m.imdb_id.clone()),
        poster_url: existing.and_then(|m| m.poster_url.clone()).filter(|u| !is_bogus_poster_url(u)),
        description: existing.map(|m| m.description.trim().to_string()).filter(|s| !s.is_empty()),
        fetched_at: Utc::now().timestamp(),
        from_topic: has_http_topic,
        topic_url: topic_url.filter(|u| u.trim().starts_with("http")).map(|u| u.trim().to_string()),
        ..Default::default()
    };
    let cascade_started = std::time::Instant::now();
    let cfg = crate::backend::metadata::load_metadata_settings(userdata_dir);
    let clients = build_proxy_client_list(http, userdata_dir, process_mgr);
    let mut diag: Vec<String> = vec![format!("v={}", variants.join("/"))];

    let mut rutor_html_kp = false;
    let mut rutor_html_imdb = false;

    // 0. Direct RuTor topic page (prefetched, explicit URL, or auto-recovered for Cyrillic/missing-ID titles).
    if !cfg.enable_tracker_html {
        diag.push("rutor=skipped(disabled)".into());
    } else if let Some(rt) = prefetched_rutor {
        apply_rutor_meta(&mut out, &mut diag, rt, "(pre)", &mut rutor_html_kp, &mut rutor_html_imdb);
    } else if let Some(url) = topic_url.filter(|u| u.starts_with("http")) {
        apply_rutor_meta(&mut out, &mut diag, fetch_rutor_topic_ratings(&clients, url).await, "", &mut rutor_html_kp, &mut rutor_html_imdb);
    } else if let Some(first_v) = variants.first() {
        let translit_q = if !has_cyrillic(first_v) {
            crate::backend::metadata_translit::translit_latin_to_ru(first_v)
        } else {
            None
        };
        let rec_query = translit_q.as_deref().unwrap_or(first_v.as_str());
        let should_recover = (has_cyrillic(first_v) || translit_q.is_some())
            && out.kp_id.is_none()
            && out.imdb_id.is_none();
        if should_recover {
            if translit_q.is_some() {
                diag.push(format!("rutor_tr={rec_query}"));
            }
            if let Some(rec_url) = recover_rutor_topic_url(&clients, rec_query, infohash, y_hint).await {
                out.from_topic = true;
                out.topic_url = Some(rec_url.clone());
                diag.push("rutor_rec=ok".into());
                apply_rutor_meta(&mut out, &mut diag, fetch_rutor_topic_ratings(&clients, &rec_url).await, "(rec)", &mut rutor_html_kp, &mut rutor_html_imdb);
            } else {
                diag.push("rutor=no_topic_url".into());
            }
        } else {
            diag.push("rutor=no_topic_url".into());
        }
    } else {
        diag.push("rutor=no_topic_url".into());
    }

    // 1. RuWikipedia single-request lookup (EN langlink + Wikidata QID + year + RU poster/desc)
    //    -> direct Wikidata QID `wbgetentities` (skips `wbsearchentities` 429 storm for Latin titles!).
    let mut en_query: Option<String> = None;
    let mut rw_qid: Option<String> = None;
    if !cfg.enable_ruwiki {
        diag.push("wd=skipped(disabled)".into());
    } else if out.kp_id.is_none() || out.imdb_id.is_none() {
        let ru_v = variants.iter().find(|v| has_cyrillic(v)).map(String::as_str);
        if let Some(rv) = ru_v {
            let (rw_opt, rw_diag) = lookup_ruwiki_meta_diag(&clients, rv, y_hint).await;
            diag.push(rw_diag);
            if let Some(rw) = rw_opt {
                if out.year.is_none() { out.year = rw.year; }
                if out.poster_url.is_none() { out.poster_url = rw.poster_url; }
                if out.description.is_none() { out.description = rw.description; }
                if let Some(en_t) = rw.en_title {
                    diag.push(format!("rw_en:{en_t}"));
                    en_query = Some(en_t);
                }
                rw_qid = rw.wikidata_qid;
            }
        }
        if let Some(qid) = rw_qid.as_deref() {
            let (hit_opt, wd_diag) = lookup_wikidata_by_qid(&clients, qid, y_hint, strict_year).await;
            diag.push(wd_diag);
            if let Some(hit) = hit_opt {
                apply_wd_hit(&mut out, &mut en_query, hit);
            }
        } else if let Some(first_v) = variants.first() {
            if !has_cyrillic(first_v) {
                diag.push("wd:skip(latin)".into());
            } else if !is_wikidata_cooling_down(&clients) {
                let (hit_opt, wd_diag) = lookup_wikidata(&clients, first_v, y_hint, strict_year, "ru").await;
                diag.push(wd_diag);
                if let Some(hit) = hit_opt {
                    apply_wd_hit(&mut out, &mut en_query, hit);
                }
            } else {
                diag.push("wd:cooldown_429".into());
            }
        }
        if out.kp_id.is_none() && out.imdb_id.is_none() && ru_v.is_none() && en_query.is_none() {
            if let Some(tr_ru) = variants.first().and_then(|v| crate::backend::metadata_translit::translit_latin_to_ru(v)) {
                diag.push(format!("tr_ru:{tr_ru}"));
                let (rw_opt, rw_diag) = lookup_ruwiki_meta_diag(&clients, &tr_ru, y_hint).await;
                diag.push(rw_diag);
                if let Some(rw) = rw_opt {
                    if out.year.is_none() { out.year = rw.year; }
                    if out.poster_url.is_none() { out.poster_url = rw.poster_url; }
                    if out.description.is_none() { out.description = rw.description; }
                    if let Some(en_t) = rw.en_title {
                        diag.push(format!("rw_en:{en_t}"));
                        en_query = Some(en_t);
                    }
                    if let Some(qid) = rw.wikidata_qid.as_deref() {
                        let (hit_opt, wd_diag) = lookup_wikidata_by_qid(&clients, qid, y_hint, strict_year).await;
                        diag.push(wd_diag);
                        if let Some(hit) = hit_opt { apply_wd_hit(&mut out, &mut en_query, hit); }
                    }
                }
            }
        }
    }

    if let Some(kp_id) = out.kp_id {
        if out.poster_url.is_none() {
            out.poster_url = Some(if cfg.compact_posters_only {
                format!("https://st.kp.yandex.net/images/film_iphone/iphone360_{kp_id}.jpg")
            } else {
                format!("https://st.kp.yandex.net/images/film_big/{kp_id}.jpg")
            });
        }
    }

    let mut latin_candidates: Vec<String> = Vec::new();
    if let Some(en) = en_query { latin_candidates.push(en); }
    for v in variants {
        if has_latin_word(v) && !latin_candidates.iter().any(|x| x.eq_ignore_ascii_case(v)) {
            latin_candidates.push(v.clone());
        }
    }

    // 2 + 3. Wave A: KP XML (overwrites RuTor HTML guesses) + IMDb Suggest in parallel.
    let need_kp_xml = out.kp_id.is_some()
        && cfg.enable_kp_xml_rating
        && (out.kp_rating.is_none() || rutor_html_kp || out.imdb_rating.is_none() || rutor_html_imdb);
    let need_suggest = cfg.enable_imdb && out.imdb_id.is_none() && (out.imdb_rating.is_none() || rutor_html_imdb);
    let kp_id_val = out.kp_id.unwrap_or(0);
    if out.kp_id.is_some() && !cfg.enable_kp_xml_rating {
        diag.push("kp_xml=skipped(disabled)".into());
    }
    let (kp_xml_res, suggest_res) = tokio::join!(
        async {
            if need_kp_xml { Some(fetch_kp_xml_ratings(&clients, kp_id_val).await) } else { None }
        },
        async {
            if !need_suggest { return (None, Vec::new()); }
            let mut s_diag = Vec::new();
            for q in &latin_candidates {
                let (tt_opt, sg_diag) = lookup_imdb_id_suggest(&clients, q, y_hint, strict_year).await;
                s_diag.push(sg_diag);
                if tt_opt.is_some() { return (tt_opt, s_diag); }
            }
            (None, s_diag)
        }
    );
    let existing_has_imdb_id = existing.and_then(|m| m.imdb_id.as_deref()).map(|s| s.starts_with("tt")).unwrap_or(false);
    if let Some((kp_r, imdb_r, xml_diag)) = kp_xml_res {
        diag.push(xml_diag);
        if kp_r.is_some() && (out.kp_rating.is_none() || rutor_html_kp) {
            out.kp_rating = kp_r;
            rutor_html_kp = false;
        }
        if let Some(new_imdb) = imdb_r {
            let can_overwrite_unbacked = !existing_has_imdb_id && out.imdb_rating.map(|old| (old - new_imdb).abs() >= 0.15).unwrap_or(false);
            if out.imdb_rating.is_none() || rutor_html_imdb || can_overwrite_unbacked {
                if let Some(old) = out.imdb_rating.filter(|&o| (o - new_imdb).abs() >= 0.05) {
                    diag.push(format!("imdb_overwrite({old:.1}->{new_imdb:.1},src=kp_xml)"));
                }
                out.imdb_rating = Some(new_imdb);
                rutor_html_imdb = false;
            }
        }
    }
    let _ = (rutor_html_kp, rutor_html_imdb);
    if !suggest_res.1.is_empty() { diag.extend(suggest_res.1); }
    let rutor_or_wd_imdb = out.imdb_id.is_some();
    if out.imdb_id.is_none() { out.imdb_id = suggest_res.0; }

    if !cfg.enable_imdb {
        diag.push("imdb=skipped(disabled)".into());
    } else {
        // 3b + 4. Wave B: Local IMDb TSV + Cinemeta by ID (year-checked) in parallel.
        let mut rejected_tts: Vec<String> = Vec::new();
        if let Some(tt) = out.imdb_id.clone() {
            let need_tsv = out.imdb_rating.is_none();
            let need_cin = out.imdb_rating.is_none() || out.poster_url.is_none() || out.description.is_none();
            let (tsv_res, cin_res) = tokio::join!(
                async { if need_tsv { Some(lookup_imdb_rating_local(userdata_dir, &clients, &tt).await) } else { None } },
                async { if need_cin { Some(fetch_cinemeta_by_id(&clients, &tt, is_series, y_hint).await) } else { None } }
            );
            let mut cin_rejected = false;
            if let Some((r, p, d, cd)) = cin_res {
                cin_rejected = cd.contains("rejected(year:");
                diag.push(cd);
                if !cin_rejected {
                    if out.imdb_rating.is_none() { out.imdb_rating = r; }
                    if out.poster_url.is_none() { out.poster_url = p; }
                    if out.description.is_none() { out.description = d; }
                }
            }
            if cin_rejected {
                rejected_tts.push(tt.clone());
            }
            if cin_rejected && (!rutor_or_wd_imdb || out.kp_rating.is_none()) {
                if let Some((r, td)) = tsv_res {
                    let suffix = if r.is_some() { "(skipped:cin_rejected)" } else { "" };
                    diag.push(format!("{td}{suffix}"));
                }
                if rutor_or_wd_imdb {
                    diag.push(format!("tt_cleared({tt}):cin_year_mismatch"));
                }
                out.imdb_id = None;
            } else if let Some((r, td)) = tsv_res {
                if cin_rejected && r.is_some() {
                    diag.push(format!("{td}(skipped:cin_rejected)"));
                } else {
                    diag.push(td);
                    if out.imdb_rating.is_none() && !cin_rejected { out.imdb_rating = r; }
                }
            }
            if let Some(valid_tt) = out.imdb_id.clone() {
                if !cin_rejected
                    && (out.imdb_rating.is_none() || out.poster_url.is_none() || out.description.is_none())
                    && cascade_started.elapsed() < std::time::Duration::from_secs(9)
                {
                    let (r, p, d, pd) = fetch_imdb_page_rating(&clients, &valid_tt).await;
                    diag.push(pd);
                    if out.imdb_rating.is_none() { out.imdb_rating = r; }
                    if out.poster_url.is_none() { out.poster_url = p; }
                    if out.description.is_none() { out.description = d; }
                }
            }
        }

        // 6. Verified Cinemeta search fallback + TSV / IMDb page JSON-LD only for a NEW non-rejected tt ID.
        if (out.imdb_rating.is_none() || out.poster_url.is_none() || out.description.is_none())
            && cascade_started.elapsed() >= std::time::Duration::from_secs(9)
        {
            diag.push(format!("budget_cap({}ms)", cascade_started.elapsed().as_millis()));
        } else if out.imdb_rating.is_none() || out.poster_url.is_none() || out.description.is_none() {
            let prev_tt = out.imdb_id.clone();
            for q in &latin_candidates {
                if cascade_started.elapsed() >= std::time::Duration::from_secs(10) {
                    diag.push(format!("budget_cap({}ms)", cascade_started.elapsed().as_millis()));
                    break;
                }
                let (r, tt, p, desc, cs_diag) = search_cinemeta_rating(&clients, q, y_hint, strict_year, is_series).await;
                diag.push(cs_diag);
                if let Some(cand_tt) = tt.as_deref() {
                    if rejected_tts.iter().any(|rej| rej.eq_ignore_ascii_case(cand_tt)) {
                        diag.push(format!("cin_srch_skip_rejected({cand_tt})"));
                        continue;
                    }
                }
                if r.is_none() && tt.is_none() && p.is_none() && desc.is_none() { continue; }
                if out.imdb_rating.is_none() { out.imdb_rating = r; }
                let new_tt = tt.as_deref().filter(|f| {
                    !rejected_tts.iter().any(|rej| rej.eq_ignore_ascii_case(f))
                        && prev_tt.as_deref().map(|p0| !f.eq_ignore_ascii_case(p0)).unwrap_or(true)
                });
                if out.imdb_id.is_none() { out.imdb_id = tt.clone(); }
                if out.poster_url.is_none() { out.poster_url = p; }
                if out.description.is_none() { out.description = desc; }
                if let Some(found_tt) = new_tt {
                    if out.imdb_rating.is_none() {
                        let (tr, td) = lookup_imdb_rating_local(userdata_dir, &clients, found_tt).await;
                        diag.push(td);
                        if tr.is_some() { out.imdb_rating = tr; }
                    }
                    if (out.imdb_rating.is_none() || out.poster_url.is_none() || out.description.is_none())
                        && cascade_started.elapsed() < std::time::Duration::from_secs(10)
                    {
                        let (pr, pp, pdsc, pd) = fetch_imdb_page_rating(&clients, found_tt).await;
                        diag.push(pd);
                        if out.imdb_rating.is_none() { out.imdb_rating = pr; }
                        if out.poster_url.is_none() { out.poster_url = pp; }
                        if out.description.is_none() { out.description = pdsc; }
                    }
                }
                if out.imdb_rating.is_some() && out.poster_url.is_some() && out.description.is_some() { break; }
            }
        }

        // 7. Guaranteed keyless poster CDN fallback by IMDb ID (Stremio Metahub).
        if out.poster_url.is_none() {
            if let Some(tt) = out.imdb_id.as_deref().filter(|t| t.starts_with("tt") && t.len() >= 6) {
                out.poster_url = Some(format!("https://images.metahub.space/poster/medium/{tt}/img"));
                diag.push(format!("poster_fb=metahub({tt})"));
            }
        }
    }

    let diag_str = diag.join(" | ");
    let is_empty_result = out.kp_rating.is_none()
        && out.imdb_rating.is_none()
        && out.poster_url.is_none()
        && out.description.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true);
    let is_transient = diag_str.contains("cooldown_429")
        || diag_str.contains("HTTP 429")
        || diag_str.contains("error sending request")
        || diag_str.contains("timed out")
        || diag_str.contains("waf_202")
        || diag_str.contains("waf_cooldown");
    if out.year.is_none() {
        out.year = y_hint;
    }
    out.diag = Some(diag_str);
    // Never poison the disk miss cache when empty results were caused by transient 429/network/WAF blocks.
    if !(is_empty_result && is_transient) {
        write_cache(userdata_dir, cache_key, &out);
    }
    out
}

