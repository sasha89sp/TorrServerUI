use serde_json::Value;
use std::collections::HashSet;

/// Returns true when the cleaned title variants contain Cyrillic text and NO Latin-only variant
/// (i.e. likely a Russian/CIS movie or series like "Праздники" or "Царевна Несмеяна").
pub fn is_cyrillic_only_variants(variants: &[String]) -> bool {
    let has_cyr = variants
        .iter()
        .any(|v| v.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)));
    let has_latin_only = variants.iter().any(|v| {
        v.chars().any(|c| c.is_ascii_alphabetic())
            && !v.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
    });
    has_cyr && !has_latin_only
}

/// Checks whether a candidate year matches the torrent's extracted year hint within ±1 year.
pub fn year_matches_hint(candidate_year: Option<u16>, year_hint: Option<u16>) -> bool {
    year_matches_with_tolerance(candidate_year, year_hint, 1)
}

/// Checks whether a candidate year matches within ±2 years for relaxed fallback retries.
pub fn year_matches_hint_relaxed(candidate_year: Option<u16>, year_hint: Option<u16>) -> bool {
    year_matches_with_tolerance(candidate_year, year_hint, 2)
}

/// Checks whether a candidate year matches `year_hint` within `max_diff` years.
pub fn year_matches_with_tolerance(
    candidate_year: Option<u16>,
    year_hint: Option<u16>,
    max_diff: u16,
) -> bool {
    match (candidate_year, year_hint) {
        (Some(cy), Some(yh)) => cy.abs_diff(yh) <= max_diff,
        _ => true,
    }
}

/// Produces shorter base titles by trimming subtitles after `:`, ` — `, or ` - `
/// (e.g. `"Blade Runner: The Final Cut"` -> `"Blade Runner"`).
pub fn expand_subtitle_trimmed_variants(variants: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for v in variants {
        for sep in [":", " — ", " – ", " - "] {
            if let Some(pos) = v.find(sep) {
                let head = v[..pos].trim();
                if head.chars().count() >= 3
                    && !variants.iter().any(|e| e.eq_ignore_ascii_case(head))
                    && !out.iter().any(|e: &String| e.eq_ignore_ascii_case(head))
                {
                    out.push(head.to_string());
                }
            }
        }
    }
    out
}

/// Returns true when a Wikidata Russian or English entity description indicates a film, series, or anime.
pub fn is_wikidata_media_description(desc: &str) -> bool {
    let low = desc.to_lowercase();
    let markers = [
        "фильм",
        "сериал",
        "телесериал",
        "мультфильм",
        "мультсериал",
        "мини-сериал",
        "ситком",
        "кинолент",
        "кинокартин",
        "кинокомед",
        "аниме",
        "film",
        "movie",
        "television",
        "tv series",
        "miniseries",
        "animated",
        "anime",
        "sitcom",
        "web series",
    ];
    markers.iter().any(|m| low.contains(m))
}

/// Transliterates Russian Cyrillic text into standard Latin equivalents so we can recognize
/// genuine transliterated titles on IMDb/TVMaze (e.g. "Праздники" -> "prazdniki") while
/// rejecting completely unrelated foreign titles (e.g. "Holidays" / "U.F.O.").
pub fn transliterate_ru_to_lat(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        for lc in ch.to_lowercase() {
            match lc {
                'а' => out.push('a'),
                'б' => out.push('b'),
                'в' => out.push('v'),
                'г' => out.push('g'),
                'д' => out.push('d'),
                'е' | 'ё' => out.push('e'),
                'ж' => out.push_str("zh"),
                'з' => out.push('z'),
                'и' | 'й' => out.push('i'),
                'к' => out.push('k'),
                'л' => out.push('l'),
                'м' => out.push('m'),
                'н' => out.push('n'),
                'о' => out.push('o'),
                'п' => out.push('p'),
                'р' => out.push('r'),
                'с' => out.push('s'),
                'т' => out.push('t'),
                'у' => out.push('u'),
                'ф' => out.push('f'),
                'х' => out.push_str("kh"),
                'ц' => out.push_str("ts"),
                'ч' => out.push_str("ch"),
                'ш' => out.push_str("sh"),
                'щ' => out.push_str("shch"),
                'ъ' | 'ь' => {}
                'ы' => out.push('y'),
                'э' => out.push('e'),
                'ю' => out.push_str("yu"),
                'я' => out.push_str("ya"),
                other => out.push(other),
            }
        }
    }
    out
}

/// Verifies that a provider's candidate title genuinely matches the query (either directly
/// or via Cyrillic->Latin transliteration), preventing unrelated fallback matches.
pub fn title_matches_candidate(query: &str, candidate: &str) -> bool {
    let q_clean = strip_disambiguation_suffix(query);
    let c_clean = strip_disambiguation_suffix(candidate);
    if direct_title_match(&q_clean, &c_clean) {
        return true;
    }
    let q_lat = transliterate_ru_to_lat(&q_clean);
    let c_lat = transliterate_ru_to_lat(&c_clean);
    if q_lat != q_clean.to_lowercase() || c_lat != c_clean.to_lowercase() {
        return direct_title_match(&q_lat, &c_lat);
    }
    false
}

/// Checks whether a RuWikipedia REST summary describes a movie, TV series, or animation
/// rather than a generic dictionary noun (e.g., "Праздник" vs "Праздники (телесериал)").
pub fn is_media_wiki_summary(val: &Value, is_series: bool) -> bool {
    let title = val
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase();
    let desc = val
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase();
    let extract = val
        .get("extract")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase();
    let combined = format!("{title} {desc} {extract}");

    let series_markers = [
        "телесериал",
        "сериал",
        "ситком",
        "мини-сериал",
        "мультсериал",
        "веб-сериал",
        "телевизионн",
    ];
    let movie_markers = [
        "фильм",
        "кинолент",
        "мультфильм",
        "кинокомед",
        "драма",
        "триллер",
        "боевик",
        "фантастическ",
        "аниме",
        "кинокартин",
        "режиссёр",
    ];

    if is_series && series_markers.iter().any(|m| combined.contains(m)) {
        return true;
    }
    series_markers.iter().any(|m| combined.contains(m))
        || movie_markers.iter().any(|m| combined.contains(m))
}

fn strip_disambiguation_suffix(s: &str) -> String {
    if let Some(pos) = s.find('(') {
        s[..pos].trim().to_string()
    } else {
        s.trim().to_string()
    }
}

fn normalize_tokens(s: &str) -> Vec<String> {
    let mut cur = String::new();
    let mut tokens = Vec::new();
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                cur.push(if lc == 'ё' { 'е' } else { lc });
            }
        } else if !cur.is_empty() {
            tokens.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

fn direct_title_match(a: &str, b: &str) -> bool {
    let ta = normalize_tokens(a);
    let tb = normalize_tokens(b);
    if ta.is_empty() || tb.is_empty() {
        return false;
    }
    let ja = ta.join(" ");
    let jb = tb.join(" ");
    if ja == jb {
        return true;
    }

    // For single-word titles, require strict equality or very close prefix/stem match (no random substrings)
    if ta.len() == 1 && tb.len() == 1 {
        let wa = &ta[0];
        let wb = &tb[0];
        if wa == wb {
            return true;
        }
        let min_len = wa.chars().count().min(wb.chars().count());
        let max_len = wa.chars().count().max(wb.chars().count());
        if min_len >= 5 && (wa.starts_with(wb) || wb.starts_with(wa)) && max_len - min_len <= 2 {
            return true;
        }
        return false;
    }

    let sa: HashSet<&str> = ta.iter().map(String::as_str).collect();
    let sb: HashSet<&str> = tb.iter().map(String::as_str).collect();
    let inter = sa.intersection(&sb).count();
    if inter == 0 {
        return false;
    }
    let max_sz = sa.len().max(sb.len());
    let min_sz = sa.len().min(sb.len());
    // Require strong overlap so a 1-word query doesn't match an unrelated 5-word title
    (inter as f32 / max_sz as f32) >= 0.6
        || (min_sz >= 2 && inter == min_sz && max_sz <= min_sz + 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_foreign_holiday_for_russian_prazdniki() {
        assert!(!title_matches_candidate("Праздники", "Holidays"));
        assert!(!title_matches_candidate("Праздники", "U.F.O."));
        assert!(title_matches_candidate("Праздники", "Prazdniki"));
        assert!(title_matches_candidate("Праздники", "Праздники (телесериал)"));
    }

    #[test]
    fn detects_cyrillic_only_titles() {
        assert!(is_cyrillic_only_variants(&["Праздники".to_string()]));
        assert!(!is_cyrillic_only_variants(&[
            "Wicker".to_string(),
            "Плетёный муж".to_string(),
        ]));
    }
}
