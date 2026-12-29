//! HTTP loopback client for the standalone `asrx-p2p` sidecar daemon (`127.0.0.1:17890`).
//! Matches `crates/asrx-p2p/src/daemon/mod.rs`: `GET /api/status`, `GET /api/events`,
//! and `POST /api/command` (`P2pUiCommand`).

use std::time::Duration;

use reqwest::Client;
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize)]
pub struct P2pDaemonStatus {
    pub online: bool,
    pub endpoint: String,
    pub peers_count: u64,
    pub node_id: String,
    pub node_id_short: String,
    pub enabled: bool,
    pub running: bool,
    pub relay_only: bool,
    pub chat_db_bytes: u64,
    pub blobs_bytes: u64,
    pub display_name: String,
    pub paused_reason: String,
}

impl P2pDaemonStatus {
    fn offline(base: String) -> Self {
        Self {
            online: false,
            endpoint: base,
            peers_count: 0,
            node_id: String::new(),
            node_id_short: String::new(),
            enabled: false,
            running: false,
            relay_only: false,
            chat_db_bytes: 0,
            blobs_bytes: 0,
            display_name: String::new(),
            paused_reason: String::new(),
        }
    }
}

pub async fn probe_p2p_daemon(http: &Client, port: u16) -> P2pDaemonStatus {
    let base = format!("http://127.0.0.1:{port}");
    let url = format!("{base}/api/status");
    let Ok(resp) = http.get(&url).timeout(Duration::from_millis(250)).send().await else {
        return P2pDaemonStatus::offline(base);
    };
    if !resp.status().is_success() {
        return P2pDaemonStatus::offline(base);
    }
    let val: Value = resp.json().await.unwrap_or(Value::Null);
    let node_id = val
        .get("endpoint_id_full")
        .or_else(|| val.get("node_id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let node_id_short = val
        .get("endpoint_id_short")
        .and_then(Value::as_str)
        .map(String::from)
        .unwrap_or_else(|| node_id.chars().take(8).collect());
    let peers_count = val
        .get("connected_peers")
        .or_else(|| val.get("peers_count"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    P2pDaemonStatus {
        online: true,
        endpoint: base,
        peers_count,
        node_id,
        node_id_short,
        enabled: val.get("enabled").and_then(Value::as_bool).unwrap_or(true),
        running: val.get("running").and_then(Value::as_bool).unwrap_or(true),
        relay_only: val.get("relay_only").and_then(Value::as_bool).unwrap_or(false),
        chat_db_bytes: val.get("chat_db_bytes").and_then(Value::as_u64).unwrap_or(0),
        blobs_bytes: val.get("blobs_bytes").and_then(Value::as_u64).unwrap_or(0),
        display_name: val
            .get("display_name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        paused_reason: val
            .get("paused_reason")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    }
}

pub async fn send_p2p_daemon_command(
    http: &Client,
    port: u16,
    command: Value,
) -> Result<Value, String> {
    let url = format!("http://127.0.0.1:{port}/api/command");
    let resp = http
        .post(&url)
        .json(&command)
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .map_err(|e| format!("asrx-p2p не отвечает ({url}): {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("asrx-p2p HTTP {status}: {body}"));
    }
    resp.json::<Value>().await.map_err(|e| e.to_string())
}

pub async fn send_p2p_daemon_message(
    http: &Client,
    port: u16,
    room_id: &str,
    text: &str,
) -> Result<Value, String> {
    let payload = json!({
        "cmd": "send_message",
        "data": {
            "chat_id": room_id,
            "text": text,
            "recipient_peer_id": Value::Null,
        }
    });
    send_p2p_daemon_command(http, port, payload).await
}

pub async fn fetch_p2p_daemon_events(
    http: &Client,
    port: u16,
    after: u64,
) -> Result<Value, String> {
    let url = format!("http://127.0.0.1:{port}/api/events?after={after}");
    let resp = http
        .get(&url)
        .timeout(Duration::from_secs(3))
        .send()
        .await
        .map_err(|e| format!("asrx-p2p events error: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("asrx-p2p HTTP {}", resp.status()));
    }
    resp.json::<Value>().await.map_err(|e| e.to_string())
}
