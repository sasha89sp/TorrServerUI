import type {
  AppSettingsSplit,
  DesignConfig,
  DeviceProfileId,
  LayoutConfig,
  MediaRow,
  NavModuleItemConfig,
  ServiceItem,
  SettingsTabId,
  TabId,
  ThemeId,
  WorkspacePreset,
} from '../types/argus';
import { buildHeaderPreset, normalizeHeaderConfig } from './headerRegistry';
import { LITE_PRESET_RAW_JSON } from './litePresetSnapshot';
import { createDefaultPerTabStore, normalizePerTabTableStore } from './tablePresets';
import { buildDefaultTopStatusConfig, normalizeTopStatusConfig } from './topStatusRegistry';

export interface ThemeSpec {
  id: ThemeId;
  name: string;
  light: boolean;
  base: string;
  chrome: string;
  table: string;
  thead: string;
  surf: string;
  elev: string;
  alt: string;
  hover: string;
  sel: string;
  inp: string;
  ico: string;
  border: string;
  text: string;
  muted: string;
  dim: string;
}

export const ARGUS_THEMES: Record<ThemeId, ThemeSpec> = {
  argus_graphite: {
    id: 'argus_graphite',
    name: 'Argus Graphite',
    light: false,
    base: '#111317', chrome: '#13151a', table: '#1c1c1e', thead: '#17171a',
    surf: '#181a1f', elev: '#232327', alt: '#19191c', hover: '#24262b',
    sel: '#1e2f3d', inp: '#14161b', ico: '#202228', border: '#2a2f38',
    text: '#e6eaf0', muted: '#949ba8', dim: '#6e6e77',
  },
  midnight_slate: {
    id: 'midnight_slate',
    name: 'Midnight Slate',
    light: false,
    base: '#0f1420', chrome: '#0b0f19', table: '#131926', thead: '#0f1522',
    surf: '#151c2b', elev: '#1d263b', alt: '#111724', hover: '#1d273c',
    sel: '#1b314b', inp: '#0e131e', ico: '#1a2234', border: '#26324a',
    text: '#eaf0fa', muted: '#8d9cb8', dim: '#566480',
  },
  warm_obsidian: {
    id: 'warm_obsidian',
    name: 'Warm Obsidian',
    light: false,
    base: '#181513', chrome: '#12100e', table: '#1e1a17', thead: '#171412',
    surf: '#201c19', elev: '#292420', alt: '#1b1815', hover: '#2a2420',
    sel: '#332820', inp: '#151210', ico: '#26211d', border: '#38302a',
    text: '#f2ece6', muted: '#a6988d', dim: '#6e6259',
  },
  deep_nord: {
    id: 'deep_nord',
    name: 'Deep Nord',
    light: false,
    base: '#171c24', chrome: '#12171e', table: '#1c222d', thead: '#161b24',
    surf: '#1e2430', elev: '#262e3d', alt: '#1a202a', hover: '#273040',
    sel: '#22364a', inp: '#141921', ico: '#232b38', border: '#303a4c',
    text: '#edf2f7', muted: '#94a3b8', dim: '#616e85',
  },
  pure_dark: {
    id: 'pure_dark',
    name: 'Pure Dark',
    light: false,
    base: '#0b0c0e', chrome: '#070809', table: '#121316', thead: '#0d0e10',
    surf: '#141518', elev: '#1c1e24', alt: '#101114', hover: '#1c1e24',
    sel: '#162836', inp: '#0a0b0d', ico: '#181a1f', border: '#252830',
    text: '#f0f2f5', muted: '#88909c', dim: '#555c66',
  },
  light_mica: {
    id: 'light_mica',
    name: 'Light Mica',
    light: true,
    base: '#f3f5f8', chrome: '#e9edf2', table: '#ffffff', thead: '#f1f4f8',
    surf: '#ffffff', elev: '#ffffff', alt: '#f8fafc', hover: '#edf1f7',
    sel: '#dbeafe', inp: '#ffffff', ico: '#f0f3f7', border: '#cfd6e0',
    text: '#141923', muted: '#4e5868', dim: '#7d8796',
  },
};

export const ARGUS_ACCENTS = [
  { id: 'cyan', label: 'Cyan', hex: '#22d3ee', rgb: '34, 211, 238' },
  { id: 'blue', label: 'Windows Blue', hex: '#38bdf8', rgb: '56, 189, 248' },
  { id: 'emerald', label: 'Emerald', hex: '#34d399', rgb: '52, 211, 153' },
  { id: 'amber', label: 'Amber', hex: '#f59e0b', rgb: '245, 158, 11' },
  { id: 'violet', label: 'Violet', hex: '#a78bfa', rgb: '167, 139, 250' },
  { id: 'rose', label: 'Rose', hex: '#fb7185', rgb: '251, 113, 133' },
];

export const DEFAULT_DESIGN: DesignConfig = {
  schema_version: 2,
  theme: 'argus_graphite',
  accent: '#22d3ee',
  use_system_accent: false,
  hide_gear_buttons: false,
  grid: { mode: 'rows_only', opacity_pct: 6 },
  capsules: { enabled: true, style: 'outline', width_px: 220, height_px: 30 },
  sizes: {
    font_px: 13,
    table_row_px: 38,
    settings_row_px: 46,
    poster_px: 28,
    radius_px: 6,
    left_nav_px: 216,
    inspector_px: 300,
    search_px: 420,
    header_r1_px: 36,
    header_r2_px: 32,
    header_sb_px: 30,
    bottom_sb_px: 28,
    settings_col2_px: 170,
    settings_col3_px: 230,
  },
  decorators: {
    mica_glow_pct: 35,
    heatmaps: true,
    progress_underline: true,
    row_style: 'flat',
    selection_style: 'left_bar',
    badge_style: 'outline',
    ambient_poster_tint: false,
    active_row_pulse: false,
    cell_sparklines: false,
    motion_level: 'subtle',
    panel_depth_contrast: false,
    accent_thead_tint: false,
    expanded_card_accent: false,
    soft_metric_pills: false,
  },
  icon_system: {
    enabled: true,
    grid_size: 18,
    seam_opacity_pct: 35,
    splash: { style: 'nobg_white_x', mode: 'tetris', glow_on_complete: true },
    header: { style: 'classic_blue', idle_mode: 'static', hover_click_mode: 'live', active_task_live: true },
    os_icon: { taskbar_style: 'classic_blue', tray_style: 'classic_blue', sync_with_header: false },
  },
};

export const DEFAULT_LAYOUT: LayoutConfig = {
  schema_version: 2,
  active_device_profile: 'desktop',
  sync_search_position: true,
  nav_position: 'left',
  header_rows: 1,
  width_mode: 'auto',
  date_format: 'dd.mm.yy',
  hover_freeze: true,
  left_blocks: { nav: true, audio: true, quick_panel: true },
  show_slot_restore_bar: true,
  active_workspace_preset_id: 'lite',
  zones: {
    left_nav: { visible: true, collapsed: false, grid: 'inherit', capsules: 'inherit', scope: 'global' },
    quick_settings: { visible: true, collapsed: false, grid: 'inherit', capsules: 'inherit', scope: 'global' },
    header: { visible: true, grid: 'inherit', capsules: 'inherit', scope: 'global' },
    header_status: { visible: true, grid: 'inherit', capsules: 'inherit', scope: 'global' },
    table: { visible: true, grid: 'inherit', capsules: 'inherit', scope: 'global' },
    inspector: { visible: true, grid: 'inherit', capsules: 'inherit', scope: 'global' },
    bottom_status: { visible: true, grid: 'inherit', capsules: 'inherit', scope: 'global' },
  },
  tab_overrides: {},
};

export const DEFAULT_SETTINGS: AppSettingsSplit = {
  schema_version: 2,
  portable: {
    language: 'ru',
    minimize_to_tray: true,
    webview_sleep_on_minimize: true,
    autostart: 'off',
    player_mode: 'embedded_mpv',
    mpv_render: 'gpu',
    replay_gain: 'track',
    eco_mode: false,
    sleep_timer_min: 0,
    tracker_timeout_sec: 15,
    proxy_mode: 'auto',
    webdav_enabled: true,
    p2p_enabled: false,
  },
  device_local: {
    external_player_path: '',
    downloads_dir: 'UserData/Downloads',
    music_cache_dir: 'UserData/Cache/Music',
    torrserver_url: 'http://127.0.0.1:8090',
    userdata_path: 'UserData/',
  },
};

export const NAV_ITEMS: { id: TabId; label: string; subLabel?: string; icon: string; badge?: string }[] = [
  { id: 'releases', label: 'Фильмы', icon: 'bolt', badge: '6' },
  { id: 'offline_downloads', label: 'Оффлайн загрузки', icon: 'download', badge: '3' },
  { id: 'my_wave', label: 'Музыка', icon: 'music' },
  { id: 'hum', label: 'Музыка', subLabel: 'hum', icon: 'radio' },
  { id: 'libreget', label: 'Видеоклипы', icon: 'libreget' },
  { id: 'community', label: 'Сообщество (iroh P2P)', icon: 'users' },
  { id: 'history', label: 'История', icon: 'clock' },
  { id: 'trash', label: 'Корзина', icon: 'trash' },
  { id: 'settings', label: 'Настройки', icon: 'settings' },
];

export const NAV_GROUP_OF: Record<string, string> = {
  search_and_top: 'search',
  releases: 'core',
  offline_downloads: 'core',
  my_wave: 'core',
  hum: 'hum',
  libreget: 'libreget',
  community: 'community',
  history: 'util',
  trash: 'util',
  settings: 'util',
};

function buildMainPresetTableStore() {
  return createDefaultPerTabStore();
}

function enableSeasonEpisodesAfterTitle(
  cfg: ReturnType<typeof createDefaultPerTabStore>['shared']
) {
  const cols = [...cfg.columns];
  const epIdx = cols.findIndex((c) => c.id === 'season_episodes');
  if (epIdx < 0) return cfg;
  const [epCol] = cols.splice(epIdx, 1);
  const patched = { ...epCol, visible: true, widthPx: 68, pin: 'none' as const };
  const titleIdx = cols.findIndex((c) => c.id === 'title');
  const insertAt = titleIdx >= 0 ? titleIdx + 1 : 0;
  cols.splice(insertAt, 0, patched);
  return { ...cfg, columns: cols };
}

function buildBuiltinLitePreset(): WorkspacePreset {
  let parsed: Partial<WorkspacePreset> = { id: 'lite', label: 'Лайт' };
  try {
    const raw = JSON.parse(LITE_PRESET_RAW_JSON);
    if (raw && typeof raw === 'object') parsed = raw as WorkspacePreset;
  } catch {
    // Fallback to minimal valid lite preset if snapshot JSON is ever corrupted.
  }
  const rawStore = parsed.table_store
    ? normalizePerTabTableStore(parsed.table_store, true)
    : createDefaultPerTabStore();
  const nextPerTab = { ...rawStore.perTab };
  for (const tabKey of ['releases', 'history', 'favorites'] as const) {
    if (nextPerTab[tabKey]) {
      nextPerTab[tabKey] = enableSeasonEpisodesAfterTitle(nextPerTab[tabKey]);
    }
  }
  const hiddenInLite = new Set<TabId>(['my_wave', 'community']);
  const baseNav =
    parsed.nav_order && parsed.nav_order.length > 0
      ? parsed.nav_order
      : NAV_ITEMS.map((item) => ({ id: item.id, visible: true }));
  const nextNavOrder: NavModuleItemConfig[] = baseNav.map((entry) =>
    hiddenInLite.has(entry.id)
      ? { ...entry, visible: false }
      : entry.id === 'hum'
        ? { ...entry, visible: true }
        : entry
  );
  return {
    ...parsed,
    id: 'lite',
    label: 'Лайт',
    zones: {
      left_nav: parsed.zones?.left_nav ?? true,
      quick_settings: parsed.zones?.quick_settings ?? true,
      header: parsed.zones?.header ?? true,
      header_status: parsed.zones?.header_status ?? true,
      table: parsed.zones?.table ?? true,
      inspector: parsed.zones?.inspector ?? true,
      bottom_status: parsed.zones?.bottom_status ?? true,
    },
    left_blocks: {
      nav: parsed.left_blocks?.nav ?? true,
      audio: parsed.left_blocks?.audio ?? false,
      quick_panel: parsed.left_blocks?.quick_panel ?? false,
    },
    nav_order: nextNavOrder,
    zone_styles: parsed.zone_styles ?? { ...DEFAULT_ZONE_STYLES },
    bottom_status_widgets:
      parsed.bottom_status_widgets && parsed.bottom_status_widgets.length > 0
        ? parsed.bottom_status_widgets
        : ['online', 'awg', 'tor', 'webdav', 'lampa_tv', 'activity', 'cpu_ram', 'profile', 'version'],
    table_store: {
      ...rawStore,
      shared: enableSeasonEpisodesAfterTitle(rawStore.shared),
      perTab: nextPerTab,
    },
    header_config: parsed.header_config
      ? normalizeHeaderConfig(parsed.header_config)
      : buildHeaderPreset('compact'),
    top_status_config: parsed.top_status_config
      ? (() => {
          const cfg = normalizeTopStatusConfig(parsed.top_status_config);
          if (!cfg.perSection.releases.includes('lampa_tv')) {
            cfg.perSection = {
              ...cfg.perSection,
              releases: [...cfg.perSection.releases, 'lampa_tv'],
            };
          }
          return cfg;
        })()
      : buildDefaultTopStatusConfig(),
  };
}

const DEFAULT_ZONE_STYLES: NonNullable<WorkspacePreset['zone_styles']> = {
  left_nav: { grid: 'inherit', capsules: 'inherit' },
  quick_settings: { grid: 'inherit', capsules: 'inherit' },
  header: { grid: 'inherit', capsules: 'inherit' },
  header_status: { grid: 'inherit', capsules: 'inherit' },
  table: { grid: 'inherit', capsules: 'inherit' },
  inspector: { grid: 'inherit', capsules: 'inherit' },
  bottom_status: { grid: 'inherit', capsules: 'inherit' },
};

const BASE_DESIGN_SNAPSHOT: NonNullable<WorkspacePreset['design_snapshot']> = {
  hide_gear_buttons: DEFAULT_DESIGN.hide_gear_buttons,
  grid: { ...DEFAULT_DESIGN.grid },
  capsules: { ...DEFAULT_DESIGN.capsules },
  sizes: { ...DEFAULT_DESIGN.sizes },
  decorators: { ...DEFAULT_DESIGN.decorators },
};

export const DEFAULT_WORKSPACE_PRESETS: WorkspacePreset[] = [
  {
    id: 'main',
    label: 'Основной',
    header_rows: 1,
    nav_collapsed: false,
    nav_position: 'left',
    panels_swapped: false,
    left_blocks: { nav: true, audio: true, quick_panel: true },
    telemetry_bar_position: 'above_table',
    telemetry_bar_widgets: ['spark', 'dl', 'ul', 'cache', 'ping'],
    bottom_status_widgets: [
      'online',
      'awg',
      'vpn_speed',
      'tor',
      'webdav',
      'lampa_tv',
      'activity',
      'cpu_ram',
      'profile',
      'version',
    ],
    show_slot_restore_bar: true,
    zones: {
      left_nav: true,
      quick_settings: true,
      header: true,
      header_status: true,
      table: true,
      inspector: true,
      bottom_status: true,
    },
    zone_styles: { ...DEFAULT_ZONE_STYLES },
    tab_center_slots: {},
    tab_zone_overrides: {},
    tab_row_view_modes: {
      releases: 'compact',
      offline_downloads: 'compact',
      hum: 'compact',
      libreget: 'compact',
      my_wave: 'compact',
    },
    table_store: buildMainPresetTableStore(),
    header_config: buildHeaderPreset('compact'),
    top_status_config: buildDefaultTopStatusConfig(),
    design_snapshot: BASE_DESIGN_SNAPSHOT,
  },
  buildBuiltinLitePreset(),
];

export function resolveOrderedNavItems(navOrder?: NavModuleItemConfig[]) {
  if (!navOrder || navOrder.length === 0) {
    return NAV_ITEMS;
  }
  const byId = new Map(NAV_ITEMS.map((item) => [item.id, item]));
  const seen = new Set<TabId>();
  const out: typeof NAV_ITEMS = [];
  for (const cfg of navOrder) {
    const item = byId.get(cfg.id);
    if (!item || seen.has(cfg.id)) continue;
    seen.add(cfg.id);
    if (cfg.visible || cfg.id === 'settings') out.push(item);
  }
  for (const item of NAV_ITEMS) {
    if (!seen.has(item.id)) out.push(item);
  }
  return out;
}

export const SETTINGS_TABS: { id: SettingsTabId; label: string; icon: string }[] = [
  { id: 'appearance', label: 'Язык и вид', icon: 'globe' },
  { id: 'layout', label: 'Раскладка', icon: 'layout' },
  { id: 'tables_panels', label: 'Таблицы и панели', icon: 'table' },
  { id: 'playlists', label: 'Плейлисты', icon: 'layers' },
  { id: 'system', label: 'Система', icon: 'monitor' },
  { id: 'animations', label: 'Анимации', icon: 'sparkles' },
  { id: 'matrix', label: 'Движок MatriX', icon: 'bolt' },
  { id: 'search_cfg', label: 'Поиск и трекер', icon: 'search' },
  { id: 'metadata', label: 'Метаданные', icon: 'database' },
  { id: 'downloads', label: 'Загрузки и Lampa', icon: 'download' },
  { id: 'vpn', label: 'VPN / Tor', icon: 'shield' },
  { id: 'webdav', label: 'WebDAV', icon: 'hard-drive' },
  { id: 'storage', label: 'Хранилище', icon: 'folder' },
  { id: 'music', label: 'Музыка', icon: 'music' },
  { id: 'p2p', label: 'Сообщество P2P', icon: 'users' },
  { id: 'notifications', label: 'Уведомления', icon: 'bell' },
  { id: 'diagnostics', label: 'Диагностика', icon: 'activity' },
  { id: 'about', label: 'О программе', icon: 'info' },
];

export const DEVICE_PROFILES: { id: DeviceProfileId; label: string }[] = [
  { id: 'desktop', label: 'ПК' },
  { id: 'tablet', label: 'Планш.' },
  { id: 'android', label: 'Android' },
  { id: 'tv', label: 'ТВ' },
];

export const ZONE_LABELS: Record<keyof LayoutConfig['zones'], string> = {
  left_nav: 'Зона 1 · Левое меню',
  quick_settings: 'Зона 2 · Быстрые службы',
  header: 'Зона 3 · Единая шапка',
  header_status: 'Зона 4 · Статус-бар шапки',
  table: 'Зона 5 · Таблица списков',
  inspector: 'Зона 6 · Правый инспектор',
  bottom_status: 'Зона 7 · Нижний статус-бар',
};

export const DEMO_SERVICES: ServiceItem[] = [
  { id: 'browser', label: 'Браузер (AWG/Tor)', value: 'Авто', status: 'accent', group: 'browser' },
  { id: 'rqbit', label: 'rqbit · Раздач', value: '6', status: 'ok', action: 'refresh_rqbit' },
  { id: 'lampa', label: 'Lampa LAN', value: '192.168.1.24:8091', status: 'ok', copy_value: 'http://192.168.1.24:8091' },
  { id: 'matrix', label: 'MatriX LAN', value: '192.168.1.24:8090', status: 'ok', copy_value: 'http://192.168.1.24:8090' },
  { id: 'matrix_web', label: 'MatriX.xxx', value: 'Открыть', status: 'muted', action: 'open_matrix' },
  { id: 'awg', label: 'AmneziaWG', value: 'Авто', status: 'accent', action: 'toggle_awg' },
  { id: 'webdav', label: 'WebDAV', value: 'rev. 0', status: 'ok', action: 'sync_webdav' },
];

export const DEMO_MEDIA_ROWS: MediaRow[] = [
  {
    id: 'm1', title: 'Интерстеллар', year: 2014, type: 'Фильм',
    raw_name: 'Interstellar.2014.UHD.BluRay.2160p.DV.HDR10.IMAX.mkv',
    studio: 'IMAX WEB-DL', tracker: 'RuTor', playlist: 'Мой',
    quality: '2160p', hdr: 'DV P8', kp: 8.6, imdb: 8.7,
    seeds: 412, leechers: 38, peers: 450, size_gb: 24.6, downloaded_gb: 24.6,
    speed_dl_mb: 0, speed_ul_mb: 1.8, progress: 100, ratio: 1.42, eta: '—',
    status: 'В библиотеке', date_ts: 1734900000, in_lib: true, watched: true,
    resume: '01:14:22', opens: 7, poster_tint: '30, 58, 138', poster_code: 'IS',
    infohash: '9e2b81f4a3c7d0185f2b', note: 'IMAX сцены без полос, русская дорожка 5.1.',
    files: ['Interstellar.2014.2160p.mkv (24.6 GB)', 'Extras.IMAX.mkv (1.2 GB)'],
    description: 'Экспедиция сквозь червоточину в поисках нового дома для человечества.',
  },
  {
    id: 'm2', title: 'Дюна: Часть вторая', year: 2024, type: 'Фильм',
    raw_name: 'Dune.Part.Two.2024.2160p.HDR10+.HEVC.New-Team.mkv',
    studio: 'New-Team', tracker: 'RuTracker', playlist: 'Общее',
    quality: '2160p', hdr: 'HDR10+', kp: 8.4, imdb: 8.5,
    seeds: 289, leechers: 51, peers: 340, size_gb: 18.4, downloaded_gb: 11.2,
    speed_dl_mb: 14.6, speed_ul_mb: 2.1, progress: 61, ratio: 0.37, eta: '08:22',
    status: 'Загрузка', date_ts: 1734945000, in_lib: true, watched: false,
    resume: '00:42:10', opens: 3, poster_tint: '146, 64, 14', poster_code: 'D2',
    infohash: '4c10ad97f02e881b6c30', note: 'Смотреть на OLED в HDR10+.',
    files: ['Dune.Part.Two.2024.2160p.mkv (18.4 GB)'],
    description: 'Пол Атрейдес объединяется с фременами и Чани на Арракисе.',
  },
  {
    id: 'm3', title: 'Бегущий по лезвию 2049', year: 2017, type: 'Фильм',
    raw_name: 'Blade.Runner.2049.1080p.BluRay.x264.HDRezka.mkv',
    studio: 'HDRezka', tracker: 'JacRed', playlist: 'Мой',
    quality: '1080p', hdr: 'SDR', kp: 7.8, imdb: 8.0,
    seeds: 154, leechers: 19, peers: 173, size_gb: 9.8, downloaded_gb: 9.8,
    speed_dl_mb: 0, speed_ul_mb: 0.9, progress: 100, ratio: 2.08, eta: '—',
    status: 'Раздаётся', date_ts: 1734812000, in_lib: true, watched: false,
    resume: '—', opens: 4, poster_tint: '15, 118, 110', poster_code: 'BR',
    infohash: '71ef523ab041d99e210a', note: 'Оптимально для планшета и LAN.',
    files: ['Blade.Runner.2049.1080p.mkv (9.8 GB)'],
    description: 'Офицер полиции раскрывает давно скрытую тайну, способную погрузить общество в хаос.',
  },
  {
    id: 'm4', title: 'Разделение', year: 2025, type: 'Сериал',
    raw_name: 'Severance.S02.1080p.ATVP.WEB-DL.ExKinoRay.mkv',
    studio: 'ExKinoRay', tracker: 'RuTor', playlist: 'Сериалы',
    quality: '1080p', hdr: 'HDR10', kp: 8.3, imdb: 8.7,
    seeds: 620, leechers: 84, peers: 704, size_gb: 14.2, downloaded_gb: 5.4,
    speed_dl_mb: 9.2, speed_ul_mb: 0.6, progress: 38, ratio: 0.14, eta: '16:10',
    status: 'Загрузка', date_ts: 1734955000, in_lib: true, watched: false,
    resume: 'S02E03', opens: 11, poster_tint: '17, 94, 89', poster_code: 'SV',
    infohash: 'a80c319de45617fb92d1', note: 'Выходит по пятницам.',
    files: ['S02E01.mkv (2.8 GB)', 'S02E02.mkv (2.9 GB)', 'S02E03.mkv (2.7 GB)'],
    description: 'Сотрудники Lumon Industries проходят процедуру разделения рабочих и личных воспоминаний.',
  },
  {
    id: 'm5', title: 'Оппенгеймер', year: 2023, type: 'Фильм',
    raw_name: 'Oppenheimer.2023.720p.WEB-DL.WinMedia.mkv',
    studio: 'WinMedia', tracker: 'RuTracker', playlist: 'Общее',
    quality: '720p', hdr: 'SDR', kp: 8.2, imdb: 8.3,
    seeds: 74, leechers: 8, peers: 82, size_gb: 4.1, downloaded_gb: 0,
    speed_dl_mb: 0, speed_ul_mb: 0, progress: 0, ratio: 0, eta: '—',
    status: 'Онлайн', date_ts: 1734720000, in_lib: false, watched: false,
    resume: '—', opens: 1, poster_tint: '124, 45, 18', poster_code: 'OP',
    infohash: 'b504de901a7c4321e880', note: '',
    files: ['Oppenheimer.2023.720p.mkv (4.1 GB)'],
    description: 'История физика Роберта Оппенгеймера и создания Манхэттенского проекта.',
  },
  {
    id: 'm6', title: 'Тёмный рыцарь', year: 2008, type: 'Фильм',
    raw_name: 'The.Dark.Knight.2008.2160p.BluRay.HEVC.mkv',
    studio: 'BluRay Remux', tracker: 'RuTor', playlist: 'Мой',
    quality: '2160p', hdr: 'HDR10', kp: 8.5, imdb: 9.0,
    seeds: 318, leechers: 27, peers: 345, size_gb: 16.9, downloaded_gb: 16.9,
    speed_dl_mb: 0, speed_ul_mb: 1.4, progress: 100, ratio: 3.15, eta: '—',
    status: 'Офлайн', date_ts: 1734610000, in_lib: true, watched: true,
    resume: '02:32:00', opens: 9, poster_tint: '30, 41, 59', poster_code: 'DK',
    infohash: 'f29e041bc5a788234d92', note: 'Классика, сохранён локально.',
    files: ['The.Dark.Knight.2008.2160p.mkv (16.9 GB)'],
    description: 'Бэтмен сталкивается с Джокером, стремящимся погрузить Готэм в анархию.',
  },
];

export const DEMO_MUSIC_ROWS: MediaRow[] = [
  {
    id: 't1', title: 'Time (Inception OST)', year: 2010, type: 'Трек',
    raw_name: 'Hans Zimmer - Time.flac', studio: 'FLAC 24-bit', tracker: 'Локально',
    playlist: 'Саундтреки', quality: 'FLAC', hdr: '—', kp: null, imdb: null,
    seeds: 0, leechers: 0, peers: 0, size_gb: 0.048, downloaded_gb: 0.048,
    speed_dl_mb: 0, speed_ul_mb: 0, progress: 100, ratio: 0, eta: '—',
    status: 'Офлайн автономно', date_ts: 1734950000, in_lib: true, watched: true,
    resume: '01:12', opens: 42, artist: 'Hans Zimmer', album: 'Inception',
    format: 'FLAC', bitrate: 1411, duration: '04:35', source: 'Локально',
    rgain: '-7.2 dB', liked: true, offline_state: 'offline', has_p2p: false,
    poster_tint: '29, 78, 216', poster_code: 'HZ', infohash: 'local-flac-001',
    note: 'Чистый студийный мастер.', files: ['Hans Zimmer - Time.flac (48 MB)'],
    description: 'Главная тема фильма «Начало».',
  },
  {
    id: 't2', title: 'Nightcall', year: 2010, type: 'Трек',
    raw_name: 'Kavinsky - Nightcall (OutRun).flac', studio: 'FLAC 16-bit', tracker: 'WebDAV',
    playlist: 'Моя волна', quality: 'FLAC', hdr: '—', kp: null, imdb: null,
    seeds: 18, leechers: 3, peers: 21, size_gb: 0.031, downloaded_gb: 0.031,
    speed_dl_mb: 0, speed_ul_mb: 0.2, progress: 100, ratio: 0.85, eta: '—',
    status: 'В кэше', date_ts: 1734920000, in_lib: true, watched: false,
    resume: '—', opens: 19, artist: 'Kavinsky', album: 'OutRun',
    format: 'FLAC', bitrate: 980, duration: '04:18', source: 'YouTube Music',
    rgain: '-8.4 dB', liked: true, offline_state: 'cached', has_p2p: true,
    poster_tint: '157, 23, 77', poster_code: 'KV', infohash: 'p2p-kavinsky-002',
    note: '', files: ['Kavinsky - Nightcall.flac (31 MB)'],
    description: 'Синтвейв-хит с мягкой нормализацией ReplayGain.',
  },
  {
    id: 't3', title: 'Resonance (Slow Version)', year: 2014, type: 'Трек',
    raw_name: 'HOME - Resonance (Slow).mp3', studio: 'MP3 320', tracker: 'YouTube',
    playlist: 'Моя волна', quality: 'MP3', hdr: '—', kp: null, imdb: null,
    seeds: 0, leechers: 0, peers: 0, size_gb: 0.008, downloaded_gb: 0,
    speed_dl_mb: 0, speed_ul_mb: 0, progress: 0, ratio: 0, eta: '—',
    status: 'Онлайн', date_ts: 1734880000, in_lib: false, watched: false,
    resume: '—', opens: 14, artist: 'HOME', album: 'Odyssey',
    format: 'MP3', bitrate: 320, duration: '03:32', source: 'YouTube',
    rgain: '-5.9 dB', liked: false, offline_state: 'online', has_p2p: false,
    poster_tint: '88, 28, 135', poster_code: 'HM', infohash: 'yt-home-003',
    note: '', files: ['HOME - Resonance.mp3 (8 MB)'],
    description: 'Подборка «Моей волны» по вечернему настроению.',
  },
  {
    id: 't4', title: 'Veridis Quo', year: 2001, type: 'Трек',
    raw_name: 'Daft Punk - Veridis Quo.mp3', studio: 'MP3 128', tracker: 'SoundCloud',
    playlist: 'Ночной драйв', quality: 'MP3', hdr: '—', kp: null, imdb: null,
    seeds: 0, leechers: 0, peers: 0, size_gb: 0.005, downloaded_gb: 0.005,
    speed_dl_mb: 0, speed_ul_mb: 0, progress: 100, ratio: 0, eta: '—',
    status: 'Офлайн автономно', date_ts: 1734850000, in_lib: true, watched: true,
    resume: '—', opens: 27, artist: 'Daft Punk', album: 'Discovery',
    format: 'MP3', bitrate: 128, duration: '05:45', source: 'SoundCloud',
    rgain: '-4.1 dB', liked: true, offline_state: 'offline', has_p2p: false,
    poster_tint: '14, 116, 144', poster_code: 'DP', infohash: 'local-dp-004',
    note: 'Заменить на FLAC при поиске.', files: ['Daft Punk - Veridis Quo.mp3 (5 MB)'],
    description: 'Электронная классика из альбома Discovery.',
  },
];

export function isMusicTab(tab: TabId): boolean {
  return (
    tab === 'music' ||
    tab === 'my_music' ||
    tab === 'my_tracks' ||
    tab === 'queue' ||
    tab === 'music_playlists' ||
    tab === 'my_wave' ||
    tab === 'my_wave_sub' ||
    tab === 'my_wave_all_playlists'
  );
}
