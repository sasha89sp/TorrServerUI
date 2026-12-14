//! AmneziaWG 1.0/1.5 config parsing, wire-level packet obfuscation (`Jc`, `Jmin`, `Jmax`, `S1`,
//! `S2`, `H1`..`H4`), AWG 2.0+ detection, and minimal RFC 1035 DNS A-record codec for in-tunnel
//! `socks5h://` domain resolution.

use base64::Engine as _;
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs};
use torrserver_core::{detect_awg2_unsupported_params, parse_awg_obfs_params, AwgObfsParams};

#[derive(Debug, Clone)]
pub enum AwgConfigError {
    Awg2Unsupported(Vec<String>),
    Invalid(String),
}

#[derive(Debug, Clone)]
pub struct ParsedWgConfig {
    pub private_key: [u8; 32],
    pub peer_public_key: [u8; 32],
    pub preshared_key: Option<[u8; 32]>,
    pub client_ipv4: Ipv4Addr,
    pub dns_ipv4: Ipv4Addr,
    pub endpoint: SocketAddr,
    pub keepalive: Option<u16>,
    pub mtu: usize,
    pub obfs: AwgObfsParams,
}

/// Parses a prepared WireGuard / AmneziaWG 1.0/1.5 INI configuration for `EmbeddedRustAwgBackend`.
/// Returns `AwgConfigError::Awg2Unsupported` when AWG 2.0/3.0+ keys (`I1`–`I5`, `S3`/`S4`) are found.
pub fn parse_embedded_wg_config(prepared_ini: &str) -> Result<ParsedWgConfig, AwgConfigError> {
    let awg2_keys = detect_awg2_unsupported_params(prepared_ini);
    if !awg2_keys.is_empty() {
        return Err(AwgConfigError::Awg2Unsupported(awg2_keys));
    }

    let mut private_key: Option<[u8; 32]> = None;
    let mut peer_public_key: Option<[u8; 32]> = None;
    let mut preshared_key: Option<[u8; 32]> = None;
    let mut client_ipv4 = Ipv4Addr::new(10, 8, 1, 2);
    let mut dns_ipv4 = Ipv4Addr::new(1, 1, 1, 1);
    let mut endpoint_raw = String::new();
    let mut keepalive: Option<u16> = Some(25);
    let mut mtu: usize = 1280;

    for line in prepared_ini.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with(';')
            || trimmed.starts_with('[')
        {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match key.as_str() {
            "privatekey" => {
                private_key = Some(decode_wg_key(val, "PrivateKey")?);
            }
            "publickey" => {
                peer_public_key = Some(decode_wg_key(val, "PublicKey")?);
            }
            "presharedkey" if !val.is_empty() => {
                preshared_key = Some(decode_wg_key(val, "PresharedKey")?);
            }
            "address" => {
                for item in val.split(',') {
                    let ip_str = item.trim().split('/').next().unwrap_or("");
                    if let Ok(ip) = ip_str.parse::<Ipv4Addr>() {
                        client_ipv4 = ip;
                        break;
                    }
                }
            }
            "dns" => {
                for item in val.split(',') {
                    if let Ok(ip) = item.trim().parse::<Ipv4Addr>() {
                        dns_ipv4 = ip;
                        break;
                    }
                }
            }
            "endpoint" if !val.is_empty() => {
                endpoint_raw = val.to_string();
            }
            "persistentkeepalive" => {
                if let Ok(secs) = val.parse::<u16>() {
                    keepalive = if secs == 0 { None } else { Some(secs) };
                }
            }
            "mtu" => {
                if let Ok(m) = val.parse::<usize>() {
                    mtu = m.clamp(1200, 1440);
                }
            }
            _ => {}
        }
    }

    let private_key = private_key
        .ok_or_else(|| AwgConfigError::Invalid("В конфиге отсутствует PrivateKey.".to_string()))?;
    let peer_public_key = peer_public_key
        .ok_or_else(|| AwgConfigError::Invalid("В конфиге отсутствует PublicKey.".to_string()))?;
    if endpoint_raw.is_empty() {
        return Err(AwgConfigError::Invalid(
            "В конфиге отсутствует Endpoint.".to_string(),
        ));
    }

    let endpoint = resolve_endpoint_sockaddr(&endpoint_raw)?;
    let obfs = parse_awg_obfs_params(prepared_ini);

    Ok(ParsedWgConfig {
        private_key,
        peer_public_key,
        preshared_key,
        client_ipv4,
        dns_ipv4,
        endpoint,
        keepalive,
        mtu,
        obfs,
    })
}

fn decode_wg_key(b64: &str, label: &str) -> Result<[u8; 32], AwgConfigError> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| AwgConfigError::Invalid(format!("Некорректный base64 для {label}: {e}")))?;
    if bytes.len() != 32 {
        return Err(AwgConfigError::Invalid(format!(
            "Ожидался 32-байтный ключ для {label}, получено {} байт",
            bytes.len()
        )));
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes);
    Ok(out)
}

fn resolve_endpoint_sockaddr(endpoint_raw: &str) -> Result<SocketAddr, AwgConfigError> {
    if let Ok(addr) = endpoint_raw.parse::<SocketAddr>() {
        return Ok(addr);
    }
    endpoint_raw
        .to_socket_addrs()
        .ok()
        .and_then(|mut it| it.find(|a| a.is_ipv4()).or_else(|| endpoint_raw.to_socket_addrs().ok().and_then(|mut i| i.next())))
        .ok_or_else(|| {
            AwgConfigError::Invalid(format!(
                "Не удалось разрешить Endpoint «{endpoint_raw}» в IP-адрес."
            ))
        })
}

fn fill_random_bytes(buf: &mut [u8]) {
    if getrandom::getrandom(buf).is_err() {
        let seed = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(1) as u64;
        let mut s = seed ^ 0x9E37_79B9_7F4A_7C15;
        for b in buf.iter_mut() {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
            *b = (s >> 33) as u8;
        }
    }
}

/// Generates `Jc` random junk UDP packets of length in `[Jmin..=Jmax]` prior to a HandshakeInit.
pub fn generate_junk_packets(obfs: &AwgObfsParams) -> Vec<Vec<u8>> {
    if obfs.jc == 0 {
        return Vec::new();
    }
    let min_len = obfs.jmin.max(1) as usize;
    let max_len = obfs.jmax.max(obfs.jmin).max(1) as usize;
    let span = (max_len - min_len).saturating_add(1);
    let mut packets = Vec::with_capacity(obfs.jc as usize);
    let mut rnd = [0u8; 2];
    for _ in 0..obfs.jc {
        fill_random_bytes(&mut rnd);
        let len = min_len + (u16::from_le_bytes(rnd) as usize % span);
        let mut pkt = vec![0u8; len];
        fill_random_bytes(&mut pkt);
        packets.push(pkt);
    }
    packets
}

/// Applies AmneziaWG 1.0/1.5 wire obfuscation (`S1`/`S2` prefix + `H1`..`H4` header mapping).
pub fn obfuscate_outgoing_packet(pkt: &[u8], obfs: &AwgObfsParams) -> Vec<u8> {
    if pkt.len() < 4 || obfs.is_standard_wg() {
        return pkt.to_vec();
    }
    let msg_type = u32::from_le_bytes([pkt[0], pkt[1], pkt[2], pkt[3]]);
    let (pad_len, mapped_header) = match msg_type {
        1 => (obfs.s1 as usize, obfs.h1),
        2 => (obfs.s2 as usize, obfs.h2),
        3 => (0, obfs.h3),
        4 => (0, obfs.h4),
        _ => return pkt.to_vec(),
    };
    let mut out = vec![0u8; pad_len + pkt.len()];
    if pad_len > 0 {
        fill_random_bytes(&mut out[..pad_len]);
    }
    out[pad_len..].copy_from_slice(pkt);
    out[pad_len..pad_len + 4].copy_from_slice(&mapped_header.to_le_bytes());
    out
}

/// Reverses AmneziaWG 1.0/1.5 obfuscation back to standard WireGuard packet framing (`1`..`4`).
pub fn deobfuscate_incoming_packet(pkt: &[u8], obfs: &AwgObfsParams) -> Option<Vec<u8>> {
    if obfs.is_standard_wg() {
        return Some(pkt.to_vec());
    }
    let s1 = obfs.s1 as usize;
    let s2 = obfs.s2 as usize;

    // HandshakeResponse (WG size 92 + S2)
    if pkt.len() == 92 + s2 && pkt.len() >= s2 + 4 {
        let h = u32::from_le_bytes([pkt[s2], pkt[s2 + 1], pkt[s2 + 2], pkt[s2 + 3]]);
        if h == obfs.h2 {
            let mut out = pkt[s2..].to_vec();
            out[0..4].copy_from_slice(&2u32.to_le_bytes());
            return Some(out);
        }
    }
    // HandshakeInit (WG size 148 + S1)
    if pkt.len() == 148 + s1 && pkt.len() >= s1 + 4 {
        let h = u32::from_le_bytes([pkt[s1], pkt[s1 + 1], pkt[s1 + 2], pkt[s1 + 3]]);
        if h == obfs.h1 {
            let mut out = pkt[s1..].to_vec();
            out[0..4].copy_from_slice(&1u32.to_le_bytes());
            return Some(out);
        }
    }
    if pkt.len() >= 4 {
        let h = u32::from_le_bytes([pkt[0], pkt[1], pkt[2], pkt[3]]);
        let mapped = if h == obfs.h4 {
            Some(4u32)
        } else if h == obfs.h3 {
            Some(3u32)
        } else {
            None
        };
        if let Some(wg_type) = mapped {
            let mut out = pkt.to_vec();
            out[0..4].copy_from_slice(&wg_type.to_le_bytes());
            return Some(out);
        }
    }
    None
}

/// Builds a minimal RFC 1035 DNS A-record query packet (recursion desired).
pub fn build_dns_a_query(domain: &str, tx_id: u16) -> Result<Vec<u8>, String> {
    let mut buf = Vec::with_capacity(64);
    buf.extend_from_slice(&tx_id.to_be_bytes());
    buf.extend_from_slice(&[0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
    for label in domain.trim_end_matches('.').split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            return Err(format!("Некорректное доменное имя для DNS: {domain}"));
        }
        buf.push(bytes.len() as u8);
        buf.extend_from_slice(bytes);
    }
    buf.push(0);
    buf.extend_from_slice(&[0x00, 0x01, 0x00, 0x01]); // QTYPE=A, QCLASS=IN
    Ok(buf)
}

/// Extracts the first IPv4 A record from a raw RFC 1035 DNS response packet.
pub fn parse_dns_a_response(pkt: &[u8], expected_tx_id: u16) -> Option<Ipv4Addr> {
    if pkt.len() < 12 {
        return None;
    }
    if u16::from_be_bytes([pkt[0], pkt[1]]) != expected_tx_id {
        return None;
    }
    let qdcount = u16::from_be_bytes([pkt[4], pkt[5]]) as usize;
    let ancount = u16::from_be_bytes([pkt[6], pkt[7]]) as usize;
    let mut pos = 12usize;
    for _ in 0..qdcount {
        pos = skip_dns_name(pkt, pos)?;
        pos = pos.checked_add(4)?;
        if pos > pkt.len() {
            return None;
        }
    }
    for _ in 0..ancount {
        pos = skip_dns_name(pkt, pos)?;
        if pos + 10 > pkt.len() {
            return None;
        }
        let rtype = u16::from_be_bytes([pkt[pos], pkt[pos + 1]]);
        let rclass = u16::from_be_bytes([pkt[pos + 2], pkt[pos + 3]]);
        let rdlen = u16::from_be_bytes([pkt[pos + 8], pkt[pos + 9]]) as usize;
        pos += 10;
        if pos + rdlen > pkt.len() {
            return None;
        }
        if rtype == 1 && rclass == 1 && rdlen == 4 {
            return Some(Ipv4Addr::new(
                pkt[pos],
                pkt[pos + 1],
                pkt[pos + 2],
                pkt[pos + 3],
            ));
        }
        pos += rdlen;
    }
    None
}

fn skip_dns_name(pkt: &[u8], mut pos: usize) -> Option<usize> {
    let mut jumps = 0u8;
    while pos < pkt.len() {
        let len = pkt[pos];
        if len == 0 {
            return Some(pos + 1);
        }
        if (len & 0xC0) == 0xC0 {
            return (pos + 2 <= pkt.len()).then_some(pos + 2);
        }
        pos = pos.checked_add(1 + len as usize)?;
        jumps = jumps.saturating_add(1);
        if jumps > 64 {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_awg15_headers_and_padding() {
        let obfs = AwgObfsParams {
            jc: 3,
            jmin: 20,
            jmax: 40,
            s1: 16,
            s2: 24,
            h1: 11111,
            h2: 22222,
            h3: 33333,
            h4: 44444,
        };
        let mut resp = vec![0u8; 92];
        resp[0..4].copy_from_slice(&2u32.to_le_bytes());
        resp[8] = 0xAB;
        let wire = obfuscate_outgoing_packet(&resp, &obfs);
        assert_eq!(wire.len(), 92 + 24);
        let decoded = deobfuscate_incoming_packet(&wire, &obfs).expect("decode resp");
        assert_eq!(decoded, resp);

        let junk = generate_junk_packets(&obfs);
        assert_eq!(junk.len(), 3);
        assert!(junk.iter().all(|p| (20..=40).contains(&p.len())));
    }
}
