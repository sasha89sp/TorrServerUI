//! Atomic persistence & probes for Modules 2-4: Search, Engine/Players, and Downloads/Lampa.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use torrserver_core::settings::{EngineSettings, PlayerSettings, SearchSettings};

fn default_true() -> bool {
    true
}
fn default_top_play_mode() -> String {
    "auto".to_string()
}
fn default_top_release_profile() -> String {
    "auto".to_string()
}
fn default_player_fallback_mode() -> String {
    "builtin_hls".to_string()
}
fn default_builtin_player_engine() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchSettingsExt {
    #[serde(flatten)]
    pub base: SearchSettings,
    #[serde(default)]
    pub smart_omnibox_enabled: bool,
    #[serde(default = "default_top_play_mode")]
    pub top_play_mode: String,
    #[serde(default = "default_top_release_profile")]
    pub top_release_profile: String,
}

impl Default for SearchSettingsExt {
    fn default() -> Self {
        Self {
            base: SearchSettings::default(),
            smart_omnibox_enabled: false,
            top_play_mode: default_top_play_mode(),
            top_release_profile: default_top_release_profile(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerSettingsExt {
    #[serde(flatten)]
    pub base: PlayerSettings,
    #[serde(default = "default_player_fallback_mode")]
    pub player_fallback_mode: String,
    #[serde(default = "default_builtin_player_engine")]
    pub builtin_player_engine: String,
    #[serde(default = "default_true")]
    pub auto_pick_single_file: bool,
    #[serde(default = "default_true")]
    pub startup_status_hints: bool,
}

impl Default for PlayerSettingsExt {
    fn default() -> Self {
        Self {
            base: PlayerSettings::default(),
            player_fallback_mode: default_player_fallback_mode(),
            builtin_player_engine: default_builtin_player_engine(),
            auto_pick_single_file: true,
            startup_status_hints: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineSettingsExt {
    #[serde(flatten)]
    pub base: EngineSettings,
    #[serde(default)]
    pub idle_autostop_mins: u32,
    #[serde(default)]
    pub wake_on_lan_request: bool,
    #[serde(default)]
    pub auto_drop_cache_after_stream: bool,
}

impl Default for EngineSettingsExt {
    fn default() -> Self {
        Self {
            base: EngineSettings::default(),
            idle_autostop_mins: 0,
            wake_on_lan_request: false,
            auto_drop_cache_after_stream: false,
        }
    }
}

impl EngineSettingsExt {
    pub fn normalized(mut self) -> Self {
        self.base = self.base.normalized();
        if self.idle_autostop_mins > 0 {
            self.idle_autostop_mins = self.idle_autostop_mins.clamp(5, 1440);
        }
        self
    }
}

const AUTO_JACRED_CHECK_LIST: &[(&str, &str)] = &[
    ("https://jac.red", ""),
    ("https://ru.jac.black", ""),
    ("https://ru.jacred.stream", "pp"),
    ("https://jacred.su", ""),
    ("https://jr.maxvol.pro", ""),
    ("https://jacred.viewbox.dev", "viewbox"),
    ("https://jac.black", ""),
    ("https://jac-red.ru", ""),
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LocalSearchSecrets {
    #[serde(default)]
    jacred_api_key: String,
    #[serde(default)]
    rutracker_cookie: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchSecretsStatus {
    pub has_jacred_api_key: bool,
    pub has_rutracker_cookie: bool,
    pub jacred_masked: String,
    pub cookie_masked: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JacRedProbeResult {
    pub ok: bool,
    pub mirror: String,
    pub hits: usize,
    pub latency_ms: u64,
    pub message: String,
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

pub fn load_section<T: DeserializeOwned + Default>(
    userdata_dir: &Path,
    file_name: &str,
    settings_key: &str,
) -> T {
    let direct = userdata_dir.join(file_name);
    if let Ok(raw) = fs::read_to_string(&direct) {
        if let Ok(parsed) = serde_json::from_str::<T>(&raw) {
            return parsed;
        }
    }
    if let Ok(raw) = fs::read_to_string(userdata_dir.join("settings.json")) {
        if let Ok(root) = serde_json::from_str::<Value>(&raw) {
            if let Some(val) = root.get(settings_key) {
                if let Ok(parsed) = serde_json::from_value::<T>(val.clone()) {
                    return parsed;
                }
            }
        }
    }
    T::default()
}

pub fn save_section<T: Serialize>(
    userdata_dir: &Path,
    file_name: &str,
    settings_key: &str,
    cfg: &T,
) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(cfg).map_err(|e| format!("Serialize error: {e}"))?;
    atomic_write_bytes(&userdata_dir.join(file_name), &bytes)?;

    let settings_path = userdata_dir.join("settings.json");
    if let Ok(raw) = fs::read_to_string(&settings_path) {
        if let Ok(mut root) = serde_json::from_str::<Value>(&raw) {
            if let Some(obj) = root.as_object_mut() {
                if let Ok(val) = serde_json::to_value(cfg) {
                    obj.insert(settings_key.to_string(), val);
                    if let Ok(next_bytes) = serde_json::to_vec_pretty(&root) {
                        let _ = atomic_write_bytes(&settings_path, &next_bytes);
                    }
                }
            }
        }
    }
    Ok(())
}

fn mask_secret(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = t.chars().collect();
    if chars.len() <= 6 {
        return "••••••".to_string();
    }
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("••••{tail}")
}

pub fn get_search_secrets_status(userdata_dir: &Path) -> SearchSecretsStatus {
    let path = userdata_dir.join("search_keys.local.json");
    let data: LocalSearchSecrets = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    SearchSecretsStatus {
        has_jacred_api_key: !data.jacred_api_key.trim().is_empty(),
        has_rutracker_cookie: !data.rutracker_cookie.trim().is_empty(),
        jacred_masked: mask_secret(&data.jacred_api_key),
        cookie_masked: mask_secret(&data.rutracker_cookie),
    }
}

pub fn save_search_secrets(
    userdata_dir: &Path,
    jacred_api_key: Option<String>,
    rutracker_cookie: Option<String>,
) -> Result<SearchSecretsStatus, String> {
    let path = userdata_dir.join("search_keys.local.json");
    let mut data: LocalSearchSecrets = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if let Some(k) = jacred_api_key {
        data.jacred_api_key = k.trim().to_string();
    }
    if let Some(c) = rutracker_cookie {
        data.rutracker_cookie = c.trim().to_string();
    }
    let bytes = serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?;
    atomic_write_bytes(&path, &bytes)?;
    Ok(get_search_secrets_status(userdata_dir))
}

pub async fn probe_jacred_mirrors(
    http: &Client,
    raw_url: &str,
    api_key: Option<&str>,
) -> JacRedProbeResult {
    let cleaned = raw_url.trim();
    let targets: Vec<(String, String)> = if cleaned.is_empty() || cleaned.eq_ignore_ascii_case("auto") {
        AUTO_JACRED_CHECK_LIST
            .iter()
            .map(|(u, k)| ((*u).to_string(), api_key.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(*k).to_string()))
            .collect()
    } else {
        cleaned
            .split(',')
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
            .map(|u| {
                let k = api_key
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .unwrap_or_else(|| {
                        if u.contains("jacred.stream") {
                            "pp".to_string()
                        } else if u.contains("viewbox.dev") {
                            "viewbox".to_string()
                        } else {
                            String::new()
                        }
                    });
                (u, k)
            })
            .collect()
    };

    if targets.is_empty() {
        return JacRedProbeResult {
            ok: false,
            mirror: cleaned.to_string(),
            hits: 0,
            latency_ms: 0,
            message: "Укажите корректный URL зеркала JacRed или «auto»".to_string(),
        };
    }

    let mut last_err = String::new();
    for (mirror, eff_key) in targets {
        let t0 = Instant::now();
        let Ok(mut u) = url::Url::parse(&format!("{mirror}/api/v1.0/torrents")) else {
            continue;
        };
        u.query_pairs_mut().append_pair("search", "matrix");
        if !eff_key.is_empty() {
            u.query_pairs_mut().append_pair("apikey", &eff_key);
        }
        match http.get(u).timeout(Duration::from_secs(6)).send().await {
            Ok(resp) if resp.status().is_success() => {
                let ms = t0.elapsed().as_millis() as u64;
                let hits = resp
                    .json::<Value>()
                    .await
                    .ok()
                    .and_then(|v| {
                        v.get("Results")
                            .and_then(|a| a.as_array())
                            .or_else(|| v.as_array())
                            .map(|a| a.len())
                    })
                    .unwrap_or(0);
                return JacRedProbeResult {
                    ok: true,
                    mirror: mirror.clone(),
                    hits,
                    latency_ms: ms,
                    message: format!("Доступно {mirror} ({ms} мс, ответов: {hits})"),
                };
            }
            Ok(resp) => last_err = format!("{mirror}: HTTP {}", resp.status()),
            Err(err) => last_err = format!("{mirror}: {err}"),
        }
    }

    JacRedProbeResult {
        ok: false,
        mirror: cleaned.to_string(),
        hits: 0,
        latency_ms: 0,
        message: if last_err.is_empty() {
            "Зеркала JacRed не ответили".to_string()
        } else {
            last_err
        },
    }
}

pub async fn push_matrix_settings(
    http: &Client,
    base_url: &str,
    cfg: &EngineSettings,
) -> Result<String, String> {
    let endpoint = format!("{}/settings", base_url.trim_end_matches('/'));
    let sets = json!({
        "CacheSize": (cfg.cache_size_mb as u64) * 1024 * 1024,
        "PreloadCache": cfg.preload_pct,
        "ReaderReadAHead": cfg.readahead_pct,
        "ConnectionsLimit": cfg.connections_limit,
        "UseDisk": cfg.use_disk_cache,
        "EnableIPv6": cfg.ipv6,
        "EnableDLNA": cfg.dlna,
        "EnableRutorSearch": cfg.rutor_search,
    });
    let resp = http
        .post(&endpoint)
        .json(&json!({ "action": "set", "sets": sets }))
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .map_err(|e| format!("Ошибка отправки настроек MatriX: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("MatriX /settings вернул HTTP {}", resp.status()));
    }
    Ok(format!("Настройки применены в MatriX ({} МБ RAM)", cfg.cache_size_mb))
}

pub async fn drop_matrix_cache(http: &Client, base_url: &str) -> Result<String, String> {
    let endpoint = format!("{}/cache", base_url.trim_end_matches('/'));
    let resp = http
        .post(&endpoint)
        .json(&json!({ "action": "drop" }))
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .map_err(|e| format!("Ошибка сброса кеша MatriX: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("MatriX /cache вернул HTTP {}", resp.status()));
    }
    Ok("Кеш RAM в MatriX сброшен".to_string())
}
