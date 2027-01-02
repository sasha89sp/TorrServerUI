//! Minimal Kodi HTTP JSON-RPC (`:8080/jsonrpc`) client for Android TV / YaOS / Desktop.
//! Enables direct playback & remote control by IP when SSDP/UPnP multicast is blocked.

use std::net::Ipv4Addr;
use std::time::Duration;

use serde_json::{json, Value};

use crate::backend::cast_client::CastStatusInfo;
use crate::backend::dlna_cast::{tv_http_client, DlnaTvDevice};

pub const KODI_DEFAULT_PORT: u16 = 8080;

pub fn parse_kodi_endpoint(control_url: &str) -> Result<(Ipv4Addr, u16), String> {
    let raw = control_url
        .trim()
        .strip_prefix("kodi://")
        .or_else(|| control_url.trim().strip_prefix("http://"))
        .unwrap_or(control_url.trim());
    let host_port = raw.split('/').next().unwrap_or(raw);
    let (ip_s, port_s) = host_port
        .split_once(':')
        .unwrap_or((host_port, "8080"));
    let ip: Ipv4Addr = ip_s
        .trim()
        .parse()
        .map_err(|_| format!("Некорректный адрес Kodi: {control_url}"))?;
    if !ip.is_private() && !ip.is_loopback() {
        return Err("Kodi разрешён только для локальных LAN IP".to_string());
    }
    let port: u16 = port_s.trim().parse().unwrap_or(KODI_DEFAULT_PORT);
    Ok((ip, port))
}

async fn kodi_rpc(ip: Ipv4Addr, port: u16, method: &str, params: Value, timeout_ms: u64) -> Result<Value, String> {
    let url = format!("http://{ip}:{port}/jsonrpc");
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params,
    });
    let resp = tv_http_client()
        .post(&url)
        .json(&body)
        .timeout(Duration::from_millis(timeout_ms))
        .send()
        .await
        .map_err(|e| format!("Kodi {ip}:{port} не отвечает: {e}"))?;
    let status = resp.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err(format!(
            "Kodi {ip}:{port} требует логин/пароль HTTP (отключите пароль в Настройки → Службы → Управление)"
        ));
    }
    if !status.is_success() {
        return Err(format!("Kodi {ip}:{port} вернул HTTP {}", status.as_u16()));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("Некорректный ответ Kodi JSON-RPC: {e}"))?;
    if let Some(err) = val.get("error") {
        let msg = err.get("message").and_then(|v| v.as_str()).unwrap_or("JSON-RPC error");
        return Err(format!("Kodi ошибка ({method}): {msg}"));
    }
    Ok(val.get("result").cloned().unwrap_or(Value::Null))
}

pub async fn probe_kodi_by_ip(ipv4: Ipv4Addr, port: Option<u16>) -> Result<DlnaTvDevice, String> {
    let eff_port = port.unwrap_or(KODI_DEFAULT_PORT);
    let ping = kodi_rpc(ipv4, eff_port, "JSONRPC.Ping", json!({}), 1400).await?;
    if ping.as_str() != Some("pong") {
        return Err(format!("На {ipv4}:{eff_port} сервис не является Kodi JSON-RPC"));
    }

    let mut name = format!("Kodi ({ipv4})");
    let mut model = "Kodi Media Center".to_string();

    if let Ok(info) = kodi_rpc(
        ipv4,
        eff_port,
        "XBMC.GetInfoLabels",
        json!({ "labels": ["System.FriendlyName"] }),
        1200,
    )
    .await
    {
        if let Some(fn_name) = info
            .get("System.FriendlyName")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            name = fn_name.to_string();
        }
    }

    if let Ok(app_props) = kodi_rpc(
        ipv4,
        eff_port,
        "Application.GetProperties",
        json!({ "properties": ["name", "version"] }),
        1200,
    )
    .await
    {
        let app_name = app_props.get("name").and_then(|v| v.as_str()).unwrap_or("Kodi");
        if let Some(ver) = app_props.get("version").and_then(|v| v.get("major")).and_then(|v| v.as_u64()) {
            model = format!("{app_name} v{ver}");
        }
    }

    Ok(DlnaTvDevice {
        name,
        model,
        manufacturer: "Kodi".to_string(),
        host_ip: ipv4.to_string(),
        location: format!("http://{ipv4}:{eff_port}/jsonrpc"),
        control_url: format!("kodi://{ipv4}:{eff_port}"),
        rendering_control_url: String::new(),
        connection_manager_url: String::new(),
        is_legacy_tv: false,
        is_samsung: false,
        protocol: "kodi".to_string(),
        cast_port: eff_port,
    })
}

async fn active_video_player_id(ip: Ipv4Addr, port: u16) -> Result<Option<u64>, String> {
    let res = kodi_rpc(ip, port, "Player.GetActivePlayers", json!({}), 1800).await?;
    let Some(arr) = res.as_array() else {
        return Ok(None);
    };
    let pid = arr
        .iter()
        .find(|p| p.get("type").and_then(|t| t.as_str()) == Some("video"))
        .or_else(|| arr.first())
        .and_then(|p| p.get("playerid"))
        .and_then(|v| v.as_u64());
    Ok(pid)
}

fn kodi_time_to_secs(obj: Option<&Value>) -> u64 {
    let Some(o) = obj else { return 0; };
    let h = o.get("hours").and_then(|v| v.as_u64()).unwrap_or(0);
    let m = o.get("minutes").and_then(|v| v.as_u64()).unwrap_or(0);
    let s = o.get("seconds").and_then(|v| v.as_u64()).unwrap_or(0);
    h.saturating_mul(3600).saturating_add(m.saturating_mul(60)).saturating_add(s)
}

pub async fn kodi_load_media(control_url: &str, media_url: &str) -> Result<(), String> {
    let (ip, port) = parse_kodi_endpoint(control_url)?;
    let _ = kodi_rpc(
        ip,
        port,
        "Player.Open",
        json!({ "item": { "file": media_url } }),
        5500,
    )
    .await?;
    Ok(())
}

pub async fn kodi_control_media(control_url: &str, action: &str) -> Result<(), String> {
    let (ip, port) = parse_kodi_endpoint(control_url)?;
    let Some(pid) = active_video_player_id(ip, port).await? else {
        if action.eq_ignore_ascii_case("stop") {
            return Ok(());
        }
        return Err("В Kodi нет активного воспроизведения".to_string());
    };
    match action.to_ascii_lowercase().as_str() {
        "play" => {
            let _ = kodi_rpc(ip, port, "Player.PlayPause", json!({ "playerid": pid, "play": true }), 2500).await?;
        }
        "pause" => {
            let _ = kodi_rpc(ip, port, "Player.PlayPause", json!({ "playerid": pid, "play": false }), 2500).await?;
        }
        "stop" => {
            let _ = kodi_rpc(ip, port, "Player.Stop", json!({ "playerid": pid }), 2500).await?;
        }
        other => return Err(format!("Неизвестная команда Kodi: {other}")),
    }
    Ok(())
}

pub async fn kodi_seek_media(control_url: &str, target_secs: u64) -> Result<(), String> {
    let (ip, port) = parse_kodi_endpoint(control_url)?;
    let pid = active_video_player_id(ip, port)
        .await?
        .ok_or_else(|| "В Kodi нет активного воспроизведения".to_string())?;
    let h = target_secs / 3600;
    let m = (target_secs % 3600) / 60;
    let s = target_secs % 60;
    let _ = kodi_rpc(
        ip,
        port,
        "Player.Seek",
        json!({
            "playerid": pid,
            "value": { "time": { "hours": h, "minutes": m, "seconds": s, "milliseconds": 0 } }
        }),
        3000,
    )
    .await?;
    Ok(())
}

pub async fn kodi_get_status(control_url: &str) -> Result<CastStatusInfo, String> {
    let (ip, port) = parse_kodi_endpoint(control_url)?;
    let (pid_res, app_res) = tokio::join!(
        active_video_player_id(ip, port),
        kodi_rpc(
            ip,
            port,
            "Application.GetProperties",
            json!({ "properties": ["volume", "muted"] }),
            1800,
        )
    );
    let pid_opt = pid_res?;
    let app_val = app_res.unwrap_or(Value::Null);
    let volume = app_val
        .get("volume")
        .and_then(|v| v.as_u64())
        .map(|v| v.min(100) as u8)
        .unwrap_or(50);
    let muted = app_val.get("muted").and_then(|v| v.as_bool()).unwrap_or(false);

    let Some(pid) = pid_opt else {
        return Ok(CastStatusInfo {
            transport_state: "STOPPED".to_string(),
            rel_time_secs: 0,
            duration_secs: 0,
            volume,
            muted,
            volume_supported: true,
            track_uri: String::new(),
        });
    };

    let (props_res, item_res) = tokio::join!(
        kodi_rpc(
            ip,
            port,
            "Player.GetProperties",
            json!({ "playerid": pid, "properties": ["speed", "time", "totaltime"] }),
            1800,
        ),
        kodi_rpc(
            ip,
            port,
            "Player.GetItem",
            json!({ "playerid": pid, "properties": ["file"] }),
            1800,
        )
    );
    let props = props_res.unwrap_or(Value::Null);
    let speed = props.get("speed").and_then(|v| v.as_i64()).unwrap_or(1);
    let transport_state = if speed == 0 {
        "PAUSED_PLAYBACK"
    } else {
        "PLAYING"
    };
    let rel_time_secs = kodi_time_to_secs(props.get("time"));
    let duration_secs = kodi_time_to_secs(props.get("totaltime"));
    let track_uri = item_res
        .ok()
        .and_then(|v| v.get("item").and_then(|i| i.get("file")).and_then(|f| f.as_str()).map(str::to_string))
        .unwrap_or_default();

    Ok(CastStatusInfo {
        transport_state: transport_state.to_string(),
        rel_time_secs,
        duration_secs,
        volume,
        muted,
        volume_supported: true,
        track_uri,
    })
}

pub async fn kodi_set_volume(control_url: &str, volume: u8) -> Result<(), String> {
    let (ip, port) = parse_kodi_endpoint(control_url)?;
    let _ = kodi_rpc(ip, port, "Application.SetVolume", json!({ "volume": volume.min(100) }), 2000).await?;
    Ok(())
}

pub async fn kodi_set_mute(control_url: &str, muted: bool) -> Result<(), String> {
    let (ip, port) = parse_kodi_endpoint(control_url)?;
    let _ = kodi_rpc(ip, port, "Application.SetMute", json!({ "mute": muted }), 2000).await?;
    Ok(())
}
