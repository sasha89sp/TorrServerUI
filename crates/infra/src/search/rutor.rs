use chrono::Utc;
use reqwest::Client;
use std::sync::{Mutex, OnceLock};
use torrserver_core::{
    extract_infohash_from_magnet, is_onion_url, parse_human_size, parse_mirror_list,
    parse_quality_tags, percent_encode_basic, SearchProvider, SearchResult, DEFAULT_RUTOR_MIRRORS,
};

static LAST_OK_RUTOR_MIRROR: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn prioritize_rutor_mirror(mut mirrors: Vec<String>) -> Vec<String> {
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

fn remember_rutor_mirror(base: &str) {
    let lock = LAST_OK_RUTOR_MIRROR.get_or_init(|| Mutex::new(None));
    if let Ok(mut g) = lock.lock() {
        *g = Some(base.to_string());
    }
}

pub async fn search_rutor(
    client: &Client,
    base_url: &str,
    query: &str,
) -> Result<Vec<SearchResult>, String> {
    search_rutor_in_category_with_tor(client, base_url, query, 0, None).await
}

pub async fn search_rutor_in_category(
    client: &Client,
    base_url: &str,
    query: &str,
    category_id: u32,
) -> Result<Vec<SearchResult>, String> {
    search_rutor_in_category_with_tor(client, base_url, query, category_id, None).await
}

pub async fn search_rutor_in_category_with_tor(
    client: &Client,
    base_url: &str,
    query: &str,
    category_id: u32,
    tor_socks5h: Option<&str>,
) -> Result<Vec<SearchResult>, String> {
    let mirrors = prioritize_rutor_mirror(parse_mirror_list(base_url, DEFAULT_RUTOR_MIRRORS));
    if mirrors.is_empty() {
        return Err("RuTor URL is empty".to_string());
    }
    let cleaned = super::smart::clean_tracker_query(query);
    let q = if cleaned.is_empty() {
        query.trim()
    } else {
        cleaned.as_str()
    };
    let encoded_q = percent_encode_basic(q);
    let mut last_err = "RuTor mirror unreachable".to_string();

    for base in mirrors {
        let url = format!("{base}/search/0/{category_id}/100/2/{encoded_q}");
        let res = if is_onion_url(&base) {
            let Some(tor_url) = tor_socks5h.map(str::trim).filter(|s| !s.is_empty()) else {
                last_err = "Для .onion зеркала RuTor требуется встроенный Tor.".to_string();
                continue;
            };
            match crate::vpn_proxy::build_search_http_client(Some(tor_url), 12, 20) {
                Ok(tor_client) => fetch_and_parse_rutor(&tor_client, &base, &url).await,
                Err(e) => Err(e),
            }
        } else {
            fetch_and_parse_rutor(client, &base, &url).await
        };
        match res {
            Ok(items) => {
                remember_rutor_mirror(&base);
                return Ok(items);
            }
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

pub async fn fetch_rutor_top24(client: &Client, base_url: &str) -> Result<Vec<SearchResult>, String> {
    fetch_rutor_top24_with_tor(client, base_url, None).await
}

pub async fn fetch_rutor_top24_with_tor(
    client: &Client,
    base_url: &str,
    tor_socks5h: Option<&str>,
) -> Result<Vec<SearchResult>, String> {
    let mirrors = prioritize_rutor_mirror(parse_mirror_list(base_url, DEFAULT_RUTOR_MIRRORS));
    if mirrors.is_empty() {
        return Err("RuTor URL is empty".to_string());
    }
    let mut last_err = "RuTor mirror unreachable".to_string();
    for base in mirrors {
        let url = format!("{base}/top");
        let res = if is_onion_url(&base) {
            let Some(tor_url) = tor_socks5h.map(str::trim).filter(|s| !s.is_empty()) else {
                last_err = "Для .onion зеркала RuTor требуется встроенный Tor.".to_string();
                continue;
            };
            match crate::vpn_proxy::build_search_http_client(Some(tor_url), 12, 20) {
                Ok(tor_client) => fetch_and_parse_rutor(&tor_client, &base, &url).await,
                Err(e) => Err(e),
            }
        } else {
            fetch_and_parse_rutor(client, &base, &url).await
        };
        match res {
            Ok(items) => {
                remember_rutor_mirror(&base);
                return Ok(items);
            }
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

pub(crate) async fn fetch_and_parse_rutor(
    client: &Client,
    base: &str,
    url: &str,
) -> Result<Vec<SearchResult>, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("RuTor network error: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("RuTor HTTP {}", resp.status().as_u16()));
    }
    let html = resp
        .text()
        .await
        .map_err(|e| format!("RuTor read error: {e}"))?;
    Ok(parse_rutor_html(&html, base))
}

pub fn parse_rutor_html(html: &str, base_url: &str) -> Vec<SearchResult> {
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
        let (seeds, leeches) = parse_rutor_peers(peers_td);
        let tags = parse_quality_tags(&title);

        let id = if !infohash.is_empty() {
            format!("rutor:{infohash}")
        } else {
            format!("rutor:{}", results.len())
        };

        results.push(SearchResult {
            id,
            infohash,
            title,
            magnet,
            topic_url,
            provider: SearchProvider::RuTor,
            size_bytes,
            seeds,
            leeches,
            published_at: parse_rutor_date_ts(&date_label)
                .unwrap_or_else(|| now.saturating_sub((results.len() as i64) * 60)),
            published_label: date_label,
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

pub(crate) fn split_html_blocks<'a>(html: &'a str, open_tag: &str, close_tag: &str) -> Vec<&'a str> {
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

pub(crate) fn extract_href_containing(fragment: &str, needle: &str) -> Option<String> {
    let pos = fragment.find(needle)?;
    let before = &fragment[..pos];
    let quote_pos = before.rfind(['"', '\''])?;
    let quote_ch = fragment.as_bytes()[quote_pos] as char;
    let val_start = quote_pos + 1;
    let rest = &fragment[val_start..];
    let val_end = rest.find(quote_ch)?;
    Some(rest[..val_end].to_string())
}

pub(crate) fn strip_html_tags(input: &str) -> String {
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

pub(crate) fn decode_basic_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

pub(crate) fn parse_rutor_date_ts(label: &str) -> Option<i64> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rutor_table_row() {
        let html = r#"
        <table>
          <tr class="gai">
            <td>28 Ноя 26</td>
            <td>
              <a class="downgif" href="/download/123"></a>
              <a href="magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&amp;dn=Dune"></a>
              <a href="/torrent/987654/djuna-2024-2160p">Дюна: Часть вторая (2024) 2160p HDR HEVC</a>
            </td>
            <td align="right">14.5&nbsp;GB</td>
            <td align="center"><span class="green">420</span>&nbsp;<span class="red">35</span></td>
          </tr>
        </table>"#;
        let items = parse_rutor_html(html, "https://rutor.info");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].infohash, "0123456789abcdef0123456789abcdef01234567");
        assert_eq!(items[0].seeds, 420);
        assert_eq!(items[0].leeches, 35);
        assert!(items[0].size_bytes > 14 * 1024 * 1024 * 1024);
        assert_eq!(items[0].topic_url, "https://rutor.info/torrent/987654/djuna-2024-2160p");
        assert!(parse_rutor_date_ts("28 Ноя 26").is_some());
    }
}
