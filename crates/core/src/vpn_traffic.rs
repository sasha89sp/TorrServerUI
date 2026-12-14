use chrono::Local;
use serde::{Deserialize, Serialize};

/// Persistent traffic statistics exclusively for requests routed through VPN / Tor
/// (tracker searches, `.torrent` files, metadata/posters, built-in browser `wry`).
/// Streaming (`TorrServer`) and downloads (`librqbit` / `aria2c`) are never routed here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VpnTrafficStats {
    pub month_key: String,
    pub month_rx_bytes: u64,
    pub month_tx_bytes: u64,
    pub total_rx_bytes: u64,
    pub total_tx_bytes: u64,
    pub updated_at: i64,
}

impl VpnTrafficStats {
    pub fn ensure_current_month(&mut self, cur_month: &str) {
        if self.month_key != cur_month {
            self.month_key = cur_month.to_string();
            self.month_rx_bytes = 0;
            self.month_tx_bytes = 0;
        }
    }

    pub fn month_total(&self) -> u64 {
        self.month_rx_bytes.saturating_add(self.month_tx_bytes)
    }

    pub fn all_time_total(&self) -> u64 {
        self.total_rx_bytes.saturating_add(self.total_tx_bytes)
    }

    pub fn reset(&mut self, cur_month: &str, now_unix: i64) {
        self.month_key = cur_month.to_string();
        self.month_rx_bytes = 0;
        self.month_tx_bytes = 0;
        self.total_rx_bytes = 0;
        self.total_tx_bytes = 0;
        self.updated_at = now_unix;
    }
}

pub fn current_month_key() -> String {
    Local::now().format("%Y-%m").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolls_over_month_without_zeroing_all_time() {
        let mut s = VpnTrafficStats {
            month_key: "2026-01".to_string(),
            month_rx_bytes: 1200,
            month_tx_bytes: 300,
            total_rx_bytes: 5000,
            total_tx_bytes: 1000,
            updated_at: 100,
        };
        s.ensure_current_month("2026-02");
        assert_eq!(s.month_key, "2026-02");
        assert_eq!(s.month_total(), 0);
        assert_eq!(s.all_time_total(), 6000);
    }
}
