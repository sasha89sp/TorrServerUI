//! Mixed RU+EN title splitting and fallback Latin->Cyrillic transliteration for open metadata lookup.

const NOISE_LATIN: &[&str] = &[
    "web", "dl", "webdl", "webrip", "bdrip", "brrip", "hdrip", "dvdrip", "hdtv", "hdtvrip",
    "remux", "bluray", "hevc", "avc", "x264", "x265", "h264", "h265", "1080p", "2160p", "720p",
    "uhd", "hdr", "hdr10", "sdr", "dovi", "dolby", "vision", "sub", "rus", "eng", "dub", "mkv",
    "avi", "mp4", "ac3", "aac", "dts", "ts", "camrip", "satrip", "tvrip", "rip", "bd", "dvd",
];

fn has_cyr(s: &str) -> bool {
    s.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
}

fn has_lat(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_alphabetic())
}

fn is_season_or_noise_token(w: &str) -> bool {
    let low = w.to_ascii_lowercase();
    let trimmed = low.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    if trimmed.is_empty() {
        return true;
    }
    if NOISE_LATIN.contains(&trimmed) {
        return true;
    }
    if let Some(rest) = trimmed.strip_prefix('s') {
        if rest.len() >= 1 && rest.len() <= 2 && rest.chars().all(|c| c.is_ascii_digit()) {
            return true;
        }
        if rest.contains('e') {
            let parts: Vec<&str> = rest.split('e').collect();
            if parts.len() == 2
                && !parts[0].is_empty()
                && parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()))
            {
                return true;
            }
        }
    }
    false
}

/// Splits a mixed RU+EN string without `/` (e.g. `"Рокки — это я I Play Rocky"`)
/// into separate Cyrillic and Latin candidate titles.
pub fn split_mixed_ru_en(input: &str) -> Vec<String> {
    let mut ru_tokens: Vec<&str> = Vec::new();
    let mut en_tokens: Vec<&str> = Vec::new();
    let mut saw_ru = false;
    let mut saw_lat = false;
    let mut mode: u8 = 0; // 0 = unset, 1 = ru, 2 = en

    let mut ru_closed = false;
    let mut en_closed = false;

    for raw in input.split_whitespace() {
        let tok = raw.trim_matches(|c: char| "—–-|:;,()[]".contains(c));
        if tok.is_empty() {
            continue;
        }
        let cyr = has_cyr(tok);
        let lat = has_lat(tok);
        if cyr && !lat {
            if mode == 2 {
                en_closed = true;
                if saw_ru {
                    // Transition back to Cyrillic after an English block usually starts director/cast names.
                    ru_closed = true;
                }
            }
            if !ru_closed {
                saw_ru = true;
                mode = 1;
                ru_tokens.push(raw);
            }
        } else if lat && !cyr {
            if is_season_or_noise_token(tok) {
                continue;
            }
            if mode == 1 {
                ru_closed = true;
                if !en_tokens.is_empty() {
                    en_closed = true;
                }
            }
            if !en_closed {
                saw_lat = true;
                mode = 2;
                en_tokens.push(raw);
            }
        } else if mode == 1 && !ru_closed {
            ru_tokens.push(raw);
        } else if mode == 2 && !en_closed {
            en_tokens.push(raw);
        }
    }

    if !saw_ru || !saw_lat {
        return Vec::new();
    }

    let mut out = Vec::new();
    let ru = ru_tokens
        .join(" ")
        .trim_matches(|c: char| c.is_whitespace() || "—–-/:;,".contains(c))
        .to_string();
    let en = en_tokens
        .join(" ")
        .trim_matches(|c: char| c.is_whitespace() || "—–-/:;,".contains(c))
        .to_string();
    if ru.chars().filter(|c| c.is_alphabetic()).count() >= 2 {
        out.push(ru);
    }
    if en.chars().filter(|c| c.is_ascii_alphabetic()).count() >= 3 {
        out.push(en);
    }
    out
}

/// Converts a pure-Latin transliterated Russian title (e.g. `"Chernoe Zerkalo"`)
/// into Cyrillic (`"Черное Зеркало"`) for fallback lookup on RuWiki/Wikidata.
pub fn translit_latin_to_ru(input: &str) -> Option<String> {
    if has_cyr(input) {
        return None;
    }
    let clean_words: Vec<&str> = input
        .split_whitespace()
        .filter(|w| !is_season_or_noise_token(w))
        .collect();
    // Skip very long foreign titles (FR/EN/CN) so we don't burn Wikidata rate limits,
    // while allowing multi-word Russian translit titles like "Garri Potter i uznik Azkabana".
    if clean_words.is_empty() || clean_words.len() > 7 {
        return None;
    }
    let src = clean_words.join(" ");
    let low = src.to_ascii_lowercase();
    let letters = low.chars().filter(|c| c.is_ascii_alphabetic()).count();
    if letters < 5 || letters > 60 {
        return None;
    }
    const EN_STOPWORDS: &[&str] = &[
        "the", "of", "and", "for", "with", "from", "this", "that", "into", "after",
        "before", "when", "where", "which", "your", "their", "his", "her", "its",
        "are", "was", "were", "have", "has", "will", "not", "but", "about", "life",
        "secret", "love", "world", "story", "movie", "house", "night", "dark",
        "black", "white", "last", "first", "dead", "good", "bad", "new", "old",
        "pets", "cat", "dog", "man", "men", "girl", "boy", "war", "day", "way",
        "one", "two", "all", "out", "home", "alone",
    ];
    let has_en_word = low
        .split(|c: char| !c.is_ascii_alphabetic())
        .any(|w| EN_STOPWORDS.contains(&w));
    if has_en_word {
        return None;
    }
    const RU_MARKERS: &[&str] = &[
        "zh", "ch", "sh", "kh", "yu", "ya", "yo", "oe", "iy", "yj", "oy",
        "aya", "ija", "sko", "nov", "stv", "mir", "god", "den", "kras", "chern",
        "bel", "bogat", "skaz", "volk", "serd", "razd", "brat", "sled", "dom",
        "uznik", "prikl", "lyub", "zhizn", "vrem", "mesto", "gorod", "svet",
        " i ", " v ", " na ", " po ", " iz ", " ot ", " s ", " k ", " ne ", " do ", " za ", " bez ", " pro ",
    ];
    // Treat "ts" as a Russian marker only when not a trailing English plural ending (e.g. "pets", "cats").
    let has_ru_ts = low
        .split(|c: char| !c.is_ascii_alphabetic())
        .any(|w| w.contains("ts") && !w.ends_with("ts"));
    let padded = format!(" {low} ");
    if !has_ru_ts && !RU_MARKERS.iter().any(|m| padded.contains(m)) {
        return None;
    }
    let mut out = String::with_capacity(low.len() * 2);
    let chars: Vec<char> = low.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let rem: String = chars[i..].iter().take(4).collect();
        if rem.starts_with("shch") {
            out.push('щ');
            i += 4;
            continue;
        }
        let two: String = chars[i..].iter().take(2).collect();
        let mapped_two = match two.as_str() {
            "zh" => Some("ж"),
            "ch" => Some("ч"),
            "sh" => Some("ш"),
            "kh" => Some("х"),
            "ts" => Some("ц"),
            "yu" | "iu" => Some("ю"),
            "ya" | "ia" => Some("я"),
            "yo" | "jo" => Some("ё"),
            "ye" | "je" => Some("е"),
            "oy" | "oj" => Some("ой"),
            "iy" | "ij" | "yj" => Some("ий"),
            "ey" | "ej" => Some("ей"),
            "ay" | "aj" => Some("ай"),
            "yy" => Some("ый"),
            "ck" => Some("к"),
            "ph" => Some("ф"),
            _ => None,
        };
        if let Some(m) = mapped_two {
            out.push_str(m);
            i += 2;
            continue;
        }
        let ch = chars[i];
        match ch {
            'a' => out.push('а'),
            'b' => out.push('б'),
            'v' => out.push('в'),
            'g' => out.push('г'),
            'd' => out.push('д'),
            'e' => out.push('е'),
            'z' => out.push('з'),
            'i' => out.push('и'),
            'j' => out.push('й'),
            'k' => out.push('к'),
            'l' => out.push('л'),
            'm' => out.push('м'),
            'n' => out.push('н'),
            'o' => out.push('о'),
            'p' => out.push('п'),
            'r' => out.push('р'),
            's' => out.push('с'),
            't' => out.push('т'),
            'u' => out.push('у'),
            'f' => out.push('ф'),
            'h' => out.push('х'),
            'c' => out.push('ц'),
            'w' => out.push('в'),
            'x' => out.push_str("кс"),
            'y' => out.push('ы'),
            'q' => out.push('к'),
            '\'' => out.push('ь'),
            ' ' | '-' | ':' => out.push(ch),
            _ if ch.is_ascii_digit() => out.push(ch),
            _ => out.push(' '),
        }
        i += 1;
    }
    let normalized = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.chars().filter(|c| !c.is_whitespace()).count() >= 4 {
        Some(normalized)
    } else {
        None
    }
}

const TV_CHANNEL_PREFIXES: &[&str] = &[
    "nat geo wild:", "national geographic:", "viasat history:", "viasat nature:",
    "viasat explore:", "animal planet:", "discovery channel:", "discovery:",
    "bbc earth:", "bbc:", "hbo:", "history:", "netflix:",
];

pub fn strip_tv_channel_prefix(s: &str) -> String {
    let trimmed = s.trim();
    let low = trimmed.to_lowercase();
    for p in TV_CHANNEL_PREFIXES {
        if low.starts_with(p) {
            let rest = trimmed[p.len()..].trim();
            if rest.len() >= 2 {
                return rest.to_string();
            }
        }
    }
    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::translit_latin_to_ru;

    #[test]
    fn translits_multi_word_russian_scene_titles() {
        assert_eq!(
            translit_latin_to_ru("Garri Potter i uznik Azkabana").as_deref(),
            Some("гарри поттер и узник азкабана")
        );
        assert_eq!(
            translit_latin_to_ru("Chernoe Zerkalo").as_deref(),
            Some("черное зеркало")
        );
        assert_eq!(translit_latin_to_ru("Harry Potter and the Prisoner of Azkaban"), None);
        assert_eq!(translit_latin_to_ru("The Secret Life of Pets"), None);
    }
}
