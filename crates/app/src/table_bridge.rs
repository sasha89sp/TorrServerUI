use std::sync::Arc;
use torrserver_core::{
    TableActionId, TableColumnId, TableConfig, TableDensity, TablePreset, TableWidthMode,
};
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    MainWindow, MediaTableRow, TableActionMeta, TableColumnMeta, TableConfigState,
};

use crate::search_bridge::push_search_results_to_ui;
use crate::stage8_helpers::show_toast;
use crate::table_actions::{handle_row_action, handle_row_select};
use crate::torrents_ui::invalidate_torrents_ui_fingerprint;
use crate::viewmodel::AppController;

pub use crate::table_rows::{push_search_table_rows, push_torrent_table_rows};

pub fn sync_table_config_to_ui(ctrl: &AppController, ui: &MainWindow) {
    let cfg = ctrl
        .settings
        .lock()
        .map(|s| s.table_config.clone())
        .unwrap_or_default()
        .normalized();
    let tcs = ui.global::<TableConfigState>();

    let mut all_cols = Vec::with_capacity(cfg.columns.len());
    let mut vis_cols = Vec::new();
    let mut other_w = 0i32;
    let mut total_w = 0i32;

    for col in &cfg.columns {
        let meta = TableColumnMeta {
            id: SharedString::from(col.id.id_str()),
            label: SharedString::from(col.id.label_ru()),
            visible: col.visible,
            pinned: col.id.is_pinned(),
            right_align: col.id.right_align(),
            width_px: col.width_px,
            min_width: col.id.min_width(),
        };
        if col.visible {
            total_w += col.width_px;
            if col.id != TableColumnId::Title {
                other_w += col.width_px;
            }
            vis_cols.push(meta.clone());
        }
        all_cols.push(meta);
    }

    let acts: Vec<TableActionMeta> = cfg
        .actions
        .iter()
        .map(|a| TableActionMeta {
            id: SharedString::from(a.id.id_str()),
            label: SharedString::from(a.id.label_ru()),
            visible: a.visible,
        })
        .collect();

    tcs.set_all_columns(ModelRc::new(VecModel::from(all_cols)));
    tcs.set_visible_columns(ModelRc::new(VecModel::from(vis_cols)));
    tcs.set_actions(ModelRc::new(VecModel::from(acts)));
    tcs.set_other_visible_width_px(other_w);
    tcs.set_total_visible_width_px(total_w);
    tcs.set_sort_col_id(SharedString::from(cfg.sort_col.id_str()));
    tcs.set_sort_desc(cfg.sort_desc);
    tcs.set_width_mode(cfg.width_mode.as_i32());
    tcs.set_density(cfg.density.as_i32());
    tcs.set_show_summary(cfg.show_summary);
    tcs.set_heat_tints(cfg.heat_tints);
    tcs.set_preset(cfg.preset.as_i32());

    tcs.set_act_play(cfg.is_action_visible(TableActionId::Play));
    tcs.set_act_tv(cfg.is_action_visible(TableActionId::Tv));
    tcs.set_act_download(cfg.is_action_visible(TableActionId::Download));
    tcs.set_act_favorite(cfg.is_action_visible(TableActionId::Favorite));
    tcs.set_act_more(cfg.is_action_visible(TableActionId::More));
    tcs.set_act_versions(cfg.is_action_visible(TableActionId::Versions));
    tcs.set_act_share(cfg.is_action_visible(TableActionId::Share));
    tcs.set_act_watched(cfg.is_action_visible(TableActionId::Watched));
    tcs.set_act_m3u(cfg.is_action_visible(TableActionId::M3u));
    tcs.set_act_delete(cfg.is_action_visible(TableActionId::Delete));
}

fn apply_config_mutation_and_refresh(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    f: impl FnOnce(&mut TableConfig),
) {
    ctrl.mutate_settings(|s| {
        f(&mut s.table_config);
        s.table_config = s.table_config.clone().normalized();
    });
    invalidate_torrents_ui_fingerprint();
    if let Some(win) = weak.upgrade() {
        sync_table_config_to_ui(ctrl, &win);
        crate::engine_bridge::re_render_torrents_from_cache(ctrl, &win);
        push_search_results_to_ui(ctrl, &win);
    }
}

pub fn wire_table_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let tcs = ui.global::<TableConfigState>();

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_sort_by(move |col_str| {
            let Some(id) = TableColumnId::from_id_str(col_str.as_str()) else { return; };
            apply_config_mutation_and_refresh(&c, &w, |cfg| cfg.toggle_sort(id));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_sort_dir(move |col_str, desc| {
            let Some(id) = TableColumnId::from_id_str(col_str.as_str()) else { return; };
            apply_config_mutation_and_refresh(&c, &w, |cfg| {
                cfg.sort_col = id;
                cfg.sort_desc = desc;
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_hide_column(move |col_str| {
            let Some(id) = TableColumnId::from_id_str(col_str.as_str()) else { return; };
            apply_config_mutation_and_refresh(&c, &w, |cfg| cfg.set_visible(id, false));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_toggle_column(move |col_str| {
            let Some(id) = TableColumnId::from_id_str(col_str.as_str()) else { return; };
            apply_config_mutation_and_refresh(&c, &w, |cfg| {
                let cur = cfg.columns.iter().find(|x| x.id == id).map(|x| x.visible).unwrap_or(true);
                cfg.set_visible(id, !cur);
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_move_column(move |col_str, delta| {
            let Some(id) = TableColumnId::from_id_str(col_str.as_str()) else { return; };
            apply_config_mutation_and_refresh(&c, &w, |cfg| cfg.move_column(id, delta));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_reorder_by_offset(move |col_str, delta_px| {
            let Some(src) = TableColumnId::from_id_str(col_str.as_str()) else { return; };
            apply_config_mutation_and_refresh(&c, &w, |cfg| {
                let vis: Vec<(TableColumnId, i32)> = cfg
                    .columns
                    .iter()
                    .filter(|x| x.visible)
                    .map(|x| (x.id, x.width_px))
                    .collect();
                let mut acc = 0i32;
                let mut src_center = None;
                let mut intervals = Vec::new();
                for (cid, wpx) in vis {
                    let mid = acc + wpx / 2;
                    if cid == src {
                        src_center = Some(mid);
                    }
                    intervals.push((cid, acc, acc + wpx));
                    acc += wpx;
                }
                if let Some(sc) = src_center {
                    let target_x = sc + delta_px;
                    let mut dst = None;
                    for &(cid, l, r) in &intervals {
                        if !cid.is_pinned() && target_x >= l && target_x <= r {
                            dst = Some(cid);
                            break;
                        }
                    }
                    if dst.is_none() {
                        if delta_px > 0 {
                            dst = intervals.iter().rev().find(|x| !x.0.is_pinned()).map(|x| x.0);
                        } else {
                            dst = intervals.iter().find(|x| !x.0.is_pinned()).map(|x| x.0);
                        }
                    }
                    if let Some(d) = dst {
                        cfg.reorder_column(src, d);
                    }
                }
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_resize_column(move |col_str, width_px| {
            let Some(id) = TableColumnId::from_id_str(col_str.as_str()) else { return; };
            c.mutate_settings(|s| {
                s.table_config.set_width(id, width_px);
                s.table_config = s.table_config.clone().normalized();
            });
            if let Some(win) = w.upgrade() {
                sync_table_config_to_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_autofit_column(move |mode, col_str| {
            let Some(id) = TableColumnId::from_id_str(col_str.as_str()) else { return; };
            let fitted = if let Some(win) = w.upgrade() {
                let rows_rc = if mode == 0 {
                    win.global::<TableConfigState>().get_search_rows()
                } else {
                    win.global::<TableConfigState>().get_torrents_rows()
                };
                compute_autofit_width(id, &rows_rc)
            } else {
                id.default_width()
            };
            c.mutate_settings(|s| {
                s.table_config.set_width(id, fitted);
                s.table_config = s.table_config.clone().normalized();
            });
            if let Some(win) = w.upgrade() {
                sync_table_config_to_ui(&c, &win);
            }
            show_toast(&c.runtime, &w, format!("Автоширина: {} ({fitted} px)", id.label_ru()));
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_toggle_action(move |act_str| {
            let Some(id) = TableActionId::from_id_str(act_str.as_str()) else { return; };
            apply_config_mutation_and_refresh(&c, &w, |cfg| {
                let cur = cfg.is_action_visible(id);
                cfg.set_action_visible(id, !cur);
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_set_width_mode(move |m| {
            apply_config_mutation_and_refresh(&c, &w, |cfg| {
                cfg.width_mode = TableWidthMode::from_i32(m);
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_set_density(move |d| {
            apply_config_mutation_and_refresh(&c, &w, |cfg| {
                cfg.density = TableDensity::from_i32(d);
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_set_preset(move |p| {
            apply_config_mutation_and_refresh(&c, &w, |cfg| {
                cfg.apply_preset(TablePreset::from_i32(p));
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_toggle_show_summary(move || {
            apply_config_mutation_and_refresh(&c, &w, |cfg| {
                cfg.show_summary = !cfg.show_summary;
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_toggle_heat_tints(move || {
            apply_config_mutation_and_refresh(&c, &w, |cfg| {
                cfg.heat_tints = !cfg.heat_tints;
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_reset_defaults(move || {
            apply_config_mutation_and_refresh(&c, &w, |cfg| {
                *cfg = TableConfig::default();
            });
            show_toast(&c.runtime, &w, "Настройки таблицы сброшены по умолчанию");
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_select_row(move |mode, row_id| handle_row_select(&c, &w, mode, row_id.as_str()));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        tcs.on_row_action(move |mode, row_id, action| {
            handle_row_action(&c, &w, mode, row_id.as_str(), action.as_str());
        });
    }
}

fn compute_autofit_width(col: TableColumnId, rows: &ModelRc<MediaTableRow>) -> i32 {
    let mut max_chars = col.label_ru().chars().count() + 2;
    for r in slint::Model::iter(rows) {
        let len = match col {
            TableColumnId::Title => r.title.chars().count(),
            TableColumnId::Release => r.release_info.chars().count(),
            TableColumnId::Tracker => r.tracker.chars().count(),
            TableColumnId::Playlist => r.playlist_name.chars().count(),
            TableColumnId::Rec => r.rec_badge.chars().count(),
            TableColumnId::Kp => r.rating_kp.chars().count(),
            TableColumnId::Imdb => r.rating_imdb.chars().count(),
            TableColumnId::Quality => r.quality.chars().count(),
            TableColumnId::Speed => r.speed_text.chars().count(),
            TableColumnId::Size => r.size_text.chars().count(),
            TableColumnId::Ram => r.ram_text.chars().count(),
            TableColumnId::Seeds => r.seeds_text.chars().count(),
            TableColumnId::Peers => r.peers_text.chars().count(),
            TableColumnId::Progress => r.progress_text.chars().count(),
            TableColumnId::Date => r.date_text.chars().count(),
            TableColumnId::Infohash => r.short_hash.chars().count(),
            TableColumnId::Note => r.note_text.chars().count(),
            _ => 8,
        };
        if len > max_chars {
            max_chars = len;
        }
    }
    let extra = match col {
        TableColumnId::Title => 54,
        TableColumnId::Actions => 170,
        _ => 24,
    };
    ((max_chars as f32 * 7.6).ceil() as i32 + extra).clamp(col.min_width(), 640)
}
