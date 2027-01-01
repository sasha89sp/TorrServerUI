import { NAV_ITEMS } from '../data/argusCatalog';
import { normalizeHeaderConfig } from '../data/headerRegistry';
import { loadNavTreeMode } from '../data/navTreeMeta';
import { normalizePerTabTableStore } from '../data/tablePresets';
import { normalizeTopStatusConfig } from '../data/topStatusRegistry';
import type {
  CenterSlotKey,
  DesignConfig,
  LayoutConfig,
  NavModuleItemConfig,
  TabId,
  TopStatusConfig,
  WorkspacePreset,
  ZoneConfig,
  ZoneId,
} from '../types/argus';
import type { HeaderConfig, PerTabTableStore, RowViewMode, TableV2Config } from '../types/tableV2';
import {
  readSidebarPowerExpanded,
  sanitizeDesignSnapshot,
  sanitizePartialZoneConfig,
} from './presetDesignSanitize';

export {
  SIDEBAR_POWER_EVENT,
  SIDEBAR_POWER_EXPANDED_KEY,
  applySidebarPowerExpanded,
  readSidebarPowerExpanded,
  sanitizeDesignSnapshot,
} from './presetDesignSanitize';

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

function cloneJsonSafe<T>(val: T): T {
  return JSON.parse(JSON.stringify(val)) as T;
}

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

function captureTableStoreForPreset(
  tableStore?: PerTabTableStore
): PerTabTableStore | undefined {
  if (!tableStore) return undefined;
  const normalized = normalizePerTabTableStore(cloneJsonSafe(tableStore));
  // Omit activeReleasePlaylist so switching visual layout does not jump the selected user playlist
  delete normalized.activeReleasePlaylist;
  return normalized;
}

export interface CaptureWorkspacePresetOptions {
  design?: DesignConfig;
  headerConfig?: HeaderConfig;
  topStatusConfig?: TopStatusConfig;
  sidebarPowerExpanded?: boolean;
  navTreeMode?: boolean;
}

export function captureWorkspacePresetSnapshot(
  id: string,
  label: string,
  layout: LayoutConfig,
  tableStore?: PerTabTableStore,
  navCollapsed = false,
  opts?: CaptureWorkspacePresetOptions
): WorkspacePreset {
  const zones = {} as Record<ZoneId, boolean>;
  const zone_styles: NonNullable<WorkspacePreset['zone_styles']> = {};
  for (const zid of ALL_ZONE_IDS) {
    const z = layout.zones[zid];
    zones[zid] = z?.visible ?? true;
    zone_styles[zid] = {
      grid: z?.grid ?? 'inherit',
      capsules: z?.capsules ?? 'inherit',
      ...(typeof z?.collapsed === 'boolean' ? { collapsed: z.collapsed } : {}),
      ...(z?.scope === 'global' || z?.scope === 'tab' ? { scope: z.scope } : {}),
    };
  }

  const tab_center_slots: Record<string, Partial<Record<CenterSlotKey, boolean>>> = {};
  const tab_zone_overrides: Record<string, Partial<Record<ZoneId, Partial<ZoneConfig>>>> = {};
  const tab_sort_overrides: Record<string, { sort_col?: string; sort_dir?: 'asc' | 'desc' }> = {};
  for (const [tabKey, ov] of Object.entries(layout.tab_overrides || {})) {
    if (ov?.center_slots && Object.keys(ov.center_slots).length > 0) {
      tab_center_slots[tabKey] = { ...ov.center_slots };
    }
    if (ov?.zone_overrides && Object.keys(ov.zone_overrides).length > 0) {
      const cleanZones: Partial<Record<ZoneId, Partial<ZoneConfig>>> = {};
      for (const [zk, zv] of Object.entries(ov.zone_overrides)) {
        const clean = sanitizePartialZoneConfig(zv);
        if (clean) {
          cleanZones[zk as ZoneId] = clean;
        }
      }
      if (Object.keys(cleanZones).length > 0) {
        tab_zone_overrides[tabKey] = cleanZones;
      }
    }
    if (ov?.sort_col || ov?.sort_dir) {
      tab_sort_overrides[tabKey] = {
        ...(ov.sort_col ? { sort_col: ov.sort_col } : {}),
        ...(ov.sort_dir ? { sort_dir: ov.sort_dir } : {}),
      };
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

  const table_store = captureTableStoreForPreset(tableStore);
  const header_config = opts?.headerConfig
    ? normalizeHeaderConfig(cloneJsonSafe(opts.headerConfig))
    : undefined;
  const top_status_config = opts?.topStatusConfig
    ? normalizeTopStatusConfig(cloneJsonSafe(opts.topStatusConfig))
    : undefined;
  const design_snapshot = opts?.design
    ? sanitizeDesignSnapshot({
        theme: opts.design.theme,
        accent: opts.design.accent,
        use_system_accent: opts.design.use_system_accent,
        hide_gear_buttons: opts.design.hide_gear_buttons,
        grid: opts.design.grid,
        capsules: opts.design.capsules,
        sizes: opts.design.sizes,
        decorators: opts.design.decorators,
        icon_system: cloneJsonSafe(opts.design.icon_system),
      })
    : undefined;

  const sidebarPowerExpanded =
    typeof opts?.sidebarPowerExpanded === 'boolean'
      ? opts.sidebarPowerExpanded
      : readSidebarPowerExpanded();
  const navTreeMode =
    typeof opts?.navTreeMode === 'boolean' ? opts.navTreeMode : loadNavTreeMode();

  return {
    id,
    label,
    zones,
    zone_styles,
    header_rows: layout.header_rows,
    nav_collapsed: navCollapsed,
    nav_position: layout.nav_position,
    nav_tree_mode: navTreeMode,
    panels_swapped: Boolean(layout.panels_swapped),
    left_blocks: {
      nav: layout.left_blocks?.nav !== false,
      audio: layout.left_blocks?.audio !== false,
      quick_panel: layout.left_blocks?.quick_panel !== false,
    },
    nav_order: normalizeNavOrder(layout.nav_order).map((it) => ({ ...it })),
    ...(Object.keys(tab_center_slots).length > 0 ? { tab_center_slots } : {}),
    ...(Object.keys(tab_zone_overrides).length > 0 ? { tab_zone_overrides } : {}),
    ...(Object.keys(tab_sort_overrides).length > 0 ? { tab_sort_overrides } : {}),
    ...(Object.keys(tab_row_view_modes).length > 0 ? { tab_row_view_modes } : {}),
    ...(table_store ? { table_store } : {}),
    ...(header_config ? { header_config } : {}),
    ...(top_status_config ? { top_status_config } : {}),
    ...(layout.telemetry_bar_position ? { telemetry_bar_position: layout.telemetry_bar_position } : {}),
    ...(layout.telemetry_bar_widgets && layout.telemetry_bar_widgets.length > 0
      ? { telemetry_bar_widgets: [...layout.telemetry_bar_widgets] }
      : {}),
    ...(layout.bottom_status_widgets && layout.bottom_status_widgets.length > 0
      ? { bottom_status_widgets: [...layout.bottom_status_widgets] }
      : {}),
    show_slot_restore_bar: layout.show_slot_restore_bar !== false,
    width_mode: layout.width_mode,
    date_format: layout.date_format,
    hover_freeze: layout.hover_freeze,
    ...(typeof layout.show_dev_toolbar === 'boolean'
      ? { show_dev_toolbar: layout.show_dev_toolbar }
      : {}),
    sidebar_power_expanded: sidebarPowerExpanded,
    ...(design_snapshot ? { design_snapshot } : {}),
  };
}

export interface ApplyWorkspacePresetOptions {
  design?: DesignConfig;
  headerConfig?: HeaderConfig;
  topStatusConfig?: TopStatusConfig;
}

export interface ApplyWorkspacePresetResult {
  nextLayout: LayoutConfig;
  nextTableStore: PerTabTableStore | null;
  nextDesign: DesignConfig | null;
  nextHeaderConfig: HeaderConfig | null;
  nextTopStatusConfig: TopStatusConfig | null;
  nextSidebarPowerExpanded: boolean | null;
  nextNavTreeMode: boolean | null;
}

export function applyWorkspacePresetToState(
  preset: WorkspacePreset,
  layout: LayoutConfig,
  tableStore?: PerTabTableStore,
  opts?: ApplyWorkspacePresetOptions
): ApplyWorkspacePresetResult {
  const nextZones = { ...layout.zones };
  for (const zid of ALL_ZONE_IDS) {
    const prevZ = nextZones[zid];
    const nextVisible =
      typeof preset.zones?.[zid] === 'boolean' ? preset.zones[zid] : prevZ.visible;
    const styleOv = preset.zone_styles?.[zid];
    const nextGrid: ZoneConfig['grid'] = preset.zone_styles
      ? styleOv?.grid ?? 'inherit'
      : prevZ.grid;
    const nextCapsules: ZoneConfig['capsules'] = preset.zone_styles
      ? styleOv?.capsules ?? 'inherit'
      : prevZ.capsules;
    const nextCollapsed =
      typeof styleOv?.collapsed === 'boolean' ? styleOv.collapsed : prevZ.collapsed;
    const nextScope =
      styleOv?.scope === 'global' || styleOv?.scope === 'tab' ? styleOv.scope : prevZ.scope;
    nextZones[zid] = {
      ...prevZ,
      visible: nextVisible,
      grid: nextGrid,
      capsules: nextCapsules,
      ...(typeof nextCollapsed === 'boolean' ? { collapsed: nextCollapsed } : {}),
      ...(nextScope ? { scope: nextScope } : {}),
    };
  }

  const nextTabOverrides: LayoutConfig['tab_overrides'] = {};
  const allTabKeys = new Set<string>([
    ...Object.keys(layout.tab_overrides || {}),
    ...Object.keys(preset.tab_center_slots || {}),
    ...Object.keys(preset.tab_zone_overrides || {}),
    ...Object.keys(preset.tab_sort_overrides || {}),
  ]);

  for (const tabKey of allTabKeys) {
    const prevOv = layout.tab_overrides?.[tabKey] || {};
    const presetSlots = preset.tab_center_slots?.[tabKey];
    const presetZoneOv = preset.tab_zone_overrides?.[tabKey];
    const presetSortOv = preset.tab_sort_overrides?.[tabKey];
    const presetHasSortStack = Boolean(preset.table_store?.perTab?.[tabKey]?.sortStack?.length);

    const nextEntry: LayoutConfig['tab_overrides'][string] = {};
    if (preset.tab_sort_overrides) {
      if (presetSortOv?.sort_col) nextEntry.sort_col = presetSortOv.sort_col;
      if (presetSortOv?.sort_dir) nextEntry.sort_dir = presetSortOv.sort_dir;
    } else if (!presetHasSortStack) {
      if (prevOv.sort_col) nextEntry.sort_col = prevOv.sort_col;
      if (prevOv.sort_dir) nextEntry.sort_dir = prevOv.sort_dir;
    }

    if (preset.tab_center_slots) {
      if (presetSlots) nextEntry.center_slots = { ...presetSlots };
    } else if (prevOv.center_slots) {
      nextEntry.center_slots = { ...prevOv.center_slots };
    }

    if (preset.tab_zone_overrides) {
      if (presetZoneOv) {
        const mergedZones: Partial<Record<ZoneId, Partial<ZoneConfig>>> = {};
        for (const [zk, zv] of Object.entries(presetZoneOv)) {
          const clean = sanitizePartialZoneConfig(zv);
          if (clean) {
            mergedZones[zk as ZoneId] = {
              ...(prevOv.zone_overrides?.[zk as ZoneId] || {}),
              ...clean,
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

  const nextHeaderConfig = preset.header_config
    ? normalizeHeaderConfig(cloneJsonSafe(preset.header_config))
    : null;

  const nextTopStatusConfig = preset.top_status_config
    ? normalizeTopStatusConfig(cloneJsonSafe(preset.top_status_config))
    : null;

  const nextLayout: LayoutConfig = {
    ...layout,
    zones: nextZones,
    header_rows: preset.header_rows ?? layout.header_rows,
    nav_position: preset.nav_position ?? layout.nav_position,
    panels_swapped:
      typeof preset.panels_swapped === 'boolean'
        ? preset.panels_swapped
        : layout.panels_swapped,
    sync_search_position:
      typeof nextHeaderConfig?.syncSearchPosition === 'boolean'
        ? nextHeaderConfig.syncSearchPosition
        : layout.sync_search_position,
    left_blocks: preset.left_blocks
      ? {
          nav: preset.left_blocks.nav !== false,
          audio: preset.left_blocks.audio !== false,
          quick_panel: preset.left_blocks.quick_panel !== false,
        }
      : layout.left_blocks,
    nav_order: preset.nav_order ? normalizeNavOrder(preset.nav_order) : layout.nav_order,
    tab_overrides: nextTabOverrides,
    telemetry_bar_position: preset.telemetry_bar_position ?? layout.telemetry_bar_position,
    telemetry_bar_widgets: preset.telemetry_bar_widgets
      ? [...preset.telemetry_bar_widgets]
      : layout.telemetry_bar_widgets,
    bottom_status_widgets: preset.bottom_status_widgets
      ? [...preset.bottom_status_widgets]
      : layout.bottom_status_widgets,
    show_slot_restore_bar:
      typeof preset.show_slot_restore_bar === 'boolean'
        ? preset.show_slot_restore_bar
        : layout.show_slot_restore_bar,
    width_mode: preset.width_mode ?? layout.width_mode,
    date_format: preset.date_format ?? layout.date_format,
    hover_freeze:
      typeof preset.hover_freeze === 'boolean' ? preset.hover_freeze : layout.hover_freeze,
    show_dev_toolbar:
      typeof preset.show_dev_toolbar === 'boolean'
        ? preset.show_dev_toolbar
        : layout.show_dev_toolbar,
    active_workspace_preset_id: preset.id,
  };

  let nextTableStore: PerTabTableStore | null = null;
  if (preset.table_store) {
    const normalizedStore = normalizePerTabTableStore(cloneJsonSafe(preset.table_store));
    const mergedPerTab: Record<string, TableV2Config> = { ...normalizedStore.perTab };
    if (tableStore?.perTab) {
      for (const [k, cfg] of Object.entries(tableStore.perTab)) {
        if (mergedPerTab[k]) {
          if (
            (!mergedPerTab[k].sortStack || mergedPerTab[k].sortStack.length === 0) &&
            cfg.sortStack &&
            cfg.sortStack.length > 0
          ) {
            mergedPerTab[k] = { ...mergedPerTab[k], sortStack: [...cfg.sortStack] };
          }
        } else if (k.startsWith('releases::pl:') || k.endsWith('::feed')) {
          mergedPerTab[k] = cfg;
        }
      }
    }
    if (preset.tab_row_view_modes) {
      for (const [tabKey, mode] of Object.entries(preset.tab_row_view_modes)) {
        const baseCfg = mergedPerTab[tabKey];
        if (baseCfg && (mode === 'compact' || mode === 'expanded_poster')) {
          mergedPerTab[tabKey] = { ...baseCfg, rowViewMode: mode };
        }
      }
    }
    nextTableStore = {
      ...normalizedStore,
      perTab: mergedPerTab,
      ...(tableStore?.activeReleasePlaylist
        ? { activeReleasePlaylist: tableStore.activeReleasePlaylist }
        : {}),
    };
  } else if (tableStore && preset.tab_row_view_modes) {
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

  let nextDesign: DesignConfig | null = null;
  if (opts?.design && preset.design_snapshot) {
    const snap = sanitizeDesignSnapshot(preset.design_snapshot);
    if (snap) {
      nextDesign = {
        ...opts.design,
        ...(snap.theme ? { theme: snap.theme } : {}),
        ...(snap.accent ? { accent: snap.accent } : {}),
        ...(typeof snap.use_system_accent === 'boolean'
          ? { use_system_accent: snap.use_system_accent }
          : {}),
        hide_gear_buttons:
          typeof snap.hide_gear_buttons === 'boolean'
            ? snap.hide_gear_buttons
            : opts.design.hide_gear_buttons,
        grid: snap.grid ? { ...snap.grid } : opts.design.grid,
        capsules: snap.capsules ? { ...snap.capsules } : opts.design.capsules,
        sizes: {
          ...opts.design.sizes,
          ...(snap.sizes || {}),
        },
        decorators: {
          ...opts.design.decorators,
          ...(snap.decorators || {}),
        },
        ...(snap.icon_system ? { icon_system: cloneJsonSafe(snap.icon_system) } : {}),
      };
    }
  }

  return {
    nextLayout,
    nextTableStore,
    nextDesign,
    nextHeaderConfig,
    nextTopStatusConfig,
    nextSidebarPowerExpanded:
      typeof preset.sidebar_power_expanded === 'boolean' ? preset.sidebar_power_expanded : null,
    nextNavTreeMode:
      typeof preset.nav_tree_mode === 'boolean' ? preset.nav_tree_mode : null,
  };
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

  const design_snapshot = sanitizeDesignSnapshot(parsed.design_snapshot);
  const table_store = parsed.table_store
    ? normalizePerTabTableStore(parsed.table_store)
    : undefined;
  const header_config = parsed.header_config
    ? normalizeHeaderConfig(parsed.header_config)
    : undefined;
  const top_status_config = parsed.top_status_config
    ? normalizeTopStatusConfig(parsed.top_status_config)
    : undefined;

  let tab_zone_overrides: WorkspacePreset['tab_zone_overrides'];
  if (parsed.tab_zone_overrides && typeof parsed.tab_zone_overrides === 'object') {
    const cleanMap: NonNullable<WorkspacePreset['tab_zone_overrides']> = {};
    for (const [tabKey, zMap] of Object.entries(parsed.tab_zone_overrides)) {
      if (!zMap || typeof zMap !== 'object') continue;
      const entry: Partial<Record<ZoneId, Partial<ZoneConfig>>> = {};
      for (const [zk, zv] of Object.entries(zMap)) {
        const clean = sanitizePartialZoneConfig(zv);
        if (clean) entry[zk as ZoneId] = clean;
      }
      if (Object.keys(entry).length > 0) cleanMap[tabKey] = entry;
    }
    if (Object.keys(cleanMap).length > 0) tab_zone_overrides = cleanMap;
  }

  const width_mode =
    parsed.width_mode === 'auto' || parsed.width_mode === 'full' ? parsed.width_mode : undefined;
  const date_format =
    parsed.date_format === 'dd.mm.yy' ||
    parsed.date_format === 'dd_mon_yy' ||
    parsed.date_format === 'relative'
      ? parsed.date_format
      : undefined;

  return {
    ...parsed,
    id,
    label,
    zones,
    ...(Array.isArray(parsed.nav_order) ? { nav_order: normalizeNavOrder(parsed.nav_order) } : {}),
    ...(tab_zone_overrides ? { tab_zone_overrides } : {}),
    ...(width_mode ? { width_mode } : {}),
    ...(date_format ? { date_format } : {}),
    ...(typeof parsed.hover_freeze === 'boolean' ? { hover_freeze: parsed.hover_freeze } : {}),
    ...(typeof parsed.show_dev_toolbar === 'boolean'
      ? { show_dev_toolbar: parsed.show_dev_toolbar }
      : {}),
    ...(typeof parsed.sidebar_power_expanded === 'boolean'
      ? { sidebar_power_expanded: parsed.sidebar_power_expanded }
      : {}),
    ...(typeof parsed.nav_tree_mode === 'boolean' ? { nav_tree_mode: parsed.nav_tree_mode } : {}),
    ...(table_store ? { table_store } : {}),
    ...(header_config ? { header_config } : {}),
    ...(top_status_config ? { top_status_config } : {}),
    ...(design_snapshot ? { design_snapshot } : {}),
  };
}

/**
 * Deep-clones a workspace preset with a new id and guarantees `nav_order` is persisted
 * so hidden/shown left-nav sections are faithfully copied.
 */
export function duplicateWorkspacePreset(
  source: WorkspacePreset,
  fallbackNavOrder?: NavModuleItemConfig[],
  labelSuffix = ' (копия)'
): WorkspacePreset {
  const cloned = cloneJsonSafe(source);
  const newId = `preset_${Date.now()}_${Math.floor(Math.random() * 1000)}`;
  const rawLabel = (source.label || 'Пресет').trim();
  return {
    ...cloned,
    id: newId,
    label: rawLabel.endsWith(labelSuffix.trim()) ? rawLabel : `${rawLabel}${labelSuffix}`,
    nav_order: normalizeNavOrder(source.nav_order ?? fallbackNavOrder).map((it) => ({ ...it })),
  };
}
