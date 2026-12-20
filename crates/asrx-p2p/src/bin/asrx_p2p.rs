use std::net::SocketAddr;
use std::path::PathBuf;

use asrx_p2p::daemon::{run_daemon_server, DaemonConfig};

fn main() {
    let mut data_dir: Option<PathBuf> = None;
    let mut bind_raw = "127.0.0.1:0".to_string();
    let mut enabled = false;
    let mut relay_only = false;
    let mut show_version = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" | "-V" => show_version = true,
            "--data-dir" => {
                if let Some(val) = args.next() {
                    data_dir = Some(PathBuf::from(val));
                }
            }
            "--bind" => {
                if let Some(val) = args.next() {
                    bind_raw = val;
                }
            }
            "--enabled" => {
                if let Some(val) = args.next() {
                    enabled = val == "1" || val.eq_ignore_ascii_case("true");
                }
            }
            "--relay-only" => {
                if let Some(val) = args.next() {
                    relay_only = val == "1" || val.eq_ignore_ascii_case("true");
                }
            }
            _ => {}
        }
    }

    if show_version {
        println!("asrx-p2p {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    let bind_addr: SocketAddr = match bind_raw.parse() {
        Ok(addr) => addr,
        Err(err) => {
            eprintln!("Invalid --bind address '{bind_raw}': {err}");
            std::process::exit(2);
        }
    };
    let data_dir = data_dir.unwrap_or_else(|| {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("UserData")
            .join("p2p")
    });
    let bearer_token = std::env::var("ASRX_P2P_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .thread_name("asrx-p2p-daemon")
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            eprintln!("Failed to initialize tokio runtime: {err}");
            std::process::exit(1);
        }
    };

    let cfg = DaemonConfig {
        data_dir,
        bind_addr,
        bearer_token,
        enabled,
        relay_only,
    };
    if let Err(err) = rt.block_on(run_daemon_server(cfg)) {
        eprintln!("asrx-p2p fatal error: {err}");
        std::process::exit(1);
    }
}
