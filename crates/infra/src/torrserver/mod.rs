pub mod client;
pub mod details;
pub mod manager;
pub mod network;
pub mod releases;
pub mod scrape;
pub mod sync_api;

pub use client::{EngineProbe, TorrServerClient, TorrServerError, TorrServerRemoteSettings};
pub use details::fetch_torrent_details;
pub use manager::{bundled_android_binary_path, LocalEngineManager, WatchdogSnapshot};
pub use network::{
    detect_network_endpoints, discover_lan_torrservers, DiscoveredLanServer, NetworkEndpoints,
};
pub use releases::{
    download_matrix_binary, download_matrix_binary_with_proxy, fallback_matrix_releases,
    fetch_matrix_releases, fetch_matrix_releases_with_proxy, install_local_binary,
    latest_direct_release, validate_pe_binary, MatriXRelease,
};
pub use scrape::{scrape_udp_targets_blocking, scrape_udp_trackers_blocking, SwarmCounts};
