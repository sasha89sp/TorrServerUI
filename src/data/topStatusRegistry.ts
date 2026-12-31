import type {
  TabId,
  TopStatusConfig,
  TopStatusMode,
  TopStatusSection,
} from '../types/argus';
import { SUMMARY_METRICS } from './summaryRegistry';

export type { TopStatusConfig, TopStatusMode, TopStatusSection };

export interface TopStatusWidgetMeta {
  id: string;
  label: string;
  isChart: boolean;
}

export const TOP_CHART_WIDGETS: TopStatusWidgetMeta[] = [
  { id: 'speed_chart', label: 'График скорости ↓/↑', isChart: true },
  { id: 'disk_gauge', label: 'Шкала диска (свободно)', isChart: true },
  { id: 'ram_gauge', label: 'Шкала кэша RAM', isChart: true },
  { id: 'progress_bar', label: 'Шкала прогресса очереди', isChart: true },
  { id: 'format_mix', label: 'Баланс FLAC / MP3', isChart: true },
  { id: 'ratings_spark', label: 'Средние КП / IMDb (бар)', isChart: true },
];

export const TOP_STATUS_CATALOG: TopStatusWidgetMeta[] = [
  ...TOP_CHART_WIDGETS,
  { id: 'active_playlist', label: 'Активный плейлист (переключатель)', isChart: false },
  { id: 'lampa_tv', label: 'Lampa TV (статус сортировки)', isChart: false },
  ...SUMMARY_METRICS.map((m) => ({ id: m.key, label: m.label, isChart: false })),
];

export const TOP_SECTION_LABELS: Record<TopStatusSection, string> = {
  my_wave: 'Музыка',
  offline_downloads: 'Торренты',
  releases: 'Фильмы',
  search: 'Поиск',
  history: 'История',
  trash: 'Корзина',
  hum: 'Музыка (hum)',
  libreget: 'LibreGet',
  settings: 'Настройки',
};

export const DEFAULT_SECTION_WIDGETS: Record<TopStatusSection, string[]> = {
  my_wave: ['active_playlist', 'format_mix', 'records', 'total_duration', 'in_library', 'active_engine_proxy'],
  offline_downloads: ['active_playlist', 'speed_chart', 'records', 'active_tasks', 'progress_bar', 'volume', 'disk_gauge', 'eco_mode'],
  releases: ['speed_chart', 'records', 'volume', 'max_seeds', 'ram_gauge', 'errors', 'active_playlist', 'lampa_tv'],
  search: ['records', 'volume', 'max_seeds', 'ratings_spark', 'format_mix', 'in_library'],
  history: ['records', 'in_library', 'ratings_spark', 'volume', 'total_duration'],
  trash: ['records', 'volume', 'disk_gauge', 'active_engine_proxy'],
  hum: ['active_playlist', 'format_mix', 'records', 'total_duration', 'avg_bitrate_codecs', 'active_engine_proxy'],
  libreget: ['active_playlist', 'speed_chart', 'records', 'volume', 'disk_gauge', 'active_tasks', 'active_engine_proxy'],
  settings: ['active_engine_proxy', 'disk_gauge', 'ram_gauge', 'speed_chart'],
};

const STORAGE_KEY = 'asrx.top_status_config.v1';
const MIGRATE_ACTIVE_PL_KEY = 'asrx.top_status_add_active_pl_v1';

export function buildDefaultTopStatusConfig(): TopStatusConfig {
  return {
    mode: 'cards',
    showHeaderBtn: false,
    showTableBtn: false,
    perSection: {
      my_wave: [...DEFAULT_SECTION_WIDGETS.my_wave],
      offline_downloads: [...DEFAULT_SECTION_WIDGETS.offline_downloads],
      releases: [...DEFAULT_SECTION_WIDGETS.releases],
      search: [...DEFAULT_SECTION_WIDGETS.search],
      history: [...DEFAULT_SECTION_WIDGETS.history],
      trash: [...DEFAULT_SECTION_WIDGETS.trash],
      hum: [...DEFAULT_SECTION_WIDGETS.hum],
      libreget: [...DEFAULT_SECTION_WIDGETS.libreget],
      settings: [...DEFAULT_SECTION_WIDGETS.settings],
    },
  };
}

export function resolveTopStatusSection(tab: TabId): TopStatusSection | null {
  if (tab === 'offline_downloads' || tab === 'offline_downloads_search') return 'offline_downloads';
  if (tab === 'releases' || tab === 'all_playlists') return 'releases';
  if (tab === 'search' || tab === 'search_and_top' || tab === 'top') return 'search';
  if (tab === 'history' || tab === 'favorites') return 'history';
  if (tab === 'trash') return 'trash';
  if (tab === 'hum') return 'hum';
  if (tab === 'libreget') return 'libreget';
  if (tab === 'settings' || tab === 'constructor' || tab === 'community') return 'settings';
  if (
    tab === 'my_wave' ||
    tab === 'music' ||
    tab === 'my_music' ||
    tab === 'my_wave_sub' ||
    tab === 'my_wave_all_playlists' ||
    tab === 'my_tracks' ||
    tab === 'queue' ||
    tab === 'music_playlists'
  ) {
    return 'my_wave';
  }
  return null;
}

export function normalizeTopStatusConfig(raw: unknown): TopStatusConfig {
  const def = buildDefaultTopStatusConfig();
  if (!raw || typeof raw !== 'object') return def;
  const parsed = raw as Partial<TopStatusConfig>;
  const validIds = new Set(TOP_STATUS_CATALOG.map((w) => w.id));
  const cleanList = (list: unknown, fb: string[]) => {
    if (!Array.isArray(list)) return [...fb];
    const out = list.filter((x): x is string => typeof x === 'string' && validIds.has(x));
    return out.length > 0 ? out : [...fb];
  };
  return {
    mode: parsed.mode === 'slim' ? 'slim' : 'cards',
    showHeaderBtn: Boolean(parsed.showHeaderBtn),
    showTableBtn: Boolean(parsed.showTableBtn),
    perSection: {
      my_wave: cleanList(parsed.perSection?.my_wave, def.perSection.my_wave),
      offline_downloads: cleanList(parsed.perSection?.offline_downloads, def.perSection.offline_downloads),
      releases: cleanList(parsed.perSection?.releases, def.perSection.releases),
      search: cleanList(parsed.perSection?.search, def.perSection.search),
      history: cleanList(parsed.perSection?.history, def.perSection.history),
      trash: cleanList(parsed.perSection?.trash, def.perSection.trash),
      hum: cleanList(parsed.perSection?.hum, def.perSection.hum),
      libreget: cleanList(parsed.perSection?.libreget, def.perSection.libreget),
      settings: cleanList(parsed.perSection?.settings, def.perSection.settings),
    },
  };
}

export function loadTopStatusConfig(): TopStatusConfig {
  const def = buildDefaultTopStatusConfig();
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return def;
    const cfg = normalizeTopStatusConfig(JSON.parse(raw));
    if (!localStorage.getItem(MIGRATE_ACTIVE_PL_KEY)) {
      localStorage.setItem(MIGRATE_ACTIVE_PL_KEY, '1');
      const insertPl = (list: string[], beforeId?: string) => {
        if (list.includes('active_playlist')) return list;
        if (beforeId) {
          const idx = list.indexOf(beforeId);
          if (idx >= 0) {
            const next = [...list];
            next.splice(idx, 0, 'active_playlist');
            return next;
          }
        }
        return ['active_playlist', ...list];
      };
      cfg.perSection.releases = insertPl(cfg.perSection.releases, 'lampa_tv');
      cfg.perSection.offline_downloads = insertPl(cfg.perSection.offline_downloads);
      cfg.perSection.my_wave = insertPl(cfg.perSection.my_wave);
      cfg.perSection.hum = insertPl(cfg.perSection.hum);
      cfg.perSection.libreget = insertPl(cfg.perSection.libreget);
      saveTopStatusConfig(cfg);
    }
    return cfg;
  } catch {
    return def;
  }
}

export function saveTopStatusConfig(cfg: TopStatusConfig): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(cfg));
  } catch {
    // ignore quota errors
  }
}
