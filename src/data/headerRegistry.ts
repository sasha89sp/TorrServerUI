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
  { id: 'mode_switch', label: 'Режимы (Поиск / Топ)', group: 'Навигация', relevantTabs: ['search', 'search_and_top', 'top', 'music', 'my_wave', 'my_tracks', 'queue', 'music_playlists', 'history', 'favorites', 'trash'], defaultVisible: true, defaultPlacement: 'row1_left', defaultOrder: 10, primaryAccent: false, estWidthPx: 136 },
  { id: 'playlist_chip', label: 'Плейлист («Мой» / «Общее»)', group: 'Навигация', relevantTabs: ['torrents', 'releases', 'music', 'music_playlists'], defaultVisible: true, defaultPlacement: 'row1_left', defaultOrder: 20, primaryAccent: false, estWidthPx: 118 },
  { id: 'engine_disk_eco', label: 'Движок / Диск / Эко', group: 'Статус', relevantTabs: ['downloads', 'offline_downloads', 'torrents', 'releases'], defaultVisible: true, defaultPlacement: 'row1_left', defaultOrder: 30, primaryAccent: false, estWidthPx: 162 },
  { id: 'unified_search', label: 'Единое поле поиска / magnet:', group: 'Поиск', relevantTabs: ALL_TABS, defaultVisible: true, defaultPlacement: 'row1_center', defaultOrder: 10, primaryAccent: false, estWidthPx: 420 },
  { id: 'primary_cta', label: 'Главная кнопка действия', group: 'Действия', relevantTabs: ALL_TABS, defaultVisible: true, defaultPlacement: 'row1_right', defaultOrder: 10, primaryAccent: true, estWidthPx: 114 },
  { id: 'inspector_toggle', label: 'Обзор / Инспектор', group: 'Действия', relevantTabs: MEDIA_TABS, defaultVisible: true, defaultPlacement: 'row1_right', defaultOrder: 20, primaryAccent: false, estWidthPx: 88 },
  { id: 'vpn_quick', label: 'VPN / Авто', group: 'Сеть', relevantTabs: ALL_TABS, defaultVisible: true, defaultPlacement: 'row1_right', defaultOrder: 30, primaryAccent: false, estWidthPx: 84 },
  { id: 'browser_btn', label: 'Встроенный браузер', group: 'Сеть', relevantTabs: ['search', 'search_and_top', 'top', 'torrents', 'releases', 'community'], defaultVisible: true, defaultPlacement: 'more_menu', defaultOrder: 40, primaryAccent: false, estWidthPx: 120 },
  { id: 'sources_btn', label: 'Источники / Зеркала', group: 'Утилиты', relevantTabs: ['search', 'search_and_top', 'top', 'music', 'my_wave'], defaultVisible: true, defaultPlacement: 'more_menu', defaultOrder: 50, primaryAccent: false, estWidthPx: 124 },
  { id: 'import_export', label: 'Импорт / Экспорт', group: 'Утилиты', relevantTabs: ['torrents', 'releases', 'downloads', 'offline_downloads', 'history', 'favorites'], defaultVisible: true, defaultPlacement: 'more_menu', defaultOrder: 60, primaryAccent: false, estWidthPx: 124 },
  { id: 'filters_chips', label: 'Фильтры и чипы', group: 'Фильтры', relevantTabs: [...MEDIA_TABS, 'my_wave', 'my_tracks', 'queue', 'music_playlists', 'music'], defaultVisible: true, defaultPlacement: 'row2_left', defaultOrder: 10, primaryAccent: false, estWidthPx: 260 },
  { id: 'period_select', label: 'Период (24ч / Месяц / Год)', group: 'Фильтры', relevantTabs: ['search', 'search_and_top', 'top', 'music', 'my_wave'], defaultVisible: true, defaultPlacement: 'row2_right', defaultOrder: 10, primaryAccent: false, estWidthPx: 108 },
  { id: 'sort_select', label: 'Сортировка', group: 'Фильтры', relevantTabs: [...MEDIA_TABS, 'my_wave', 'my_tracks'], defaultVisible: true, defaultPlacement: 'row2_right', defaultOrder: 20, primaryAccent: false, estWidthPx: 118 },
  { id: 'refresh_btn', label: 'Обновить', group: 'Действия', relevantTabs: ALL_TABS, defaultVisible: true, defaultPlacement: 'row2_right', defaultOrder: 30, primaryAccent: false, estWidthPx: 34 },
  { id: 'row3_quick_bar', label: 'Доп. панель (Ряд 3)', group: 'Расширения', relevantTabs: ALL_TABS, defaultVisible: false, defaultPlacement: 'row3', defaultOrder: 10, primaryAccent: false, estWidthPx: 200 },
];

export function buildHeaderPreset(preset: HeaderPresetKind): HeaderConfig {
  const widgets = HEADER_WIDGET_CATALOG.map((spec) => {
    if (preset === 'compact') {
      const visible =
        spec.id === 'unified_search' ||
        spec.id === 'primary_cta' ||
        spec.id === 'refresh_btn' ||
        spec.id === 'vpn_quick';
      const placement: WidgetPlacement = spec.id === 'vpn_quick' ? 'more_menu' : spec.defaultPlacement;
      return { id: spec.id, visible, placement, order: spec.defaultOrder };
    }
    if (preset === 'power') {
      const placement: WidgetPlacement =
        spec.id === 'browser_btn' || spec.id === 'sources_btn'
          ? 'row1_right'
          : spec.id === 'row3_quick_bar'
            ? 'row3'
            : spec.defaultPlacement;
      return { id: spec.id, visible: true, placement, order: spec.defaultOrder };
    }
    return {
      id: spec.id,
      visible: spec.defaultVisible,
      placement: spec.defaultPlacement,
      order: spec.defaultOrder,
    };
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
  const base = buildHeaderPreset(raw.preset || 'standard');
  const existing = new Map((raw.widgets || []).map((w) => [w.id, w]));
  const widgets = HEADER_WIDGET_CATALOG.map((spec) => {
    const found = existing.get(spec.id);
    if (found) return { ...found };
    return {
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

  const budget = Math.max(100, availableWidthPx - 420);
  let used = 0;
  const shown: string[] = [];

  for (const w of rightItems) {
    const spec = HEADER_WIDGET_CATALOG.find((s) => s.id === w.id);
    const ew = spec?.estWidthPx ?? 96;
    const isPrimary = Boolean(spec?.primaryAccent);
    if (isPrimary || (shown.length < 3 && used + ew <= budget)) {
      used += ew;
      shown.push(w.id);
    } else {
      more.push(w.id);
    }
  }
  return { shown, more };
}
