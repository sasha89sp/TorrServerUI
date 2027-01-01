import { ARGUS_THEMES, DEFAULT_DESIGN, DEFAULT_LAYOUT, DEFAULT_SETTINGS } from '../data/argusCatalog';
import type {
  AppSettingsSplit,
  CapsuleStyle,
  DesignConfig,
  DeviceProfileId,
  GridMode,
  LayoutConfig,
  MotionLevel,
  NavPosition,
  ThemeId,
  ZoneConfig,
  ZoneId,
} from '../types/argus';

type AnyObj = Record<string, unknown>;

function asObj(v: unknown): AnyObj {
  return v && typeof v === 'object' && !Array.isArray(v) ? (v as AnyObj) : {};
}

function asNum(v: unknown, fallback: number, min?: number, max?: number): number {
  const n = typeof v === 'number' && Number.isFinite(v) ? v : fallback;
  const lo = min !== undefined ? Math.max(min, n) : n;
  return max !== undefined ? Math.min(max, lo) : lo;
}

function asBool(v: unknown, fallback: boolean): boolean {
  return typeof v === 'boolean' ? v : fallback;
}

function asStr(v: unknown, fallback: string): string {
  return typeof v === 'string' && v.trim().length > 0 ? v : fallback;
}

const VALID_GRID = new Set<GridMode>(['none', 'rows_only', 'full']);
const VALID_CAPSULE = new Set<CapsuleStyle>(['outline', 'soft', 'pill']);
const VALID_MOTION = new Set<MotionLevel>(['off', 'subtle', 'fluent']);
const VALID_PROFILES = new Set<DeviceProfileId>(['desktop', 'tablet', 'android', 'tv']);
const VALID_NAV = new Set<NavPosition>(['left', 'top']);
const ALL_ZONES: ZoneId[] = [
  'left_nav',
  'quick_settings',
  'header',
  'header_status',
  'table',
  'inspector',
  'bottom_status',
];

/**
 * Safely converts both React/Tauri v2 `DesignConfig` and legacy Slint `crates/core`
 * `design.json` (which uses `theme_id`, `accent_hex`, `grid_mode`, `sliders.*`) into
 * a guaranteed complete `DesignConfig`. Prevents startup crashes from missing nested keys.
 */
export function normalizeDesignConfig(raw: unknown): DesignConfig {
  const r = asObj(raw);
  const gridRaw = asObj(r.grid);
  const capRaw = asObj(r.capsules);
  const sizesRaw = asObj(r.sizes);
  const slidersRaw = asObj(r.sliders); // Legacy Slint key
  const decRaw = asObj(r.decorators);
  const icRaw = asObj(r.icon_system);
  const icSplash = asObj(icRaw.splash);
  const icHeader = asObj(icRaw.header);
  const icOs = asObj(icRaw.os_icon);

  const themeCand = (r.theme ?? r.theme_id) as ThemeId;
  const theme: ThemeId = themeCand && themeCand in ARGUS_THEMES ? themeCand : DEFAULT_DESIGN.theme;
  const accentRaw = asStr(r.accent ?? r.accent_hex, DEFAULT_DESIGN.accent);
  const accent = /^#[0-9a-f]{6}$/i.test(accentRaw) ? accentRaw : DEFAULT_DESIGN.accent;

  const gmCand = (gridRaw.mode ?? r.grid_mode) as GridMode;
  const gridMode: GridMode = VALID_GRID.has(gmCand) ? gmCand : DEFAULT_DESIGN.grid.mode;

  const capStyleCand = capRaw.style as CapsuleStyle;
  const capStyle: CapsuleStyle = VALID_CAPSULE.has(capStyleCand)
    ? capStyleCand
    : DEFAULT_DESIGN.capsules.style;

  const motionCand = decRaw.motion_level as MotionLevel;
  const motionLevel: MotionLevel = VALID_MOTION.has(motionCand)
    ? motionCand
    : DEFAULT_DESIGN.decorators.motion_level;

  const gridSizeCand = icRaw.grid_size;
  const gridSize: 14 | 18 | 24 =
    gridSizeCand === 14 || gridSizeCand === 18 || gridSizeCand === 24
      ? gridSizeCand
      : DEFAULT_DESIGN.icon_system.grid_size;

  const ds = DEFAULT_DESIGN.sizes;
  return {
    schema_version: 2,
    theme,
    accent,
    use_system_accent: asBool(r.use_system_accent, DEFAULT_DESIGN.use_system_accent),
    hide_gear_buttons: asBool(r.hide_gear_buttons, DEFAULT_DESIGN.hide_gear_buttons),
    grid: {
      mode: gridMode,
      opacity_pct: asNum(
        gridRaw.opacity_pct ?? slidersRaw.grid_opacity_pct,
        DEFAULT_DESIGN.grid.opacity_pct,
        0,
        40
      ),
    },
    capsules: {
      enabled: asBool(capRaw.enabled, DEFAULT_DESIGN.capsules.enabled),
      style: capStyle,
      width_px: asNum(
        capRaw.width_px ?? slidersRaw.capsule_width_px,
        DEFAULT_DESIGN.capsules.width_px,
        140,
        320
      ),
      height_px: asNum(
        capRaw.height_px ?? slidersRaw.capsule_height_px,
        DEFAULT_DESIGN.capsules.height_px,
        22,
        44
      ),
    },
    sizes: {
      font_px: asNum(sizesRaw.font_px ?? slidersRaw.base_font_size_px, ds.font_px, 10, 22),
      table_row_px: asNum(
        sizesRaw.table_row_px ?? slidersRaw.table_row_height_px,
        ds.table_row_px,
        24,
        64
      ),
      settings_row_px: asNum(
        sizesRaw.settings_row_px ?? slidersRaw.settings_row_height_px,
        ds.settings_row_px,
        34,
        64
      ),
      poster_px: asNum(sizesRaw.poster_px ?? slidersRaw.poster_size_px, ds.poster_px, 18, 72),
      radius_px: asNum(sizesRaw.radius_px ?? slidersRaw.corner_radius_px, ds.radius_px, 0, 14),
      left_nav_px: asNum(
        sizesRaw.left_nav_px ?? slidersRaw.left_nav_width_px,
        ds.left_nav_px,
        150,
        400
      ),
      inspector_px: asNum(
        sizesRaw.inspector_px ?? slidersRaw.right_inspector_width_px,
        ds.inspector_px,
        220,
        560
      ),
      search_px: asNum(
        sizesRaw.search_px ?? slidersRaw.unified_search_width_px,
        ds.search_px,
        220,
        640
      ),
      header_r1_px: asNum(
        sizesRaw.header_r1_px ?? slidersRaw.header_row1_height_px,
        ds.header_r1_px,
        28,
        48
      ),
      header_r2_px: asNum(
        sizesRaw.header_r2_px ?? slidersRaw.header_row2_height_px,
        ds.header_r2_px,
        24,
        42
      ),
      header_sb_px: asNum(
        sizesRaw.header_sb_px ?? slidersRaw.header_status_height_px,
        ds.header_sb_px,
        22,
        42
      ),
      bottom_sb_px: asNum(
        sizesRaw.bottom_sb_px ?? slidersRaw.bottom_status_height_px,
        ds.bottom_sb_px,
        22,
        40
      ),
      settings_col2_px: asNum(
        sizesRaw.settings_col2_px ?? slidersRaw.settings_col2_width_px,
        ds.settings_col2_px,
        110,
        280
      ),
      settings_col3_px: asNum(
        sizesRaw.settings_col3_px ?? slidersRaw.settings_col3_width_px,
        ds.settings_col3_px,
        160,
        360
      ),
    },
    decorators: {
      mica_glow_pct: asNum(
        decRaw.mica_glow_pct ?? slidersRaw.mica_glow_pct,
        DEFAULT_DESIGN.decorators.mica_glow_pct,
        0,
        100
      ),
      heatmaps: asBool(
        decRaw.heatmaps ?? decRaw.heatmaps_enabled,
        DEFAULT_DESIGN.decorators.heatmaps
      ),
      progress_underline: asBool(
        decRaw.progress_underline,
        DEFAULT_DESIGN.decorators.progress_underline
      ),
      row_style:
        decRaw.row_style === 'zebra' ? 'zebra' : 'flat',
      selection_style:
        decRaw.selection_style === 'soft_fill' || decRaw.selection_style === 'outline'
          ? decRaw.selection_style
          : 'left_bar',
      badge_style:
        decRaw.badge_style === 'soft' || decRaw.badge_style === 'plain'
          ? decRaw.badge_style
          : 'outline',
      ambient_poster_tint: asBool(
        decRaw.ambient_poster_tint,
        DEFAULT_DESIGN.decorators.ambient_poster_tint
      ),
      active_row_pulse: asBool(decRaw.active_row_pulse, DEFAULT_DESIGN.decorators.active_row_pulse),
      cell_sparklines: asBool(decRaw.cell_sparklines, DEFAULT_DESIGN.decorators.cell_sparklines),
      motion_level: motionLevel,
      panel_depth_contrast: asBool(
        decRaw.panel_depth_contrast,
        Boolean(DEFAULT_DESIGN.decorators.panel_depth_contrast)
      ),
      accent_thead_tint: asBool(
        decRaw.accent_thead_tint,
        Boolean(DEFAULT_DESIGN.decorators.accent_thead_tint)
      ),
      expanded_card_accent: asBool(
        decRaw.expanded_card_accent,
        Boolean(DEFAULT_DESIGN.decorators.expanded_card_accent)
      ),
      soft_metric_pills: asBool(
        decRaw.soft_metric_pills,
        Boolean(DEFAULT_DESIGN.decorators.soft_metric_pills)
      ),
    },
    icon_system: {
      enabled: asBool(icRaw.enabled, DEFAULT_DESIGN.icon_system.enabled),
      grid_size: gridSize,
      seam_opacity_pct: asNum(
        icRaw.seam_opacity_pct,
        DEFAULT_DESIGN.icon_system.seam_opacity_pct,
        0,
        100
      ),
      splash: {
        ...DEFAULT_DESIGN.icon_system.splash,
        ...(icSplash as Partial<DesignConfig['icon_system']['splash']>),
      },
      header: {
        ...DEFAULT_DESIGN.icon_system.header,
        ...(icHeader as Partial<DesignConfig['icon_system']['header']>),
      },
      os_icon: {
        ...DEFAULT_DESIGN.icon_system.os_icon,
        ...(icOs as Partial<DesignConfig['icon_system']['os_icon']>),
      },
    },
  };
}

/**
 * Safely normalizes `LayoutConfig` from both React v2 and legacy Slint `crates/core`
 * `layout.json` (which stores `device_profiles` instead of `zones`).
 */
export function normalizeLayoutConfig(raw: unknown): LayoutConfig {
  const r = asObj(raw);
  const rawZones = asObj(r.zones);
  const zones = {} as Record<ZoneId, ZoneConfig>;
  for (const zid of ALL_ZONES) {
    const defZ = DEFAULT_LAYOUT.zones[zid];
    const z = asObj(rawZones[zid]);
    zones[zid] = {
      ...defZ,
      ...z,
      visible: asBool(z.visible, defZ.visible),
      grid:
        z.grid === 'none' || z.grid === 'rows_only' || z.grid === 'full' || z.grid === 'inherit'
          ? z.grid
          : defZ.grid,
      capsules:
        z.capsules === 'outline' ||
        z.capsules === 'soft' ||
        z.capsules === 'pill' ||
        z.capsules === 'off' ||
        z.capsules === 'inherit'
          ? z.capsules
          : defZ.capsules,
    };
  }

  const rawProf = String(r.active_device_profile || '');
  const wasLegacyLite = rawProf === 'lite';
  const profCand = rawProf as DeviceProfileId;
  const active_device_profile: DeviceProfileId = VALID_PROFILES.has(profCand)
    ? profCand
    : DEFAULT_LAYOUT.active_device_profile;

  const navCand = r.nav_position as NavPosition;
  const nav_position: NavPosition = VALID_NAV.has(navCand) ? navCand : DEFAULT_LAYOUT.nav_position;

  const headerRowsRaw = r.header_rows;
  const header_rows: 1 | 2 | 3 =
    headerRowsRaw === 1 || headerRowsRaw === 2 || headerRowsRaw === 3
      ? headerRowsRaw
      : DEFAULT_LAYOUT.header_rows;

  const telPos = r.telemetry_bar_position;
  const telemetry_bar_position =
    telPos === 'above_table' || telPos === 'above_bottom' || telPos === 'hidden'
      ? telPos
      : undefined;

  const rawLeftBlocks = asObj(r.left_blocks);
  const left_blocks = {
    nav: asBool(rawLeftBlocks.nav, true),
    audio: asBool(rawLeftBlocks.audio, true),
    quick_panel: asBool(rawLeftBlocks.quick_panel, true),
  };

  const LEGACY_STOCK_IDS = new Set(['focus', 'split', 'studio']);
  const rawPresets = Array.isArray(r.workspace_presets)
    ? (r.workspace_presets as LayoutConfig['workspace_presets'])
    : undefined;
  const onlyLegacyStock =
    Boolean(rawPresets && rawPresets.length > 0) &&
    rawPresets!.every((p) => p && typeof p.id === 'string' && LEGACY_STOCK_IDS.has(p.id));
  const workspace_presets = onlyLegacyStock ? undefined : rawPresets;

  const rawActivePresetId =
    typeof r.active_workspace_preset_id === 'string' && r.active_workspace_preset_id.trim()
      ? r.active_workspace_preset_id.trim()
      : undefined;
  const active_workspace_preset_id = onlyLegacyStock
    ? wasLegacyLite
      ? 'lite'
      : DEFAULT_LAYOUT.active_workspace_preset_id
    : rawActivePresetId || (wasLegacyLite ? 'lite' : DEFAULT_LAYOUT.active_workspace_preset_id);

  return {
    schema_version: 2,
    active_device_profile,
    sync_search_position: asBool(r.sync_search_position, DEFAULT_LAYOUT.sync_search_position),
    nav_position,
    header_rows,
    width_mode: r.width_mode === 'full' ? 'full' : 'auto',
    date_format:
      r.date_format === 'dd_mon_yy' || r.date_format === 'relative'
        ? r.date_format
        : 'dd.mm.yy',
    hover_freeze: asBool(r.hover_freeze, DEFAULT_LAYOUT.hover_freeze),
    panels_swapped: asBool(r.panels_swapped, false),
    show_dev_toolbar: typeof r.show_dev_toolbar === 'boolean' ? r.show_dev_toolbar : undefined,
    show_slot_restore_bar:
      typeof r.show_slot_restore_bar === 'boolean' ? r.show_slot_restore_bar : undefined,
    bottom_status_widgets: Array.isArray(r.bottom_status_widgets)
      ? (r.bottom_status_widgets as LayoutConfig['bottom_status_widgets'])
      : undefined,
    telemetry_bar_position,
    telemetry_bar_widgets: Array.isArray(r.telemetry_bar_widgets)
      ? (r.telemetry_bar_widgets as LayoutConfig['telemetry_bar_widgets'])
      : undefined,
    nav_order: Array.isArray(r.nav_order)
      ? (r.nav_order as LayoutConfig['nav_order'])
      : undefined,
    workspace_presets,
    active_workspace_preset_id,
    left_blocks,
    zones,
    tab_overrides: asObj(r.tab_overrides) as LayoutConfig['tab_overrides'],
  };
}

/**
 * Safely normalizes `AppSettingsSplit`, guaranteeing `portable` and `device_local`
 * exist with valid defaults even when loading an older Slint `settings.json`.
 */
export function normalizeSettingsSplit(raw: unknown): AppSettingsSplit {
  const r = asObj(raw);
  const p = asObj(r.portable);
  const dl = asObj(r.device_local);
  const legacyPlayer = asObj(dl.player);
  const legacyEngine = asObj(p.engine);

  const defP = DEFAULT_SETTINGS.portable;
  const defD = DEFAULT_SETTINGS.device_local;

  const port = asNum(legacyEngine.port, 8090, 1, 65535);
  const fallbackUrl = port ? `http://127.0.0.1:${port}` : defD.torrserver_url;

  return {
    schema_version: 2,
    portable: {
      language: p.language === 'en' ? 'en' : defP.language,
      minimize_to_tray: asBool(p.minimize_to_tray, defP.minimize_to_tray),
      webview_sleep_on_minimize: asBool(
        p.webview_sleep_on_minimize,
        defP.webview_sleep_on_minimize
      ),
      autostart:
        p.autostart === 'normal' || p.autostart === 'minimized' ? p.autostart : defP.autostart,
      player_mode:
        p.player_mode === 'external_exe' || p.player_mode === 'system_default'
          ? p.player_mode
          : defP.player_mode,
      mpv_render:
        p.mpv_render === 'gpu-next' || p.mpv_render === 'software'
          ? p.mpv_render
          : defP.mpv_render,
      replay_gain:
        p.replay_gain === 'album' || p.replay_gain === 'off' ? p.replay_gain : defP.replay_gain,
      eco_mode: asBool(p.eco_mode, defP.eco_mode),
      sleep_timer_min: asNum(p.sleep_timer_min, defP.sleep_timer_min, 0, 240),
      tracker_timeout_sec: asNum(p.tracker_timeout_sec, defP.tracker_timeout_sec, 3, 120),
      proxy_mode:
        p.proxy_mode === 'direct' ||
        p.proxy_mode === 'amneziawg' ||
        p.proxy_mode === 'tor'
          ? p.proxy_mode
          : defP.proxy_mode,
      webdav_enabled: asBool(p.webdav_enabled, defP.webdav_enabled),
      p2p_enabled: asBool(p.p2p_enabled, defP.p2p_enabled),
    },
    device_local: {
      external_player_path: asStr(
        dl.external_player_path ?? legacyPlayer.custom_exe_path,
        defD.external_player_path
      ),
      downloads_dir: asStr(dl.downloads_dir, defD.downloads_dir),
      music_cache_dir: asStr(dl.music_cache_dir, defD.music_cache_dir),
      torrserver_url: asStr(dl.torrserver_url, fallbackUrl),
      userdata_path: asStr(dl.userdata_path, defD.userdata_path),
    },
  };
}
