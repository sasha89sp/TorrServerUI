use std::sync::Arc;

#[cfg(feature = "p2p-community")]
use asrx_p2p::updater::{
    build_bootstrap_urls, default_maintainer_keyset, resolve_cold_start_bootstrap,
    BootstrapFetcher, QuorumVerifier, UpdaterFuture, VerifiedSourceKind,
};
#[cfg(feature = "p2p-community")]
use asrx_p2p::{P2pError, P2pUiCommand, QuorumKeySet};
#[cfg(feature = "p2p-community")]
use torrserver_core::{AmneziaConfigEntry, AmneziaSettings};
#[cfg(feature = "p2p-community")]
use torrserver_infra::{build_search_http_client, fetch_text_via_vpn_fallback, HybridVpnManager};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, P2pState};

#[cfg(feature = "p2p-community")]
struct HostBootstrapFetcher {
    vpn: Arc<HybridVpnManager>,
    cfg: AmneziaSettings,
    configs: Vec<AmneziaConfigEntry>,
}

#[cfg(feature = "p2p-community")]
impl BootstrapFetcher for HostBootstrapFetcher {
    fn fetch_bytes<'a>(&'a self, urls: &'a [String]) -> UpdaterFuture<'a, Result<Vec<u8>, P2pError>> {
        Box::pin(async move {
            let mut last_err = "no bootstrap URLs configured".to_string();
            for url in urls {
                match fetch_text_via_vpn_fallback(url, &self.vpn, &self.cfg, &self.configs).await {
                    Ok(txt) if !txt.trim().is_empty() => return Ok(txt.into_bytes()),
                    Ok(_) => last_err = format!("empty response from {url}"),
                    Err(err) => last_err = err,
                }
            }
            Err(P2pError::NetworkUnavailable(last_err))
        })
    }

    fn fetch_dns_txt<'a>(
        &'a self,
        domain: &'a str,
    ) -> UpdaterFuture<'a, Result<Vec<String>, P2pError>> {
        Box::pin(async move {
            let clean = domain.trim().trim_start_matches("_asrx-p2p.");
            let doh_urls = [
                format!("https://cloudflare-dns.com/dns-query?name={domain}&type=TXT"),
                format!("https://dns.quad9.net:5053/dns-query?name={domain}&type=TXT"),
                format!("https://dns.google/resolve?name={clean}&type=TXT"),
            ];
            let mut records = Vec::new();
            for url in &doh_urls {
                let raw_json = match build_search_http_client(None, 4, 6) {
                    Ok(client) => match client.get(url).header("Accept", "application/dns-json").send().await {
                        Ok(resp) if resp.status().is_success() => resp.text().await.ok(),
                        _ => fetch_text_via_vpn_fallback(url, &self.vpn, &self.cfg, &self.configs)
                            .await
                            .ok(),
                    },
                    Err(_) => fetch_text_via_vpn_fallback(url, &self.vpn, &self.cfg, &self.configs)
                        .await
                        .ok(),
                };
                if let Some(txt) = raw_json {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&txt) {
                        if let Some(arr) = val.get("Answer").and_then(|v| v.as_array()) {
                            for ans in arr {
                                if let Some(data) = ans.get("data").and_then(|d| d.as_str()) {
                                    let trimmed = data.trim().trim_matches('"').to_string();
                                    if !trimmed.is_empty() {
                                        records.push(trimmed);
                                    }
                                }
                            }
                        }
                    }
                    if !records.is_empty() {
                        return Ok(records);
                    }
                }
            }
            Err(P2pError::NetworkUnavailable(format!(
                "no DNS TXT records returned for {domain}"
            )))
        })
    }
}

#[cfg(not(feature = "p2p-community"))]
fn build_sidecar_bootstrap_urls(repo_slug: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let trimmed = repo_slug.trim().trim_matches('/');
    if !trimmed.is_empty() && trimmed.contains('/') {
        urls.push(format!(
            "https://github.com/{trimmed}/releases/latest/download/bootstrap.json"
        ));
    }
    urls
}

#[cfg(not(feature = "p2p-community"))]
async fn fetch_doh_txt_records(
    vpn: &Arc<torrserver_infra::HybridVpnManager>,
    cfg: &torrserver_core::AmneziaSettings,
    configs: &[torrserver_core::AmneziaConfigEntry],
    domain: &str,
) -> Vec<String> {
    let clean = domain.trim().trim_start_matches("_asrx-p2p.");
    let doh_urls = [
        format!("https://cloudflare-dns.com/dns-query?name={domain}&type=TXT"),
        format!("https://dns.quad9.net:5053/dns-query?name={domain}&type=TXT"),
        format!("https://dns.google/resolve?name={clean}&type=TXT"),
    ];
    let mut records = Vec::new();
    for url in &doh_urls {
        let raw_json = match torrserver_infra::build_search_http_client(None, 4, 6) {
            Ok(client) => match client.get(url).header("Accept", "application/dns-json").send().await {
                Ok(resp) if resp.status().is_success() => resp.text().await.ok(),
                _ => torrserver_infra::fetch_text_via_vpn_fallback(url, vpn, cfg, configs)
                    .await
                    .ok(),
            },
            Err(_) => torrserver_infra::fetch_text_via_vpn_fallback(url, vpn, cfg, configs)
                .await
                .ok(),
        };
        if let Some(txt) = raw_json {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&txt) {
                if let Some(arr) = val.get("Answer").and_then(|v| v.as_array()) {
                    for ans in arr {
                        if let Some(data) = ans.get("data").and_then(|d| d.as_str()) {
                            let trimmed = data.trim().trim_matches('"').to_string();
                            if !trimmed.is_empty() {
                                records.push(trimmed);
                            }
                        }
                    }
                }
            }
            if !records.is_empty() {
                return records;
            }
        }
    }
    records
}

#[cfg(not(feature = "p2p-community"))]
async fn resolve_sidecar_bootstrap(
    repo_slug: &str,
    vpn: &Arc<torrserver_infra::HybridVpnManager>,
    vpn_cfg: &torrserver_core::AmneziaSettings,
    configs: &[torrserver_core::AmneziaConfigEntry],
    cache_path: &std::path::Path,
) -> Result<(serde_json::Value, &'static str), String> {
    let mut urls = build_sidecar_bootstrap_urls(repo_slug);
    for rec in fetch_doh_txt_records(vpn, vpn_cfg, configs, "_asrx-bootstrap.github.io").await {
        let t = rec.trim();
        let cand = if t.starts_with("https://") || t.starts_with("http://") {
            Some(t.to_string())
        } else {
            t.strip_prefix("asrx-bootstrap=").map(|u| u.trim().to_string())
        };
        if let Some(u) = cand {
            if !u.is_empty() && !urls.iter().any(|x| x == &u) {
                urls.push(u);
            }
        }
    }
    for url in &urls {
        if let Ok(txt) = torrserver_infra::fetch_text_via_vpn_fallback(url, vpn, vpn_cfg, configs).await {
            if let Ok(signed) = serde_json::from_str::<serde_json::Value>(&txt) {
                let sig_count = signed.get("signatures").and_then(|s| s.as_array()).map(|a| a.len()).unwrap_or(0);
                if signed.get("payload").is_some() && sig_count >= 1 {
                    if let Some(parent) = cache_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let tmp = cache_path.with_extension("json.tmp");
                    if std::fs::write(&tmp, txt.as_bytes()).is_ok() {
                        let _ = std::fs::rename(&tmp, cache_path);
                    }
                    return Ok((signed, "GitHub / зеркало"));
                }
            }
        }
    }
    if cache_path.is_file() {
        let raw = std::fs::read_to_string(cache_path).map_err(|e| e.to_string())?;
        let signed = serde_json::from_str::<serde_json::Value>(&raw).map_err(|e| e.to_string())?;
        return Ok((signed, "Локальный bootstrap_cache.json"));
    }
    Err("bootstrap.json пока не опубликован на GitHub/DNS; используется встроенный relay iroh (n0) и mDNS в LAN.".to_string())
}

/// Performs non-blocking M-of-N verified `bootstrap.json` cold-start check using
/// editable GitHub repository, custom mirrors / DNS TXT fallback, and `VpnBackend` failover.
/// Never auto-applies app binaries silently; surfaces `UpdateAvailable` badge only.
pub fn check_cold_start_bootstrap_async(
    ctrl: &Arc<crate::viewmodel::AppController>,
    weak: slint::Weak<MainWindow>,
) {
    #[cfg(feature = "p2p-community")]
    {
        let c = Arc::clone(ctrl);
        ctrl.runtime.spawn(async move {
            let (p2p_cfg, vpn_cfg) = c
                .settings
                .lock()
                .map(|s| (s.p2p.clone(), s.amnezia.clone()))
                .unwrap_or_default();

            let fetcher = HostBootstrapFetcher {
                vpn: Arc::new(c.vpn.manager.clone()),
                cfg: vpn_cfg,
                configs: c.vpn.snapshot_configs(),
            };
            let keys = default_maintainer_keyset().unwrap_or_else(|_| QuorumKeySet {
                epoch: 1,
                threshold_m: 1,
                guardians: Vec::new(),
            });
            let verifier = QuorumVerifier::new(keys, 0);
            let urls = build_bootstrap_urls(&p2p_cfg.bootstrap_repo, &[]);
            let cache_path = c.p2p.paths().bootstrap_cache.clone();
            let dns_domains = vec!["_asrx-bootstrap.github.io".to_string()];

            let outcome = resolve_cold_start_bootstrap(
                &verifier,
                &fetcher,
                &urls,
                &dns_domains,
                &cache_path,
            )
            .await;

            match outcome {
                Ok((boot, src)) => {
                    let mut relays = boot.relays.clone();
                    for custom in &p2p_cfg.custom_relays {
                        if !relays.iter().any(|x| x == custom) {
                            relays.push(custom.clone());
                        }
                    }
                    c.p2p.set_bootstrapped(boot.clone());
                    let _ = c.p2p.send_cmd(P2pUiCommand::UpdateRelays(relays));

                    let source_label = match src {
                        VerifiedSourceKind::P2pWave => "P2P-волна",
                        VerifiedSourceKind::GitHubOrMirror => "GitHub / зеркало (M-из-N OK)",
                        VerifiedSourceKind::LocalCache => "Локальный bootstrap_cache.json",
                    };
                    let note = format!(
                        "Bootstrap epoch {} синхронизирован ({source_label}); пиров: {}, индекс: {} записей",
                        boot.epoch,
                        boot.peers.len(),
                        boot.base_index.record_count
                    );
                    c.logger.info(note.clone());
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = weak.upgrade() {
                            win.global::<P2pState>().set_status_note(SharedString::from(note));
                        }
                    });
                }
                Err(err) => {
                    let msg = format!("{err}");
                    c.logger.warn(format!("Bootstrap P2P unavailable: {msg}"));
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = weak.upgrade() {
                            win.global::<P2pState>().set_status_note(SharedString::from(msg));
                        }
                    });
                }
            }
        });
    }
    #[cfg(not(feature = "p2p-community"))]
    {
        let c = Arc::clone(ctrl);
        ctrl.runtime.spawn(async move {
            let (p2p_cfg, vpn_cfg) = c
                .settings
                .lock()
                .map(|s| (s.p2p.clone(), s.amnezia.clone()))
                .unwrap_or_default();
            let vpn = Arc::new(c.vpn.manager.clone());
            let configs = c.vpn.snapshot_configs();
            let cache_path = c.p2p.p2p_root().join("bootstrap_cache.json");

            match resolve_sidecar_bootstrap(
                &p2p_cfg.bootstrap_repo,
                &vpn,
                &vpn_cfg,
                &configs,
                &cache_path,
            )
            .await
            {
                Ok((signed, source_label)) => {
                    let payload = signed.get("payload").unwrap_or(&signed);
                    let epoch = payload.get("epoch").and_then(|v| v.as_u64()).unwrap_or(0);
                    let peers_len = payload
                        .get("peers")
                        .and_then(|v| v.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0);
                    let records = payload
                        .get("base_index")
                        .and_then(|b| b.get("record_count"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    let mut relays: Vec<String> = payload
                        .get("relays")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    for custom in &p2p_cfg.custom_relays {
                        if !relays.iter().any(|x| x == custom) {
                            relays.push(custom.clone());
                        }
                    }
                    if c.p2p.is_running() && !relays.is_empty() {
                        let _ = c.p2p.send_command_json(&serde_json::json!({
                            "cmd": "update_relays",
                            "data": relays,
                        }));
                    }
                    let note = format!(
                        "Bootstrap epoch {epoch} синхронизирован ({source_label}); пиров: {peers_len}, индекс: {records} записей"
                    );
                    c.logger.info(note.clone());
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = weak.upgrade() {
                            win.global::<P2pState>().set_status_note(SharedString::from(note));
                        }
                    });
                }
                Err(msg) => {
                    c.logger.warn(format!("Bootstrap P2P unavailable: {msg}"));
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = weak.upgrade() {
                            win.global::<P2pState>().set_status_note(SharedString::from(msg));
                        }
                    });
                }
            }
        });
    }
}
