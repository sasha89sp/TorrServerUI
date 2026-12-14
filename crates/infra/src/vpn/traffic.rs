//! Lock-free atomic traffic accounting strictly for SOCKS5h tunnels (VPN / Tor search,
//! `.torrent`, metadata/posters, built-in WebView browser). Streaming & downloads stay at 0.

use std::net::TcpListener as StdTcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use torrserver_core::{current_month_key, VpnTrafficStats};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VpnTrafficSnapshot {
    pub session_rx: u64,
    pub session_tx: u64,
    pub month_rx: u64,
    pub month_tx: u64,
    pub total_rx: u64,
    pub total_tx: u64,
    pub month_key: String,
}

impl VpnTrafficSnapshot {
    pub fn session_total(&self) -> u64 {
        self.session_rx.saturating_add(self.session_tx)
    }

    pub fn month_total(&self) -> u64 {
        self.month_rx.saturating_add(self.month_tx)
    }

    pub fn all_time_total(&self) -> u64 {
        self.total_rx.saturating_add(self.total_tx)
    }

    pub fn to_persisted_stats(&self, now_unix: i64) -> VpnTrafficStats {
        VpnTrafficStats {
            month_key: self.month_key.clone(),
            month_rx_bytes: self.month_rx,
            month_tx_bytes: self.month_tx,
            total_rx_bytes: self.total_rx,
            total_tx_bytes: self.total_tx,
            updated_at: now_unix,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct PersistedBase {
    month_key: String,
    base_month_rx: u64,
    base_month_tx: u64,
    base_total_rx: u64,
    base_total_tx: u64,
    session_rx_at_base: u64,
    session_tx_at_base: u64,
}

#[derive(Debug)]
pub struct VpnTrafficCounter {
    session_rx: AtomicU64,
    session_tx: AtomicU64,
    base: Mutex<PersistedBase>,
}

impl Default for VpnTrafficCounter {
    fn default() -> Self {
        Self {
            session_rx: AtomicU64::new(0),
            session_tx: AtomicU64::new(0),
            base: Mutex::new(PersistedBase {
                month_key: current_month_key(),
                ..PersistedBase::default()
            }),
        }
    }
}

impl VpnTrafficCounter {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn add_rx(&self, bytes: u64) {
        if bytes > 0 {
            self.session_rx.fetch_add(bytes, Ordering::Relaxed);
        }
    }

    #[inline]
    pub fn add_tx(&self, bytes: u64) {
        if bytes > 0 {
            self.session_tx.fetch_add(bytes, Ordering::Relaxed);
        }
    }

    pub fn load_persisted(&self, stats: &VpnTrafficStats) {
        let cur_month = current_month_key();
        let mut norm = stats.clone();
        norm.ensure_current_month(&cur_month);

        let cur_rx = self.session_rx.load(Ordering::Relaxed);
        let cur_tx = self.session_tx.load(Ordering::Relaxed);
        let mut guard = self.base.lock().unwrap_or_else(|e| e.into_inner());
        guard.month_key = cur_month;
        guard.base_month_rx = norm.month_rx_bytes;
        guard.base_month_tx = norm.month_tx_bytes;
        guard.base_total_rx = norm.total_rx_bytes;
        guard.base_total_tx = norm.total_tx_bytes;
        guard.session_rx_at_base = cur_rx;
        guard.session_tx_at_base = cur_tx;
    }

    pub fn snapshot(&self) -> VpnTrafficSnapshot {
        let cur_month = current_month_key();
        let sess_rx = self.session_rx.load(Ordering::Relaxed);
        let sess_tx = self.session_tx.load(Ordering::Relaxed);

        let mut guard = self.base.lock().unwrap_or_else(|e| e.into_inner());
        if guard.month_key != cur_month {
            let delta_rx = sess_rx.saturating_sub(guard.session_rx_at_base);
            let delta_tx = sess_tx.saturating_sub(guard.session_tx_at_base);
            guard.base_total_rx = guard.base_total_rx.saturating_add(delta_rx);
            guard.base_total_tx = guard.base_total_tx.saturating_add(delta_tx);
            guard.base_month_rx = 0;
            guard.base_month_tx = 0;
            guard.session_rx_at_base = sess_rx;
            guard.session_tx_at_base = sess_tx;
            guard.month_key = cur_month.clone();
        }

        let delta_rx = sess_rx.saturating_sub(guard.session_rx_at_base);
        let delta_tx = sess_tx.saturating_sub(guard.session_tx_at_base);
        VpnTrafficSnapshot {
            session_rx: sess_rx,
            session_tx: sess_tx,
            month_rx: guard.base_month_rx.saturating_add(delta_rx),
            month_tx: guard.base_month_tx.saturating_add(delta_tx),
            total_rx: guard.base_total_rx.saturating_add(delta_rx),
            total_tx: guard.base_total_tx.saturating_add(delta_tx),
            month_key: guard.month_key.clone(),
        }
    }

    pub fn reset(&self, now_unix: i64) -> VpnTrafficStats {
        let cur_month = current_month_key();
        self.session_rx.store(0, Ordering::Relaxed);
        self.session_tx.store(0, Ordering::Relaxed);
        let mut guard = self.base.lock().unwrap_or_else(|e| e.into_inner());
        *guard = PersistedBase {
            month_key: cur_month.clone(),
            ..PersistedBase::default()
        };
        VpnTrafficStats {
            month_key: cur_month,
            month_rx_bytes: 0,
            month_tx_bytes: 0,
            total_rx_bytes: 0,
            total_tx_bytes: 0,
            updated_at: now_unix,
        }
    }
}

/// Relays bytes between client (`a`) and proxy/tunnel (`b`) while updating `tx` (`a -> b`)
/// and `rx` (`b -> a`) atomics in real time on every chunk read.
#[allow(dead_code)]
pub async fn copy_bidirectional_counted<A, B>(
    a: A,
    b: B,
    counter: std::sync::Arc<VpnTrafficCounter>,
) where
    A: AsyncRead + AsyncWrite + Unpin,
    B: AsyncRead + AsyncWrite + Unpin,
{
    let (mut a_read, mut a_write) = tokio::io::split(a);
    let (mut b_read, mut b_write) = tokio::io::split(b);

    let c_tx = std::sync::Arc::clone(&counter);
    let up = async move {
        let mut buf = [0u8; 16384];
        loop {
            match a_read.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    c_tx.add_tx(n as u64);
                    if b_write.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                }
            }
        }
        let _ = b_write.shutdown().await;
    };

    let c_rx = counter;
    let down = async move {
        let mut buf = [0u8; 16384];
        loop {
            match b_read.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    c_rx.add_rx(n as u64);
                    if a_write.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                }
            }
        }
        let _ = a_write.shutdown().await;
    };

    let _ = tokio::join!(up, down);
}

pub fn pick_free_loopback_port(avoid_port: u16) -> Option<u16> {
    for _ in 0..8 {
        if let Ok(listener) = StdTcpListener::bind(("127.0.0.1", 0)) {
            if let Ok(addr) = listener.local_addr() {
                let p = addr.port();
                if p != avoid_port && p >= 1024 {
                    return Some(p);
                }
            }
        }
    }
    None
}
