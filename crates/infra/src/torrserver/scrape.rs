use std::collections::HashMap;
use std::net::{ToSocketAddrs, UdpSocket};
use std::time::Duration;

const BEP15_PROTOCOL_ID: u64 = 0x417_2710_1980;
const ACTION_CONNECT: u32 = 0;
const ACTION_SCRAPE: u32 = 2;
const CHUNK_LIMIT: usize = 50;

const PUBLIC_UDP_TRACKERS: &[&str] = &[
    "tracker.opentrackr.org:1337",
    "open.stealth.si:80",
    "tracker.torrent.eu.org:451",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SwarmCounts {
    pub seeds: u32,
    pub peers: u32,
}

/// Queries public BEP-15 UDP trackers in batched packets (up to 50 infohashes per datagram)
/// to populate live `(seeds, peers)` for idle TorrServer torrents without waking the swarm.
pub fn scrape_udp_trackers_blocking(hashes: &[String]) -> HashMap<String, SwarmCounts> {
    let valid: Vec<(String, [u8; 20])> = hashes
        .iter()
        .filter_map(|h| {
            let norm = h.trim().to_ascii_lowercase();
            decode_hex_infohash(&norm).map(|bytes| (norm, bytes))
        })
        .collect();
    if valid.is_empty() {
        return HashMap::new();
    }

    let mut totals: HashMap<String, SwarmCounts> = HashMap::new();
    for tracker in PUBLIC_UDP_TRACKERS {
        let Ok(mut addrs) = tracker.to_socket_addrs() else {
            continue;
        };
        let Some(addr) = addrs.find(|a| a.is_ipv4()).or_else(|| addrs.next()) else {
            continue;
        };
        let bind_addr = if addr.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
        let Ok(sock) = UdpSocket::bind(bind_addr) else {
            continue;
        };
        let _ = sock.set_read_timeout(Some(Duration::from_millis(1800)));
        let _ = sock.set_write_timeout(Some(Duration::from_millis(1200)));
        if sock.connect(addr).is_err() {
            continue;
        }

        let Some(conn_id) = udp_connect(&sock) else {
            continue;
        };

        for chunk in valid.chunks(CHUNK_LIMIT) {
            if let Some(stats) = udp_scrape_chunk(&sock, conn_id, chunk) {
                for (hash, swarm) in stats {
                    let entry = totals.entry(hash).or_default();
                    if swarm.seeds > entry.seeds {
                        entry.seeds = swarm.seeds;
                    }
                    if swarm.peers > entry.peers {
                        entry.peers = swarm.peers;
                    }
                }
            }
        }
    }
    totals
}

fn udp_connect(sock: &UdpSocket) -> Option<u64> {
    let tx_id = random_tx_id();
    let req = build_connect_request(tx_id);
    sock.send(&req).ok()?;
    let mut buf = [0u8; 64];
    let n = sock.recv(&mut buf).ok()?;
    parse_connect_response(&buf[..n], tx_id)
}

fn udp_scrape_chunk(
    sock: &UdpSocket,
    conn_id: u64,
    chunk: &[(String, [u8; 20])],
) -> Option<Vec<(String, SwarmCounts)>> {
    let tx_id = random_tx_id();
    let raw_hashes: Vec<[u8; 20]> = chunk.iter().map(|(_, b)| *b).collect();
    let req = build_scrape_request(conn_id, tx_id, &raw_hashes);
    sock.send(&req).ok()?;

    let mut buf = vec![0u8; 16 + 12 * chunk.len() + 64];
    let n = sock.recv(&mut buf).ok()?;
    let counts = parse_scrape_response(&buf[..n], tx_id, chunk.len())?;
    Some(
        chunk
            .iter()
            .zip(counts)
            .map(|((h, _), c)| (h.clone(), c))
            .collect(),
    )
}

fn build_connect_request(tx_id: u32) -> [u8; 16] {
    let mut out = [0u8; 16];
    out[0..8].copy_from_slice(&BEP15_PROTOCOL_ID.to_be_bytes());
    out[8..12].copy_from_slice(&ACTION_CONNECT.to_be_bytes());
    out[12..16].copy_from_slice(&tx_id.to_be_bytes());
    out
}

fn parse_connect_response(buf: &[u8], expected_tx: u32) -> Option<u64> {
    if buf.len() < 16 {
        return None;
    }
    let action = u32::from_be_bytes(buf[0..4].try_into().ok()?);
    let tx = u32::from_be_bytes(buf[4..8].try_into().ok()?);
    if action != ACTION_CONNECT || tx != expected_tx {
        return None;
    }
    Some(u64::from_be_bytes(buf[8..16].try_into().ok()?))
}

fn build_scrape_request(conn_id: u64, tx_id: u32, hashes: &[[u8; 20]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + 20 * hashes.len());
    out.extend_from_slice(&conn_id.to_be_bytes());
    out.extend_from_slice(&ACTION_SCRAPE.to_be_bytes());
    out.extend_from_slice(&tx_id.to_be_bytes());
    for h in hashes {
        out.extend_from_slice(h);
    }
    out
}

fn parse_scrape_response(buf: &[u8], expected_tx: u32, count: usize) -> Option<Vec<SwarmCounts>> {
    if buf.len() < 8 {
        return None;
    }
    let action = u32::from_be_bytes(buf[0..4].try_into().ok()?);
    let tx = u32::from_be_bytes(buf[4..8].try_into().ok()?);
    if action != ACTION_SCRAPE || tx != expected_tx {
        return None;
    }
    let available = (buf.len() - 8) / 12;
    let take_n = available.min(count);
    let mut out = Vec::with_capacity(take_n);
    for i in 0..take_n {
        let off = 8 + i * 12;
        let seeds = u32::from_be_bytes(buf[off..off + 4].try_into().ok()?);
        let leechers = u32::from_be_bytes(buf[off + 8..off + 12].try_into().ok()?);
        out.push(SwarmCounts {
            seeds,
            peers: seeds.saturating_add(leechers),
        });
    }
    Some(out)
}

pub fn decode_hex_infohash(hex: &str) -> Option<[u8; 20]> {
    let bytes = hex.as_bytes();
    if bytes.len() != 40 {
        return None;
    }
    let mut out = [0u8; 20];
    for i in 0..20 {
        let hi = hex_nibble(bytes[i * 2])?;
        let lo = hex_nibble(bytes[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Some(out)
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn random_tx_id() -> u32 {
    let mut b = [0u8; 4];
    let _ = getrandom::getrandom(&mut b);
    u32::from_be_bytes(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_bep15_scrape_packets() {
        let h = decode_hex_infohash("14bdc5ab4020938baa119d9535bc95f55fba8519").expect("hash");
        let req = build_scrape_request(0x1122_3344_5566_7788, 99, &[h]);
        assert_eq!(req.len(), 36);
        assert_eq!(&req[16..36], &h);

        let mut resp = Vec::new();
        resp.extend_from_slice(&ACTION_SCRAPE.to_be_bytes());
        resp.extend_from_slice(&99u32.to_be_bytes());
        resp.extend_from_slice(&42u32.to_be_bytes()); // seeders
        resp.extend_from_slice(&500u32.to_be_bytes()); // completed
        resp.extend_from_slice(&8u32.to_be_bytes()); // leechers
        let parsed = parse_scrape_response(&resp, 99, 1).expect("scrape");
        assert_eq!(parsed[0], SwarmCounts { seeds: 42, peers: 50 });
    }
}
