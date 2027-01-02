//! Smart LAN Bridge (`:8091..=8096`) powered by `axum 0.7`.
//! Serves `/dlna/*`, `/offline/*`, `/offline.m3u`, `/all.m3u`, `/msx/*`, `/tv-remux/stream.ts`,
//! `/api/hls/*`, `/api/poster-proxy`, `/api/browser/*`, and direct MatriX reverse-proxy `/stream` + `/play/`.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::Arc;

use axum::middleware;
use axum::routing::{any, get, post};
use axum::Router;
use serde::Serialize;
use tokio::net::TcpListener;
use tokio::sync::{Mutex, RwLock};

use crate::backend::dlna_server::spawn_ssdp_responder;
use crate::backend::lan_axum_helpers::cors_and_log_middleware;
use crate::backend::lan_routes_lampa::{
    browser_api_handler, dlna_handler, lampa_ping_handler, lampa_setup_page_handler,
    lampa_sync_js_handler, lampa_timelines_handler, msx_handler, playback_position_handler,
    poster_proxy_handler, torrents_post_handler, viewed_handler,
};
use crate::backend::lan_routes_media::{
    all_m3u_handler, echo_handler, offline_by_id_file_handler, offline_by_id_handler,
    offline_m3u_handler, proxy_matrix_handler,
};
use crate::backend::lan_routes_tv::{
    hls_playlist_handler, hls_segment_handler, hls_start_handler, hls_stop_handler,
    tv_remux_handler, tv_sub_handler,
};
use crate::backend::net_lan::detect_lan_ip_fast;
use crate::backend::tv_remux_hls::{spawn_hls_gc_loop, stop_all_hls_sessions};

#[derive(Debug, Clone, Serialize)]
pub struct LanBridgeStatus {
    pub running: bool,
    pub port: u16,
    pub lan_ip: String,
    pub base_url: String,
    pub m3u_url: String,
    pub msx_url: String,
    pub lampa_plugin_url: String,
    pub short_plugin_url: String,
    pub setup_page_url: String,
    pub dlna_enabled: bool,
    pub dlna_xml_url: String,
}

#[derive(Clone)]
pub struct LanBridgeShared {
    pub matrix_url: Arc<RwLock<String>>,
    pub userdata_dir: PathBuf,
    pub http: reqwest::Client,
    pub port: Arc<AtomicU16>,
    pub dlna_enabled: Arc<AtomicBool>,
}

impl LanBridgeShared {
    pub fn base_url(&self) -> String {
        let ip = detect_lan_ip_fast();
        let port = self.port.load(Ordering::Relaxed);
        format!("http://{ip}:{port}")
    }
}

pub struct LanBridgeState {
    running: AtomicBool,
    dlna_enabled: Arc<AtomicBool>,
    port: Arc<AtomicU16>,
    shutdown_tx: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    ssdp_shutdown_tx: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    hls_gc_shutdown_tx: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    userdata_dir: Mutex<Option<PathBuf>>,
}

impl Default for LanBridgeState {
    fn default() -> Self {
        Self {
            running: AtomicBool::new(false),
            dlna_enabled: Arc::new(AtomicBool::new(true)),
            port: Arc::new(AtomicU16::new(8091)),
            shutdown_tx: Mutex::new(None),
            ssdp_shutdown_tx: Mutex::new(None),
            hls_gc_shutdown_tx: Mutex::new(None),
            userdata_dir: Mutex::new(None),
        }
    }
}

pub fn detect_lan_ip() -> String {
    detect_lan_ip_fast()
}

fn build_router(shared: LanBridgeShared) -> Router {
    Router::new()
        .route("/", get(echo_handler))
        .route("/echo", get(echo_handler))
        .route("/dlna/*rest", any(dlna_handler))
        .route("/offline/:id", get(offline_by_id_handler))
        .route("/offline/:id/:file", get(offline_by_id_file_handler))
        .route("/all.m3u", get(all_m3u_handler))
        .route("/offline.m3u", get(offline_m3u_handler))
        .route("/msx/*rest", get(msx_handler))
        .route("/api/playback-position", any(playback_position_handler))
        .route("/api/lampa-timelines", any(lampa_timelines_handler))
        .route("/api/lampa-ping", get(lampa_ping_handler))
        .route("/viewed", any(viewed_handler))
        .route("/api/browser/*rest", any(browser_api_handler))
        .route("/api/poster-proxy", get(poster_proxy_handler))
        .route("/lampa-sync.js", get(lampa_sync_js_handler))
        .route("/s", get(lampa_sync_js_handler))
        .route("/l.js", get(lampa_sync_js_handler))
        .route("/go", get(lampa_setup_page_handler))
        .route("/setup", get(lampa_setup_page_handler))
        .route("/torrents", post(torrents_post_handler))
        .route("/tv-sub/*rest", get(tv_sub_handler))
        .route("/tv-remux/stream.ts", get(tv_remux_handler))
        .route("/tv-remux/*rest", get(tv_remux_handler))
        .route("/api/hls/start", post(hls_start_handler))
        .route("/api/hls/stop/:sid", post(hls_stop_handler))
        .route("/api/hls/:sid/index.m3u8", get(hls_playlist_handler))
        .route("/api/hls/:sid/:seg", get(hls_segment_handler))
        .route("/stream", any(proxy_matrix_handler))
        .route("/stream/*rest", any(proxy_matrix_handler))
        .route("/play/*rest", any(proxy_matrix_handler))
        .layer(middleware::from_fn(cors_and_log_middleware))
        .with_state(shared)
}

impl LanBridgeState {
    pub fn set_dlna_enabled(&self, enabled: bool) {
        self.dlna_enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn active_port(&self) -> u16 {
        self.port.load(Ordering::Relaxed)
    }

    pub fn status(&self) -> LanBridgeStatus {
        let ip = detect_lan_ip_fast();
        let port = self.port.load(Ordering::Relaxed);
        let base = format!("http://{ip}:{port}");
        LanBridgeStatus {
            running: self.running.load(Ordering::Relaxed),
            port,
            lan_ip: ip,
            m3u_url: format!("{base}/all.m3u"),
            msx_url: format!("{base}/msx/start.json"),
            lampa_plugin_url: format!("{base}/lampa-sync.js"),
            short_plugin_url: format!("{base}/s"),
            setup_page_url: format!("{base}/go"),
            dlna_enabled: self.dlna_enabled.load(Ordering::Relaxed),
            dlna_xml_url: format!("{base}/dlna/device.xml"),
            base_url: base,
        }
    }

    pub async fn start(
        self: &Arc<Self>,
        matrix_url: Arc<RwLock<String>>,
        userdata_dir: PathBuf,
        dlna_enabled: bool,
    ) -> Result<LanBridgeStatus, String> {
        self.dlna_enabled.store(dlna_enabled, Ordering::Relaxed);
        if self.running.load(Ordering::Relaxed) {
            return Ok(self.status());
        }
        let mut bound: Option<(u16, TcpListener)> = None;
        let mut last_err = String::new();
        for cand_port in 8091u16..=8096 {
            match TcpListener::bind(("0.0.0.0", cand_port)).await {
                Ok(l) => {
                    bound = Some((cand_port, l));
                    break;
                }
                Err(e) => {
                    last_err = format!("{e}");
                }
            }
        }
        let Some((port, listener)) = bound else {
            return Err(format!("Не удалось открыть порт 8091–8096: {last_err}"));
        };
        if port != 8091 {
            crate::backend::hum_audio_proxy::log_module_event(
                "LAN-мост",
                "warn",
                "Порт 8091 занят — выбран резервный",
                &format!("Используется порт :{port} (обновите URL в Lampa, если был закреплён :8091)"),
                None,
            );
        }
        self.port.store(port, Ordering::Relaxed);
        *self.userdata_dir.lock().await = Some(userdata_dir.clone());

        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        *self.shutdown_tx.lock().await = Some(tx);

        let (ssdp_tx, ssdp_rx) = tokio::sync::oneshot::channel::<()>();
        *self.ssdp_shutdown_tx.lock().await = Some(ssdp_tx);
        spawn_ssdp_responder(self.dlna_enabled.clone(), port, ssdp_rx);

        let (hls_tx, hls_rx) = tokio::sync::oneshot::channel::<()>();
        *self.hls_gc_shutdown_tx.lock().await = Some(hls_tx);
        spawn_hls_gc_loop(userdata_dir.clone(), hls_rx);

        self.running.store(true, Ordering::Relaxed);
        let me = self.clone();
        let http = reqwest::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap_or_default();
        let shared = LanBridgeShared {
            matrix_url,
            userdata_dir,
            http,
            port: self.port.clone(),
            dlna_enabled: self.dlna_enabled.clone(),
        };
        let router = build_router(shared);

        tauri::async_runtime::spawn(async move {
            let service = router.into_make_service_with_connect_info::<SocketAddr>();
            let res = axum::serve(listener, service)
                .with_graceful_shutdown(async move {
                    let _ = rx.await;
                })
                .await;
            if let Err(err) = res {
                crate::backend::hum_audio_proxy::log_module_event(
                    "LAN-мост",
                    "error",
                    "Ошибка сервера axum LAN-моста",
                    &err.to_string(),
                    None,
                );
            }
            me.running.store(false, Ordering::Relaxed);
        });

        Ok(self.status())
    }

    pub async fn stop(&self) {
        if let Some(tx) = self.hls_gc_shutdown_tx.lock().await.take() {
            let _ = tx.send(());
        }
        if let Some(tx) = self.ssdp_shutdown_tx.lock().await.take() {
            let _ = tx.send(());
        }
        if let Some(tx) = self.shutdown_tx.lock().await.take() {
            let _ = tx.send(());
        }
        if let Some(ud) = self.userdata_dir.lock().await.clone() {
            stop_all_hls_sessions(&ud);
        }
        self.running.store(false, Ordering::Relaxed);
    }
}
