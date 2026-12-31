//! Direct RuTracker HTML search (`windows-1251` decoder with zero extra crates, Cookie support,
//! and automatic failover: Direct -> AWG SOCKS5h -> Tor SOCKS5h).

use std::time::Duration;

use chrono::Utc;
use reqwest::{Client, Proxy};
use serde_json::{json, Value};
use torrserver_core::{
    clean_media_title, parse_human_size, parse_mirror_list, percent_encode_basic,
    DEFAULT_RUTRACKER_MIRRORS,
};

/// Exact Windows-1251 table for `0x80..=0xFF` (Cyrillic + common punctuation).
const CP1251_HIGH: [char; 128] = [
    '\u{0402}', '\u{0403}', '\u{201A}', '\u{0453}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{20AC}', '\u{2030}', '\u{0409}', '\u{2039}', '\u{040A}', '\u{040C}', '\u{040B}', '\u{040F}',
    '\u{0452}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{FFFD}', '\u{2122}', '\u{0459}', '\u{203A}', '\u{045A}', '\u{045C}', '\u{045B}', '\u{045F}',
    '\u{00A0}', '\u{040E}', '\u{045E}', '\u{0408}', '\u{00A4}', '\u{0490}', '\u{00A6}', '\u{00A7}',
    '\u{0401}', '\u{00A9}', '\u{0404}', '\u{00AB}', '\u{00AC}', '\u{00AD}', '\u{00AE}', '\u{0407}',
    '\u{00B0}', '\u{00B1}', '\u{0406}', '\u{0456}', '\u{0491}', '\u{00B5}', '\u{00B6}', '\u{00B7}',
    '\u{0451}', '\u{2116}', '\u{0454}', '\u{00BB}', '\u{0458}', '\u{0405}', '\u{0455}', '\u{0457}',
    '\u{0410}', '\u{0411}', '\u{0412}', '\u{0413}', '\u{0414}', '\u{0415}', '\u{0416}', '\u{0417}',
    '\u{0418}', '\u{0419}', '\u{041A}', '\u{041B}', '\u{041C}', '\u{041D}', '\u{041E}', '\u{041F}',
    '\u{0420}', '\u{0421}', '\u{0422}', '\u{0423}', '\u{0424}', '\u{0425}', '\u{0426}', '\u{0427}',
    '\u{0428}', '\u{0429}', '\u{042A}', '\u{042B}', '\u{042C}', '\u{042D}', '\u{042E}', '\u{042F}',
    '\u{0430}', '\u{0431}', '\u{0432}', '\u{0433}', '\u{0434}', '\u{0435}', '\u{0436}', '\u{0437}',
    '\u{0438}', '\u{0439}', '\u{043A}', '\u{043B}', '\u{043C}', '\u{043D}', '\u{043E}', '\u{043F}',
    '\u{0440}', '\u{0441}', '\u{0442}', '\u{0443}', '\u{0444}', '\u{0445}', '\u{0446}', '\u{0447}',
    '\u{0448}', '\u{0449}', '\u{044A}', '\u{044B}', '\u{044C}', '\u{044D}', '\u{044E}', '\u{044F}',
];

pub fn decode_windows_1251(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b < 0x80 {
            out.push(b as char);
        } else {
            out.push(CP1251_HIGH[(b - 0x80) as usize]);
        }
    }
    out
}

fn strip_tags_compact(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#039;", "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract_attr(fragment: &str, attr: &str) -> Option<String> {
    let key = format!("{attr}=\"");
    let start = fragment.find(&key)? + key.len();
    let end = fragment[start..].find('"')? + start;
    Some(fragment[start..end].to_string())
}

fn parse_rutracker_html(html: &str, base_url: &str) -> Vec<Value> {
    let mut rows = Vec::new();
    for (idx, part) in html.split("class=\"t-title\"").skip(1).take(40).enumerate() {
        let Some(href) = extract_attr(part, "href") else {
            continue;
        };
        let Some(a_end) = part.find("</a>") else {
            continue;
        };
        let Some(a_open) = part[..a_end].rfind('>') else {
            continue;
        };
        let title_raw = strip_tags_compact(&part[a_open + 1..a_end]);
        if title_raw.is_empty() {
            continue;
        }
        let topic_id = href
            .split("t=")
            .nth(1)
            .and_then(|s| s.split('&').next())
            .unwrap_or("0");
        let topic_url = format!("{}/forum/{}", base_url.trim_end_matches('/'), href.trim_start_matches('/'));
        let (clean, year_opt) = clean_media_title(&title_raw);

        // Best-effort size / seeds extraction from same table row fragment (UTF-8 safe boundary)
        let mut row_end = part.len().min(1200);
        while row_end > 0 && !part.is_char_boundary(row_end) {
            row_end -= 1;
        }
        let row_slice = &part[..row_end];
        let seeds: u32 = row_slice
            .split("seedmed")
            .nth(1)
            .and_then(|s| s.find('>').map(|p| &s[p + 1..]))
            .and_then(|s| s.split('<').next())
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        let size_gb = row_slice
            .split("tor-size")
            .nth(1)
            .and_then(|s| s.find('>').map(|p| &s[p + 1..]))
            .and_then(|s| s.split('<').next())
            .map(|s| parse_human_size(&strip_tags_compact(s)) as f64 / 1_073_741_824.0)
            .unwrap_or(0.0);

        let poster_code: String = clean
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(2)
            .collect::<String>()
            .to_uppercase();

        rows.push(json!({
            "id": format!("rtk-{topic_id}-{idx}"),
            "title": if clean.is_empty() { title_raw.as_str() } else { clean.as_str() },
            "year": year_opt.unwrap_or(0),
            "type": if title_raw.to_lowercase().contains("сезон") || title_raw.to_lowercase().contains("s0") { "Сериал" } else { "Фильм" },
            "raw_name": title_raw,
            "studio": "RuTracker",
            "tracker": "RuTracker",
            "playlist": "Поиск",
            "quality": if title_raw.contains("2160p") || title_raw.contains("4K") { "2160p" } else if title_raw.contains("1080p") { "1080p" } else { "HD" },
            "hdr": if title_raw.contains("HDR") { "HDR10" } else { "SDR" },
            "kp": Value::Null,
            "imdb": Value::Null,
            "seeds": seeds,
            "leechers": 0,
            "peers": seeds,
            "size_gb": (size_gb * 100.0).round() / 100.0,
            "downloaded_gb": 0.0,
            "speed_dl_mb": 0.0,
            "speed_ul_mb": 0.0,
            "progress": 0,
            "ratio": 0.0,
            "eta": "—",
            "status": if seeds > 0 { "Найдено" } else { "Нет сидов" },
            "date_ts": Utc::now().timestamp_millis() - (idx as i64) * 1000,
            "in_lib": false,
            "watched": false,
            "resume": "—",
            "opens": 0,
            "poster_tint": "251, 191, 36",
            "poster_code": if poster_code.is_empty() { "RK".to_string() } else { poster_code },
            "infohash": format!("rtk-{topic_id}"),
            "note": "",
            "files": [],
            "description": format!("RuTracker ({topic_url})"),
        }));
    }
    rows
}

fn build_client(proxy_url: Option<&str>) -> Option<Client> {
    let mut b = Client::builder()
        .timeout(Duration::from_secs(9))
        .connect_timeout(Duration::from_secs(4))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AsrX/1.6.72");
    if let Some(px) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(p) = Proxy::all(px) {
            b = b.proxy(p);
        }
    }
    b.build().ok()
}

/// Searches RuTracker respecting module VPN mode (`auto` | `vpn` | `direct`).
pub async fn search_rutracker_direct(
    query: &str,
    mirrors_raw: &str,
    cookie: &str,
    vpn_proxy: Option<&str>,
    tor_proxy: Option<&str>,
    vpn_mode: &str,
) -> Result<Vec<Value>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let mirrors = parse_mirror_list(mirrors_raw, DEFAULT_RUTRACKER_MIRRORS);
    let mut proxies: Vec<Option<String>> = Vec::new();
    match vpn_mode.trim().to_ascii_lowercase().as_str() {
        "direct" => proxies.push(None),
        "vpn" => {
            if let Some(v) = vpn_proxy.map(str::trim).filter(|s| !s.is_empty()) {
                proxies.push(Some(v.to_string()));
            }
            if let Some(t) = tor_proxy.map(str::trim).filter(|s| !s.is_empty()) {
                proxies.push(Some(t.to_string()));
            }
            if proxies.is_empty() {
                return Err("RuTracker: режим VPN, но ни AWG, ни Tor не запущены".to_string());
            }
        }
        _ => {
            if let Some(v) = vpn_proxy.map(str::trim).filter(|s| !s.is_empty()) {
                proxies.push(Some(v.to_string()));
            }
            if let Some(t) = tor_proxy.map(str::trim).filter(|s| !s.is_empty()) {
                proxies.push(Some(t.to_string()));
            }
            proxies.push(None);
        }
    }

    let enc = percent_encode_basic(q);
    let mut last_err: Option<String> = None;
    let mut got_ok_page = false;
    for px in &proxies {
        let Some(cli) = build_client(px.as_deref()) else {
            continue;
        };
        let route_lbl = px.as_deref().unwrap_or("Прямое");
        for base in &mirrors {
            if base.contains(".onion") && px.is_none() {
                continue;
            }
            let url = format!("{}/forum/tracker.php?nm={enc}", base.trim_end_matches('/'));
            let mut req = cli.get(&url);
            if !cookie.trim().is_empty() {
                req = req.header("Cookie", cookie.trim());
            }
            match req.send().await {
                Ok(resp) if resp.status().is_success() => {
                    got_ok_page = true;
                    if let Ok(bytes) = resp.bytes().await {
                        let html = decode_windows_1251(&bytes);
                        let parsed = parse_rutracker_html(&html, base);
                        if !parsed.is_empty() {
                            return Ok(parsed);
                        }
                    }
                }
                Ok(resp) => {
                    last_err = Some(format!("RuTracker ({base}/{route_lbl}): HTTP {}", resp.status().as_u16()));
                }
                Err(e) => {
                    last_err = Some(format!("RuTracker ({base}/{route_lbl}): {e}"));
                }
            }
        }
    }
    if got_ok_page {
        return Ok(Vec::new());
    }
    Err(last_err.unwrap_or_else(|| "RuTracker: все зеркала недоступны".to_string()))
}
