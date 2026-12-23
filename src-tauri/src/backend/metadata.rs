//! Metadata settings, poster cache maintenance, local API-key status, and live keyless cascade probe.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use torrserver_core::metadata_settings::MetadataSettings;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetadataCacheStats {
    pub files_count: usize,
    pub size_bytes: u64,
    pub size_text: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetadataKeysStatus {
    pub has_kp_key: bool,
    pub has_tmdb_key: bool,
    pub kp_masked: String,
    pub tmdb_masked: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetadataProbeResult {
    pub title: String,
    pub source: String,
    pub year: Option<u16>,
    pub rating: String,
    pub description: String,
    pub latency_ms: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LocalMetadataKeys {
    #[serde(default)]
    kinopoisk_api_key: String,
    #[serde(default)]
    tmdb_api_key: String,
}

fn metadata_settings_path(userdata_dir: &Path) -> PathBuf {
    userdata_dir.join("metadata_settings.json")
}

fn metadata_keys_path(userdata_dir: &Path) -> PathBuf {
    userdata_dir.join("metadata_keys.local.json")
}

fn poster_cache_dir(userdata_dir: &Path) -> PathBuf {
    userdata_dir.join("cache").join("posters")
}

fn atomic_write_bytes(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, data).map_err(|e| format!("Write temp failed {}: {e}", tmp.display()))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path).map_err(|e| format!("Rename failed {}: {e}", path.display()))
}

pub fn load_metadata_settings(userdata_dir: &Path) -> MetadataSettings {
    let path = metadata_settings_path(userdata_dir);
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<MetadataSettings>(&raw) {
            return cfg;
        }
    }
    // Compatibility fallback from unified `settings.json`
    if let Ok(raw) = fs::read_to_string(userdata_dir.join("settings.json")) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            if let Some(meta_val) = val.get("metadata").or_else(|| val.get("portable").and_then(|p| p.get("metadata"))) {
                if let Ok(cfg) = serde_json::from_value::<MetadataSettings>(meta_val.clone()) {
                    return cfg;
                }
            }
        }
    }
    MetadataSettings::default()
}

pub fn save_metadata_settings(userdata_dir: &Path, cfg: &MetadataSettings) -> Result<(), String> {
    let encoded = serde_json::to_vec_pretty(cfg).map_err(|e| format!("Serialize error: {e}"))?;
    atomic_write_bytes(&metadata_settings_path(userdata_dir), &encoded)?;

    // Keep portable `settings.json` copy synchronized if file exists
    let settings_path = userdata_dir.join("settings.json");
    if let Ok(raw) = fs::read_to_string(&settings_path) {
        if let Ok(mut root) = serde_json::from_str::<Value>(&raw) {
            if let Some(obj) = root.as_object_mut() {
                if let Ok(meta_val) = serde_json::to_value(cfg) {
                    obj.insert("metadata".to_string(), meta_val);
                    if let Ok(next_bytes) = serde_json::to_vec_pretty(&root) {
                        let _ = atomic_write_bytes(&settings_path, &next_bytes);
                    }
                }
            }
        }
    }
    Ok(())
}

fn format_bytes_ru(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} Б")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} КБ", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} МБ", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn walk_dir_stats(dir: &Path) -> (usize, u64) {
    let mut files = 0usize;
    let mut bytes = 0u64;
    let Ok(rd) = fs::read_dir(dir) else {
        return (0, 0);
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let (f, b) = walk_dir_stats(&p);
            files += f;
            bytes += b;
        } else if p.is_file() {
            files += 1;
            bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
        }
    }
    (files, bytes)
}

pub fn get_cache_stats(userdata_dir: &Path) -> MetadataCacheStats {
    let dir = poster_cache_dir(userdata_dir);
    let (files_count, size_bytes) = walk_dir_stats(&dir);
    MetadataCacheStats {
        files_count,
        size_bytes,
        size_text: format!("{} ({} файл.)", format_bytes_ru(size_bytes), files_count),
        path: dir.to_string_lossy().to_string(),
    }
}

pub fn clear_cache(userdata_dir: &Path) -> Result<MetadataCacheStats, String> {
    let dir = poster_cache_dir(userdata_dir);
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| format!("Не удалось очистить кеш постеров: {e}"))?;
    }
    let _ = fs::create_dir_all(&dir);
    Ok(get_cache_stats(userdata_dir))
}

fn mask_secret(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 6 {
        return "••••••".to_string();
    }
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("••••{tail}")
}

pub fn read_local_keys(userdata_dir: &Path) -> (String, String) {
    let path = metadata_keys_path(userdata_dir);
    let keys: LocalMetadataKeys = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    (keys.kinopoisk_api_key.trim().to_string(), keys.tmdb_api_key.trim().to_string())
}

pub fn get_keys_status(userdata_dir: &Path) -> MetadataKeysStatus {
    let path = metadata_keys_path(userdata_dir);
    let keys: LocalMetadataKeys = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    MetadataKeysStatus {
        has_kp_key: !keys.kinopoisk_api_key.trim().is_empty(),
        has_tmdb_key: !keys.tmdb_api_key.trim().is_empty(),
        kp_masked: mask_secret(&keys.kinopoisk_api_key),
        tmdb_masked: mask_secret(&keys.tmdb_api_key),
    }
}

pub fn save_keys(
    userdata_dir: &Path,
    kinopoisk_api_key: Option<String>,
    tmdb_api_key: Option<String>,
) -> Result<MetadataKeysStatus, String> {
    let path = metadata_keys_path(userdata_dir);
    let mut keys: LocalMetadataKeys = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if let Some(kp) = kinopoisk_api_key {
        keys.kinopoisk_api_key = kp.trim().to_string();
    }
    if let Some(tmdb) = tmdb_api_key {
        keys.tmdb_api_key = tmdb.trim().to_string();
    }
    let bytes = serde_json::to_vec_pretty(&keys).map_err(|e| e.to_string())?;
    atomic_write_bytes(&path, &bytes)?;
    Ok(get_keys_status(userdata_dir))
}

pub async fn probe_metadata_cascade(http: &Client, query: &str) -> MetadataProbeResult {
    let (clean, year_opt) = torrserver_core::clean_media_title(query.trim());
    let term = if clean.is_empty() { query.trim().to_string() } else { clean };
    if term.is_empty() {
        return MetadataProbeResult {
            title: String::new(),
            source: "—".to_string(),
            year: None,
            rating: "—".to_string(),
            description: String::new(),
            latency_ms: 0,
            error: Some("Введите название фильма или сериала".to_string()),
        };
    }

    let t0 = Instant::now();
    // 1. Keyless Apple iTunes RU probe
    if let Ok(mut u) = url::Url::parse("https://itunes.apple.com/search") {
        u.query_pairs_mut()
            .append_pair("term", &term)
            .append_pair("country", "ru")
            .append_pair("media", "movie")
            .append_pair("limit", "1");
        if let Ok(resp) = http.get(u).timeout(Duration::from_secs(6)).send().await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    if let Some(item) = val.get("results").and_then(|r| r.as_array()).and_then(|a| a.first()) {
                        let name = item.get("trackName").and_then(|v| v.as_str()).unwrap_or(&term).to_string();
                        let desc = item
                            .get("longDescription")
                            .or_else(|| item.get("shortDescription"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .chars()
                            .take(260)
                            .collect::<String>();
                        let rel_year = item
                            .get("releaseDate")
                            .and_then(|v| v.as_str())
                            .and_then(|s| s.get(0..4))
                            .and_then(|y| y.parse::<u16>().ok())
                            .or(year_opt);
                        return MetadataProbeResult {
                            title: name,
                            source: "Apple iTunes RU".to_string(),
                            year: rel_year,
                            rating: "—".to_string(),
                            description: desc,
                            latency_ms: t0.elapsed().as_millis() as u64,
                            error: None,
                        };
                    }
                }
            }
        }
    }

    // 2. Fallback: keyless TVMaze probe (great for series)
    if let Ok(mut u) = url::Url::parse("https://api.tvmaze.com/singlesearch/shows") {
        u.query_pairs_mut().append_pair("q", &term);
        if let Ok(resp) = http.get(u).timeout(Duration::from_secs(6)).send().await {
            if resp.status().is_success() {
                if let Ok(item) = resp.json::<Value>().await {
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or(&term).to_string();
                    let rel_year = item
                        .get("premiered")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.get(0..4))
                        .and_then(|y| y.parse::<u16>().ok())
                        .or(year_opt);
                    let rating = item
                        .get("rating")
                        .and_then(|r| r.get("average"))
                        .and_then(|v| v.as_f64())
                        .map(|r| format!("{r:.1}"))
                        .unwrap_or_else(|| "—".to_string());
                    let desc = item
                        .get("summary")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .chars()
                        .take(260)
                        .collect::<String>();
                    return MetadataProbeResult {
                        title: name,
                        source: "TVMaze".to_string(),
                        year: rel_year,
                        rating,
                        description: desc,
                        latency_ms: t0.elapsed().as_millis() as u64,
                        error: None,
                    };
                }
            }
        }
    }

    MetadataProbeResult {
        title: term,
        source: "Не найдено".to_string(),
        year: year_opt,
        rating: "—".to_string(),
        description: String::new(),
        latency_ms: t0.elapsed().as_millis() as u64,
        error: Some("Ни Apple iTunes RU, ни TVMaze не вернули совпадений.".to_string()),
    }
}
