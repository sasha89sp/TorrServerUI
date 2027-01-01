//! Section-aware RuTor `/top` parser & shared snapshot cache (all 18 headings in 1 HTTP fetch).
//! Keeps `Топ 24ч` strictly scoped to the first heading and serves every Movies & Downloads
//! category instantaneously from memory for 10 minutes.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde_json::Value;
use torrserver_core::{is_onion_url, parse_mirror_list, DEFAULT_RUTOR_MIRRORS};

use crate::backend::search_rutor::{
    decode_basic_entities, parse_rutor_rows_limited, prioritize_mirrors, remember_mirror,
    strip_html_tags,
};
use crate::backend::search_smart::build_http_client;

const RUTOR_TOP_CACHE_TTL_SECS: u64 = 600;
const MAX_ROWS_PER_SECTION: usize = 60;

#[derive(Debug, Clone)]
pub struct RutorTopSnapshot {
    pub mirror: String,
    pub sections: HashMap<String, Vec<Value>>,
    pub section_order: Vec<String>,
    pub fetched_at: Instant,
}

static RUTOR_TOP_SNAPSHOT: OnceLock<Mutex<Option<RutorTopSnapshot>>> = OnceLock::new();

pub struct RutorTopFetchOutcome {
    pub rows: Vec<Value>,
    pub mirror: String,
    pub total_sections: usize,
    pub from_cache: bool,
    pub fallback_flat: bool,
}

/// Maps a normalized Russian RuTor `<h2>` heading to a stable section id + optional default `type`.
pub fn classify_rutor_top_heading(heading_plain: &str) -> Option<(&'static str, Option<&'static str>)> {
    let h = heading_plain.to_lowercase();
    if h.contains("24 час") || h.contains("за последние 24") {
        Some(("24h", None))
    } else if h.contains("зарубежные фильмы") {
        Some(("rt_movies_foreign", Some("Фильм")))
    } else if h.contains("наши фильмы") {
        Some(("rt_movies_ru", Some("Фильм")))
    } else if h.contains("научно-популярные") || h.contains("научно популярные") {
        Some(("rt_movies_sci", Some("Фильм")))
    } else if h.contains("зарубежные сериалы") {
        Some(("rt_series_foreign", Some("Сериал")))
    } else if h.contains("наши сериалы") {
        Some(("rt_series_ru", Some("Сериал")))
    } else if h.contains("телевизор") {
        Some(("rt_tv", Some("ТВ")))
    } else if h.contains("мультипликация") {
        Some(("rt_animation", None))
    } else if h.contains("аниме") {
        Some(("rt_anime", None))
    } else if h.contains("иностранные релизы") {
        Some(("rt_foreign_rel", None))
    } else if h.contains("музыка") {
        Some(("rt_music", Some("Альбом")))
    } else if h.contains("игры") {
        Some(("rt_games", Some("Игра")))
    } else if h.contains("софт") {
        Some(("rt_soft", Some("Софт")))
    } else if h.contains("спорт") {
        Some(("rt_sport", Some("Спорт")))
    } else if h.contains("юмор") {
        Some(("rt_humor", Some("Юмор")))
    } else if h.contains("хозяйство") {
        Some(("rt_household", Some("Файл")))
    } else if h.contains("книги") {
        Some(("rt_books", Some("Книга")))
    } else if h.contains("другое") {
        Some(("rt_other", Some("Файл")))
    } else {
        None
    }
}

pub fn is_rutor_top_section_id(period: &str) -> bool {
    period.starts_with("rt_")
}

fn find_ci_ascii(haystack: &str, needle_lower: &str, from: usize) -> Option<usize> {
    let h = haystack.as_bytes().get(from..)?;
    let n = needle_lower.as_bytes();
    if n.is_empty() || h.len() < n.len() {
        return None;
    }
    h.windows(n.len())
        .position(|w| w.eq_ignore_ascii_case(n))
        .map(|rel| from + rel)
}

fn normalize_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Splits RuTor `/top` HTML by `<h2>` headings and parses every section without a global 100-row cutoff.
pub fn parse_rutor_top_sections(html: &str, base_url: &str) -> (HashMap<String, Vec<Value>>, Vec<String>) {
    let mut sections: HashMap<String, Vec<Value>> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut headers: Vec<(usize, usize, String)> = Vec::new();

    let mut pos = 0;
    while let Some(h_start) = find_ci_ascii(html, "<h2", pos) {
        let Some(gt_rel) = html[h_start..].find('>') else {
            break;
        };
        let body_start = h_start + gt_rel + 1;
        let Some(h_end) = find_ci_ascii(html, "</h2>", body_start) else {
            break;
        };
        let raw_heading = &html[body_start..h_end];
        let plain = normalize_ws(&decode_basic_entities(&strip_html_tags(raw_heading)));
        let next_pos = h_end + 5;
        headers.push((h_start, next_pos, plain));
        pos = next_pos;
    }

    for (idx, (_h_start, body_start, heading_plain)) in headers.iter().enumerate() {
        let Some((sec_id, type_override)) = classify_rutor_top_heading(heading_plain) else {
            continue;
        };
        let block_end = headers
            .get(idx + 1)
            .map(|(next_start, _, _)| *next_start)
            .unwrap_or(html.len());
        let block = &html[*body_start..block_end];
        let mut rows = parse_rutor_rows_limited(block, base_url, MAX_ROWS_PER_SECTION);
        if rows.is_empty() {
            continue;
        }
        if let Some(forced_type) = type_override {
            for r in &mut rows {
                if let Some(obj) = r.as_object_mut() {
                    obj.insert("type".to_string(), Value::String(forced_type.to_string()));
                }
            }
        }
        if !sections.contains_key(sec_id) {
            order.push(sec_id.to_string());
        }
        let entry = sections.entry(sec_id.to_string()).or_default();
        entry.append(&mut rows);
    }

    (sections, order)
}

async fn fetch_rutor_top_html(
    client: &Client,
    tor_proxy: Option<&str>,
    base: &str,
) -> Result<String, String> {
    let url = format!("{}/top", base.trim_end_matches('/'));
    let active_client = if is_onion_url(base) {
        let Some(tor_url) = tor_proxy.map(str::trim).filter(|s| !s.is_empty()) else {
            return Err("Для .onion зеркала RuTor требуется Tor".to_string());
        };
        build_http_client(Some(tor_url), 18)?
    } else {
        client.clone()
    };
    let per_mirror_timeout = if is_onion_url(base) {
        Duration::from_secs(18)
    } else {
        Duration::from_millis(4500)
    };
    let resp = active_client
        .get(&url)
        .timeout(per_mirror_timeout)
        .send()
        .await
        .map_err(|e| format!("RuTor ({base}/top): {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("RuTor ({base}/top): HTTP {}", resp.status().as_u16()));
    }
    resp.text()
        .await
        .map_err(|e| format!("RuTor read ({base}/top): {e}"))
}

fn read_cached_snapshot(section_id: &str) -> Option<RutorTopFetchOutcome> {
    let guard = RUTOR_TOP_SNAPSHOT.get_or_init(|| Mutex::new(None)).lock().ok()?;
    let snap = guard.as_ref()?;
    if snap.fetched_at.elapsed() >= Duration::from_secs(RUTOR_TOP_CACHE_TTL_SECS) {
        return None;
    }
    let rows = snap.sections.get(section_id)?.clone();
    if rows.is_empty() {
        return None;
    }
    Some(RutorTopFetchOutcome {
        rows,
        mirror: snap.mirror.clone(),
        total_sections: snap.section_order.len(),
        from_cache: true,
        fallback_flat: false,
    })
}

pub async fn fetch_rutor_top_section(
    client: &Client,
    rutor_url: &str,
    tor_proxy: Option<&str>,
    section_id: &str,
) -> Result<RutorTopFetchOutcome, String> {
    if let Some(hit) = read_cached_snapshot(section_id) {
        return Ok(hit);
    }

    let mirrors = prioritize_mirrors(parse_mirror_list(rutor_url, DEFAULT_RUTOR_MIRRORS));
    if mirrors.is_empty() {
        return Err("Список зеркал RuTor пуст".to_string());
    }

    let mut last_err = "Зеркала RuTor недоступны".to_string();
    for base in mirrors {
        match fetch_rutor_top_html(client, tor_proxy, &base).await {
            Ok(html) => {
                let (mut sections, mut order) = parse_rutor_top_sections(&html, &base);
                let mut fallback_flat = false;
                if sections.is_empty() {
                    let flat = parse_rutor_rows_limited(&html, &base, 100);
                    if flat.is_empty() {
                        last_err = format!("RuTor ({base}/top): пустой ответ");
                        continue;
                    }
                    sections.insert("24h".to_string(), flat);
                    order.push("24h".to_string());
                    fallback_flat = true;
                }
                remember_mirror(&base);
                let total_sections = order.len();
                let picked = sections.get(section_id).cloned().unwrap_or_default();
                if let Ok(mut guard) = RUTOR_TOP_SNAPSHOT.get_or_init(|| Mutex::new(None)).lock() {
                    *guard = Some(RutorTopSnapshot {
                        mirror: base.clone(),
                        sections,
                        section_order: order,
                        fetched_at: Instant::now(),
                    });
                }
                if !picked.is_empty() {
                    return Ok(RutorTopFetchOutcome {
                        rows: picked,
                        mirror: base,
                        total_sections,
                        from_cache: false,
                        fallback_flat,
                    });
                }
                return Err(format!(
                    "RuTor ({base}/top): раздел «{section_id}» не найден (разобрано секций: {total_sections})"
                ));
            }
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}
