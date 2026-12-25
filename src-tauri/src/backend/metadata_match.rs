//! Title variant splitting, strict candidate matching, poster filtering,
//! and direct RuTor topic-page rating/ID extraction (open, keyless, proxy-aware).

use std::time::Duration;

use reqwest::Client;
use torrserver_core::split_media_title_variants;

pub const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
pub const WIKIDATA_UA: &str = "AsrX/1.5.31 (https://github.com/sasha89sp/TorrServerUI; media metadata)";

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

/// Strict year comparison (`±max_diff` year tolerance when both years are known).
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
        "imdb-share",
        "imdb_share",
        "social_share",
        "amazon-adsystem",
        "nopicture",
        "no-poster",
        "noposter",
        "no_poster",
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
    let mut off = 0usize;
    while let Some(rel) = hay[off..].find(marker) {
        let start = off + rel + marker.len();
        let digits: String = hay[start..].chars().take(max_len).take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            return Some(digits);
        }
        off = start;
        if off >= hay.len() {
            break;
        }
    }
    None
}

fn strip_html_block_tag(html: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let low = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut cursor = 0usize;
    while let Some(rel) = low[cursor..].find(&open) {
        let start = cursor + rel;
        out.push_str(&html[cursor..start]);
        if let Some(end_rel) = low[start..].find(&close) {
            cursor = start + end_rel + close.len();
            out.push(' ');
        } else {
            cursor = html.len();
            break;
        }
    }
    out.push_str(&html[cursor..]);
    out
}

/// Strips scripts, styles, and all HTML tags while decoding common entities to clean visible text.
pub fn strip_html_to_text(html: &str) -> String {
    let no_script = strip_html_block_tag(html, "script");
    let no_style = strip_html_block_tag(&no_script, "style");
    let mut out = String::with_capacity(no_style.len());
    let mut in_tag = false;
    for ch in no_style.chars() {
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
    out.replace("&nbsp;", " ")
        .replace("&#160;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&ndash;", "-")
        .replace("&mdash;", "-")
        .replace('\u{00a0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_rating_value(token: &str) -> Option<f64> {
    let norm = token.trim().replace(',', ".");
    let val = norm.parse::<f64>().ok()?;
    if (1.0..=10.0).contains(&val) { Some(round_one(val)) } else { None }
}

fn parse_rating_from_text_near(text: &str, labels: &[&str]) -> Option<f64> {
    let low = text.to_lowercase();
    for label in labels {
        let mut offset = 0usize;
        while let Some(rel) = low[offset..].find(label) {
            let start = offset + rel + label.len();
            let tail: String = low[start..].chars().take(120).collect();
            let bytes = tail.as_bytes();
            let mut i = 0usize;
            while i < bytes.len() {
                if bytes[i].is_ascii_digit() {
                    let prev = if i > 0 { bytes[i - 1] } else { b' ' };
                    if prev == b'/' {
                        // Skip denominator like "/10"
                        while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.' || bytes[i] == b',') {
                            i += 1;
                        }
                        continue;
                    }
                    let num_start = i;
                    let mut seen_sep = false;
                    while i < bytes.len() {
                        let b = bytes[i];
                        if b.is_ascii_digit() {
                            i += 1;
                        } else if (b == b'.' || b == b',') && !seen_sep && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
                            seen_sep = true;
                            i += 1;
                        } else {
                            break;
                        }
                    }
                    let token = &tail[num_start..i];
                    // Prefer decimal ratings like 7.4 or 7,45; allow integer only immediately after label/colon/space (<=10)
                    let after: String = tail[i..].chars().take(4).collect();
                    let bad_unit = after.starts_with("px")
                        || after.starts_with('%')
                        || after.starts_with("мб")
                        || after.starts_with("гб")
                        || after.starts_with("мин")
                        || after.starts_with("fps")
                        || after.starts_with("bit")
                        || after.starts_with('p');
                    if !bad_unit {
                        if let Some(val) = parse_rating_value(token) {
                            let is_dec = seen_sep;
                            let near_start = tail[..num_start]
                                .trim_matches(|c: char| !c.is_alphanumeric())
                                .chars()
                                .count()
                                <= 12;
                            if is_dec || (near_start && val < 10.0) {
                                return Some(val);
                            }
                        }
                    }
                } else {
                    i += 1;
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

fn parse_kp_img_alt_rating(html_low: &str) -> Option<f64> {
    let mut off = 0usize;
    while let Some(rel) = html_low[off..].find("rating.kinopoisk.ru/") {
        let start = off + rel;
        let tag_start = html_low[..start].rfind("<img").unwrap_or(start);
        let tag_end = html_low[start..].find('>').map(|e| start + e + 1).unwrap_or(html_low.len());
        let tag = &html_low[tag_start..tag_end];
        if let Some(alt_pos) = tag.find("alt=") {
            let rest = &tag[alt_pos + 4..];
            let q = rest.chars().next().unwrap_or('"');
            let body = if q == '"' || q == '\'' { &rest[1..] } else { rest };
            let end = body.find(|c: char| c == q || c == ' ').unwrap_or(body.len());
            if let Some(v) = parse_rating_value(&body[..end]) {
                return Some(v);
            }
        }
        off = tag_end;
    }
    None
}

fn parse_rutor_html_meta(html: &str) -> RutorTopicMeta {
    let mut out = RutorTopicMeta::default();
    let low = html.to_lowercase();

    for marker in [
        "kinopoisk.ru/film/",
        "kinopoisk.ru/series/",
        "kinopoisk.ru/level/1/film/",
        "rating.kinopoisk.ru/",
        "kp.ru/film/",
        "kp.ru/series/",
    ] {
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

    let clean_text = strip_html_to_text(html);
    out.kp_rating = parse_rating_from_text_near(
        &clean_text,
        &[
            "рейтинг кинопоиска",
            "рейтинг кинопоиск",
            "оценка кинопоиска",
            "кинопоиск",
            "kinopoisk",
            "кп:",
            "кп ",
        ],
    )
    .or_else(|| parse_kp_img_alt_rating(&low));

    out.imdb_rating = parse_rating_from_text_near(
        &clean_text,
        &["рейтинг imdb", "оценка imdb", "imdb:", "imdb ", "imdb"],
    );

    if let Some(kp_id) = out.kp_id {
        out.poster_url = Some(format!("https://st.kp.yandex.net/images/film_big/{kp_id}.jpg"));
    }
    out
}

fn build_rutor_mirrors(topic_url: &str) -> Vec<String> {
    let mut urls = vec![topic_url.to_string()];
    if topic_url.contains("rutor.info") {
        urls.push(topic_url.replace("rutor.info", "rutor.is"));
    } else if topic_url.contains("rutor.is") {
        urls.push(topic_url.replace("rutor.is", "rutor.info"));
    }
    urls
}

/// Fetches a RuTor topic page using mirror + active proxy fallback to recover `kp_id`, `imdb_id`, and ratings.
pub async fn fetch_rutor_topic_ratings(
    clients: &[(String, Client)],
    topic_url: &str,
) -> RutorTopicMeta {
    let urls = build_rutor_mirrors(topic_url);
    let mut notes: Vec<String> = Vec::new();
    for (label, client) in clients {
        for url in &urls {
            let host = if url.contains("rutor.is") { "is" } else { "info" };
            let resp = match client
                .get(url)
                .timeout(Duration::from_secs(7))
                .header("User-Agent", BROWSER_UA)
                .header("Accept", "text/html,application/xhtml+xml")
                .header("Accept-Language", "ru-RU,ru;q=0.9,en;q=0.8")
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    notes.push(format!("{label}/{host}:err({e})"));
                    continue;
                }
            };
            let code = resp.status().as_u16();
            if !resp.status().is_success() {
                notes.push(format!("{label}/{host}:HTTP {code}"));
                continue;
            }
            let html = match resp.text().await {
                Ok(t) => t,
                Err(e) => {
                    notes.push(format!("{label}/{host}:body({e})"));
                    continue;
                }
            };
            let len_kb = html.len() / 1024;
            let mut parsed = parse_rutor_html_meta(&html);
            let kp_s = parsed.kp_id.map(|v| v.to_string()).unwrap_or_else(|| "-".into());
            let tt_s = parsed.imdb_id.clone().unwrap_or_else(|| "-".into());
            let kpr_s = parsed.kp_rating.map(|v| format!("{v:.1}")).unwrap_or_else(|| "-".into());
            let imr_s = parsed.imdb_rating.map(|v| format!("{v:.1}")).unwrap_or_else(|| "-".into());
            parsed.diag = Some(format!(
                "rutor({label}/{host},{code},{len_kb}KB,kp={kp_s},tt={tt_s},r={kpr_s}/{imr_s})"
            ));
            if parsed.kp_id.is_some()
                || parsed.imdb_id.is_some()
                || parsed.kp_rating.is_some()
                || parsed.imdb_rating.is_some()
            {
                return parsed;
            }
            notes.push(format!("{label}/{host}:{code},{len_kb}KB,no_ids"));
        }
    }
    RutorTopicMeta {
        diag: Some(format!("rutor(fail:{})", notes.join("|"))),
        ..Default::default()
    }
}
