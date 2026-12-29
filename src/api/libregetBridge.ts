import { invokeTauri, isTauriRuntime, listenTauriEvent } from './tauriBridge';
import type {
  LibreGetBridgeEvent,
  LibreGetBridgeStatus,
  LibreGetConfig,
  LibreGetDownloadRequest,
  LibreGetProbeResult,
  LibreGetSearchResult,
  LibreGetTask,
  LibreGetToolsStatus,
  LibreGetToolUpdateInfo,
} from '../types/libreget';

const PREVIEW_CFG_KEY = 'asrx.libreget_preview_cfg.v1';
const PREVIEW_TASKS_KEY = 'asrx.libreget_preview_tasks.v1';

const DEFAULT_CFG: LibreGetConfig = {
  save_dir: '',
  subfolders_by_type: true,
  default_quality: 'best',
  embed_subs: false,
  embed_thumbnail: true,
  prefer_proxy: true,
  dedup_archive: true,
  bridge_enabled: true,
  bridge_port: 18765,
  expose_to_lampa_dlna: true,
};

const PREVIEW_INITIAL_TASKS: LibreGetTask[] = [
  {
    id: 'lg-prev-1',
    url: 'https://www.youtube.com/watch?v=aqz-KE-bpKQ',
    tool: 'ytdlp',
    title: 'Big Buck Bunny 60fps 4K — Blender Foundation',
    extractor: 'YouTube',
    quality: '1080p',
    ext: 'mp4',
    status: 'done',
    progress_pct: 100,
    speed_text: '',
    eta_text: 'Готово',
    size_bytes: 276_400_000,
    downloaded_bytes: 276_400_000,
    file_path: 'UserData/Downloads/LibreGet/Video/Big Buck Bunny 60fps 4K.mp4',
    output_dir: 'UserData/Downloads/LibreGet/Video',
    thumb_url: 'https://i.ytimg.com/vi/aqz-KE-bpKQ/hqdefault.jpg',
    cookie_domain: '',
    error_msg: '',
    created_at: Math.floor(Date.now() / 1000) - 3600,
    finished_at: Math.floor(Date.now() / 1000) - 3480,
  },
  {
    id: 'lg-prev-2',
    url: 'https://soundcloud.com/home-2001/resonance',
    tool: 'ytdlp',
    title: 'HOME — Resonance (Master MP3)',
    extractor: 'SoundCloud',
    quality: 'audio_mp3',
    ext: 'mp3',
    status: 'done',
    progress_pct: 100,
    speed_text: '',
    eta_text: 'Готово',
    size_bytes: 8_420_000,
    downloaded_bytes: 8_420_000,
    file_path: 'UserData/Downloads/LibreGet/Audio/HOME - Resonance.mp3',
    output_dir: 'UserData/Downloads/LibreGet/Audio',
    thumb_url: '',
    cookie_domain: '',
    error_msg: '',
    created_at: Math.floor(Date.now() / 1000) - 1800,
    finished_at: Math.floor(Date.now() / 1000) - 1750,
  },
];

function loadPreviewCfg(): LibreGetConfig {
  try {
    const raw = localStorage.getItem(PREVIEW_CFG_KEY);
    if (raw) return { ...DEFAULT_CFG, ...(JSON.parse(raw) as Partial<LibreGetConfig>) };
  } catch {
    // ignore storage errors
  }
  return DEFAULT_CFG;
}

function savePreviewCfg(cfg: LibreGetConfig): void {
  try {
    localStorage.setItem(PREVIEW_CFG_KEY, JSON.stringify(cfg));
  } catch {
    // ignore quota errors
  }
}

function loadPreviewTasks(): LibreGetTask[] {
  try {
    const raw = localStorage.getItem(PREVIEW_TASKS_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as LibreGetTask[];
      if (Array.isArray(parsed)) return parsed;
    }
  } catch {
    // ignore storage errors
  }
  return PREVIEW_INITIAL_TASKS;
}

function savePreviewTasks(tasks: LibreGetTask[]): void {
  try {
    localStorage.setItem(PREVIEW_TASKS_KEY, JSON.stringify(tasks));
  } catch {
    // ignore quota errors
  }
}

type PreviewListener = (task: LibreGetTask) => void;
const previewListeners = new Set<PreviewListener>();

export const libregetBridge = {
  async getConfig(): Promise<LibreGetConfig> {
    if (isTauriRuntime()) {
      return invokeTauri<LibreGetConfig>('libreget_get_config');
    }
    return loadPreviewCfg();
  },

  async saveConfig(config: LibreGetConfig): Promise<LibreGetConfig> {
    if (isTauriRuntime()) {
      return invokeTauri<LibreGetConfig>('libreget_save_config', { config });
    }
    savePreviewCfg(config);
    return config;
  },

  async toolsStatus(): Promise<LibreGetToolsStatus> {
    if (isTauriRuntime()) {
      return invokeTauri<LibreGetToolsStatus>('libreget_tools_status');
    }
    return {
      ytdlp_found: true,
      ytdlp_path: './yt-dlp.exe',
      gallerydl_found: true,
      gallerydl_path: './gallery-dl.exe',
      ffmpeg_found: true,
      ffmpeg_path: './ffmpeg.exe',
      save_dir: loadPreviewCfg().save_dir || 'UserData/Downloads/LibreGet',
    };
  },

  async installTool(toolId: 'ytdlp' | 'gallerydl'): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('libreget_install_tool', { toolId });
    }
    return `Preview: ${toolId} установлен в UserData/Bin/`;
  },

  async checkToolUpdate(toolId: 'ytdlp' | 'gallerydl'): Promise<LibreGetToolUpdateInfo> {
    if (isTauriRuntime()) {
      return invokeTauri<LibreGetToolUpdateInfo>('libreget_check_tool_update', { toolId });
    }
    const ver = toolId === 'ytdlp' ? '2026.12.01' : '1.30.0';
    return {
      tool_id: toolId,
      found: true,
      path: `./${toolId === 'ytdlp' ? 'yt-dlp.exe' : 'gallery-dl.exe'}`,
      source: 'bundled',
      local_version: ver,
      latest_version: ver,
      update_available: false,
      note: `Актуальная версия (${ver})`,
    };
  },

  async probeUrl(url: string, preferredTool?: string): Promise<LibreGetProbeResult> {
    if (isTauriRuntime()) {
      return invokeTauri<LibreGetProbeResult>('libreget_probe_url', {
        url,
        preferredTool: preferredTool && preferredTool !== 'auto' ? preferredTool : null,
      });
    }
    const clean = url.trim();
    const isGallery = /pixiv\.net|artstation\.com|imgur\.com|deviantart\.com|instagram\.com/i.test(clean);
    return {
      url: clean,
      tool: isGallery ? 'gallerydl' : 'ytdlp',
      title: isGallery ? 'Галерея иллюстраций (Preview)' : `Видео / Поток: ${clean.slice(0, 48)}`,
      uploader: 'Preview Channel',
      extractor: isGallery ? 'GalleryExtractor' : 'YouTube / Web',
      duration_sec: 342,
      duration_str: '05:42',
      thumbnail: 'https://i.ytimg.com/vi/aqz-KE-bpKQ/hqdefault.jpg',
      is_playlist: false,
      playlist_count: 1,
      formats: isGallery
        ? []
        : [
            { format_id: '313+140', ext: 'mp4', resolution: '3840x2160', vcodec: 'vp9', acodec: 'aac', fps: 60, filesize_mb: 340.5, note: '4K 60fps', has_video: true, has_audio: true },
            { format_id: '137+140', ext: 'mp4', resolution: '1920x1080', vcodec: 'avc1', acodec: 'aac', fps: 60, filesize_mb: 112.4, note: '1080p MP4', has_video: true, has_audio: true },
            { format_id: '136+140', ext: 'mp4', resolution: '1280x720', vcodec: 'avc1', acodec: 'aac', fps: 30, filesize_mb: 48.2, note: '720p MP4', has_video: true, has_audio: true },
            { format_id: '140', ext: 'm4a', resolution: 'audio', vcodec: 'none', acodec: 'aac', fps: null, filesize_mb: 6.4, note: 'Audio 128k', has_video: false, has_audio: true },
          ],
      subtitles: ['ru', 'en'],
      already_downloaded_path: null,
      proxy_used: 'AmneziaWG (Preview)',
    };
  },

  async startDownload(request: LibreGetDownloadRequest): Promise<LibreGetTask> {
    if (isTauriRuntime()) {
      return invokeTauri<LibreGetTask>('libreget_start_download', { request });
    }
    const id = `lg-prev-${Date.now()}`;
    const isAudio = (request.quality || '').startsWith('audio');
    const isGallery = request.tool === 'gallerydl' || request.quality === 'gallery';
    const task: LibreGetTask = {
      id,
      url: request.url,
      tool: isGallery ? 'gallerydl' : 'ytdlp',
      title: request.title || `Загрузка ${request.url.slice(0, 44)}`,
      extractor: request.extractor || (isGallery ? 'Gallery' : 'Web Video'),
      quality: request.quality || 'best',
      ext: isGallery ? 'gallery' : isAudio ? 'mp3' : 'mp4',
      status: 'downloading',
      progress_pct: 12,
      speed_text: '6.4 MiB/s',
      eta_text: '00:08',
      size_bytes: 58_000_000,
      downloaded_bytes: 6_960_000,
      file_path: '',
      output_dir: 'UserData/Downloads/LibreGet',
      thumb_url: request.thumb_url || '',
      cookie_domain: '',
      error_msg: '',
      created_at: Math.floor(Date.now() / 1000),
      finished_at: 0,
    };
    const next = [task, ...loadPreviewTasks()];
    savePreviewTasks(next);

    let pct = 12;
    const timer = window.setInterval(() => {
      pct = Math.min(100, pct + 22);
      const curList = loadPreviewTasks();
      const idx = curList.findIndex((t) => t.id === id);
      if (idx < 0 || curList[idx].status === 'paused') {
        window.clearInterval(timer);
        return;
      }
      const done = pct >= 100;
      const updated: LibreGetTask = {
        ...curList[idx],
        progress_pct: pct,
        status: done ? 'done' : 'downloading',
        speed_text: done ? '' : '8.2 MiB/s',
        eta_text: done ? 'Готово' : '00:03',
        downloaded_bytes: Math.round((58_000_000 * pct) / 100),
        file_path: done ? `UserData/Downloads/LibreGet/${curList[idx].title}.${curList[idx].ext}` : '',
        finished_at: done ? Math.floor(Date.now() / 1000) : 0,
      };
      curList[idx] = updated;
      savePreviewTasks(curList);
      previewListeners.forEach((fn) => fn(updated));
      if (done) window.clearInterval(timer);
    }, 450);

    return task;
  },

  async listTasks(): Promise<LibreGetTask[]> {
    if (isTauriRuntime()) {
      return invokeTauri<LibreGetTask[]>('libreget_list_tasks');
    }
    return loadPreviewTasks();
  },

  async pauseTask(id: string): Promise<boolean> {
    if (isTauriRuntime()) {
      return invokeTauri<boolean>('libreget_pause_task', { id });
    }
    const list = loadPreviewTasks().map((t) =>
      t.id === id ? { ...t, status: 'paused', speed_text: '' } : t
    );
    savePreviewTasks(list);
    return true;
  },

  async retryTask(id: string): Promise<LibreGetTask> {
    if (isTauriRuntime()) {
      return invokeTauri<LibreGetTask>('libreget_retry_task', { id });
    }
    const list = loadPreviewTasks();
    const existing = list.find((t) => t.id === id);
    if (!existing) throw new Error('Задача не найдена');
    savePreviewTasks(list.filter((t) => t.id !== id));
    return this.startDownload({
      url: existing.url,
      title: existing.title,
      tool: existing.tool,
      quality: existing.quality,
      thumb_url: existing.thumb_url,
      extractor: existing.extractor,
    });
  },

  async removeTask(id: string): Promise<void> {
    if (isTauriRuntime()) {
      return invokeTauri<void>('libreget_remove_task', { id });
    }
    savePreviewTasks(loadPreviewTasks().filter((t) => t.id !== id));
  },

  async clearCompleted(): Promise<number> {
    if (isTauriRuntime()) {
      return invokeTauri<number>('libreget_clear_completed');
    }
    const all = loadPreviewTasks();
    const kept = all.filter((t) => t.status !== 'done' && t.status !== 'error');
    savePreviewTasks(kept);
    return all.length - kept.length;
  },

  async openFolder(path?: string): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('libreget_open_folder', { path: path || null });
    }
    return path || 'UserData/Downloads/LibreGet (Preview)';
  },

  async pickFolder(): Promise<string | null> {
    if (isTauriRuntime()) {
      return invokeTauri<string | null>('libreget_pick_folder');
    }
    return 'D:\\Media\\LibreGet';
  },

  async playFile(filePath: string, customPlayerPath?: string, playerMode?: string): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('libreget_play_file', {
        filePath,
        customPlayerPath: customPlayerPath || null,
        playerMode: playerMode || null,
      });
    }
    return `Preview воспроизведения (${playerMode || 'auto'}): ${filePath}`;
  },

  async getLanUrl(filePath: string): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('libreget_get_lan_url', { filePath });
    }
    return `http://127.0.0.1:8091/offline?path=${encodeURIComponent(filePath)}`;
  },

  async bridgeStatus(): Promise<LibreGetBridgeStatus> {
    if (isTauriRuntime()) {
      return invokeTauri<LibreGetBridgeStatus>('libreget_bridge_status');
    }
    const cfg = loadPreviewCfg();
    return {
      running: cfg.bridge_enabled,
      port: cfg.bridge_port,
      endpoint: `http://127.0.0.1:${cfg.bridge_port}`,
      extension_dir: 'UserData/modules/libreget-extension',
      received_count: 0,
      last_received_url: '',
    };
  },

  async toggleBridge(enable: boolean): Promise<LibreGetBridgeStatus> {
    if (isTauriRuntime()) {
      return invokeTauri<LibreGetBridgeStatus>('libreget_toggle_bridge', { enable });
    }
    const cfg = loadPreviewCfg();
    cfg.bridge_enabled = enable;
    savePreviewCfg(cfg);
    return this.bridgeStatus();
  },

  async exportExtension(reveal = true): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('libreget_export_extension', { reveal });
    }
    return 'UserData/modules/libreget-extension';
  },

  async importCookies(domain: string, cookiesText: string): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('libreget_import_cookies', { domain, cookiesText });
    }
    return `UserData/libreget/cookies/${domain}.txt (Preview)`;
  },

  async openInAppBrowser(url: string, title?: string): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('open_in_app_browser', {
        url,
        title: title || 'Браузер AsrX · Перехват LibreGet',
      });
      return;
    }
    throw new Error('Встроенный WebView-браузер доступен в настольном приложении AsrX.');
  },

  async searchMedia(query: string, provider = 'auto', limit = 20): Promise<LibreGetSearchResult[]> {
    if (isTauriRuntime()) {
      return invokeTauri<LibreGetSearchResult[]>('libreget_search_media', {
        query,
        provider: provider !== 'auto' ? provider : null,
        limit,
      });
    }
    const cleanQ = query.trim();
    if (!cleanQ) return [];
    return [
      {
        id: 'aqz-KE-bpKQ',
        title: `${cleanQ} — Официальное видео (Full HD)`,
        uploader: 'Universal Media Studio',
        url: 'https://www.youtube.com/watch?v=aqz-KE-bpKQ',
        duration_sec: 596,
        duration_str: '09:56',
        thumbnail: 'https://i.ytimg.com/vi/aqz-KE-bpKQ/hqdefault.jpg',
        view_count: 1420500,
        provider: 'YouTube',
      },
      {
        id: 'dQw4w9WgXcQ',
        title: `${cleanQ} — Live Concert & Remastered (4K 60fps)`,
        uploader: 'Rock & Groove Channel',
        url: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ',
        duration_sec: 213,
        duration_str: '03:33',
        thumbnail: 'https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg',
        view_count: 8934000,
        provider: 'YouTube',
      },
      {
        id: 'sc-resonance-1',
        title: `${cleanQ} (Synthwave / Chill Remix)`,
        uploader: 'HOME & Synth Artists',
        url: 'https://soundcloud.com/home-2001/resonance',
        duration_sec: 212,
        duration_str: '03:32',
        thumbnail: 'https://i.ytimg.com/vi/aqz-KE-bpKQ/hqdefault.jpg',
        view_count: 530200,
        provider: 'SoundCloud',
      },
      {
        id: 'sc-acoustic-2',
        title: `${cleanQ} — Acoustic Session Unplugged`,
        uploader: 'Indie Sound Lab',
        url: 'https://www.youtube.com/watch?v=aqz-KE-bpKQ',
        duration_sec: 284,
        duration_str: '04:44',
        thumbnail: 'https://i.ytimg.com/vi/aqz-KE-bpKQ/hqdefault.jpg',
        view_count: 184500,
        provider: 'YouTube',
      },
    ];
  },

  async resolveAudioUrl(url: string, title?: string): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('libreget_resolve_audio', {
        url,
        title: title ?? null,
      });
    }
    return url;
  },

  subscribeProgress(handler: (task: LibreGetTask) => void): () => void {
    if (isTauriRuntime()) {
      return listenTauriEvent<LibreGetTask>('asrx://libreget-progress', handler);
    }
    previewListeners.add(handler);
    return () => {
      previewListeners.delete(handler);
    };
  },

  subscribeBridgeEvent(handler: (evt: LibreGetBridgeEvent) => void): () => void {
    if (isTauriRuntime()) {
      return listenTauriEvent<LibreGetBridgeEvent>('asrx://libreget-bridge-event', handler);
    }
    return () => undefined;
  },
};
