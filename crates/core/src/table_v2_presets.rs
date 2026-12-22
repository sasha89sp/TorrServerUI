//! Starter column/sort/summary presets for every video, torrent, and offline tab
//! plus universal presets (`minimal`, `extended`). All column IDs are verified
//! against the 138-column master catalog (`table_catalog_*`).

use std::collections::BTreeMap;

use crate::table_catalog_actions::master_column_catalog;
use crate::table_catalog_types::{
    CheckboxShowMode, ColumnPin, ColumnRuntimeState, DateFormatKind, SortKey,
};
use crate::table_types::TableWidthMode;
use crate::table_v2_config::{TableV2Config, TABLE_V2_SCHEMA_VERSION};

pub const TAB_SEARCH_AND_TOP: &str = "search_and_top";
pub const TAB_SEARCH: &str = "search";
pub const TAB_TOP: &str = "top";
pub const TAB_RELEASES: &str = "releases";
pub const TAB_OFFLINE_DOWNLOADS: &str = "offline_downloads";
pub const TAB_OFFLINE_DOWNLOADS_SEARCH: &str = "offline_downloads_search";
pub const TAB_HISTORY: &str = "history";
pub const TAB_FAVORITES: &str = "favorites";
pub const TAB_ALL_PLAYLISTS: &str = "all_playlists";

pub const MANAGED_VIDEO_TABS: &[(&str, &str)] = &[
    (TAB_SEARCH_AND_TOP, "Поиск и Топ"),
    (TAB_SEARCH, "Поиск"),
    (TAB_TOP, "Топ"),
    (TAB_RELEASES, "Раздачи"),
    (TAB_OFFLINE_DOWNLOADS, "Загрузки (Офлайн)"),
    (TAB_OFFLINE_DOWNLOADS_SEARCH, "Поиск загрузок"),
    (TAB_HISTORY, "История"),
    (TAB_FAVORITES, "Избранное"),
    (TAB_ALL_PLAYLISTS, "Плейлисты"),
];

pub fn normalize_managed_tab_id(raw: &str) -> &'static str {
    match raw {
        "search" => TAB_SEARCH,
        "top" => TAB_TOP,
        "search_and_top" => TAB_SEARCH_AND_TOP,
        "torrents" | "releases" => TAB_RELEASES,
        "downloads" | "offline_downloads" => TAB_OFFLINE_DOWNLOADS,
        "offline_downloads_search" => TAB_OFFLINE_DOWNLOADS_SEARCH,
        "history" => TAB_HISTORY,
        "favorites" => TAB_FAVORITES,
        "playlists" | "all_playlists" => TAB_ALL_PLAYLISTS,
        _ => TAB_SEARCH_AND_TOP,
    }
}

pub fn preset_id_for_tab(tab_id: &str) -> &'static str {
    match normalize_managed_tab_id(tab_id) {
        TAB_SEARCH_AND_TOP | TAB_SEARCH | TAB_TOP => "basic_search_top",
        TAB_RELEASES => "releases",
        TAB_OFFLINE_DOWNLOADS | TAB_OFFLINE_DOWNLOADS_SEARCH => "offline_downloads",
        TAB_HISTORY | TAB_FAVORITES => "history_favorites",
        TAB_ALL_PLAYLISTS => "all_playlists",
        _ => "basic_search_top",
    }
}

pub fn tab_preset_label_ru(preset_id: &str) -> &'static str {
    match preset_id {
        "basic_search_top" | "basic" => "Базовый (Поиск и Топ)",
        "releases" => "Раздачи",
        "offline_downloads" => "Загрузки (Офлайн)",
        "history_favorites" => "История и Избранное",
        "all_playlists" => "Плейлисты",
        "minimal" => "Минимализм",
        "extended" => "Расширенный",
        _ => "Пользовательский",
    }
}

fn spec_for_preset(preset_id: &str) -> (&'static [&'static str], &'static str, bool, &'static [&'static str]) {
    match preset_id {
        "basic_search_top" | "basic" => (
            &[
                "title", "release", "seeds", "date", "tracker", "library", "watched",
                "kp", "imdb", "quality", "size", "leechers",
                "act_play", "act_tv", "act_download", "act_favorite", "act_more",
            ],
            "seeds",
            true,
            &["records", "volume", "max_seeds"],
        ),
        "releases" => (
            &[
                "title", "release", "seeds", "peers", "added_at", "tracker", "playlist",
                "library", "watched", "resume_pos", "kp", "imdb", "quality",
                "speed_dl", "speed_ul", "size", "ram", "progress",
                "act_play", "act_resume", "act_tv", "act_download", "act_favorite", "act_more",
            ],
            "added_at",
            true,
            &["records", "volume", "max_seeds", "speed_dl_ul"],
        ),
        "offline_downloads" => (
            &[
                "select_cb", "position", "title", "status", "pause_reason", "file_state",
                "engine", "hdr_profile", "dl_of_size", "progress", "speed_dl", "speed_ul",
                "uploaded_total", "ratio", "eta", "watched",
                "act_play", "act_pause", "act_seed", "act_tv", "act_copy_magnet", "act_lan",
                "act_watched", "act_reveal", "act_share", "act_delete_disk", "act_more",
            ],
            "progress",
            false,
            &[
                "records",
                "volume",
                "watched_played",
                "remaining_vs_disk",
                "free_disk",
                "active_tasks",
                "eco_mode",
            ],
        ),
        "history_favorites" => (
            &[
                "title", "media_type", "release", "tracker", "hdr_profile", "quality",
                "kp", "imdb", "resume_pos", "launch_count", "watched", "date", "size",
                "act_play", "act_readd", "act_tv", "act_favorite", "act_remove_list", "act_more",
            ],
            "date",
            true,
            &["records", "volume", "total_launches", "watched_played"],
        ),
        "all_playlists" => (
            &[
                "title", "media_type", "curator", "files_count", "duration", "size",
                "updated_at", "description",
                "act_play", "act_queue_add", "act_download", "act_favorite", "act_share",
                "act_delete_disk", "act_more",
            ],
            "updated_at",
            true,
            &["records", "volume"],
        ),
        "minimal" => (
            &["select_cb", "title", "quality", "size", "seeds", "kp", "act_play", "act_more"],
            "seeds",
            true,
            &["records", "volume"],
        ),
        _ => (
            &[
                "select_cb", "position", "title", "media_type", "release", "tracker",
                "quality", "hdr_profile", "kp", "imdb", "seeds", "leechers", "peers",
                "speed_dl", "speed_ul", "size", "ram", "progress", "status", "date",
                "act_play", "act_pause", "act_tv", "act_download", "act_favorite",
                "act_watched", "act_share", "act_delete_disk", "act_more",
            ],
            "seeds",
            true,
            &["records", "volume", "max_seeds", "speed_dl_ul", "errors", "free_disk"],
        ),
    }
}

pub fn build_table_v2_preset(preset_id: &str) -> TableV2Config {
    let (ordered_vis, sort_col, sort_desc, summaries) = spec_for_preset(preset_id);
    let catalog = master_column_catalog();
    let mut columns = Vec::with_capacity(catalog.len());
    // Emit ordered visible columns first (preserving `title` left lock).
    for col_id in ordered_vis {
        if let Some(spec) = catalog.iter().find(|s| s.id == *col_id) {
            columns.push(ColumnRuntimeState {
                id: spec.id.to_string(),
                visible: true,
                width_px: spec.default_width,
                pin: if spec.is_locked_left() {
                    ColumnPin::Left
                } else {
                    spec.pin_default
                },
            });
        }
    }
    // Append remaining hidden catalog columns.
    for spec in catalog {
        if !ordered_vis.contains(&spec.id) {
            columns.push(ColumnRuntimeState {
                id: spec.id.to_string(),
                visible: false,
                width_px: spec.default_width,
                pin: spec.pin_default,
            });
        }
    }
    TableV2Config {
        schema_version: TABLE_V2_SCHEMA_VERSION,
        revision: 1,
        columns,
        sort_stack: vec![SortKey {
            col_id: sort_col.to_string(),
            desc: sort_desc,
        }],
        column_filters: BTreeMap::new(),
        group_by: None,
        width_mode: TableWidthMode::Auto,
        date_format: DateFormatKind::DdMmYy,
        checkbox_mode: if preset_id == "offline_downloads" {
            CheckboxShowMode::Always
        } else {
            CheckboxShowMode::Hover
        },
        show_summary: true,
        enabled_summaries: summaries.iter().map(|s| (*s).to_string()).collect(),
        heat_tints: true,
        show_progress_bar: true,
        show_sparklines: false,
        active_preset: preset_id.to_string(),
        custom_presets: BTreeMap::new(),
    }
    .normalized()
}

pub fn default_table_v2_for_tab(tab_id: &str) -> TableV2Config {
    build_table_v2_preset(preset_id_for_tab(tab_id))
}

pub fn header_context_ru(tab_id: &str, found_count: usize, extra: &str) -> String {
    match normalize_managed_tab_id(tab_id) {
        TAB_SEARCH_AND_TOP | TAB_TOP => {
            if extra.is_empty() {
                format!("RuTor: {found_count} · Топ 24ч: найдено {found_count} раздач(и)")
            } else {
                format!("{extra} · найдено {found_count} раздач(и)")
            }
        }
        TAB_SEARCH => format!("Поиск: найдено {found_count} раздач(и)"),
        TAB_RELEASES => format!("Раздачи: {found_count} {extra}").trim().to_string(),
        TAB_OFFLINE_DOWNLOADS | TAB_OFFLINE_DOWNLOADS_SEARCH => {
            format!("Загрузки (Офлайн): {found_count} {extra}").trim().to_string()
        }
        TAB_HISTORY => format!("История: {found_count} записей"),
        TAB_FAVORITES => format!("Избранное ★: {found_count} записей"),
        TAB_ALL_PLAYLISTS => format!("Плейлисты: {found_count}"),
        _ => format!("Записей: {found_count}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table_catalog_actions::find_column_spec;

    #[test]
    fn every_tab_preset_uses_only_valid_catalog_ids_and_keeps_title_left() {
        for preset in [
            "basic_search_top",
            "releases",
            "offline_downloads",
            "history_favorites",
            "all_playlists",
            "minimal",
            "extended",
        ] {
            let (cols, sort_col, _, summaries) = spec_for_preset(preset);
            for id in cols {
                assert!(find_column_spec(id).is_some(), "bad col '{id}' in preset '{preset}'");
            }
            assert!(find_column_spec(sort_col).is_some(), "bad sort '{sort_col}' in '{preset}'");
            assert!(!summaries.is_empty());
            let cfg = build_table_v2_preset(preset);
            let title = cfg.columns.iter().find(|c| c.id == "title").unwrap();
            assert!(title.visible);
            assert_eq!(title.pin, ColumnPin::Left);
        }
    }
}
