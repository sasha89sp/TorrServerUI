//! Embedded pure-Rust AmneziaWG 1.0/1.5 SOCKS5h backend (`feature = "embedded-awg"`).
//! Runs completely in-process with zero external binaries and zero TUN/UAC requirements.

use std::sync::{Arc, Mutex};
use torrserver_core::{AmneziaConfigEntry, VpnBackendKind};

use super::traffic::VpnTrafficCounter;
use super::{VpnBackend, VpnStartError};

#[cfg(feature = "embedded-awg")]
use std::net::{Ipv4Addr, SocketAddrV4};
#[cfg(feature = "embedded-awg")]
use tokio::io::{AsyncReadExt, AsyncWriteExt};
#[cfg(feature = "embedded-awg")]
use tokio::net::{TcpListener, TcpStream};
#[cfg(feature = "embedded-awg")]
use tokio::sync::{mpsc, oneshot};

pub struct EmbeddedRustAwgBackend {
    #[cfg(feature = "embedded-awg")]
    rt_handle: tokio::runtime::Handle,
    #[cfg(feature = "embedded-awg")]
    traffic: Arc<VpnTrafficCounter>,
    inner: Mutex<EmbeddedInner>,
}

struct EmbeddedInner {
    socks_port: u16,
    active_config_id: Option<String>,
    active_config_name: String,
    #[cfg(feature = "embedded-awg")]
    cmd_tx: Option<mpsc::Sender<super::embedded_awg_stack::StackCommand>>,
    #[cfg(feature = "embedded-awg")]
    server_abort: Option<tokio::task::AbortHandle>,
    #[cfg(feature = "embedded-awg")]
    stack_abort: Option<tokio::task::AbortHandle>,
}

impl EmbeddedRustAwgBackend {
    pub fn new(
        socks_port: u16,
        rt_handle: tokio::runtime::Handle,
        traffic: Arc<VpnTrafficCounter>,
    ) -> Self {
        let port = if socks_port < 1024 { 10808 } else { socks_port };
        #[cfg(not(feature = "embedded-awg"))]
        let _ = (rt_handle, traffic);
        Self {
            #[cfg(feature = "embedded-awg")]
            rt_handle,
            #[cfg(feature = "embedded-awg")]
            traffic,
            inner: Mutex::new(EmbeddedInner {
                socks_port: port,
                active_config_id: None,
                active_config_name: String::new(),
                #[cfg(feature = "embedded-awg")]
                cmd_tx: None,
                #[cfg(feature = "embedded-awg")]
                server_abort: None,
                #[cfg(feature = "embedded-awg")]
                stack_abort: None,
            }),
        }
    }

    pub fn is_compiled_in() -> bool {
        cfg!(feature = "embedded-awg")
    }
}

impl VpnBackend for EmbeddedRustAwgBackend {
    fn label(&self) -> &'static str {
        "Embedded Rust AWG"
    }

    fn kind(&self) -> VpnBackendKind {
        VpnBackendKind::EmbeddedRust
    }

    fn is_available(&self) -> bool {
        Self::is_compiled_in()
    }

    fn is_running(&self) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(feature = "embedded-awg")]
        {
            guard.active_config_id.is_some()
                && guard.cmd_tx.as_ref().map(|tx| !tx.is_closed()).unwrap_or(false)
        }
        #[cfg(not(feature = "embedded-awg"))]
        {
            let _ = guard;
            false
        }
    }

    fn active_config_id(&self) -> String {
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.active_config_id.clone())
            .unwrap_or_default()
    }

    fn active_config_name(&self) -> String {
        self.inner
            .lock()
            .map(|g| g.active_config_name.clone())
            .unwrap_or_default()
    }

    fn socks5h_url(&self) -> String {
        let port = self.inner.lock().map(|g| g.socks_port).unwrap_or(10808);
        format!("socks5h://127.0.0.1:{port}")
    }

    fn start_for_config(
        &self,
        entry: &AmneziaConfigEntry,
        prepared_ini: &str,
        _unresolved_host: Option<&str>,
    ) -> Result<String, VpnStartError> {
        #[cfg(not(feature = "embedded-awg"))]
        {
            let _ = (entry, prepared_ini);
            return Err(VpnStartError::Message(
                "Встроенный Rust-движок AmneziaWG отключён в этой сборке (фича embedded-awg)."
                    .to_string(),
            ));
        }

        #[cfg(feature = "embedded-awg")]
        {
            use super::awg_obfs::{parse_embedded_wg_config, AwgConfigError};
            use super::embedded_awg_stack::{run_embedded_awg_stack, StackCommand};

            let parsed = match parse_embedded_wg_config(prepared_ini) {
                Ok(cfg) => cfg,
                Err(AwgConfigError::Awg2Unsupported(keys)) => {
                    return Err(VpnStartError::Awg2Unsupported(keys));
                }
                Err(AwgConfigError::Invalid(msg)) => {
                    return Err(VpnStartError::Message(msg));
                }
            };

            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let socks_port = guard.socks_port;
            let socks_url = format!("socks5h://127.0.0.1:{socks_port}");

            if guard.active_config_id.as_deref() == Some(&entry.id)
                && guard.cmd_tx.as_ref().map(|tx| !tx.is_closed()).unwrap_or(false)
            {
                return Ok(socks_url);
            }

            stop_locked(&mut guard);

            let handle = self.rt_handle.clone();

            let std_listener = std::net::TcpListener::bind(("127.0.0.1", socks_port)).map_err(
                |e| {
                    VpnStartError::Message(format!(
                        "Не удалось занять порт SOCKS5 127.0.0.1:{socks_port}: {e}"
                    ))
                },
            )?;
            let _ = std_listener.set_nonblocking(true);

            let (cmd_tx, cmd_rx) = mpsc::channel::<StackCommand>(128);
            let stack_task = handle.spawn(async move {
                let _ = run_embedded_awg_stack(parsed, cmd_rx).await;
            });

            let cmd_for_srv = cmd_tx.clone();
            let traffic_srv = Arc::clone(&self.traffic);
            let server_task = handle.spawn(async move {
                let Ok(listener) = TcpListener::from_std(std_listener) else {
                    return;
                };
                while let Ok((stream, _)) = listener.accept().await {
                    let tx = cmd_for_srv.clone();
                    let cnt = Arc::clone(&traffic_srv);
                    tokio::spawn(async move {
                        let _ = handle_socks5_client(stream, tx, cnt).await;
                    });
                }
            });

            guard.cmd_tx = Some(cmd_tx);
            guard.stack_abort = Some(stack_task.abort_handle());
            guard.server_abort = Some(server_task.abort_handle());
            guard.active_config_id = Some(entry.id.clone());
            guard.active_config_name = entry.name.clone();
            Ok(socks_url)
        }
    }

    fn shutdown(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(feature = "embedded-awg")]
        stop_locked(&mut guard);
        guard.active_config_id = None;
        guard.active_config_name.clear();
    }
}

#[cfg(feature = "embedded-awg")]
fn stop_locked(inner: &mut EmbeddedInner) {
    if let Some(tx) = inner.cmd_tx.take() {
        let _ = tx.try_send(super::embedded_awg_stack::StackCommand::Shutdown);
    }
    if let Some(h) = inner.server_abort.take() {
        h.abort();
    }
    if let Some(h) = inner.stack_abort.take() {
        h.abort();
    }
}

#[cfg(feature = "embedded-awg")]
async fn handle_socks5_client(
    mut stream: TcpStream,
    cmd_tx: mpsc::Sender<super::embedded_awg_stack::StackCommand>,
    traffic: Arc<VpnTrafficCounter>,
) -> Result<(), String> {
    use super::embedded_awg_stack::StackCommand;
    use super::socks5::{accept_socks5_connect, send_socks5_reply, SocksTarget};

    let target = accept_socks5_connect(&mut stream).await?;
    let remote = match target {
        SocksTarget::Ipv4(ip, port) => SocketAddrV4::new(ip, port),
        SocksTarget::Domain(domain, port) => {
            if let Ok(ip) = domain.parse::<Ipv4Addr>() {
                SocketAddrV4::new(ip, port)
            } else {
                let (reply_tx, reply_rx) = oneshot::channel();
                cmd_tx
                    .send(StackCommand::ResolveDns {
                        domain,
                        reply: reply_tx,
                    })
                    .await
                    .map_err(|_| "Стек AWG остановлен".to_string())?;
                match reply_rx.await {
                    Ok(Ok(ip)) => SocketAddrV4::new(ip, port),
                    _ => {
                        let _ = send_socks5_reply(&mut stream, 0x04).await;
                        return Err("DNS resolution inside AWG tunnel failed".to_string());
                    }
                }
            }
        }
        SocksTarget::Ipv6(_, _) => {
            let _ = send_socks5_reply(&mut stream, 0x08).await;
            return Err("IPv6 target unsupported in embedded IPv4 stack".to_string());
        }
    };

    let (from_client_tx, from_client_rx) = mpsc::channel::<Vec<u8>>(32);
    let (to_client_tx, mut to_client_rx) = mpsc::channel::<Vec<u8>>(32);
    let (ready_tx, ready_rx) = oneshot::channel();

    cmd_tx
        .send(StackCommand::ConnectTcp {
            remote,
            from_client: from_client_rx,
            to_client: to_client_tx,
            ready: ready_tx,
        })
        .await
        .map_err(|_| "Стек AWG остановлен".to_string())?;

    match ready_rx.await {
        Ok(Ok(())) => {
            send_socks5_reply(&mut stream, 0x00).await?;
        }
        _ => {
            let _ = send_socks5_reply(&mut stream, 0x05).await;
            return Err("TCP connect through embedded AWG failed".to_string());
        }
    }

    let (mut reader, mut writer) = stream.into_split();
    let t_up = Arc::clone(&traffic);
    let up = tokio::spawn(async move {
        let mut buf = vec![0u8; 8192];
        loop {
            match reader.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    t_up.add_tx(n as u64);
                    if from_client_tx.send(buf[..n].to_vec()).await.is_err() {
                        break;
                    }
                }
            }
        }
    });
    let t_down = traffic;
    let down = tokio::spawn(async move {
        while let Some(chunk) = to_client_rx.recv().await {
            t_down.add_rx(chunk.len() as u64);
            if writer.write_all(&chunk).await.is_err() {
                break;
            }
        }
        let _ = writer.shutdown().await;
    });

    let _ = tokio::join!(up, down);
    Ok(())
}
