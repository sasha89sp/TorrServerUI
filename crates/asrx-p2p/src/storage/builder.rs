use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::error::{P2pError, P2pResult};
use crate::storage::IndexDb;
use crate::types::{extract_infohash_lossy, FreshTorrentMeta, TorrentCategory};

#[derive(Debug, Clone)]
pub struct IndexBuildReport {
    pub record_count: u64,
    pub output_path: PathBuf,
    pub zst_size_bytes: u64,
    pub blake3_hex: String,
    pub pack_id: String,
}

/// Builds `torrents_index.db.zst` from a JacRed `FileDB` directory or JSON/JSONL file.
pub fn build_index_zst_from_jacred_filedb(
    input_path: &Path,
    output_zst: &Path,
    pack_id: &str,
    compression_level: i32,
) -> P2pResult<IndexBuildReport> {
    let mut records = Vec::new();
    collect_jacred_path(input_path, &mut records)?;
    build_zst_from_records(&records, output_zst, pack_id, compression_level)
}

/// Builds `torrents_index.db.zst` from a CSV/TSV tracker dump.
/// Supported columns (with or without header): `title,year,category,size,tracker,magnet_uri,added_at`
/// (or `infohash,title,year,category,size,tracker,magnet_uri,added_at`).
pub fn build_index_zst_from_csv(
    input_csv: &Path,
    output_zst: &Path,
    default_tracker: &str,
    pack_id: &str,
    compression_level: i32,
) -> P2pResult<IndexBuildReport> {
    let file = File::open(input_csv)?;
    let reader = BufReader::new(file);
    let mut records = Vec::new();
    let mut first = true;
    for line_res in reader.lines() {
        let line = line_res?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let delim = if trimmed.contains('\t') && !trimmed.contains("\",\"") {
            '\t'
        } else {
            ','
        };
        let cols = parse_csv_line(trimmed, delim);
        if first {
            first = false;
            if cols
                .first()
                .map(|c| {
                    let lc = c.to_ascii_lowercase();
                    lc == "title" || lc == "infohash" || lc == "hash" || lc == "name"
                })
                .unwrap_or(false)
            {
                continue;
            }
        }
        if let Some(meta) = csv_cols_to_meta(&cols, default_tracker) {
            records.push(meta);
        }
    }
    build_zst_from_records(&records, output_zst, pack_id, compression_level)
}

/// Builds `torrents_index.db.zst` from an XML tracker dump (`<torrent>...</torrent>` or `<item>...</item>`).
pub fn build_index_zst_from_xml(
    input_xml: &Path,
    output_zst: &Path,
    default_tracker: &str,
    pack_id: &str,
    compression_level: i32,
) -> P2pResult<IndexBuildReport> {
    let content = fs::read_to_string(input_xml)?;
    let mut records = Vec::new();
    for tag in ["torrent", "item"] {
        let open_pat = format!("<{tag}");
        let close_pat = format!("</{tag}>");
        let mut cursor = 0usize;
        while let Some(rel_start) = content[cursor..].find(&open_pat) {
            let start = cursor + rel_start;
            let Some(rel_end) = content[start..].find(&close_pat) else {
                break;
            };
            let block = &content[start..start + rel_end + close_pat.len()];
            cursor = start + rel_end + close_pat.len();
            if let Some(meta) = parse_xml_torrent_block(block, default_tracker) {
                records.push(meta);
            }
        }
        if !records.is_empty() {
            break;
        }
    }
    build_zst_from_records(&records, output_zst, pack_id, compression_level)
}

fn build_zst_from_records(
    records: &[FreshTorrentMeta],
    output_zst: &Path,
    pack_id: &str,
    compression_level: i32,
) -> P2pResult<IndexBuildReport> {
    let tmp_db_path = output_zst.with_extension("build.sqlite.tmp");
    if tmp_db_path.exists() {
        let _ = fs::remove_file(&tmp_db_path);
    }
    let db = IndexDb::open(&tmp_db_path)?;
    db.insert_verified_batch(records, pack_id)?;
    db.set_meta("pack_id", pack_id)?;
    db.set_meta("built_at", &Utc::now().timestamp().to_string())?;
    db.set_meta("epoch", "1")?;
    let (record_count, blake3_hex, zst_size_bytes) =
        db.export_zst_snapshot(output_zst, compression_level)?;
    drop(db);
    let _ = fs::remove_file(&tmp_db_path);
    for suffix in ["-wal", "-shm"] {
        let mut s = tmp_db_path.as_os_str().to_os_string();
        s.push(suffix);
        let _ = fs::remove_file(PathBuf::from(s));
    }
    Ok(IndexBuildReport {
        record_count,
        output_path: output_zst.to_path_buf(),
        zst_size_bytes,
        blake3_hex,
        pack_id: pack_id.to_string(),
    })
}

fn collect_jacred_path(path: &Path, out: &mut Vec<FreshTorrentMeta>) -> P2pResult<()> {
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let p = entry.path();
            if p.is_dir() {
                collect_jacred_path(&p, out)?;
            } else if p.is_file() {
                let _ = parse_jacred_file(&p, out);
            }
        }
        return Ok(());
    }
    parse_jacred_file(path, out)
}

fn parse_jacred_file(path: &Path, out: &mut Vec<FreshTorrentMeta>) -> P2pResult<()> {
    let text = fs::read_to_string(path)?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
        extract_jacred_json_value(&val, out);
        return Ok(());
    }
    // Fallback: JSON Lines (one JacRed torrent JSON object per line).
    for line in trimmed.lines() {
        if let Ok(val) = serde_json::from_str::<Value>(line.trim()) {
            extract_jacred_json_value(&val, out);
        }
    }
    Ok(())
}

fn extract_jacred_json_value(val: &Value, out: &mut Vec<FreshTorrentMeta>) {
    match val {
        Value::Array(arr) => {
            for item in arr {
                if let Some(meta) = jacred_obj_to_meta(item) {
                    out.push(meta);
                }
            }
        }
        Value::Object(map) => {
            if let Some(meta) = jacred_obj_to_meta(val) {
                out.push(meta);
                return;
            }
            // JacRed FileDB map format: { "key": { torrent_obj }, ... } or { "Results": [...] }
            for v in map.values() {
                extract_jacred_json_value(v, out);
            }
        }
        _ => {}
    }
}

fn jacred_obj_to_meta(val: &Value) -> Option<FreshTorrentMeta> {
    let obj = val.as_object()?;
    let title = get_str(obj, &["title", "name", "Title"])?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let mut magnet = get_str(obj, &["magnet", "magnet_uri", "MagnetUri"]).unwrap_or_default();
    let hash_field = get_str(obj, &["infohash", "hash", "InfoHash"]).unwrap_or_default();
    let infohash = if !hash_field.is_empty() {
        hash_field.to_ascii_lowercase()
    } else {
        extract_infohash_lossy(&magnet).unwrap_or_default()
    };
    if magnet.is_empty() && !infohash.is_empty() {
        magnet = format!("magnet:?xt=urn:btih:{infohash}");
    }
    if infohash.is_empty() || magnet.is_empty() {
        return None;
    }
    let year = obj
        .get("relased")
        .or_else(|| obj.get("year"))
        .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
        .and_then(|y| u16::try_from(y).ok())
        .filter(|&y| (1900..=2100).contains(&y));
    let category = infer_jacred_category(obj, &title);
    let size = obj
        .get("size")
        .or_else(|| obj.get("Size"))
        .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
        .unwrap_or(0);
    let tracker = get_str(obj, &["trackerName", "tracker", "Tracker"])
        .unwrap_or_else(|| "rutor".to_string());
    let added_at = obj
        .get("createTime")
        .or_else(|| obj.get("added_at"))
        .and_then(parse_timestamp_val)
        .unwrap_or(0);
    Some(FreshTorrentMeta {
        infohash,
        title,
        year,
        category,
        size,
        tracker,
        magnet_uri: magnet,
        added_at,
    })
}

fn infer_jacred_category(obj: &serde_json::Map<String, Value>, title: &str) -> TorrentCategory {
    if let Some(cat) = get_str(obj, &["category", "type"]) {
        let parsed = TorrentCategory::from_str_lossy(&cat);
        if parsed != TorrentCategory::Other {
            return parsed;
        }
    }
    if let Some(arr) = obj.get("types").and_then(Value::as_array) {
        for v in arr {
            if let Some(s) = v.as_str() {
                let parsed = TorrentCategory::from_str_lossy(s);
                if parsed != TorrentCategory::Other {
                    return parsed;
                }
            }
        }
    }
    TorrentCategory::from_str_lossy(title)
}

fn csv_cols_to_meta(cols: &[String], default_tracker: &str) -> Option<FreshTorrentMeta> {
    if cols.len() < 6 {
        return None;
    }
    let has_explicit_hash = cols.len() >= 8 && (cols[0].len() == 40 || cols[0].len() == 32);
    let off = usize::from(has_explicit_hash);
    let title = cols.get(off)?.trim().to_string();
    let year = cols.get(off + 1).and_then(|s| s.trim().parse::<u16>().ok());
    let category = cols
        .get(off + 2)
        .map(|s| TorrentCategory::from_str_lossy(s))
        .unwrap_or(TorrentCategory::Other);
    let size = cols
        .get(off + 3)
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let tracker = cols
        .get(off + 4)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(default_tracker)
        .to_string();
    let magnet_uri = cols.get(off + 5)?.trim().to_string();
    let added_at = cols
        .get(off + 6)
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(0);
    let infohash = if has_explicit_hash {
        cols[0].trim().to_ascii_lowercase()
    } else {
        extract_infohash_lossy(&magnet_uri)?
    };
    Some(FreshTorrentMeta {
        infohash,
        title,
        year,
        category,
        size,
        tracker,
        magnet_uri,
        added_at,
    })
}

fn parse_xml_torrent_block(block: &str, default_tracker: &str) -> Option<FreshTorrentMeta> {
    let title = extract_xml_tag(block, "title")?;
    let mut magnet = extract_xml_tag(block, "magnet")
        .or_else(|| extract_xml_tag(block, "magnet_uri"))
        .unwrap_or_default();
    let hash = extract_xml_tag(block, "hash")
        .or_else(|| extract_xml_tag(block, "infohash"))
        .or_else(|| extract_xml_attr(block, "hash"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    let infohash = if !hash.is_empty() {
        hash
    } else {
        extract_infohash_lossy(&magnet)?
    };
    if magnet.is_empty() {
        magnet = format!("magnet:?xt=urn:btih:{infohash}");
    }
    let year = extract_xml_tag(block, "year").and_then(|s| s.parse::<u16>().ok());
    let category = extract_xml_tag(block, "category")
        .or_else(|| extract_xml_tag(block, "forum"))
        .map(|s| TorrentCategory::from_str_lossy(&s))
        .unwrap_or_else(|| TorrentCategory::from_str_lossy(&title));
    let size = extract_xml_tag(block, "size")
        .or_else(|| extract_xml_attr(block, "size"))
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let tracker = extract_xml_tag(block, "tracker").unwrap_or_else(|| default_tracker.to_string());
    let added_at = extract_xml_tag(block, "added_at")
        .or_else(|| extract_xml_tag(block, "date"))
        .and_then(|s| s.parse::<i64>().ok().or_else(|| parse_iso_ts(&s)))
        .unwrap_or(0);
    Some(FreshTorrentMeta {
        infohash,
        title,
        year,
        category,
        size,
        tracker,
        magnet_uri: magnet,
        added_at,
    })
}

fn extract_xml_tag(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = block.find(&open)? + open.len();
    let end = start + block[start..].find(&close)?;
    let raw = block[start..end].trim();
    let stripped = raw
        .strip_prefix("<![CDATA[")
        .and_then(|s| s.strip_suffix("]]>"))
        .unwrap_or(raw)
        .trim();
    if stripped.is_empty() {
        None
    } else {
        Some(decode_xml_entities(stripped))
    }
}

fn extract_xml_attr(block: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    let start = block.find(&needle)? + needle.len();
    let end = start + block[start..].find('"')?;
    Some(block[start..end].trim().to_string())
}

fn decode_xml_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn parse_csv_line(line: &str, delim: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            if in_quotes && chars.peek() == Some(&'"') {
                cur.push('"');
                let _ = chars.next();
            } else {
                in_quotes = !in_quotes;
            }
        } else if c == delim && !in_quotes {
            out.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    out.push(cur.trim().to_string());
    out
}

fn get_str(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(Value::as_str) {
            if !s.trim().is_empty() {
                return Some(s.to_string());
            }
        }
    }
    None
}

fn parse_timestamp_val(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok().or_else(|| parse_iso_ts(s))))
}

fn parse_iso_ts(s: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(s).ok().map(|dt| dt.timestamp())
}

pub fn validate_builder_input(path: &Path) -> P2pResult<()> {
    if !path.exists() {
        return Err(P2pError::NotFound(format!(
            "input dump path does not exist: {}",
            path.display()
        )));
    }
    Ok(())
}
