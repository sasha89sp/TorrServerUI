import { NAV_ITEMS } from '../data/argusCatalog';
import type {
  CenterSlotKey,
  LayoutConfig,
  NavModuleItemConfig,
  TabId,
  WorkspacePreset,
  ZoneId,
} from '../types/argus';
import type { PerTabTableStore, RowViewMode, TableV2Config } from '../types/tableV2';

const PRESET_ROW_VIEW_TABS: readonly string[] = [
  'releases',
  'offline_downloads',
  'hum',
  'libreget',
  'my_wave',
  'my_tracks',
  'history',
  'favorites',
  'trash',
];

const ALL_ZONE_IDS: readonly ZoneId[] = [
  'left_nav',
  'quick_settings',
  'header',
  'header_status',
  'table',
  'inspector',
  'bottom_status',
];

export function normalizeNavOrder(navOrder?: NavModuleItemConfig[]): NavModuleItemConfig[] {
  const validIds = new Set<TabId>(NAV_ITEMS.map((i) => i.id));
  const seen = new Set<TabId>();
  const out: NavModuleItemConfig[] = [];
  if (navOrder) {
    for (const item of navOrder) {
      if (!validIds.has(item.id) || seen.has(item.id)) continue;
      seen.add(item.id);
      out.push({ id: item.id, visible: item.id === 'settings' ? true : Boolean(item.visible) });
    }
  }
  for (const item of NAV_ITEMS) {
    if (!seen.has(item.id)) out.push({ id: item.id, visible: true });
  }
  return out;
}

export function isTabVisibleInNavOrder(layout: LayoutConfig, tab: TabId): boolean {
  if (tab === 'settings' || tab === 'constructor') return true;
  if (!layout.nav_order || layout.nav_order.length === 0) return true;
  const entry = layout.nav_order.find((it) => it.id === tab);
  return entry ? entry.visible : true;
}

export function captureWorkspacePresetSnapshot(
  id: string,
  label: string,
  layout: LayoutConfig,
  tableStore?: PerTabTableStore,
  navCollapsed = false
): WorkspacePreset {
  const zones = {} as Record<ZoneId, boolean>;
  for (const zid of ALL_ZONE_IDS) {
    zones[zid] = layout.zones[zid]?.visible ?? true;
  }

  const tab_center_slots: Record<string, Partial<Record<CenterSlotKey, boolean>>> = {};
  const tab_zone_overrides: Record<string, Partial<Record<ZoneId, { visible?: boolean }>>> = {};
  for (const [tabKey, ov] of Object.entries(layout.tab_overrides || {})) {
    if (ov?.center_slots && Object.keys(ov.center_slots).length > 0) {
      tab_center_slots[tabKey] = { ...ov.center_slots };
    }
    if (ov?.zone_overrides && Object.keys(ov.zone_overrides).length > 0) {
      const cleanZones: Partial<Record<ZoneId, { visible?: boolean }>> = {};
      for (const [zk, zv] of Object.entries(ov.zone_overrides)) {
        if (zv && typeof zv.visible === 'boolean') {
          cleanZones[zk as ZoneId] = { visible: zv.visible };
        }
      }
      if (Object.keys(cleanZones).length > 0) {
        tab_zone_overrides[tabKey] = cleanZones;
      }
    }
  }

  const tab_row_view_modes: Record<string, RowViewMode> = {};
  if (tableStore?.perTab) {
    for (const tabKey of PRESET_ROW_VIEW_TABS) {
      const mode = tableStore.perTab[tabKey]?.rowViewMode;
      if (mode === 'compact' || mode === 'expanded_poster') {
        tab_row_view_modes[tabKey] = mode;
      }
    }
  }

  return {
    id,
    label,
    zones,
    header_rows: layout.header_rows,
    nav_collapsed: navCollapsed,
    nav_position: layout.nav_position,
    left_blocks: {
      nav: layout.left_blocks?.nav !== false,
      audio: layout.left_blocks?.audio !== false,
      quick_panel: layout.left_blocks?.quick_panel !== false,
    },
    nav_order: normalizeNavOrder(layout.nav_order).map((it) => ({ ...it })),
    ...(Object.keys(tab_center_slots).length > 0 ? { tab_center_slots } : {}),
    ...(Object.keys(tab_zone_overrides).length > 0 ? { tab_zone_overrides } : {}),
    ...(Object.keys(tab_row_view_modes).length > 0 ? { tab_row_view_modes } : {}),
    ...(layout.telemetry_bar_position ? { telemetry_bar_position: layout.telemetry_bar_position } : {}),
    ...(layout.bottom_status_widgets && layout.bottom_status_widgets.length > 0
      ? { bottom_status_widgets: [...layout.bottom_status_widgets] }
      : {}),
    show_slot_restore_bar: layout.show_slot_restore_bar !== false,
  };
}

export function applyWorkspacePresetToState(
  preset: WorkspacePreset,
  layout: LayoutConfig,
  tableStore?: PerTabTableStore
): { nextLayout: LayoutConfig; nextTableStore: PerTabTableStore | null } {
  const nextZones = { ...layout.zones };
  for (const zid of ALL_ZONE_IDS) {
    if (typeof preset.zones?.[zid] === 'boolean') {
      nextZones[zid] = { ...nextZones[zid], visible: preset.zones[zid] };
    }
  }

  // Build updated tab_overrides cleanly: preserve sort_col/sort_dir, apply preset slots & zone_overrides
  const nextTabOverrides: LayoutConfig['tab_overrides'] = {};
  const allTabKeys = new Set<string>([
    ...Object.keys(layout.tab_overrides || {}),
    ...Object.keys(preset.tab_center_slots || {}),
    ...Object.keys(preset.tab_zone_overrides || {}),
  ]);

  for (const tabKey of allTabKeys) {
    const prevOv = layout.tab_overrides?.[tabKey] || {};
    const presetSlots = preset.tab_center_slots?.[tabKey];
    const presetZoneOv = preset.tab_zone_overrides?.[tabKey];

    const nextEntry: LayoutConfig['tab_overrides'][string] = {};
    if (prevOv.sort_col) nextEntry.sort_col = prevOv.sort_col;
    if (prevOv.sort_dir) nextEntry.sort_dir = prevOv.sort_dir;

    if (preset.tab_center_slots) {
      if (presetSlots) nextEntry.center_slots = { ...presetSlots };
    } else if (prevOv.center_slots) {
      nextEntry.center_slots = { ...prevOv.center_slots };
    }

    if (preset.tab_zone_overrides) {
      if (presetZoneOv) {
        const mergedZones: Partial<Record<ZoneId, Partial<LayoutConfig['zones'][ZoneId]>>> = {};
        for (const [zk, zv] of Object.entries(presetZoneOv)) {
          if (zv && typeof zv.visible === 'boolean') {
            mergedZones[zk as ZoneId] = {
              ...(prevOv.zone_overrides?.[zk as ZoneId] || {}),
              visible: zv.visible,
            };
          }
        }
        if (Object.keys(mergedZones).length > 0) {
          nextEntry.zone_overrides = mergedZones;
        }
      }
    } else if (prevOv.zone_overrides) {
      nextEntry.zone_overrides = { ...prevOv.zone_overrides };
    }

    if (Object.keys(nextEntry).length > 0) {
      nextTabOverrides[tabKey] = nextEntry;
    }
  }

  const nextLayout: LayoutConfig = {
    ...layout,
    zones: nextZones,
    header_rows: preset.header_rows ?? layout.header_rows,
    nav_position: preset.nav_position ?? layout.nav_position,
    left_blocks: preset.left_blocks
      ? {
          nav: preset.left_blocks.nav !== false,
          audio: preset.left_blocks.audio !== false,
          quick_panel: preset.left_blocks.quick_panel !== false,
        }
      : layout.left_blocks,
    nav_order: preset.nav_order ? normalizeNavOrder(preset.nav_order) : undefined,
    tab_overrides: nextTabOverrides,
    telemetry_bar_position: preset.telemetry_bar_position ?? layout.telemetry_bar_position,
    bottom_status_widgets: preset.bottom_status_widgets
      ? [...preset.bottom_status_widgets]
      : layout.bottom_status_widgets,
    show_slot_restore_bar:
      typeof preset.show_slot_restore_bar === 'boolean'
        ? preset.show_slot_restore_bar
        : layout.show_slot_restore_bar,
    active_workspace_preset_id: preset.id,
  };

  let nextTableStore: PerTabTableStore | null = null;
  if (tableStore && preset.tab_row_view_modes) {
    const nextPerTab: Record<string, TableV2Config> = { ...tableStore.perTab };
    let changed = false;
    for (const [tabKey, mode] of Object.entries(preset.tab_row_view_modes)) {
      const baseCfg = nextPerTab[tabKey];
      if (!baseCfg) continue;
      if (baseCfg.rowViewMode !== mode) {
        nextPerTab[tabKey] = { ...baseCfg, rowViewMode: mode };
        changed = true;
      }
    }
    if (changed) {
      nextTableStore = { ...tableStore, perTab: nextPerTab };
    }
  }

  return { nextLayout, nextTableStore };
}

export function parseWorkspacePresetJson(raw: string): WorkspacePreset {
  const parsed = JSON.parse(raw) as Partial<WorkspacePreset>;
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
    throw new Error('Ожидается JSON-объект пресета раскладки');
  }
  const zones = {} as Record<ZoneId, boolean>;
  const rawZones = (parsed.zones && typeof parsed.zones === 'object' ? parsed.zones : {}) as Record<
    string,
    unknown
  >;
  for (const zid of ALL_ZONE_IDS) {
    zones[zid] = typeof rawZones[zid] === 'boolean' ? (rawZones[zid] as boolean) : true;
  }
  const label =
    typeof parsed.label === 'string' && parsed.label.trim()
      ? parsed.label.trim()
      : 'Импорт пресета';
  const id =
    typeof parsed.id === 'string' && parsed.id.trim()
      ? parsed.id.trim()
      : `preset_${Date.now()}`;
  return {
    ...parsed,
    id,
    label,
    zones,
    ...(Array.isArray(parsed.nav_order) ? { nav_order: normalizeNavOrder(parsed.nav_order) } : {}),
  };
}
