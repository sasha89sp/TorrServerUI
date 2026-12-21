use std::collections::HashSet;

/// Extracts pluggable transport names (e.g. `"obfs4"`, `"snowflake"`, `"webtunnel"`)
/// from Tor bridge lines (`"Bridge obfs4 ..."` or `"obfs4 ..."`).
pub fn extract_requested_transports(bridge_lines: &[String]) -> Vec<String> {
    let known = ["obfs4", "snowflake", "webtunnel", "meek_lite", "meek", "conjure", "scramblesuit"];
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for line in bridge_lines {
        let mut tokens = line.split_whitespace();
        let Some(first) = tokens.next() else {
            continue;
        };
        let proto = if first.eq_ignore_ascii_case("bridge") {
            tokens.next().unwrap_or("")
        } else {
            first
        }
        .to_ascii_lowercase();
        if known.contains(&proto.as_str()) && seen.insert(proto.clone()) {
            found.push(proto);
        }
    }
    found
}
