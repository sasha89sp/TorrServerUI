//! Master catalog Group E (37 standalone compact Action columns: #102..#138)
//! plus unified 138-column lookup helpers.

use std::sync::OnceLock;

use crate::table_catalog_audio_torrent::{AUDIO_COLUMNS, TORRENT_P2P_COLUMNS};
use crate::table_catalog_general_video::{GENERAL_COLUMNS, VIDEO_COLUMNS};
use crate::table_catalog_types::{
    ColumnDataType as Dt, ColumnGroup as G, ColumnPin as P, ColumnSpec, HeatmapRule as H,
    SummaryOp as S,
};

const fn act(index: u16, id: &'static str, label: &'static str, glyph: &'static str, width: i32, pin: P) -> ColumnSpec {
    ColumnSpec {
        index,
        id,
        group: G::Action,
        label,
        data_type: Dt::ActionBtn,
        default_width: width,
        min_width: 34,
        priority: 2,
        sortable: false,
        filterable: false,
        groupable: false,
        editable: false,
        heatmap_rule: H::None,
        summary_op: S::None,
        pin_default: pin,
        right_align: false,
        mono: false,
        action_glyph: glyph,
    }
}

/// Group E: Отдельные столбцы действий (37 standalone columns: #102..#138, 34–40 px).
/// All hidden actions remain accessible inside `⋮` and row RMB menu.
pub const ACTION_COLUMNS: &[ColumnSpec] = &[
    act(102, "act_play", "Смотреть / Слушать / Открыть", "▶", 38, P::Right),
    act(103, "act_pause", "Пауза / Продолжить", "||", 36, P::Right),
    act(104, "act_seed", "Раздавать / Стоп (P2P)", "↑↓", 36, P::None),
    act(105, "act_tv", "На ТВ (DLNA)", "ТВ", 38, P::Right),
    act(106, "act_lan", "LAN HTTP ссылка", "LAN", 40, P::None),
    act(107, "act_download", "Скачать / Кэшировать", "↓", 36, P::Right),
    act(108, "act_copy_magnet", "Копировать Magnet / P2P", "#", 36, P::None),
    act(109, "act_open_web", "Открыть в сети / теме", "↗", 36, P::None),
    act(110, "act_share", "Поделиться", "↗", 36, P::None),
    act(111, "act_reveal", "Показать в папке", "П", 36, P::None),
    act(112, "act_favorite", "Избранное", "☆", 36, P::Right),
    act(113, "act_like", "Лайк", "♥", 36, P::None),
    act(114, "act_dislike", "Дизлайк", "−", 36, P::None),
    act(115, "act_watched", "Просмотрено / Прослушано", "✓", 36, P::None),
    act(116, "act_resume", "Продолжить с позиции", "▶|", 36, P::None),
    act(117, "act_readd", "Передобавить в MatriX", "+", 36, P::None),
    act(118, "act_versions", "Все версии", "=", 36, P::None),
    act(119, "act_find_better", "Найти 4K / FLAC", "?", 36, P::None),
    act(120, "act_trailer", "Трейлер", "▷", 36, P::None),
    act(121, "act_queue_add", "В очередь", "+Q", 38, P::None),
    act(122, "act_play_next", "Играть следующим", "→", 36, P::None),
    act(123, "act_move_queue", "Переместить в очереди", "↑↓", 38, P::None),
    act(124, "act_add_playlist", "В плейлист", "+П", 38, P::None),
    act(125, "act_pick_files", "Выбор файлов / серий", "✓", 36, P::None),
    act(126, "act_edit_tags", "Править теги / имя", "ed", 36, P::None),
    act(127, "act_lyrics", "Текст песни", "♫", 36, P::None),
    act(128, "act_replaygain", "ReplayGain / Нормализация", "dB", 36, P::None),
    act(129, "act_priority", "Приоритет", "!", 36, P::None),
    act(130, "act_recheck", "Проверить хэш", "R#", 38, P::None),
    act(131, "act_copy_hash", "Копировать Infohash", "#", 36, P::None),
    act(132, "act_export_m3u", "Экспорт m3u", "m3u", 40, P::None),
    act(133, "act_drop_ram", "Сбросить кэш RAM", "RAM", 40, P::None),
    act(134, "act_refresh", "Обновить инфо", "R", 38, P::None),
    act(135, "act_stop", "Остановить задачу", "■", 36, P::None),
    act(136, "act_remove_list", "Убрать из списка", "−", 36, P::None),
    act(137, "act_delete_disk", "Удалить файл с диска", "×", 36, P::None),
    act(138, "act_more", "Меню всех действий", "...", 34, P::Right),
];

pub const MASTER_COLUMN_COUNT: usize = 138;

static MASTER_COLUMNS: OnceLock<Vec<ColumnSpec>> = OnceLock::new();

pub fn master_column_catalog() -> &'static [ColumnSpec] {
    MASTER_COLUMNS
        .get_or_init(|| {
            let mut all = Vec::with_capacity(MASTER_COLUMN_COUNT);
            all.extend_from_slice(GENERAL_COLUMNS);
            all.extend_from_slice(VIDEO_COLUMNS);
            all.extend_from_slice(AUDIO_COLUMNS);
            all.extend_from_slice(TORRENT_P2P_COLUMNS);
            all.extend_from_slice(ACTION_COLUMNS);
            all
        })
        .as_slice()
}

pub fn find_column_spec(id: &str) -> Option<&'static ColumnSpec> {
    master_column_catalog().iter().find(|c| c.id == id)
}

pub fn columns_in_group(group: G) -> &'static [ColumnSpec] {
    match group {
        G::General => GENERAL_COLUMNS,
        G::Video => VIDEO_COLUMNS,
        G::Audio => AUDIO_COLUMNS,
        G::TorrentP2p => TORRENT_P2P_COLUMNS,
        G::Action => ACTION_COLUMNS,
    }
}

pub fn is_default_visible_column(id: &str) -> bool {
    matches!(
        id,
        "select_cb"
            | "title"
            | "release"
            | "tracker"
            | "library"
            | "watched"
            | "kp"
            | "imdb"
            | "quality"
            | "size"
            | "seeds"
            | "peers"
            | "date"
            | "act_play"
            | "act_tv"
            | "act_download"
            | "act_favorite"
            | "act_more"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn master_catalog_has_exact_138_unique_columns() {
        assert_eq!(GENERAL_COLUMNS.len(), 24);
        assert_eq!(VIDEO_COLUMNS.len(), 23);
        assert_eq!(AUDIO_COLUMNS.len(), 18);
        assert_eq!(TORRENT_P2P_COLUMNS.len(), 36);
        assert_eq!(ACTION_COLUMNS.len(), 37);

        let all = master_column_catalog();
        assert_eq!(all.len(), 138);

        let mut ids = BTreeSet::new();
        for (idx, c) in all.iter().enumerate() {
            assert_eq!(c.index as usize, idx + 1, "index mismatch on {}", c.id);
            assert!(ids.insert(c.id), "duplicate id {}", c.id);
            if c.is_action() {
                assert!((34..=40).contains(&c.default_width), "action width out of 34..=40: {}", c.id);
            }
        }
        let title = find_column_spec("title").unwrap();
        assert_eq!(title.pin_default, P::Left);
        assert!(title.is_locked_left());
    }
}
