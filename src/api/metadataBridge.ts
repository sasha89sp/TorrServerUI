import {
  DEFAULT_METADATA_SETTINGS,
  type MetadataCacheStats,
  type MetadataKeysStatus,
  type MetadataProbeResult,
  type MetadataSettingsConfig,
  type ResolvedMetadata,
} from '../types/metadata';
import type { SqlitePlaylistMetaEntry } from '../utils/sqliteMediaRows';
import { pushMockActivity } from './mockBackend';
import { invokeTauri, isTauriRuntime } from './tauriBridge';

const META_SETTINGS_KEY = 'asrx.metadata_settings.v1';
const META_KEYS_FLAG_KEY = 'asrx.metadata_keys_status.v1';
const META_CACHE_MOCK_KEY = 'asrx.metadata_cache_mock.v1';
const inflightMetaRequests = new Map<string, Promise<ResolvedMetadata | null>>();

function readMockSettings(): MetadataSettingsConfig {
  try {
    const raw = localStorage.getItem(META_SETTINGS_KEY);
    if (raw) {
      return { ...DEFAULT_METADATA_SETTINGS, ...(JSON.parse(raw) as Partial<MetadataSettingsConfig>) };
    }
  } catch {
    // ignore corrupt preview storage
  }
  return { ...DEFAULT_METADATA_SETTINGS };
}

function readMockKeysStatus(): MetadataKeysStatus {
  try {
    const raw = localStorage.getItem(META_KEYS_FLAG_KEY);
    if (raw) return JSON.parse(raw) as MetadataKeysStatus;
  } catch {
    // ignore corrupt preview storage
  }
  return { has_kp_key: false, has_tmdb_key: false, kp_masked: '', tmdb_masked: '' };
}

function maskKey(raw?: string): string {
  const t = (raw ?? '').trim();
  if (!t) return '';
  if (t.length <= 6) return '••••••';
  return `••••${t.slice(-4)}`;
}

function readMockCacheStats(): MetadataCacheStats {
  try {
    const cleared = localStorage.getItem(META_CACHE_MOCK_KEY) === 'empty';
    if (cleared) {
      return {
        files_count: 0,
        size_bytes: 0,
        size_text: '0 Б (0 файл.)',
        path: 'UserData/cache/posters (Preview)',
      };
    }
  } catch {
    // ignore
  }
  return {
    files_count: 142,
    size_bytes: 2_359_296,
    size_text: '2.3 МБ (142 файл.)',
    path: 'UserData/cache/posters (Preview)',
  };
}

export const metadataBridge = {
  async loadConfig(): Promise<MetadataSettingsConfig> {
    if (isTauriRuntime()) {
      try {
        const loaded = await invokeTauri<Partial<MetadataSettingsConfig>>('load_metadata_config');
        return { ...DEFAULT_METADATA_SETTINGS, ...loaded };
      } catch {
        return readMockSettings();
      }
    }
    return readMockSettings();
  },

  async saveConfig(config: MetadataSettingsConfig): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('save_metadata_config', { config });
      return;
    }
    try {
      localStorage.setItem(META_SETTINGS_KEY, JSON.stringify(config));
    } catch {
      // ignore quota errors in preview
    }
    pushMockActivity({
      trace_id: `tr-meta-${Date.now()}`,
      action_title: 'Сохранены настройки метаданных',
      module: 'Метаданные',
      status: 'ok',
      message: 'Preview: metadata_settings.json обновлён',
      source: 'localStorage',
      duration_ms: 4,
    });
  },

  async getCacheStats(): Promise<MetadataCacheStats> {
    if (isTauriRuntime()) {
      return invokeTauri<MetadataCacheStats>('get_metadata_cache_stats');
    }
    return readMockCacheStats();
  },

  async clearCache(): Promise<MetadataCacheStats> {
    if (isTauriRuntime()) {
      return invokeTauri<MetadataCacheStats>('clear_metadata_cache');
    }
    try {
      localStorage.setItem(META_CACHE_MOCK_KEY, 'empty');
    } catch {
      // ignore
    }
    pushMockActivity({
      trace_id: `tr-meta-clr-${Date.now()}`,
      action_title: 'Очистка кеша постеров',
      module: 'Метаданные',
      status: 'ok',
      message: 'Preview: кеш постеров очищен',
      source: 'Mock Cache',
      duration_ms: 8,
    });
    return readMockCacheStats();
  },

  async getKeysStatus(): Promise<MetadataKeysStatus> {
    if (isTauriRuntime()) {
      return invokeTauri<MetadataKeysStatus>('get_metadata_keys_status');
    }
    return readMockKeysStatus();
  },

  async saveKeys(kinopoiskApiKey: string, tmdbApiKey: string): Promise<MetadataKeysStatus> {
    if (isTauriRuntime()) {
      return invokeTauri<MetadataKeysStatus>('save_metadata_keys', {
        kinopoiskApiKey,
        tmdbApiKey,
      });
    }
    const prev = readMockKeysStatus();
    const kpNext = kinopoiskApiKey.trim();
    const tmdbNext = tmdbApiKey.trim();
    const status: MetadataKeysStatus = {
      has_kp_key: kpNext ? true : prev.has_kp_key,
      has_tmdb_key: tmdbNext ? true : prev.has_tmdb_key,
      kp_masked: kpNext ? maskKey(kpNext) : prev.kp_masked,
      tmdb_masked: tmdbNext ? maskKey(tmdbNext) : prev.tmdb_masked,
    };
    try {
      localStorage.setItem(META_KEYS_FLAG_KEY, JSON.stringify(status));
    } catch {
      // ignore
    }
    pushMockActivity({
      trace_id: `tr-meta-keys-${Date.now()}`,
      action_title: 'Ключи метаданных сохранены',
      module: 'Метаданные',
      status: 'ok',
      message: `Preview: КП ${status.has_kp_key ? 'задан' : 'нет'} · TMDB ${status.has_tmdb_key ? 'задан' : 'нет'}`,
      source: 'Mock SecretStore',
      duration_ms: 5,
    });
    return status;
  },

  async testLookup(query: string): Promise<MetadataProbeResult> {
    if (isTauriRuntime()) {
      return invokeTauri<MetadataProbeResult>('test_metadata_lookup', { query });
    }
    const cleaned = query.trim() || 'Дюна';
    pushMockActivity({
      trace_id: `tr-meta-probe-${Date.now()}`,
      action_title: 'Проверка каскада метаданных',
      module: 'Метаданные',
      status: 'ok',
      message: `Preview: «${cleaned}» найдено через Apple iTunes RU`,
      source: 'Mock iTunes RU',
      duration_ms: 74,
    });
    return {
      title: cleaned,
      source: 'Apple iTunes RU (preview)',
      year: 2024,
      rating: '8.3',
      description: 'В собранном Tauri v2 приложении здесь выполняется живой бесключевой запрос к Apple iTunes RU / TVMaze.',
      latency_ms: 74,
      error: null,
    };
  },

  async resolveMediaMetadata(
    title: string,
    yearHint?: number | null,
    isSeries = false,
    forceRefresh = false,
    infohash?: string | null,
    topicUrl?: string | null
  ): Promise<ResolvedMetadata | null> {
    if (!isTauriRuntime()) return null;
    const ihNorm = (infohash ?? '').toLowerCase().trim();
    const dedupKey =
      ihNorm.length === 40
        ? `ih:${ihNorm}`
        : `${title.toLowerCase().trim()}|${yearHint ?? 0}|${isSeries ? 1 : 0}|${ihNorm}|${(topicUrl ?? '').trim()}`;
    if (!forceRefresh) {
      const existing = inflightMetaRequests.get(dedupKey);
      if (existing) return existing;
    }
    const req = (async () => {
      try {
        return await invokeTauri<ResolvedMetadata | null>('resolve_media_metadata', {
          title,
          yearHint: yearHint ?? null,
          isSeries,
          forceRefresh,
          infohash: infohash ?? null,
          topicUrl: topicUrl ?? null,
        });
      } catch {
        return null;
      } finally {
        if (!forceRefresh) {
          inflightMetaRequests.delete(dedupKey);
        }
      }
    })();
    if (!forceRefresh) {
      inflightMetaRequests.set(dedupKey, req);
    }
    return req;
  },

  async pruneCacheFrames(): Promise<MetadataCacheStats> {
    if (isTauriRuntime()) {
      return invokeTauri<MetadataCacheStats>('prune_metadata_cache_frames');
    }
    return readMockCacheStats();
  },

  async getSearchMetaCache(): Promise<Record<string, SqlitePlaylistMetaEntry>> {
    if (isTauriRuntime()) {
      try {
        return await invokeTauri<Record<string, SqlitePlaylistMetaEntry>>(
          'get_search_meta_cache'
        );
      } catch {
        return {};
      }
    }
    return {};
  },

  async saveSearchMetaEntry(record: SqlitePlaylistMetaEntry): Promise<number> {
    if (isTauriRuntime()) {
      return invokeTauri<number>('save_search_meta_entry', { record }).catch(() => 0);
    }
    return 1;
  },

  async clearSearchMetaCache(): Promise<number> {
    if (isTauriRuntime()) {
      return invokeTauri<number>('clear_search_meta_cache');
    }
    return 0;
  },

  async getSearchMetaCount(): Promise<number> {
    if (isTauriRuntime()) {
      return invokeTauri<number>('get_search_meta_count').catch(() => 0);
    }
    return 0;
  },
};
