//! Lightweight HTTP loopback client for the standalone `asrx-p2p` sidecar daemon.

use std::time::Duration;

use reqwest::Client;
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
pub struct P2pDaemonStatus {
    pub online: bool,
    pub endpoint: String,
    pub peers_count: u64,
    pub node_id: String,
}

pub async fn probe_p2p_daemon(http: &Client, port: u16) -> P2pDaemonStatus {
    let base = format!("http://127.0.0.1:{port}");
    let url = format!("{base}/status");
    let Ok(resp) = http.get(&url).timeout(Duration::from_secs(2)).send().await else {
        return P2pDaemonStatus {
            online: false,
            endpoint: base,
            peers_count: 0,
            node_id: String::new(),
        };
    };
    if !resp.status().is_success() {
        return P2pDaemonStatus {
            online: false,
            endpoint: base,
            peers_count: 0,
            node_id: String::new(),
        };
    }
    let val: Value = resp.json().await.unwrap_or(Value::Null);
    P2pDaemonStatus {
        online: true,
        endpoint: base,
        peers_count: val.get("peers_count").and_then(Value::as_u64).unwrap_or(0),
        node_id: val
            .get("node_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    }
}

pub async fn send_p2p_daemon_message(
    http: &Client,
    port: u16,
    room_id: &str,
    text: &str,
) -> Result<Value, String> {
    let url = format!("http://127.0.0.1:{port}/messages");
    let resp = http
        .post(&url)
        .json(&serde_json::json!({ "room_id": room_id, "text": text }))
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .map_err(|e| format!("asrx-p2p не отвечает: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("asrx-p2p HTTP {}", resp.status()));
    }
    resp.json::<Value>().await.map_err(|e| e.to_string())
}
