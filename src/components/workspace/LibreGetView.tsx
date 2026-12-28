import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { libregetBridge } from '../../api/libregetBridge';
import { tauriBridge } from '../../api/tauriBridge';
import type { LibreGetAudioController, LibreGetQueueItem } from '../../hooks/useLibreGetAudioPlayer';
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
} from '../../types/libreget';
import { ArgusIcon } from '../ArgusIcon';
import { readTabState, writeTabState } from '../../utils/tabStateStore';
import { addSearchHistory } from '../../utils/searchHistoryStore';
import {
  LIBREGET_FAVORITES_EVENT,
  loadLibreGetFavorites,
  toggleLibreGetFavorite,
} from '../../utils/libregetFavoritesStore';
import { LibreGetPlayerBar } from './LibreGetPlayerBar';
import { LibreGetRightPanel, type LibreGetRightTab } from './LibreGetRightPanel';
import type { MusicPlayerPosition } from './MusicDeckBar';
import { GaugeTile, MetricTile } from './TopStatusWidgets';
import { ModuleVpnToggle } from './ModuleVpnToggle';
import { RowSizeSliders } from '../table/RowSizeSliders';
import type { RowViewMode } from '../../types/tableV2';
import {
  clampExpandedHeaderScalePct,
  clampExpandedPosterPx,
  DEFAULT_EXPANDED_HEADER_SCALE_PCT,
  DEFAULT_EXPANDED_POSTER_PX,
} from '../../utils/mediaText';
import { logUiAction } from '../../utils/activityLogger';

interface LibreGetViewProps {
  audioPlayer: LibreGetAudioController;
  onToast: (msg: string) => void;
  onCastUrlToTv: (url: string, title: string, thumbUrl?: string) => Promise<void>;
}

const QUALITY_OPTIONS: { id: LibreGetQualityPreset; label: string }[] = [
  { id: 'best', label: 'Лучшее видео (MP4)' },
  { id: '2160p', label: '4K · 2160p' },
  { id: '1080p', label: 'Full HD · 1080p' },
  { id: '720p', label: 'HD · 720p' },
  { id: '480p', label: 'SD · 480p' },
  { id: 'audio_mp3', label: 'Аудио · MP3 320' },
  { id: 'audio_m4a', label: 'Аудио · M4A AAC' },
  { id: 'audio_opus', label: 'Аудио · Opus' },
  { id: 'gallery', label: 'Галерея (gallery-dl)' },
];

const AUDIO_PRESETS = [
  { label: 'Топ русские', query: 'русские хиты 2025 2026', cat: 'music' as const },
  { label: 'Топ зарубеж.', query: 'top global hits music', cat: 'music' as const },
  { label: 'Новинки РФ', query: 'новые русские песни', cat: 'music' as const },
  { label: 'Рок', query: 'русский рок лучшие', cat: 'music' as const },
  { label: 'Спорт', query: 'workout remix hits', cat: 'music' as const },
  { label: 'Lo-Fi', query: 'lofi chill beats', cat: 'music' as const },
  { label: 'Саундтреки', query: 'лучшие саундтреки из фильмов', cat: 'music' as const },
  { label: 'Подкасты', query: 'русские подкасты интервью', cat: 'all' as const },
];

const VIDEO_PRESETS = [
  { label: 'Все', cat: 'all' as const, query: '' },
  { label: 'Клипы', cat: 'clips' as const, query: 'русские клипы 4k' },
  { label: 'Фильмы', cat: 'movies' as const, query: 'новые фильмы трейлер' },
  { label: 'Трейлеры', cat: 'movies' as const, query: 'официальный трейлер 2026' },
  { label: 'Подкасты', cat: 'all' as const, query: 'русские подкасты интервью видео' },
];

type LibreGetViewMode = 'audio' | 'video';
type QueueFilter = 'all' | 'active' | 'done' | 'error' | 'search' | 'favorites';

function formatBytesMb(bytes: number): string {
  if (!bytes || bytes <= 0) return '—';
  const mb = bytes / (1024 * 1024);
  if (mb >= 1024) return `${(mb / 1024).toFixed(2)} ГБ`;
  return `${mb.toFixed(1)} МБ`;
}

function statusBadge(status: string): { label: string; color: string; bg: string } {
  switch (status) {
    case 'done':
      return { label: 'Готово', color: 'var(--emerald)', bg: 'rgba(52,211,153,0.12)' };
    case 'downloading':
    case 'queued':
      return { label: status === 'queued' ? 'Очередь' : 'Качается', color: 'var(--accent)', bg: 'rgba(var(--accent-rgb),0.14)' };
    case 'paused':
      return { label: 'Пауза', color: 'var(--amber)', bg: 'rgba(245,158,11,0.12)' };
    case 'error':
      return { label: 'Ошибка', color: 'var(--rose)', bg: 'rgba(251,113,133,0.12)' };
    default:
      return { label: status, color: 'var(--text-muted)', bg: 'var(--bg-input)' };
  }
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
  rightOpen: boolean;
  rightTab: LibreGetRightTab;
  rowHeightPx?: number;
  widthScalePct?: number;
  rowViewMode?: RowViewMode;
  expandedPosterPx?: number;
  expandedHeaderScalePct?: number;
  expandedShowDesc?: boolean;
}

export const LibreGetView: React.FC<LibreGetViewProps> = ({ audioPlayer, onToast, onCastUrlToTv }) => {
  const initState = useMemo(
    () =>
      readTabState<LibreGetPersistedState>('libreget', {
        urlInput: '',
        toolChoice: 'auto',
        filter: 'all',
        taskSearch: '',
        searchResults: [],
        searchProvider: 'auto',
        lastSearchQuery: '',
        inputMode: 'search',
        mediaCategory: 'all',
        rightOpen: true,
        rightTab: 'probe',
      }),
    []
  );
  // Default mode: 'audio' (per user request; persisted portably in localStorage)
  const [viewMode, setViewMode] = useState<LibreGetViewMode>(() => {
    try {
      return localStorage.getItem('asrx.libreget_view_mode') === 'video' ? 'video' : 'audio';
    } catch {
      return 'audio';
    }
  });
  const [playerPos, setPlayerPos] = useState<MusicPlayerPosition>(() => {
    try {
      return localStorage.getItem('asrx.music_player_position') === 'top' ? 'top' : 'bottom';
    } catch {
      return 'bottom';
    }
  });

  const [urlInput, setUrlInput] = useState(initState.urlInput);
  const [toolChoice, setToolChoice] = useState<LibreGetToolChoice>(initState.toolChoice);
  const [quality, setQuality] = useState<LibreGetQualityPreset>('audio_mp3');
  const [probing, setProbing] = useState(false);
  const [probe, setProbe] = useState<LibreGetProbeResult | null>(null);
  const [selectedFormatId, setSelectedFormatId] = useState<string>('');
  const [embedSubs, setEmbedSubs] = useState(false);

  const [tasks, setTasks] = useState<LibreGetTask[]>([]);
  const [filter, setFilter] = useState<QueueFilter>(initState.filter);
  const [taskSearch, setTaskSearch] = useState(initState.taskSearch);

  const [searchResults, setSearchResults] = useState<LibreGetSearchResult[]>(initState.searchResults);
  const [favoriteItems, setFavoriteItems] = useState<LibreGetSearchResult[]>(() => loadLibreGetFavorites());
  const [isSearching, setIsSearching] = useState(false);
  const [searchProvider, setSearchProvider] = useState<'auto' | 'youtube' | 'soundcloud'>(initState.searchProvider);
  const [lastSearchQuery, setLastSearchQuery] = useState(initState.lastSearchQuery);
  const [inputMode, setInputMode] = useState<'search' | 'url'>(initState.inputMode);
  const [mediaCategory, setMediaCategory] = useState<'all' | 'clips' | 'music' | 'movies'>(initState.mediaCategory);

  const [cfg, setCfg] = useState<LibreGetConfig | null>(null);
  const [tools, setTools] = useState<LibreGetToolsStatus | null>(null);
  const [bridge, setBridge] = useState<LibreGetBridgeStatus | null>(null);
  const [installingTool, setInstallingTool] = useState<string | null>(null);
  const [checkingTool, setCheckingTool] = useState<string | null>(null);
  const [toolUpdates, setToolUpdates] = useState<Partial<Record<'ytdlp' | 'gallerydl', LibreGetToolUpdateInfo>>>({});

  const [showFilters, setShowFilters] = useState(false);
  const [showRowSizing, setShowRowSizing] = useState(false);
  const [showMore, setShowMore] = useState(false);
  const [showSettings, setShowSettings] = useState(false);
  const [rightOpen, setRightOpen] = useState(() =>
    typeof window !== 'undefined' && window.innerWidth < 960 ? false : initState.rightOpen
  );
  const [rightTab, setRightTab] = useState<LibreGetRightTab>(initState.rightTab);
  const [rowHeightPx, setRowHeightPx] = useState<number | undefined>(initState.rowHeightPx);
  const [widthScalePct, setWidthScalePct] = useState<number>(initState.widthScalePct ?? 100);
  const [rowViewMode, setRowViewMode] = useState<RowViewMode>(
    initState.rowViewMode === 'expanded_poster' ? 'expanded_poster' : 'compact'
  );
  const [expandedPosterPx, setExpandedPosterPx] = useState<number>(
    clampExpandedPosterPx(initState.expandedPosterPx)
  );
  const [expandedHeaderScalePct, setExpandedHeaderScalePct] = useState<number>(
    clampExpandedHeaderScalePct(initState.expandedHeaderScalePct)
  );
  const [expandedShowDesc, setExpandedShowDesc] = useState<boolean>(initState.expandedShowDesc ?? true);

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
      rightOpen,
      rightTab,
      rowHeightPx,
      widthScalePct: widthScalePct === 100 ? undefined : widthScalePct,
      rowViewMode: rowViewMode === 'compact' ? undefined : rowViewMode,
      expandedPosterPx: expandedPosterPx === DEFAULT_EXPANDED_POSTER_PX ? undefined : expandedPosterPx,
      expandedHeaderScalePct:
        expandedHeaderScalePct === DEFAULT_EXPANDED_HEADER_SCALE_PCT ? undefined : expandedHeaderScalePct,
      expandedShowDesc: expandedShowDesc ? undefined : false,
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
    rightOpen,
    rightTab,
    rowHeightPx,
    widthScalePct,
    rowViewMode,
    expandedPosterPx,
    expandedHeaderScalePct,
    expandedShowDesc,
  ]);
  const [cookieDomain, setCookieDomain] = useState('');
  const [cookieText, setCookieText] = useState('');
  const [browserUrl, setBrowserUrl] = useState('https://www.youtube.com');

  const moreRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const onPos = (e: Event) => {
      const p = (e as CustomEvent<string>).detail;
      if (p === 'top' || p === 'bottom') setPlayerPos(p);
    };
    window.addEventListener('asrx:music-player-position', onPos);
    return () => window.removeEventListener('asrx:music-player-position', onPos);
  }, []);

  useEffect(() => {
    const syncFavs = () => setFavoriteItems(loadLibreGetFavorites());
    window.addEventListener(LIBREGET_FAVORITES_EVENT, syncFavs);
    return () => window.removeEventListener(LIBREGET_FAVORITES_EVENT, syncFavs);
  }, []);

  useEffect(() => {
    if (!showMore) return;
    const onDown = (e: MouseEvent) => {
      if (moreRef.current && !moreRef.current.contains(e.target as Node)) setShowMore(false);
    };
    window.addEventListener('mousedown', onDown);
    return () => window.removeEventListener('mousedown', onDown);
  }, [showMore]);

  const changeViewMode = (mode: LibreGetViewMode) => {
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
  };

  const changePlayerPos = (pos: MusicPlayerPosition) => {
    setPlayerPos(pos);
    try {
      localStorage.setItem('asrx.music_player_position', pos);
    } catch {
      // ignore
    }
    window.dispatchEvent(new CustomEvent('asrx:music-player-position', { detail: pos }));
  };

  const refreshAll = useCallback(async () => {
    try {
      const [c, t, b, list] = await Promise.all([
        libregetBridge.getConfig(),
        libregetBridge.toolsStatus(),
        libregetBridge.bridgeStatus(),
        libregetBridge.listTasks(),
      ]);
      setCfg(c);
      setQuality((c.default_quality as LibreGetQualityPreset) || (viewMode === 'audio' ? 'audio_mp3' : 'best'));
      setEmbedSubs(Boolean(c.embed_subs));
      setTools(t);
      setBridge(b);
      setTasks(list);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  }, [onToast, viewMode]);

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

  const handlePaste = async () => {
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
  };

  const handleSearch = async (queryOverride?: string, categoryOverride?: 'all' | 'clips' | 'music' | 'movies') => {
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
  };

  const handleDownloadSearchResult = async (item: LibreGetSearchResult) => {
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
  };

  const handleDownloadQueueItem = async (item: LibreGetQueueItem) => {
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
  };

  const runProbeForUrl = async (targetUrl: string, forcedTool: LibreGetToolChoice = toolChoice) => {
    setUrlInput(targetUrl);
    setProbing(true);
    setProbe(null);
    setSelectedFormatId('');
    setRightOpen(true);
    setRightTab('probe');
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
  };

  const handleProbe = async () => {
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
  };

  const handleStartDownload = async (opts?: { useProbe?: boolean }) => {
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
  };

  const handleInstallTool = async (id: 'ytdlp' | 'gallerydl') => {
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
  };

  const handleCheckToolUpdate = async (id: 'ytdlp' | 'gallerydl') => {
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
  };

  const handleSaveConfig = async (nextCfg: LibreGetConfig) => {
    try {
      const saved = await libregetBridge.saveConfig(nextCfg);
      setCfg(saved);
      const [t, b] = await Promise.all([libregetBridge.toolsStatus(), libregetBridge.bridgeStatus()]);
      setTools(t);
      setBridge(b);
      onToast('Настройки LibreGet сохранены');
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleToggleBridge = async () => {
    if (!bridge) return;
    try {
      const next = await libregetBridge.toggleBridge(!bridge.running);
      setBridge(next);
      setCfg((c) => (c ? { ...c, bridge_enabled: next.running } : c));
      onToast(next.running ? `Мост браузера запущен (${next.endpoint})` : 'Мост браузера остановлен');
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleExportExtension = async () => {
    try {
      const dir = await libregetBridge.exportExtension(true);
      onToast(`Расширение сохранено в ${dir}`);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleImportCookies = async () => {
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
  };

  const handleOpenInAppBrowser = async () => {
    const target = urlInput.trim().startsWith('http') ? urlInput.trim() : browserUrl;
    try {
      await libregetBridge.openInAppBrowser(target);
      onToast('Открыт встроенный браузер (кнопка «⬇ В LibreGet» активна на странице)');
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleCastTask = async (task: LibreGetTask) => {
    if (!task.file_path) return;
    try {
      const lanUrl = await libregetBridge.getLanUrl(task.file_path);
      await onCastUrlToTv(lanUrl, task.title, task.thumb_url || undefined);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleCopyUrl = (url: string) => {
    if (navigator.clipboard) void navigator.clipboard.writeText(url);
    onToast('Ссылка скопирована');
  };

  const favoriteUrlSet = useMemo(() => new Set(favoriteItems.map((c) => c.url)), [favoriteItems]);

  const activeCatalogList = filter === 'favorites' ? favoriteItems : searchResults;
  const isCatalogView = filter === 'search' || filter === 'favorites';

  const queueItemsFromSearch = useMemo(() => activeCatalogList.map(toQueueItem), [activeCatalogList]);

  const visibleTasks = useMemo(() => {
    const q = taskSearch.trim().toLowerCase();
    return tasks.filter((t) => {
      if (filter === 'active' && t.status !== 'downloading' && t.status !== 'queued' && t.status !== 'paused') return false;
      if (filter === 'done' && t.status !== 'done') return false;
      if (filter === 'error' && t.status !== 'error') return false;
      if (q && !t.title.toLowerCase().includes(q) && !t.url.toLowerCase().includes(q) && !t.extractor.toLowerCase().includes(q)) {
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

  // STRICT USER RULE: Audio player bar is ONLY rendered in 'audio' mode (hidden in 'video' mode)
  const playerNode =
    viewMode === 'audio' ? (
      <LibreGetPlayerBar
        player={audioPlayer}
        placement={playerPos}
        queueOpen={rightOpen && rightTab === 'queue'}
        onChangePlacement={changePlayerPos}
        onOpenQueue={() => {
          setRightOpen(true);
          setRightTab('queue');
        }}
        onDownloadItem={(item) => void handleDownloadQueueItem(item)}
        onCastItem={(item) => void onCastUrlToTv(item.url, item.title, item.thumb_url)}
        onOpenInMpv={(item) =>
          void libregetBridge
            .playFile(item.url)
            .then(() => onToast(`Открыто в mpv: ${item.title}`))
            .catch((err) => onToast(err instanceof Error ? err.message : String(err)))
        }
        onCopyUrl={handleCopyUrl}
      />
    ) : null;

  return (
    <div style={{ display: 'flex', flex: 1, minHeight: 0, overflow: 'hidden', background: 'var(--bg-table)' }}>
      {/* CENTER COLUMN: owns player (audio mode only) + 62px status + header + tabs/chips + table */}
      <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
        {viewMode === 'audio' && playerPos === 'top' && playerNode}

        {/* Unified 62px Status Bar (.z4-bar) */}
        <div
          className="z4-bar"
          style={{
            height: 62,
            minHeight: 62,
            padding: '5px 10px',
            gap: 6,
            alignItems: 'center',
            overflowX: 'auto',
            overflowY: 'hidden',
          }}
        >
          {viewMode === 'audio' ? (
            <GaugeTile
              label="Аудиопоток"
              value={
                audioPlayer.queue.length > 0
                  ? `${audioPlayer.currentIndex + 1}/${audioPlayer.queue.length}`
                  : 'Готов'
              }
              pct={
                audioPlayer.durationSec > 0
                  ? (audioPlayer.progressSec / audioPlayer.durationSec) * 100
                  : audioPlayer.isPlaying
                    ? 100
                    : 0
              }
              color="var(--accent)"
            />
          ) : (
            <GaugeTile
              label="Очередь"
              value={`${counts.avgPct}%`}
              pct={counts.avgPct}
              color="var(--accent)"
            />
          )}
          <MetricTile label="Задачи" value={`${counts.active} / ${counts.all}`} tone={counts.active > 0 ? 'accent' : 'default'} />
          <ModuleVpnToggle module="libreget" compact onToast={onToast} />

          {/* Interactive Engines Status Card */}
          <div
            style={{
              background: 'rgba(255, 255, 255, 0.025)',
              border: '1px solid var(--border-soft)',
              borderRadius: 6,
              padding: '5px 9px',
              display: 'flex',
              flexDirection: 'column',
              justifyContent: 'space-between',
              height: 52,
              minWidth: 162,
              flexShrink: 0,
              boxSizing: 'border-box',
            }}
          >
            <span style={{ fontSize: 10, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>Движки (клик — проверка)</span>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: 11.2, fontWeight: 600 }}>
              {tools ? (
                (['ytdlp', 'gallerydl'] as const).map((tid) => {
                  const found = tid === 'ytdlp' ? tools.ytdlp_found : tools.gallerydl_found;
                  const path = tid === 'ytdlp' ? tools.ytdlp_path : tools.gallerydl_path;
                  const shortLbl = tid === 'ytdlp' ? 'yt' : 'gal';
                  const upd = toolUpdates[tid];
                  const isBusy = installingTool === tid || checkingTool === tid;
                  const canUpdate = Boolean(upd?.update_available);
                  return (
                    <button
                      key={tid}
                      type="button"
                      className="mono"
                      disabled={isBusy}
                      onClick={() => (!found || canUpdate ? void handleInstallTool(tid) : void handleCheckToolUpdate(tid))}
                      title={
                        !found
                          ? `Установить ${tid}`
                          : upd
                            ? `${upd.note}\n${path}`
                            : `${path}\nКлик — проверить обновление`
                      }
                      style={{
                        background: 'none',
                        border: 'none',
                        padding: 0,
                        cursor: 'pointer',
                        color: !found || canUpdate ? 'var(--amber)' : 'var(--emerald)',
                        fontSize: 11.5,
                        fontWeight: 600,
                      }}
                    >
                      {isBusy ? `${shortLbl}…` : !found ? `${shortLbl} ↓` : canUpdate ? `${shortLbl} ↑` : `${shortLbl} ✓`}
                    </button>
                  );
                })
              ) : (
                <span style={{ color: 'var(--text-dim)' }}>—</span>
              )}
              <span
                className="mono"
                style={{ color: tools?.ffmpeg_found ? 'var(--emerald)' : 'var(--text-dim)', fontSize: 11.5 }}
                title={tools?.ffmpeg_found ? tools.ffmpeg_path : 'ffmpeg нужен для склейки 4K/MP3 и ТВ'}
              >
                ff {tools?.ffmpeg_found ? '✓' : '—'}
              </span>
            </div>
          </div>

          <button
            type="button"
            onClick={() => void handleToggleBridge()}
            title={bridge?.endpoint || 'HTTP-мост для перехвата из браузера'}
            style={{
              background: 'rgba(255, 255, 255, 0.025)',
              border: '1px solid var(--border-soft)',
              borderRadius: 6,
              padding: '5px 9px',
              display: 'flex',
              flexDirection: 'column',
              justifyContent: 'space-between',
              height: 52,
              minWidth: 122,
              flexShrink: 0,
              cursor: 'pointer',
              textAlign: 'left',
              boxSizing: 'border-box',
            }}
          >
            <span style={{ fontSize: 10, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>Мост браузера</span>
            <span
              className="mono tnum"
              style={{ fontSize: 12.2, fontWeight: 600, color: bridge?.running ? 'var(--emerald)' : 'var(--text-muted)', whiteSpace: 'nowrap' }}
            >
              {bridge?.running ? `● :${bridge.port}` : `○ :${bridge?.port ?? 18765}`}
              {bridge && bridge.received_count > 0 ? ` (${bridge.received_count})` : ''}
            </span>
          </button>

          <MetricTile
            label="Прокси"
            value={cfg?.prefer_proxy === false ? 'Прямое' : 'AWG/Tor'}
            tone={cfg?.prefer_proxy === false ? 'default' : 'emerald'}
          />

          <div style={{ flex: 1, minWidth: 8 }} />
          <span style={{ fontSize: 10.5, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>
            ● LibreGet · 1800+
          </span>
        </div>

        {/* Compact Header */}
        <div
          style={{
            background: 'var(--bg-surface)',
            borderBottom: '1px solid var(--border)',
            padding: '6px 10px',
            display: 'flex',
            flexDirection: 'column',
            gap: 5,
            flexShrink: 0,
          }}
        >
          {/* Row 1: Audio/Video + Search/URL + Input + Filters + Browser + More */}
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
            <div className="seg-row" style={{ width: 'auto', flexShrink: 0 }}>
              <button
                type="button"
                className={`seg-btn${viewMode === 'audio' ? ' active' : ''}`}
                style={{ padding: '0 9px' }}
                onClick={() => changeViewMode('audio')}
              >
                Аудио
              </button>
              <button
                type="button"
                className={`seg-btn${viewMode === 'video' ? ' active' : ''}`}
                style={{ padding: '0 9px' }}
                onClick={() => changeViewMode('video')}
              >
                Видео
              </button>
            </div>

            <div className="seg-row" style={{ width: 'auto', flexShrink: 0 }}>
              <button
                type="button"
                className={`seg-btn${inputMode === 'search' ? ' active' : ''}`}
                style={{ padding: '0 8px', fontSize: 11 }}
                onClick={() => setInputMode('search')}
              >
                Поиск
              </button>
              <button
                type="button"
                className={`seg-btn${inputMode === 'url' ? ' active' : ''}`}
                style={{ padding: '0 8px', fontSize: 11 }}
                onClick={() => setInputMode('url')}
              >
                URL
              </button>
            </div>

            <form
              onSubmit={(e) => {
                e.preventDefault();
                const trimmed = urlInput.trim();
                if (inputMode === 'url' || /^https?:\/\//i.test(trimmed)) {
                  void handleStartDownload();
                } else {
                  void handleSearch();
                }
              }}
              style={{ flex: '1 1 200px', minWidth: 180, display: 'flex', alignItems: 'center', gap: 4 }}
            >
              <div className="search-box" style={{ flex: 1 }}>
                <span className="search-ico" style={{ left: 9 }}>
                  <ArgusIcon name="search" size={13} />
                </span>
                <input
                  className="argus-inp"
                  style={{ width: '100%', paddingLeft: 28, paddingRight: 10, height: 26 }}
                  value={urlInput}
                  onChange={(e) => {
                    const v = e.target.value;
                    setUrlInput(v);
                    if (/^https?:\/\//i.test(v.trim())) setInputMode('url');
                  }}
                  placeholder={
                    inputMode === 'url'
                      ? 'Вставьте URL видео, плейлиста или галереи…'
                      : 'Введите название клипа, фильма или трека…'
                  }
                />
              </div>
              <button type="button" className="argus-btn xs" style={{ height: 26 }} onClick={() => void handlePaste()} title="Вставить из буфера">
                <ArgusIcon name="copy" size={12} />
              </button>
              <button
                type="submit"
                className="argus-btn xs primary"
                style={{ height: 26 }}
                disabled={isSearching || probing}
              >
                {inputMode === 'url' ? 'Скачать' : isSearching ? '…' : 'Найти'}
              </button>
            </form>

            <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexShrink: 0 }}>
              <button
                type="button"
                className={`argus-btn xs${showRowSizing || rowViewMode === 'expanded_poster' ? ' accent' : ''}`}
                style={{ height: 26 }}
                onClick={() => setShowRowSizing((v) => !v)}
                title="Вид строк (Компактный / Расширенный с постером), размер и масштаб LibreGet"
              >
                <ArgusIcon name="sliders" size={11} />
                <span>{rowViewMode === 'expanded_poster' ? 'Вид: Постеры' : 'Строки'}</span>
              </button>
              <button
                type="button"
                className={`argus-btn xs${showFilters ? ' accent' : ''}`}
                style={{ height: 26 }}
                onClick={() => setShowFilters((v) => !v)}
              >
                Фильтры ▾
              </button>
              <button
                type="button"
                className="argus-btn xs"
                style={{ height: 26 }}
                onClick={() => void handleOpenInAppBrowser()}
                title="Открыть встроенный браузер с кнопкой «⬇ В LibreGet»"
              >
                <ArgusIcon name="globe" size={12} />
                <span>Браузер</span>
              </button>
              <div ref={moreRef} style={{ position: 'relative' }}>
                <button
                  type="button"
                  className={`argus-btn xs${showMore || showSettings ? ' accent' : ''}`}
                  style={{ height: 26 }}
                  onClick={() => setShowMore((v) => !v)}
                >
                  Ещё ▾
                </button>
                {showMore && (
                  <div
                    className="vt-ctx-menu"
                    style={{
                      position: 'absolute',
                      right: 0,
                      top: 'calc(100% + 5px)',
                      minWidth: 224,
                      padding: 6,
                      display: 'flex',
                      flexDirection: 'column',
                      gap: 2,
                      zIndex: 70,
                    }}
                  >
                    <button type="button" className="vt-ctx-item" onClick={() => { setShowMore(false); void handleProbe(); }}>
                      <ArgusIcon name="info" size={13} />
                      <span>Проверить URL (Форматы)</span>
                    </button>
                    <button type="button" className="vt-ctx-item" onClick={() => { setShowMore(false); void handleStartDownload(); }}>
                      <ArgusIcon name="libreget" size={13} />
                      <span>Скачать URL в очередь</span>
                    </button>
                    <div className="vt-ctx-sep" />
                    <button
                      type="button"
                      className="vt-ctx-item"
                      onClick={() => {
                        setShowMore(false);
                        setShowSettings((v) => !v);
                      }}
                    >
                      <ArgusIcon name="sliders" size={13} />
                      <span>Настройки LibreGet</span>
                    </button>
                    <button
                      type="button"
                      className="vt-ctx-item"
                      onClick={() => {
                        setShowMore(false);
                        setRightOpen(true);
                        setRightTab('bridge');
                      }}
                    >
                      <ArgusIcon name="layers" size={13} />
                      <span>Расширение и Cookies</span>
                    </button>
                    <button
                      type="button"
                      className="vt-ctx-item"
                      onClick={() => {
                        setShowMore(false);
                        setRightOpen((v) => !v);
                      }}
                    >
                      <ArgusIcon name="layout" size={13} />
                      <span>{rightOpen ? 'Скрыть панель справа' : 'Показать панель справа'}</span>
                    </button>
                    <div className="vt-ctx-sep" />
                    <button
                      type="button"
                      className="vt-ctx-item"
                      onClick={() => {
                        setShowMore(false);
                        void libregetBridge.openFolder(cfg?.save_dir || tools?.save_dir).catch(() => undefined);
                      }}
                    >
                      <ArgusIcon name="folder" size={13} />
                      <span>Открыть папку LibreGet</span>
                    </button>
                    {counts.done + counts.error > 0 && (
                      <button
                        type="button"
                        className="vt-ctx-item"
                        onClick={() => {
                          setShowMore(false);
                          void libregetBridge.clearCompleted().then(() => refreshAll());
                        }}
                      >
                        <ArgusIcon name="trash" size={13} />
                        <span>Очистить готовые</span>
                      </button>
                    )}
                  </div>
                )}
              </div>
            </div>
          </div>

          {showRowSizing && (
            <RowSizeSliders
              compact
              scopeLabel="LibreGet"
              rowHeightPx={rowHeightPx ?? 38}
              defaultRowHeightPx={38}
              isCustomHeight={rowHeightPx !== undefined}
              widthScalePct={widthScalePct}
              rowViewMode={rowViewMode}
              expandedPosterPx={expandedPosterPx}
              expandedHeaderScalePct={expandedHeaderScalePct}
              expandedShowDesc={expandedShowDesc}
              descCheckboxLabel="Показывать канал, статистику и детали"
              onChangeRowViewMode={setRowViewMode}
              onChangeExpandedPosterPx={setExpandedPosterPx}
              onChangeExpandedHeaderScalePct={setExpandedHeaderScalePct}
              onChangeExpandedShowDesc={setExpandedShowDesc}
              onChangeRowHeight={(px) => setRowHeightPx(px)}
              onResetRowHeight={() => setRowHeightPx(undefined)}
              onChangeWidthScale={(pct) => setWidthScalePct(pct)}
              onResetWidthScale={() => setWidthScalePct(100)}
            />
          )}

          {/* Expandable Filters Bar */}
          {showFilters && (
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 8,
                flexWrap: 'wrap',
                padding: '6px 8px',
                borderRadius: 5,
                background: 'var(--bg-chrome)',
                border: '1px solid var(--border-soft)',
                fontSize: 11.2,
              }}
            >
              <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, color: 'var(--text-muted)' }}>
                Источник:
                <select
                  className="argus-select"
                  value={searchProvider}
                  onChange={(e) => setSearchProvider(e.target.value as 'auto' | 'youtube' | 'soundcloud')}
                >
                  <option value="auto">Все (YT + SC)</option>
                  <option value="youtube">YouTube</option>
                  <option value="soundcloud">SoundCloud</option>
                </select>
              </label>
              <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, color: 'var(--text-muted)' }}>
                Движок:
                <select
                  className="argus-select"
                  value={toolChoice}
                  onChange={(e) => setToolChoice(e.target.value as LibreGetToolChoice)}
                >
                  <option value="auto">Авто (yt-dlp / gallery-dl)</option>
                  <option value="ytdlp">yt-dlp</option>
                  <option value="gallerydl">gallery-dl</option>
                </select>
              </label>
              <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, color: 'var(--text-muted)' }}>
                Качество:
                <select
                  className="argus-select"
                  value={quality}
                  onChange={(e) => setQuality(e.target.value as LibreGetQualityPreset)}
                >
                  {QUALITY_OPTIONS.map((q) => (
                    <option key={q.id} value={q.id}>
                      {q.label}
                    </option>
                  ))}
                </select>
              </label>
              <button
                type="button"
                className="argus-btn xs"
                style={{ marginLeft: 'auto' }}
                onClick={() => void handleProbe()}
              >
                Проверить URL
              </button>
            </div>
          )}

          {/* Expandable Settings Drawer (all checkboxes & paths preserved!) */}
          {showSettings && cfg && (
            <div
              style={{
                padding: '8px 10px',
                borderRadius: 5,
                background: 'var(--bg-chrome)',
                border: '1px solid rgba(var(--accent-rgb), 0.35)',
                display: 'flex',
                flexDirection: 'column',
                gap: 7,
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                <span style={{ fontSize: 11.2, color: 'var(--text-muted)' }}>Папка загрузок:</span>
                <input
                  type="text"
                  className="argus-inp"
                  style={{ flex: '1 1 220px', height: 25 }}
                  value={cfg.save_dir}
                  onChange={(e) => setCfg({ ...cfg, save_dir: e.target.value })}
                  placeholder={tools?.save_dir || 'UserData/Downloads/LibreGet'}
                />
                <button
                  type="button"
                  className="argus-btn xs"
                  onClick={() =>
                    void libregetBridge.pickFolder().then((picked) => {
                      if (picked) setCfg({ ...cfg, save_dir: picked });
                    })
                  }
                >
                  Обзор…
                </button>
                <button
                  type="button"
                  className="argus-btn xs"
                  onClick={() => void libregetBridge.openFolder(cfg.save_dir || tools?.save_dir)}
                >
                  Открыть
                </button>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: 12, flexWrap: 'wrap', fontSize: 11.5 }}>
                <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, cursor: 'pointer' }}>
                  <input
                    type="checkbox"
                    checked={cfg.subfolders_by_type}
                    onChange={(e) => setCfg({ ...cfg, subfolders_by_type: e.target.checked })}
                  />
                  Подпапки (Video / Audio / Galleries)
                </label>
                <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, cursor: 'pointer' }}>
                  <input
                    type="checkbox"
                    checked={cfg.prefer_proxy}
                    onChange={(e) => setCfg({ ...cfg, prefer_proxy: e.target.checked })}
                  />
                  Прокси AWG / Tor
                </label>
                <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, cursor: 'pointer' }}>
                  <input
                    type="checkbox"
                    checked={cfg.dedup_archive}
                    onChange={(e) => setCfg({ ...cfg, dedup_archive: e.target.checked })}
                  />
                  Помнить скачанные ссылки
                </label>
                <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, cursor: 'pointer' }}>
                  <input
                    type="checkbox"
                    checked={cfg.expose_to_lampa_dlna}
                    onChange={(e) => setCfg({ ...cfg, expose_to_lampa_dlna: e.target.checked })}
                  />
                  Отдавать в Lampa ТВ и DLNA
                </label>
                <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
                  Порт:
                  <input
                    type="number"
                    className="argus-inp"
                    style={{ width: 68, height: 23 }}
                    value={cfg.bridge_port}
                    onChange={(e) => setCfg({ ...cfg, bridge_port: Number(e.target.value) || 18765 })}
                  />
                </label>
                <button
                  type="button"
                  className="argus-btn xs primary"
                  style={{ marginLeft: 'auto' }}
                  onClick={() => void handleSaveConfig({ ...cfg, default_quality: quality, embed_subs: embedSubs })}
                >
                  Сохранить
                </button>
              </div>
            </div>
          )}

          {/* Row 2: Queue Tabs + Preset Chips + Task Filter */}
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6, flexWrap: 'wrap' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
              {(searchResults.length > 0 || isSearching || filter === 'search') && (
                <button
                  type="button"
                  className={`argus-btn xs${filter === 'search' ? ' accent' : ''}`}
                  onClick={() => setFilter('search')}
                >
                  <ArgusIcon name="search" size={11} />
                  {isSearching ? 'Поиск…' : `Результаты (${searchResults.length})`}
                </button>
              )}
              {(
                [
                  ['all', `Все (${counts.all})`],
                  ['favorites', `★ Избранное (${favoriteItems.length})`],
                  ['active', `Активные (${counts.active})`],
                  ['done', `Готовые (${counts.done})`],
                  ['error', `Ошибки (${counts.error})`],
                ] as [QueueFilter, string][]
              ).map(([fid, flabel]) => (
                <button
                  key={fid}
                  type="button"
                  className={`argus-btn xs${filter === fid ? ' accent' : ''}`}
                  onClick={() => setFilter(fid)}
                >
                  {flabel}
                </button>
              ))}
            </div>

            <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
              {(viewMode === 'audio' ? AUDIO_PRESETS : VIDEO_PRESETS).map((preset) => (
                <button
                  key={preset.label}
                  type="button"
                  className={`argus-btn xs${
                    (preset.query && lastSearchQuery === preset.query) || (!preset.query && mediaCategory === preset.cat)
                      ? ' accent'
                      : ''
                  }`}
                  onClick={() => {
                    setMediaCategory(preset.cat);
                    setInputMode('search');
                    if (preset.query) {
                      setUrlInput(preset.query);
                      void handleSearch(preset.query, preset.cat);
                    } else if (urlInput.trim() && !/^https?:\/\//i.test(urlInput.trim())) {
                      void handleSearch(urlInput, preset.cat);
                    }
                  }}
                >
                  {preset.label}
                </button>
              ))}
              <input
                type="text"
                className="argus-inp"
                style={{ width: 132, height: 22, fontSize: 11 }}
                value={taskSearch}
                onChange={(e) => setTaskSearch(e.target.value)}
                placeholder="Фильтр…"
              />
            </div>
          </div>
        </div>

        {/* Main Table Area */}
        <div style={{ flex: 1, minHeight: 0, overflowY: 'auto', overflowX: 'auto' }}>
          {isCatalogView ? (
            filter === 'search' && isSearching ? (
              <div style={{ padding: 28, textAlign: 'center', color: 'var(--accent)', fontSize: 12.5 }}>
                Поиск «{lastSearchQuery}» через {searchProvider === 'soundcloud' ? 'SoundCloud' : 'YouTube'}…
              </div>
            ) : visibleSearchResults.length === 0 ? (
              <div style={{ padding: 28, textAlign: 'center', color: 'var(--text-dim)', fontSize: 12.5 }}>
                {filter === 'favorites'
                  ? 'В «Избранном» пока пусто. Нажимайте звёздочку рядом с клипами или треками.'
                  : 'Ничего не найдено. Выберите подборку сверху или уточните запрос.'}
              </div>
            ) : rowViewMode === 'expanded_poster' ? (
              /* EXPANDED CARD VIEW FOR AUDIO & VIDEO CLIPS SEARCH */
              (() => {
                const posterPx = clampExpandedPosterPx(expandedPosterPx);
                const posterW = viewMode === 'video' ? Math.round((posterPx * 16) / 9) : posterPx;
                const scale = clampExpandedHeaderScalePct(expandedHeaderScalePct) / 100;
                const estUpperH = Math.round(70 * scale);
                const lineH = Math.round(17 * Math.max(0.9, Math.min(1.15, scale)));
                const availDescH = Math.max(0, posterPx - estUpperH - 22);
                const clampLines = expandedShowDesc && availDescH >= lineH ? Math.max(1, Math.min(5, Math.floor(availDescH / lineH))) : 0;

                return (
                  <div className="vt-exp-list">
                    {visibleSearchResults.map((item) => {
                      const isCurrent = audioPlayer.currentTrack?.url === item.url;
                      const isPlayingThis = isCurrent && audioPlayer.isPlaying;
                      const isFav = favoriteUrlSet.has(item.url);
                      const viewsStr =
                        item.view_count >= 1_000_000
                          ? `${(item.view_count / 1_000_000).toFixed(1)}M просм.`
                          : item.view_count >= 1_000
                            ? `${(item.view_count / 1_000).toFixed(0)}K просм.`
                            : item.view_count > 0
                              ? `${item.view_count} просм.`
                              : '';
                      const descText = [
                        item.uploader ? `Канал / автор: ${item.uploader}` : '',
                        viewsStr,
                        item.provider ? `Источник: ${item.provider}` : '',
                      ]
                        .filter(Boolean)
                        .join(' · ');

                      const handleCoverClick = (e: React.MouseEvent) => {
                        e.stopPropagation();
                        if (viewMode === 'audio') {
                          logUiAction('LibreGet', 'ok', isPlayingThis ? 'Пауза аудио по обложке' : 'Запуск аудио по обложке', item.title);
                          if (isCurrent) {
                            void audioPlayer.togglePlay();
                          } else {
                            void audioPlayer.playItem(toQueueItem(item), queueItemsFromSearch);
                          }
                        } else {
                          logUiAction('LibreGet', 'ok', 'Запуск видеоклипа по превью', item.title);
                          void libregetBridge
                            .playFile(item.url)
                            .then((msg) => onToast(msg || `Открыто: ${item.title}`))
                            .catch((err) => onToast(err instanceof Error ? err.message : String(err)));
                        }
                      };

                      return (
                        <div
                          key={item.id || item.url}
                          className={`vt-exp-card${isCurrent ? ' is-playing' : ''}`}
                          style={
                            {
                              '--exp-poster-h': `${posterPx}px`,
                              '--exp-poster-w': `${posterW}px`,
                              '--exp-scale': String(scale),
                            } as React.CSSProperties
                          }
                          onDoubleClick={handleCoverClick}
                        >
                          <div className={`vt-exp-poster-col${viewMode === 'video' ? ' is-clip' : ''}`}>
                            <button
                              type="button"
                              className={`vt-exp-poster-btn${viewMode === 'audio' && isPlayingThis ? ' is-playing' : ''}`}
                              title={viewMode === 'audio' ? (isPlayingThis ? 'Пауза' : 'Слушать') : 'Смотреть клип'}
                              aria-label={`${viewMode === 'audio' ? (isPlayingThis ? 'Пауза' : 'Слушать') : 'Смотреть клип'}: ${item.title}`}
                              style={{
                                background: 'linear-gradient(145deg, rgba(var(--accent-rgb), 0.22), rgba(15, 23, 42, 0.95))',
                              }}
                              onClick={handleCoverClick}
                              onDoubleClick={(e) => e.stopPropagation()}
                            >
                              {item.thumbnail ? (
                                <img src={item.thumbnail} alt={item.title} loading="lazy" referrerPolicy="no-referrer" />
                              ) : (
                                <ArgusIcon name={viewMode === 'audio' ? 'music' : 'film'} size={Math.max(22, Math.round(posterPx * 0.28))} />
                              )}
                              <span className="vt-exp-poster-overlay" aria-hidden="true">
                                <ArgusIcon
                                  name={viewMode === 'audio' && isPlayingThis ? 'pause' : 'play'}
                                  size={posterPx >= 130 ? 22 : 17}
                                />
                                {posterPx >= 120 && (
                                  <span>{viewMode === 'audio' ? (isPlayingThis ? 'Пауза' : 'Слушать') : 'Смотреть'}</span>
                                )}
                              </span>
                            </button>
                          </div>

                          <div className="vt-exp-body">
                            <div className="vt-exp-top">
                              <div className="vt-exp-title-row">
                                <span className="vt-exp-title" title={item.title}>{item.title}</span>
                                {viewMode === 'audio' && isPlayingThis && <span className="vt-exp-tag accent">Играет</span>}
                                {isFav && <span className="vt-exp-tag emerald">Избранное</span>}
                              </div>

                              <div className="vt-exp-subtitle">
                                {[item.uploader, viewsStr].filter(Boolean).join(' · ') || item.provider}
                              </div>

                              <div className="vt-exp-meta-bar" onClick={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
                                <div className="vt-exp-actions">
                                  {viewMode === 'video' ? (
                                    <>
                                      <button
                                        type="button"
                                        className="vt-act-btn"
                                        title="Воспроизвести видео"
                                        onClick={handleCoverClick}
                                      >
                                        <ArgusIcon name="play" size={13} />
                                      </button>
                                      <button
                                        type="button"
                                        className={`vt-act-btn${isPlayingThis ? ' active' : ''}`}
                                        title={isPlayingThis ? 'Пауза аудио' : 'Слушать только аудио в фоне'}
                                        onClick={() =>
                                          isCurrent
                                            ? void audioPlayer.togglePlay()
                                            : void audioPlayer.playItem(toQueueItem(item), queueItemsFromSearch)
                                        }
                                      >
                                        <ArgusIcon name={isPlayingThis ? 'pause' : 'music'} size={13} />
                                      </button>
                                    </>
                                  ) : (
                                    <>
                                      <button
                                        type="button"
                                        className={`vt-act-btn${isCurrent ? ' active' : ''}`}
                                        title={isPlayingThis ? 'Пауза' : 'Слушать'}
                                        onClick={handleCoverClick}
                                      >
                                        <ArgusIcon name={isPlayingThis ? 'pause' : 'play'} size={13} />
                                      </button>
                                      <button
                                        type="button"
                                        className="vt-act-btn"
                                        title="Добавить в очередь"
                                        onClick={() => audioPlayer.addToQueue(toQueueItem(item))}
                                      >
                                        <ArgusIcon name="list-plus" size={13} />
                                      </button>
                                    </>
                                  )}
                                  <button
                                    type="button"
                                    className={`vt-act-btn${isFav ? ' active' : ''}`}
                                    title={isFav ? 'Убрать из избранного' : 'В избранное'}
                                    onClick={() => setFavoriteItems(toggleLibreGetFavorite(item))}
                                  >
                                    <ArgusIcon name="star" size={13} />
                                  </button>
                                  <button
                                    type="button"
                                    className="vt-act-btn"
                                    title="Скачать"
                                    onClick={() => void handleDownloadSearchResult(item)}
                                  >
                                    <ArgusIcon name="download" size={13} />
                                  </button>
                                  <button
                                    type="button"
                                    className="vt-act-btn"
                                    title="На ТВ (DLNA)"
                                    onClick={() => void onCastUrlToTv(item.url, item.title, item.thumbnail)}
                                  >
                                    <ArgusIcon name="tv" size={13} />
                                  </button>
                                  <button
                                    type="button"
                                    className="vt-act-btn"
                                    title="Форматы (Probe)"
                                    onClick={() => void runProbeForUrl(item.url, 'ytdlp')}
                                  >
                                    <ArgusIcon name="info" size={13} />
                                  </button>
                                  <button
                                    type="button"
                                    className="vt-act-btn"
                                    title="Копировать URL"
                                    onClick={() => handleCopyUrl(item.url)}
                                  >
                                    <ArgusIcon name="copy" size={12} />
                                  </button>
                                </div>

                                <div className="vt-exp-chips">
                                  {item.duration_str && item.duration_str !== '—' && (
                                    <span className="vt-exp-muted tnum">{item.duration_str}</span>
                                  )}
                                  <span className="vt-exp-pill engine">{item.provider}</span>
                                </div>
                              </div>
                            </div>

                            {expandedShowDesc && clampLines > 0 && (
                              <div className="vt-exp-desc-wrap">
                                <div className="vt-exp-desc" style={{ WebkitLineClamp: clampLines }}>
                                  {descText || item.url}
                                </div>
                                {posterPx >= 130 && (
                                  <div className="vt-exp-footer">{item.url}</div>
                                )}
                              </div>
                            )}
                          </div>
                        </div>
                      );
                    })}
                  </div>
                );
              })()
            ) : viewMode === 'audio' ? (
              /* AUDIO MODE SEARCH TABLE (Hum-style) */
              <div style={{ display: 'flex', flexDirection: 'column' }}>
                {(() => {
                  const effRowH = rowHeightPx ?? 38;
                  const scale = Math.max(0.6, Math.min(1.8, widthScalePct / 100));
                  const thumbPx = Math.max(18, Math.min(56, effRowH - 8));
                  const gridCols = `32px ${Math.max(24, thumbPx + 6)}px minmax(${Math.round(160 * scale)}px, 1.8fr) ${Math.round(72 * scale)}px ${Math.round(58 * scale)}px ${Math.max(108, Math.round(134 * Math.min(1.3, Math.max(0.85, scale))))}px`;
                  const rowStyleW = scale > 1 ? `${Math.round(scale * 100)}%` : '100%';
                  const minRowW = Math.round(490 * scale);
                  return (
                    <div style={{ overflowX: 'auto', '--row-h': `${effRowH}px` } as React.CSSProperties}>
                      <div
                        style={{
                          display: 'grid',
                          gridTemplateColumns: gridCols,
                          minWidth: minRowW,
                          width: rowStyleW,
                          alignItems: 'center',
                          gap: 8,
                          height: 28,
                          padding: '0 10px',
                          background: 'var(--bg-thead)',
                          borderBottom: '1px solid var(--border)',
                          fontSize: 10.5,
                          fontWeight: 500,
                          color: 'var(--text-dim)',
                          textTransform: 'uppercase',
                        }}
                      >
                        <span />
                        <span />
                        <span>Трек и исполнитель</span>
                        <span>Источник</span>
                        <span style={{ textAlign: 'right' }}>Время</span>
                        <span style={{ textAlign: 'right' }}>Действия</span>
                      </div>
                      {visibleSearchResults.map((item, idx) => {
                        const isCurrent = audioPlayer.currentTrack?.url === item.url;
                        const isPlayingThis = isCurrent && audioPlayer.isPlaying;
                        const srcShort = item.provider === 'SoundCloud' ? 'SC' : item.provider === 'YouTube' ? 'YT' : item.provider;
                        const toggleAudioCover = (e: React.MouseEvent) => {
                          e.stopPropagation();
                          logUiAction('LibreGet', 'ok', isPlayingThis ? 'Пауза аудио по обложке' : 'Запуск аудио по обложке', item.title);
                          if (isCurrent) {
                            void audioPlayer.togglePlay();
                          } else {
                            void audioPlayer.playItem(toQueueItem(item), queueItemsFromSearch);
                          }
                        };
                        return (
                          <div
                            key={item.id || item.url}
                            onDoubleClick={() => void audioPlayer.playItem(toQueueItem(item), queueItemsFromSearch)}
                            style={{
                              display: 'grid',
                              gridTemplateColumns: gridCols,
                              minWidth: minRowW,
                              width: rowStyleW,
                              alignItems: 'center',
                              gap: 8,
                              minHeight: 'var(--row-h)',
                              padding: '3px 10px',
                              borderBottom: '1px solid var(--border-row)',
                              background: isCurrent
                                ? 'rgba(var(--accent-rgb), 0.12)'
                                : idx % 2 === 1
                                  ? 'var(--bg-row-alt)'
                                  : 'transparent',
                              boxShadow: isCurrent ? 'inset 2px 0 0 var(--accent)' : undefined,
                              cursor: 'pointer',
                            }}
                          >
                            <button
                              type="button"
                              className="btn-icon accent"
                              onClick={() =>
                                isCurrent
                                  ? void audioPlayer.togglePlay()
                                  : void audioPlayer.playItem(toQueueItem(item), queueItemsFromSearch)
                              }
                              title={isPlayingThis ? 'Пауза' : 'Слушать'}
                            >
                              <ArgusIcon name={isPlayingThis ? 'pause' : 'play'} size={13} />
                            </button>
                            <button
                              type="button"
                              className={`vt-cover-btn${isPlayingThis ? ' is-playing' : ''}`}
                              style={{ width: thumbPx, height: thumbPx }}
                              title={isPlayingThis ? 'Пауза' : 'Слушать'}
                              aria-label={`${isPlayingThis ? 'Пауза' : 'Слушать'}: ${item.title}`}
                              onClick={toggleAudioCover}
                              onDoubleClick={(e) => e.stopPropagation()}
                            >
                              {item.thumbnail ? (
                                <img src={item.thumbnail} alt="" loading="lazy" referrerPolicy="no-referrer" />
                              ) : (
                                <ArgusIcon name="music" size={13} />
                              )}
                              <span className="vt-cover-overlay" aria-hidden="true">
                                <ArgusIcon name={isPlayingThis ? 'pause' : 'play'} size={Math.max(10, Math.min(14, Math.round(thumbPx * 0.45)))} />
                              </span>
                            </button>
                      <div style={{ minWidth: 0 }}>
                        <div
                          style={{
                            fontSize: 12.4,
                            fontWeight: isCurrent ? 600 : 500,
                            color: isCurrent ? 'var(--accent)' : 'var(--text)',
                            whiteSpace: 'nowrap',
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                          }}
                          title={item.title}
                        >
                          {item.title}
                        </div>
                        <div style={{ fontSize: 11, color: 'var(--text-muted)', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                          {item.uploader}
                        </div>
                      </div>
                      <span className="mono" style={{ fontSize: 10.5, color: item.provider === 'SoundCloud' ? 'var(--amber)' : 'var(--text-muted)' }}>
                        {srcShort}
                      </span>
                      <span className="tnum" style={{ fontSize: 11.2, color: isCurrent ? 'var(--accent)' : 'var(--text-dim)', textAlign: 'right' }}>
                        {item.duration_str || '—'}
                      </span>
                      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'flex-end', gap: 2 }}>
                        <button
                          type="button"
                          className="btn-icon"
                          style={{ color: favoriteUrlSet.has(item.url) ? 'var(--amber)' : undefined }}
                          title={favoriteUrlSet.has(item.url) ? 'Убрать из избранного' : 'В избранное'}
                          onClick={() => setFavoriteItems(toggleLibreGetFavorite(item))}
                        >
                          <ArgusIcon name="star" size={13} />
                        </button>
                        <button type="button" className="btn-icon" title="Добавить в очередь" onClick={() => audioPlayer.addToQueue(toQueueItem(item))}>
                          <ArgusIcon name="list-plus" size={13} />
                        </button>
                        <button type="button" className="btn-icon" title="Скачать" onClick={() => void handleDownloadSearchResult(item)}>
                          <ArgusIcon name="download" size={13} />
                        </button>
                        <button type="button" className="btn-icon" title="На ТВ (DLNA)" onClick={() => void onCastUrlToTv(item.url, item.title, item.thumbnail)}>
                          <ArgusIcon name="tv" size={13} />
                        </button>
                        <button type="button" className="btn-icon" title="Форматы (Probe)" onClick={() => void runProbeForUrl(item.url, 'ytdlp')}>
                          <ArgusIcon name="info" size={13} />
                        </button>
                      </div>
                    </div>
                  );
                })}
                    </div>
                  );
                })()}
              </div>
            ) : (
              /* VIDEO MODE SEARCH TABLE (16:9 thumbs, no audio player bar) */
              <div style={{ display: 'flex', flexDirection: 'column' }}>
                {(() => {
                  const effRowH = rowHeightPx ?? 54;
                  const scale = Math.max(0.6, Math.min(1.8, widthScalePct / 100));
                  const thumbH = Math.max(18, Math.min(80, effRowH - 8));
                  const thumbW = Math.round((thumbH * 16) / 9);
                  const gridCols = `${Math.max(thumbW + 6, Math.round(84 * scale))}px minmax(${Math.round(180 * scale)}px, 1.8fr) ${Math.round(82 * scale)}px ${Math.max(140, Math.round(180 * Math.min(1.3, Math.max(0.85, scale))))}px`;
                  const rowStyleW = scale > 1 ? `${Math.round(scale * 100)}%` : '100%';
                  const minRowW = Math.round(520 * scale);
                  return (
                    <div style={{ overflowX: 'auto', '--row-h': `${effRowH}px` } as React.CSSProperties}>
                      <div
                        style={{
                          display: 'grid',
                          gridTemplateColumns: gridCols,
                          minWidth: minRowW,
                          width: rowStyleW,
                          alignItems: 'center',
                          gap: 8,
                          height: 28,
                          padding: '0 10px',
                          background: 'var(--bg-thead)',
                          borderBottom: '1px solid var(--border)',
                          fontSize: 10.5,
                          fontWeight: 500,
                          color: 'var(--text-dim)',
                          textTransform: 'uppercase',
                        }}
                      >
                        <span>Превью</span>
                        <span>Название и канал</span>
                        <span>Источник</span>
                        <span style={{ textAlign: 'right' }}>Действия</span>
                      </div>
                      {visibleSearchResults.map((item, idx) => (
                        <div
                          key={item.id || item.url}
                          style={{
                            display: 'grid',
                            gridTemplateColumns: gridCols,
                            minWidth: minRowW,
                            width: rowStyleW,
                            alignItems: 'center',
                            gap: 8,
                            minHeight: 'var(--row-h)',
                            padding: '3px 10px',
                            borderBottom: '1px solid var(--border-row)',
                            background: idx % 2 === 1 ? 'var(--bg-row-alt)' : 'transparent',
                          }}
                        >
                          <button
                            type="button"
                            className="vt-cover-btn"
                            title="Воспроизвести клип"
                            aria-label={`Воспроизвести клип: ${item.title}`}
                            onClick={(e) => {
                              e.stopPropagation();
                              logUiAction('LibreGet', 'ok', 'Запуск видеоклипа по превью', item.title);
                              void libregetBridge
                                .playFile(item.url)
                                .then((msg) => onToast(msg || `Открыто: ${item.title}`))
                                .catch((err) => onToast(err instanceof Error ? err.message : String(err)));
                            }}
                            style={{
                              width: thumbW,
                              height: thumbH,
                              border: '1px solid var(--border)',
                            }}
                          >
                            {item.thumbnail ? (
                              <img src={item.thumbnail} alt="" referrerPolicy="no-referrer" />
                            ) : (
                              <ArgusIcon name="film" size={14} />
                            )}
                            <span className="vt-cover-overlay" aria-hidden="true">
                              <ArgusIcon name="play" size={Math.max(12, Math.min(18, Math.round(thumbH * 0.4)))} />
                            </span>
                            {item.duration_str && item.duration_str !== '—' && (
                              <span
                                className="mono tnum"
                                style={{
                                  position: 'absolute',
                                  right: 2,
                                  bottom: 2,
                                  padding: '0 3px',
                                  borderRadius: 2,
                                  background: 'rgba(0,0,0,0.8)',
                                  color: '#fff',
                                  fontSize: 9.2,
                                  zIndex: 2,
                                }}
                              >
                                {item.duration_str}
                              </span>
                            )}
                          </button>
                          <div style={{ minWidth: 0 }}>
                            <div style={{ fontWeight: 600, fontSize: 12.4, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }} title={item.title}>
                              {item.title}
                            </div>
                            <div style={{ fontSize: 11, color: 'var(--text-muted)' }}>
                              {item.uploader}
                              {item.view_count > 0 && (
                                <span>
                                  {' · '}
                                  {item.view_count >= 1_000_000
                                    ? `${(item.view_count / 1_000_000).toFixed(1)}M`
                                    : item.view_count >= 1_000
                                      ? `${(item.view_count / 1_000).toFixed(0)}K`
                                      : item.view_count}{' '}
                                  просм.
                                </span>
                              )}
                            </div>
                          </div>
                          <span style={{ fontSize: 11, color: item.provider === 'SoundCloud' ? 'var(--amber)' : 'var(--text-muted)' }}>
                            {item.provider}
                          </span>
                          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'flex-end', gap: 3 }}>
                            <button
                              type="button"
                              className="btn-icon"
                              style={{ color: favoriteUrlSet.has(item.url) ? 'var(--amber)' : undefined }}
                              title={favoriteUrlSet.has(item.url) ? 'Убрать из избранного' : 'В избранное'}
                              onClick={() => setFavoriteItems(toggleLibreGetFavorite(item))}
                            >
                              <ArgusIcon name="star" size={13} />
                            </button>
                            <button type="button" className="argus-btn xs primary" onClick={() => void handleDownloadSearchResult(item)} title="Скачать">
                              <ArgusIcon name="libreget" size={11} />
                            </button>
                            <button type="button" className="btn-icon" onClick={() => void runProbeForUrl(item.url, 'ytdlp')} title="Форматы (Probe)">
                              <ArgusIcon name="info" size={13} />
                            </button>
                            <button type="button" className="btn-icon" onClick={() => void audioPlayer.playItem(toQueueItem(item), queueItemsFromSearch)} title="Слушать только аудио в фоне">
                              <ArgusIcon name="music" size={13} />
                            </button>
                            <button
                              type="button"
                              className="btn-icon"
                              onClick={() =>
                                void libregetBridge
                                  .playFile(item.url)
                                  .then((msg) => onToast(msg || `Открыто: ${item.title}`))
                                  .catch((err) => onToast(err instanceof Error ? err.message : String(err)))
                              }
                              title="Воспроизвести видео (встроенный mpv / внешний плеер)"
                            >
                              <ArgusIcon name="play" size={13} />
                            </button>
                            <button type="button" className="btn-icon" onClick={() => void onCastUrlToTv(item.url, item.title, item.thumbnail)} title="На ТВ (DLNA)">
                              <ArgusIcon name="tv" size={13} />
                            </button>
                            <button type="button" className="btn-icon" onClick={() => handleCopyUrl(item.url)} title="Копировать URL">
                              <ArgusIcon name="copy" size={12} />
                            </button>
                          </div>
                        </div>
                      ))}
                    </div>
                  );
                })()}
              </div>
            )
          ) : visibleTasks.length === 0 ? (
            <div
              style={{
                margin: '32px auto',
                maxWidth: 500,
                padding: 20,
                textAlign: 'center',
                borderRadius: 'var(--radius)',
                border: '1px dashed var(--border)',
                background: 'var(--bg-surface)',
                color: 'var(--text-muted)',
                fontSize: 12.2,
                lineHeight: 1.55,
              }}
            >
              <div style={{ fontWeight: 600, color: 'var(--text)', marginBottom: 6 }}>Очередь LibreGet пуста</div>
              Выберите подборку выше, вставьте ссылку или откройте встроенный браузер (кнопка «⬇ В LibreGet»).
              <br />
              Мост расширений: <span className="mono">{bridge?.endpoint || 'http://127.0.0.1:18765'}</span>.
            </div>
          ) : rowViewMode === 'expanded_poster' ? (
            /* EXPANDED CARD VIEW FOR QUEUE TASKS */
            (() => {
              const posterPx = clampExpandedPosterPx(expandedPosterPx);
              const posterW = viewMode === 'video' ? Math.round((posterPx * 16) / 9) : posterPx;
              const scale = clampExpandedHeaderScalePct(expandedHeaderScalePct) / 100;
              const estUpperH = Math.round(70 * scale);
              const lineH = Math.round(17 * Math.max(0.9, Math.min(1.15, scale)));
              const availDescH = Math.max(0, posterPx - estUpperH - 22);
              const clampLines = expandedShowDesc && availDescH >= lineH ? Math.max(1, Math.min(5, Math.floor(availDescH / lineH))) : 0;

              return (
                <div className="vt-exp-list">
                  {visibleTasks.map((t) => {
                    const st = statusBadge(t.status);
                    const isPlayable = t.status === 'done' && Boolean(t.file_path) && t.ext !== 'gallery';
                    const playTarget = t.file_path || t.url;
                    const speedText = t.speed_text
                      ? `${t.speed_text}${t.eta_text && t.status === 'downloading' ? ` · ${t.eta_text}` : ''}`
                      : t.progress_pct > 0 && t.progress_pct < 100
                        ? `${Math.round(t.progress_pct)}%`
                        : '';
                    const descText = [
                      t.error_msg || '',
                      `${t.extractor || t.tool} · ${t.quality}`,
                      t.cookie_domain ? `Cookies: ${t.cookie_domain}` : '',
                    ]
                      .filter(Boolean)
                      .join(' · ');

                    const handleTaskCoverPlay = (e: React.MouseEvent) => {
                      e.stopPropagation();
                      if (!playTarget || t.ext === 'gallery') return;
                      logUiAction('LibreGet', 'ok', 'Запуск задачи по превью', t.title);
                      void libregetBridge
                        .playFile(playTarget)
                        .then((msg) => onToast(msg))
                        .catch((err) => onToast(err instanceof Error ? err.message : String(err)));
                    };

                    return (
                      <div
                        key={t.id}
                        className="vt-exp-card"
                        style={
                          {
                            '--exp-poster-h': `${posterPx}px`,
                            '--exp-poster-w': `${posterW}px`,
                            '--exp-scale': String(scale),
                          } as React.CSSProperties
                        }
                      >
                        <div className={`vt-exp-poster-col${viewMode === 'video' ? ' is-clip' : ''}`}>
                          <button
                            type="button"
                            className="vt-exp-poster-btn"
                            title={playTarget && t.ext !== 'gallery' ? 'Воспроизвести' : t.title}
                            aria-label={`Воспроизвести: ${t.title}`}
                            style={{
                              background: 'linear-gradient(145deg, rgba(var(--accent-rgb), 0.22), rgba(15, 23, 42, 0.95))',
                            }}
                            onClick={handleTaskCoverPlay}
                          >
                            {t.thumb_url ? (
                              <img src={t.thumb_url} alt={t.title} loading="lazy" referrerPolicy="no-referrer" />
                            ) : (
                              <span className="vt-exp-poster-code">{(t.ext || t.tool || 'MEDIA').toUpperCase()}</span>
                            )}
                            {playTarget && t.ext !== 'gallery' && (
                              <span className="vt-exp-poster-overlay" aria-hidden="true">
                                <ArgusIcon name="play" size={posterPx >= 130 ? 22 : 17} />
                                {posterPx >= 120 && <span>Воспроизвести</span>}
                              </span>
                            )}
                          </button>
                        </div>

                        <div className="vt-exp-body">
                          <div className="vt-exp-top">
                            <div className="vt-exp-title-row">
                              <span className="vt-exp-title" title={t.title}>{t.title}</span>
                              <span className="vt-exp-tag" style={{ color: st.color, background: st.bg }}>
                                {st.label}
                              </span>
                            </div>

                            <div className="vt-exp-subtitle">
                              {t.extractor || t.tool} · {t.quality}
                              {speedText ? ` · ${speedText}` : ''}
                            </div>

                            <div className="vt-exp-meta-bar" onClick={(e) => e.stopPropagation()}>
                              <div className="vt-exp-actions">
                                {isPlayable && (
                                  <>
                                    <button
                                      type="button"
                                      className="vt-act-btn"
                                      onClick={handleTaskCoverPlay}
                                      title="Воспроизвести через mpv"
                                    >
                                      <ArgusIcon name="play" size={13} />
                                    </button>
                                    <button
                                      type="button"
                                      className="vt-act-btn"
                                      onClick={() => void handleCastTask(t)}
                                      title="Отправить на ТВ (DLNA)"
                                    >
                                      <ArgusIcon name="tv" size={13} />
                                    </button>
                                  </>
                                )}
                                {(t.status === 'downloading' || t.status === 'queued') && (
                                  <button
                                    type="button"
                                    className="vt-act-btn"
                                    onClick={() => void libregetBridge.pauseTask(t.id).then(() => refreshAll())}
                                    title="Пауза"
                                  >
                                    <ArgusIcon name="pause" size={13} />
                                  </button>
                                )}
                                {(t.status === 'error' || t.status === 'paused') && (
                                  <button
                                    type="button"
                                    className="vt-act-btn"
                                    onClick={() => void libregetBridge.retryTask(t.id).then(() => refreshAll())}
                                    title="Повторить"
                                  >
                                    <ArgusIcon name="refresh" size={13} />
                                  </button>
                                )}
                                {(t.file_path || t.output_dir) && (
                                  <button
                                    type="button"
                                    className="vt-act-btn"
                                    onClick={() => void libregetBridge.openFolder(t.file_path || t.output_dir)}
                                    title="Открыть папку"
                                  >
                                    <ArgusIcon name="folder" size={13} />
                                  </button>
                                )}
                                <button
                                  type="button"
                                  className="vt-act-btn"
                                  onClick={() =>
                                    void libregetBridge.removeTask(t.id).then(() => setTasks((prev) => prev.filter((x) => x.id !== t.id)))
                                  }
                                  title="Удалить из списка"
                                >
                                  <ArgusIcon name="trash" size={13} />
                                </button>
                              </div>

                              <div className="vt-exp-chips">
                                <span className="vt-exp-size tnum">{formatBytesMb(t.size_bytes)}</span>
                                {t.progress_pct > 0 && t.progress_pct < 100 && (
                                  <span className="vt-exp-pill">{Math.round(t.progress_pct)}%</span>
                                )}
                              </div>
                            </div>
                          </div>

                          {expandedShowDesc && clampLines > 0 && (
                            <div className="vt-exp-desc-wrap">
                              <div className="vt-exp-desc" style={{ WebkitLineClamp: clampLines, color: t.error_msg ? 'var(--rose)' : undefined }}>
                                {descText}
                              </div>
                              {posterPx >= 130 && (
                                <div className="vt-exp-footer">{t.file_path || t.url}</div>
                              )}
                            </div>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </div>
              );
            })()
          ) : (
            /* UNIFIED QUEUE TABLE (All / Active / Done / Error) */
            <div style={{ display: 'flex', flexDirection: 'column' }}>
              {(() => {
                const effRowH = rowHeightPx ?? 46;
                const scale = Math.max(0.6, Math.min(1.8, widthScalePct / 100));
                const thumbH = Math.max(18, Math.min(58, effRowH - 10));
                const thumbW = Math.max(32, Math.round((thumbH * 16) / 9));
                const gridCols = `${Math.max(thumbW + 6, Math.round(64 * scale))}px minmax(${Math.round(180 * scale)}px, 1.5fr) minmax(${Math.round(130 * scale)}px, 1fr) ${Math.round(74 * scale)}px ${Math.max(132, Math.round(168 * Math.min(1.3, Math.max(0.85, scale))))}px`;
                const rowStyleW = scale > 1 ? `${Math.round(scale * 100)}%` : '100%';
                const minRowW = Math.round(640 * scale);
                return (
                  <div style={{ overflowX: 'auto', '--row-h': `${effRowH}px` } as React.CSSProperties}>
                    <div
                      style={{
                        display: 'grid',
                        gridTemplateColumns: gridCols,
                        minWidth: minRowW,
                        width: rowStyleW,
                        alignItems: 'center',
                        gap: 8,
                        height: 28,
                        padding: '0 10px',
                        background: 'var(--bg-thead)',
                        borderBottom: '1px solid var(--border)',
                        fontSize: 10.5,
                        fontWeight: 500,
                        color: 'var(--text-dim)',
                        textTransform: 'uppercase',
                      }}
                    >
                      <span>Тип</span>
                      <span>Задача</span>
                      <span>Статус / Скорость</span>
                      <span style={{ textAlign: 'right' }}>Размер</span>
                      <span style={{ textAlign: 'right' }}>Действия</span>
                    </div>
                    {visibleTasks.map((t, idx) => {
                      const st = statusBadge(t.status);
                      const isPlayable = t.status === 'done' && Boolean(t.file_path) && t.ext !== 'gallery';
                      const playTarget = t.file_path || t.url;
                      return (
                        <div
                          key={t.id}
                          style={{
                            display: 'grid',
                            gridTemplateColumns: gridCols,
                            minWidth: minRowW,
                            width: rowStyleW,
                            alignItems: 'center',
                            gap: 8,
                            minHeight: 'var(--row-h)',
                            padding: '4px 10px',
                            borderBottom: '1px solid var(--border-row)',
                            background: idx % 2 === 1 ? 'var(--bg-row-alt)' : 'transparent',
                          }}
                        >
                          <button
                            type="button"
                            className="vt-cover-btn"
                            style={{ width: thumbW, height: thumbH, border: '1px solid var(--border)' }}
                            title={playTarget && t.ext !== 'gallery' ? 'Воспроизвести' : t.title}
                            aria-label={`Воспроизвести: ${t.title}`}
                            onClick={(e) => {
                              e.stopPropagation();
                              if (!playTarget || t.ext === 'gallery') return;
                              logUiAction('LibreGet', 'ok', 'Запуск задачи по превью', t.title);
                              void libregetBridge
                                .playFile(playTarget)
                                .then((msg) => onToast(msg))
                                .catch((err) => onToast(err instanceof Error ? err.message : String(err)));
                            }}
                          >
                            {t.thumb_url ? (
                              <img src={t.thumb_url} alt="" referrerPolicy="no-referrer" />
                            ) : (
                              <span
                                className="mono"
                                style={{
                                  fontSize: Math.max(8.5, Math.min(10, Math.round(thumbH * 0.3))),
                                  fontWeight: 600,
                                  color: 'var(--accent)',
                                  textTransform: 'uppercase',
                                }}
                              >
                                {t.ext || t.tool}
                              </span>
                            )}
                            {playTarget && t.ext !== 'gallery' && (
                              <span className="vt-cover-overlay" aria-hidden="true">
                                <ArgusIcon name="play" size={Math.max(11, Math.min(16, Math.round(thumbH * 0.4)))} />
                              </span>
                            )}
                          </button>
                          <div style={{ minWidth: 0 }}>
                            <div style={{ fontWeight: 600, fontSize: 12.2, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }} title={t.title}>
                              {t.title}
                            </div>
                            <div style={{ fontSize: 10.8, color: 'var(--text-muted)', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                              {t.extractor || t.tool} · {t.quality}
                              {t.cookie_domain ? ` · 🍪 ${t.cookie_domain}` : ''}
                            </div>
                            {t.error_msg && <div style={{ fontSize: 10.6, color: 'var(--rose)' }}>{t.error_msg}</div>}
                          </div>
                          <div style={{ display: 'flex', flexDirection: 'column', gap: 3, minWidth: 0 }}>
                            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6, fontSize: 10.8 }}>
                              <span style={{ padding: '1px 6px', borderRadius: 99, color: st.color, background: st.bg, fontWeight: 600 }}>{st.label}</span>
                              <span className="mono tnum" style={{ color: 'var(--text-muted)', fontSize: 10.2 }}>
                                {t.speed_text ? `${t.speed_text}${t.eta_text && t.status === 'downloading' ? ` · ${t.eta_text}` : ''}` : t.progress_pct > 0 && t.progress_pct < 100 ? `${Math.round(t.progress_pct)}%` : ''}
                              </span>
                            </div>
                            {(t.status === 'downloading' || t.status === 'queued' || t.status === 'paused') && (
                              <div style={{ height: 4, borderRadius: 99, background: 'var(--bg-input)', overflow: 'hidden' }}>
                                <div
                                  style={{
                                    height: '100%',
                                    width: `${Math.max(2, Math.min(100, t.progress_pct))}%`,
                                    background: t.status === 'paused' ? 'var(--amber)' : 'var(--accent)',
                                    transition: 'width 0.2s ease',
                                  }}
                                />
                              </div>
                            )}
                          </div>
                          <span className="mono tnum" style={{ fontSize: 11, color: 'var(--text-muted)', textAlign: 'right' }}>
                            {formatBytesMb(t.size_bytes)}
                          </span>
                          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'flex-end', gap: 2 }}>
                            {isPlayable && (
                              <>
                                <button
                                  type="button"
                                  className="btn-icon accent"
                                  onClick={() =>
                                    void libregetBridge
                                      .playFile(t.file_path)
                                      .then((msg) => onToast(msg))
                                      .catch((err) => onToast(err instanceof Error ? err.message : String(err)))
                                  }
                                  title="Воспроизвести через mpv"
                                >
                                  <ArgusIcon name="play" size={13} />
                                </button>
                                <button type="button" className="btn-icon" onClick={() => void handleCastTask(t)} title="Отправить на ТВ (DLNA)">
                                  <ArgusIcon name="tv" size={13} />
                                </button>
                              </>
                            )}
                            {(t.status === 'downloading' || t.status === 'queued') && (
                              <button type="button" className="btn-icon" onClick={() => void libregetBridge.pauseTask(t.id).then(() => refreshAll())} title="Пауза">
                                <ArgusIcon name="pause" size={13} />
                              </button>
                            )}
                            {(t.status === 'error' || t.status === 'paused') && (
                              <button type="button" className="btn-icon" onClick={() => void libregetBridge.retryTask(t.id).then(() => refreshAll())} title="Повторить">
                                <ArgusIcon name="refresh" size={13} />
                              </button>
                            )}
                            {(t.file_path || t.output_dir) && (
                              <button type="button" className="btn-icon" onClick={() => void libregetBridge.openFolder(t.file_path || t.output_dir)} title="Открыть папку">
                                <ArgusIcon name="folder" size={13} />
                              </button>
                            )}
                            <button
                              type="button"
                              className="btn-icon rose"
                              onClick={() =>
                                void libregetBridge.removeTask(t.id).then(() => setTasks((prev) => prev.filter((x) => x.id !== t.id)))
                              }
                              title="Удалить из списка"
                            >
                              <ArgusIcon name="trash" size={13} />
                            </button>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                );
              })()}
            </div>
          )}
        </div>

        {viewMode === 'audio' && playerPos === 'bottom' && playerNode}
      </div>

      {/* FULL-HEIGHT RIGHT PANEL (never overlapped by player) */}
      {rightOpen && (
        <LibreGetRightPanel
          activeTab={rightTab}
          onSelectTab={setRightTab}
          onClose={() => setRightOpen(false)}
          probe={probe}
          probing={probing}
          quality={quality}
          selectedFormatId={selectedFormatId}
          embedSubs={embedSubs}
          onChangeFormatId={setSelectedFormatId}
          onToggleEmbedSubs={setEmbedSubs}
          onStartProbeDownload={() => void handleStartDownload({ useProbe: true })}
          onClearProbe={() => setProbe(null)}
          onProbeInputUrl={() => void handleProbe()}
          player={audioPlayer}
          bridge={bridge}
          browserUrl={browserUrl}
          cookieDomain={cookieDomain}
          cookieText={cookieText}
          onChangeBrowserUrl={setBrowserUrl}
          onChangeCookieDomain={setCookieDomain}
          onChangeCookieText={setCookieText}
          onExportExtension={() => void handleExportExtension()}
          onOpenInAppBrowser={() => void handleOpenInAppBrowser()}
          onImportCookies={() => void handleImportCookies()}
        />
      )}
    </div>
  );
};
