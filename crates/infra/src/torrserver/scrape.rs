use std::collections::{HashMap, HashSet};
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
    "explodie.org:6969",
    "exodus.desync.com:6969",
    "tracker.openbittorrent.com:6969",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SwarmCounts {
    pub seeds: u32,
    pub peers: u32,
}

pub fn extract_udp_tracker_addrs(magnet: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(q) = magnet.split_once('?').map(|(_, q)| q) else {
        return out;
    };
    for pair in q.split('&') {
        let Some((k, v)) = pair.split_once('=') else { continue; };
        if !k.eq_ignore_ascii_case("tr") {
            continue;
        }
        let decoded = v
            .replace("%3A", ":")
            .replace("%3a", ":")
            .replace("%2F", "/")
            .replace("%2f", "/");
        if let Some(rest) = decoded.trim().strip_prefix("udp://") {
            let host_port = rest.split('/').next().unwrap_or("").trim();
            if host_port.contains(':') && !host_port.contains(' ') && !out.iter().any(|s| s == host_port) {
                out.push(host_port.to_string());
            }
        }
    }
    out
}

/// Queries public + magnet-specific BEP-15 UDP trackers concurrently across tracker hosts
/// to populate live `(seeds, peers)` without waking the torrent swarm.
pub fn scrape_udp_trackers_blocking(hashes: &[String]) -> HashMap<String, SwarmCounts> {
    let pairs: Vec<(String, String)> = hashes.iter().map(|h| (h.clone(), String::new())).collect();
    scrape_udp_targets_blocking(&pairs)
}

/// Concurrent BEP-15 UDP scraper supporting per-torrent magnet trackers + public UDP trackers.
pub fn scrape_udp_targets_blocking(targets: &[(String, String)]) -> HashMap<String, SwarmCounts> {
    let mut valid_hashes: HashMap<String, [u8; 20]> = HashMap::new();
    let mut by_tracker: HashMap<String, Vec<(String, [u8; 20])>> = HashMap::new();
    let mut seen_per_tracker: HashMap<String, HashSet<String>> = HashMap::new();

    for (raw_hash, magnet) in targets {
        let norm = raw_hash.trim().to_ascii_lowercase();
        let Some(bytes) = decode_hex_infohash(&norm) else {
            continue;
        };
        valid_hashes.insert(norm.clone(), bytes);

        for tr in PUBLIC_UDP_TRACKERS {
            let tr_s = (*tr).to_string();
            if seen_per_tracker.entry(tr_s.clone()).or_default().insert(norm.clone()) {
                by_tracker.entry(tr_s).or_default().push((norm.clone(), bytes));
            }
        }
        for tr_s in extract_udp_tracker_addrs(magnet).into_iter().take(4) {
            if seen_per_tracker.entry(tr_s.clone()).or_default().insert(norm.clone()) {
                by_tracker.entry(tr_s).or_default().push((norm.clone(), bytes));
            }
        }
    }
    if valid_hashes.is_empty() {
        return HashMap::new();
    }

    let mut tracker_jobs: Vec<(String, Vec<(String, [u8; 20])>)> = by_tracker.into_iter().collect();
    tracker_jobs.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
    tracker_jobs.truncate(10);

    let totals = std::sync::Mutex::new(HashMap::<String, SwarmCounts>::new());
    std::thread::scope(|s| {
        for (tracker, items) in &tracker_jobs {
            let totals_ref = &totals;
            s.spawn(move || {
                let res = scrape_single_tracker(tracker, items);
                if let Ok(mut guard) = totals_ref.lock() {
                    for (hash, swarm) in res {
                        let entry = guard.entry(hash).or_default();
                        if swarm.seeds > entry.seeds {
                            entry.seeds = swarm.seeds;
                        }
                        if swarm.peers > entry.peers {
                            entry.peers = swarm.peers;
                        }
                    }
                }
            });
        }
    });

    totals.into_inner().unwrap_or_default()
}

fn scrape_single_tracker(tracker: &str, valid: &[(String, [u8; 20])]) -> HashMap<String, SwarmCounts> {
    let mut out = HashMap::new();
    let Ok(mut addrs) = tracker.to_socket_addrs() else {
        return out;
    };
    let Some(addr) = addrs.find(|a| a.is_ipv4()).or_else(|| addrs.next()) else {
        return out;
    };
    let bind_addr = if addr.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
    let Ok(sock) = UdpSocket::bind(bind_addr) else {
        return out;
    };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(1200)));
    let _ = sock.set_write_timeout(Some(Duration::from_millis(900)));
    if sock.connect(addr).is_err() {
        return out;
    }
    let Some(conn_id) = udp_connect(&sock) else {
        return out;
    };
    for chunk in valid.chunks(CHUNK_LIMIT) {
        if let Some(stats) = udp_scrape_chunk(&sock, conn_id, chunk) {
            for (hash, swarm) in stats {
                let entry = out.entry(hash).or_default();
                if swarm.seeds > entry.seeds {
                    entry.seeds = swarm.seeds;
                }
                if swarm.peers > entry.peers {
                    entry.peers = swarm.peers;
                }
            }
        }
    }
    out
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
