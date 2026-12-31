//! Lightweight pure-Rust `.torrent` bencode metadata parser.
//! Extracts torrent display name, total size, file list, quality/HDR tags,
//! and cleaned title/year without importing `.torrent` into MatriX.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedTorrentMeta {
    pub raw_name: String,
    pub title: String,
    pub year: i64,
    pub media_type: String,
    pub quality: String,
    pub hdr: String,
    pub size_gb: f64,
    pub files: Vec<String>,
}

enum BVal<'a> {
    Int(i64),
    Bytes(&'a [u8]),
    List(Vec<BVal<'a>>),
    Dict(Vec<(&'a [u8], BVal<'a>)>),
}

impl<'a> BVal<'a> {
    fn dict_get(&self, key: &[u8]) -> Option<&BVal<'a>> {
        if let BVal::Dict(entries) = self {
            for (k, v) in entries {
                if *k == key {
                    return Some(v);
                }
            }
        }
        None
    }

    fn as_str(&self) -> Option<String> {
        match self {
            BVal::Bytes(b) => Some(String::from_utf8_lossy(b).trim().to_string()),
            _ => None,
        }
    }

    fn as_int(&self) -> Option<i64> {
        match self {
            BVal::Int(n) => Some(*n),
            _ => None,
        }
    }
}

fn parse_bencode<'a>(data: &'a [u8], pos: &mut usize, depth: usize) -> Option<BVal<'a>> {
    if depth > 24 || *pos >= data.len() {
        return None;
    }
    match data[*pos] {
        b'i' => {
            *pos += 1;
            let start = *pos;
            while *pos < data.len() && data[*pos] != b'e' {
                *pos += 1;
            }
            if *pos >= data.len() {
                return None;
            }
            let num = std::str::from_utf8(&data[start..*pos]).ok()?.parse::<i64>().ok()?;
            *pos += 1;
            Some(BVal::Int(num))
        }
        b'l' => {
            *pos += 1;
            let mut items = Vec::new();
            while *pos < data.len() && data[*pos] != b'e' {
                items.push(parse_bencode(data, pos, depth + 1)?);
            }
            if *pos >= data.len() {
                return None;
            }
            *pos += 1;
            Some(BVal::List(items))
        }
        b'd' => {
            *pos += 1;
            let mut entries = Vec::new();
            while *pos < data.len() && data[*pos] != b'e' {
                let key = match parse_bencode(data, pos, depth + 1)? {
                    BVal::Bytes(b) => b,
                    _ => return None,
                };
                let val = parse_bencode(data, pos, depth + 1)?;
                entries.push((key, val));
            }
            if *pos >= data.len() {
                return None;
            }
            *pos += 1;
            Some(BVal::Dict(entries))
        }
        b'0'..=b'9' => {
            let start = *pos;
            while *pos < data.len() && data[*pos] != b':' {
                *pos += 1;
            }
            if *pos >= data.len() {
                return None;
            }
            let len = std::str::from_utf8(&data[start..*pos]).ok()?.parse::<usize>().ok()?;
            *pos += 1;
            let end = pos.checked_add(len)?;
            if end > data.len() {
                return None;
            }
            let slice = &data[*pos..end];
            *pos = end;
            Some(BVal::Bytes(slice))
        }
        _ => None,
    }
}

pub fn parse_torrent_bytes(bytes: &[u8]) -> Option<ParsedTorrentMeta> {
    let mut pos = 0;
    let root = parse_bencode(bytes, &mut pos, 0)?;
    let info = root.dict_get(b"info")?;

    let raw_name = info
        .dict_get(b"name.utf-8")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| info.dict_get(b"name").and_then(|v| v.as_str()))
        .unwrap_or_default();

    let mut total_bytes: u64 = 0;
    let mut files: Vec<String> = Vec::new();

    if let Some(BVal::List(file_list)) = info.dict_get(b"files") {
        for item in file_list {
            if let Some(len) = item.dict_get(b"length").and_then(|v| v.as_int()) {
                total_bytes = total_bytes.saturating_add(len.max(0) as u64);
            }
            if files.len() < 24 {
                let path_val = item.dict_get(b"path.utf-8").or_else(|| item.dict_get(b"path"));
                if let Some(BVal::List(parts)) = path_val {
                    let joined: Vec<String> = parts.iter().filter_map(|p| p.as_str()).collect();
                    if !joined.is_empty() {
                        files.push(joined.join("/"));
                    }
                }
            }
        }
    } else if let Some(len) = info.dict_get(b"length").and_then(|v| v.as_int()) {
        total_bytes = len.max(0) as u64;
        if !raw_name.is_empty() {
            files.push(raw_name.clone());
        }
    }

    if raw_name.trim().is_empty() && files.is_empty() {
        return None;
    }
    let fallback_name = if raw_name.trim().is_empty() {
        files.first().cloned().unwrap_or_else(|| "Без названия".to_string())
    } else {
        raw_name.clone()
    };

    let (clean, year_opt) = torrserver_core::clean_media_title(&fallback_name);
    let title = if clean.trim().is_empty() {
        fallback_name.clone()
    } else {
        clean
    };
    let lower = fallback_name.to_lowercase();
    let quality = if lower.contains("2160p") || lower.contains("4k") || lower.contains("uhd") {
        "2160p"
    } else if lower.contains("1080p") {
        "1080p"
    } else if lower.contains("720p") {
        "720p"
    } else {
        "HD"
    };
    let hdr = if lower.contains("dv") || lower.contains("dolby vision") {
        "DV"
    } else if lower.contains("hdr") {
        "HDR10"
    } else {
        "SDR"
    };
    let media_type = if lower.contains("s0")
        || lower.contains("сезон")
        || lower.contains("season")
        || files.iter().filter(|f| f.ends_with(".mkv") || f.ends_with(".mp4") || f.ends_with(".avi")).count() > 2
    {
        "Сериал"
    } else {
        "Фильм"
    };
    let size_gb = ((total_bytes as f64 / (1024.0 * 1024.0 * 1024.0)) * 100.0).round() / 100.0;

    Some(ParsedTorrentMeta {
        raw_name: fallback_name,
        title,
        year: year_opt.unwrap_or(0) as i64,
        media_type: media_type.to_string(),
        quality: quality.to_string(),
        hdr: hdr.to_string(),
        size_gb,
        files,
    })
}
