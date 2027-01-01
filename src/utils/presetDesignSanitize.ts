import { DEFAULT_DESIGN } from '../data/argusCatalog';
import type {
  DesignConfig,
  IconAnimMode,
  IconHeaderIdleMode,
  IconStyleId,
  IconSystemConfig,
  ThemeId,
  WorkspaceDesignSnapshot,
  ZoneConfig,
} from '../types/argus';

export const SIDEBAR_POWER_EXPANDED_KEY = 'asrx.sidebar_power_expanded';
export const SIDEBAR_POWER_EVENT = 'asrx:sidebar-power-expanded';

const VALID_THEMES: ReadonlySet<string> = new Set<ThemeId>([
  'argus_graphite',
  'midnight_slate',
  'warm_obsidian',
  'deep_nord',
  'pure_dark',
  'light_mica',
]);

const VALID_ICON_STYLES: ReadonlySet<string> = new Set<IconStyleId>([
  'classic_blue',
  'argus_dark',
  'nobg_white_x',
  'nobg_blue_x',
]);

const VALID_ICON_ANIM_MODES: ReadonlySet<string> = new Set<IconAnimMode>([
  'swarm',
  'tetris',
  'vortex',
  'live',
  'scatter_hover',
  'random',
  'off',
]);

const VALID_HEADER_IDLE: ReadonlySet<string> = new Set<IconHeaderIdleMode>([
  'static',
  'scatter_hover',
]);

export function readSidebarPowerExpanded(): boolean {
  try {
    return localStorage.getItem(SIDEBAR_POWER_EXPANDED_KEY) === '1';
  } catch {
    return false;
  }
}

export function applySidebarPowerExpanded(expanded: boolean): void {
  try {
    localStorage.setItem(SIDEBAR_POWER_EXPANDED_KEY, expanded ? '1' : '0');
  } catch {
    // Ignore storage errors
  }
  if (typeof window !== 'undefined') {
    window.dispatchEvent(new CustomEvent<boolean>(SIDEBAR_POWER_EVENT, { detail: expanded }));
  }
}

export function sanitizeIconSystemConfig(raw: unknown): IconSystemConfig | undefined {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return undefined;
  const r = raw as Record<string, unknown>;
  const def = DEFAULT_DESIGN.icon_system;
  const grid_size: 14 | 18 | 24 =
    r.grid_size === 14 || r.grid_size === 18 || r.grid_size === 24
      ? r.grid_size
      : def.grid_size;
  const seam_opacity_pct =
    typeof r.seam_opacity_pct === 'number' && Number.isFinite(r.seam_opacity_pct)
      ? Math.max(0, Math.min(100, r.seam_opacity_pct))
      : def.seam_opacity_pct;

  const splashRaw = (r.splash && typeof r.splash === 'object' ? r.splash : {}) as Record<string, unknown>;
  const headerRaw = (r.header && typeof r.header === 'object' ? r.header : {}) as Record<string, unknown>;
  const osRaw = (r.os_icon && typeof r.os_icon === 'object' ? r.os_icon : {}) as Record<string, unknown>;

  const splashMode =
    typeof splashRaw.mode === 'string' &&
    VALID_ICON_ANIM_MODES.has(splashRaw.mode) &&
    splashRaw.mode !== 'live' &&
    splashRaw.mode !== 'scatter_hover'
      ? (splashRaw.mode as IconSystemConfig['splash']['mode'])
      : def.splash.mode;

  const headerHover =
    typeof headerRaw.hover_click_mode === 'string' &&
    VALID_ICON_ANIM_MODES.has(headerRaw.hover_click_mode) &&
    headerRaw.hover_click_mode !== 'random' &&
    headerRaw.hover_click_mode !== 'scatter_hover'
      ? (headerRaw.hover_click_mode as IconSystemConfig['header']['hover_click_mode'])
      : def.header.hover_click_mode;

  return {
    enabled: typeof r.enabled === 'boolean' ? r.enabled : def.enabled,
    grid_size,
    seam_opacity_pct,
    splash: {
      style:
        typeof splashRaw.style === 'string' && VALID_ICON_STYLES.has(splashRaw.style)
          ? (splashRaw.style as IconStyleId)
          : def.splash.style,
      mode: splashMode,
      glow_on_complete:
        typeof splashRaw.glow_on_complete === 'boolean'
          ? splashRaw.glow_on_complete
          : def.splash.glow_on_complete,
    },
    header: {
      style:
        typeof headerRaw.style === 'string' && VALID_ICON_STYLES.has(headerRaw.style)
          ? (headerRaw.style as IconStyleId)
          : def.header.style,
      idle_mode:
        typeof headerRaw.idle_mode === 'string' && VALID_HEADER_IDLE.has(headerRaw.idle_mode)
          ? (headerRaw.idle_mode as IconHeaderIdleMode)
          : def.header.idle_mode,
      hover_click_mode: headerHover,
      active_task_live:
        typeof headerRaw.active_task_live === 'boolean'
          ? headerRaw.active_task_live
          : def.header.active_task_live,
    },
    os_icon: {
      taskbar_style:
        typeof osRaw.taskbar_style === 'string' && VALID_ICON_STYLES.has(osRaw.taskbar_style)
          ? (osRaw.taskbar_style as IconStyleId)
          : def.os_icon.taskbar_style,
      tray_style:
        typeof osRaw.tray_style === 'string' && VALID_ICON_STYLES.has(osRaw.tray_style)
          ? (osRaw.tray_style as IconStyleId)
          : def.os_icon.tray_style,
      sync_with_header:
        typeof osRaw.sync_with_header === 'boolean'
          ? osRaw.sync_with_header
          : def.os_icon.sync_with_header,
    },
  };
}

export function sanitizePartialZoneConfig(raw: unknown): Partial<ZoneConfig> | undefined {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return undefined;
  const r = raw as Record<string, unknown>;
  const out: Partial<ZoneConfig> = {};
  if (typeof r.visible === 'boolean') out.visible = r.visible;
  if (typeof r.collapsed === 'boolean') out.collapsed = r.collapsed;
  if (r.grid === 'none' || r.grid === 'rows_only' || r.grid === 'full' || r.grid === 'inherit') {
    out.grid = r.grid;
  }
  if (
    r.capsules === 'outline' ||
    r.capsules === 'soft' ||
    r.capsules === 'pill' ||
    r.capsules === 'off' ||
    r.capsules === 'inherit'
  ) {
    out.capsules = r.capsules;
  }
  if (r.scope === 'global' || r.scope === 'tab') {
    out.scope = r.scope;
  }
  return Object.keys(out).length > 0 ? out : undefined;
}

export function sanitizeDesignSnapshot(
  raw: unknown
): WorkspaceDesignSnapshot | undefined {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return undefined;
  const r = raw as Record<string, unknown>;
  const out: WorkspaceDesignSnapshot = {};

  if (typeof r.theme === 'string' && VALID_THEMES.has(r.theme)) {
    out.theme = r.theme as ThemeId;
  }
  if (typeof r.accent === 'string' && r.accent.trim().length > 0) {
    out.accent = r.accent.trim();
  }
  if (typeof r.use_system_accent === 'boolean') {
    out.use_system_accent = r.use_system_accent;
  }
  if (typeof r.hide_gear_buttons === 'boolean') {
    out.hide_gear_buttons = r.hide_gear_buttons;
  }

  if (r.grid && typeof r.grid === 'object') {
    const g = r.grid as Record<string, unknown>;
    const mode =
      g.mode === 'none' || g.mode === 'rows_only' || g.mode === 'full'
        ? g.mode
        : DEFAULT_DESIGN.grid.mode;
    const opacity_pct =
      typeof g.opacity_pct === 'number' && Number.isFinite(g.opacity_pct)
        ? Math.max(0, Math.min(40, g.opacity_pct))
        : DEFAULT_DESIGN.grid.opacity_pct;
    out.grid = { mode, opacity_pct };
  }

  if (r.capsules && typeof r.capsules === 'object') {
    const c = r.capsules as Record<string, unknown>;
    const style =
      c.style === 'outline' || c.style === 'soft' || c.style === 'pill'
        ? c.style
        : DEFAULT_DESIGN.capsules.style;
    out.capsules = {
      enabled:
        typeof c.enabled === 'boolean' ? c.enabled : DEFAULT_DESIGN.capsules.enabled,
      style,
      width_px:
        typeof c.width_px === 'number' && Number.isFinite(c.width_px)
          ? Math.max(140, Math.min(320, c.width_px))
          : DEFAULT_DESIGN.capsules.width_px,
      height_px:
        typeof c.height_px === 'number' && Number.isFinite(c.height_px)
          ? Math.max(22, Math.min(44, c.height_px))
          : DEFAULT_DESIGN.capsules.height_px,
    };
  }

  if (r.sizes && typeof r.sizes === 'object') {
    const s = r.sizes as Record<string, unknown>;
    const nextSizes: Partial<DesignConfig['sizes']> = {};
    const numKeys: (keyof DesignConfig['sizes'])[] = [
      'font_px',
      'table_row_px',
      'settings_row_px',
      'poster_px',
      'radius_px',
      'left_nav_px',
      'inspector_px',
      'search_px',
      'header_r1_px',
      'header_r2_px',
      'header_sb_px',
      'bottom_sb_px',
      'settings_col2_px',
      'settings_col3_px',
    ];
    for (const k of numKeys) {
      const val = s[k];
      if (typeof val === 'number' && Number.isFinite(val)) {
        nextSizes[k] = val;
      }
    }
    if (Object.keys(nextSizes).length > 0) {
      out.sizes = nextSizes;
    }
  }

  if (r.decorators && typeof r.decorators === 'object') {
    const d = r.decorators as Record<string, unknown>;
    const nextDec: Partial<DesignConfig['decorators']> = {};
    if (typeof d.mica_glow_pct === 'number' && Number.isFinite(d.mica_glow_pct)) {
      nextDec.mica_glow_pct = Math.max(0, Math.min(100, d.mica_glow_pct));
    }
    if (typeof d.heatmaps === 'boolean') nextDec.heatmaps = d.heatmaps;
    if (typeof d.progress_underline === 'boolean') {
      nextDec.progress_underline = d.progress_underline;
    }
    if (d.row_style === 'flat' || d.row_style === 'zebra') {
      nextDec.row_style = d.row_style;
    }
    if (
      d.selection_style === 'left_bar' ||
      d.selection_style === 'soft_fill' ||
      d.selection_style === 'outline'
    ) {
      nextDec.selection_style = d.selection_style;
    }
    if (
      d.badge_style === 'outline' ||
      d.badge_style === 'soft' ||
      d.badge_style === 'plain'
    ) {
      nextDec.badge_style = d.badge_style;
    }
    if (typeof d.ambient_poster_tint === 'boolean') {
      nextDec.ambient_poster_tint = d.ambient_poster_tint;
    }
    if (typeof d.active_row_pulse === 'boolean') {
      nextDec.active_row_pulse = d.active_row_pulse;
    }
    if (typeof d.cell_sparklines === 'boolean') {
      nextDec.cell_sparklines = d.cell_sparklines;
    }
    if (
      d.motion_level === 'off' ||
      d.motion_level === 'subtle' ||
      d.motion_level === 'fluent'
    ) {
      nextDec.motion_level = d.motion_level;
    }
    if (typeof d.panel_depth_contrast === 'boolean') {
      nextDec.panel_depth_contrast = d.panel_depth_contrast;
    }
    if (typeof d.accent_thead_tint === 'boolean') {
      nextDec.accent_thead_tint = d.accent_thead_tint;
    }
    if (typeof d.expanded_card_accent === 'boolean') {
      nextDec.expanded_card_accent = d.expanded_card_accent;
    }
    if (typeof d.soft_metric_pills === 'boolean') {
      nextDec.soft_metric_pills = d.soft_metric_pills;
    }
    if (Object.keys(nextDec).length > 0) {
      out.decorators = nextDec;
    }
  }

  const icon_system = sanitizeIconSystemConfig(r.icon_system);
  if (icon_system) {
    out.icon_system = icon_system;
  }

  return Object.keys(out).length > 0 ? out : undefined;
}
