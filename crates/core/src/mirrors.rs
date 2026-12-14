/// Official Tor v3 RuTracker onion mirror (automatically routed through embedded Tor).
pub const RUTRACKER_ONION_MIRROR: &str =
    "http://torrentsru5dbmqszbdinnz7cjiubxsjngq52qij6ih3fmp3gn7hwqqd.onion";

/// Default fallback mirrors for RuTor when the field is empty or set to `auto`.
pub const DEFAULT_RUTOR_MIRRORS: &[&str] = &["https://rutor.info", "https://rutor.is"];

/// Default fallback mirrors for RuTracker when the field is empty or set to `auto`.
pub const DEFAULT_RUTRACKER_MIRRORS: &[&str] = &[
    "https://rutracker.org",
    "https://rutracker.net",
    RUTRACKER_ONION_MIRROR,
];

/// Returns `true` when the URL targets a Tor `.onion` hidden service host.
pub fn is_onion_url(raw: &str) -> bool {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return false;
    }
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(&trimmed);
    let authority = without_scheme.split('/').next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    host.ends_with(".onion") && host.len() > ".onion".len()
}

/// Parses an editable mirror list (newline, comma, or semicolon separated) into normalized base URLs.
/// Deduplicates preserving user priority order; falls back to `defaults` if empty or `"auto"`.
pub fn parse_mirror_list(raw: &str, defaults: &[&str]) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
        return defaults.iter().map(|s| normalize_mirror_url(s)).collect();
    }

    let mut out = Vec::new();
    for token in trimmed.split(['\n', '\r', ',', ';']) {
        let part = token.trim();
        if part.is_empty() || part.starts_with('#') {
            continue;
        }
        let normalized = normalize_mirror_url(part);
        if !normalized.is_empty() && !out.iter().any(|u: &String| u.eq_ignore_ascii_case(&normalized)) {
            out.push(normalized);
        }
    }

    if out.is_empty() {
        defaults.iter().map(|s| normalize_mirror_url(s)).collect()
    } else {
        out
    }
}

/// Normalizes a single mirror URL (adds `http://` for `.onion` or `https://` for clearnet if scheme omitted).
pub fn normalize_mirror_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        trimmed.to_string()
    } else if is_onion_url(trimmed) {
        format!("http://{trimmed}")
    } else {
        format!("https://{trimmed}")
    }
}

/// Appends a mirror URL to a comma-separated editable string if not already present.
pub fn append_mirror_if_missing(current: &str, mirror: &str) -> String {
    let norm_new = normalize_mirror_url(mirror);
    if norm_new.is_empty() {
        return current.trim().to_string();
    }
    let existing = parse_mirror_list(current, &[]);
    if existing.iter().any(|u| u.eq_ignore_ascii_case(&norm_new)) {
        return existing.join(", ");
    }
    let mut updated = existing;
    updated.push(norm_new);
    updated.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_onion_urls() {
        assert!(is_onion_url(RUTRACKER_ONION_MIRROR));
        assert!(is_onion_url(
            "http://torrentsru5dbmqszbdinnz7cjiubxsjngq52qij6ih3fmp3gn7hwqqd.onion:80/forum/index.php"
        ));
        assert!(!is_onion_url("https://rutracker.org/forum/tracker.php"));
        assert!(!is_onion_url("https://onion.example.com"));
    }

    #[test]
    fn parses_multi_mirror_lists_and_appends_onion() {
        let parsed = parse_mirror_list(
            "rutracker.org, https://rutracker.net/\nhttp://torrentsru5dbmqszbdinnz7cjiubxsjngq52qij6ih3fmp3gn7hwqqd.onion/",
            DEFAULT_RUTRACKER_MIRRORS,
        );
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0], "https://rutracker.org");
        assert_eq!(parsed[1], "https://rutracker.net");
        assert!(is_onion_url(&parsed[2]));

        let added = append_mirror_if_missing("https://rutracker.org", RUTRACKER_ONION_MIRROR);
        assert!(added.contains(RUTRACKER_ONION_MIRROR));
        let dedup = append_mirror_if_missing(&added, RUTRACKER_ONION_MIRROR);
        assert_eq!(added, dedup);
    }
}
