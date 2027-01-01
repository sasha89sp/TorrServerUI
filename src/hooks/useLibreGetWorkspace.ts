import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { libregetBridge } from '../api/libregetBridge';
import { tauriBridge } from '../api/tauriBridge';
import type { LibreGetAudioController, LibreGetQueueItem } from './useLibreGetAudioPlayer';
import type {
  LibreGetBridgeStatus,
  LibreGetConfig,
  LibreGetProbeResult,
  LibreGetQualityPreset,
  LibreGetSearchResult,
  LibreGetTask,
  LibreGetToolChoice,
  LibreGetToolsStatus,
  LibreGetToolUpdateInfo,
} from '../types/libreget';
import type { MediaRow } from '../types/argus';
import type { PlaylistRecord } from '../types/stage3';
import type { LibreGetRightTab } from '../components/workspace/LibreGetRightPanel';
import { logUiAction } from '../utils/activityLogger';
import {
  LIBREGET_FAVORITES_EVENT,
  loadLibreGetFavorites,
  saveLibreGetFavorites,
  toggleLibreGetFavorite,
} from '../utils/libregetFavoritesStore';
import {
  libreSearchToMediaRow,
  libreTaskToMediaRow,
  type LibreGetViewMode,
} from '../utils/libreGetTableAdapter';
import { addSearchHistory } from '../utils/searchHistoryStore';
import {
  SYSTEM_FAVORITES_ID,
  TAB_PLAYLISTS_CHANGED_EVENT,
  createLocalTabPlaylist,
  deleteLocalTabPlaylist,
  getLastUsedTabPlaylist,
  getStartupPlaylistPolicy,
  loadLocalTabPlaylists,
  moveLocalTabPlaylistItem,
  renameLocalTabPlaylist,
  setActiveLocalTabPlaylist,
  setLastUsedTabPlaylist,
  setStartupPlaylistPolicy,
  syncFavoritesItemKeys,
  toggleLocalTabPlaylistItem,
  toggleLocalTabPlaylistItems,
  moveLocalTabPlaylistItems,
  type LocalTabPlaylist,
  type StartupPlaylistPolicy,
} from '../utils/tabPlaylistsStore';
import { readTabState, writeTabState } from '../utils/tabStateStore';

export type QueueFilter = 'all' | 'active' | 'done' | 'error' | 'search' | 'favorites' | string;
export type LibreGetVideoPlayerMode = 'embedded_mpv' | 'builtin_browser' | 'external_player';

const LIBREGET_PLAYER_MODE_KEY = 'asrx.libreget.video_player_mode';

function loadLibreGetPlayerMode(): LibreGetVideoPlayerMode {
  try {
    const raw = localStorage.getItem(LIBREGET_PLAYER_MODE_KEY);
    if (raw === 'builtin_browser' || raw === 'external_player' || raw === 'embedded_mpv') {
      return raw;
    }
  } catch {
    // ignore storage errors
  }
  return 'embedded_mpv';
}

function toQueueItem(item: LibreGetSearchResult): LibreGetQueueItem {
  return {
    id: item.id || item.url,
    url: item.url,
    title: item.title,
    subtitle: item.uploader || item.provider,
    thumb_url: item.thumbnail || undefined,
    provider: item.provider,
    duration_sec: item.duration_sec || 0,
    duration_str: item.duration_str || undefined,
  };
}

function taskToSearchSnapshot(task: LibreGetTask): LibreGetSearchResult {
  return {
    id: task.id,
    title: task.title || task.url,
    url: task.file_path || task.url,
    uploader: task.extractor || task.tool || 'LibreGet',
    duration_sec: 0,
    duration_str: '',
    view_count: 0,
    thumbnail: task.thumb_url || '',
    provider: task.extractor || task.tool || 'LibreGet',
  };
}

interface LibreGetPersistedState {
  urlInput: string;
  toolChoice: LibreGetToolChoice;
  filter: QueueFilter;
  taskSearch: string;
  searchResults: LibreGetSearchResult[];
  searchProvider: 'auto' | 'youtube' | 'soundcloud';
  lastSearchQuery: string;
  inputMode: 'search' | 'url';
  mediaCategory: 'all' | 'clips' | 'music' | 'movies';
  rightTab: LibreGetRightTab;
}

export function useLibreGetWorkspace(
  audioPlayer: LibreGetAudioController,
  onToast: (msg: string) => void,
  onCastUrlToTv: (url: string, title: string, thumbUrl?: string) => Promise<void>,
  onOpenRightPanel?: () => void
) {
  const initState = useMemo(
    () =>
      readTabState<LibreGetPersistedState>('libreget', {
        urlInput: '',
        toolChoice: 'auto',
        filter: SYSTEM_FAVORITES_ID,
        taskSearch: '',
        searchResults: [],
        searchProvider: 'auto',
        lastSearchQuery: '',
        inputMode: 'search',
        mediaCategory: 'all',
        rightTab: 'probe',
      }),
    []
  );

  const [tabPlaylists, setTabPlaylists] = useState<LocalTabPlaylist[]>(
    () => loadLocalTabPlaylists('libreget').playlists
  );
  const [itemsByKey, setItemsByKey] = useState<Record<string, unknown>>(
    () => loadLocalTabPlaylists('libreget').itemsByKey
  );
  const [startupPolicy, setStartupPolicyState] = useState<StartupPlaylistPolicy>(() =>
    getStartupPlaylistPolicy('libreget')
  );

  const [viewMode, setViewMode] = useState<LibreGetViewMode>(() => {
    try {
      return localStorage.getItem('asrx.libreget_view_mode') === 'video' ? 'video' : 'audio';
    } catch {
      return 'audio';
    }
  });

  const [videoPlayerMode, setVideoPlayerModeState] = useState<LibreGetVideoPlayerMode>(
    () => loadLibreGetPlayerMode()
  );

  const setVideoPlayerMode = useCallback((mode: LibreGetVideoPlayerMode) => {
    setVideoPlayerModeState(mode);
    try {
      localStorage.setItem(LIBREGET_PLAYER_MODE_KEY, mode);
    } catch {
      // ignore storage errors
    }
    const label =
      mode === 'builtin_browser'
        ? 'Встроенный браузер'
        : mode === 'external_player'
          ? 'Внешний плеер'
          : 'Встроенный MPV';
    logUiAction('LibreGet', 'ok', 'Выбор плеера видеоклипов', label);
    onToast(`Плеер видеоклипов: ${label}`);
  }, [onToast]);

  const [urlInput, setUrlInput] = useState(initState.urlInput);
  const [toolChoice, setToolChoice] = useState<LibreGetToolChoice>(initState.toolChoice);
  const [quality, setQuality] = useState<LibreGetQualityPreset>('audio_mp3');
  const [probing, setProbing] = useState(false);
  const [probe, setProbe] = useState<LibreGetProbeResult | null>(null);
  const [selectedFormatId, setSelectedFormatId] = useState<string>('');
  const [embedSubs, setEmbedSubs] = useState(false);

  const [tasks, setTasks] = useState<LibreGetTask[]>([]);
  const [filter, setFilterState] = useState<QueueFilter>(() => {
    const policy = getStartupPlaylistPolicy('libreget');
    const local = loadLocalTabPlaylists('libreget');
    if (policy.mode === 'always_favorites') return SYSTEM_FAVORITES_ID;
    if (policy.mode === 'all') return 'all';
    if (policy.mode === 'specific' && policy.specificId) {
      if (policy.specificId === SYSTEM_FAVORITES_ID) return SYSTEM_FAVORITES_ID;
      if (policy.specificId === 'all') return 'all';
      if (local.playlists.some((p) => p.id === policy.specificId)) {
        return `pl:${policy.specificId}`;
      }
    }
    const last = getLastUsedTabPlaylist('libreget');
    if (last) {
      if (last.startsWith('pl:')) {
        const plId = last.slice(3);
        if (local.playlists.some((p) => p.id === plId)) return last;
        return SYSTEM_FAVORITES_ID;
      }
      return last;
    }
    return initState.filter || SYSTEM_FAVORITES_ID;
  });

  const setFilter = useCallback((next: QueueFilter) => {
    setFilterState(next);
    setLastUsedTabPlaylist('libreget', next);
    if (next === SYSTEM_FAVORITES_ID) {
      setActiveLocalTabPlaylist('libreget', SYSTEM_FAVORITES_ID);
    } else if (next.startsWith('pl:')) {
      setActiveLocalTabPlaylist('libreget', next.slice(3));
    }
  }, []);

  const [taskSearch, setTaskSearch] = useState(initState.taskSearch);

  const [searchResults, setSearchResults] = useState<LibreGetSearchResult[]>(initState.searchResults);
  const [favoriteItems, setFavoriteItems] = useState<LibreGetSearchResult[]>(() => loadLibreGetFavorites());
  const [playlistPicker, setPlaylistPicker] = useState<{
    row: MediaRow;
    anchor: { x: number; y: number };
  } | null>(null);
  const [isSearching, setIsSearching] = useState(false);
  const [searchProvider, setSearchProvider] = useState<'auto' | 'youtube' | 'soundcloud'>(
    initState.searchProvider
  );
  const [lastSearchQuery, setLastSearchQuery] = useState(initState.lastSearchQuery);
  const [inputMode, setInputMode] = useState<'search' | 'url'>(initState.inputMode);
  const [mediaCategory, setMediaCategory] = useState<'all' | 'clips' | 'music' | 'movies'>(
    initState.mediaCategory
  );

  const [cfg, setCfg] = useState<LibreGetConfig | null>(null);
  const [tools, setTools] = useState<LibreGetToolsStatus | null>(null);
  const [bridge, setBridge] = useState<LibreGetBridgeStatus | null>(null);
  const [installingTool, setInstallingTool] = useState<string | null>(null);
  const [checkingTool, setCheckingTool] = useState<string | null>(null);
  const [toolUpdates, setToolUpdates] = useState<
    Partial<Record<'ytdlp' | 'gallerydl', LibreGetToolUpdateInfo>>
  >({});

  const [showFilters, setShowFilters] = useState(false);
  const [rightTab, setRightTab] = useState<LibreGetRightTab>(initState.rightTab);
  const [cookieDomain, setCookieDomain] = useState('');
  const [cookieText, setCookieText] = useState('');
  const [browserUrl, setBrowserUrl] = useState('https://www.youtube.com');

  const syncLocalPlaylistsFromStore = useCallback(() => {
    const loaded = loadLocalTabPlaylists('libreget');
    setTabPlaylists(loaded.playlists);
    setItemsByKey(loaded.itemsByKey);
    setStartupPolicyState(getStartupPlaylistPolicy('libreget'));
  }, []);

  useEffect(() => {
    window.addEventListener(TAB_PLAYLISTS_CHANGED_EVENT, syncLocalPlaylistsFromStore);
    return () => window.removeEventListener(TAB_PLAYLISTS_CHANGED_EVENT, syncLocalPlaylistsFromStore);
  }, [syncLocalPlaylistsFromStore]);

  useEffect(() => {
    const snap: Record<string, LibreGetSearchResult> = {};
    for (const item of favoriteItems) {
      if (item?.url) snap[item.url.toLowerCase()] = item;
    }
    syncFavoritesItemKeys(
      'libreget',
      favoriteItems.filter((i) => Boolean(i?.url)).map((i) => i.url.toLowerCase()),
      snap
    );
  }, [favoriteItems]);

  useEffect(() => {
    writeTabState<LibreGetPersistedState>('libreget', {
      urlInput,
      toolChoice,
      filter,
      taskSearch,
      searchResults: searchResults.slice(0, 40),
      searchProvider,
      lastSearchQuery,
      inputMode,
      mediaCategory,
      rightTab,
    });
  }, [
    urlInput,
    toolChoice,
    filter,
    taskSearch,
    searchResults,
    searchProvider,
    lastSearchQuery,
    inputMode,
    mediaCategory,
    rightTab,
  ]);

  useEffect(() => {
    const syncFavs = () => setFavoriteItems(loadLibreGetFavorites());
    window.addEventListener(LIBREGET_FAVORITES_EVENT, syncFavs);
    return () => window.removeEventListener(LIBREGET_FAVORITES_EVENT, syncFavs);
  }, []);

  const changeViewMode = useCallback(
    (mode: LibreGetViewMode) => {
      setViewMode(mode);
      try {
        localStorage.setItem('asrx.libreget_view_mode', mode);
      } catch {
        // ignore
      }
      if (mode === 'audio' && !quality.startsWith('audio_')) {
        setQuality('audio_mp3');
      } else if (mode === 'video' && quality.startsWith('audio_')) {
        setQuality('best');
      }
    },
    [quality]
  );

  const viewModeRef = useRef(viewMode);
  viewModeRef.current = viewMode;

  const refreshAll = useCallback(async () => {
    try {
      const [c, t, b, list] = await Promise.all([
        libregetBridge.getConfig(),
        libregetBridge.toolsStatus(),
        libregetBridge.bridgeStatus(),
        libregetBridge.listTasks(),
      ]);
      setCfg(c);
      setQuality(
        (c.default_quality as LibreGetQualityPreset) ||
          (viewModeRef.current === 'audio' ? 'audio_mp3' : 'best')
      );
      setEmbedSubs(Boolean(c.embed_subs));
      setTools(t);
      setBridge(b);
      setTasks(list);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  }, [onToast]);

  useEffect(() => {
    void refreshAll();
    const unsubProg = libregetBridge.subscribeProgress((updated) => {
      setTasks((prev) => {
        const idx = prev.findIndex((x) => x.id === updated.id);
        if (idx >= 0) {
          const copy = [...prev];
          copy[idx] = updated;
          return copy;
        }
        return [updated, ...prev];
      });
    });
    const unsubBridge = libregetBridge.subscribeBridgeEvent(() => {
      void libregetBridge.listTasks().then(setTasks).catch(() => undefined);
      void libregetBridge.bridgeStatus().then(setBridge).catch(() => undefined);
    });
    return () => {
      unsubProg();
      unsubBridge();
    };
  }, [refreshAll]);

  const handlePaste = useCallback(async () => {
    const txt = await tauriBridge.readClipboardText();
    if (!txt.trim()) {
      onToast('Буфер обмена пуст');
      return;
    }
    setUrlInput(txt.trim());
    if (/^https?:\/\//i.test(txt.trim())) setInputMode('url');
    if (!cookieDomain) {
      try {
        setCookieDomain(new URL(txt.trim()).hostname.replace(/^www\./, ''));
      } catch {
        // ignore invalid url
      }
    }
  }, [cookieDomain, onToast]);

  const handleSearch = useCallback(
    async (queryOverride?: string, categoryOverride?: 'all' | 'clips' | 'music' | 'movies') => {
      const raw = (queryOverride ?? urlInput).trim();
      if (!raw) {
        onToast('Введите название клипа, фильма или трека');
        return;
      }
      const cat = categoryOverride ?? mediaCategory;
      const low = raw.toLowerCase();
      const effectiveQuery =
        cat === 'clips' && !low.includes('клип') && !low.includes('clip') && !low.includes('video')
          ? `${raw} клип`
          : cat === 'movies' && !low.includes('фильм') && !low.includes('трейлер') && !low.includes('trailer')
            ? `${raw} трейлер`
            : cat === 'music' && !low.includes('audio') && !low.includes('трек') && !low.includes('музык')
              ? `${raw} audio`
              : raw;
      setIsSearching(true);
      setFilter('search');
      setLastSearchQuery(raw);
      addSearchHistory('tab_libreget', raw);
      try {
        const res = await libregetBridge.searchMedia(effectiveQuery, searchProvider, 25);
        setSearchResults(res);
        onToast(res.length === 0 ? `По запросу «${raw}» ничего не найдено` : `Найдено ${res.length} результатов`);
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      } finally {
        setIsSearching(false);
      }
    },
    [urlInput, mediaCategory, searchProvider, setFilter, onToast]
  );

  const handleDownloadSearchResult = useCallback(
    async (item: LibreGetSearchResult) => {
      try {
        const task = await libregetBridge.startDownload({
          url: item.url,
          title: item.title,
          tool: 'ytdlp',
          quality,
          thumb_url: item.thumbnail,
          extractor: item.provider,
        });
        setTasks((prev) => [task, ...prev.filter((x) => x.id !== task.id)]);
        setFilter('all');
        onToast(`Загрузка добавлена: ${item.title}`);
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      }
    },
    [quality, setFilter, onToast]
  );

  const handleDownloadQueueItem = useCallback(
    async (item: LibreGetQueueItem) => {
      try {
        const task = await libregetBridge.startDownload({
          url: item.url,
          title: item.title,
          tool: 'ytdlp',
          quality: viewMode === 'audio' ? (quality.startsWith('audio_') ? quality : 'audio_mp3') : quality,
          thumb_url: item.thumb_url,
          extractor: item.provider,
        });
        setTasks((prev) => [task, ...prev.filter((x) => x.id !== task.id)]);
        onToast(`Загрузка добавлена: ${item.title}`);
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      }
    },
    [viewMode, quality, onToast]
  );

  const runProbeForUrl = useCallback(
    async (targetUrl: string, forcedTool: LibreGetToolChoice = toolChoice) => {
      setUrlInput(targetUrl);
      setProbing(true);
      setProbe(null);
      setSelectedFormatId('');
      setRightTab('probe');
      onOpenRightPanel?.();
      try {
        const res = await libregetBridge.probeUrl(targetUrl, forcedTool);
        setProbe(res);
        if (res.formats.length > 0) {
          const bestCombined = res.formats.find((f) => f.has_video && f.has_audio) || res.formats[0];
          if (bestCombined) setSelectedFormatId(bestCombined.format_id);
        }
        if (res.already_downloaded_path) onToast('Ссылка уже скачивалась ранее — проверьте панель справа');
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      } finally {
        setProbing(false);
      }
    },
    [toolChoice, onOpenRightPanel, onToast]
  );

  const handleProbe = useCallback(async () => {
    const raw = urlInput.trim();
    if (!raw) {
      onToast('Вставьте ссылку на видео, аудио или введите поисковый запрос');
      return;
    }
    if (!/^https?:\/\//i.test(raw)) {
      void handleSearch(raw);
      return;
    }
    await runProbeForUrl(raw, toolChoice);
  }, [urlInput, toolChoice, handleSearch, runProbeForUrl, onToast]);

  const handleStartDownload = useCallback(
    async (opts?: { useProbe?: boolean }) => {
      const targetUrl = (opts?.useProbe && probe ? probe.url : urlInput).trim();
      if (!targetUrl) {
        onToast('Укажите URL для загрузки');
        return;
      }
      try {
        const task = await libregetBridge.startDownload({
          url: targetUrl,
          title: opts?.useProbe && probe ? probe.title : undefined,
          tool: opts?.useProbe && probe ? probe.tool : toolChoice,
          quality,
          format_id: opts?.useProbe && selectedFormatId ? selectedFormatId : undefined,
          embed_subs: embedSubs,
          thumb_url: opts?.useProbe && probe ? probe.thumbnail : undefined,
          extractor: opts?.useProbe && probe ? probe.extractor : undefined,
        });
        setTasks((prev) => [task, ...prev.filter((x) => x.id !== task.id)]);
        if (opts?.useProbe) setProbe(null);
        setUrlInput('');
        setFilter('all');
        onToast(`Загрузка запущена: ${task.title}`);
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      }
    },
    [probe, urlInput, toolChoice, quality, selectedFormatId, embedSubs, setFilter, onToast]
  );

  const handleInstallTool = useCallback(
    async (id: 'ytdlp' | 'gallerydl') => {
      setInstallingTool(id);
      try {
        const msg = await libregetBridge.installTool(id);
        onToast(msg);
        const nextTools = await libregetBridge.toolsStatus();
        setTools(nextTools);
        setToolUpdates((prev) => {
          const next = { ...prev };
          delete next[id];
          return next;
        });
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      } finally {
        setInstallingTool(null);
      }
    },
    [onToast]
  );

  const handleCheckToolUpdate = useCallback(
    async (id: 'ytdlp' | 'gallerydl') => {
      setCheckingTool(id);
      try {
        const info = await libregetBridge.checkToolUpdate(id);
        setToolUpdates((prev) => ({ ...prev, [id]: info }));
        onToast(`${id === 'ytdlp' ? 'yt-dlp' : 'gallery-dl'}: ${info.note}`);
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      } finally {
        setCheckingTool(null);
      }
    },
    [onToast]
  );

  const handleToggleBridge = useCallback(async () => {
    if (!bridge) return;
    try {
      const next = await libregetBridge.toggleBridge(!bridge.running);
      setBridge(next);
      setCfg((c) => (c ? { ...c, bridge_enabled: next.running } : c));
      onToast(next.running ? `Мост браузера запущен (${next.endpoint})` : 'Мост браузера остановлен');
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  }, [bridge, onToast]);

  const handleExportExtension = useCallback(async () => {
    try {
      const dir = await libregetBridge.exportExtension(true);
      onToast(`Расширение сохранено в ${dir}`);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  }, [onToast]);

  const handleImportCookies = useCallback(async () => {
    const dom = cookieDomain.trim();
    const txt = cookieText.trim();
    if (!dom || !txt) {
      onToast('Укажите домен и содержимое cookies');
      return;
    }
    try {
      const saved = await libregetBridge.importCookies(dom, txt);
      setCookieText('');
      onToast(`Cookies сохранены: ${saved}`);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  }, [cookieDomain, cookieText, onToast]);

  const handleOpenInAppBrowser = useCallback(async () => {
    const target = urlInput.trim().startsWith('http') ? urlInput.trim() : browserUrl;
    try {
      await libregetBridge.openInAppBrowser(target);
      onToast('Открыт встроенный браузер (кнопка «⬇ В LibreGet» активна на странице)');
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  }, [urlInput, browserUrl, onToast]);

  const handleCastTask = useCallback(
    async (task: LibreGetTask) => {
      if (!task.file_path) return;
      try {
        const lanUrl = await libregetBridge.getLanUrl(task.file_path);
        await onCastUrlToTv(lanUrl, task.title, task.thumb_url || undefined);
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      }
    },
    [onCastUrlToTv, onToast]
  );

  const handleCopyUrl = useCallback(
    (url: string) => {
      if (navigator.clipboard) void navigator.clipboard.writeText(url);
      onToast('Ссылка скопирована');
    },
    [onToast]
  );

  const handleCreatePlaylist = useCallback(
    (name: string) => {
      try {
        const rec = createLocalTabPlaylist('libreget', name);
        syncLocalPlaylistsFromStore();
        setFilter(`pl:${rec.id}`);
        onToast(`Плейлист «${rec.name}» создан`);
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      }
    },
    [syncLocalPlaylistsFromStore, setFilter, onToast]
  );

  const handleRenamePlaylist = useCallback(
    (playlistId: string, name: string) => {
      try {
        renameLocalTabPlaylist('libreget', playlistId, name);
        syncLocalPlaylistsFromStore();
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      }
    },
    [syncLocalPlaylistsFromStore, onToast]
  );

  const handleDeletePlaylist = useCallback(
    (playlistId: string) => {
      try {
        deleteLocalTabPlaylist('libreget', playlistId);
        if (filter === `pl:${playlistId}`) {
          setFilter(SYSTEM_FAVORITES_ID);
        }
        syncLocalPlaylistsFromStore();
        onToast('Плейлист удалён');
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      }
    },
    [filter, setFilter, syncLocalPlaylistsFromStore, onToast]
  );

  const handleChangeStartupPolicy = useCallback(
    (policy: StartupPlaylistPolicy) => {
      setStartupPlaylistPolicy(policy, 'libreget');
      setStartupPolicyState(policy);
      onToast('Настройка стартового плейлиста LibreGet сохранена');
    },
    [onToast]
  );

  const activeCustomPlaylistId = filter.startsWith('pl:') ? filter.slice(3) : null;
  const activePlaylistId =
    filter === SYSTEM_FAVORITES_ID
      ? SYSTEM_FAVORITES_ID
      : activeCustomPlaylistId || undefined;

  const favoriteUrlSet = useMemo(
    () => new Set(favoriteItems.map((c) => c.url.toLowerCase())),
    [favoriteItems]
  );

  const customPlaylistCatalog = useMemo<LibreGetSearchResult[]>(() => {
    if (!activeCustomPlaylistId) return [];
    const pl = tabPlaylists.find((p) => p.id === activeCustomPlaylistId);
    if (!pl) return [];
    const knownByKey = new Map<string, LibreGetSearchResult>();
    for (const item of [...favoriteItems, ...searchResults]) {
      if (item?.url) knownByKey.set(item.url.toLowerCase(), item);
    }
    for (const t of tasks) {
      if (t?.id) knownByKey.set(t.id.toLowerCase(), taskToSearchSnapshot(t));
      const tKey = (t?.file_path || t?.url || '').toLowerCase();
      if (tKey) knownByKey.set(tKey, taskToSearchSnapshot(t));
    }
    const list: LibreGetSearchResult[] = [];
    for (const key of pl.itemKeys) {
      const kLow = key.toLowerCase();
      const stored = (itemsByKey[kLow] ?? itemsByKey[key]) as LibreGetSearchResult | undefined;
      const resolved =
        stored && typeof stored.url === 'string' ? stored : knownByKey.get(kLow);
      if (resolved) list.push(resolved);
    }
    return list;
  }, [activeCustomPlaylistId, tabPlaylists, favoriteItems, searchResults, tasks, itemsByKey]);

  const activeCatalogList =
    filter === SYSTEM_FAVORITES_ID
      ? favoriteItems
      : activeCustomPlaylistId
        ? customPlaylistCatalog
        : searchResults;
  const isCatalogView =
    filter === 'search' || filter === SYSTEM_FAVORITES_ID || Boolean(activeCustomPlaylistId);
  const queueItemsFromSearch = useMemo(() => activeCatalogList.map(toQueueItem), [activeCatalogList]);

  const visibleTasks = useMemo(() => {
    const q = taskSearch.trim().toLowerCase();
    return tasks.filter((t) => {
      if (filter === 'active' && t.status !== 'downloading' && t.status !== 'queued' && t.status !== 'paused') return false;
      if (filter === 'done' && t.status !== 'done') return false;
      if (filter === 'error' && t.status !== 'error') return false;
      if (
        q &&
        !(t.title || '').toLowerCase().includes(q) &&
        !(t.url || '').toLowerCase().includes(q) &&
        !(t.extractor || '').toLowerCase().includes(q)
      ) {
        return false;
      }
      return true;
    });
  }, [tasks, filter, taskSearch]);

  const visibleSearchResults = useMemo(() => {
    const q = taskSearch.trim().toLowerCase();
    if (!q) return activeCatalogList;
    return activeCatalogList.filter((item) =>
      `${item.title} ${item.uploader} ${item.provider}`.toLowerCase().includes(q)
    );
  }, [activeCatalogList, taskSearch]);

  const counts = useMemo(() => {
    let active = 0;
    let done = 0;
    let error = 0;
    let pctSum = 0;
    let pctCnt = 0;
    for (const t of tasks) {
      if (t.status === 'downloading' || t.status === 'queued' || t.status === 'paused') {
        active++;
        pctSum += Math.max(0, Math.min(100, t.progress_pct));
        pctCnt++;
      } else if (t.status === 'done') {
        done++;
      } else if (t.status === 'error') {
        error++;
      }
    }
    const avgPct = pctCnt > 0 ? Math.round(pctSum / pctCnt) : done > 0 ? 100 : 0;
    return { all: tasks.length, active, done, error, avgPct };
  }, [tasks]);

  const { rows, searchLookup, taskLookup } = useMemo(() => {
    const sMap = new Map<string, LibreGetSearchResult>();
    const tMap = new Map<string, LibreGetTask>();
    if (isCatalogView) {
      const adapted = visibleSearchResults.map((item, idx) => {
        const itemUrl = (item?.url || '').toLowerCase();
        const isCurrent = Boolean(item?.url) && audioPlayer.currentTrack?.url === item.url;
        const row = libreSearchToMediaRow(item, idx, {
          viewMode,
          isFav: Boolean(itemUrl) && favoriteUrlSet.has(itemUrl),
          isCurrent,
          isPlaying: isCurrent && audioPlayer.isPlaying,
        });
        sMap.set(row.id, item);
        return row;
      });
      return { rows: adapted, searchLookup: sMap, taskLookup: tMap };
    }
    const adapted = visibleTasks.map((t) => {
      const snapUrl = (t.file_path || t.url || '').toLowerCase();
      const isFav = Boolean(snapUrl && favoriteUrlSet.has(snapUrl)) || Boolean(t.url && favoriteUrlSet.has(t.url.toLowerCase()));
      const row = { ...libreTaskToMediaRow(t, viewMode), in_lib: isFav, liked: isFav };
      tMap.set(row.id, t);
      return row;
    });
    return { rows: adapted, searchLookup: sMap, taskLookup: tMap };
  }, [
    isCatalogView,
    visibleSearchResults,
    visibleTasks,
    viewMode,
    favoriteUrlSet,
    audioPlayer.currentTrack?.url,
    audioPlayer.isPlaying,
  ]);

  const resolveSnapshotAndKey = useCallback(
    (row: MediaRow): { key: string; snapshot: LibreGetSearchResult } => {
      const sItem = searchLookup.get(row.id);
      if (sItem) {
        return { key: (sItem.url || '').toLowerCase(), snapshot: sItem };
      }
      const task = taskLookup.get(row.id);
      if (task) {
        const snap = taskToSearchSnapshot(task);
        return { key: (snap.url || '').toLowerCase(), snapshot: snap };
      }
      const fallbackUrl = row.stream_url || row.topic_url || row.infohash || row.id;
      const snap: LibreGetSearchResult = {
        id: row.id,
        title: row.title,
        url: fallbackUrl,
        uploader: row.artist || 'LibreGet',
        duration_sec: 0,
        duration_str: row.duration && row.duration !== '—' ? row.duration : '',
        view_count: 0,
        thumbnail: row.poster_url || '',
        provider: row.album || row.tracker || 'LibreGet',
      };
      return { key: fallbackUrl.toLowerCase(), snapshot: snap };
    },
    [searchLookup, taskLookup]
  );

  const handleToggleItemPlaylist = useCallback(
    async (playlistId: string, row: MediaRow, assigned: boolean) => {
      const { key, snapshot } = resolveSnapshotAndKey(row);
      if (playlistId === SYSTEM_FAVORITES_ID) {
        const exists = favoriteItems.some((c) => c.url.toLowerCase() === key);
        if (exists !== assigned) {
          const next = assigned
            ? [snapshot, ...favoriteItems]
            : favoriteItems.filter((c) => c.url.toLowerCase() !== key);
          saveLibreGetFavorites(next);
          setFavoriteItems(next);
        }
        onToast(assigned ? `Добавлено в «★ Избранное»: ${snapshot.title}` : `Убрано из «★ Избранное»: ${snapshot.title}`);
        return;
      }
      toggleLocalTabPlaylistItem('libreget', playlistId, key, assigned, snapshot);
      syncLocalPlaylistsFromStore();
      const plName = tabPlaylists.find((p) => p.id === playlistId)?.name || 'плейлист';
      onToast(assigned ? `Добавлено в «${plName}»: ${snapshot.title}` : `Убрано из «${plName}»: ${snapshot.title}`);
    },
    [resolveSnapshotAndKey, favoriteItems, syncLocalPlaylistsFromStore, tabPlaylists, onToast]
  );

  const handleMoveBetweenPlaylists = useCallback(
    async (fromPlaylistId: string, toPlaylistId: string, row: MediaRow) => {
      if (!fromPlaylistId || fromPlaylistId === toPlaylistId) return;
      const { key, snapshot } = resolveSnapshotAndKey(row);
      if (toPlaylistId === SYSTEM_FAVORITES_ID) {
        if (!favoriteItems.some((c) => c.url.toLowerCase() === key)) {
          const nextFavs = [snapshot, ...favoriteItems];
          saveLibreGetFavorites(nextFavs);
          setFavoriteItems(nextFavs);
        }
        if (fromPlaylistId !== SYSTEM_FAVORITES_ID) {
          toggleLocalTabPlaylistItem('libreget', fromPlaylistId, key, false, snapshot);
        }
      } else {
        moveLocalTabPlaylistItem(
          'libreget',
          fromPlaylistId === SYSTEM_FAVORITES_ID ? undefined : fromPlaylistId,
          toPlaylistId,
          key,
          snapshot
        );
        if (fromPlaylistId === SYSTEM_FAVORITES_ID) {
          const nextFavs = favoriteItems.filter((c) => c.url.toLowerCase() !== key);
          saveLibreGetFavorites(nextFavs);
          setFavoriteItems(nextFavs);
        }
      }
      syncLocalPlaylistsFromStore();
      const toName = tabPlaylists.find((p) => p.id === toPlaylistId)?.name || 'плейлист';
      onToast(`Перемещено в «${toName}»: ${snapshot.title}`);
    },
    [resolveSnapshotAndKey, favoriteItems, syncLocalPlaylistsFromStore, tabPlaylists, onToast]
  );

  const handleCreateAndAddPlaylist = useCallback(
    async (name: string, row: MediaRow) => {
      const { key, snapshot } = resolveSnapshotAndKey(row);
      const rec = createLocalTabPlaylist('libreget', name);
      toggleLocalTabPlaylistItem('libreget', rec.id, key, true, snapshot);
      syncLocalPlaylistsFromStore();
      onToast(`Создан «${rec.name}» и добавлено: ${snapshot.title}`);
    },
    [resolveSnapshotAndKey, syncLocalPlaylistsFromStore, onToast]
  );

  const handleBulkMoveBetweenPlaylists = useCallback(
    async (
      fromPlaylistId: string | undefined,
      toPlaylistId: string,
      targetRows: MediaRow[],
      copyOnly = false,
      toNameOverride?: string
    ) => {
      if (!toPlaylistId || targetRows.length === 0) return;
      const seen = new Set<string>();
      const resolved: { key: string; snapshot: LibreGetSearchResult }[] = [];
      for (const row of targetRows) {
        const item = resolveSnapshotAndKey(row);
        if (!item.key || seen.has(item.key)) continue;
        seen.add(item.key);
        resolved.push(item);
      }
      if (resolved.length === 0) return;

      const moving = Boolean(!copyOnly && fromPlaylistId && fromPlaylistId !== toPlaylistId);
      const keySet = new Set(resolved.map((e) => e.key));

      if (toPlaylistId === SYSTEM_FAVORITES_ID) {
        const existingSet = new Set(favoriteItems.map((c) => c.url.toLowerCase()));
        const toAdd = resolved.filter((e) => !existingSet.has(e.key)).map((e) => e.snapshot);
        if (toAdd.length > 0) {
          const nextFavs = [...toAdd, ...favoriteItems];
          saveLibreGetFavorites(nextFavs);
          setFavoriteItems(nextFavs);
        }
        if (moving && fromPlaylistId && fromPlaylistId !== SYSTEM_FAVORITES_ID) {
          toggleLocalTabPlaylistItems('libreget', fromPlaylistId, resolved, false);
        }
      } else {
        if (moving && fromPlaylistId && fromPlaylistId !== SYSTEM_FAVORITES_ID) {
          moveLocalTabPlaylistItems('libreget', fromPlaylistId, toPlaylistId, resolved);
        } else {
          toggleLocalTabPlaylistItems('libreget', toPlaylistId, resolved, true);
        }
        if (moving && fromPlaylistId === SYSTEM_FAVORITES_ID) {
          const nextFavs = favoriteItems.filter((c) => !keySet.has(c.url.toLowerCase()));
          saveLibreGetFavorites(nextFavs);
          setFavoriteItems(nextFavs);
        }
      }

      syncLocalPlaylistsFromStore();
      const toName =
        toNameOverride || tabPlaylists.find((p) => p.id === toPlaylistId)?.name || 'плейлист';
      logUiAction(
        'LibreGet',
        'ok',
        moving ? 'Массовый перенос между плейлистами' : 'Массовое добавление в плейлист',
        `${resolved.length} шт. → «${toName}»`
      );
      onToast(
        moving
          ? `Перенесено в «${toName}»: ${resolved.length} шт.`
          : `Добавлено в «${toName}»: ${resolved.length} шт.`
      );
    },
    [resolveSnapshotAndKey, favoriteItems, syncLocalPlaylistsFromStore, tabPlaylists, onToast]
  );

  const handleBulkCreateAndMovePlaylist = useCallback(
    async (name: string, fromPlaylistId: string | undefined, targetRows: MediaRow[]) => {
      const rec = createLocalTabPlaylist('libreget', name);
      await handleBulkMoveBetweenPlaylists(fromPlaylistId, rec.id, targetRows, false, rec.name);
    },
    [handleBulkMoveBetweenPlaylists]
  );

  const handleBulkRemoveFromPlaylist = useCallback(
    async (fromPlaylistId: string, targetRows: MediaRow[]) => {
      if (!fromPlaylistId || targetRows.length === 0) return;
      const seen = new Set<string>();
      const resolved: { key: string; snapshot: LibreGetSearchResult }[] = [];
      for (const row of targetRows) {
        const item = resolveSnapshotAndKey(row);
        if (!item.key || seen.has(item.key)) continue;
        seen.add(item.key);
        resolved.push(item);
      }
      if (resolved.length === 0) return;

      if (fromPlaylistId === SYSTEM_FAVORITES_ID) {
        const keySet = new Set(resolved.map((e) => e.key));
        const nextFavs = favoriteItems.filter((c) => !keySet.has(c.url.toLowerCase()));
        saveLibreGetFavorites(nextFavs);
        setFavoriteItems(nextFavs);
      } else {
        toggleLocalTabPlaylistItems('libreget', fromPlaylistId, resolved, false);
      }
      syncLocalPlaylistsFromStore();
      const fromName = tabPlaylists.find((p) => p.id === fromPlaylistId)?.name || 'плейлист';
      logUiAction('LibreGet', 'ok', 'Массово убрано из плейлиста', `${resolved.length} шт. из «${fromName}»`);
      onToast(`Убрано из «${fromName}»: ${resolved.length} шт.`);
    },
    [resolveSnapshotAndKey, favoriteItems, syncLocalPlaylistsFromStore, tabPlaylists, onToast]
  );

  const playlistRecordsForPicker = useMemo<PlaylistRecord[]>(
    () =>
      tabPlaylists.map((p, idx) => ({
        id: p.id,
        name: p.name,
        is_system: Boolean(p.is_system || p.id === SYSTEM_FAVORITES_ID),
        revision: 1,
        updated_at: p.createdAt,
        position: idx,
        sort_mode: 'new',
        count: p.itemKeys.length,
      })),
    [tabPlaylists]
  );

  const playlistLinksForPicker = useMemo<Record<string, string[]>>(() => {
    const out: Record<string, string[]> = {};
    for (const p of tabPlaylists) {
      out[p.id] = p.itemKeys.map((k) => k.trim().toLowerCase());
    }
    return out;
  }, [tabPlaylists]);

  const playlistMemberHashes = useMemo(() => {
    const set = new Set<string>();
    for (const p of tabPlaylists) {
      for (const k of p.itemKeys) {
        set.add(k.trim().toLowerCase());
      }
    }
    return set;
  }, [tabPlaylists]);

  const getRowPlayState = useCallback(
    (row: MediaRow): 'playing' | 'paused' | 'idle' => {
      const item = searchLookup.get(row.id);
      if (item && viewMode === 'audio') {
        if (audioPlayer.currentTrack?.url !== item.url) return 'idle';
        return audioPlayer.isPlaying ? 'playing' : 'paused';
      }
      return 'idle';
    },
    [searchLookup, viewMode, audioPlayer.currentTrack?.url, audioPlayer.isPlaying]
  );

  const videoLaunchGuardRef = useRef<{ url: string; ts: number }>({ url: '', ts: 0 });
  const shouldLaunchVideo = useCallback((targetUrl: string): boolean => {
    const key = targetUrl.trim();
    if (!key) return false;
    const now = Date.now();
    if (videoLaunchGuardRef.current.url === key && now - videoLaunchGuardRef.current.ts < 1200) {
      return false;
    }
    videoLaunchGuardRef.current = { url: key, ts: now };
    return true;
  }, []);

  const handleRowAction = useCallback(
    (actionId: string, row: MediaRow) => {
      if (actionId === 'act_add_playlist') {
        setPlaylistPicker({
          row,
          anchor: { x: Math.round(window.innerWidth * 0.45), y: 180 },
        });
        return;
      }

      const searchItem = searchLookup.get(row.id);
      if (searchItem) {
        const isCurrent = audioPlayer.currentTrack?.url === searchItem.url;
        const isPlayingThis = isCurrent && audioPlayer.isPlaying;
        switch (actionId) {
          case 'act_play':
          case 'act_trailer':
            if (viewMode === 'audio') {
              logUiAction(
                'LibreGet',
                'ok',
                isPlayingThis ? 'Пауза аудио по обложке' : 'Запуск аудио по обложке',
                searchItem.title
              );
              if (isCurrent) {
                void audioPlayer.togglePlay();
              } else {
                void audioPlayer.playItem(toQueueItem(searchItem), queueItemsFromSearch);
              }
            } else {
              if (!shouldLaunchVideo(searchItem.url)) break;
              if (videoPlayerMode === 'builtin_browser' && /^https?:\/\//i.test(searchItem.url)) {
                logUiAction('LibreGet', 'ok', 'Запуск видеоклипа во встроенном браузере', searchItem.title);
                void libregetBridge
                  .openInAppBrowser(searchItem.url, searchItem.title)
                  .then(() => onToast(`Открыто во встроенном браузере: ${searchItem.title}`))
                  .catch((err) => onToast(err instanceof Error ? err.message : String(err)));
              } else {
                const effMode = videoPlayerMode === 'external_player' ? 'external_exe' : 'embedded_mpv';
                logUiAction(
                  'LibreGet',
                  'ok',
                  `Запуск видеоклипа (${videoPlayerMode === 'external_player' ? 'внешний плеер' : 'встроенный MPV'})`,
                  searchItem.title
                );
                void libregetBridge
                  .playFile(searchItem.url, undefined, effMode)
                  .then((msg) => onToast(msg || `Открыто: ${searchItem.title}`))
                  .catch((err) => onToast(err instanceof Error ? err.message : String(err)));
              }
            }
            break;
          case 'act_download':
            void handleDownloadSearchResult(searchItem);
            break;
          case 'act_queue_add':
            audioPlayer.addToQueue(toQueueItem(searchItem));
            onToast(`Добавлено в очередь: ${searchItem.title}`);
            break;
          case 'act_tv':
            void onCastUrlToTv(searchItem.url, searchItem.title, searchItem.thumbnail);
            break;
          case 'act_favorite':
          case 'act_like':
            setFavoriteItems(toggleLibreGetFavorite(searchItem));
            break;
          case 'act_remove_list':
          case 'act_delete_disk':
            if (filter === SYSTEM_FAVORITES_ID) {
              setFavoriteItems(toggleLibreGetFavorite(searchItem));
            } else if (activeCustomPlaylistId && searchItem.url) {
              toggleLocalTabPlaylistItem(
                'libreget',
                activeCustomPlaylistId,
                searchItem.url.toLowerCase(),
                false,
                searchItem
              );
              syncLocalPlaylistsFromStore();
              onToast(`Убрано из плейлиста: ${searchItem.title}`);
            }
            break;
          case 'act_copy_magnet':
          case 'act_share':
            handleCopyUrl(searchItem.url);
            break;
          case 'act_open_web':
          case 'act_refresh':
            void runProbeForUrl(searchItem.url, 'ytdlp');
            break;
          default:
            break;
        }
        return;
      }

      const task = taskLookup.get(row.id);
      if (!task) return;
      const playTarget = task.file_path || task.url;
      switch (actionId) {
        case 'act_play':
        case 'act_trailer':
          if (playTarget && task.ext !== 'gallery') {
            if (!shouldLaunchVideo(playTarget)) break;
            if (videoPlayerMode === 'builtin_browser' && /^https?:\/\//i.test(playTarget)) {
              logUiAction('LibreGet', 'ok', 'Запуск задачи во встроенном браузере', task.title);
              void libregetBridge
                .openInAppBrowser(playTarget, task.title)
                .then(() => onToast(`Открыто во встроенном браузере: ${task.title}`))
                .catch((err) => onToast(err instanceof Error ? err.message : String(err)));
            } else {
              const effMode = videoPlayerMode === 'external_player' ? 'external_exe' : 'embedded_mpv';
              logUiAction(
                'LibreGet',
                'ok',
                `Запуск задачи (${videoPlayerMode === 'external_player' ? 'внешний плеер' : 'встроенный MPV'})`,
                task.title
              );
              void libregetBridge
                .playFile(playTarget, undefined, effMode)
                .then((msg) => onToast(msg))
                .catch((err) => onToast(err instanceof Error ? err.message : String(err)));
            }
          }
          break;
        case 'act_favorite':
        case 'act_like':
          setFavoriteItems(toggleLibreGetFavorite(taskToSearchSnapshot(task)));
          break;
        case 'act_pause':
          if (task.status === 'downloading' || task.status === 'queued') {
            void libregetBridge.pauseTask(task.id).then(() => refreshAll());
          } else if (task.status === 'error' || task.status === 'paused') {
            void libregetBridge.retryTask(task.id).then(() => refreshAll());
          }
          break;
        case 'act_download':
        case 'act_readd':
          if (task.status === 'error' || task.status === 'paused') {
            void libregetBridge.retryTask(task.id).then(() => refreshAll());
          }
          break;
        case 'act_tv':
          void handleCastTask(task);
          break;
        case 'act_reveal':
          if (task.file_path || task.output_dir) {
            void libregetBridge.openFolder(task.file_path || task.output_dir);
          }
          break;
        case 'act_delete_disk':
        case 'act_remove_list':
          void libregetBridge
            .removeTask(task.id)
            .then(() => setTasks((prev) => prev.filter((x) => x.id !== task.id)));
          break;
        case 'act_copy_magnet':
        case 'act_share':
          handleCopyUrl(task.url);
          break;
        default:
          break;
      }
    },
    [
      searchLookup,
      taskLookup,
      audioPlayer,
      viewMode,
      queueItemsFromSearch,
      handleDownloadSearchResult,
      onCastUrlToTv,
      handleCopyUrl,
      runProbeForUrl,
      refreshAll,
      handleCastTask,
      onToast,
      videoPlayerMode,
      filter,
      activeCustomPlaylistId,
      syncLocalPlaylistsFromStore,
    ]
  );

  const emptyText = useMemo(() => {
    if (isCatalogView) {
      if (filter === 'search' && isSearching) {
        return `Поиск «${lastSearchQuery}» через ${searchProvider === 'soundcloud' ? 'SoundCloud' : 'YouTube'}…`;
      }
      if (filter === SYSTEM_FAVORITES_ID) {
        return 'В «★ Избранном» пока пусто. Нажимайте звёздочку рядом с клипами или треками.';
      }
      if (activeCustomPlaylistId) {
        return 'В этом плейлисте пока пусто. Нажмите «+ в плейлист» у любого ролика или трека.';
      }
      return 'Ничего не найдено. Выберите подборку сверху или уточните запрос.';
    }
    return `Очередь LibreGet пуста. Мост расширений: ${bridge?.endpoint || 'http://127.0.0.1:18765'}`;
  }, [
    isCatalogView,
    filter,
    activeCustomPlaylistId,
    isSearching,
    lastSearchQuery,
    searchProvider,
    bridge?.endpoint,
  ]);

  return {
    viewMode,
    changeViewMode,
    urlInput,
    setUrlInput,
    toolChoice,
    setToolChoice,
    quality,
    setQuality,
    probing,
    probe,
    setProbe,
    selectedFormatId,
    setSelectedFormatId,
    embedSubs,
    setEmbedSubs,
    tasks,
    filter,
    setFilter,
    taskSearch,
    setTaskSearch,
    searchResults,
    favoriteItems,
    tabPlaylists,
    startupPolicy,
    activePlaylistId,
    playlistPicker,
    setPlaylistPicker,
    playlistRecordsForPicker,
    playlistLinksForPicker,
    playlistMemberHashes,
    handleCreatePlaylist,
    handleRenamePlaylist,
    handleDeletePlaylist,
    handleChangeStartupPolicy,
    handleToggleItemPlaylist,
    handleMoveBetweenPlaylists,
    handleCreateAndAddPlaylist,
    handleBulkMoveBetweenPlaylists,
    handleBulkCreateAndMovePlaylist,
    handleBulkRemoveFromPlaylist,
    isSearching,
    searchProvider,
    setSearchProvider,
    lastSearchQuery,
    inputMode,
    setInputMode,
    mediaCategory,
    setMediaCategory,
    cfg,
    tools,
    bridge,
    installingTool,
    checkingTool,
    toolUpdates,
    showFilters,
    setShowFilters,
    rightTab,
    setRightTab,
    cookieDomain,
    setCookieDomain,
    cookieText,
    setCookieText,
    browserUrl,
    setBrowserUrl,
    counts,
    isCatalogView,
    rows,
    emptyText,
    refreshAll,
    handlePaste,
    handleSearch,
    handleDownloadQueueItem,
    runProbeForUrl,
    handleProbe,
    handleStartDownload,
    handleInstallTool,
    handleCheckToolUpdate,
    handleToggleBridge,
    handleExportExtension,
    handleImportCookies,
    handleOpenInAppBrowser,
    handleCopyUrl,
    getRowPlayState,
    handleRowAction,
    videoPlayerMode,
    setVideoPlayerMode,
  };
}

export type LibreGetWorkspaceController = ReturnType<typeof useLibreGetWorkspace>;

