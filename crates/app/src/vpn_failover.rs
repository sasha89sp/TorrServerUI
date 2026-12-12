use std::sync::Arc;
use torrserver_core::{AmneziaMode, SearchSettings, SearchTopPeriod};
use torrserver_infra::{
    run_aggregated_search_with_proxy, run_top_period_fetch_with_proxy, select_ordered_configs,
    SearchAggregateOutcome,
};
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::viewmodel::AppController;
use crate::vpn_bridge::sync_vpn_ui;

/// Runs aggregated tracker search respecting AmneziaWG Off / Auto / Always failover policy.
pub async fn run_search_with_vpn_failover(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    search_cfg: &SearchSettings,
    cookie: &str,
    jacred_api_key: &str,
    query: &str,
) -> SearchAggregateOutcome {
    let vpn_cfg = ctrl.settings.lock().map(|s| s.amnezia.clone()).unwrap_or_default();
    let configs = ctrl.vpn.snapshot_configs();

    match vpn_cfg.mode {
        AmneziaMode::Off => {
            run_aggregated_search_with_proxy(search_cfg, cookie, jacred_api_key, query, None).await
        }
        AmneziaMode::Auto => {
            let skip_direct = ctrl.vpn.manager.should_skip_direct(&search_cfg.rutor_url)
                && ctrl.vpn.manager.should_skip_direct(&search_cfg.rutracker_url);
            if !skip_direct {
                let direct = run_aggregated_search_with_proxy(
                    search_cfg,
                    cookie,
                    jacred_api_key,
                    query,
                    None,
                )
                .await;
                if !direct.results.is_empty() || direct.warnings.is_empty() {
                    ctrl.vpn.manager.clear_error();
                    refresh_vpn_ui_async(ctrl, weak);
                    return direct;
                }
                ctrl.vpn.manager.mark_direct_failed(&search_cfg.rutor_url);
                ctrl.vpn.manager.mark_direct_failed(&search_cfg.rutracker_url);
            }

            let mut last_start_err = String::new();
            for entry in select_ordered_configs(&vpn_cfg, &configs) {
                let mgr = ctrl.vpn.manager.clone();
                let e_cl = entry.clone();
                match tokio::task::spawn_blocking(move || mgr.ensure_started_for_config(&e_cl))
                    .await
                {
                    Ok(Ok(socks)) => {
                        let res = run_aggregated_search_with_proxy(
                            search_cfg,
                            cookie,
                            jacred_api_key,
                            query,
                            Some(&socks),
                        )
                        .await;
                        if !res.results.is_empty() || res.warnings.is_empty() {
                            ctrl.vpn.manager.clear_error();
                            refresh_vpn_ui_async(ctrl, weak);
                            return res;
                        }
                    }
                    Ok(Err(err)) => last_start_err = err,
                    Err(_) => {}
                }
            }

            let msg = if !last_start_err.is_empty() {
                last_start_err
            } else {
                "AmneziaWG: все конфиги недоступны (поиск остановлен без возврата в обычную сеть)."
                    .to_string()
            };
            ctrl.vpn.manager.set_error(msg.clone());
            refresh_vpn_ui_async(ctrl, weak);
            SearchAggregateOutcome {
                results: Vec::new(),
                warnings: vec![msg],
                provider_statuses: Vec::new(),
                ..Default::default()
            }
        }
        AmneziaMode::Always => {
            let mut last_start_err = String::new();
            for entry in select_ordered_configs(&vpn_cfg, &configs) {
                let mgr = ctrl.vpn.manager.clone();
                let e_cl = entry.clone();
                match tokio::task::spawn_blocking(move || mgr.ensure_started_for_config(&e_cl))
                    .await
                {
                    Ok(Ok(socks)) => {
                        let res = run_aggregated_search_with_proxy(
                            search_cfg,
                            cookie,
                            jacred_api_key,
                            query,
                            Some(&socks),
                        )
                        .await;
                        if !res.results.is_empty() || res.warnings.is_empty() {
                            ctrl.vpn.manager.clear_error();
                            refresh_vpn_ui_async(ctrl, weak);
                            return res;
                        }
                    }
                    Ok(Err(err)) => last_start_err = err,
                    Err(_) => {}
                }
            }

            if vpn_cfg.fallback_to_direct {
                ctrl.logger
                    .warn("AmneziaWG Always mode failed; fallback_to_direct enabled, trying direct.");
                return run_aggregated_search_with_proxy(
                    search_cfg,
                    cookie,
                    jacred_api_key,
                    query,
                    None,
                )
                .await;
            }

            let msg = if !last_start_err.is_empty() {
                last_start_err
            } else {
                "AmneziaWG (Всегда): все конфиги недоступны (fallback в обычную сеть выключен)."
                    .to_string()
            };
            ctrl.vpn.manager.set_error(msg.clone());
            refresh_vpn_ui_async(ctrl, weak);
            SearchAggregateOutcome {
                results: Vec::new(),
                warnings: vec![msg],
                provider_statuses: Vec::new(),
                ..Default::default()
            }
        }
    }
}

pub async fn run_top_period_with_vpn_failover(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    search_cfg: &SearchSettings,
    jacred_api_key: &str,
    period: SearchTopPeriod,
) -> SearchAggregateOutcome {
    let vpn_cfg = ctrl.settings.lock().map(|s| s.amnezia.clone()).unwrap_or_default();
    let configs = ctrl.vpn.snapshot_configs();

    if vpn_cfg.mode == AmneziaMode::Off {
        return run_top_period_fetch_with_proxy(search_cfg, jacred_api_key, period, None).await;
    }

    if vpn_cfg.mode == AmneziaMode::Auto
        && !ctrl.vpn.manager.should_skip_direct(&search_cfg.rutor_url)
    {
        let direct = run_top_period_fetch_with_proxy(search_cfg, jacred_api_key, period, None).await;
        if !direct.results.is_empty() || direct.warnings.is_empty() {
            ctrl.vpn.manager.clear_error();
            refresh_vpn_ui_async(ctrl, weak);
            return direct;
        }
        ctrl.vpn.manager.mark_direct_failed(&search_cfg.rutor_url);
    }

    for entry in select_ordered_configs(&vpn_cfg, &configs) {
        let mgr = ctrl.vpn.manager.clone();
        let e_cl = entry.clone();
        if let Ok(Ok(socks)) =
            tokio::task::spawn_blocking(move || mgr.ensure_started_for_config(&e_cl)).await
        {
            let res =
                run_top_period_fetch_with_proxy(search_cfg, jacred_api_key, period, Some(&socks))
                    .await;
            if !res.results.is_empty() || res.warnings.is_empty() {
                ctrl.vpn.manager.clear_error();
                refresh_vpn_ui_async(ctrl, weak);
                return res;
            }
        }
    }

    if vpn_cfg.mode == AmneziaMode::Always && vpn_cfg.fallback_to_direct {
        return run_top_period_fetch_with_proxy(search_cfg, jacred_api_key, period, None).await;
    }

    let msg = format!(
        "AmneziaWG: не удалось загрузить {} через конфиги VPN.",
        period.label()
    );
    ctrl.vpn.manager.set_error(msg.clone());
    refresh_vpn_ui_async(ctrl, weak);
    SearchAggregateOutcome {
        results: Vec::new(),
        warnings: vec![msg],
        provider_statuses: Vec::new(),
        ..Default::default()
    }
}

pub fn resolve_active_vpn_socks5h(ctrl: &Arc<AppController>) -> Option<String> {
    let cfg = ctrl.settings.lock().map(|s| s.amnezia.clone()).unwrap_or_default();
    let configs = ctrl.vpn.snapshot_configs();
    ctrl.vpn.manager.browser_proxy_url(&cfg, &configs)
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
