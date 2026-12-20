use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[cfg(feature = "embedded-tor")]
use arti_client::config::{pt::TransportConfigBuilder, CfgPath};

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

#[allow(dead_code)]
fn candidate_binaries_for_transport(proto: &str) -> &'static [&'static str] {
    match proto {
        "obfs4" => &["lyrebird", "obfs4proxy"],
        "snowflake" => &["lyrebird", "snowflake-client"],
        "webtunnel" => &["lyrebird", "webtunnel-client"],
        "meek_lite" | "meek" => &["lyrebird", "obfs4proxy", "meek-client"],
        _ => &["lyrebird", "obfs4proxy"],
    }
}

#[allow(dead_code)]
fn find_pt_executable(tor_dir: &Path, names: &[&str]) -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let mut dirs: Vec<PathBuf> = vec![tor_dir.to_path_buf()];
    if let Some(d) = exe_dir {
        dirs.push(d);
    }
    if let Some(path_env) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path_env));
    }

    for dir in dirs {
        for base in names {
            #[cfg(windows)]
            let file_name = format!("{base}.exe");
            #[cfg(not(windows))]
            let file_name = (*base).to_string();
            let candidate = dir.join(&file_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Validates pluggable transport executables when bridge lines request PT protocols
/// and builds `TransportConfigBuilder` entries for `arti-client`.
#[cfg(feature = "embedded-tor")]
pub fn build_pt_configs(
    bridge_lines: &[String],
    tor_dir: &Path,
) -> Result<Vec<TransportConfigBuilder>, String> {
    let requested = extract_requested_transports(bridge_lines);
    if requested.is_empty() {
        return Ok(Vec::new());
    }

    let mut by_binary: Vec<(PathBuf, Vec<String>)> = Vec::new();
    for proto in requested {
        let bins = candidate_binaries_for_transport(&proto);
        let Some(bin_path) = find_pt_executable(tor_dir, bins) else {
            let expected = bins
                .iter()
                .map(|b| {
                    if cfg!(windows) {
                        format!("{b}.exe")
                    } else {
                        (*b).to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join(" / ");
            return Err(format!(
                "Для Tor-моста «{proto}» не найден модуль {expected}. Положите его в папку {} или рядом с программой.",
                tor_dir.display()
            ));
        };
        if let Some((_, protos)) = by_binary.iter_mut().find(|(p, _)| *p == bin_path) {
            protos.push(proto);
        } else {
            by_binary.push((bin_path, vec![proto]));
        }
    }

    let mut builders = Vec::new();
    for (bin_path, protos) in by_binary {
        let mut pt_names = Vec::new();
        for p in protos {
            if let Ok(parsed) = p.parse() {
                pt_names.push(parsed);
            }
        }
        if pt_names.is_empty() {
            continue;
        }
        let mut tb = TransportConfigBuilder::default();
        tb.protocols(pt_names)
            .path(CfgPath::new_literal(bin_path))
            .run_on_startup(true);
        builders.push(tb);
    }
    Ok(builders)
}
