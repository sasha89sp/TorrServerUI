//! Minimal pure-Rust Google Cast v2 TLS/Protobuf client over `tokio-rustls` + `rustls` (`ring`).
//! Zero OpenSSL dependency; works across Windows portable, macOS, Linux, and Android.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_rustls::TlsConnector;

const DEFAULT_MEDIA_RECEIVER: &str = "CC1AD845";
const NS_CONN: &str = "urn:x-cast:com.google.cast.tp.connection";
const NS_HB: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const NS_RCV: &str = "urn:x-cast:com.google.cast.receiver";
const NS_MEDIA: &str = "urn:x-cast:com.google.cast.media";
const SENDER_ID: &str = "sender-asrx";
const RECEIVER_ID: &str = "receiver-0";

static CAST_REQ_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Default)]
pub struct CastStatusInfo {
    pub transport_state: String,
    pub rel_time_secs: u64,
    pub duration_secs: u64,
    pub volume: u8,
    pub muted: bool,
    pub volume_supported: bool,
    pub track_uri: String,
}

#[derive(Debug, Clone, Default)]
struct CastSessionState {
    transport_id: String,
    media_session_id: Option<u64>,
    last_uri: String,
}

fn cast_sessions() -> &'static Mutex<HashMap<String, CastSessionState>> {
    static MAP: OnceLock<Mutex<HashMap<String, CastSessionState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Debug)]
struct LanCastCertVerifier;

impl ServerCertVerifier for LanCastCertVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        // Chromecast devices present device-local self-signed certs on LAN :8009.
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        #[allow(deprecated)]
        rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

fn tls_connector() -> &'static TlsConnector {
    static CONN: OnceLock<TlsConnector> = OnceLock::new();
    CONN.get_or_init(|| {
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let cfg = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("TLS versions must be valid")
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(LanCastCertVerifier))
            .with_no_client_auth();
        TlsConnector::from(Arc::new(cfg))
    })
}

pub fn parse_cast_endpoint(control_url: &str) -> Result<(Ipv4Addr, u16), String> {
    let raw = control_url
        .trim()
        .strip_prefix("cast://")
        .unwrap_or(control_url.trim());
    let host_port = raw.split('/').next().unwrap_or(raw);
    let (ip_s, port_s) = host_port
        .split_once(':')
        .unwrap_or((host_port, "8009"));
    let ip: Ipv4Addr = ip_s
        .trim()
        .parse()
        .map_err(|_| format!("Некорректный Chromecast адрес: {control_url}"))?;
    if !ip.is_private() && !ip.is_loopback() {
        return Err("Cast разрешён только для локальных LAN IP".to_string());
    }
    let port: u16 = port_s.trim().parse().unwrap_or(8009);
    Ok((ip, port))
}

fn write_varint(out: &mut Vec<u8>, mut val: u64) {
    loop {
        let mut b = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            b |= 0x80;
        }
        out.push(b);
        if val == 0 {
            break;
        }
    }
}

fn read_varint(buf: &[u8], off: &mut usize) -> Option<u64> {
    let mut val = 0u64;
    let mut shift = 0u32;
    while *off < buf.len() && shift < 64 {
        let b = buf[*off];
        *off += 1;
        val |= ((b & 0x7F) as u64) << shift;
        if (b & 0x80) == 0 {
            return Some(val);
        }
        shift += 7;
    }
    None
}

fn encode_pb_string(out: &mut Vec<u8>, tag: u8, s: &str) {
    out.push(tag);
    write_varint(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

fn encode_cast_message(src: &str, dst: &str, ns: &str, payload: &str) -> Vec<u8> {
    let mut pb = Vec::with_capacity(64 + payload.len());
    pb.extend_from_slice(&[0x08, 0x00]); // protocol_version = CASTV2_1_0 (0)
    encode_pb_string(&mut pb, 0x12, src); // source_id
    encode_pb_string(&mut pb, 0x1A, dst); // destination_id
    encode_pb_string(&mut pb, 0x22, ns); // namespace
    pb.extend_from_slice(&[0x28, 0x00]); // payload_type = STRING (0)
    encode_pb_string(&mut pb, 0x32, payload); // payload_utf8
    let mut framed = Vec::with_capacity(4 + pb.len());
    framed.extend_from_slice(&(pb.len() as u32).to_be_bytes());
    framed.extend_from_slice(&pb);
    framed
}

fn decode_cast_message(pb: &[u8]) -> (String, String, String) {
    let mut off = 0usize;
    let mut src = String::new();
    let mut ns = String::new();
    let mut payload = String::new();
    while off < pb.len() {
        let Some(tag) = read_varint(pb, &mut off) else { break; };
        let field = tag >> 3;
        let wire = tag & 0x07;
        match wire {
            0 => {
                if read_varint(pb, &mut off).is_none() { break; }
            }
            2 => {
                let Some(len) = read_varint(pb, &mut off) else { break; };
                let end = off.saturating_add(len as usize);
                if end > pb.len() { break; }
                let s = String::from_utf8_lossy(&pb[off..end]).to_string();
                match field {
                    2 => src = s,
                    4 => ns = s,
                    6 => payload = s,
                    _ => {}
                }
                off = end;
            }
            5 => off = off.saturating_add(4),
            1 => off = off.saturating_add(8),
            _ => break,
        }
    }
    (src, ns, payload)
}

async fn connect_tls(ip: Ipv4Addr, port: u16) -> Result<TlsStream<TcpStream>, String> {
    let addr = SocketAddr::from((ip, port));
    let tcp = tokio::time::timeout(Duration::from_secs(4), TcpStream::connect(addr))
        .await
        .map_err(|_| format!("Chromecast {ip}:{port} не отвечает (таймаут TCP)"))?
        .map_err(|e| format!("Ошибка подключения к Chromecast {ip}:{port}: {e}"))?;
    let server_name = ServerName::from(IpAddr::V4(ip));
    tokio::time::timeout(Duration::from_secs(4), tls_connector().connect(server_name, tcp))
        .await
        .map_err(|_| format!("Chromecast {ip}:{port} не отвечает (таймаут TLS)"))?
        .map_err(|e| format!("Ошибка TLS Chromecast {ip}:{port}: {e}"))
}

async fn send_msg(
    stream: &mut TlsStream<TcpStream>,
    dst: &str,
    ns: &str,
    payload: &str,
) -> Result<(), String> {
    let frame = encode_cast_message(SENDER_ID, dst, ns, payload);
    stream.write_all(&frame).await.map_err(|e| format!("Cast write error: {e}"))?;
    stream.flush().await.map_err(|e| format!("Cast flush error: {e}"))
}

async fn recv_msg(stream: &mut TlsStream<TcpStream>, timeout_ms: u64) -> Result<(String, String, Value), String> {
    let mut len_buf = [0u8; 4];
    tokio::time::timeout(Duration::from_millis(timeout_ms), stream.read_exact(&mut len_buf))
        .await
        .map_err(|_| "Cast read timeout".to_string())?
        .map_err(|e| format!("Cast read error: {e}"))?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 || len > 512 * 1024 {
        return Err(format!("Invalid Cast frame len: {len}"));
    }
    let mut body = vec![0u8; len];
    tokio::time::timeout(Duration::from_millis(timeout_ms), stream.read_exact(&mut body))
        .await
        .map_err(|_| "Cast body timeout".to_string())?
        .map_err(|e| format!("Cast body error: {e}"))?;
    let (src, ns, payload_str) = decode_cast_message(&body);
    let val = serde_json::from_str::<Value>(&payload_str).unwrap_or(Value::Null);
    Ok((src, ns, val))
}

async fn wait_for_json(
    stream: &mut TlsStream<TcpStream>,
    want_ns: &str,
    want_req_id: Option<u64>,
    timeout_ms: u64,
) -> Result<Value, String> {
    let deadline = tokio::time::Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        let remain = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remain.is_zero() {
            return Err(format!("Cast timeout waiting for {want_ns}"));
        }
        let (_src, ns, val) = recv_msg(stream, remain.as_millis() as u64).await?;
        if ns == NS_HB && val.get("type").and_then(|v| v.as_str()) == Some("PING") {
            let _ = send_msg(stream, RECEIVER_ID, NS_HB, r#"{"type":"PONG"}"#).await;
            continue;
        }
        if ns == want_ns {
            if let Some(rid) = want_req_id {
                if val.get("requestId").and_then(|v| v.as_u64()) != Some(rid) {
                    continue;
                }
            }
            return Ok(val);
        }
    }
}

fn next_req_id() -> u64 {
    CAST_REQ_ID.fetch_add(1, Ordering::Relaxed)
}

fn extract_receiver_app(val: &Value) -> (Option<String>, u8, bool) {
    let status = val.get("status");
    let vol_obj = status.and_then(|s| s.get("volume"));
    let vol = vol_obj
        .and_then(|v| v.get("level"))
        .and_then(|v| v.as_f64())
        .map(|f| (f * 100.0).round().clamp(0.0, 100.0) as u8)
        .unwrap_or(50);
    let muted = vol_obj
        .and_then(|v| v.get("muted"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let apps = status
        .and_then(|s| s.get("applications"))
        .and_then(|a| a.as_array());
    let tid = apps.and_then(|arr| {
        arr.iter()
            .find(|app| app.get("appId").and_then(|v| v.as_str()) == Some(DEFAULT_MEDIA_RECEIVER))
            .or_else(|| {
                arr.iter().find(|app| {
                    let aid = app.get("appId").and_then(|v| v.as_str()).unwrap_or("");
                    aid != "E8C28D3C"
                        && aid != "00000000"
                        && app
                            .get("transportId")
                            .and_then(|v| v.as_str())
                            .map(|t| !t.trim().is_empty())
                            .unwrap_or(false)
                })
            })
            .and_then(|app| app.get("transportId").and_then(|v| v.as_str()))
            .map(str::to_string)
    });
    (tid, vol, muted)
}

pub async fn cast_load_media(
    control_url: &str,
    media_url: &str,
    content_type: &str,
    title: &str,
    poster_url: Option<&str>,
    start_secs: u64,
) -> Result<(), String> {
    let (ip, port) = parse_cast_endpoint(control_url)?;
    let mut s = connect_tls(ip, port).await?;
    send_msg(&mut s, RECEIVER_ID, NS_CONN, r#"{"type":"CONNECT"}"#).await?;

    let st_rid = next_req_id();
    send_msg(&mut s, RECEIVER_ID, NS_RCV, &json!({ "type": "GET_STATUS", "requestId": st_rid }).to_string()).await?;
    let st_val = wait_for_json(&mut s, NS_RCV, Some(st_rid), 3500).await?;
    let (existing_tid, _, _) = extract_receiver_app(&st_val);

    let tid = if let Some(t) = existing_tid {
        t
    } else {
        let launch_rid = next_req_id();
        send_msg(
            &mut s,
            RECEIVER_ID,
            NS_RCV,
            &json!({ "type": "LAUNCH", "appId": DEFAULT_MEDIA_RECEIVER, "requestId": launch_rid }).to_string(),
        )
        .await?;
        let launch_val = wait_for_json(&mut s, NS_RCV, Some(launch_rid), 7000).await?;
        let mut launched_tid = extract_receiver_app(&launch_val).0;
        if launched_tid.is_none() {
            tokio::time::sleep(Duration::from_millis(350)).await;
            let retry_rid = next_req_id();
            if send_msg(&mut s, RECEIVER_ID, NS_RCV, &json!({ "type": "GET_STATUS", "requestId": retry_rid }).to_string()).await.is_ok() {
                if let Ok(retry_val) = wait_for_json(&mut s, NS_RCV, Some(retry_rid), 2500).await {
                    launched_tid = extract_receiver_app(&retry_val).0;
                }
            }
        }
        launched_tid.ok_or_else(|| "Chromecast/AirScreen не запустил медиа-приёмник".to_string())?
    };

    send_msg(&mut s, &tid, NS_CONN, r#"{"type":"CONNECT"}"#).await?;
    let mut metadata = json!({ "metadataType": 0, "title": title });
    if let Some(p) = poster_url.filter(|u| u.starts_with("http")) {
        metadata["images"] = json!([{ "url": p }]);
    }
    let load_rid = next_req_id();
    let stream_type = "BUFFERED";
    let load_payload = json!({
        "type": "LOAD",
        "requestId": load_rid,
        "autoplay": true,
        "currentTime": start_secs as f64,
        "media": {
            "contentId": media_url,
            "contentType": content_type,
            "streamType": stream_type,
            "metadata": metadata,
        }
    });
    send_msg(&mut s, &tid, NS_MEDIA, &load_payload.to_string()).await?;
    let resp = wait_for_json(&mut s, NS_MEDIA, Some(load_rid), 7500).await?;
    let resp_type = resp.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if resp_type == "LOAD_FAILED" || resp_type == "INVALID_REQUEST" {
        let reason = resp
            .get("reason")
            .and_then(|v| v.as_str())
            .or_else(|| resp.get("errorDescription").and_then(|v| v.as_str()))
            .unwrap_or(resp_type);
        let code = resp
            .get("detailedErrorCode")
            .and_then(|v| v.as_u64())
            .map(|c| format!(" #{c}"))
            .unwrap_or_default();
        return Err(format!("Cast отклонил поток ({reason}{code})"));
    }
    let msid = resp
        .get("status")
        .and_then(|st| st.as_array())
        .and_then(|arr| arr.first())
        .and_then(|m| m.get("mediaSessionId"))
        .and_then(|v| v.as_u64());
    if let Ok(mut g) = cast_sessions().lock() {
        g.insert(
            format!("{ip}:{port}"),
            CastSessionState {
                transport_id: tid,
                media_session_id: msid,
                last_uri: media_url.to_string(),
            },
        );
    }
    Ok(())
}

pub async fn cast_get_status(control_url: &str) -> Result<CastStatusInfo, String> {
    let (ip, port) = parse_cast_endpoint(control_url)?;
    let mut s = connect_tls(ip, port).await?;
    send_msg(&mut s, RECEIVER_ID, NS_CONN, r#"{"type":"CONNECT"}"#).await?;

    let st_rid = next_req_id();
    send_msg(&mut s, RECEIVER_ID, NS_RCV, &json!({ "type": "GET_STATUS", "requestId": st_rid }).to_string()).await?;
    let st_val = wait_for_json(&mut s, NS_RCV, Some(st_rid), 3000).await?;
    let (tid_opt, vol, muted) = extract_receiver_app(&st_val);
    let key = format!("{ip}:{port}");
    let cached_uri = cast_sessions().lock().ok().and_then(|g| g.get(&key).map(|c| c.last_uri.clone())).unwrap_or_default();

    let Some(tid) = tid_opt else {
        return Ok(CastStatusInfo {
            transport_state: "NO_MEDIA_PRESENT".to_string(),
            volume: vol,
            muted,
            volume_supported: true,
            ..Default::default()
        });
    };

    send_msg(&mut s, &tid, NS_CONN, r#"{"type":"CONNECT"}"#).await?;
    let m_rid = next_req_id();
    send_msg(&mut s, &tid, NS_MEDIA, &json!({ "type": "GET_STATUS", "requestId": m_rid }).to_string()).await?;
    let m_val = wait_for_json(&mut s, NS_MEDIA, Some(m_rid), 3000).await?;
    let first = m_val.get("status").and_then(|a| a.as_array()).and_then(|a| a.first());
    let Some(m) = first else {
        return Ok(CastStatusInfo {
            transport_state: "STOPPED".to_string(),
            volume: vol,
            muted,
            volume_supported: true,
            track_uri: cached_uri,
            ..Default::default()
        });
    };

    let state = m.get("playerState").and_then(|v| v.as_str()).unwrap_or("IDLE");
    let mapped_state = match state {
        "PLAYING" | "BUFFERING" => "PLAYING",
        "PAUSED" => "PAUSED_PLAYBACK",
        _ => "STOPPED",
    };
    let pos = m.get("currentTime").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as u64;
    let dur = m.get("media").and_then(|mm| mm.get("duration")).and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as u64;
    let msid = m.get("mediaSessionId").and_then(|v| v.as_u64());
    let uri = m.get("media").and_then(|mm| mm.get("contentId")).and_then(|v| v.as_str()).unwrap_or(&cached_uri).to_string();

    if let Ok(mut g) = cast_sessions().lock() {
        g.insert(key, CastSessionState { transport_id: tid, media_session_id: msid, last_uri: uri.clone() });
    }
    Ok(CastStatusInfo {
        transport_state: mapped_state.to_string(),
        rel_time_secs: pos,
        duration_secs: dur,
        volume: vol,
        muted,
        volume_supported: true,
        track_uri: uri,
    })
}

async fn resolve_active_media_session(
    s: &mut TlsStream<TcpStream>,
    key: &str,
) -> Result<(String, u64), String> {
    let st_rid = next_req_id();
    send_msg(s, RECEIVER_ID, NS_RCV, &json!({ "type": "GET_STATUS", "requestId": st_rid }).to_string()).await?;
    let st_val = wait_for_json(s, NS_RCV, Some(st_rid), 3000).await?;
    let tid = extract_receiver_app(&st_val)
        .0
        .or_else(|| cast_sessions().lock().ok().and_then(|g| g.get(key).map(|c| c.transport_id.clone())))
        .ok_or_else(|| "На Chromecast нет активной сессии".to_string())?;
    send_msg(s, &tid, NS_CONN, r#"{"type":"CONNECT"}"#).await?;
    let m_rid = next_req_id();
    send_msg(s, &tid, NS_MEDIA, &json!({ "type": "GET_STATUS", "requestId": m_rid }).to_string()).await?;
    let m_val = wait_for_json(s, NS_MEDIA, Some(m_rid), 3000).await?;
    let msid = m_val
        .get("status")
        .and_then(|a| a.as_array())
        .and_then(|a| a.first())
        .and_then(|m| m.get("mediaSessionId"))
        .and_then(|v| v.as_u64())
        .or_else(|| cast_sessions().lock().ok().and_then(|g| g.get(key).and_then(|c| c.media_session_id)))
        .ok_or_else(|| "mediaSessionId не найден".to_string())?;
    Ok((tid, msid))
}

pub async fn cast_control_media(control_url: &str, action: &str) -> Result<(), String> {
    let (ip, port) = parse_cast_endpoint(control_url)?;
    let key = format!("{ip}:{port}");
    let mut s = connect_tls(ip, port).await?;
    send_msg(&mut s, RECEIVER_ID, NS_CONN, r#"{"type":"CONNECT"}"#).await?;
    let (tid, msid) = resolve_active_media_session(&mut s, &key).await?;
    let msg_type = match action.to_ascii_lowercase().as_str() {
        "play" => "PLAY",
        "pause" => "PAUSE",
        "stop" => "STOP",
        other => return Err(format!("Неизвестная команда Cast: {other}")),
    };
    let rid = next_req_id();
    send_msg(&mut s, &tid, NS_MEDIA, &json!({ "type": msg_type, "mediaSessionId": msid, "requestId": rid }).to_string()).await
}

pub async fn cast_seek_media(control_url: &str, target_secs: u64) -> Result<(), String> {
    let (ip, port) = parse_cast_endpoint(control_url)?;
    let key = format!("{ip}:{port}");
    let mut s = connect_tls(ip, port).await?;
    send_msg(&mut s, RECEIVER_ID, NS_CONN, r#"{"type":"CONNECT"}"#).await?;
    let (tid, msid) = resolve_active_media_session(&mut s, &key).await?;
    let rid = next_req_id();
    send_msg(
        &mut s,
        &tid,
        NS_MEDIA,
        &json!({ "type": "SEEK", "mediaSessionId": msid, "currentTime": target_secs as f64, "requestId": rid }).to_string(),
    )
    .await
}

pub async fn cast_set_volume(control_url: &str, volume: u8) -> Result<(), String> {
    let (ip, port) = parse_cast_endpoint(control_url)?;
    let mut s = connect_tls(ip, port).await?;
    send_msg(&mut s, RECEIVER_ID, NS_CONN, r#"{"type":"CONNECT"}"#).await?;
    let level = (volume.min(100) as f64) / 100.0;
    let rid = next_req_id();
    send_msg(&mut s, RECEIVER_ID, NS_RCV, &json!({ "type": "SET_VOLUME", "volume": { "level": level }, "requestId": rid }).to_string()).await
}

pub async fn cast_set_mute(control_url: &str, muted: bool) -> Result<(), String> {
    let (ip, port) = parse_cast_endpoint(control_url)?;
    let mut s = connect_tls(ip, port).await?;
    send_msg(&mut s, RECEIVER_ID, NS_CONN, r#"{"type":"CONNECT"}"#).await?;
    let rid = next_req_id();
    send_msg(&mut s, RECEIVER_ID, NS_RCV, &json!({ "type": "SET_VOLUME", "volume": { "muted": muted }, "requestId": rid }).to_string()).await
}
