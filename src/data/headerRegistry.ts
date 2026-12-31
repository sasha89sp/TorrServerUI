import type {
  HeaderConfig,
  HeaderPresetKind,
  HeaderWidgetSpec,
  WidgetPlacement,
} from '../types/tableV2';

export const PLACEMENT_LABELS: Record<WidgetPlacement, string> = {
  row1_left: 'Ряд 1 · Слева',
  row1_center: 'Ряд 1 · Центр',
  row1_right: 'Ряд 1 · Справа',
  row2_left: 'Ряд 2 · Слева',
  row2_right: 'Ряд 2 · Справа',
  row3: 'Ряд 3',
  more_menu: 'Меню «Ещё ▾»',
  popover: 'Поповер',
};

const ALL_TABS: string[] = [];
const MEDIA_TABS = ['search', 'search_and_top', 'top', 'torrents', 'releases', 'downloads', 'offline_downloads', 'history', 'favorites', 'trash'];

export const HEADER_WIDGET_CATALOG: HeaderWidgetSpec[] = [
  { id: 'search_presets', label: 'Поиск: Видео / Музыка / Торренты', group: 'Поиск', relevantTabs: ['search', 'search_and_top', 'top'], defaultVisible: true, defaultPlacement: 'row1_left', defaultOrder: 5, primaryAccent: false, estWidthPx: 228 },
  { id: 'top_toggle', label: 'Топ · 24ч / Месяц / Год', group: 'Поиск', relevantTabs: ['search', 'search_and_top', 'top'], defaultVisible: true, defaultPlacement: 'row1_right', defaultOrder: 15, primaryAccent: false, estWidthPx: 112 },
  { id: 'mode_switch', label: 'Режимы (Музыка / История / Корзина)', group: 'Навигация', relevantTabs: ['music', 'my_wave', 'my_tracks', 'queue', 'music_playlists', 'history', 'favorites', 'trash'], defaultVisible: true, defaultPlacement: 'row1_left', defaultOrder: 10, primaryAccent: false, estWidthPx: 136 },
  { id: 'playlist_chip', label: 'Плейлист (★ Избранное / Мой / …)', group: 'Навигация', relevantTabs: ['torrents', 'releases', 'music', 'music_playlists'], defaultVisible: true, defaultPlacement: 'row1_left', defaultOrder: 20, primaryAccent: false, estWidthPx: 118 },
  { id: 'engine_disk_eco', label: 'Движок загрузок', group: 'Статус', relevantTabs: ['downloads', 'offline_downloads', 'torrents', 'releases'], defaultVisible: true, defaultPlacement: 'row1_left', defaultOrder: 30, primaryAccent: false, estWidthPx: 162 },
  { id: 'unified_search', label: 'Единое поле поиска / magnet:', group: 'Поиск', relevantTabs: ALL_TABS, defaultVisible: true, defaultPlacement: 'row1_center', defaultOrder: 10, primaryAccent: false, estWidthPx: 380 },
  { id: 'primary_cta', label: 'Главная кнопка действия', group: 'Действия', relevantTabs: ALL_TABS, defaultVisible: true, defaultPlacement: 'row1_right', defaultOrder: 10, primaryAccent: true, estWidthPx: 86 },
  { id: 'filters_chips', label: 'Кнопка «Фильтры ▾» и чипы', group: 'Фильтры', relevantTabs: [...MEDIA_TABS, 'my_wave', 'my_tracks', 'queue', 'music_playlists', 'music'], defaultVisible: true, defaultPlacement: 'row1_right', defaultOrder: 25, primaryAccent: false, estWidthPx: 104 },
  { id: 'music_subfilters', label: 'Музыка: Онлайн/Трекеры · FLAC/MP3', group: 'Фильтры', relevantTabs: ['search', 'search_and_top', 'top'], defaultVisible: true, defaultPlacement: 'popover', defaultOrder: 30, primaryAccent: false, estWidthPx: 230 },
  { id: 'hdr_chip', label: 'Быстрый чип «4K HDR»', group: 'Фильтры', relevantTabs: ['search', 'search_and_top', 'top', 'torrents', 'releases'], defaultVisible: true, defaultPlacement: 'popover', defaultOrder: 35, primaryAccent: false, estWidthPx: 74 },
  { id: 'search_count', label: 'Счётчик результатов', group: 'Статус', relevantTabs: ['search', 'search_and_top', 'top'], defaultVisible: false, defaultPlacement: 'row2_right', defaultOrder: 5, primaryAccent: false, estWidthPx: 48 },
  { id: 'inspector_toggle', label: 'Обзор / Инспектор', group: 'Действия', relevantTabs: MEDIA_TABS, defaultVisible: true, defaultPlacement: 'more_menu', defaultOrder: 20, primaryAccent: false, estWidthPx: 88 },
  { id: 'vpn_quick', label: 'AWG / VPN статус', group: 'Сеть', relevantTabs: ALL_TABS, defaultVisible: true, defaultPlacement: 'more_menu', defaultOrder: 30, primaryAccent: false, estWidthPx: 84 },
  { id: 'browser_btn', label: 'Встроенный браузер', group: 'Сеть', relevantTabs: ['search', 'search_and_top', 'top', 'torrents', 'releases', 'community'], defaultVisible: true, defaultPlacement: 'more_menu', defaultOrder: 40, primaryAccent: false, estWidthPx: 120 },
  { id: 'sources_btn', label: 'Проверить зеркала / Источники', group: 'Утилиты', relevantTabs: ['search', 'search_and_top', 'top', 'music', 'my_wave'], defaultVisible: true, defaultPlacement: 'more_menu', defaultOrder: 50, primaryAccent: false, estWidthPx: 124 },
  { id: 'import_export', label: 'Импорт / Экспорт', group: 'Утилиты', relevantTabs: ['torrents', 'releases', 'downloads', 'offline_downloads', 'history', 'favorites'], defaultVisible: true, defaultPlacement: 'more_menu', defaultOrder: 60, primaryAccent: false, estWidthPx: 124 },
  { id: 'period_select', label: 'Период (в «Фильтры ▾»)', group: 'Фильтры', relevantTabs: ['search', 'search_and_top', 'top', 'music', 'my_wave'], defaultVisible: true, defaultPlacement: 'popover', defaultOrder: 10, primaryAccent: false, estWidthPx: 108 },
  { id: 'sort_select', label: 'Сортировка (дубль колонок таблицы)', group: 'Фильтры', relevantTabs: [...MEDIA_TABS, 'my_wave', 'my_tracks'], defaultVisible: false, defaultPlacement: 'row2_right', defaultOrder: 20, primaryAccent: false, estWidthPx: 118 },
  { id: 'refresh_btn', label: 'Обновить (единая кнопка)', group: 'Действия', relevantTabs: ALL_TABS, defaultVisible: true, defaultPlacement: 'row1_right', defaultOrder: 40, primaryAccent: false, estWidthPx: 30 },
  { id: 'row3_quick_bar', label: 'Доп. панель (Ряд 3)', group: 'Расширения', relevantTabs: ALL_TABS, defaultVisible: false, defaultPlacement: 'row3', defaultOrder: 10, primaryAccent: false, estWidthPx: 200 },
];

export function buildHeaderPreset(preset: HeaderPresetKind): HeaderConfig {
  const widgets = HEADER_WIDGET_CATALOG.map((spec) => {
    if (preset === 'compact') {
      const visible = spec.id !== 'sort_select' && spec.id !== 'row3_quick_bar' && spec.id !== 'search_count';
      const placement: WidgetPlacement =
        spec.id === 'search_presets' ? 'row1_left'
          : spec.id === 'unified_search' ? 'row1_center'
            : spec.id === 'primary_cta' || spec.id === 'top_toggle' || spec.id === 'filters_chips' || spec.id === 'refresh_btn' ? 'row1_right'
              : spec.id === 'music_subfilters' || spec.id === 'hdr_chip' || spec.id === 'period_select' ? 'popover'
                : spec.defaultPlacement;
      return { id: spec.id, visible, placement, order: spec.defaultOrder };
    }
    if (preset === 'standard') {
      const visible = spec.id !== 'sort_select' && spec.id !== 'row3_quick_bar';
      const placement: WidgetPlacement =
        spec.id === 'search_presets' ? 'row1_left'
          : spec.id === 'unified_search' ? 'row1_center'
            : spec.id === 'primary_cta' || spec.id === 'top_toggle' || spec.id === 'refresh_btn' ? 'row1_right'
              : spec.id === 'music_subfilters' || spec.id === 'hdr_chip' || spec.id === 'filters_chips' ? 'row2_left'
                : spec.id === 'search_count' ? 'row2_right'
                  : spec.id === 'period_select' ? 'popover'
                    : 'more_menu';
      return { id: spec.id, visible, placement, order: spec.defaultOrder };
    }
    // power (3 rows — all controls visible including Sort, AWG, Overview, Quick Bar)
    const placement: WidgetPlacement =
      spec.id === 'inspector_toggle' || spec.id === 'vpn_quick' || spec.id === 'browser_btn' || spec.id === 'sources_btn'
        ? 'row1_right'
        : spec.id === 'music_subfilters' || spec.id === 'hdr_chip' || spec.id === 'filters_chips'
          ? 'row2_left'
          : spec.id === 'sort_select' || spec.id === 'search_count'
            ? 'row2_right'
            : spec.id === 'row3_quick_bar'
              ? 'row3'
              : spec.defaultPlacement;
    return { id: spec.id, visible: true, placement, order: spec.defaultOrder };
  });
  return {
    preset,
    searchWidthPx: 420,
    syncSearchPosition: true,
    showRow3: preset === 'power',
    showMiniPlayerSlot: true,
    widgets,
  };
}

export function normalizeHeaderConfig(raw: Partial<HeaderConfig>): HeaderConfig {
  const base = buildHeaderPreset(raw.preset || 'compact');
  const existing = new Map((raw.widgets || []).map((w) => [w.id, w]));
  const widgets = HEADER_WIDGET_CATALOG.map((spec) => {
    const found = existing.get(spec.id);
    if (found) return { ...found };
    const fallback = base.widgets.find((b) => b.id === spec.id);
    return fallback ? { ...fallback } : {
      id: spec.id,
      visible: spec.defaultVisible,
      placement: spec.defaultPlacement,
      order: spec.defaultOrder,
    };
  }).sort((a, b) => a.order - b.order);

  return {
    preset: raw.preset || base.preset,
    searchWidthPx: Math.min(760, Math.max(180, raw.searchWidthPx ?? base.searchWidthPx)),
    syncSearchPosition: raw.syncSearchPosition ?? base.syncSearchPosition,
    showRow3: raw.showRow3 ?? base.showRow3,
    showMiniPlayerSlot: raw.showMiniPlayerSlot ?? base.showMiniPlayerSlot,
    widgets,
  };
}

export function isWidgetRelevantForTab(id: string, tabId: string): boolean {
  const spec = HEADER_WIDGET_CATALOG.find((s) => s.id === id);
  if (!spec) return false;
  return spec.relevantTabs.length === 0 || spec.relevantTabs.includes(tabId);
}

export function splitRow1RightOverflow(
  cfg: HeaderConfig,
  tabId: string,
  availableWidthPx: number
): { shown: string[]; more: string[] } {
  const rightItems = cfg.widgets
    .filter((w) => w.visible && w.placement === 'row1_right' && isWidgetRelevantForTab(w.id, tabId))
    .sort((a, b) => a.order - b.order);

  const more = cfg.widgets
    .filter((w) => w.visible && w.placement === 'more_menu' && isWidgetRelevantForTab(w.id, tabId))
    .sort((a, b) => a.order - b.order)
    .map((w) => w.id);

  const budget = Math.max(180, availableWidthPx - 360);
  let used = 0;
  const shown: string[] = [];

  for (const w of rightItems) {
    const spec = HEADER_WIDGET_CATALOG.find((s) => s.id === w.id);
    const ew = spec?.estWidthPx ?? 86;
    const isPrimary = Boolean(spec?.primaryAccent) || w.id === 'refresh_btn';
    if (isPrimary || (shown.length < 5 && used + ew <= budget)) {
      used += ew;
      shown.push(w.id);
    } else {
      more.push(w.id);
    }
  }
  return { shown, more };
}
