use chrono::Utc;
use encoding_rs::WINDOWS_1251;
use reqwest::header::{HeaderMap, HeaderValue, COOKIE, USER_AGENT};
use reqwest::{Client, Proxy};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use torrserver_core::{
    extract_infohash_from_magnet, is_onion_url, parse_human_size, parse_mirror_list,
    parse_quality_tags, SearchProvider, SearchResult, DEFAULT_RUTRACKER_MIRRORS,
};

use crate::search::rutor::{
    decode_basic_entities, extract_href_containing, split_html_blocks, strip_html_tags,
};

static LAST_OK_RUTRACKER_MIRROR: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn prioritize_rutracker_mirror(mut mirrors: Vec<String>) -> Vec<String> {
    if let Some(Ok(guard)) = LAST_OK_RUTRACKER_MIRROR.get().map(|m| m.lock()) {
        if let Some(ref ok) = *guard {
            if let Some(pos) = mirrors.iter().position(|m| m.eq_ignore_ascii_case(ok)) {
                let winner = mirrors.remove(pos);
                mirrors.insert(0, winner);
            }
        }
    }
    mirrors
}

fn remember_rutracker_mirror(base: &str) {
    let lock = LAST_OK_RUTRACKER_MIRROR.get_or_init(|| Mutex::new(None));
    if let Ok(mut g) = lock.lock() {
        *g = Some(base.to_string());
    }
}

fn build_rutracker_client(
    proxy_url: &str,
    cookie_header: &str,
    is_onion: bool,
) -> Result<Client, String> {
    let mut headers = HeaderMap::new();
    headers.insert(
        USER_AGENT,
        HeaderValue::from_static(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/130.0.0.0 Safari/537.36",
        ),
    );
    let clean_cookie = cookie_header.trim();
    if !clean_cookie.is_empty() {
        let val = HeaderValue::from_str(clean_cookie)
            .map_err(|_| "RuTracker Cookie header contains invalid characters".to_string())?;
        headers.insert(COOKIE, val);
    }

    let raw_proxy = proxy_url.trim();
    let has_proxy = !raw_proxy.is_empty();
    let (connect_secs, total_secs) = if is_onion {
        (14, 22)
    } else if has_proxy {
        (5, 8)
    } else {
        (3, 5)
    };
    let mut builder = Client::builder()
        .default_headers(headers)
        .connect_timeout(Duration::from_secs(connect_secs))
        .timeout(Duration::from_secs(total_secs));

    if has_proxy {
        let normalized_proxy = if raw_proxy.starts_with("socks5://") {
            raw_proxy.replacen("socks5://", "socks5h://", 1)
        } else {
            raw_proxy.to_string()
        };
        let p = Proxy::all(&normalized_proxy)
            .map_err(|e| format!("Invalid RuTracker proxy URL: {e}"))?;
        builder = builder.proxy(p);
    }

    builder
        .build()
        .map_err(|e| format!("RuTracker HTTP client error: {e}"))
}

/// Encodes a search string into Windows-1251 percent-encoded query format expected by RuTracker.
pub fn encode_cp1251_query(query: &str) -> String {
    let (bytes, _, _) = WINDOWS_1251.encode(query.trim());
    let mut out = String::with_capacity(bytes.len() * 3);
    for &b in bytes.as_ref() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn decode_cp1251_bytes(bytes: &[u8]) -> String {
    let (cow, _, _) = WINDOWS_1251.decode(bytes);
    cow.into_owned()
}

pub async fn search_rutracker(
    base_url: &str,
    proxy_url: &str,
    cookie_header: &str,
    query: &str,
) -> Result<Vec<SearchResult>, String> {
    search_rutracker_in_forums_with_tor(base_url, proxy_url, None, cookie_header, query, &[]).await
}

pub async fn search_rutracker_in_forums(
    base_url: &str,
    proxy_url: &str,
    cookie_header: &str,
    query: &str,
    forum_ids: &[u32],
) -> Result<Vec<SearchResult>, String> {
    search_rutracker_in_forums_with_tor(
        base_url,
        proxy_url,
        None,
        cookie_header,
        query,
        forum_ids,
    )
    .await
}

pub async fn search_rutracker_in_forums_with_tor(
    base_url: &str,
    proxy_url: &str,
    tor_socks5h: Option<&str>,
    cookie_header: &str,
    query: &str,
    forum_ids: &[u32],
) -> Result<Vec<SearchResult>, String> {
    let mirrors = prioritize_rutracker_mirror(parse_mirror_list(base_url, DEFAULT_RUTRACKER_MIRRORS));
    if mirrors.is_empty() {
        return Err("RuTracker URL is empty".to_string());
    }
    let forum_param = if forum_ids.is_empty() {
        String::new()
    } else {
        let joined: Vec<String> = forum_ids.iter().map(|id| id.to_string()).collect();
        format!("&f={}", joined.join(","))
    };
    let encoded_q = encode_cp1251_query(query);
    let mut last_err = "RuTracker mirror unreachable".to_string();

    for base in mirrors {
        let onion = is_onion_url(&base);
        let mirror_proxy = if onion {
            match tor_socks5h.map(str::trim).filter(|s| !s.is_empty()) {
                Some(tp) => tp,
                None => {
                    last_err =
                        "Для .onion зеркала RuTracker требуется встроенный Tor.".to_string();
                    continue;
                }
            }
        } else {
            proxy_url
        };
        let client = match build_rutracker_client(mirror_proxy, cookie_header, onion) {
            Ok(c) => c,
            Err(e) => {
                last_err = e;
                continue;
            }
        };
        let url = format!("{base}/forum/tracker.php?nm={encoded_q}{forum_param}&o=10&s=2");
        let resp = match client.get(&url).send().await {
            Ok(r) => r,
            Err(e) => {
                last_err = format!("RuTracker network/proxy error ({base}): {e}");
                continue;
            }
        };
        let status = resp.status();
        let bytes = match resp.bytes().await {
            Ok(b) => b,
            Err(e) => {
                last_err = format!("RuTracker body error: {e}");
                continue;
            }
        };
        let html = decode_cp1251_bytes(&bytes);

        if status.as_u16() == 403
            || html.contains("cf-browser-verification")
            || html.contains("Just a moment...")
        {
            last_err = "RuTracker Cloudflare check detected — open RuTracker WebView2 to pass verification.".to_string();
            continue;
        }
        if html.contains("login.php") && html.contains("login_username") && !html.contains("tor-tbl")
        {
            last_err = "RuTracker requires login — open RuTracker WebView2 to sign in and sync cookies.".to_string();
            continue;
        }
        if !status.is_success() {
            last_err = format!("RuTracker HTTP {}", status.as_u16());
            continue;
        }

        let items = parse_rutracker_html(&html, &base);
        remember_rutracker_mirror(&base);
        return Ok(items);
    }

    Err(last_err)
}

/// Fetches a RuTracker topic page and extracts its `magnet:?xt=urn:btih:...` URI.
pub async fn fetch_rutracker_topic_magnet(
    proxy_url: &str,
    cookie_header: &str,
    topic_url: &str,
) -> Result<String, String> {
    let url = topic_url.trim();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("Invalid RuTracker topic URL".to_string());
    }
    let onion = is_onion_url(url);
    let client = build_rutracker_client(proxy_url, cookie_header, onion)?;
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("RuTracker topic fetch error: {e}"))?;
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("RuTracker topic read error: {e}"))?;
    let html = decode_cp1251_bytes(&bytes);

    if let Some(magnet) = extract_href_containing(&html, "magnet:?xt=") {
        return Ok(decode_basic_entities(&magnet));
    }
    Err("Magnet link not found on RuTracker topic page (login via WebView2 may be required).".to_string())
}

pub fn parse_rutracker_html(html: &str, base_url: &str) -> Vec<SearchResult> {
    let mut results = Vec::new();
    let now = Utc::now().timestamp();
    let base = base_url.trim_end_matches('/');

    for row in split_html_blocks(html, "<tr", "</tr>") {
        if !row.contains("viewtopic.php?t=") {
            continue;
        }
        let Some(topic_rel) = extract_href_containing(row, "viewtopic.php?t=") else {
            continue;
        };
        let topic_url = if topic_rel.starts_with("http://") || topic_rel.starts_with("https://") {
            decode_basic_entities(&topic_rel)
        } else if topic_rel.starts_with('/') {
            format!("{base}{}", decode_basic_entities(&topic_rel))
        } else {
            format!("{base}/forum/{}", decode_basic_entities(&topic_rel))
        };

        let title = extract_anchor_text_for_href(row, "viewtopic.php?t=").unwrap_or_default();
        if title.trim().is_empty() {
            continue;
        }

        let magnet = extract_href_containing(row, "magnet:?xt=")
            .map(|m| decode_basic_entities(&m))
            .unwrap_or_default();
        let infohash = extract_infohash_from_magnet(&magnet).unwrap_or_default();

        let tds = split_html_blocks(row, "<td", "</td>");
        let size_bytes = tds
            .iter()
            .find_map(|td| {
                if td.contains("tor-size") || td.contains("GB") || td.contains("MB") || td.contains("ГБ") {
                    let s = parse_human_size(&strip_html_tags(td));
                    if s > 0 { Some(s) } else { None }
                } else {
                    None
                }
            })
            .unwrap_or(0);

        let seeds = extract_class_number(row, "seedmed").unwrap_or(0);
        let leeches = extract_class_number(row, "leechmed").unwrap_or(0);
        let tags = parse_quality_tags(&title);

        let id = if !infohash.is_empty() {
            format!("rutracker:{infohash}")
        } else {
            format!("rutracker:{}", topic_url)
        };

        results.push(SearchResult {
            id,
            infohash,
            title,
            magnet,
            topic_url,
            provider: SearchProvider::RuTracker,
            size_bytes,
            seeds,
            leeches,
            published_at: now.saturating_sub((results.len() as i64) * 60),
            published_label: "RuTracker".to_string(),
            quality_tags: tags,
            poster_url: String::new(),
            kp_id: None,
            imdb_id: String::new(),
            rating_kp: None,
            rating_imdb: None,
        });
        if results.len() >= 100 {
            break;
        }
    }
    results
}

fn extract_anchor_text_for_href(row: &str, needle: &str) -> Option<String> {
    let pos = row.find(needle)?;
    let rest = &row[pos..];
    let gt = rest.find('>')? + 1;
    let body = &rest[gt..];
    let end = body.find("</a>")?;
    let text = strip_html_tags(&body[..end]);
    if text.is_empty() { None } else { Some(text) }
}

fn extract_class_number(row: &str, class_marker: &str) -> Option<u32> {
    let pos = row.find(class_marker)?;
    let rest = &row[pos..];
    let gt = rest.find('>')? + 1;
    let tail = &rest[gt..rest.len().min(gt + 64)];
    let digits: String = tail
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u32>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_windows_1251_rutracker_rows() {
        let enc = encode_cp1251_query("Дюна 2024");
        assert!(enc.contains("%C4%FE%ED%E0+2024"));

        let html = r#"
        <table id="tor-tbl">
          <tr>
            <td><a href="viewtopic.php?t=6543210">Интерстеллар / Interstellar (2014) 2160p HDR</a></td>
            <td class="tor-size">24.6 GB</td>
            <td><b class="seedmed">312</b></td>
            <td class="leechmed">18</td>
          </tr>
        </table>"#;
        let (cp_bytes, _, _) = WINDOWS_1251.encode(html);
        let decoded = decode_cp1251_bytes(&cp_bytes);
        let parsed = parse_rutracker_html(&decoded, "https://rutracker.org");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].seeds, 312);
        assert_eq!(parsed[0].leeches, 18);
        assert_eq!(parsed[0].topic_url, "https://rutracker.org/forum/viewtopic.php?t=6543210");
    }
}
