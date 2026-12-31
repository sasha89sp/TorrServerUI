//! Strict release-year extraction, origin classification (`ru` / `foreign` / `unknown`),
//! release-group tail cleanup, and year-tolerance helpers for keyless metadata matching.

use chrono::{Datelike, Utc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginHint {
    Ru,
    Foreign,
    Unknown,
}

impl OriginHint {
    pub fn as_str(self) -> &'static str {
        match self {
            OriginHint::Ru => "ru",
            OriginHint::Foreign => "foreign",
            OriginHint::Unknown => "unk",
        }
    }
}

const FOREIGN_DUB_MARKERS: &[&str] = &[
    "hdrezka",
    "lostfilm",
    "red head sound",
    "movie dubbing",
    "new-team",
    "newteam",
    "videofilm",
    "kubik",
    "кубик в кубе",
    "jaskier",
    "coldfilm",
    "alexfilm",
    "baibako",
    "tvshows",
    "rhs",
];

fn is_valid_release_year(y: u16) -> bool {
    (1900..=2035).contains(&y)
}

fn is_resolution_token_at(raw_low: &str, byte_idx: usize, year_str: &str) -> bool {
    let after_idx = byte_idx + year_str.len();
    let tail = raw_low.get(after_idx..).unwrap_or("");
    let mut chars = tail.chars();
    let next = chars.next();
    if matches!(next, Some('x' | '×' | 'х' | 'p' | 'i' | 'k')) {
        return true;
    }
    if tail.starts_with("fps") || tail.starts_with("kbps") || tail.starts_with("mbps") {
        return true;
    }
    false
}

/// Extracts all valid non-resolution 4-digit years (`1900..=2035`) from a slice.
fn extract_years_in_slice(s: &str) -> Vec<u16> {
    let low = s.to_lowercase();
    let bytes = low.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 4 <= bytes.len() {
        let is_four_digits = bytes[i..i + 4].iter().all(|b| b.is_ascii_digit());
        if is_four_digits {
            let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let next_ok = i + 4 == bytes.len() || !bytes[i + 4].is_ascii_digit();
            if prev_ok && next_ok {
                if let Ok(ys) = std::str::from_utf8(&bytes[i..i + 4]) {
                    if let Ok(y) = ys.parse::<u16>() {
                        if is_valid_release_year(y) && !is_resolution_token_at(&low, i, ys) {
                            out.push(y);
                        }
                    }
                }
            }
            i += 4;
            continue;
        }
        i += 1;
    }
    out
}

/// Extracts the most reliable release year, prioritizing parenthetical `(YYYY)` / `(2023-2026)`
/// and bracketed `[YYYY]` tags so titles starting with years like `1917 (2019)` or `2012 (2009)`
/// never pick the wrong year from the title itself.
pub fn extract_preferred_release_year(raw_title: &str) -> Option<u16> {
    // 1. Check parenthetical groups from right to left; for ranges like `(2023-2026)` pick premiere year.
    let mut paren_year: Option<u16> = None;
    let mut start_opt: Option<usize> = None;
    for (idx, ch) in raw_title.char_indices() {
        if ch == '(' {
            start_opt = Some(idx + 1);
        } else if ch == ')' {
            if let Some(s) = start_opt.take() {
                let years = extract_years_in_slice(&raw_title[s..idx]);
                if let Some(&first_in_group) = years.first() {
                    paren_year = Some(first_in_group);
                }
            }
        }
    }
    if paren_year.is_some() {
        return paren_year;
    }

    // 2. Check bracketed groups like `[2026]`.
    let mut bracket_year: Option<u16> = None;
    start_opt = None;
    for (idx, ch) in raw_title.char_indices() {
        if ch == '[' {
            start_opt = Some(idx + 1);
        } else if ch == ']' {
            if let Some(s) = start_opt.take() {
                let years = extract_years_in_slice(&raw_title[s..idx]);
                if let Some(&first_in_group) = years.first() {
                    bracket_year = Some(first_in_group);
                }
            }
        }
    }
    if bracket_year.is_some() {
        return bracket_year;
    }

    // 3. Fallback: pick the last non-resolution year in the raw title (handles `Title 2026 WEB-DL`).
    let all = extract_years_in_slice(raw_title);
    all.last().copied()
}

/// Strips trailing Russian release-group suffixes such as `от ExKinoRay`, `от New-Team`, `| D, P | HDrezka Studio`.
pub fn strip_release_group_tail(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    // Cut at pipe-separated dub/studio metadata tail (`| D, P | HDrezka Studio`).
    if let Some(pipe_idx) = s.find('|') {
        let head = s[..pipe_idx].trim();
        if head.chars().count() >= 2 {
            s = head.to_string();
        }
    }
    // Cut trailing ` от <group>` (safe UTF-8 slicing without indexing original string by lowercased offset).
    if let Some(pos) = s
        .rfind(" от ")
        .or_else(|| s.rfind(" От "))
        .or_else(|| s.rfind(" ОТ "))
    {
        let head = s[..pos].trim();
        if head.chars().filter(|c| c.is_alphabetic()).count() >= 2 {
            s = head.to_string();
        }
    }
    s
}

/// Classifies a release as likely Russian, Foreign (translated), or Unknown.
pub fn detect_origin_hint(raw_title: &str, variants: &[String]) -> OriginHint {
    let has_ru = variants.iter().any(|v| v.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)));
    let has_en = variants.iter().any(|v| {
        v.split_whitespace()
            .any(|w| w.chars().filter(|c| c.is_ascii_alphabetic()).count() >= 3)
    });
    if has_en {
        return OriginHint::Foreign;
    }
    let low = raw_title.to_lowercase();
    if FOREIGN_DUB_MARKERS.iter().any(|m| low.contains(m)) {
        return OriginHint::Foreign;
    }
    if has_ru
        && (low.contains("(рф)")
            || low.contains("[рф]")
            || low.contains("россия")
            || low.contains("российск"))
    {
        return OriginHint::Ru;
    }
    OriginHint::Unknown
}

/// Builds a normalized Latin disambiguation key so Cyrillic homonyms sharing the same RU title+year
/// (e.g. `Праздники (2023)` vs `Праздники / Holi Day (2023)`) never collide in cache.
pub fn build_disambig_key(variants: &[String]) -> String {
    let has_ru = variants.iter().any(|v| v.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)));
    let en = variants
        .iter()
        .find(|v| !v.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)));
    match (has_ru, en) {
        (true, Some(e)) => e.trim().to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// Tighter year tolerance for single-word titles (`±1` handles Dec/Jan release boundaries, blocks `2023` vs `2026`).
pub fn max_year_diff_for_query(term: &str) -> u16 {
    if term.split_whitespace().count() <= 1 {
        1
    } else {
        2
    }
}

/// Returns true when the release year is recent enough (`current_year - 1` or newer) that missing ratings
/// should be retried on a short TTL (12 h) instead of staying cached for 14 days.
pub fn is_recent_release_year(year: Option<u16>) -> bool {
    let cur = Utc::now().year() as u16;
    year.map(|y| y + 1 >= cur).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_parenthetical_year_over_numeric_title() {
        assert_eq!(extract_preferred_release_year("1917 (2019) BDRip 1080p"), Some(2019));
        assert_eq!(extract_preferred_release_year("2012 (2009) WEB-DL 1080p"), Some(2009));
        assert_eq!(extract_preferred_release_year("Бегущий по лезвию 2049 (2017) 4K"), Some(2017));
        assert_eq!(extract_preferred_release_year("Гарри Поттер / Harry Potter [01x01-02 из 08] (2026) WEB-DL"), Some(2026));
        assert_eq!(extract_preferred_release_year("Сериал (2023-2026) WEB-DL"), Some(2023));
        assert_eq!(extract_preferred_release_year("Movie 1920x1080 x264"), None);
        assert_eq!(extract_preferred_release_year("Movie 1920x1080 (2024)"), Some(2024));
    }

    #[test]
    fn detects_origin_and_strips_group_tails() {
        assert_eq!(
            strip_release_group_tail("Битва моторов (2026) WEB-DL 1080p от ExKinoRay"),
            "Битва моторов (2026) WEB-DL 1080p"
        );
        assert_eq!(
            strip_release_group_tail("Скрудж / Ebenezer (2026) WEBRip 1080p | D, P | HDrezka Studio"),
            "Скрудж / Ebenezer (2026) WEBRip 1080p"
        );
        assert_eq!(
            detect_origin_hint(
                "Скрудж / Ebenezer (2026) WEBRip 1080p | D, P | HDrezka Studio",
                &["Скрудж".into(), "Ebenezer".into()]
            ),
            OriginHint::Foreign
        );
        assert_eq!(
            detect_origin_hint(
                "Праздники (2023) WEB-DL 1080p",
                &["Праздники".into()]
            ),
            OriginHint::Unknown
        );
        assert_eq!(
            detect_origin_hint(
                "Фильм (РФ) (2026) WEB-DL",
                &["Фильм".into()]
            ),
            OriginHint::Ru
        );
        assert_eq!(
            build_disambig_key(&["Праздники".into(), "Holi Day".into()]),
            "holi day"
        );
        assert_eq!(build_disambig_key(&["Праздники".into()]), "");
    }

    #[test]
    fn tight_year_diff_for_single_word_titles() {
        assert_eq!(max_year_diff_for_query("Праздники"), 1);
        assert_eq!(max_year_diff_for_query("Сталин"), 1);
        assert_eq!(max_year_diff_for_query("Harry Potter"), 2);
    }
}
