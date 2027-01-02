import type {
  ColumnRuntimeState,
  PerTabTableStore,
  PlayCellStyle,
  RowViewMode,
  TableV2Config,
} from '../types/tableV2';
import {
  clampExpandedHeaderScalePct,
  clampExpandedIconScalePct,
  clampExpandedPosterPx,
} from '../utils/mediaText';
import { MASTER_COLUMN_CATALOG } from './tableCatalog';

export const MANAGED_TABS: { id: string; label: string }[] = [
  { id: 'search_and_top', label: 'Поиск и Топ' },
  { id: 'search', label: 'Поиск (результаты)' },
  { id: 'top', label: 'Топ' },
  { id: 'releases', label: 'Раздачи' },
  { id: 'offline_downloads', label: 'Загрузки (Офлайн)' },
  { id: 'history', label: 'История' },
  { id: 'trash', label: 'Корзина' },
  { id: 'all_playlists', label: 'Плейлисты' },
  { id: 'my_wave', label: 'Моя волна' },
  { id: 'my_tracks', label: 'Мои треки' },
  { id: 'queue', label: 'Очередь' },
  { id: 'music_playlists', label: 'Плейлисты музыки' },
  { id: 'hum', label: 'Hum · Музыка' },
  { id: 'libreget', label: 'LibreGet · Загрузки' },
];

export const BUILTIN_PRESETS: { id: string; label: string }[] = [
  { id: 'basic_search_top', label: 'Базовый (Поиск)' },
  { id: 'releases', label: 'Раздачи' },
  { id: 'offline_downloads', label: 'Загрузки (Офлайн)' },
  { id: 'history_favorites', label: 'История' },
  { id: 'trash', label: 'Корзина' },
  { id: 'all_playlists', label: 'Плейлисты' },
  { id: 'music_wave_chart', label: 'Моя волна / Чарт' },
  { id: 'music_top_trackers', label: 'Топ раздач (Трекеры музыки)' },
  { id: 'my_tracks', label: 'Мои треки (Офлайн + P2P)' },
  { id: 'music_queue', label: 'Очередь' },
  { id: 'hum_tracks', label: 'Hum · Треки' },
  { id: 'libreget_media', label: 'LibreGet · Клипы и аудио' },
  { id: 'minimal', label: 'Минимализм' },
  { id: 'extended', label: 'Расширенный' },
];

export function defaultRowViewModeForTab(_tabId: string): RowViewMode {
  return 'compact';
}

export function presetIdForTab(tabId: string): string {
  switch (tabId) {
    case 'search_and_top':
    case 'search':
    case 'top':
      return 'basic_search_top';
    case 'releases':
      return 'releases';
    case 'offline_downloads':
    case 'offline_downloads_search':
      return 'offline_downloads';
    case 'history':
    case 'favorites':
      return 'history_favorites';
    case 'trash':
      return 'trash';
    case 'all_playlists':
    case 'music_playlists':
    case 'my_wave_all_playlists':
      return 'all_playlists';
    case 'music':
    case 'my_music':
    case 'my_wave':
    case 'my_wave_sub':
      return 'music_wave_chart';
    case 'my_tracks':
      return 'my_tracks';
    case 'queue':
      return 'music_queue';
    case 'hum':
      return 'hum_tracks';
    case 'libreget':
      return 'libreget_media';
    default:
      return 'basic_search_top';
  }
}

interface PresetSpec {
  cols: string[];
  sortCol: string;
  sortDesc: boolean;
  summaries: string[];
}

const PRESET_SPECS: Record<string, PresetSpec> = {
  basic_search_top: {
    cols: [
      'poster', 'title', 'release', 'seeds', 'date', 'tracker', 'library', 'watched',
      'kp', 'imdb', 'quality', 'size', 'leechers',
      'act_play', 'act_add_playlist', 'act_tv', 'act_download', 'act_favorite', 'act_versions', 'act_share', 'act_watched',
    ],
    sortCol: 'seeds',
    sortDesc: true,
    summaries: ['records', 'volume', 'max_seeds', 'in_library'],
  },
  releases: {
    cols: [
      'poster', 'title', 'release', 'seeds', 'added_at', 'tracker', 'playlist',
      'library', 'watched', 'kp', 'imdb', 'quality',
      'speed_dl', 'speed_ul', 'size', 'ram', 'progress',
      'act_play', 'act_add_playlist', 'act_tv', 'act_download', 'act_favorite', 'act_versions',
      'act_share', 'act_watched', 'act_export_m3u', 'act_refresh', 'act_delete_disk',
    ],
    sortCol: 'added_at',
    sortDesc: true,
    summaries: ['records', 'volume', 'max_seeds', 'speed_dl_ul', 'ram_cache_sum'],
  },
  offline_downloads: {
    cols: [
      'position', 'poster', 'title', 'status', 'pause_reason', 'file_state',
      'engine', 'hdr_profile', 'dl_of_size', 'progress', 'speed_dl', 'speed_ul',
      'uploaded_total', 'ratio', 'eta', 'watched',
      'act_play', 'act_pause', 'act_seed', 'act_add_playlist', 'act_tv', 'act_copy_magnet', 'act_lan',
      'act_favorite', 'act_watched', 'act_reveal', 'act_share', 'act_refresh', 'act_delete_disk',
    ],
    sortCol: 'progress',
    sortDesc: false,
    summaries: ['records', 'volume', 'watched_played', 'remaining_vs_disk', 'free_disk', 'active_tasks', 'eco_mode'],
  },
  history_favorites: {
    cols: [
      'poster', 'title', 'media_type', 'release', 'tracker', 'hdr_profile', 'quality',
      'kp', 'imdb', 'launch_count', 'watched', 'date', 'size',
      'act_play', 'act_readd', 'act_tv', 'act_favorite', 'act_open_web', 'act_remove_list',
    ],
    sortCol: 'date',
    sortDesc: true,
    summaries: ['records', 'volume', 'total_launches', 'watched_played'],
  },
  trash: {
    cols: [
      'poster', 'title', 'media_type', 'playlist', 'tracker', 'quality', 'size', 'date',
      'act_readd', 'act_delete_disk',
    ],
    sortCol: 'date',
    sortDesc: true,
    summaries: ['records', 'volume'],
  },
  music_wave_chart: {
    cols: [
      'position', 'poster', 'title', 'artist', 'album', 'duration', 'audio_source',
      'audio_codec', 'audio_bitrate', 'audio_cache',
      'act_play', 'act_like', 'act_dislike', 'act_queue_add', 'act_play_next',
      'act_add_playlist', 'act_download', 'act_lyrics',
    ],
    sortCol: 'position',
    sortDesc: false,
    summaries: ['records', 'total_duration', 'avg_bitrate_codecs'],
  },
  music_top_trackers: {
    cols: [
      'poster', 'title', 'release', 'audio_codec', 'audio_bitrate', 'seeds', 'leechers',
      'tracker', 'date', 'size',
      'act_play', 'act_download', 'act_favorite', 'act_copy_magnet', 'act_open_web',
    ],
    sortCol: 'seeds',
    sortDesc: true,
    summaries: ['records', 'volume', 'max_seeds'],
  },
  my_tracks: {
    cols: [
      'poster', 'title', 'artist', 'album', 'edition', 'audio_codec',
      'audio_bitrate', 'size', 'status', 'audio_cache', 'raw_filename',
      'act_play', 'act_seed', 'act_reveal', 'act_copy_magnet', 'act_open_web',
      'act_share', 'act_like', 'act_edit_tags', 'act_remove_list', 'act_delete_disk',
    ],
    sortCol: 'title',
    sortDesc: false,
    summaries: ['records', 'volume', 'total_duration', 'avg_bitrate_codecs', 'active_tasks'],
  },
  music_queue: {
    cols: [
      'queue_pos', 'poster', 'title', 'artist', 'album', 'duration', 'audio_source',
      'audio_codec', 'audio_bitrate', 'audio_cache',
      'act_play', 'act_move_queue', 'act_like', 'act_add_playlist', 'act_remove_list',
    ],
    sortCol: 'queue_pos',
    sortDesc: false,
    summaries: ['records', 'total_duration', 'volume'],
  },
  all_playlists: {
    cols: [
      'poster', 'title', 'media_type', 'curator', 'files_count', 'duration', 'size',
      'updated_at', 'description',
      'act_play', 'act_queue_add', 'act_download', 'act_favorite', 'act_share', 'act_delete_disk',
    ],
    sortCol: 'updated_at',
    sortDesc: true,
    summaries: ['records', 'volume', 'total_duration'],
  },
  hum_tracks: {
    cols: [
      'position', 'poster', 'title', 'artist', 'album', 'duration', 'audio_source',
      'audio_codec', 'audio_cache',
      'act_play', 'act_like', 'act_queue_add', 'act_play_next',
      'act_add_playlist', 'act_download', 'act_lyrics',
    ],
    sortCol: 'position',
    sortDesc: false,
    summaries: ['records', 'total_duration', 'avg_bitrate_codecs'],
  },
  libreget_media: {
    cols: [
      'position', 'poster', 'title', 'artist', 'duration', 'quality',
      'audio_source', 'status', 'progress', 'size', 'date',
      'act_play', 'act_download', 'act_favorite', 'act_add_playlist', 'act_queue_add', 'act_tv', 'act_reveal', 'act_delete_disk',
    ],
    sortCol: 'date',
    sortDesc: true,
    summaries: ['records', 'volume', 'total_duration', 'active_tasks'],
  },
  minimal: {
    cols: ['poster', 'title', 'quality', 'size', 'seeds', 'kp', 'act_play', 'act_download', 'act_favorite'],
    sortCol: 'seeds',
    sortDesc: true,
    summaries: ['records', 'volume'],
  },
  extended: {
    cols: [
      'position', 'poster', 'title', 'media_type', 'release', 'tracker',
      'quality', 'hdr_profile', 'kp', 'imdb', 'seeds', 'leechers', 'peers',
      'speed_dl', 'speed_ul', 'size', 'ram', 'progress', 'status', 'date',
      'act_play', 'act_pause', 'act_tv', 'act_download', 'act_favorite',
      'act_versions', 'act_watched', 'act_share', 'act_export_m3u',
      'act_copy_magnet', 'act_delete_disk',
    ],
    sortCol: 'seeds',
    sortDesc: true,
    summaries: ['records', 'volume', 'max_seeds', 'speed_dl_ul', 'errors', 'free_disk'],
  },
};

export function buildTableV2Preset(presetId: string, rowViewMode?: RowViewMode): TableV2Config {
  const spec = PRESET_SPECS[presetId] || PRESET_SPECS.extended;
  const visSet = new Set(spec.cols);
  const columns: ColumnRuntimeState[] = [];

  for (const id of spec.cols) {
    const col = MASTER_COLUMN_CATALOG.find((c) => c.id === id);
    if (!col) continue;
    columns.push({
      id: col.id,
      visible: true,
      widthPx: col.defaultWidth,
      pin: col.id === 'title' ? 'left' : col.pinDefault,
    });
  }
  for (const col of MASTER_COLUMN_CATALOG) {
    if (!visSet.has(col.id)) {
      columns.push({
        id: col.id,
        visible: false,
        widthPx: col.defaultWidth,
        pin: col.pinDefault,
      });
    }
  }

  const resolvedViewMode: RowViewMode = rowViewMode ?? 'compact';

  return {
    schemaVersion: 3,
    revision: 1,
    columns,
    sortStack: [{ colId: spec.sortCol, desc: spec.sortDesc }],
    columnFilters: {},
    groupBy: null,
    widthMode: 'full',
    rowViewMode: resolvedViewMode,
    expandedPosterPx: 145,
    expandedHeaderScalePct: 100,
    expandedShowDesc: true,
    playCellStyle: 'pill',
    dateFormat: 'dd.mm.yy',
    checkboxMode: 'hover',
    showSummary: true,
    enabledSummaries: [...spec.summaries],
    heatTints: true,
    showProgressBar: true,
    showSparklines: false,
    hoverFreeze: true,
    activePreset: presetId,
    customPresets: {},
  };
}

export function defaultTableV2ForTab(tabId: string): TableV2Config {
  return buildTableV2Preset(presetIdForTab(tabId), defaultRowViewModeForTab(tabId));
}

export function normalizeTableConfig(
  raw: Partial<TableV2Config> | null | undefined,
  fallbackTabId: string,
  migrateAutoToFull = false
): TableV2Config {
  const base = defaultTableV2ForTab(fallbackTabId);
  if (!raw || typeof raw !== 'object') return base;

  const seen = new Set<string>();
  const columns: ColumnRuntimeState[] = [];
  if (Array.isArray(raw.columns)) {
    for (const c of raw.columns) {
      if (!c || typeof c.id !== 'string' || seen.has(c.id)) continue;
      const spec = MASTER_COLUMN_CATALOG.find((s) => s.id === c.id);
      if (!spec) continue;
      seen.add(c.id);
      const rawW = Number(c.widthPx);
      const widthPx = Number.isFinite(rawW)
        ? Math.max(spec.minWidth, Math.min(640, Math.round(rawW)))
        : spec.defaultWidth;
      const pin = c.id === 'title' ? 'left' : c.pin === 'left' || c.pin === 'right' ? c.pin : 'none';
      const visible = c.id === 'title' ? true : Boolean(c.visible);
      columns.push({ id: c.id, visible, widthPx, pin });
    }
  }
  if (columns.length > 0 && !seen.has('poster')) {
    const posterSpec = MASTER_COLUMN_CATALOG.find((s) => s.id === 'poster');
    if (posterSpec) {
      const posterCol: ColumnRuntimeState = {
        id: 'poster',
        visible: true,
        widthPx: posterSpec.defaultWidth,
        pin: 'left',
      };
      const titleIdx = columns.findIndex((c) => c.id === 'title');
      if (titleIdx >= 0) {
        columns.splice(titleIdx, 0, posterCol);
      } else {
        columns.unshift(posterCol);
      }
      seen.add('poster');
    }
  }
  for (const spec of MASTER_COLUMN_CATALOG) {
    if (!seen.has(spec.id)) {
      columns.push({
        id: spec.id,
        visible: false,
        widthPx: spec.defaultWidth,
        pin: spec.pinDefault,
      });
    }
  }

  const widthMode =
    migrateAutoToFull || (raw.widthMode !== 'auto' && raw.widthMode !== 'full')
      ? 'full'
      : raw.widthMode;

  const rawRowH = Number(raw.rowHeightPx);
  const rowHeightPx =
    raw.rowHeightPx !== undefined && Number.isFinite(rawRowH) && rawRowH > 0
      ? Math.max(24, Math.min(84, Math.round(rawRowH)))
      : undefined;
  const rawScale = Number(raw.widthScalePct);
  const widthScalePct =
    raw.widthScalePct !== undefined && Number.isFinite(rawScale) && rawScale > 0
      ? Math.max(60, Math.min(180, Math.round(rawScale)))
      : undefined;

  const rowViewMode: RowViewMode =
    raw.rowViewMode === 'expanded_poster' || raw.rowViewMode === 'compact'
      ? raw.rowViewMode
      : base.rowViewMode ?? defaultRowViewModeForTab(fallbackTabId);
  const expandedPosterPx = clampExpandedPosterPx(
    raw.expandedPosterPx ?? base.expandedPosterPx
  );
  const expandedHeaderScalePct = clampExpandedHeaderScalePct(
    raw.expandedHeaderScalePct ?? base.expandedHeaderScalePct
  );
  const expandedIconScalePct = clampExpandedIconScalePct(
    raw.expandedIconScalePct ?? base.expandedIconScalePct
  );
  const expandedShowDesc =
    typeof raw.expandedShowDesc === 'boolean' ? raw.expandedShowDesc : (base.expandedShowDesc ?? true);
  const playCellStyle: PlayCellStyle =
    raw.playCellStyle === 'pill' || raw.playCellStyle === 'stacked' || raw.playCellStyle === 'icon_only'
      ? raw.playCellStyle
      : (base.playCellStyle ?? 'pill');

  return {
    ...base,
    ...raw,
    schemaVersion: 3,
    columns: columns.length ? columns : base.columns,
    sortStack: Array.isArray(raw.sortStack)
      ? raw.sortStack.filter(
          (k): k is { colId: string; desc: boolean } =>
            Boolean(k && typeof k.colId === 'string' && k.colId.trim().length > 0)
        )
      : base.sortStack,
    columnFilters:
      raw.columnFilters && typeof raw.columnFilters === 'object' ? raw.columnFilters : {},
    enabledSummaries: Array.isArray(raw.enabledSummaries)
      ? raw.enabledSummaries
      : base.enabledSummaries,
    customPresets:
      raw.customPresets && typeof raw.customPresets === 'object' ? raw.customPresets : {},
    widthMode,
    rowHeightPx,
    widthScalePct,
    rowViewMode,
    expandedPosterPx,
    expandedHeaderScalePct,
    expandedIconScalePct,
    expandedShowDesc,
    playCellStyle,
  };
}

export function normalizePerTabTableStore(
  raw: unknown,
  skipOneTimeMigrations = false
): PerTabTableStore {
  const fallback = createDefaultPerTabStore();
  if (!raw || typeof raw !== 'object') return fallback;
  const src = raw as Partial<PerTabTableStore>;
  const migrateAutoToFull = typeof src.schemaVersion !== 'number' || src.schemaVersion < 3;
  let migrateHideDupPeers = false;
  let migrateHideTableCb = false;
  let migrateMergePlayCols = false;
  if (!skipOneTimeMigrations) {
    try {
      if (
        typeof window !== 'undefined' &&
        window.localStorage.getItem('asrx.hide_dup_peers_v1') !== '1'
      ) {
        migrateHideDupPeers = true;
        window.localStorage.setItem('asrx.hide_dup_peers_v1', '1');
      }
    } catch {
      migrateHideDupPeers = false;
    }
    try {
      if (
        typeof window !== 'undefined' &&
        window.localStorage.getItem('asrx.hide_table_cb_v3') !== '1'
      ) {
        migrateHideTableCb = true;
        window.localStorage.setItem('asrx.hide_table_cb_v3', '1');
      }
    } catch {
      migrateHideTableCb = false;
    }
    try {
      if (
        typeof window !== 'undefined' &&
        window.localStorage.getItem('asrx.merge_play_resume_v1') !== '1'
      ) {
        migrateMergePlayCols = true;
        window.localStorage.setItem('asrx.merge_play_resume_v1', '1');
      }
    } catch {
      migrateMergePlayCols = false;
    }
  }
  const applyMergePlayCols = (cfg: TableV2Config) => {
    cfg.playCellStyle = cfg.playCellStyle || 'pill';
    for (const col of cfg.columns) {
      if (col.id === 'season_episodes' || col.id === 'resume_pos' || col.id === 'act_resume') {
        col.visible = false;
      } else if (col.id === 'act_play') {
        col.visible = true;
        if (col.widthPx <= 48) col.widthPx = 104;
      }
    }
  };
  const perTab: Record<string, TableV2Config> = {};
  if (src.perTab && typeof src.perTab === 'object') {
    for (const [key, cfg] of Object.entries(src.perTab)) {
      if (key.startsWith('lite::')) continue;
      const baseTab =
        key === 'releases::feed'
          ? 'releases'
          : key === 'offline_downloads::feed'
            ? 'offline_downloads'
            : key === 'music::feed'
              ? 'my_wave'
              : key.startsWith('releases::pl:')
                ? 'releases'
                : key;
      const normalized = normalizeTableConfig(cfg, baseTab, migrateAutoToFull);
      if (migrateHideDupPeers && (key === 'releases' || key.startsWith('releases::'))) {
        const hasSeeds = normalized.columns.some((c) => c.id === 'seeds' && c.visible);
        if (hasSeeds) {
          for (const col of normalized.columns) {
            if (col.id === 'peers' && col.visible) col.visible = false;
          }
        }
      }
      if (migrateHideTableCb) {
        for (const col of normalized.columns) {
          if (col.id === 'select_cb' && col.visible) {
            col.visible = false;
          }
        }
        if (normalized.checkboxMode === 'always') {
          normalized.checkboxMode = 'hover';
        }
      }
      if (migrateMergePlayCols) {
        applyMergePlayCols(normalized);
      }
      perTab[key] = normalized;
    }
  }
  const sharedNorm = normalizeTableConfig(src.shared, 'search_and_top', migrateAutoToFull);
  if (migrateHideTableCb) {
    for (const col of sharedNorm.columns) {
      if (col.id === 'select_cb' && col.visible) {
        col.visible = false;
      }
    }
    if (sharedNorm.checkboxMode === 'always') {
      sharedNorm.checkboxMode = 'hover';
    }
  }
  if (migrateMergePlayCols) {
    applyMergePlayCols(sharedNorm);
  }
  return {
    schemaVersion: 3,
    shared: sharedNorm,
    perTab: Object.keys(perTab).length ? perTab : fallback.perTab,
    activeReleasePlaylist:
      typeof src.activeReleasePlaylist === 'string' && src.activeReleasePlaylist.trim()
        ? src.activeReleasePlaylist.trim()
        : undefined,
  };
}

export function createDefaultPerTabStore(): PerTabTableStore {
  return {
    schemaVersion: 3,
    shared: buildTableV2Preset('basic_search_top'),
    perTab: {
      search_and_top: buildTableV2Preset('basic_search_top'),
      search: buildTableV2Preset('basic_search_top'),
      top: buildTableV2Preset('basic_search_top'),
      releases: buildTableV2Preset('releases'),
      offline_downloads: buildTableV2Preset('offline_downloads'),
      history: buildTableV2Preset('history_favorites'),
      favorites: buildTableV2Preset('history_favorites'),
      trash: buildTableV2Preset('trash'),
      all_playlists: buildTableV2Preset('all_playlists'),
      my_wave: buildTableV2Preset('music_wave_chart'),
      my_tracks: buildTableV2Preset('my_tracks'),
      queue: buildTableV2Preset('music_queue'),
      music_playlists: buildTableV2Preset('all_playlists'),
      hum: buildTableV2Preset('hum_tracks'),
      libreget: buildTableV2Preset('libreget_media'),
    },
  };
}

export function headerContextRu(
  tabId: string,
  count: number,
  searchFeedMode?: 'top24' | 'query',
  searchQuery?: string
): string {
  const q = searchQuery?.trim() || '';
  switch (tabId) {
    case 'search_and_top':
      if (searchFeedMode === 'query' && q) {
        const shortQ = q.length > 26 ? `${q.slice(0, 26)}…` : q;
        return `Поиск: «${shortQ}» · ${count}`;
      }
      return `RuTor: ${count} · Топ 24ч`;
    case 'top':
      return `RuTor: ${count} · Топ 24ч`;
    case 'search':
      return q ? `Поиск: «${q.length > 26 ? `${q.slice(0, 26)}…` : q}» · ${count}` : `Поиск: ${count} раздач(и)`;
    case 'releases':
      return `Раздачи: ${count}`;
    case 'offline_downloads':
    case 'offline_downloads_search':
      return `Офлайн-загрузки: ${count}`;
    case 'history':
      return `История: ${count}`;
    case 'favorites':
      return `Избранное ★: ${count}`;
    case 'trash':
      return `Корзина: ${count}`;
    case 'all_playlists':
    case 'music_playlists':
      return `Плейлисты: ${count}`;
    case 'my_wave':
    case 'music':
    case 'my_music':
      return `Моя волна: ${count} трек(ов)`;
    case 'my_tracks':
      return `Мои треки: ${count}`;
    case 'queue':
      return `Очередь: ${count} трек(ов)`;
    case 'hum':
      return `Hum: ${count} трек(ов)`;
    case 'libreget':
      return `LibreGet: ${count}`;
    default:
      return `Записей: ${count}`;
  }
}

/**
 * Progressive Auto width mode (matching crates/core/src/table_v2_config.rs):
 * hides columns one-by-one right-to-left within priority tiers 4 -> 3 -> 2
 * while always preserving `title`, `select_cb`, and core actions.
 */
export function computeAutoVisibleColumns(
  cfg: TableV2Config,
  containerWidthPx: number
): ColumnRuntimeState[] {
  const active = cfg.columns.filter((c) => c.visible);
  if (cfg.widthMode === 'full' || containerWidthPx <= 0) {
    return active;
  }
  const reserveGear = 52;
  const budget = Math.max(240, containerWidthPx - reserveGear);
  let total = active.reduce((sum, c) => sum + c.widthPx, 0);
  if (total <= budget) return active;

  const hiddenIds = new Set<string>();
  for (const prio of [4, 3, 2] as const) {
    if (total <= budget) break;
    for (let i = active.length - 1; i >= 0; i--) {
      if (total <= budget) break;
      const colState = active[i];
      const spec = MASTER_COLUMN_CATALOG.find((s) => s.id === colState.id);
      if (!spec || spec.priority !== prio) continue;
      if (spec.id === 'title' || spec.id === 'poster' || spec.id === 'select_cb' || spec.id === 'act_play') continue;
      hiddenIds.add(colState.id);
      total -= colState.widthPx;
    }
  }
  let result = active.filter((c) => !hiddenIds.has(c.id));

  // On narrow mobile screens (< 600px), keep core columns fitting inside viewport without clipping
  if (containerWidthPx < 600) {
    let otherWidth = result.reduce((sum, c) => (c.id === 'title' ? sum : sum + c.widthPx), 0);
    // Drop non-essential prio-1 columns (except title, poster, select_cb, act_play, status) if still overflowing
    if (otherWidth + 160 > budget) {
      result = result.filter(
        (c) => c.id === 'title' || c.id === 'poster' || c.id === 'select_cb' || c.id === 'status' || c.id === 'act_play'
      );
      otherWidth = result.reduce((sum, c) => (c.id === 'title' ? sum : sum + c.widthPx), 0);
    }
    const maxTitleW = Math.max(145, budget - otherWidth);
    result = result.map((c) => (c.id === 'title' ? { ...c, widthPx: Math.min(c.widthPx, maxTitleW) } : c));
    // If still slightly wider than budget, slim down status/action widths gently
    const finalTotal = result.reduce((sum, c) => sum + c.widthPx, 0);
    const playStyle = cfg.playCellStyle ?? 'pill';
    const mobilePlayW = playStyle === 'pill' ? 76 : playStyle === 'stacked' ? 60 : 32;
    if (finalTotal > budget) {
      result = result.map((c) =>
        c.id === 'status' ? { ...c, widthPx: Math.max(76, Math.min(c.widthPx, 86)) }
          : c.id === 'select_cb' ? { ...c, widthPx: 30 }
            : c.id === 'act_play' ? { ...c, widthPx: Math.min(c.widthPx, mobilePlayW) }
              : c
      );
      const adjOther = result.reduce((sum, c) => (c.id === 'title' ? sum : sum + c.widthPx), 0);
      const adjTitleW = Math.max(120, budget - adjOther);
      result = result.map((c) => (c.id === 'title' ? { ...c, widthPx: Math.min(c.widthPx, adjTitleW) } : c));
    }
  }
  return result;
}
