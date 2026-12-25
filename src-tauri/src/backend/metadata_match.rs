//! Title variant splitting, strict candidate matching, poster filtering,
//! and direct RuTor topic-page rating/ID extraction (keyless).

use std::time::Duration;

use reqwest::Client;
use torrserver_core::split_media_title_variants;

pub const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
pub const WIKIDATA_UA: &str = "AsrX/1.5.24 (https://github.com/sasha89sp/TorrServerUI; media metadata)";

#[derive(Debug, Clone, Default)]
pub struct RutorTopicMeta {
    pub kp_id: Option<u64>,
    pub imdb_id: Option<String>,
    pub kp_rating: Option<f64>,
    pub imdb_rating: Option<f64>,
    pub poster_url: Option<String>,
    pub diag: Option<String>,
}

const NOISE_TAIL_WORDS: &[&str] = &[
    "proxies", "proxy", "sdr", "hdr", "hdr10", "hdr10+", "dv", "hevc", "avc", "x264", "x265",
    "h264", "h265", "av1", "vp9", "1080p", "2160p", "720p", "480p", "4k", "uhd", "web-dl",
    "webdl", "webrip", "bdrip", "bdremux", "remux", "bluray", "hdtv", "hdrip", "dvdrip", "camrip",
    "mvo", "dvo", "vo", "dub", "sub", "subs", "rus", "eng", "ukr", "line", "clean", "openmatte",
    "imax", "extended", "unrated", "remastered", "director", "directors", "theatrical",
];

fn round_one(val: f64) -> f64 {
    (val * 10.0).round() / 10.0
}

fn strip_noise_tail(input: &str) -> String {
    let mut words: Vec<&str> = input.split_whitespace().collect();
    while let Some(last) = words.last() {
        let low = last
            .trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '+')
            .to_lowercase();
        if low.is_empty() || NOISE_TAIL_WORDS.contains(&low.as_str()) {
            words.pop();
        } else {
            break;
        }
    }
    words.join(" ").trim().to_string()
}

/// Splits dual-language torrent names (`RU / EN`) into clean query variants
/// with Latin original first, Cyrillic second, and strips leaked release tags.
pub fn extract_clean_variants(raw_title: &str) -> (Vec<String>, Option<u16>) {
    let (raw_vars, year) = split_media_title_variants(raw_title.trim());
    let mut out: Vec<String> = Vec::new();
    for v in raw_vars {
        let cleaned = strip_noise_tail(&v);
        if cleaned.chars().count() < 2 {
            continue;
        }
        if !out.iter().any(|x| x.eq_ignore_ascii_case(&cleaned)) {
            out.push(cleaned);
        }
    }
    (out, year)
}

pub fn has_cyrillic(s: &str) -> bool {
    s.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
}

pub fn has_latin_word(s: &str) -> bool {
    s.split_whitespace()
        .any(|w| w.chars().filter(|c| c.is_ascii_alphabetic()).count() >= 3)
}

fn normalize_for_match(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ё' => 'е',
            'Ё' => 'е',
            _ if c.is_alphanumeric() => c.to_lowercase().next().unwrap_or(c),
            _ => ' ',
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Returns a `0..=100` title similarity score between query and candidate.
pub fn title_match_score(query: &str, candidate: &str) -> i32 {
    let q = normalize_for_match(query);
    let c = normalize_for_match(candidate);
    if q.is_empty() || c.is_empty() {
        return 0;
    }
    if q == c {
        return 100;
    }
    let qt: Vec<&str> = q.split(' ').filter(|w| w.chars().count() >= 2).collect();
    let ct: Vec<&str> = c.split(' ').filter(|w| w.chars().count() >= 2).collect();
    if qt.is_empty() || ct.is_empty() {
        return if c.contains(&q) || q.contains(&c) { 60 } else { 0 };
    }
    let overlap = qt.iter().filter(|w| ct.contains(w)).count();
    let q_cov = (overlap as f64) / (qt.len() as f64);
    let c_cov = (overlap as f64) / (ct.len() as f64);
    if overlap == qt.len() && overlap == ct.len() {
        return 98;
    }
    if q_cov >= 0.99 && ct.len() <= qt.len() + 2 {
        return 82;
    }
    if c_cov >= 0.99 && qt.len() <= ct.len() + 2 {
        return 78;
    }
    let jaccard = (overlap as f64) / ((qt.len() + ct.len() - overlap).max(1) as f64);
    ((jaccard * 80.0) + (q_cov * 20.0)).round() as i32
}

/// Strict year comparison (`±1` year tolerance when both years are known).
pub fn year_matches(cand_year: Option<u16>, year_hint: Option<u16>, max_diff: u16) -> bool {
    match (cand_year, year_hint) {
        (Some(cy), Some(yh)) if yh > 1900 && cy > 1900 => cy.abs_diff(yh) <= max_diff,
        _ => true,
    }
}

/// Rejects known placeholder posters and IMDb static branding/logo cards.
pub fn is_bogus_poster_url(url: &str) -> bool {
    let low = url.trim().to_ascii_lowercase();
    if !low.starts_with("http://") && !low.starts_with("https://") {
        return true;
    }
    const BAD_SUBSTRS: &[&str] = &[
        "imdb_logo",
        "nopicture",
        "no-poster",
        "noposter",
        "no_poster",
        "imdb-share",
        "default-image",
        "default_avatar",
        "placeholder",
        "/images/g/01/imdb/",
        "/images/g/01/m/",
        "rating.kinopoisk.ru",
        "rutor.info/s/",
        "rutor.is/s/",
        "fastpic.org/thumb",
    ];
    BAD_SUBSTRS.iter().any(|b| low.contains(b))
}

fn parse_first_digits_after(hay: &str, marker: &str, max_len: usize) -> Option<String> {
    let pos = hay.find(marker)?;
    let rest = &hay[pos + marker.len()..];
    let digits: String = rest.chars().take(max_len).take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() { None } else { Some(digits) }
}

fn parse_rating_near(html: &str, label_variants: &[&str]) -> Option<f64> {
    let low = html.to_lowercase();
    for label in label_variants {
        let mut offset = 0usize;
        while let Some(rel) = low[offset..].find(label) {
            let start = offset + rel + label.len();
            let slice: String = low[start..].chars().take(80).collect();
            let mut buf = String::new();
            let mut seen_dot = false;
            for ch in slice.chars() {
                if ch.is_ascii_digit() {
                    buf.push(ch);
                    if seen_dot && buf.len() >= 3 {
                        break;
                    }
                } else if (ch == '.' || ch == ',') && !buf.is_empty() && !seen_dot {
                    buf.push('.');
                    seen_dot = true;
                } else if !buf.is_empty() {
                    if let Ok(v) = buf.parse::<f64>() {
                        if (1.0..=10.0).contains(&v) {
                            return Some(round_one(v));
                        }
                    }
                    buf.clear();
                    seen_dot = false;
                }
            }
            if let Ok(v) = buf.parse::<f64>() {
                if (1.0..=10.0).contains(&v) {
                    return Some(round_one(v));
                }
            }
            offset = start;
            if offset >= low.len() {
                break;
            }
        }
    }
    None
}

fn parse_rutor_html_meta(html: &str) -> RutorTopicMeta {
    let mut out = RutorTopicMeta::default();
    let low = html.to_lowercase();

    for marker in ["kinopoisk.ru/film/", "rating.kinopoisk.ru/"] {
        if let Some(d) = parse_first_digits_after(&low, marker, 12) {
            if let Ok(id) = d.parse::<u64>() {
                if id >= 100 {
                    out.kp_id = Some(id);
                    break;
                }
            }
        }
    }
    if let Some(d) = parse_first_digits_after(&low, "imdb.com/title/tt", 10) {
        if d.len() >= 6 {
            out.imdb_id = Some(format!("tt{d}"));
        }
    }
    out.kp_rating = parse_rating_near(html, &["кинопоиск", "kinopoisk"]);
    out.imdb_rating = parse_rating_near(html, &["imdb:", "imdb ", "imdb\u{00a0}", "imdb</b>", "imdb:</b>"]);

    if let Some(kp_id) = out.kp_id {
        out.poster_url = Some(format!("https://st.kp.yandex.net/images/film_big/{kp_id}.jpg"));
    }
    out
}

/// Fetches a RuTor topic page directly to recover exact `kp_id`, `imdb_id`, and ratings.
pub async fn fetch_rutor_topic_ratings(http: &Client, topic_url: &str) -> RutorTopicMeta {
    let mut urls = vec![topic_url.to_string()];
    if topic_url.contains("rutor.info") {
        urls.push(topic_url.replace("rutor.info", "rutor.is"));
    } else if topic_url.contains("rutor.is") {
        urls.push(topic_url.replace("rutor.is", "rutor.info"));
    }
    let mut last_err: Option<String> = None;
    for url in urls {
        let resp = match http
            .get(&url)
            .timeout(Duration::from_secs(7))
            .header("User-Agent", BROWSER_UA)
            .header("Accept", "text/html,application/xhtml+xml")
            .header("Accept-Language", "ru-RU,ru;q=0.9,en;q=0.8")
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                last_err = Some(format!("rutor:{e}"));
                continue;
            }
        };
        if !resp.status().is_success() {
            last_err = Some(format!("rutor:HTTP {}", resp.status()));
            continue;
        }
        let Ok(html) = resp.text().await else {
            last_err = Some("rutor:body".to_string());
            continue;
        };
        let parsed = parse_rutor_html_meta(&html);
        if parsed.kp_id.is_some()
            || parsed.imdb_id.is_some()
            || parsed.kp_rating.is_some()
            || parsed.imdb_rating.is_some()
        {
            return parsed;
        }
        last_err = Some("rutor:no_ids".to_string());
    }
    RutorTopicMeta { diag: last_err, ..Default::default() }
}
