//! Stage 3 native Rust backend modules for AsrX Tauri v2.
//! Reuses `torrserver-core` directly without pulling `torrserver-platform` (`wry`/`tao`).

pub mod activity;
pub mod activity_store;
pub mod activity_writer;
pub mod amnezia_box_builder;
pub mod amnezia_box_config;
pub mod awg_config;
pub mod boot;
pub mod browser_bar;
pub mod browser_vault;
pub mod cast_client;
pub mod cast_discovery;
pub mod db;
pub mod db_episodes;
pub mod db_hum;
pub mod db_lampa_sync;
pub mod db_libreget;
pub mod db_media_pos;
pub mod db_playlist_meta;
pub mod db_playlists;
pub mod db_playlists_io;
pub mod db_playlists_move;
pub mod db_search_meta;
pub mod db_trash;
pub mod diagnostics;
pub mod diagnostics_procs;
pub mod diagnostics_watch;
pub mod dlna_cast;
pub mod dlna_labels;
pub mod dlna_protocol;
pub mod dlna_remote;
pub mod dlna_server;
pub mod dlna_ssdp;
pub mod engine_restore;
pub mod hum_audio_chunk;
pub mod hum_audio_proxy;
pub mod hum_lyrics;
pub mod hum_stream;
pub mod hum_stream_cache;
pub mod youtube_route;
pub mod hum_types;
pub mod hum_ytm;
pub mod hum_ytm_parse;
pub mod imdb_dataset;
pub mod kodi_client;
pub mod lampa_setup_page;
pub mod lampa_sync_js;
pub mod lan_axum_helpers;
pub mod lan_bridge;
pub mod lan_bridge_http;
pub mod lan_bridge_playback;
pub mod lan_bridge_sort;
pub mod lan_routes_lampa;
pub mod lan_routes_media;
pub mod lan_routes_tv;
pub mod lan_security;
pub mod sidecar_logs;
pub mod libreget_audio;
pub mod libreget_bridge;
pub mod libreget_probe;
pub mod libreget_runner;
pub mod libreget_runner_args;
pub mod libreget_search;
pub mod libreget_types;
pub mod matrix;
pub mod matrix_ensure;
pub mod matrix_lifecycle;
pub mod matrix_sync;
pub mod metadata;
pub mod metadata_cache;
pub mod metadata_cascade;
pub mod metadata_match;
pub mod metadata_open_ratings;
pub mod metadata_parse;
pub mod metadata_ratings;
pub mod metadata_rutor_lookup;
pub mod metadata_ruwiki;
pub mod metadata_translit;
pub mod metadata_wikidata;
pub mod mpv_ipc;
pub mod module_vpn;
pub mod music;
pub mod music_providers;
pub mod music_resolve;
pub mod music_stream_proxy;
pub mod music_wave;
pub mod db_music_playlists;
pub mod db_music_taste;
pub mod net_lan;
pub mod os_url;
pub mod os_utils;
pub mod p2p_client;
pub mod p2p_traffic_monitor;
pub mod playlist_restore;
pub mod player_tracker;
pub mod poster_proxy;
pub mod process_mgr;
pub mod rqbit_client;
pub mod screenshot;
pub mod screenshot_png;
pub mod search;
pub mod search_parse;
pub mod search_presets;
pub mod search_query_opts;
pub mod search_rutor;
pub mod search_rutor_top;
pub mod search_rutracker;
pub mod search_smart;
pub mod search_tops;
pub mod settings_modules;
pub mod sidecars;
pub mod sidecars_update;
pub mod smart_prefs;
pub mod storage_mgr;
pub mod telemetry;
pub mod tor_config;
pub mod torrent_bencode;
pub mod tv_adb;
pub mod tv_remux;
pub mod tv_remux_hls;
pub mod tv_remux_srt;
pub mod tv_remux_video;
pub mod updater;
pub mod updater_apply;
pub mod updater_macos;
pub mod updater_net;
pub mod vpn_check;
pub mod vpn_failover;
pub mod vpn_route_rules;
pub mod vpn_split;
pub mod vpn_parsers;
pub mod vpn_state;
pub mod vpn_traffic_monitor;
pub mod vpn_traffic_types;
pub mod vpn_xray;
pub mod webdav_db;
pub mod webdav_sync;
pub mod webdav_worker;
pub mod webview_suspend;
pub mod window_state;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::Client;
use sysinfo::{Disks, System};
use tokio::sync::RwLock;

use crate::backend::db::AppDb;
use crate::backend::lan_bridge::LanBridgeState;
use crate::backend::libreget_bridge::LibreGetBridgeState;
use crate::backend::libreget_runner::LibreGetRunnerState;
use crate::backend::process_mgr::ProcessManager;

pub struct BackendState {
    pub userdata_dir: PathBuf,
    pub portable_mode: bool,
    pub db: Arc<AppDb>,
    pub http: Client,
    pub matrix_url: Arc<RwLock<String>>,
    pub sys: Arc<Mutex<System>>,
    pub disks: Arc<Mutex<Disks>>,
    pub process_mgr: Arc<ProcessManager>,
    pub lan_bridge: Arc<LanBridgeState>,
    pub libreget_runner: Arc<LibreGetRunnerState>,
    pub libreget_bridge: Arc<LibreGetBridgeState>,
    pub engines_booted: std::sync::atomic::AtomicBool,
    pub matrix_skipped_at_boot: std::sync::atomic::AtomicBool,
}

impl BackendState {
    pub fn new(userdata_dir: PathBuf, portable_mode: bool) -> Self {
        let _ = crate::platform::process_guard::ensure_initialized();
        crate::backend::activity::init_activity_store(&userdata_dir);
        let db_path = userdata_dir.join("app_data.db");
        let db = AppDb::open(&db_path).unwrap_or_else(|err| {
            let msg = format!("SQLite open failed ({}): {err}", db_path.display());
            eprintln!("{msg}");
            AppDb::open_in_memory_with_error(msg).expect("in-memory sqlite fallback must succeed")
        });

        let http = Client::builder()
            .timeout(Duration::from_secs(12))
            .connect_timeout(Duration::from_secs(5))
            .user_agent("AsrX/1.7.47 (Tauri v2)")
            .build()
            .unwrap_or_else(|_| Client::new());

        let initial_url = read_matrix_url_from_settings(&userdata_dir)
            .unwrap_or_else(|| "http://127.0.0.1:8090".to_string());

        let mut sys = System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        let disks = Disks::new_with_refreshed_list();

        Self {
            userdata_dir,
            portable_mode,
            db: Arc::new(db),
            http,
            matrix_url: Arc::new(RwLock::new(initial_url)),
            sys: Arc::new(Mutex::new(sys)),
            disks: Arc::new(Mutex::new(disks)),
            process_mgr: Arc::new(ProcessManager::default()),
            lan_bridge: Arc::new(LanBridgeState::default()),
            libreget_runner: Arc::new(LibreGetRunnerState::default()),
            libreget_bridge: Arc::new(LibreGetBridgeState::default()),
            engines_booted: std::sync::atomic::AtomicBool::new(false),
            matrix_skipped_at_boot: std::sync::atomic::AtomicBool::new(false),
        }
    }

    pub fn resolve_matrix_url_now(&self) -> String {
        read_matrix_url_from_settings(&self.userdata_dir)
            .unwrap_or_else(|| "http://127.0.0.1:8090".to_string())
    }
}

fn read_matrix_url_from_settings(userdata_dir: &PathBuf) -> Option<String> {
    let raw = std::fs::read_to_string(userdata_dir.join("settings.json")).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let from_split = val
        .get("device_local")
        .and_then(|d| d.get("torrserver_url"))
        .and_then(|v| v.as_str());
    let from_flat = val.get("torrserver_url").and_then(|v| v.as_str());
    let url = from_split.or(from_flat)?.trim().trim_end_matches('/');
    if url.starts_with("http://") || url.starts_with("https://") {
        Some(url.to_string())
    } else {
        None
    }
}
