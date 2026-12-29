import { NAV_ITEMS } from '../data/argusCatalog';
import { defaultTableV2ForTab } from '../data/tablePresets';
import type {
  CenterSlotKey,
  LayoutConfig,
  NavModuleItemConfig,
  TabId,
} from '../types/argus';
import type { PerTabTableStore, RowViewMode, TableV2Config } from '../types/tableV2';
import { mirrorUiStateKey } from './portableUiState';

export type LayoutModeKey = 'main' | 'lite';

export const LITE_PROTECT_EXIT_KEY = 'asrx.lite.protect_exit.v1';
const LAYOUT_SNAPSHOT_KEYS: Record<LayoutModeKey, string> = {
  main: 'asrx.layout_snapshot.main.v1',
  lite: 'asrx.layout_snapshot.lite.v1',
};
const ROW_VIEW_SNAPSHOT_KEYS: Record<LayoutModeKey, string> = {
  main: 'asrx.row_view_snapshot.main.v1',
  lite: 'asrx.row_view_snapshot.lite.v1',
};

export const LITE_VISIBLE_NAV_IDS: readonly TabId[] = [
  'releases',
  'hum',
  'libreget',
  'offline_downloads',
  'settings',
];

export const LITE_NAV_LABELS: Partial<Record<Exclude<TabId, 'constructor'>, string>> = {
  releases: 'Фильмы',
  hum: 'Музыка',
  libreget: 'Видеоклипы',
  offline_downloads: 'Загрузки',
  settings: 'Настройки',
};

export const LITE_MEDIA_TABS: readonly TabId[] = [
  'releases',
  'hum',
  'libreget',
  'offline_downloads',
];

export const LITE_DEFAULT_CENTER_SLOTS: Record<
  'releases' | 'hum' | 'libreget' | 'offline_downloads',
  Record<CenterSlotKey, boolean>
> = {
  releases: {
    widgets: false,
    search: true,
    quick_1: false,
    quick_2: false,
    playlists: false,
    albums: false,
  },
  hum: {
    widgets: false,
    search: true,
    quick_1: false,
    quick_2: false,
    playlists: false,
    albums: true,
  },
  libreget: {
    widgets: false,
    search: true,
    quick_1: false,
    quick_2: true,
    playlists: false,
    albums: true,
  },
  offline_downloads: {
    widgets: false,
    search: true,
    quick_1: false,
    quick_2: true,
    playlists: false,
    albums: false,
  },
};

export function getNavDisplayLabel(id: TabId, defaultLabel: string, isLite: boolean): string {
  if (!isLite || id === 'constructor') return defaultLabel;
  return LITE_NAV_LABELS[id] ?? defaultLabel;
}

export function buildLiteNavOrder(): NavModuleItemConfig[] {
  const visibleSet = new Set<TabId>(LITE_VISIBLE_NAV_IDS);
  const first: NavModuleItemConfig[] = LITE_VISIBLE_NAV_IDS.map((id) => ({
    id,
    visible: true,
  }));
  const rest: NavModuleItemConfig[] = NAV_ITEMS.filter((it) => !visibleSet.has(it.id)).map(
    (it) => ({
      id: it.id,
      visible: false,
    })
  );
  return [...first, ...rest];
}

export function buildDefaultLiteLayout(base: LayoutConfig): LayoutConfig {
  const cloned: LayoutConfig = JSON.parse(JSON.stringify(base)) as LayoutConfig;
  return {
    ...cloned,
    active_device_profile: 'lite',
    nav_position: 'left',
    zones: {
      ...cloned.zones,
      left_nav: { ...cloned.zones.left_nav, visible: true },
      quick_settings: { ...cloned.zones.quick_settings, visible: false },
      header: { ...cloned.zones.header, visible: true },
      header_status: { ...cloned.zones.header_status, visible: true },
      table: { ...cloned.zones.table, visible: true },
      inspector: { ...cloned.zones.inspector, visible: false },
      bottom_status: { ...cloned.zones.bottom_status, visible: true },
    },
    left_blocks: {
      nav: true,
      audio: true,
      quick_panel: false,
    },
    nav_order: buildLiteNavOrder(),
    tab_overrides: {
      ...cloned.tab_overrides,
      releases: {
        ...(cloned.tab_overrides.releases || {}),
        center_slots: { ...LITE_DEFAULT_CENTER_SLOTS.releases },
      },
      hum: {
        ...(cloned.tab_overrides.hum || {}),
        center_slots: { ...LITE_DEFAULT_CENTER_SLOTS.hum },
      },
      libreget: {
        ...(cloned.tab_overrides.libreget || {}),
        center_slots: { ...LITE_DEFAULT_CENTER_SLOTS.libreget },
      },
      offline_downloads: {
        ...(cloned.tab_overrides.offline_downloads || {}),
        center_slots: { ...LITE_DEFAULT_CENTER_SLOTS.offline_downloads },
      },
      settings: {
        ...(cloned.tab_overrides.settings || {}),
        zone_overrides: {
          ...(cloned.tab_overrides.settings?.zone_overrides || {}),
          inspector: {
            ...(cloned.tab_overrides.settings?.zone_overrides?.inspector || {}),
            visible: true,
          },
        },
      },
    },
  };
}

export function readLiteProtectExit(): boolean {
  try {
    return window.localStorage.getItem(LITE_PROTECT_EXIT_KEY) === '1';
  } catch {
    return false;
  }
}

export function saveLiteProtectExit(enabled: boolean): void {
  const val = enabled ? '1' : '0';
  try {
    window.localStorage.setItem(LITE_PROTECT_EXIT_KEY, val);
    mirrorUiStateKey(LITE_PROTECT_EXIT_KEY, val);
  } catch {
    /* ignore */
  }
}

export function saveLayoutSnapshot(mode: LayoutModeKey, layout: LayoutConfig): void {
  const key = LAYOUT_SNAPSHOT_KEYS[mode];
  try {
    const raw = JSON.stringify(layout);
    window.localStorage.setItem(key, raw);
    mirrorUiStateKey(key, raw);
  } catch {
    /* ignore */
  }
}

export function loadLayoutSnapshot(mode: LayoutModeKey): LayoutConfig | null {
  const key = LAYOUT_SNAPSHOT_KEYS[mode];
  try {
    const raw = window.localStorage.getItem(key);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<LayoutConfig>;
    if (!parsed || typeof parsed !== 'object' || !parsed.zones) return null;
    return parsed as LayoutConfig;
  } catch {
    return null;
  }
}

type RowViewSnapshot = Record<string, RowViewMode | undefined>;

export function saveRowViewSnapshot(mode: LayoutModeKey, store: PerTabTableStore): void {
  const key = ROW_VIEW_SNAPSHOT_KEYS[mode];
  const snap: RowViewSnapshot = {};
  for (const tab of LITE_MEDIA_TABS) {
    snap[tab] = store.perTab[tab]?.rowViewMode;
  }
  try {
    const raw = JSON.stringify(snap);
    window.localStorage.setItem(key, raw);
    mirrorUiStateKey(key, raw);
  } catch {
    /* ignore */
  }
}

export function loadRowViewSnapshot(mode: LayoutModeKey): RowViewSnapshot | null {
  const key = ROW_VIEW_SNAPSHOT_KEYS[mode];
  try {
    const raw = window.localStorage.getItem(key);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as RowViewSnapshot;
    if (!parsed || typeof parsed !== 'object') return null;
    return parsed;
  } catch {
    return null;
  }
}

export function applyRowViewSnapshotToStore(
  store: PerTabTableStore,
  snapshot: RowViewSnapshot | null,
  fallbackMode: RowViewMode
): PerTabTableStore {
  const nextPerTab: Record<string, TableV2Config> = { ...store.perTab };
  for (const tab of LITE_MEDIA_TABS) {
    const baseCfg = nextPerTab[tab] || defaultTableV2ForTab(tab);
    const targetMode =
      snapshot && Object.prototype.hasOwnProperty.call(snapshot, tab)
        ? snapshot[tab]
        : fallbackMode;
    nextPerTab[tab] = {
      ...baseCfg,
      rowViewMode: targetMode,
    };
  }
  return { ...store, perTab: nextPerTab };
}

export function isTabVisibleInNavOrder(layout: LayoutConfig, tab: TabId): boolean {
  if (tab === 'settings') return true;
  if (!layout.nav_order || layout.nav_order.length === 0) return true;
  const entry = layout.nav_order.find((it) => it.id === tab);
  return entry ? entry.visible : true;
}
