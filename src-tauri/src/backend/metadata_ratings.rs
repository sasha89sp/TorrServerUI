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
use tokio::sync::Notify;

use crate::backend::hum_ytm::resolve_hum_clients;
use crate::backend::imdb_dataset::lookup_imdb_rating_local;
use crate::backend::metadata_cascade::ResolvedMetadata;
use crate::backend::metadata_match::{
    extract_clean_variants, fetch_rutor_topic_ratings, has_cyrillic, has_latin_word,
    is_bogus_poster_url,
};
use crate::backend::metadata_open_ratings::{
    fetch_cinemeta_by_id, fetch_imdb_page_rating, fetch_kp_xml_ratings, lookup_imdb_id_suggest,
    search_cinemeta_rating,
};
use crate::backend::metadata_wikidata::{lookup_ruwiki_en_title, lookup_wikidata};
use crate::backend::process_mgr::ProcessManager;

const RATINGS_HIT_TTL_SECS: i64 = 14 * 86_400;
const RATINGS_NO_POSTER_TTL_SECS: i64 = 6 * 3600;
const RATINGS_MISS_TTL_SECS: i64 = 20 * 60;

static INFLIGHT_RATINGS: OnceLock<Mutex<HashMap<String, Arc<Notify>>>> = OnceLock::new();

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
    pub diag: Option<String>,
}

fn cache_path(userdata_dir: &Path, key: &str) -> PathBuf {
    let mut h = Sha256::new();
    h.update(key.to_lowercase().trim().as_bytes());
    let hex = format!("{:x}", h.finalize());
    userdata_dir.join("cache").join("ratings").join(format!("{}.json", &hex[..24]))
}

fn read_cache(userdata_dir: &Path, key: &str) -> Option<CachedRatings> {
    let c: CachedRatings = serde_json::from_str(&fs::read_to_string(cache_path(userdata_dir, key)).ok()?).ok()?;
    let has_desc = c.description.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false);
    let ttl = if (c.kp_rating.is_some() || c.imdb_rating.is_some()) && c.poster_url.is_some() && has_desc {
        RATINGS_HIT_TTL_SECS
    } else if c.kp_rating.is_some() || c.imdb_rating.is_some() || c.poster_url.is_some() {
        RATINGS_NO_POSTER_TTL_SECS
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

pub fn build_proxy_client_list(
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

/// Deduplicates concurrent rating fetches for the same normalized cache key.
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
    existing: Option<&ResolvedMetadata>,
) -> CachedRatings {
    let map = INFLIGHT_RATINGS.get_or_init(|| Mutex::new(HashMap::new()));
    let (notify, is_leader) = {
        let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = guard.get(cache_key) {
            (Arc::clone(n), false)
        } else {
            let n = Arc::new(Notify::new());
            guard.insert(cache_key.to_string(), Arc::clone(&n));
            (n, true)
        }
    };
    if !is_leader {
        notify.notified().await;
        if let Some(c) = read_cache(userdata_dir, cache_key) {
            return c;
        }
    }
    let _guard = crate::backend::metadata_cache::InflightNotifyGuard {
        active: is_leader,
        map,
        key: cache_key.to_string(),
        notify,
    };
    fetch_ratings_fresh(
        http, userdata_dir, process_mgr, cache_key, variants, y_hint, strict_year, is_series, topic_url, existing,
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
    if let Some(ref m) = existing {
        let has_valid_poster = m.poster_url.as_deref().map(|u| !is_bogus_poster_url(u)).unwrap_or(false);
        if m.kp_rating.is_some() && m.imdb_rating.is_some() && has_valid_poster && !m.description.trim().is_empty() {
            return existing;
        }
    }
    let (variants, parsed_year) = extract_clean_variants(raw_title);
    let primary = variants.first().cloned().unwrap_or_else(|| raw_title.trim().to_string());
    if primary.len() < 2 {
        return existing;
    }
    let strict_year = parsed_year.is_some();
    let y_hint = parsed_year.or(year_hint);
    let cfg = crate::backend::metadata::load_metadata_settings(userdata_dir);
    let flags_mask = format!(
        "{}{}{}{}",
        u8::from(cfg.enable_tracker_html),
        u8::from(cfg.enable_ruwiki),
        u8::from(cfg.enable_kp_xml_rating),
        u8::from(cfg.enable_imdb),
    );
    let key = format!(
        "v7|{flags_mask}|{}|{}|{}",
        primary,
        parsed_year.unwrap_or(0),
        if is_series { "tv" } else { "mv" }
    );

    let ratings = if !force_refresh {
        if let Some(c) = read_cache(userdata_dir, &key) {
            c
        } else {
            fetch_ratings_dedup(
                http, userdata_dir, process_mgr, &key, &variants, y_hint, strict_year, is_series, topic_url, existing.as_ref(),
            )
            .await
        }
    } else {
        fetch_ratings_fresh(
            http, userdata_dir, process_mgr, &key, &variants, y_hint, strict_year, is_series, topic_url, existing.as_ref(),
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
        if meta.description.trim().is_empty() {
            if let Some(d) = ratings.description.clone().filter(|s| !s.trim().is_empty()) {
                meta.description = d;
            }
        }
        if meta.diag.is_none() {
            meta.diag = ratings.diag;
        } else if let Some(rd) = ratings.diag {
            meta.diag = Some(format!("{} | {rd}", meta.diag.unwrap_or_default()));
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
            year: parsed_year.or(year_hint),
            poster_url: ratings.poster_url,
            description: ratings.description.unwrap_or_default(),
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
    strict_year: bool,
    is_series: bool,
    topic_url: Option<&str>,
    existing: Option<&ResolvedMetadata>,
) -> CachedRatings {
    let mut out = CachedRatings {
        kp_rating: existing.and_then(|m| m.kp_rating),
        imdb_rating: existing.and_then(|m| m.imdb_rating),
        imdb_id: existing.and_then(|m| m.imdb_id.clone()),
        poster_url: existing.and_then(|m| m.poster_url.clone()).filter(|u| !is_bogus_poster_url(u)),
        description: existing.map(|m| m.description.trim().to_string()).filter(|s| !s.is_empty()),
        fetched_at: Utc::now().timestamp(),
        ..Default::default()
    };
    let cfg = crate::backend::metadata::load_metadata_settings(userdata_dir);
    let clients = build_proxy_client_list(http, userdata_dir, process_mgr);
    let mut diag: Vec<String> = Vec::new();
    diag.push(format!("v={}", variants.join("/")));

    // 0. Direct RuTor topic page (proxy + mirror fallback) yields exact kp_id / imdb_id / ratings.
    if !cfg.enable_tracker_html {
        diag.push("rutor=skipped(disabled)".into());
    } else if let Some(url) = topic_url.filter(|u| u.starts_with("http")) {
        let rt = fetch_rutor_topic_ratings(&clients, url).await;
        if let Some(d) = rt.diag { diag.push(d); }
        if out.kp_id.is_none() { out.kp_id = rt.kp_id; }
        if out.imdb_id.is_none() { out.imdb_id = rt.imdb_id; }
        if out.kp_rating.is_none() { out.kp_rating = rt.kp_rating; }
        if out.imdb_rating.is_none() { out.imdb_rating = rt.imdb_rating; }
        if out.poster_url.is_none() { out.poster_url = rt.poster_url; }
        if out.description.is_none() { out.description = rt.description; }
    } else {
        diag.push("rutor=no_topic_url".into());
    }

    // 1. Wikidata across each clean variant (proxy-aware, RU + EN) for P2603 / P345.
    let mut en_query: Option<String> = None;
    if !cfg.enable_ruwiki {
        diag.push("wd=skipped(disabled)".into());
    } else if out.kp_id.is_none() || out.imdb_id.is_none() {
        for v in variants {
            let lang = if has_cyrillic(v) { "ru" } else { "en" };
            let (hit_opt, wd_diag) = lookup_wikidata(&clients, v, y_hint, strict_year, lang).await;
            diag.push(wd_diag);
            if let Some(hit) = hit_opt {
                if out.kp_id.is_none() { out.kp_id = hit.kp_id; }
                if out.imdb_id.is_none() { out.imdb_id = hit.imdb_id; }
                if en_query.is_none() { en_query = hit.en_label; }
                if out.kp_id.is_some() && out.imdb_id.is_some() { break; }
            }
        }
    }

    // 1b. Always try RuWikipedia EN langlinks for Cyrillic titles when en_query is missing
    // (covers Wikidata 429 cooldowns and noisy mixed-title variants).
    if cfg.enable_ruwiki && en_query.is_none() && (out.kp_id.is_none() || out.imdb_id.is_none()) {
        if let Some(ru_v) = variants.iter().find(|v| has_cyrillic(v)) {
            if let Some(en_title) = lookup_ruwiki_en_title(&clients, ru_v).await {
                diag.push(format!("rw_en:{en_title}"));
                en_query = Some(en_title.clone());
                if !crate::backend::metadata_wikidata::is_wikidata_cooling_down() {
                    let (hit_opt, wd_diag) =
                        lookup_wikidata(&clients, &en_title, y_hint, strict_year, "en").await;
                    diag.push(wd_diag);
                    if let Some(hit) = hit_opt {
                        if out.kp_id.is_none() { out.kp_id = hit.kp_id; }
                        if out.imdb_id.is_none() { out.imdb_id = hit.imdb_id; }
                    }
                }
            }
        }
    }

    // 1c. Fallback reverse transliteration for pure-Latin Russian releases (e.g. "Chernoe Zerkalo" -> "черное зеркало").
    // If Wikidata is cooling down (HTTP 429), jump straight to RuWikipedia langlinks so IMDb/Cinemeta still work.
    if cfg.enable_ruwiki
        && out.kp_id.is_none()
        && out.imdb_id.is_none()
        && !variants.iter().any(|v| has_cyrillic(v))
    {
        if let Some(first_v) = variants.first() {
            if let Some(tr_ru) = crate::backend::metadata_translit::translit_latin_to_ru(first_v) {
                diag.push(format!("tr_ru:{tr_ru}"));
                if crate::backend::metadata_wikidata::is_wikidata_cooling_down() {
                    if let Some(en_title) = lookup_ruwiki_en_title(&clients, &tr_ru).await {
                        diag.push(format!("rw_en:{en_title}"));
                        en_query = Some(en_title);
                    }
                } else {
                    let (hit_opt, wd_diag) = lookup_wikidata(&clients, &tr_ru, y_hint, strict_year, "ru").await;
                    diag.push(wd_diag);
                    if let Some(hit) = hit_opt {
                        if out.kp_id.is_none() { out.kp_id = hit.kp_id; }
                        if out.imdb_id.is_none() { out.imdb_id = hit.imdb_id; }
                        if en_query.is_none() { en_query = hit.en_label; }
                    } else if let Some(en_title) = lookup_ruwiki_en_title(&clients, &tr_ru).await {
                        diag.push(format!("rw_en:{en_title}"));
                        en_query = Some(en_title);
                    }
                }
            }
        }
    }

    // 2. Open Kinopoisk XML (proxy-aware) returns BOTH kp_rating and imdb_rating keylessly.
    if let Some(kp_id) = out.kp_id {
        if !cfg.enable_kp_xml_rating {
            diag.push("kp_xml=skipped(disabled)".into());
        } else if out.kp_rating.is_none() || out.imdb_rating.is_none() {
            let (kp_r, imdb_r, xml_diag) = fetch_kp_xml_ratings(&clients, kp_id).await;
            diag.push(xml_diag);
            if out.kp_rating.is_none() { out.kp_rating = kp_r; }
            if out.imdb_rating.is_none() { out.imdb_rating = imdb_r; }
        }
        if out.poster_url.is_none() {
            let img_tpl = if cfg.compact_posters_only {
                format!("https://st.kp.yandex.net/images/film_iphone/iphone360_{kp_id}.jpg")
            } else {
                format!("https://st.kp.yandex.net/images/film_big/{kp_id}.jpg")
            };
            out.poster_url = Some(img_tpl);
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

    if !cfg.enable_imdb {
        diag.push("imdb=skipped(disabled)".into());
    } else {
        // 3. Verified IMDb ID via open suggestion API (proxy-aware).
        if out.imdb_id.is_none() && out.imdb_rating.is_none() {
            for q in &latin_candidates {
                let (tt_opt, sg_diag) = lookup_imdb_id_suggest(&clients, q, y_hint, strict_year).await;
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

        // 4-5. Direct IMDb ID lookup via Cinemeta and IMDb JSON-LD HTML (rating, poster, description).
        if let Some(ref tt) = out.imdb_id.clone() {
            if out.imdb_rating.is_none() || out.poster_url.is_none() || out.description.is_none() {
                let (r, p, d, cd) = fetch_cinemeta_by_id(&clients, tt, is_series).await;
                diag.push(cd);
                if out.imdb_rating.is_none() { out.imdb_rating = r; }
                if out.poster_url.is_none() { out.poster_url = p; }
                if out.description.is_none() { out.description = d; }
            }
            if out.imdb_rating.is_none() || out.poster_url.is_none() || out.description.is_none() {
                let (r, p, d, pd) = fetch_imdb_page_rating(&clients, tt).await;
                diag.push(pd);
                if out.imdb_rating.is_none() { out.imdb_rating = r; }
                if out.poster_url.is_none() { out.poster_url = p; }
                if out.description.is_none() { out.description = d; }
            }
        }

        // 6. Verified Cinemeta search fallback + TSV / IMDb page JSON-LD only for a NEW tt ID.
        if out.imdb_rating.is_none() || out.poster_url.is_none() || out.description.is_none() {
            let already_tried_tt = out.imdb_id.clone();
            for q in &latin_candidates {
                let (r, tt, p, desc, cs_diag) = search_cinemeta_rating(&clients, q, y_hint, strict_year, is_series).await;
                diag.push(cs_diag);
                if r.is_none() && tt.is_none() && p.is_none() && desc.is_none() { continue; }
                if out.imdb_rating.is_none() { out.imdb_rating = r; }
                let new_tt = tt.as_deref().filter(|f| already_tried_tt.as_deref().map(|p0| !f.eq_ignore_ascii_case(p0)).unwrap_or(true));
                if out.imdb_id.is_none() { out.imdb_id = tt.clone(); }
                if out.poster_url.is_none() { out.poster_url = p; }
                if out.description.is_none() { out.description = desc; }
                if let Some(found_tt) = new_tt {
                    if out.imdb_rating.is_none() {
                        let (tr, td) = lookup_imdb_rating_local(userdata_dir, &clients, found_tt).await;
                        diag.push(td);
                        if tr.is_some() { out.imdb_rating = tr; }
                    }
                    if out.imdb_rating.is_none() || out.poster_url.is_none() || out.description.is_none() {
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

    out.diag = Some(diag.join(" | "));
    write_cache(userdata_dir, cache_key, &out);
    out
}

