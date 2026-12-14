//! In-process WireGuard / AmneziaWG 1.0/1.5 userspace IP stack (`boringtun` + `smoltcp`).
//! Zero external binaries, zero TUN drivers, zero UAC elevation.

use boringtun::noise::{Tunn, TunnResult};
use boringtun::x25519::{PublicKey, StaticSecret};
use smoltcp::iface::{Config, Interface, SocketHandle, SocketSet};
use smoltcp::phy::{Device, DeviceCapabilities, Medium, RxToken, TxToken};
use smoltcp::socket::{tcp, udp};
use smoltcp::time::Instant as SmolInstant;
use smoltcp::wire::{HardwareAddress, IpAddress, IpCidr, IpEndpoint, Ipv4Address};
use std::collections::{HashMap, VecDeque};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};

use super::awg_obfs::{
    build_dns_a_query, deobfuscate_incoming_packet, generate_junk_packets,
    obfuscate_outgoing_packet, parse_dns_a_response, ParsedWgConfig,
};

pub enum StackCommand {
    ResolveDns {
        domain: String,
        reply: oneshot::Sender<Result<Ipv4Addr, String>>,
    },
    ConnectTcp {
        remote: SocketAddrV4,
        from_client: mpsc::Receiver<Vec<u8>>,
        to_client: mpsc::Sender<Vec<u8>>,
        ready: oneshot::Sender<Result<(), String>>,
    },
    Shutdown,
}

struct VirtualIpDevice {
    rx_queue: VecDeque<Vec<u8>>,
    tx_queue: VecDeque<Vec<u8>>,
    mtu: usize,
}

impl VirtualIpDevice {
    fn new(mtu: usize) -> Self {
        Self {
            rx_queue: VecDeque::new(),
            tx_queue: VecDeque::new(),
            mtu,
        }
    }
}

struct VirtualRxToken(Vec<u8>);

impl RxToken for VirtualRxToken {
    fn consume<R, F>(self, f: F) -> R
    where
        F: FnOnce(&[u8]) -> R,
    {
        f(&self.0)
    }
}

struct VirtualTxToken<'a>(&'a mut VecDeque<Vec<u8>>);

impl<'a> TxToken for VirtualTxToken<'a> {
    fn consume<R, F>(self, len: usize, f: F) -> R
    where
        F: FnOnce(&mut [u8]) -> R,
    {
        let mut buf = vec![0u8; len];
        let res = f(&mut buf);
        self.0.push_back(buf);
        res
    }
}

impl Device for VirtualIpDevice {
    type RxToken<'a> = VirtualRxToken where Self: 'a;
    type TxToken<'a> = VirtualTxToken<'a> where Self: 'a;

    fn receive(&mut self, _timestamp: SmolInstant) -> Option<(Self::RxToken<'_>, Self::TxToken<'_>)> {
        let pkt = self.rx_queue.pop_front()?;
        Some((VirtualRxToken(pkt), VirtualTxToken(&mut self.tx_queue)))
    }

    fn transmit(&mut self, _timestamp: SmolInstant) -> Option<Self::TxToken<'_>> {
        Some(VirtualTxToken(&mut self.tx_queue))
    }

    fn capabilities(&self) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::default();
        caps.medium = Medium::Ip;
        caps.max_transmission_unit = self.mtu;
        caps
    }
}

struct PendingDns {
    handle: SocketHandle,
    tx_id: u16,
    deadline: Instant,
    reply: Option<oneshot::Sender<Result<Ipv4Addr, String>>>,
}

struct ActiveTcp {
    handle: SocketHandle,
    from_client: mpsc::Receiver<Vec<u8>>,
    to_client: mpsc::Sender<Vec<u8>>,
    pending_write: VecDeque<u8>,
    ready: Option<oneshot::Sender<Result<(), String>>>,
    client_eof: bool,
    created_at: Instant,
}

/// Runs the userspace `boringtun` + `smoltcp` event loop until `StackCommand::Shutdown` or channel close.
pub async fn run_embedded_awg_stack(
    cfg: ParsedWgConfig,
    mut cmd_rx: mpsc::Receiver<StackCommand>,
) -> Result<(), String> {
    let bind_addr = if cfg.endpoint.is_ipv6() {
        "[::]:0"
    } else {
        "0.0.0.0:0"
    };
    let udp = UdpSocket::bind(bind_addr)
        .await
        .map_err(|e| format!("Не удалось открыть UDP сокет встроенного AWG: {e}"))?;
    udp.connect(cfg.endpoint)
        .await
        .map_err(|e| format!("Не удалось привязать UDP endpoint {}: {e}", cfg.endpoint))?;

    let mut tunn = Tunn::new(
        StaticSecret::from(cfg.private_key),
        PublicKey::from(cfg.peer_public_key),
        cfg.preshared_key,
        cfg.keepalive,
        1,
        None,
    );

    let start = Instant::now();
    let now_smol = |s: Instant| SmolInstant::from_millis(s.elapsed().as_millis() as i64);

    let mut device = VirtualIpDevice::new(cfg.mtu);
    let mut iface = Interface::new(Config::new(HardwareAddress::Ip), &mut device, now_smol(start));
    let o_cli = cfg.client_ipv4.octets();
    let client_ip = Ipv4Address::new(o_cli[0], o_cli[1], o_cli[2], o_cli[3]);
    iface.update_ip_addrs(|addrs| {
        let _ = addrs.push(IpCidr::new(IpAddress::Ipv4(client_ip), 32));
    });
    let _ = iface
        .routes_mut()
        .add_default_ipv4_route(Ipv4Address::new(0, 0, 0, 1));

    let mut sockets = SocketSet::new(vec![]);
    let mut tcp_sessions: HashMap<u32, ActiveTcp> = HashMap::new();
    let mut dns_queries: HashMap<u32, PendingDns> = HashMap::new();
    let mut next_id: u32 = 1;
    let mut next_ephemeral_port: u16 = 41000;

    let mut wg_buf = vec![0u8; 65536];
    let mut udp_rx_buf = vec![0u8; 65536];
    let mut scratch = vec![0u8; 16384];

    // Send initial WireGuard / AmneziaWG handshake immediately.
    if let TunnResult::WriteToNetwork(hs) = tunn.format_handshake_initiation(&mut wg_buf, false) {
        send_wg_wire(&udp, hs, &cfg.obfs).await;
    }

    let mut tick = tokio::time::interval(Duration::from_millis(8));
    let mut timer_tick = tokio::time::interval(Duration::from_millis(250));

    loop {
        tokio::select! {
            biased;
            cmd = cmd_rx.recv() => {
                match cmd {
                    None | Some(StackCommand::Shutdown) => break,
                    Some(StackCommand::ResolveDns { domain, reply }) => {
                        let port = alloc_port(&mut next_ephemeral_port);
                        let id = alloc_id(&mut next_id);
                        let tx_id = (id as u16).wrapping_mul(251).wrapping_add(0x41A7);
                        match build_dns_a_query(&domain, tx_id) {
                            Ok(query) => {
                                let mut sock = udp::Socket::new(
                                    udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0u8; 2048]),
                                    udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0u8; 2048]),
                                );
                                if sock.bind(port).is_ok() {
                                    let o_dns = cfg.dns_ipv4.octets();
                                    let dns_ep = IpEndpoint::new(
                                        IpAddress::Ipv4(Ipv4Address::new(o_dns[0], o_dns[1], o_dns[2], o_dns[3])),
                                        53,
                                    );
                                    if sock.send_slice(&query, dns_ep).is_ok() {
                                        let handle = sockets.add(sock);
                                        dns_queries.insert(id, PendingDns {
                                            handle,
                                            tx_id,
                                            deadline: Instant::now() + Duration::from_secs(5),
                                            reply: Some(reply),
                                        });
                                    } else {
                                        let _ = reply.send(Err("Очередь DNS переполнена".to_string()));
                                    }
                                } else {
                                    let _ = reply.send(Err("Не удалось открыть UDP порт для DNS".to_string()));
                                }
                            }
                            Err(e) => {
                                let _ = reply.send(Err(e));
                            }
                        }
                    }
                    Some(StackCommand::ConnectTcp { remote, from_client, to_client, ready }) => {
                        let local_port = alloc_port(&mut next_ephemeral_port);
                        let id = alloc_id(&mut next_id);
                        let mut sock = tcp::Socket::new(
                            tcp::SocketBuffer::new(vec![0u8; 65536]),
                            tcp::SocketBuffer::new(vec![0u8; 65536]),
                        );
                        sock.set_keep_alive(Some(smoltcp::time::Duration::from_secs(20)));
                        let o_rem = match remote.ip() {
                            std::net::IpAddr::V4(v4) => v4.octets(),
                            std::net::IpAddr::V6(_) => [0, 0, 0, 0],
                        };
                        let remote_ep = IpEndpoint::new(
                            IpAddress::Ipv4(Ipv4Address::new(o_rem[0], o_rem[1], o_rem[2], o_rem[3])),
                            remote.port(),
                        );
                        match sock.connect(iface.context(), remote_ep, local_port) {
                            Ok(()) => {
                                let handle = sockets.add(sock);
                                tcp_sessions.insert(id, ActiveTcp {
                                    handle,
                                    from_client,
                                    to_client,
                                    pending_write: VecDeque::new(),
                                    ready: Some(ready),
                                    client_eof: false,
                                    created_at: Instant::now(),
                                });
                            }
                            Err(err) => {
                                let _ = ready.send(Err(format!("smoltcp connect error: {err:?}")));
                            }
                        }
                    }
                }
            }
            recv_res = udp.recv(&mut udp_rx_buf) => {
                if let Ok(n) = recv_res {
                    if let Some(wg_pkt) = deobfuscate_incoming_packet(&udp_rx_buf[..n], &cfg.obfs) {
                        match tunn.decapsulate(None, &wg_pkt, &mut wg_buf) {
                            TunnResult::WriteToTunnelV4(ip_pkt, _) => {
                                device.rx_queue.push_back(ip_pkt.to_vec());
                            }
                            TunnResult::WriteToNetwork(resp) => {
                                send_wg_wire(&udp, resp, &cfg.obfs).await;
                                while let TunnResult::WriteToNetwork(more) =
                                    tunn.decapsulate(None, &[], &mut wg_buf)
                                {
                                    send_wg_wire(&udp, more, &cfg.obfs).await;
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ = timer_tick.tick() => {
                if let TunnResult::WriteToNetwork(pkt) = tunn.update_timers(&mut wg_buf) {
                    send_wg_wire(&udp, pkt, &cfg.obfs).await;
                }
            }
            _ = tick.tick() => {}
        }

        // Pump smoltcp interface + active TCP/DNS sockets.
        let now = now_smol(start);
        iface.poll(now, &mut device, &mut sockets);
        pump_dns_sockets(&mut sockets, &mut dns_queries, &mut scratch);
        pump_tcp_sockets(&mut sockets, &mut tcp_sessions, &mut scratch);
        iface.poll(now_smol(start), &mut device, &mut sockets);

        // Encapsulate outgoing IP packets through WireGuard / AmneziaWG 1.5.
        while let Some(ip_pkt) = device.tx_queue.pop_front() {
            if let TunnResult::WriteToNetwork(wire) = tunn.encapsulate(&ip_pkt, &mut wg_buf) {
                send_wg_wire(&udp, wire, &cfg.obfs).await;
            }
        }
    }

    Ok(())
}

async fn send_wg_wire(
    udp: &UdpSocket,
    wg_pkt: &[u8],
    obfs: &torrserver_core::AwgObfsParams,
) {
    let is_handshake_init = wg_pkt.len() >= 4
        && u32::from_le_bytes([wg_pkt[0], wg_pkt[1], wg_pkt[2], wg_pkt[3]]) == 1;
    if is_handshake_init {
        for junk in generate_junk_packets(obfs) {
            let _ = udp.send(&junk).await;
        }
    }
    let wire = obfuscate_outgoing_packet(wg_pkt, obfs);
    let _ = udp.send(&wire).await;
}

fn pump_dns_sockets(
    sockets: &mut SocketSet<'_>,
    dns_queries: &mut HashMap<u32, PendingDns>,
    scratch: &mut [u8],
) {
    let now = Instant::now();
    let mut done_ids = Vec::new();
    for (&id, q) in dns_queries.iter_mut() {
        let sock = sockets.get_mut::<udp::Socket>(q.handle);
        if sock.can_recv() {
            if let Ok((len, _)) = sock.recv_slice(scratch) {
                if let Some(ip) = parse_dns_a_response(&scratch[..len], q.tx_id) {
                    if let Some(tx) = q.reply.take() {
                        let _ = tx.send(Ok(ip));
                    }
                    done_ids.push(id);
                    continue;
                }
            }
        }
        if now >= q.deadline {
            if let Some(tx) = q.reply.take() {
                let _ = tx.send(Err("Таймаут DNS-запроса внутри туннеля AmneziaWG".to_string()));
            }
            done_ids.push(id);
        }
    }
    for id in done_ids {
        if let Some(q) = dns_queries.remove(&id) {
            sockets.remove(q.handle);
        }
    }
}

fn pump_tcp_sockets(
    sockets: &mut SocketSet<'_>,
    tcp_sessions: &mut HashMap<u32, ActiveTcp>,
    scratch: &mut [u8],
) {
    let now = Instant::now();
    let mut remove_ids = Vec::new();
    for (&id, sess) in tcp_sessions.iter_mut() {
        let sock = sockets.get_mut::<tcp::Socket>(sess.handle);
        let state = sock.state();

        if sess.ready.is_some() {
            if state == tcp::State::Established {
                if let Some(tx) = sess.ready.take() {
                    let _ = tx.send(Ok(()));
                }
            } else if state == tcp::State::Closed
                || now.duration_since(sess.created_at) > Duration::from_secs(12)
            {
                if let Some(tx) = sess.ready.take() {
                    let _ = tx.send(Err("Таймаут TCP-соединения через встроенный AWG".to_string()));
                }
                sock.abort();
                remove_ids.push(id);
                continue;
            }
        }

        if !sess.client_eof && sess.pending_write.len() < 65536 {
            loop {
                match sess.from_client.try_recv() {
                    Ok(chunk) if !chunk.is_empty() => sess.pending_write.extend(chunk),
                    Ok(_) => {}
                    Err(mpsc::error::TryRecvError::Empty) => break,
                    Err(mpsc::error::TryRecvError::Disconnected) => {
                        sess.client_eof = true;
                        break;
                    }
                }
                if sess.pending_write.len() >= 65536 {
                    break;
                }
            }
        }

        if sock.can_send() && !sess.pending_write.is_empty() {
            let (head, _) = sess.pending_write.as_slices();
            if !head.is_empty() {
                if let Ok(sent) = sock.send_slice(head) {
                    sess.pending_write.drain(..sent);
                }
            }
        }

        if sess.client_eof && sess.pending_write.is_empty() && sock.may_send() {
            sock.close();
        }

        while sock.can_recv() {
            match sock.recv_slice(scratch) {
                Ok(n) if n > 0 => {
                    if sess.to_client.try_send(scratch[..n].to_vec()).is_err() {
                        sock.abort();
                        remove_ids.push(id);
                        break;
                    }
                }
                _ => break,
            }
        }

        if state == tcp::State::Closed
            || (state == tcp::State::CloseWait && sess.client_eof && sess.pending_write.is_empty())
        {
            remove_ids.push(id);
        }
    }

    for id in remove_ids {
        if let Some(sess) = tcp_sessions.remove(&id) {
            sockets.remove(sess.handle);
        }
    }
}

fn alloc_id(counter: &mut u32) -> u32 {
    let v = *counter;
    *counter = counter.wrapping_add(1).max(1);
    v
}

fn alloc_port(port: &mut u16) -> u16 {
    let p = *port;
    *port = if *port >= 60999 { 41000 } else { *port + 1 };
    p
}
