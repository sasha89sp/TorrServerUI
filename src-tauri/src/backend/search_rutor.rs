//! Direct RuTor HTML scraper for `/top` (Top24), `/browse/*` (extended top periods),
//! and `/search/0/0/100/2/{query}` ported from legacy Slint search infra.

use std::sync::{Mutex, OnceLock};

use chrono::Utc;
use reqwest::Client;
use serde_json::{json, Value};
use torrserver_core::{
    clean_media_title, extract_infohash_from_magnet, is_onion_url, parse_human_size,
    parse_mirror_list, percent_encode_basic, DEFAULT_RUTOR_MIRRORS,
};

use crate::backend::search_smart::{build_http_client, clean_tracker_query};

static LAST_OK_RUTOR_MIRROR: OnceLock<Mutex<Option<String>>> = OnceLock::new();

pub(crate) fn prioritize_mirrors(mut mirrors: Vec<String>) -> Vec<String> {
    if let Some(Ok(guard)) = LAST_OK_RUTOR_MIRROR.get().map(|m| m.lock()) {
        if let Some(ref ok) = *guard {
            if let Some(pos) = mirrors.iter().position(|m| m.eq_ignore_ascii_case(ok)) {
                let winner = mirrors.remove(pos);
                mirrors.insert(0, winner);
            }
        }
    }
    mirrors
}

pub(crate) fn remember_mirror(base: &str) {
    let lock = LAST_OK_RUTOR_MIRROR.get_or_init(|| Mutex::new(None));
    if let Ok(mut g) = lock.lock() {
        *g = Some(base.to_string());
    }
}

fn is_technical_group_tag(raw: &str) -> bool {
    let low = raw.trim().to_ascii_lowercase();
    if low.len() < 2 {
        return true;
    }
    const BAD: &[&str] = &[
        "sdr", "hdr", "hdr10", "hdr10+", "dv", "dolby vision", "hevc", "avc", "x264", "x265",
        "h264", "h265", "h.264", "h.265", "av1", "vp9", "1080p", "2160p", "720p", "480p", "4k",
        "uhd", "web-dl", "webdl", "webrip", "bdrip", "bdremux", "remux", "bluray", "hdtv",
        "hdrip", "dvdrip", "d", "l", "a", "p", "mvo", "dvo", "vo", "dub", "sub", "subs", "rus",
        "eng", "ukr", "clean", "line", "proxies", "proxy", "imax", "openmatte",
    ];
    BAD.contains(&low.as_str())
}

pub fn extract_release_group(title_raw: &str) -> String {
    let from_ot = title_raw
        .split_once(" от ")
        .or_else(|| title_raw.split_once(" ОТ "))
        .or_else(|| title_raw.split_once(" От "))
        .map(|(_, tail)| {
            let end = tail
                .find('|')
                .or_else(|| tail.find('['))
                .unwrap_or(tail.len());
            tail[..end].trim()
        });
    if let Some(grp) = from_ot {
        if !grp.is_empty() && !is_technical_group_tag(grp) {
            return grp.chars().take(36).collect();
        }
    }
    let parts: Vec<&str> = title_raw.split(" | ").skip(1).collect();
    for part in parts.into_iter().rev() {
        let grp = part.trim();
        let len = grp.chars().count();
        if (3..=36).contains(&len) && !is_technical_group_tag(grp) {
            return grp.to_string();
        }
    }
    "—".to_string()
}

pub fn rutor_row_to_media_row(
    title_raw: &str,
    magnet: &str,
    infohash_raw: &str,
    topic_url: &str,
    size_bytes: u64,
    seeds: u32,
    leechers: u32,
    date_ts_secs: i64,
    idx: usize,
) -> Value {
    let (clean, year_opt) = clean_media_title(title_raw);
    let infohash = if !infohash_raw.is_empty() {
        infohash_raw.to_lowercase()
    } else {
        extract_infohash_from_magnet(magnet).unwrap_or_else(|| format!("rt-{idx}"))
    };
    let size_gb = (size_bytes as f64) / 1_073_741_824.0;
    let lower = title_raw.to_lowercase();
    let quality = if lower.contains("2160p") || lower.contains("4k") || lower.contains("uhd") {
        "2160p"
    } else if lower.contains("1080p") {
        "1080p"
    } else if lower.contains("720p") {
        "720p"
    } else {
        "HD"
    };
    let hdr = if lower.contains("dolby vision") || lower.contains(" dv ") {
        "DV"
    } else if lower.contains("hdr") {
        "HDR10"
    } else {
        "SDR"
    };
    let media_type = if lower.contains("s0")
        || lower.contains("сезон")
        || lower.contains("серии")
        || lower.contains("серий")
    {
        "Сериал"
    } else {
        "Фильм"
    };
    let poster_code: String = clean
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();

    json!({
        "id": format!("srch-{infohash}"),
        "title": if clean.is_empty() { title_raw } else { clean.as_str() },
        "year": year_opt.unwrap_or(2025),
        "type": media_type,
        "raw_name": title_raw,
        "studio": extract_release_group(title_raw),
        "tracker": "RuTor",
        "playlist": "Поиск",
        "quality": quality,
        "hdr": hdr,
        "kp": Value::Null,
        "imdb": Value::Null,
        "seeds": seeds,
        "leechers": leechers,
        "peers": seeds.saturating_add(leechers),
        "size_gb": (size_gb * 100.0).round() / 100.0,
        "downloaded_gb": 0.0,
        "speed_dl_mb": 0.0,
        "speed_ul_mb": 0.0,
        "progress": 0,
        "ratio": 0.0,
        "eta": "—",
        "status": if seeds > 0 { "Найдено" } else { "Нет сидов" },
        "date_ts": date_ts_secs.saturating_mul(1000),
        "in_lib": false,
        "watched": false,
        "resume": "—",
        "opens": 0,
        "poster_tint": if seeds > 50 { "52, 211, 153" } else { "76, 194, 255" },
        "poster_code": if poster_code.is_empty() { "RT".to_string() } else { poster_code },
        "infohash": infohash,
        "magnet": magnet,
        "topic_url": topic_url,
        "not_in_matrix": true,
        "note": "",
        "files": [],
        "description": if topic_url.is_empty() {
            format!("Источник: RuTor · {title_raw}")
        } else {
            format!("Источник: RuTor ({topic_url}) · {title_raw}")
        },
    })
}

pub(crate) async fn fetch_rutor_page(
    client: &Client,
    tor_proxy: Option<&str>,
    base: &str,
    url: &str,
) -> Result<Vec<Value>, String> {
    let active_client = if is_onion_url(base) {
        let Some(tor_url) = tor_proxy.map(str::trim).filter(|s| !s.is_empty()) else {
            return Err("Для .onion зеркала RuTor требуется Tor".to_string());
        };
        build_http_client(Some(tor_url), 18)?
    } else {
        client.clone()
    };

    let resp = active_client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("RuTor ({base}): {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("RuTor ({base}): HTTP {}", resp.status().as_u16()));
    }
    let html = resp
        .text()
        .await
        .map_err(|e| format!("RuTor read ({base}): {e}"))?;
    Ok(parse_rutor_html(&html, base))
}

pub async fn fetch_rutor_top24(
    client: &Client,
    rutor_url: &str,
    tor_proxy: Option<&str>,
) -> Result<(Vec<Value>, String), String> {
    let mirrors = prioritize_mirrors(parse_mirror_list(rutor_url, DEFAULT_RUTOR_MIRRORS));
    if mirrors.is_empty() {
        return Err("Список зеркал RuTor пуст".to_string());
    }
    let mut last_err = "Зеркала RuTor недоступны".to_string();
    for base in mirrors {
        let url = format!("{base}/top");
        match fetch_rutor_page(client, tor_proxy, &base, &url).await {
            Ok(items) if !items.is_empty() => {
                remember_mirror(&base);
                return Ok((items, base));
            }
            Ok(_) => {
                last_err = format!("RuTor ({base}/top): пустой ответ");
            }
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SearchQueryOptions {
    #[serde(default = "default_match_mode")]
    pub match_mode: String, // "default" | "exact" | "all" | "any"
    #[serde(default = "default_search_scope")]
    pub scope: String, // "title" | "all"
    #[serde(default = "default_cat")]
    pub category: String, // "0" | "1" | "5" | "4" | "16" | "7" | "10"
    #[serde(default = "default_sort_by")]
    pub sort_by: String, // "seeds" | "date" | "size" | "name"
    #[serde(default = "default_sort_dir")]
    pub sort_dir: String, // "desc" | "asc"
}

fn default_match_mode() -> String { "default".to_string() }
fn default_search_scope() -> String { "title".to_string() }
fn default_cat() -> String { "0".to_string() }
fn default_sort_by() -> String { "seeds".to_string() }
fn default_sort_dir() -> String { "desc".to_string() }

impl Default for SearchQueryOptions {
    fn default() -> Self {
        Self {
            match_mode: default_match_mode(),
            scope: default_search_scope(),
            category: default_cat(),
            sort_by: default_sort_by(),
            sort_dir: default_sort_dir(),
        }
    }
}

impl SearchQueryOptions {
    pub fn is_default(&self) -> bool {
        self.match_mode == "default"
            && self.scope == "title"
            && (self.category.is_empty() || self.category == "0")
            && self.sort_by == "seeds"
            && self.sort_dir == "desc"
    }

    pub fn rutor_category_code(&self) -> &str {
        match self.category.trim() {
            "1" | "5" | "4" | "16" | "7" | "10" => self.category.trim(),
            _ => "0",
        }
    }

    pub fn rutor_mode_code(&self) -> &'static str {
        let in_title = self.scope != "all";
        match (in_title, self.match_mode.as_str()) {
            (true, "all") => "110",
            (true, "any") => "120",
            (true, _) => "100",
            (false, "all") => "010",
            (false, "any") => "020",
            (false, _) => "000",
        }
    }

    pub fn rutor_sort_code(&self) -> &'static str {
        let asc = self.sort_dir == "asc";
        match self.sort_by.as_str() {
            "date" => if asc { "1" } else { "0" },
            "size" => if asc { "7" } else { "6" },
            "name" => if asc { "9" } else { "8" },
            _ => if asc { "3" } else { "2" },
        }
    }

    pub fn diag_summary(&self) -> String {
        format!(
            "match={}|scope={}|cat={}|sort={}:{}",
            self.match_mode,
            self.scope,
            self.rutor_category_code(),
            self.sort_by,
            self.sort_dir
        )
    }
}

pub async fn search_rutor_direct(
    client: &Client,
    rutor_url: &str,
    query: &str,
    tor_proxy: Option<&str>,
) -> Result<(Vec<Value>, String), String> {
    search_rutor_direct_opts(client, rutor_url, query, tor_proxy, &SearchQueryOptions::default()).await
}

pub async fn search_rutor_direct_opts(
    client: &Client,
    rutor_url: &str,
    query: &str,
    tor_proxy: Option<&str>,
    opts: &SearchQueryOptions,
) -> Result<(Vec<Value>, String), String> {
    let mirrors = prioritize_mirrors(parse_mirror_list(rutor_url, DEFAULT_RUTOR_MIRRORS));
    if mirrors.is_empty() {
        return Err("Список зеркал RuTor пуст".to_string());
    }
    let raw_unquoted = query.trim().trim_matches('"').trim_matches('«').trim_matches('»').trim();
    let cleaned = if opts.match_mode == "exact" {
        raw_unquoted.to_string()
    } else {
        clean_tracker_query(raw_unquoted)
    };
    let q = if cleaned.is_empty() {
        raw_unquoted
    } else {
        cleaned.as_str()
    };
    let encoded_q = percent_encode_basic(q);
    let cat = opts.rutor_category_code();
    let mode = opts.rutor_mode_code();
    let sort = opts.rutor_sort_code();
    let mut last_err = "Зеркала RuTor недоступны".to_string();

    for base in mirrors {
        let url = format!("{base}/search/0/{cat}/{mode}/{sort}/{encoded_q}");
        match fetch_rutor_page(client, tor_proxy, &base, &url).await {
            Ok(items) => {
                remember_mirror(&base);
                return Ok((items, base));
            }
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

pub fn parse_rutor_html(html: &str, base_url: &str) -> Vec<Value> {
    let mut results = Vec::new();
    let now = Utc::now().timestamp();
    let base = base_url.trim_end_matches('/');

    for row in split_html_blocks(html, "<tr", "</tr>") {
        if !row.contains("magnet:?xt=") {
            continue;
        }
        let Some(magnet) = extract_href_containing(row, "magnet:?xt=") else {
            continue;
        };
        let magnet = decode_basic_entities(&magnet);
        let infohash = extract_infohash_from_magnet(&magnet).unwrap_or_default();

        let topic_rel = extract_href_containing(row, "/torrent/").unwrap_or_default();
        let topic_url = if topic_rel.starts_with("http://") || topic_rel.starts_with("https://") {
            topic_rel
        } else if topic_rel.starts_with('/') {
            format!("{base}{topic_rel}")
        } else {
            String::new()
        };

        let tds = split_html_blocks(row, "<td", "</td>");
        if tds.len() < 4 {
            continue;
        }
        let date_label = strip_html_tags(tds[0]).trim().to_string();
        let title = extract_rutor_title(tds[1]).unwrap_or_else(|| strip_html_tags(tds[1]));
        if title.trim().is_empty() {
            continue;
        }

        let size_td = if tds.len() >= 5 { tds[3] } else { tds[2] };
        let peers_td = tds[tds.len() - 1];
        let size_bytes = parse_human_size(&strip_html_tags(size_td));
        let (seeds, leechers) = parse_rutor_peers(peers_td);
        let date_ts = parse_rutor_date_ts(&date_label)
            .unwrap_or_else(|| now.saturating_sub((results.len() as i64) * 60));

        let idx = results.len();
        results.push(rutor_row_to_media_row(
            &title,
            &magnet,
            &infohash,
            &topic_url,
            size_bytes,
            seeds,
            leechers,
            date_ts,
            idx,
        ));
        if results.len() >= 100 {
            break;
        }
    }
    results
}

fn extract_rutor_title(td: &str) -> Option<String> {
    let pos = td.find("/torrent/")?;
    let rest = &td[pos..];
    let gt = rest.find('>')? + 1;
    let body = &rest[gt..];
    let end = body.find("</a>")?;
    let clean = decode_basic_entities(&strip_html_tags(&body[..end]));
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

fn parse_rutor_peers(td: &str) -> (u32, u32) {
    let nums: Vec<u32> = strip_html_tags(td)
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u32>().ok())
        .collect();
    let seeds = nums.first().copied().unwrap_or(0);
    let leeches = nums.get(1).copied().unwrap_or(0);
    (seeds, leeches)
}

fn split_html_blocks<'a>(html: &'a str, open_tag: &str, close_tag: &str) -> Vec<&'a str> {
    let mut blocks = Vec::new();
    let mut cursor = 0usize;
    while let Some(rel_start) = html[cursor..].find(open_tag) {
        let start = cursor + rel_start;
        if let Some(rel_end) = html[start..].find(close_tag) {
            let end = start + rel_end + close_tag.len();
            blocks.push(&html[start..end]);
            cursor = end;
        } else {
            break;
        }
    }
    blocks
}

fn extract_href_containing(fragment: &str, needle: &str) -> Option<String> {
    let pos = fragment.find(needle)?;
    let before = &fragment[..pos];
    let quote_pos = before.rfind(['"', '\''])?;
    let quote_ch = fragment.as_bytes()[quote_pos] as char;
    let val_start = quote_pos + 1;
    let rest = &fragment[val_start..];
    let val_end = rest.find(quote_ch)?;
    Some(rest[..val_end].to_string())
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_basic_entities(out.split_whitespace().collect::<Vec<_>>().join(" ").trim())
}

fn decode_basic_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn parse_rutor_date_ts(label: &str) -> Option<i64> {
    let cleaned = label.replace('\u{a0}', " ");
    let parts: Vec<&str> = cleaned.split_whitespace().collect();
    if parts.len() < 3 {
        return None;
    }
    let day: u32 = parts[0].parse().ok()?;
    let m_low = parts[1].to_lowercase();
    let month: u32 = if m_low.starts_with("янв") || m_low.starts_with("jan") {
        1
    } else if m_low.starts_with("фев") || m_low.starts_with("feb") {
        2
    } else if m_low.starts_with("мар") || m_low.starts_with("mar") {
        3
    } else if m_low.starts_with("апр") || m_low.starts_with("apr") {
        4
    } else if m_low.starts_with("май") || m_low.starts_with("мая") || m_low.starts_with("may") {
        5
    } else if m_low.starts_with("июн") || m_low.starts_with("jun") {
        6
    } else if m_low.starts_with("июл") || m_low.starts_with("jul") {
        7
    } else if m_low.starts_with("авг") || m_low.starts_with("aug") {
        8
    } else if m_low.starts_with("сен") || m_low.starts_with("sep") {
        9
    } else if m_low.starts_with("окт") || m_low.starts_with("oct") {
        10
    } else if m_low.starts_with("ноя") || m_low.starts_with("nov") {
        11
    } else if m_low.starts_with("дек") || m_low.starts_with("dec") {
        12
    } else {
        return None;
    };
    let raw_year: i32 = parts[2].parse().ok()?;
    let year = if raw_year < 100 { 2000 + raw_year } else { raw_year };
    let dt = chrono::NaiveDate::from_ymd_opt(year, month, day)?.and_hms_opt(12, 0, 0)?;
    Some(dt.and_utc().timestamp())
}
