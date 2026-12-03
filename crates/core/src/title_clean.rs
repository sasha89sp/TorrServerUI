/// Normalizes Cyrillic `'ё'`/`'Ё'` to `'е'`/`'Е'` for resilient title & cache-key matching.
pub fn normalize_yo(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            'ё' => 'е',
            'Ё' => 'Е',
            other => other,
        })
        .collect()
}

/// Deterministic, filesystem-safe cache key (`s_<16hex>`) based on cleaned media title + year,
/// allowing multiple torrents/releases for the same movie/series to share one cached poster & ratings.
pub fn media_title_cache_key(raw_title: &str) -> String {
    let (variants, year) = split_media_title_variants(raw_title);
    let primary = variants
        .first()
        .map(String::as_str)
        .unwrap_or(raw_title)
        .trim();
    let yo_norm = normalize_yo(primary).to_lowercase();
    let normalized: String = yo_norm
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let key_src = match year {
        Some(y) => format!("{normalized}|{y}"),
        None => normalized,
    };
    let mut h: u64 = 0xcbf29ce484222325;
    for b in key_src.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("s_{h:016x}")
}

/// Normalizes a torrent title into `(clean_title, optional_year)` for metadata API queries.
pub fn clean_media_title(raw: &str) -> (String, Option<u16>) {
    let mut s = raw
        .replace('.', " ")
        .replace('_', " ")
        .replace('|', " ");

    let year = extract_release_year(&s);

    // Strip bracketed release metadata [...]
    while let (Some(start), Some(end)) = (s.find('['), s.find(']')) {
        if end > start {
            s.replace_range(start..=end, " ");
        } else {
            break;
        }
    }

    // Strip parenthesized season/episode/release info like "(0-3 сезоны: 1-56 серии...)"
    s = strip_season_parentheses(&s);

    // Strip trailing release group suffix like " от New-Team" / " by ..."
    for marker in [" от ", " ОТ ", " - от "] {
        if let Some(pos) = s.find(marker) {
            if pos >= 2 {
                s.truncate(pos);
            }
        }
    }

    // Truncate at common release quality/codec/edition/series markers
    let stop_tokens = [
        "2160P", "1080P", "720P", "480P", "4K", "UHD", "HDR", "HDR10", "DV", "DOLBY", "VISION",
        "BDREMUX", "REMUX", "BLURAY", "BLU-RAY", "BDRIP", "BRRIP", "WEB-DL", "WEBDL", "WEBRIP",
        "HDTV", "HDRIP", "DVDRIP", "HEVC", "X265", "H265", "X264", "H264", "AV1", "VP9", "ATMOS",
        "TRUEHD", "DTS", "AC3", "AAC", "SDR", "IMAX", "OPENMATTE", "3D", "S01", "S02", "S03",
        "S04", "S05", "S06", "S07", "S08", "SEASON", "SEASONS", "EPISODE", "EPISODES", "СЕЗОН",
        "СЕЗОНЫ", "СЕЗОНОВ", "СЕЗОНА", "СЕРИИ", "СЕРИЙ", "СЕРИЯ", "ВЫПУСК", "EXTENDED", "UNRATED",
        "REMASTERED", "THEATRICAL", "DIRECTOR", "DIRECTORS", "UNCUT", "FINAL", "DUB", "MVO",
        "DVO", "VO", "SUB", "SUBS", "RUS", "ENG", "UKR", "LINE", "CAMRIP",
    ];

    let mut kept_words = Vec::new();
    let tokens: Vec<&str> = s.split_whitespace().collect();
    for (idx, token) in tokens.iter().enumerate() {
        let stripped = token.trim_matches(|c: char| matches!(c, '(' | ')' | '-' | '/' | ',' | ':'));
        if stripped.is_empty() {
            continue;
        }
        let upper = stripped.to_uppercase();
        if stop_tokens.iter().any(|stop| upper == *stop || upper.starts_with(stop)) {
            break;
        }
        // Handle split marker tokens like "Часть 1" / "Part" / "Фильм" when followed by episode range
        if !kept_words.is_empty() && upper == "ИЗ" {
            if tokens
                .get(idx + 1)
                .map(|t| t.chars().all(|c| c.is_ascii_digit()))
                .unwrap_or(false)
            {
                break;
            }
        }
        // Stop on range tokens like "0-3", "1-16", "1-56" when followed by series words or after title words
        if !kept_words.is_empty() && is_numeric_range_token(stripped) {
            if let Some(next_tok) = tokens.get(idx + 1) {
                let nu = next_tok
                    .trim_matches(|c: char| matches!(c, '(' | ')' | '-' | '/' | ',' | ':'))
                    .to_uppercase();
                if nu.starts_with("СЕЗОН")
                    || nu.starts_with("СЕРИ")
                    || nu.starts_with("SEASON")
                    || nu.starts_with("EPISOD")
                    || nu.starts_with("ИЗ")
                    || nu.starts_with("OF")
                {
                    break;
                }
            }
        }
        if let Some(y) = year {
            if stripped == y.to_string() && !kept_words.is_empty() {
                break;
            }
        }
        kept_words.push(stripped.to_string());
        if kept_words.len() >= 10 {
            break;
        }
    }

    let cleaned = kept_words.join(" ").trim().to_string();
    (cleaned, year)
}

fn is_numeric_range_token(s: &str) -> bool {
    let Some((a, b)) = s.split_once('-') else {
        return false;
    };
    !a.is_empty()
        && !b.is_empty()
        && a.chars().all(|c| c.is_ascii_digit())
        && b.chars().all(|c| c.is_ascii_digit())
}

fn strip_season_parentheses(input: &str) -> String {
    let mut out = input.to_string();
    let mut search_from = 0usize;
    while let Some(rel_start) = out[search_from..].find('(') {
        let start = search_from + rel_start;
        let end = out[start..]
            .find(')')
            .map(|e| start + e)
            .unwrap_or(out.len().saturating_sub(1));
        let inner = out[start..=end].to_uppercase();
        let is_series_paren = inner.contains("СЕЗОН")
            || inner.contains("СЕРИ")
            || inner.contains("SEASON")
            || inner.contains("EPISODE")
            || inner.contains("WEB-DL")
            || inner.contains("REMASTER")
            || inner.contains("EXTENDED")
            || inner.contains("UNRATED")
            || inner.contains("FINAL CUT")
            || inner.contains("DIRECTOR");
        if is_series_paren && start > 0 {
            out.truncate(start);
            break;
        }
        search_from = end.saturating_add(1);
        if search_from >= out.len() {
            break;
        }
    }
    out
}

/// Returns true for real HTTP(S) or embedded `data:image/` poster URLs, rejecting known placeholders
/// such as `tsrvwc.ru/no-poster.jpg`.
pub fn is_valid_poster_url(raw: &str) -> bool {
    let t = raw.trim();
    if t.is_empty() {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("data:image/") && lower.contains(";base64,") {
        return t.len() <= 512 * 1024;
    }
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return false;
    }
    !lower.contains("no-poster")
        && !lower.contains("noposter")
        && !lower.contains("no_poster")
        && !lower.contains("placeholder")
}

/// Splits dual-language torrent titles like `"Плетёный муж / Wicker (2026) WEB-DL 1080p от New-Team"`
/// into clean individual query variants (`["Wicker", "Плетёный муж"]`) plus the extracted year,
/// and appends subtitle-stripped variants (before `:`) for higher poster match hit rates.
pub fn split_media_title_variants(raw: &str) -> (Vec<String>, Option<u16>) {
    let year = extract_release_year(raw);
    let mut pre = raw.to_string();
    while let (Some(start), Some(end)) = (pre.find('['), pre.find(']')) {
        if end > start {
            pre.replace_range(start..=end, " ");
        } else {
            break;
        }
    }
    if let Some(pos) = pre.find(" от ") {
        pre.truncate(pos);
    }
    if let Some(pos) = pre.find('|') {
        pre.truncate(pos);
    }
    if let Some(y) = year {
        let y_paren = format!("({y}");
        if let Some(pos) = pre.find(&y_paren) {
            pre.truncate(pos);
        }
    }
    pre = strip_season_parentheses(&pre);

    let mut latin = Vec::new();
    let mut cyrillic = Vec::new();
    for segment in pre.split('/') {
        let (clean, _) = clean_media_title(segment);
        let trimmed = clean.trim();
        if trimmed.len() < 2 {
            continue;
        }
        let has_cyr = trimmed.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
        let target = if has_cyr { &mut cyrillic } else { &mut latin };
        if !target.iter().any(|x: &String| x.eq_ignore_ascii_case(trimmed)) {
            target.push(trimmed.to_string());
        }
        // Add subtitle-stripped fallback (e.g. "Бегущий по лезвию: Финальный монтаж" -> "Бегущий по лезвию")
        if let Some((head, _)) = segment.split_once(':') {
            let (head_clean, _) = clean_media_title(head);
            let h_trim = head_clean.trim();
            if h_trim.chars().count() >= 4
                && !h_trim.eq_ignore_ascii_case(trimmed)
                && !target.iter().any(|x: &String| x.eq_ignore_ascii_case(h_trim))
            {
                target.push(h_trim.to_string());
            }
        }
    }

    let mut out = Vec::new();
    out.extend(latin);
    out.extend(cyrillic);
    if out.is_empty() {
        let (fallback, _) = clean_media_title(raw);
        if !fallback.is_empty() {
            out.push(fallback);
        }
    }
    (out, year)
}

pub fn extract_release_year(text: &str) -> Option<u16> {
    for token in text.split(|c: char| !c.is_ascii_digit()) {
        if token.len() == 4 {
            if let Ok(num) = token.parse::<u16>() {
                if (1920..=2035).contains(&num) {
                    return Some(num);
                }
            }
        }
    }
    None
}

/// Detects concise video/audio codec badge for an individual torrent file path.
pub fn detect_file_codec(path: &str) -> String {
    let upper = path.to_uppercase();
    let mut parts = Vec::new();

    if upper.contains("2160P") || upper.contains("4K") || upper.contains("UHD") {
        parts.push("4K");
    } else if upper.contains("1080P") {
        parts.push("1080p");
    } else if upper.contains("720P") {
        parts.push("720p");
    }

    if upper.contains("AV1") {
        parts.push("AV1");
    } else if upper.contains("HEVC") || upper.contains("H.265") || upper.contains("X265") {
        parts.push("HEVC");
    } else if upper.contains("H.264") || upper.contains("X264") || upper.contains("AVC") {
        parts.push("H.264");
    }

    if upper.contains("HDR") {
        parts.push("HDR");
    }
    if upper.contains("ATMOS") {
        parts.push("Atmos");
    } else if upper.contains("DTS") {
        parts.push("DTS");
    }

    if parts.is_empty() {
        path.rsplit('.')
            .next()
            .map(|ext| ext.to_uppercase())
            .filter(|ext| ext.len() <= 5)
            .unwrap_or_else(|| "FILE".to_string())
    } else {
        parts.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_release_title_and_extracts_year() {
        let (title, year) =
            clean_media_title("Dune.Part.Two.2024.2160p.WEB-DL.HDR.HEVC.[RuTor].mkv");
        assert_eq!(title, "Dune Part Two");
        assert_eq!(year, Some(2024));
    }

    #[test]
    fn normalizes_yo_and_strips_extended_release_tokens() {
        assert_eq!(
            media_title_cache_key("Плетёный муж (2026) WEB-DL от New-Team"),
            media_title_cache_key("Плетеный муж 2026 Extended MVO")
        );
    }

    #[test]
    fn detects_codec_badges_per_file() {
        assert_eq!(
            detect_file_codec("Season 1/Episode.01.2160p.HEVC.HDR.Atmos.mkv"),
            "4K HEVC HDR Atmos"
        );
        assert_eq!(detect_file_codec("subs/en.srt"), "SRT");
    }
}
