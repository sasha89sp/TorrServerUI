//! YouTube routing policy (`auto` | `direct` | `vpn_only`), per-profile bot-check cooldown,
//! and deduplicated notifications for `Hum` and `LibreGet`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::backend::activity::emit_activity;
use crate::backend::vpn_failover::emit_app_notification;
use crate::backend::vpn_state::load_tauri_vpn_settings;

pub const YOUTUBE_VPN_COOLDOWN: Duration = Duration::from_secs(15 * 60);
const YOUTUBE_ALERT_DEDUP: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Clone)]
pub struct YoutubeRoutePlan {
    pub clients: Vec<(String, Client, Option<String>)>,
    pub mode: String,
    pub profile_id: String,
    pub profile_name: String,
    pub cooldown_active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct YoutubeBotAlertPayload {
    pub module: String,
    pub mode: String,
    pub profile_id: String,
    pub profile_name: String,
    pub fell_back_direct: bool,
    pub title: String,
    pub message: String,
    pub snooze_key: String,
}

static COOLDOWN_MAP: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
static ALERT_DEDUP_MAP: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();

pub fn normalize_youtube_route_mode(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "direct" => "direct".to_string(),
        "vpn_only" | "vpn" | "proxy_only" => "vpn_only".to_string(),
        _ => "auto".to_string(),
    }
}

pub fn active_vpn_profile_info(userdata_dir: &Path) -> (String, String) {
    let cfg = load_tauri_vpn_settings(userdata_dir);
    let pid = if !cfg.base.active_config_id.trim().is_empty() {
        cfg.base.active_config_id.clone()
    } else if !cfg.last_working_config_id.trim().is_empty() {
        cfg.last_working_config_id.clone()
    } else {
        "default_awg".to_string()
    };
    let name = cfg
        .base
        .configs_meta
        .iter()
        .find(|m| m.id == pid)
        .map(|m| m.name.clone())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "AWG".to_string());
    (pid, name)
}

pub fn is_youtube_url(raw_url: &str) -> bool {
    let low = raw_url.to_ascii_lowercase();
    low.contains("youtube.com/") || low.contains("youtu.be/") || low.contains("googlevideo.com/")
}

pub fn is_youtube_vpn_cooled_down(profile_id: &str) -> bool {
    let map = COOLDOWN_MAP.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut guard) = map.lock() else { return false; };
    let now = Instant::now();
    guard.retain(|_, until| *until > now);
    guard.contains_key(profile_id)
}

pub fn record_youtube_bot_check(profile_id: &str) {
    let map = COOLDOWN_MAP.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = map.lock() {
        guard.insert(profile_id.to_string(), Instant::now() + YOUTUBE_VPN_COOLDOWN);
    }
}

pub fn reset_youtube_vpn_cooldown() {
    if let Some(map) = COOLDOWN_MAP.get() {
        if let Ok(mut guard) = map.lock() {
            guard.clear();
        }
    }
    if let Some(map) = ALERT_DEDUP_MAP.get() {
        if let Ok(mut guard) = map.lock() {
            guard.clear();
        }
    }
}

/// Orders `(label, client, proxy_url)` for YouTube requests according to `youtube_route_mode`
/// and active 15-minute bot-check cooldown on the current VPN profile.
pub fn order_youtube_clients(
    userdata_dir: &Path,
    clients: &[(String, Client, Option<String>)],
) -> YoutubeRoutePlan {
    order_youtube_clients_for(userdata_dir, "hum", clients)
}

pub fn order_youtube_clients_for(
    userdata_dir: &Path,
    module: &str,
    clients: &[(String, Client, Option<String>)],
) -> YoutubeRoutePlan {
    let cfg = load_tauri_vpn_settings(userdata_dir);
    let mod_mode = crate::backend::module_vpn::load_module_vpn_mode(userdata_dir, module);
    let mode = match mod_mode.as_str() {
        "direct" => "direct".to_string(),
        "vpn" => "vpn_only".to_string(),
        _ => normalize_youtube_route_mode(&cfg.youtube_route_mode),
    };
    let (profile_id, profile_name) = active_vpn_profile_info(userdata_dir);

    let is_direct = |lbl: &str| lbl == "Прямое" || lbl.eq_ignore_ascii_case("direct");
    let has_non_tor_proxy = clients
        .iter()
        .any(|(lbl, _, _)| !is_direct(lbl) && !lbl.eq_ignore_ascii_case("Tor") && !lbl.eq_ignore_ascii_case("Tor(ext)"));
    let base: Vec<(String, Client, Option<String>)> = clients
        .iter()
        .filter(|(lbl, _, _)| {
            !has_non_tor_proxy
                || (!lbl.eq_ignore_ascii_case("Tor") && !lbl.eq_ignore_ascii_case("Tor(ext)"))
        })
        .cloned()
        .collect();

    let cooldown_active = mode == "auto" && is_youtube_vpn_cooled_down(&profile_id);

    let ordered = match mode.as_str() {
        "direct" => base.into_iter().filter(|(lbl, _, _)| is_direct(lbl)).collect(),
        "vpn_only" => base.into_iter().filter(|(lbl, _, _)| !is_direct(lbl)).collect(),
        _ => {
            if cooldown_active {
                let mut direct_part = Vec::new();
                let mut proxy_part = Vec::new();
                for item in base {
                    if is_direct(&item.0) {
                        direct_part.push(item);
                    } else {
                        proxy_part.push(item);
                    }
                }
                direct_part.extend(proxy_part);
                direct_part
            } else {
                base
            }
        }
    };

    YoutubeRoutePlan {
        clients: ordered,
        mode,
        profile_id,
        profile_name,
        cooldown_active,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn maybe_emit_youtube_bot_notice(
    app_opt: Option<&AppHandle>,
    userdata_dir: &Path,
    module: &str,
    profile_id: &str,
    profile_name: &str,
    mode: &str,
    fell_back_direct: bool,
) {
    let dedup_key = format!("{profile_id}|{mode}|{}", u8::from(fell_back_direct));
    let allowed = {
        let map = ALERT_DEDUP_MAP.get_or_init(|| Mutex::new(HashMap::new()));
        let Ok(mut guard) = map.lock() else { return; };
        let now = Instant::now();
        guard.retain(|_, until| *until > now);
        if guard.contains_key(&dedup_key) {
            false
        } else {
            guard.insert(dedup_key.clone(), now + YOUTUBE_ALERT_DEDUP);
            true
        }
    };
    if !allowed {
        return;
    }

    let label = if profile_name.trim().is_empty() { "AWG" } else { profile_name.trim() };
    let (title, message) = if fell_back_direct {
        (
            "YouTube ограничил узел VPN".to_string(),
            format!(
                "Узел VPN ({label}) запросил проверку на бота. Поток запущен напрямую — VPN для остального работает. При желании смените узел VPN."
            ),
        )
    } else if mode == "vpn_only" {
        (
            "YouTube запросил проверку на бота".to_string(),
            format!(
                "На текущем IP ({label}) YouTube требует проверку. Смените профиль VPN или выберите режим «Авто / Напрямую»."
            ),
        )
    } else {
        (
            "YouTube запросил проверку на бота".to_string(),
            "YouTube требует проверку на текущем IP. Попробуйте сменить профиль VPN.".to_string(),
        )
    };

    let Some(app) = app_opt else { return; };
    emit_activity(
        app,
        userdata_dir,
        module,
        "warn",
        &title,
        &message,
        "YouTubeRoute",
        0,
        None,
    );
    emit_app_notification(app, "VPN", "warn", &title, &message);
    let _ = app.emit(
        "asrx://youtube-bot-alert",
        YoutubeBotAlertPayload {
            module: module.to_string(),
            mode: mode.to_string(),
            profile_id: profile_id.to_string(),
            profile_name: label.to_string(),
            fell_back_direct,
            title,
            message,
            snooze_key: format!("yt_bot_snooze_{profile_id}"),
        },
    );
}
