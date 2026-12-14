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

/// Runs music-scoped tracker search (RuTor c=2 + RuTracker music forums + JacRed) with AmneziaWG failover.
#[allow(clippy::too_many_arguments)]
pub async fn run_music_search_with_vpn_failover(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    search_cfg: &SearchSettings,
    cookie: &str,
    jacred_api_key: &str,
    query: &str,
    rutracker_forums: &[u32],
    rutor_category: u32,
) -> SearchAggregateOutcome {
    use torrserver_infra::run_music_search_with_proxy;

    let vpn_cfg = ctrl.settings.lock().map(|s| s.amnezia.clone()).unwrap_or_default();
    let configs = ctrl.vpn.snapshot_configs();

    if vpn_cfg.mode == AmneziaMode::Off {
        return run_music_search_with_proxy(
            search_cfg,
            cookie,
            jacred_api_key,
            query,
            rutracker_forums,
            rutor_category,
            None,
        )
        .await;
    }

    if vpn_cfg.mode == AmneziaMode::Auto {
        let skip_direct = ctrl.vpn.manager.should_skip_direct(&search_cfg.rutor_url)
            && ctrl.vpn.manager.should_skip_direct(&search_cfg.rutracker_url);
        if !skip_direct {
            let direct = run_music_search_with_proxy(
                search_cfg,
                cookie,
                jacred_api_key,
                query,
                rutracker_forums,
                rutor_category,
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
    }

    for entry in select_ordered_configs(&vpn_cfg, &configs) {
        let mgr = ctrl.vpn.manager.clone();
        let e_cl = entry.clone();
        if let Ok(Ok(socks)) =
            tokio::task::spawn_blocking(move || mgr.ensure_started_for_config(&e_cl)).await
        {
            let res = run_music_search_with_proxy(
                search_cfg,
                cookie,
                jacred_api_key,
                query,
                rutracker_forums,
                rutor_category,
                Some(&socks),
            )
            .await;
            if !res.results.is_empty() || res.warnings.is_empty() {
                ctrl.vpn.manager.clear_error();
                refresh_vpn_ui_async(ctrl, weak);
                return res;
            }
        }
    }

    if vpn_cfg.mode == AmneziaMode::Always && vpn_cfg.fallback_to_direct {
        return run_music_search_with_proxy(
            search_cfg,
            cookie,
            jacred_api_key,
            query,
            rutracker_forums,
            rutor_category,
            None,
        )
        .await;
    }

    SearchAggregateOutcome {
        results: Vec::new(),
        warnings: vec!["AmneziaWG: трекеры музыки недоступны через конфиги VPN.".to_string()],
        provider_statuses: Vec::new(),
        ..Default::default()
    }
}

pub fn resolve_active_vpn_socks5h(ctrl: &Arc<AppController>) -> Option<String> {
    let cfg = ctrl.settings.lock().map(|s| s.amnezia.clone()).unwrap_or_default();
    let configs = ctrl.vpn.snapshot_configs();
    ctrl.vpn.manager.browser_proxy_url(&cfg, &configs)
}

/// Probes curated direct IPv4 Cloudflare WARP endpoints for a given profile and saves the first working IP.
pub fn pick_warp_endpoint_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    config_id: String,
) {
    use torrserver_infra::{
        decode_amnezia_vpn_uri, probe_vpn_tunnel, replace_endpoint_in_config,
        CLOUDFLARE_WARP_ENDPOINTS,
    };
    use torrserver_ui::slint::ComponentHandle;
    use torrserver_ui::VpnState;

    if let Some(win) = weak.upgrade() {
        win.global::<VpnState>().set_picking_warp(true);
    }
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let target = c
            .vpn
            .snapshot_configs()
            .into_iter()
            .find(|e| e.id == config_id);
        let Some(entry) = target else {
            finish_warp_pick(&c, &weak, Err("Профиль AmneziaWG не найден.".to_string()));
            return;
        };

        let trimmed_raw = entry.raw_config.trim();
        let base_ini = if trimmed_raw.starts_with("vpn://") {
            match decode_amnezia_vpn_uri(trimmed_raw) {
                Ok(ini) => ini,
                Err(err) => {
                    finish_warp_pick(&c, &weak, Err(err));
                    return;
                }
            }
        } else {
            trimmed_raw.to_string()
        };

        let mut found: Option<(String, String, String)> = None;
        let mut last_err = String::new();
        for &ep in CLOUDFLARE_WARP_ENDPOINTS {
            let candidate_ini = replace_endpoint_in_config(&base_ini, ep);
            let mut test_entry = entry.clone();
            test_entry.endpoint = ep.to_string();
            test_entry.raw_config = candidate_ini.clone();
            test_entry.source_kind = "conf".to_string();

            let mgr = c.vpn.manager.clone();
            let started = tokio::task::spawn_blocking(move || {
                mgr.shutdown();
                mgr.ensure_started_for_config(&test_entry)
            })
            .await
            .map_err(|e| format!("Ошибка потока: {e}"))
            .and_then(|r| r);

            match started {
                Ok(socks) => match probe_vpn_tunnel(&socks).await {
                    Ok(trace) => {
                        found = Some((ep.to_string(), candidate_ini, trace));
                        break;
                    }
                    Err(err) => last_err = format!("{ep}: {err}"),
                },
                Err(err) => last_err = err,
            }
        }

        if let Some((best_ep, new_ini, trace)) = found {
            let updated_list = {
                let mut guard = c.vpn.configs.lock().unwrap_or_else(|e| e.into_inner());
                for item in guard.iter_mut() {
                    if item.id == config_id {
                        item.endpoint = best_ep.clone();
                        item.raw_config = new_ini.clone();
                        item.source_kind = "conf".to_string();
                    }
                }
                guard.clone()
            };
            crate::vpn_bridge::persist_vpn_configs(&c, &updated_list);
            c.vpn.manager.clear_error();
            let ok_msg = format!("WARP IP подобран: {best_ep} ({trace})");
            c.logger.info(ok_msg.clone());
            finish_warp_pick(&c, &weak, Ok(ok_msg));
        } else {
            let err_msg = if last_err.is_empty() {
                "Ни один из 8 WARP IP не ответил — возможно, нужен другой конфиг или провайдер блокирует UDP."
                    .to_string()
            } else {
                format!("Не удалось подобрать рабочий WARP IP: {last_err}")
            };
            c.vpn.manager.set_error(err_msg.clone());
            c.logger.warn(err_msg.clone());
            finish_warp_pick(&c, &weak, Err(err_msg));
        }
    });
}

fn finish_warp_pick(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    outcome: Result<String, String>,
) {
    use torrserver_ui::slint::ComponentHandle;
    use torrserver_ui::VpnState;

    let msg = match outcome {
        Ok(m) | Err(m) => m,
    };
    crate::stage8_helpers::show_toast(&ctrl.runtime, weak, msg);
    let c = Arc::clone(ctrl);
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            win.global::<VpnState>().set_picking_warp(false);
            sync_vpn_ui(&c, &win);
        }
    });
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
