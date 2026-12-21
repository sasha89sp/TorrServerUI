use std::collections::HashMap;

pub const DEFAULT_UPDATE_REPO: &str = "sasha89sp/TorrServerUI";

/// Normalizes user input such as `https://github.com/owner/repo/`, `github.com/owner/repo.git`,
/// or `owner/repo` into `Some("owner/repo")`. Empty input returns `Ok(String::new())` (disabled).
pub fn normalize_update_repo(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let mut s = trimmed.trim_end_matches('/');
    for prefix in [
        "https://github.com/",
        "http://github.com/",
        "github.com/",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
            break;
        }
    }
    let s = s.trim_end_matches(".git").trim_matches('/');
    let mut parts = s.split('/');
    let Some(owner) = parts.next() else {
        return Err("Укажите репозиторий в формате owner/repo".to_string());
    };
    let Some(repo) = parts.next() else {
        return Err("Укажите репозиторий в формате owner/repo".to_string());
    };
    let valid_part = |p: &str| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if !valid_part(owner) || !valid_part(repo) {
        return Err("Некорректный репозиторий GitHub (ожидается owner/repo)".to_string());
    }
    Ok(format!("{owner}/{repo}"))
}

pub fn releases_page_url(repo: &str) -> String {
    let normalized = normalize_update_repo(repo)
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_UPDATE_REPO.to_string());
    format!("https://github.com/{normalized}/releases")
}

/// Parses `sha256sum` style lines (`<64-hex>  <filename>`) into lowercase filename -> hex map.
pub fn parse_sha256_checksums(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hex) = parts.next() else { continue };
        let Some(file) = parts.next() else { continue };
        if hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            let clean_name = file.trim_start_matches('*').rsplit('/').next().unwrap_or(file);
            map.insert(clean_name.to_ascii_lowercase(), hex.to_ascii_lowercase());
        }
    }
    map
}

pub fn expected_os_asset_keywords(os: &str, arch: &str) -> &'static [&'static str] {
    match (os, arch) {
        ("windows", _) => &[
            "asrx-windows-x64-portable.zip",
            "windows-x64-portable.zip",
            "asrx-windows-x64.exe",
            "windows-x64.exe",
            "win-x64.exe",
        ],
        ("macos", "aarch64") => &["asrx-macos-arm64.zip", "macos-arm64.zip"],
        ("macos", _) => &["asrx-macos-x64.zip", "macos-x64.zip"],
        ("android", _) => &["asrx-android.apk", ".apk"],
        _ => &["linux", ".appimage", ".tar.gz"],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_github_urls_and_slugs() {
        assert_eq!(
            normalize_update_repo("https://github.com/sasha89sp/TorrServerUI/").unwrap(),
            "sasha89sp/TorrServerUI"
        );
        assert_eq!(
            normalize_update_repo("owner/repo.git").unwrap(),
            "owner/repo"
        );
        assert_eq!(normalize_update_repo("   ").unwrap(), "");
        assert!(normalize_update_repo("invalid_only_one").is_err());
    }

    #[test]
    fn parses_checksums_txt() {
        let raw = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  AsrX-windows-x64.exe\n\
                   fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210 *dist/AsrX-android.apk\n";
        let map = parse_sha256_checksums(raw);
        assert_eq!(map.len(), 2);
        assert!(map.contains_key("asrx-windows-x64.exe"));
        assert!(map.contains_key("asrx-android.apk"));
    }
}
