//! Title variant splitting, strict candidate matching, poster filtering,
//! and direct RuTor topic-page rating/ID extraction (open, keyless, proxy-aware).

use std::time::Duration;

use reqwest::Client;
use torrserver_core::split_media_title_variants;
use torrserver_core::title_clean::extract_release_year;

pub const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
pub const WIKIDATA_UA: &str = "AsrX/1.7.27 (Tauri v2; open-metadata)";

#[derive(Debug, Clone, Default)]
pub struct RutorTopicMeta {
    pub kp_id: Option<u64>,
    pub imdb_id: Option<String>,
    pub kp_rating: Option<f64>,
    pub imdb_rating: Option<f64>,
    pub poster_url: Option<String>,
    pub description: Option<String>,
    pub diag: Option<String>,
}

const NOISE_TAIL_WORDS: &[&str] = &[
    "webdl", "web-dl", "web-dlrip", "web-dlrip-avc", "webdlrip", "web", "webrip", "web-rip",
    "webrip-avc", "webrip-hevc", "rip-hevc", "rip-x265", "rip-x264", "rip", "rip-avc",
    "bd", "bdrip", "brrip", "hdrip", "dvd", "dvdrip", "hdtv", "hdtvrip",
    "tvrip", "satrip", "sat", "camrip", "remux", "bluray", "hevc", "avc", "x264", "x265", "h264", "h265",
    "1080p", "2160p", "720p", "4k", "2k", "uhd", "hdr", "hdr10", "sdr", "dovi", "dolby", "vision",
    "sub", "rus", "eng", "dub", "db", "movie", "mkv", "avi", "mp4", "ac3", "aac", "dts", "ts", "p1", "p2",
    "hdrezka", "studio", "lostfilm", "new-team", "newteam", "dubbing", "videofilm", "jaskier",
    "coldfilm", "alexfilm", "tvshows", "rhs", "original", "2x", "3x", "4x", "5x", "6x",
    "лицензия", "дубляж", "озвучка", "многоголосый", "дб", "оригинал", "ру",
];

const EXTRA_TAIL_MEDIA_WORDS: &[&str] = &[
    "фильм", "фильмы", "сериал", "мини-сериал", "мультфильм", "кино", "movie",
];

pub fn round_one(val: f64) -> f64 {
    (val * 10.0).round() / 10.0
}

fn split_camel_case(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len() + 8);
    for (i, &c) in chars.iter().enumerate() {
        if i > 0 {
            let prev = chars[i - 1];
            let next = chars.get(i + 1).copied();
            let prev_lower = prev.is_lowercase() || prev.is_ascii_digit();
            let next_lower = next.map(|n| n.is_lowercase()).unwrap_or(false);
            let is_res_tag = prev.is_ascii_digit() && matches!(c, 'K' | 'k' | 'P' | 'p');
            if c.is_uppercase() && !is_res_tag && (prev_lower || (prev.is_uppercase() && next_lower)) {
                out.push(' ');
            } else if c.is_ascii_digit() && prev.is_alphabetic() && prev != 'S' && prev != 's' {
                out.push(' ');
            }
        }
        out.push(c);
    }
    out
}

fn looks_like_credit_paren(inner: &str, tail_after: &str) -> bool {
    let has_later_year = ["(20", "(19", "[20", "[19"]
        .iter()
        .any(|p| tail_after.contains(p));
    if !has_later_year {
        return false;
    }
    let words: Vec<&str> = inner
        .split(|c: char| c.is_whitespace() || c == ',' || c == '/')
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .collect();
    if words.len() < 2 || words.len() > 10 {
        return false;
    }
    // Strip director-credit parentheticals before `[YYYY]` / `(YYYY)` like `(Юрий Морозов, Алексей Мамедов)`
    // or `(Якуб Михальчук / Jakub Michalczuk)` where every token is a capitalized personal name.
    words.iter().all(|w| {
        let mut chars = w.chars();
        match chars.next() {
            Some(c) if c.is_uppercase() => chars.all(|ch| ch.is_alphabetic() || ch == '-'),
            _ => false,
        }
    })
}

fn strip_parenthetical_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if ch == '(' {
            if let Some(end_rel) = input[idx..].find(')') {
                let raw_inner = &input[idx + 1..idx + end_rel];
                let inner = raw_inner.to_lowercase();
                let tail_after = &input[idx + end_rel + 1..];
                let is_tag = ["фильм", "сериал", "мультфильм", "мини-сериал", "сезон", "202", "201", "199"]
                    .iter()
                    .any(|k| inner.contains(k));
                if is_tag || looks_like_credit_paren(raw_inner, tail_after) {
                    while let Some(&(nidx, _)) = chars.peek() {
                        if nidx <= idx + end_rel { chars.next(); } else { break; }
                    }
                    out.push(' ');
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_noise_tail(s: &str) -> String {
    let mut words: Vec<String> = s
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| ",;:()[]{}".contains(c)).to_string())
        .filter(|w| !w.is_empty())
        .collect();
    while let Some(last) = words.last() {
        let low = last.to_lowercase();
        let is_noise = NOISE_TAIL_WORDS.contains(&low.as_str());
        let is_media_tag = words.len() > 1 && EXTRA_TAIL_MEDIA_WORDS.contains(&low.as_str());
        if is_noise || is_media_tag {
            words.pop();
        } else {
            break;
        }
    }
    words.join(" ")
}

fn is_garbage_variant(s: &str) -> bool {
    let t = s.trim();
    if t.chars().filter(|c| c.is_alphabetic()).count() < 2 {
        return true;
    }
    let low = t.to_lowercase();
    let compact = low.replace(' ', "");
    if matches!(
        compact.as_str(),
        "4k" | "2k" | "8k" | "hd" | "uhd" | "hdr" | "sdr" | "дб" | "db" | "movie" | "film" | "original" | "sat" | "4x" | "ру"
    ) {
        return true;
    }
    low.split_whitespace().all(|w| {
        let cw = w.trim_matches(|c: char| !c.is_alphanumeric());
        cw.is_empty() || cw.chars().all(|c| c.is_ascii_digit()) || NOISE_TAIL_WORDS.contains(&cw)
    })
}

/// Strips video resolution markers like `1920x1080`, `1920×1080`, `2048x1080`, `1920p`
/// so they are never misparsed as a release year (e.g. `yearHint=1920`).
pub fn sanitize_release_year(raw_title: &str, year: Option<u16>) -> Option<u16> {
    let y = year?;
    if !(1900..=2035).contains(&y) {
        return None;
    }
    let low = raw_title.to_lowercase();
    let ys = y.to_string();
    let is_res = low.contains(&format!("{ys}x"))
        || low.contains(&format!("{ys}×"))
        || low.contains(&format!("{ys}х"))
        || low.contains(&format!("{ys}p"));
    if is_res {
        // Re-check if another standalone year exists after removing resolution tokens.
        let cleaned = low
            .replace(&format!("{ys}x1080"), " ")
            .replace(&format!("{ys}×1080"), " ")
            .replace(&format!("{ys}х1080"), " ")
            .replace(&format!("{ys}x"), " ")
            .replace(&format!("{ys}×"), " ")
            .replace(&format!("{ys}х"), " ")
            .replace(&format!("{ys}p"), " ");
        let retry = extract_release_year(&cleaned);
        if retry == Some(y) {
            return None;
        }
        return retry.filter(|&r| (1900..=2035).contains(&r));
    }
    Some(y)
}

/// Detects TV series releases from raw torrent titles or topic URLs even when table `type` is stale.
pub fn looks_like_series_title(raw_title: &str, topic_url: Option<&str>) -> bool {
    let low = raw_title.to_lowercase();
    if [
        "(сериал)", "мини-сериал", "мини сериал", " сериал", "[сериал", "все серии",
        "сезон", "season ", "s01e", "s02e", "s03e", "s04e", "s05e", "s06e", "s07e", "s08e", "s09e",
    ]
    .iter()
    .any(|k| low.contains(k))
    {
        return true;
    }
    // Match `[01x01-07 из 08]`, `[02x01-13 из 17]`, `01x05`, `1x02`, `S01E01`.
    let bytes = low.as_bytes();
    for i in 0..bytes.len() {
        if matches!(bytes[i], b'x') && i >= 1 && i + 2 < bytes.len() {
            let prev_digit = bytes[i - 1].is_ascii_digit();
            let next_digit = bytes[i + 1].is_ascii_digit();
            let prev_ok = i < 2 || bytes[i - 2].is_ascii_digit() || !bytes[i - 2].is_ascii_alphanumeric();
            if prev_digit && next_digit && prev_ok {
                let left_num: u32 = if i >= 2 && bytes[i - 2].is_ascii_digit() {
                    let s = std::str::from_utf8(&bytes[i - 2..i]).unwrap_or("99");
                    s.parse().unwrap_or(99)
                } else {
                    (bytes[i - 1] - b'0') as u32
                };
                if (1..=30).contains(&left_num) {
                    return true;
                }
            }
        }
    }
    if let Some(u) = topic_url {
        let ul = u.to_ascii_lowercase();
        if ul.contains("serial") || ul.contains("sezon") || ul.contains("season") {
            return true;
        }
    }
    false
}

pub fn extract_clean_variants(raw_title: &str) -> (Vec<String>, Option<u16>) {
    let year = crate::backend::metadata_parse::extract_preferred_release_year(raw_title)
        .or_else(|| sanitize_release_year(raw_title, extract_release_year(raw_title)));
    let no_group = crate::backend::metadata_parse::strip_release_group_tail(raw_title);
    let no_channel = crate::backend::metadata_translit::strip_tv_channel_prefix(&no_group);
    let pre = strip_parenthetical_tags(&split_camel_case(&no_channel));
    let (raw_variants, v_year) = split_media_title_variants(&pre);
    let mut out = Vec::new();
    for v in raw_variants {
        let stripped_v = crate::backend::metadata_translit::strip_tv_channel_prefix(&v);
        let cleaned = strip_noise_tail(&stripped_v);
        let candidate = if cleaned.len() >= 2 { cleaned } else { stripped_v };
        if !is_garbage_variant(&candidate) && !out.iter().any(|x: &String| x.eq_ignore_ascii_case(&candidate)) {
            out.push(candidate);
        }
    }
    for v in out.clone() {
        for part in crate::backend::metadata_translit::split_mixed_ru_en(&v) {
            let cleaned_p = strip_noise_tail(&part);
            if !is_garbage_variant(&cleaned_p) && !out.iter().any(|x: &String| x.eq_ignore_ascii_case(&cleaned_p)) {
                out.push(cleaned_p);
            }
        }
    }
    let safe_vy = sanitize_release_year(raw_title, v_year);
    (out, year.or(safe_vy))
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
        "imdb_logo", "imdb-share", "imdb_share", "social_share", "amazon-adsystem",
        "nopicture", "no-poster", "noposter", "no_poster", "default-image", "default_avatar",
        "placeholder", "/images/g/01/imdb/", "/images/g/01/m/", "rating.kinopoisk.ru",
        "rutor.info/s/", "rutor.is/s/", "fastpic.org/thumb",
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
    out.replace("&nbsp;", " ").replace("&#160;", " ").replace("&amp;", "&").replace("&quot;", "\"")
        .replace("&#039;", "'").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">")
        .replace("&ndash;", "-").replace("&mdash;", "-").replace('\u{00a0}', " ")
        .split_whitespace().collect::<Vec<_>>().join(" ")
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

fn extract_rutor_description(text: &str) -> Option<String> {
    let low = text.to_lowercase();
    const START_MARKERS: &[&str] = &[
        "описание:",
        "о фильме:",
        "о сериале:",
        "сюжет:",
        "аннотация:",
    ];
    const STOP_MARKERS: &[&str] = &[
        "качество:", "формат:", "видео:", "аудио:", "субтитры:", "перевод:",
        "продолжительность:", "размер:", "файл:", "скриншоты:", "рейтинг ",
        "рейтинг:", "imdb", "кинопоиск", "трейлер", "релиз от", "релиз-группа",
        "сэмпл", "комментарии", "в ролях:", "актеры:", "актёры:", "дополнительно:",
        "озвучивание:", "звук:", "параметры:", "технические данные", "информация о файле",
    ];
    for marker in START_MARKERS {
        let Some(pos) = low.find(marker) else { continue; };
        let after_idx = pos + marker.len();
        let skip_chars = low.get(..after_idx).map(|s| s.chars().count()).unwrap_or(0);
        let tail_chars: String = text.chars().skip(skip_chars).take(720).collect();
        let tail_low = tail_chars.to_lowercase();
        let mut cut = tail_chars.len();
        for stop in STOP_MARKERS {
            if let Some(spos) = tail_low.find(stop) {
                let stop_chars = tail_low.get(..spos).map(|s| s.chars().count()).unwrap_or(0);
                if stop_chars >= 24 {
                    if let Some((byte_idx, _)) = tail_chars.char_indices().nth(stop_chars) {
                        if byte_idx < cut {
                            cut = byte_idx;
                        }
                    }
                }
            }
        }
        let raw_slice = &tail_chars[..cut];
        let cleaned = raw_slice
            .trim_matches(|c: char| c.is_whitespace() || ":|-•—–".contains(c))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let char_len = cleaned.chars().count();
        if char_len >= 35 {
            let truncated: String = cleaned.chars().take(360).collect();
            return Some(truncated);
        }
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

    out.description = extract_rutor_description(&clean_text);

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
        let mut got_valid_html = false;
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
            if len_kb >= 4 {
                got_valid_html = true;
            }
            let mut parsed = parse_rutor_html_meta(&html);
            let kp_s = parsed.kp_id.map(|v| v.to_string()).unwrap_or_else(|| "-".into());
            let tt_s = parsed.imdb_id.clone().unwrap_or_else(|| "-".into());
            let kpr_s = parsed.kp_rating.map(|v| format!("{v:.1}")).unwrap_or_else(|| "-".into());
            let imr_s = parsed.imdb_rating.map(|v| format!("{v:.1}")).unwrap_or_else(|| "-".into());
            let desc_len = parsed.description.as_deref().map(|s| s.chars().count()).unwrap_or(0);
            parsed.diag = Some(format!(
                "rutor({label}/{host},{code},{len_kb}KB,kp={kp_s},tt={tt_s},r={kpr_s}/{imr_s},d={desc_len})"
            ));
            if parsed.kp_id.is_some()
                || parsed.imdb_id.is_some()
                || parsed.kp_rating.is_some()
                || parsed.imdb_rating.is_some()
                || parsed.description.is_some()
            {
                return parsed;
            }
            notes.push(format!("{label}/{host}:{code},{len_kb}KB,no_ids"));
        }
        // Valid HTML already received over this route (e.g. AWG) — do not waste time falling back to Direct.
        if got_valid_html {
            break;
        }
    }
    RutorTopicMeta { diag: Some(format!("rutor(fail:{})", notes.join("|"))), ..Default::default() }
}
