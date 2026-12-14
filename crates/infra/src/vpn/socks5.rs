//! Minimal, panic-free async SOCKS5 / SOCKS5h (`CONNECT` + domain resolution) handshake helper
//! shared by both `EmbeddedRustAwgBackend` and `EmbeddedTorBackend`.

use std::net::{Ipv4Addr, Ipv6Addr};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocksTarget {
    Ipv4(Ipv4Addr, u16),
    Ipv6(Ipv6Addr, u16),
    Domain(String, u16),
}

impl SocksTarget {
    pub fn host_and_port(&self) -> (String, u16) {
        match self {
            Self::Ipv4(ip, port) => (ip.to_string(), *port),
            Self::Ipv6(ip, port) => (ip.to_string(), *port),
            Self::Domain(host, port) => (host.clone(), *port),
        }
    }
}

/// Performs RFC 1928 no-auth SOCKS5 handshake and parses the `CONNECT` target.
pub async fn accept_socks5_connect(stream: &mut TcpStream) -> Result<SocksTarget, String> {
    let mut header = [0u8; 2];
    stream
        .read_exact(&mut header)
        .await
        .map_err(|e| format!("SOCKS5 greeting read failed: {e}"))?;
    if header[0] != 0x05 {
        return Err(format!("Unsupported SOCKS version: {}", header[0]));
    }
    let nmethods = header[1] as usize;
    let mut methods = vec![0u8; nmethods];
    stream
        .read_exact(&mut methods)
        .await
        .map_err(|e| format!("SOCKS5 auth methods read failed: {e}"))?;
    if !methods.contains(&0x00) {
        let _ = stream.write_all(&[0x05, 0xFF]).await;
        return Err("SOCKS5 client does not accept no-auth".to_string());
    }
    stream
        .write_all(&[0x05, 0x00])
        .await
        .map_err(|e| format!("SOCKS5 greeting reply failed: {e}"))?;

    let mut req = [0u8; 4];
    stream
        .read_exact(&mut req)
        .await
        .map_err(|e| format!("SOCKS5 request header read failed: {e}"))?;
    if req[0] != 0x05 {
        return Err("Invalid SOCKS5 request version".to_string());
    }
    if req[1] != 0x01 {
        let _ = send_socks5_reply(stream, 0x07).await;
        return Err(format!("Unsupported SOCKS5 command: {}", req[1]));
    }

    let target = match req[3] {
        0x01 => {
            let mut buf = [0u8; 6];
            stream
                .read_exact(&mut buf)
                .await
                .map_err(|e| format!("SOCKS5 IPv4 read failed: {e}"))?;
            let ip = Ipv4Addr::new(buf[0], buf[1], buf[2], buf[3]);
            let port = u16::from_be_bytes([buf[4], buf[5]]);
            SocksTarget::Ipv4(ip, port)
        }
        0x03 => {
            let mut len_buf = [0u8; 1];
            stream
                .read_exact(&mut len_buf)
                .await
                .map_err(|e| format!("SOCKS5 domain length read failed: {e}"))?;
            let len = len_buf[0] as usize;
            let mut buf = vec![0u8; len + 2];
            stream
                .read_exact(&mut buf)
                .await
                .map_err(|e| format!("SOCKS5 domain read failed: {e}"))?;
            let host = String::from_utf8_lossy(&buf[..len]).to_string();
            let port = u16::from_be_bytes([buf[len], buf[len + 1]]);
            SocksTarget::Domain(host, port)
        }
        0x04 => {
            let mut buf = [0u8; 18];
            stream
                .read_exact(&mut buf)
                .await
                .map_err(|e| format!("SOCKS5 IPv6 read failed: {e}"))?;
            let mut octets = [0u8; 16];
            octets.copy_from_slice(&buf[..16]);
            let ip = Ipv6Addr::from(octets);
            let port = u16::from_be_bytes([buf[16], buf[17]]);
            SocksTarget::Ipv6(ip, port)
        }
        other => {
            let _ = send_socks5_reply(stream, 0x08).await;
            return Err(format!("Unsupported SOCKS5 ATYP: {other}"));
        }
    };
    Ok(target)
}

/// Sends a standard RFC 1928 reply (`0x00` = succeeded, `0x04` = host unreachable, `0x05` = refused).
pub async fn send_socks5_reply(stream: &mut TcpStream, rep: u8) -> Result<(), String> {
    let reply = [0x05, rep, 0x00, 0x01, 0, 0, 0, 0, 0, 0];
    stream
        .write_all(&reply)
        .await
        .map_err(|e| format!("SOCKS5 reply write failed: {e}"))?;
    stream
        .flush()
        .await
        .map_err(|e| format!("SOCKS5 reply flush failed: {e}"))
}
