use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const STREAM_GRACE_SECS: i64 = 90;

#[derive(Debug, Default)]
pub struct LanBridgeTelemetry {
    active_streams: AtomicUsize,
    last_stream_unix: AtomicI64,
    last_seen_unix: AtomicI64,
    last_lampa_sync_unix: AtomicI64,
    last_client_ip: Mutex<String>,
    last_endpoint: Mutex<String>,
    last_stream_error: Mutex<String>,
}

pub struct StreamWakeGuard<'a> {
    telemetry: &'a LanBridgeTelemetry,
}

impl<'a> Drop for StreamWakeGuard<'a> {
    fn drop(&mut self) {
        self.telemetry.end_stream();
    }
}

impl LanBridgeTelemetry {
    pub fn record_request(&self, peer_ip: &str, path: &str) {
        let now = unix_now();
        let clean_ip = peer_ip.trim();
        let is_loopback = clean_ip == "127.0.0.1" || clean_ip == "::1";
        let label = classify_endpoint(path);

        self.last_seen_unix.store(now, Ordering::Relaxed);
        if path.eq_ignore_ascii_case("/lampa/timeline") || path.eq_ignore_ascii_case("/lampa-sync.js") {
            self.last_lampa_sync_unix.store(now, Ordering::Relaxed);
        }

        if !clean_ip.is_empty() {
            if let Ok(mut ip_guard) = self.last_client_ip.lock() {
                if !is_loopback || ip_guard.is_empty() || *ip_guard == "127.0.0.1" {
                    *ip_guard = clean_ip.to_string();
                }
            }
        }
        if let Ok(mut ep_guard) = self.last_endpoint.lock() {
            *ep_guard = label.to_string();
        }
    }

    pub fn begin_stream(&self) -> StreamWakeGuard<'_> {
        self.active_streams.fetch_add(1, Ordering::Relaxed);
        self.last_stream_unix.store(unix_now(), Ordering::Relaxed);
        if let Ok(mut err) = self.last_stream_error.lock() {
            err.clear();
        }
        StreamWakeGuard { telemetry: self }
    }

    pub fn record_stream_error(&self, msg: &str) {
        if let Ok(mut err) = self.last_stream_error.lock() {
            *err = msg.trim().chars().take(120).collect();
        }
    }

    pub fn touch_stream_activity(&self) {
        self.last_stream_unix.store(unix_now(), Ordering::Relaxed);
    }

    fn end_stream(&self) {
        let prev = self.active_streams.load(Ordering::Relaxed);
        if prev > 0 {
            self.active_streams.fetch_sub(1, Ordering::Relaxed);
        }
        self.last_stream_unix.store(unix_now(), Ordering::Relaxed);
    }

    pub fn is_streaming_active(&self) -> bool {
        if self.active_streams.load(Ordering::Relaxed) > 0 {
            return true;
        }
        let last = self.last_stream_unix.load(Ordering::Relaxed);
        last > 0 && unix_now().saturating_sub(last) <= STREAM_GRACE_SECS
    }

    pub fn format_status_ru(&self, bridge_running: bool, port: u16) -> String {
        if !bridge_running {
            return "LAN-мост остановлен".to_string();
        }
        let last_seen = self.last_seen_unix.load(Ordering::Relaxed);
        if last_seen <= 0 {
            return format!("Ожидание подключений ТВ / Lampa на порту {port}…");
        }
        let now = unix_now();
        let ip = self
            .last_client_ip
            .lock()
            .ok()
            .filter(|s| !s.is_empty())
            .map(|s| s.clone())
            .unwrap_or_else(|| "LAN".to_string());
        let ep = self
            .last_endpoint
            .lock()
            .ok()
            .filter(|s| !s.is_empty())
            .map(|s| s.clone())
            .unwrap_or_else(|| "запрос".to_string());

        let ago = format_ago_ru(now.saturating_sub(last_seen));
        let mut msg = format!("Последний сигнал: {ip} • {ep} • {ago}");
        if self.is_streaming_active() {
            let active = self.active_streams.load(Ordering::Relaxed).max(1);
            msg.push_str(&format!(" • ▶ стрим ({active})"));
        } else {
            let last_sync = self.last_lampa_sync_unix.load(Ordering::Relaxed);
            if last_sync > 0 && ep != "плагин Lampa" {
                msg.push_str(&format!(" • плагин {}", format_ago_ru(now.saturating_sub(last_sync))));
            }
        }
        if let Ok(err) = self.last_stream_error.lock() {
            if !err.is_empty() {
                msg.push_str(&format!(" • обрыв: {err}"));
            }
        }
        msg
    }
}

fn classify_endpoint(path: &str) -> &'static str {
    let low = path.to_ascii_lowercase();
    if low.starts_with("/lampa/timeline") || low == "/lampa-sync.js" {
        "плагин Lampa"
    } else if low.starts_with("/offline/") {
        "офлайн-стрим"
    } else if low.starts_with("/stream") || low.starts_with("/play/") {
        "стрим на ТВ"
    } else if low.starts_with("/dlna/") {
        "DLNA / ТВ"
    } else if low == "/viewed" {
        "серии (/viewed)"
    } else if low == "/torrents" || low == "/all.m3u" || low == "/offline.m3u" || low.starts_with("/msx/") {
        "список ТВ / Lampa"
    } else {
        "TorrServer API"
    }
}

fn format_ago_ru(secs: i64) -> String {
    if secs <= 2 {
        "только что".to_string()
    } else if secs < 60 {
        format!("{secs} с назад")
    } else if secs < 3600 {
        format!("{} мин назад", secs / 60)
    } else {
        format!("{} ч назад", secs / 3600)
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
