pub mod client;
pub mod details;
pub mod manager;
pub mod network;
pub mod releases;

pub use client::{EngineProbe, TorrServerClient, TorrServerError, TorrServerRemoteSettings};
pub use details::fetch_torrent_details;
pub use manager::{LocalEngineManager, WatchdogSnapshot};
pub use network::{detect_network_endpoints, NetworkEndpoints};
pub use releases::{
    download_matrix_binary, fallback_matrix_releases, fetch_matrix_releases, install_local_binary,
    validate_pe_binary, MatriXRelease,
};
