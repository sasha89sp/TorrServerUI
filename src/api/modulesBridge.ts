import {
  DEFAULT_DOWNLOAD_SETTINGS,
  DEFAULT_ENGINE_SETTINGS,
  DEFAULT_PLAYER_SETTINGS,
  DEFAULT_SEARCH_SETTINGS,
  type DownloadSettingsConfig,
  type EngineSettingsConfig,
  type JacRedProbeResult,
  type PlayerSettingsConfig,
  type SearchSecretsStatus,
  type SearchSettingsConfig,
} from '../types/modules234';
import { pushMockActivity } from './mockBackend';
import { invokeTauri, isTauriRuntime } from './tauriBridge';

const K = {
  search: 'asrx.search_settings.v1',
  searchSecrets: 'asrx.search_secrets_status.v1',
  engine: 'asrx.engine_settings.v1',
  player: 'asrx.player_settings.v1',
  downloads: 'asrx.downloads_settings.v1',
};

function readLocal<T extends object>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    if (raw) return { ...fallback, ...(JSON.parse(raw) as Partial<T>) };
  } catch {
    // ignore corrupt preview cache
  }
  return { ...fallback };
}

function writeLocal<T>(key: string, value: T): void {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // ignore quota errors
  }
}

function mask(raw?: string): string {
  const t = (raw ?? '').trim();
  if (!t) return '';
  return t.length <= 6 ? '••••••' : `••••${t.slice(-4)}`;
}

export const modulesBridge = {
  // --- Module 2: Search & Trackers ---
  async loadSearch(): Promise<SearchSettingsConfig> {
    if (isTauriRuntime()) {
      try {
        const raw = await invokeTauri<Partial<SearchSettingsConfig>>('load_search_config');
        return { ...DEFAULT_SEARCH_SETTINGS, ...(raw || {}) };
      } catch {
        return readLocal(K.search, DEFAULT_SEARCH_SETTINGS);
      }
    }
    return readLocal(K.search, DEFAULT_SEARCH_SETTINGS);
  },

  async saveSearch(config: SearchSettingsConfig): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('save_search_config', { config });
      return;
    }
    writeLocal(K.search, config);
    pushMockActivity({
      trace_id: `tr-srch-cfg-${Date.now()}`,
      action_title: 'Сохранены настройки поиска',
      module: 'Поиск',
      status: 'ok',
      message: `Preview: JacRed=${config.jacred_url} · RuTor=${config.enable_rutor}`,
      source: 'localStorage',
      duration_ms: 4,
    });
  },

  async getSearchSecretsStatus(): Promise<SearchSecretsStatus> {
    if (isTauriRuntime()) {
      return invokeTauri<SearchSecretsStatus>('get_search_secrets_info');
    }
    return readLocal(K.searchSecrets, {
      has_jacred_api_key: false,
      has_rutracker_cookie: false,
      jacred_masked: '',
      cookie_masked: '',
    });
  },

  async saveSearchSecrets(jacredApiKey: string, rutrackerCookie: string): Promise<SearchSecretsStatus> {
    if (isTauriRuntime()) {
      return invokeTauri<SearchSecretsStatus>('save_search_secrets_config', {
        jacredApiKey,
        rutrackerCookie,
      });
    }
    const prev = await this.getSearchSecretsStatus();
    const next: SearchSecretsStatus = {
      has_jacred_api_key: jacredApiKey.trim() ? true : prev.has_jacred_api_key,
      has_rutracker_cookie: rutrackerCookie.trim() ? true : prev.has_rutracker_cookie,
      jacred_masked: jacredApiKey.trim() ? mask(jacredApiKey) : prev.jacred_masked,
      cookie_masked: rutrackerCookie.trim() ? mask(rutrackerCookie) : prev.cookie_masked,
    };
    writeLocal(K.searchSecrets, next);
    pushMockActivity({
      trace_id: `tr-srch-sec-${Date.now()}`,
      action_title: 'Обновлены локальные ключи поиска',
      module: 'Поиск',
      status: 'ok',
      message: 'Preview: ключи сохранены локально (исключены из ZIP)',
      source: 'Mock SecretStore',
      duration_ms: 5,
    });
    return next;
  },

  async testJacRed(url: string, apiKey?: string): Promise<JacRedProbeResult> {
    if (isTauriRuntime()) {
      return invokeTauri<JacRedProbeResult>('test_jacred_mirror', { url, apiKey });
    }
    const mirror = !url.trim() || url.trim() === 'auto' ? 'https://jac.red' : url.split(',')[0].trim();
    pushMockActivity({
      trace_id: `tr-jr-${Date.now()}`,
      action_title: 'Проверка зеркала JacRed',
      module: 'Поиск',
      status: 'ok',
      message: `Preview: ${mirror} (112 мс, ответов: 48)`,
      source: 'Mock JacRed',
      duration_ms: 112,
    });
    return {
      ok: true,
      mirror,
      hits: 48,
      latency_ms: 112,
      message: `Preview: доступно ${mirror} (112 мс, ответов: 48)`,
    };
  },

  // --- Module 3: Engine MatriX & Players ---
  async loadEngine(): Promise<EngineSettingsConfig> {
    if (isTauriRuntime()) {
      try {
        const raw = await invokeTauri<Partial<EngineSettingsConfig>>('load_engine_config');
        return { ...DEFAULT_ENGINE_SETTINGS, ...(raw || {}) };
      } catch {
        return { ...DEFAULT_ENGINE_SETTINGS, ...readLocal(K.engine, DEFAULT_ENGINE_SETTINGS) };
      }
    }
    return { ...DEFAULT_ENGINE_SETTINGS, ...readLocal(K.engine, DEFAULT_ENGINE_SETTINGS) };
  },

  async saveEngine(config: EngineSettingsConfig): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('save_engine_config', { config });
      return;
    }
    writeLocal(K.engine, config);
    pushMockActivity({
      trace_id: `tr-eng-${Date.now()}`,
      action_title: 'Сохранены настройки движка',
      module: 'MatriX',
      status: 'ok',
      message: `Preview: ${config.cache_size_mb} МБ RAM · Preload ${config.preload_pct}% · соед. ${config.connections_limit}`,
      source: 'localStorage',
      duration_ms: 4,
    });
  },

  async pushEngineToMatrix(config: EngineSettingsConfig): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('push_engine_settings_to_matrix', { config });
    }
    return `Preview: применено в MatriX (${config.cache_size_mb} МБ RAM, ${config.connections_limit} соед.)`;
  },

  async dropMatrixCache(): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('drop_matrix_ram_cache');
    }
    return 'Preview: кеш RAM в MatriX сброшен';
  },

  async pullEngineFromMatrix(): Promise<EngineSettingsConfig> {
    const raw = await invokeTauri<Partial<EngineSettingsConfig>>('pull_engine_settings_from_matrix');
    return { ...DEFAULT_ENGINE_SETTINGS, ...(raw || {}) };
  },

  async checkMatrixLatestRelease(): Promise<{ tag_name: string; html_url: string; published_at: string; error: string | null }> {
    return invokeTauri('check_matrix_latest_release');
  },

  async loadPlayer(): Promise<PlayerSettingsConfig> {
    if (isTauriRuntime()) {
      try {
        const raw = await invokeTauri<Partial<PlayerSettingsConfig>>('load_player_config');
        return { ...DEFAULT_PLAYER_SETTINGS, ...(raw || {}) };
      } catch {
        return readLocal(K.player, DEFAULT_PLAYER_SETTINGS);
      }
    }
    return readLocal(K.player, DEFAULT_PLAYER_SETTINGS);
  },

  async savePlayer(config: PlayerSettingsConfig): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('save_player_config', { config });
      return;
    }
    writeLocal(K.player, config);
    pushMockActivity({
      trace_id: `tr-pl-${Date.now()}`,
      action_title: 'Сохранены настройки плеера',
      module: 'Плеер',
      status: 'ok',
      message: `Preview: ${config.use_embedded_player ? 'MPV встроенный' : 'Внешний'} · ${config.render_mode}`,
      source: 'localStorage',
      duration_ms: 4,
    });
  },

  // --- Module 4: Downloads & Lampa ---
  async loadDownloads(): Promise<DownloadSettingsConfig> {
    let raw: Record<string, unknown>;
    if (isTauriRuntime()) {
      try {
        raw = await invokeTauri<Record<string, unknown>>('load_downloads_config');
      } catch {
        raw = readLocal(K.downloads, DEFAULT_DOWNLOAD_SETTINGS) as unknown as Record<string, unknown>;
      }
    } else {
      raw = readLocal(K.downloads, DEFAULT_DOWNLOAD_SETTINGS) as unknown as Record<string, unknown>;
    }
    const rawBackend = String(raw?.backend ?? 'rqbit').toLowerCase();
    const backend: DownloadSettingsConfig['backend'] = rawBackend === 'matrix' ? 'matrix' : 'rqbit';
    return {
      ...DEFAULT_DOWNLOAD_SETTINGS,
      ...(raw as Partial<DownloadSettingsConfig>),
      backend,
      upload_limit_mbps: Number(raw?.upload_limit_mbps ?? raw?.['aria2_upload_limit_mbps'] ?? DEFAULT_DOWNLOAD_SETTINGS.upload_limit_mbps),
      parallel_downloads: Number(raw?.parallel_downloads ?? raw?.['aria2_parallel'] ?? DEFAULT_DOWNLOAD_SETTINGS.parallel_downloads),
      seeding_mode: (raw?.seeding_mode ?? raw?.['aria2_seeding_mode'] ?? DEFAULT_DOWNLOAD_SETTINGS.seeding_mode) as DownloadSettingsConfig['seeding_mode'],
      auto_pause_on_play: Boolean(raw?.auto_pause_on_play ?? raw?.['aria2_auto_pause_on_play'] ?? DEFAULT_DOWNLOAD_SETTINGS.auto_pause_on_play),
      fallback_matrix: Boolean(raw?.fallback_matrix ?? raw?.['aria2_fallback_matrix'] ?? DEFAULT_DOWNLOAD_SETTINGS.fallback_matrix),
    };
  },

  async saveDownloads(config: DownloadSettingsConfig): Promise<void> {
    const clean: DownloadSettingsConfig = {
      ...config,
      backend: (config.backend as string) === 'matrix' ? 'matrix' : 'rqbit',
    };
    if (isTauriRuntime()) {
      await invokeTauri('save_downloads_config', { config: clean });
      return;
    }
    writeLocal(K.downloads, clean);
    pushMockActivity({
      trace_id: `tr-dl-${Date.now()}`,
      action_title: 'Сохранены настройки загрузок и Lampa',
      module: 'Загрузки',
      status: 'ok',
      message: `Preview: ${clean.backend} · LAN-мост :${clean.lan_bridge_port}`,
      source: 'localStorage',
      duration_ms: 4,
    });
  },
};
