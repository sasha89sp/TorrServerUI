use std::sync::Arc;
use torrserver_core::SearchPreviewScope;
use torrserver_ui::slint::{ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, MetadataSettingsState};

use crate::engine_bridge::re_render_torrents_from_cache;
use crate::stage8_helpers::show_toast;
use crate::sync_security_bridge::persist_secret_mutation;
use crate::ui_sync::invalidate_torrents_ui_fingerprint;
use crate::viewmodel::AppController;

pub fn push_metadata_settings_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let cfg = ctrl
        .settings
        .lock()
        .map(|s| s.metadata.clone())
        .unwrap_or_default();
    let kp_key = ctrl
        .details
        .kinopoisk_api_key
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let tmdb_key = ctrl
        .details
        .tmdb_api_key
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    let ms = ui.global::<MetadataSettingsState>();
    ms.set_kinopoisk_api_key(SharedString::from(kp_key));
    ms.set_tmdb_api_key(SharedString::from(tmdb_key));

    ms.set_auto_fetch(cfg.auto_fetch);
    ms.set_sync_posters_to_matrix(cfg.sync_posters_to_matrix);
    ms.set_prefer_ru_for_cyrillic(cfg.prefer_ru_for_cyrillic);

    ms.set_enable_tracker_html(cfg.enable_tracker_html);
    ms.set_enable_kp_api(cfg.enable_kp_api);
    ms.set_enable_tmdb_api(cfg.enable_tmdb_api);
    ms.set_enable_kp_xml_rating(cfg.enable_kp_xml_rating);
    ms.set_enable_ruwiki(cfg.enable_ruwiki);
    ms.set_enable_itunes(cfg.enable_itunes);
    ms.set_enable_imdb(cfg.enable_imdb);
    ms.set_enable_tvmaze(cfg.enable_tvmaze);

    ms.set_search_preview_scope(cfg.search_preview_scope.as_index());
    ms.set_show_ratings_overview(cfg.show_ratings_overview);
    ms.set_show_ratings_cards(cfg.show_ratings_cards);
    ms.set_show_trailer_button(cfg.show_trailer_button);
}

pub fn wire_metadata_settings_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ms = ui.global::<MetadataSettingsState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ms.on_save_api_keys(move |kp_key, tmdb_key| {
            let kp = kp_key.trim().to_string();
            let tmdb = tmdb_key.trim().to_string();
            if let Ok(mut g) = c.details.kinopoisk_api_key.lock() {
                *g = kp.clone();
            }
            if let Ok(mut g) = c.details.tmdb_api_key.lock() {
                *g = tmdb.clone();
            }
            let kp_s = kp.clone();
            let tmdb_s = tmdb.clone();
            persist_secret_mutation(&c, |b| {
                b.kinopoisk_api_key = kp_s;
                b.tmdb_api_key = tmdb_s;
            });

            let status = format!(
                "Ключи сохранены в зашифрованном SecretStore (КП: {}, TMDB: {}).",
                if kp.is_empty() { "не задан" } else { "задан" },
                if tmdb.is_empty() { "не задан" } else { "задан" }
            );
            c.logger.info(status.clone());
            show_toast(&c.runtime, &w, "API-ключи метаданных сохранены в SecretStore");
            if let Some(win) = w.upgrade() {
                let state = win.global::<MetadataSettingsState>();
                state.set_kinopoisk_api_key(SharedString::from(kp));
                state.set_tmdb_api_key(SharedString::from(tmdb));
                state.set_status_note(SharedString::from(status));
                c.refresh_logs_in_ui(&win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ms.on_set_search_preview_scope(move |idx| {
            let scope = SearchPreviewScope::from_index(idx);
            c.mutate_settings(|s| s.metadata.search_preview_scope = scope);
            let gen = c.search.bump_query_generation();
            if let Some(win) = w.upgrade() {
                push_metadata_settings_to_ui(&c, &win);
                crate::search_bridge::push_search_results_to_ui(&c, &win);
            }
            if scope == SearchPreviewScope::EntireQuery {
                crate::search_add::spawn_search_batch_enrichment(&c, &w, gen);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ms.on_toggle_option(move |idx| {
            c.mutate_settings(|s| s.metadata.toggle_by_index(idx));
            if let Some(win) = w.upgrade() {
                push_metadata_settings_to_ui(&c, &win);
                if idx == 12 {
                    invalidate_torrents_ui_fingerprint();
                    re_render_torrents_from_cache(&c, &win);
                    crate::search_bridge::push_search_results_to_ui(&c, &win);
                }
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ms.on_rescan_missing_posters(move || {
            c.details.bump_poster_rescan();
            let msg = "Запущена фоновая догрузка отсутствующих постеров и оценок…";
            c.logger.info(msg);
            show_toast(&c.runtime, &w, msg);
            if let Some(win) = w.upgrade() {
                win.global::<MetadataSettingsState>()
                    .set_status_note(SharedString::from(msg));
                c.refresh_logs_in_ui(&win);
            }
        });
    }
}
