use std::future::Future;
use std::sync::Arc;
use torrserver_core::{
    is_onion_url, parse_mirror_list, AmneziaMode, AmneziaSettings, SearchSettings, SearchTopPeriod,
    DEFAULT_RUTOR_MIRRORS, DEFAULT_RUTRACKER_MIRRORS,
};
use torrserver_infra::{
    run_aggregated_search_with_proxies, run_music_search_with_proxies,
    run_top_period_fetch_with_proxies, select_ordered_configs, SearchAggregateOutcome,
};
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_bridge::sync_vpn_ui;

fn mirrors_include_onion(search_cfg: &SearchSettings) -> bool {
    let rutor_onion = search_cfg.enable_rutor
        && parse_mirror_list(&search_cfg.rutor_url, DEFAULT_RUTOR_MIRRORS)
            .iter()
            .any(|u| is_onion_url(u));
    let rt_onion = search_cfg.enable_rutracker
        && parse_mirror_list(&search_cfg.rutracker_url, DEFAULT_RUTRACKER_MIRRORS)
            .iter()
            .any(|u| is_onion_url(u));
    rutor_onion || rt_onion
}

async fn resolve_onion_tor_if_needed(
    ctrl: &Arc<AppController>,
    vpn_cfg: &AmneziaSettings,
    search_cfg: &SearchSettings,
) -> Option<String> {
    if !vpn_cfg.tor.enabled || !mirrors_include_onion(search_cfg) {
        return None;
    }
    match ctrl.vpn.manager.ensure_tor_started(&vpn_cfg.tor).await {
        Ok(socks) => Some(socks),
        Err(err) => {
            ctrl.logger
                .warn(format!("Embedded Tor (.onion mirror) unavailable: {err}"));
            None
        }
    }
}

fn surface_fallback_notice(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    if let Some(notice) = ctrl.vpn.manager.take_fallback_notice() {
        ctrl.logger.warn(notice.clone());
        show_toast(&ctrl.runtime, weak, notice);
    }
}

/// Shared hybrid failover pipeline for Search, Top, and Music discovery:
/// - `Off`: Direct (+ Tor for `.onion` mirrors if configured)
/// - `Auto`: Direct → AmneziaWG (`#1 → #2 → #3`) → On-Demand Embedded Tor (`arti-client`)
/// - `Always`: AmneziaWG (`#1 → #2 → #3`) → optional direct fallback if enabled
async fn run_with_hybrid_failover<F, Fut>(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    search_cfg: &SearchSettings,
    check_hosts: &[&str],
    record_error_state: bool,
    fallback_error_msg: String,
    op: F,
) -> SearchAggregateOutcome
where
    F: Fn(Option<String>, Option<String>) -> Fut,
    Fut: Future<Output = SearchAggregateOutcome>,
{
    let vpn_cfg = ctrl
        .settings
        .lock()
        .map(|s| s.amnezia.clone())
        .unwrap_or_default();
    let configs = ctrl.vpn.snapshot_configs();
    let onion_tor = resolve_onion_tor_if_needed(ctrl, &vpn_cfg, search_cfg).await;

    if vpn_cfg.mode == AmneziaMode::Off {
        return op(None, onion_tor).await;
    }

    if vpn_cfg.mode == AmneziaMode::Auto {
        let skip_direct = !check_hosts.is_empty()
            && check_hosts
                .iter()
                .all(|h| ctrl.vpn.manager.should_skip_direct(h));
        if !skip_direct {
            let direct = op(None, onion_tor.clone()).await;
            if !direct.results.is_empty() || direct.warnings.is_empty() {
                ctrl.vpn.manager.clear_error();
                refresh_vpn_ui_async(ctrl, &weak);
                return direct;
            }
            for host in check_hosts {
                ctrl.vpn.manager.mark_direct_failed(host);
            }
        }
    }

    let mut last_start_err = String::new();
    for entry in select_ordered_configs(&vpn_cfg, &configs) {
        let mgr = ctrl.vpn.manager.clone();
        let e_cl = entry.clone();
        let backend = vpn_cfg.backend;
        match tokio::task::spawn_blocking(move || {
            mgr.ensure_started_for_config_with_backend(&e_cl, backend)
        })
        .await
        {
            Ok(Ok(socks)) => {
                surface_fallback_notice(ctrl, &weak);
                let res = op(Some(socks), onion_tor.clone()).await;
                if !res.results.is_empty() || res.warnings.is_empty() {
                    ctrl.vpn.manager.clear_error();
                    refresh_vpn_ui_async(ctrl, &weak);
                    return res;
                }
            }
            Ok(Err(err)) => last_start_err = err,
            Err(_) => {}
        }
    }

    // Tier 2 in Auto mode: On-Demand embedded Tor (`arti-client`) when AWG absent or failed.
    if vpn_cfg.mode == AmneziaMode::Auto && vpn_cfg.tor.enabled {
        refresh_vpn_ui_async(ctrl, &weak);
        let tor_res = ctrl.vpn.manager.ensure_tor_started(&vpn_cfg.tor).await;
        refresh_vpn_ui_async(ctrl, &weak);
        match tor_res {
            Ok(tor_socks) => {
                let res = op(Some(tor_socks.clone()), Some(tor_socks)).await;
                refresh_vpn_ui_async(ctrl, &weak);
                if !res.results.is_empty() || res.warnings.is_empty() {
                    ctrl.vpn.manager.clear_error();
                    return res;
                }
            }
            Err(tor_err) => {
                if last_start_err.is_empty() {
                    last_start_err = tor_err;
                }
            }
        }
    }

    if vpn_cfg.mode == AmneziaMode::Always && vpn_cfg.fallback_to_direct {
        ctrl.logger
            .warn("AmneziaWG Always mode failed; fallback_to_direct enabled, trying direct.");
        return op(None, onion_tor).await;
    }

    let msg = if !last_start_err.is_empty() {
        last_start_err
    } else if vpn_cfg.mode == AmneziaMode::Always {
        "AmneziaWG (Всегда): все конфиги недоступны (fallback в обычную сеть выключен)."
            .to_string()
    } else {
        fallback_error_msg
    };

    if record_error_state {
        ctrl.vpn.manager.set_error(msg.clone());
        refresh_vpn_ui_async(ctrl, &weak);
    }

    SearchAggregateOutcome {
        results: Vec::new(),
        warnings: vec![msg],
        provider_statuses: Vec::new(),
        ..Default::default()
    }
}

/// Runs aggregated tracker search respecting AmneziaWG Off / Auto / Always + On-Demand Tor failover.
pub async fn run_search_with_vpn_failover(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    search_cfg: &SearchSettings,
    cookie: &str,
    jacred_api_key: &str,
    query: &str,
) -> SearchAggregateOutcome {
    let hosts = [search_cfg.rutor_url.as_str(), search_cfg.rutracker_url.as_str()];
    run_with_hybrid_failover(
        ctrl,
        weak,
        search_cfg,
        &hosts,
        true,
        "AmneziaWG и резервный Tor недоступны (поиск остановлен без возврата в обычную сеть)."
            .to_string(),
        |proxy, tor_proxy| async move {
            run_aggregated_search_with_proxies(
                search_cfg,
                cookie,
                jacred_api_key,
                query,
                proxy.as_deref(),
                tor_proxy.as_deref(),
            )
            .await
        },
    )
    .await
}

pub async fn run_top_period_with_vpn_failover(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    search_cfg: &SearchSettings,
    jacred_api_key: &str,
    period: SearchTopPeriod,
) -> SearchAggregateOutcome {
    let hosts = [search_cfg.rutor_url.as_str()];
    run_with_hybrid_failover(
        ctrl,
        weak,
        search_cfg,
        &hosts,
        true,
        format!(
            "AmneziaWG: не удалось загрузить {} через конфиги VPN / Tor.",
            period.label()
        ),
        |proxy, tor_proxy| async move {
            run_top_period_fetch_with_proxies(
                search_cfg,
                jacred_api_key,
                period,
                proxy.as_deref(),
                tor_proxy.as_deref(),
            )
            .await
        },
    )
    .await
}

/// Runs music-scoped tracker search (RuTor c=2 + RuTracker music forums + JacRed) with hybrid AWG + Tor failover.
#[allow(clippy::too_many_arguments)]
pub async fn run_music_search_with_vpn_failover(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    search_cfg: &SearchSettings,
    cookie: &str,
    jacred_api_key: &str,
    query: &str,
    rutracker_forums: &[u32],
    rutor_category: u32,
) -> SearchAggregateOutcome {
    let hosts = [search_cfg.rutor_url.as_str(), search_cfg.rutracker_url.as_str()];
    run_with_hybrid_failover(
        ctrl,
        weak,
        search_cfg,
        &hosts,
        false,
        "AmneziaWG / Tor: трекеры музыки недоступны.".to_string(),
        |proxy, tor_proxy| async move {
            run_music_search_with_proxies(
                search_cfg,
                cookie,
                jacred_api_key,
                query,
                rutracker_forums,
                rutor_category,
                proxy.as_deref(),
                tor_proxy.as_deref(),
            )
            .await
        },
    )
    .await
}

pub fn resolve_active_vpn_socks5h(ctrl: &Arc<AppController>) -> Option<String> {
    let cfg = ctrl
        .settings
        .lock()
        .map(|s| s.amnezia.clone())
        .unwrap_or_default();
    let configs = ctrl.vpn.snapshot_configs();
    ctrl.vpn.manager.browser_proxy_url(&cfg, &configs)
}

/// Resolves an active AmneziaWG SOCKS5h proxy or wakes On-Demand Tor when in Auto/Always mode.
pub async fn ensure_music_vpn_or_tor_proxy(ctrl: &Arc<AppController>) -> Option<String> {
    if let Some(socks) = resolve_active_vpn_socks5h(ctrl) {
        return Some(socks);
    }
    let cfg = ctrl
        .settings
        .lock()
        .map(|s| s.amnezia.clone())
        .unwrap_or_default();
    if cfg.mode != AmneziaMode::Off && cfg.tor.enabled {
        return ctrl.vpn.manager.ensure_tor_started(&cfg.tor).await.ok();
    }
    None
}

/// Resolves the best proxy for a specific URL: `.onion` targets always bootstrap Embedded Tor.
pub async fn resolve_proxy_for_url(
    ctrl: &Arc<AppController>,
    target_url: &str,
    manual_proxy: String,
) -> String {
    if is_onion_url(target_url) {
        let tor_cfg = ctrl
            .settings
            .lock()
            .map(|s| s.amnezia.tor.clone())
            .unwrap_or_default();
        if let Ok(tor_socks) = ctrl.vpn.manager.ensure_tor_started(&tor_cfg).await {
            return tor_socks;
        }
    }
    resolve_active_vpn_socks5h(ctrl).unwrap_or(manual_proxy)
}

fn refresh_vpn_ui_async(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            sync_vpn_ui(&c, &win);
        }
    });
}
