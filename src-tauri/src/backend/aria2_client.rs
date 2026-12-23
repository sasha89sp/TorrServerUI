//! Lightweight `aria2c` JSON-RPC client (`http://127.0.0.1:<port>/jsonrpc`).

use std::time::Duration;

use reqwest::Client;
use serde_json::{json, Value};

fn rpc_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/jsonrpc")
}

async fn rpc_call(
    http: &Client,
    port: u16,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    let body = json!({
        "jsonrpc": "2.0",
        "id": "asrx",
        "method": method,
        "params": params,
    });
    let resp = http
        .post(rpc_url(port))
        .json(&body)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .map_err(|e| format!("aria2c RPC {method} ошибка: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("aria2c HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    if let Some(err) = val.get("error") {
        return Err(format!("aria2c error: {err}"));
    }
    Ok(val.get("result").cloned().unwrap_or(Value::Null))
}

pub async fn probe_aria2(http: &Client, port: u16) -> Option<String> {
    let res = rpc_call(http, port, "aria2.getVersion", json!([])).await.ok()?;
    res.get("version").and_then(Value::as_str).map(ToString::to_string)
}

pub async fn add_aria2_uri(http: &Client, port: u16, uri: &str) -> Result<String, String> {
    let res = rpc_call(http, port, "aria2.addUri", json!([[uri.trim()]])).await?;
    Ok(res.as_str().unwrap_or("").to_string())
}

pub async fn list_aria2_active(http: &Client, port: u16) -> Result<Vec<Value>, String> {
    let active = rpc_call(http, port, "aria2.tellActive", json!([])).await?;
    let waiting = rpc_call(http, port, "aria2.tellWaiting", json!([0, 50])).await?;
    let mut out = Vec::new();
    if let Some(arr) = active.as_array() {
        out.extend(arr.iter().cloned());
    }
    if let Some(arr) = waiting.as_array() {
        out.extend(arr.iter().cloned());
    }
    Ok(out)
}

pub async fn control_aria2(
    http: &Client,
    port: u16,
    gid: &str,
    action: &str,
) -> Result<Value, String> {
    let method = match action {
        "pause" => "aria2.pause",
        "unpause" | "start" => "aria2.unpause",
        "remove" | "delete" => "aria2.remove",
        _ => return Err(format!("Неизвестная команда aria2c: {action}")),
    };
    rpc_call(http, port, method, json!([gid.trim()])).await
}

pub async fn set_aria2_speed_limit(
    http: &Client,
    port: u16,
    max_dl_mbps: u32,
) -> Result<Value, String> {
    let val = if max_dl_mbps == 0 {
        "0".to_string()
    } else {
        format!("{max_dl_mbps}M")
    };
    rpc_call(
        http,
        port,
        "aria2.changeGlobalOption",
        json!([{ "max-overall-download-limit": val }]),
    )
    .await
}
