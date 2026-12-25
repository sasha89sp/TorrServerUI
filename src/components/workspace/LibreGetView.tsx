import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { libregetBridge } from '../../api/libregetBridge';
import { tauriBridge } from '../../api/tauriBridge';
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

interface LibreGetViewProps {
  onToast: (msg: string) => void;
  onCastUrlToTv: (url: string, title: string, thumbUrl?: string) => Promise<void>;
  onPlayAudio?: (url: string, title: string, subtitle?: string) => Promise<void>;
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

type QueueFilter = 'all' | 'active' | 'done' | 'error' | 'search';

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

export const LibreGetView: React.FC<LibreGetViewProps> = ({ onToast, onCastUrlToTv, onPlayAudio }) => {
  const [urlInput, setUrlInput] = useState('');
  const [toolChoice, setToolChoice] = useState<LibreGetToolChoice>('auto');
  const [quality, setQuality] = useState<LibreGetQualityPreset>('best');
  const [probing, setProbing] = useState(false);
  const [probe, setProbe] = useState<LibreGetProbeResult | null>(null);
  const [selectedFormatId, setSelectedFormatId] = useState<string>('');
  const [embedSubs, setEmbedSubs] = useState(false);

  const [tasks, setTasks] = useState<LibreGetTask[]>([]);
  const [filter, setFilter] = useState<QueueFilter>('all');
  const [taskSearch, setTaskSearch] = useState('');

  const [searchResults, setSearchResults] = useState<LibreGetSearchResult[]>([]);
  const [isSearching, setIsSearching] = useState(false);
  const [searchProvider, setSearchProvider] = useState<'auto' | 'youtube' | 'soundcloud'>('auto');
  const [lastSearchQuery, setLastSearchQuery] = useState('');
  const [inputMode, setInputMode] = useState<'search' | 'url'>('search');
  const [mediaCategory, setMediaCategory] = useState<'all' | 'clips' | 'music' | 'movies'>('all');

  const [cfg, setCfg] = useState<LibreGetConfig | null>(null);
  const [tools, setTools] = useState<LibreGetToolsStatus | null>(null);
  const [bridge, setBridge] = useState<LibreGetBridgeStatus | null>(null);
  const [installingTool, setInstallingTool] = useState<string | null>(null);
  const [checkingTool, setCheckingTool] = useState<string | null>(null);
  const [toolUpdates, setToolUpdates] = useState<Partial<Record<'ytdlp' | 'gallerydl', LibreGetToolUpdateInfo>>>({});

  const [showSettings, setShowSettings] = useState(false);
  const [showExtModal, setShowExtModal] = useState(false);
  const [cookieDomain, setCookieDomain] = useState('');
  const [cookieText, setCookieText] = useState('');
  const [browserUrl, setBrowserUrl] = useState('https://www.youtube.com');

  const refreshAll = useCallback(async () => {
    try {
      const [c, t, b, list] = await Promise.all([
        libregetBridge.getConfig(),
        libregetBridge.toolsStatus(),
        libregetBridge.bridgeStatus(),
        libregetBridge.listTasks(),
      ]);
      setCfg(c);
      setQuality((c.default_quality as LibreGetQualityPreset) || 'best');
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

  const handlePaste = async () => {
    const txt = await tauriBridge.readClipboardText();
    if (!txt.trim()) {
      onToast('Буфер обмена пуст');
      return;
    }
    setUrlInput(txt.trim());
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
      onToast('Введите название клипа, фильма или трека (например, «Ленинград 90 60 90» или «Resonance»)');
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
    try {
      const res = await libregetBridge.searchMedia(effectiveQuery, searchProvider, 25);
      setSearchResults(res);
      if (res.length === 0) {
        onToast(`По запросу «${raw}» ничего не найдено`);
      } else {
        onToast(`Найдено ${res.length} результатов`);
      }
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
      onToast(`Загрузка добавлена в очередь: ${item.title}`);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleProbeSearchResult = async (item: LibreGetSearchResult) => {
    setUrlInput(item.url);
    setProbing(true);
    setProbe(null);
    setSelectedFormatId('');
    try {
      const res = await libregetBridge.probeUrl(item.url, 'ytdlp');
      setProbe(res);
      if (res.formats.length > 0) {
        const bestCombined =
          res.formats.find((f) => f.has_video && f.has_audio) || res.formats[0];
        if (bestCombined) setSelectedFormatId(bestCombined.format_id);
      }
      onToast(`Форматы загружены: ${item.title}`);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    } finally {
      setProbing(false);
    }
  };

  const handlePlaySearchResult = async (item: LibreGetSearchResult) => {
    try {
      await libregetBridge.playFile(item.url);
      onToast(`Запуск воспроизведения в плеере: ${item.title}`);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handlePlayAudioSearchResult = async (item: LibreGetSearchResult) => {
    if (!onPlayAudio) {
      await handlePlaySearchResult(item);
      return;
    }
    try {
      await onPlayAudio(item.url, item.title, item.uploader || item.provider);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleCastSearchResult = async (item: LibreGetSearchResult) => {
    try {
      await onCastUrlToTv(item.url, item.title, item.thumbnail);
      onToast(`Трансляция на ТВ: ${item.title}`);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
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
    setProbing(true);
    setProbe(null);
    setSelectedFormatId('');
    try {
      const res = await libregetBridge.probeUrl(raw, toolChoice);
      setProbe(res);
      if (res.formats.length > 0) {
        const bestCombined =
          res.formats.find((f) => f.has_video && f.has_audio) || res.formats[0];
        if (bestCombined) setSelectedFormatId(bestCombined.format_id);
      }
      if (res.already_downloaded_path) {
        onToast('Ссылка уже скачивалась ранее — проверьте карточку');
      }
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    } finally {
      setProbing(false);
    }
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

  const visibleTasks = useMemo(() => {
    const q = taskSearch.trim().toLowerCase();
    return tasks.filter((t) => {
      if (filter === 'active' && t.status !== 'downloading' && t.status !== 'queued' && t.status !== 'paused') {
        return false;
      }
      if (filter === 'done' && t.status !== 'done') return false;
      if (filter === 'error' && t.status !== 'error') return false;
      if (q && !t.title.toLowerCase().includes(q) && !t.url.toLowerCase().includes(q) && !t.extractor.toLowerCase().includes(q)) {
        return false;
      }
      return true;
    });
  }, [tasks, filter, taskSearch]);

  const counts = useMemo(() => {
    let active = 0;
    let done = 0;
    let error = 0;
    for (const t of tasks) {
      if (t.status === 'downloading' || t.status === 'queued' || t.status === 'paused') active++;
      else if (t.status === 'done') done++;
      else if (t.status === 'error') error++;
    }
    return { all: tasks.length, active, done, error };
  }, [tasks]);

  return (
    <div style={{ display: 'flex', flexDirection: 'column', height: '100%', minHeight: 0, overflow: 'hidden', background: 'var(--bg-base)' }}>
      {/* Top Toolbar */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 8,
          padding: '8px 12px',
          background: 'var(--bg-surface)',
          borderBottom: '1px solid var(--border)',
          flexWrap: 'wrap',
          flexShrink: 0,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontWeight: 600, fontSize: 13 }}>
            <ArgusIcon name="libreget" size={16} />
            LibreGet
          </span>
          <span style={{ fontSize: 11, color: 'var(--text-muted)' }}>
            1800+ сайтов · Галереи · Cookies · Мост браузера
          </span>
          {tools && (
            <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
              {(['ytdlp', 'gallerydl'] as const).map((tid) => {
                const found = tid === 'ytdlp' ? tools.ytdlp_found : tools.gallerydl_found;
                const path = tid === 'ytdlp' ? tools.ytdlp_path : tools.gallerydl_path;
                const label = tid === 'ytdlp' ? 'yt-dlp' : 'gallery-dl';
                const upd = toolUpdates[tid];
                const isBusy = installingTool === tid || checkingTool === tid;
                const canUpdate = Boolean(upd?.update_available);
                const tip = !found
                  ? `Нажмите, чтобы установить ${label} в UserData/Bin/`
                  : upd
                    ? `${upd.note}${upd.source ? ` · ${upd.source}` : ''}\n${path}`
                    : `${path}\nНажмите, чтобы проверить обновление ${label}`;
                return (
                  <button
                    key={tid}
                    type="button"
                    className="argus-btn xs"
                    onClick={() => {
                      if (!found || canUpdate) void handleInstallTool(tid);
                      else void handleCheckToolUpdate(tid);
                    }}
                    disabled={isBusy}
                    title={tip}
                    style={{
                      color: !found || canUpdate ? 'var(--amber)' : 'var(--emerald)',
                      borderColor: !found || canUpdate ? 'rgba(245,158,11,0.4)' : 'rgba(52,211,153,0.3)',
                    }}
                  >
                    {installingTool === tid
                      ? 'Обновление…'
                      : checkingTool === tid
                        ? 'Проверка…'
                        : !found
                          ? `Установить ${label}`
                          : canUpdate
                            ? `${label} ↑ ${upd?.latest_version}`
                            : `${label}${upd?.local_version ? ` ${upd.local_version}` : ' ✓'}`}
                  </button>
                );
              })}
              <span
                className="badge-pill"
                style={{
                  color: tools.ffmpeg_found ? 'var(--emerald)' : 'var(--text-dim)',
                  borderColor: 'var(--border)',
                }}
                title={tools.ffmpeg_found ? tools.ffmpeg_path : 'ffmpeg нужен для склейки 4K/MP3 и ТВ ремукса'}
              >
                ffmpeg {tools.ffmpeg_found ? '✓' : '—'}
              </span>
            </div>
          )}
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
          <button
            type="button"
            className={`argus-btn xs ${bridge?.running ? 'accent' : ''}`}
            onClick={() => void handleToggleBridge()}
            title={bridge?.endpoint || 'HTTP-мост для перехвата из браузера'}
          >
            <span className={`dot ${bridge?.running ? 'emerald' : 'muted'}`} />
            Мост :{bridge?.port ?? 18765}
            {bridge && bridge.received_count > 0 ? ` (${bridge.received_count})` : ''}
          </button>
          <button
            type="button"
            className="argus-btn xs"
            onClick={() => void handleOpenInAppBrowser()}
            title="Открыть сайт во встроенном WebView-браузере с кнопкой «⬇ В LibreGet»"
          >
            <ArgusIcon name="globe" size={12} />
            Встроенный браузер
          </button>
          <button
            type="button"
            className={`argus-btn xs ${showExtModal ? 'accent' : ''}`}
            onClick={() => setShowExtModal((v) => !v)}
          >
            <ArgusIcon name="layers" size={12} />
            Расширение и Cookies
          </button>
          <button
            type="button"
            className={`argus-btn xs ${showSettings ? 'accent' : ''}`}
            onClick={() => setShowSettings((v) => !v)}
          >
            <ArgusIcon name="sliders" size={12} />
            Настройки
          </button>
        </div>
      </div>

      {/* URL Input, Search Mode & Quality Bar */}
      <div
        style={{
          display: 'flex',
          flexDirection: 'column',
          gap: 6,
          padding: '8px 12px',
          background: 'var(--bg-chrome)',
          borderBottom: '1px solid var(--border)',
          flexShrink: 0,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
          <div className="seg-row" style={{ width: 'auto', flexShrink: 0 }}>
            <button
              type="button"
              className={`seg-btn${inputMode === 'search' ? ' active' : ''}`}
              style={{ height: 26, padding: '0 9px', fontSize: 11.2 }}
              onClick={() => setInputMode('search')}
            >
              Поиск по названию
            </button>
            <button
              type="button"
              className={`seg-btn${inputMode === 'url' ? ' active' : ''}`}
              style={{ height: 26, padding: '0 9px', fontSize: 11.2 }}
              onClick={() => setInputMode('url')}
            >
              Ссылка URL
            </button>
          </div>
          <button type="button" className="argus-btn" onClick={() => void handlePaste()} title="Вставить ссылку из буфера">
            <ArgusIcon name="copy" size={13} />
            Вставить
          </button>
          <input
            type="text"
            className="argus-inp"
            style={{ flex: '1 1 260px', minWidth: 190 }}
            value={urlInput}
            onChange={(e) => {
              const val = e.target.value;
              setUrlInput(val);
              if (/^https?:\/\//i.test(val.trim())) setInputMode('url');
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                const trimmed = urlInput.trim();
                if (inputMode === 'url' || /^https?:\/\//i.test(trimmed)) {
                  void handleProbe();
                } else {
                  void handleSearch();
                }
              }
            }}
            placeholder={
              inputMode === 'url'
                ? 'Вставьте URL видео, плейлиста или галереи (YouTube, VK, RuTube, SoundCloud…)…'
                : 'Введите название клипа, фильма или трека для поиска внутри LibreGet…'
            }
          />
          <select
            className="argus-select"
            value={searchProvider}
            onChange={(e) => setSearchProvider(e.target.value as 'auto' | 'youtube' | 'soundcloud')}
            title="Источник встроенного поиска"
          >
            <option value="auto">Поиск: Все</option>
            <option value="youtube">YouTube</option>
            <option value="soundcloud">SoundCloud</option>
          </select>
          <select
            className="argus-select"
            value={toolChoice}
            onChange={(e) => setToolChoice(e.target.value as LibreGetToolChoice)}
            title="Движок загрузки ссылки"
          >
            <option value="auto">Авто (yt-dlp / gallery-dl)</option>
            <option value="ytdlp">yt-dlp (Видео/Аудио)</option>
            <option value="gallerydl">gallery-dl (Галереи)</option>
          </select>
          <select
            className="argus-select"
            value={quality}
            onChange={(e) => setQuality(e.target.value as LibreGetQualityPreset)}
            title="Качество / формат"
          >
            {QUALITY_OPTIONS.map((q) => (
              <option key={q.id} value={q.id}>
                {q.label}
              </option>
            ))}
          </select>
          <button
            type="button"
            className={`argus-btn ${inputMode === 'search' ? 'primary' : filter === 'search' ? 'accent' : ''}`}
            onClick={() => void handleSearch()}
            disabled={isSearching}
            title="Поиск клипов, фильмов и музыки по названию"
          >
            <ArgusIcon name="search" size={13} />
            {isSearching ? 'Поиск…' : 'Найти'}
          </button>
          <button type="button" className="argus-btn" onClick={() => void handleProbe()} disabled={probing} title="Анализ ссылки">
            <ArgusIcon name="info" size={13} />
            {probing ? 'Анализ…' : 'Проверить'}
          </button>
          <button
            type="button"
            className={`argus-btn ${inputMode === 'url' ? 'primary' : ''}`}
            onClick={() => void handleStartDownload()}
            title="Скачать URL в очередь"
          >
            <ArgusIcon name="libreget" size={13} />
            Скачать
          </button>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', fontSize: 11 }}>
          <span style={{ color: 'var(--text-dim)' }}>Быстрый поиск в LibreGet:</span>
          {(
            [
              { id: 'all', label: 'Все' },
              { id: 'clips', label: 'Клипы / Видео' },
              { id: 'music', label: 'Музыка / Треки' },
              { id: 'movies', label: 'Фильмы / Трейлеры' },
            ] as const
          ).map((cat) => (
            <button
              key={cat.id}
              type="button"
              className={`argus-btn xs${mediaCategory === cat.id ? ' accent' : ''}`}
              onClick={() => {
                setMediaCategory(cat.id);
                setInputMode('search');
                if (urlInput.trim() && !/^https?:\/\//i.test(urlInput.trim())) {
                  void handleSearch(urlInput, cat.id);
                }
              }}
            >
              {cat.label}
            </button>
          ))}
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', fontSize: 11 }}>
          <span style={{ color: 'var(--text-dim)' }}>Подборки:</span>
          {[
            { label: 'Топ русские', query: 'русские хиты 2025 2026', cat: 'music' as const },
            { label: 'Топ иностранные', query: 'top global hits music', cat: 'music' as const },
            { label: 'Новинки РФ', query: 'новые русские песни', cat: 'music' as const },
            { label: 'Русский рок', query: 'русский рок лучшие', cat: 'music' as const },
            { label: 'Ремикс / Спорт', query: 'workout remix hits', cat: 'music' as const },
            { label: 'Чилл / Lo-Fi', query: 'lofi chill beats', cat: 'music' as const },
            { label: 'Саундтреки', query: 'лучшие саундтреки из фильмов', cat: 'music' as const },
            { label: 'Подкасты', query: 'русские подкасты интервью', cat: 'all' as const },
          ].map((preset) => (
            <button
              key={preset.label}
              type="button"
              className={`argus-btn xs${lastSearchQuery === preset.query ? ' accent' : ''}`}
              onClick={() => {
                setInputMode('search');
                setMediaCategory(preset.cat);
                setUrlInput(preset.query);
                void handleSearch(preset.query, preset.cat);
              }}
            >
              {preset.label}
            </button>
          ))}
        </div>
      </div>

      {/* Expandable Browser Extension + Cookies Drawer */}
      {showExtModal && (
        <div
          style={{
            padding: '10px 14px',
            background: 'var(--bg-surface)',
            borderBottom: '1px solid var(--border)',
            display: 'grid',
            gridTemplateColumns: 'repeat(auto-fit, minmax(280px, 1fr))',
            gap: 12,
            flexShrink: 0,
          }}
        >
          <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
            <div style={{ fontWeight: 600, fontSize: 12 }}>
              Расширение для Chrome / Edge / Яндекс / Firefox
            </div>
            <div style={{ fontSize: 11.2, color: 'var(--text-muted)', lineHeight: 1.45 }}>
              1. Нажмите «Экспортировать расширение» — папка{' '}
              <span className="mono">{bridge?.extension_dir || 'UserData/modules/libreget-extension'}</span>{' '}
              откроется автоматически.
              <br />
              2. В браузере откройте <span className="mono">chrome://extensions</span> → включите «Режим разработчика» → «Загрузить распакованное» и укажите эту папку.
              <br />
              3. Расширение автоматически перехватывает потоки <span className="mono">.m3u8 / .mpd / .mp4</span> на вкладке и отправляет URL + Cookies на мост <span className="mono">{bridge?.endpoint}</span>.
            </div>
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', marginTop: 2 }}>
              <button type="button" className="argus-btn accent" onClick={() => void handleExportExtension()}>
                <ArgusIcon name="folder" size={13} />
                Экспортировать расширение и открыть папку
              </button>
              <div style={{ display: 'inline-flex', gap: 4, flex: '1 1 200px' }}>
                <input
                  type="text"
                  className="argus-inp"
                  style={{ flex: 1, height: 26 }}
                  value={browserUrl}
                  onChange={(e) => setBrowserUrl(e.target.value)}
                  placeholder="https://..."
                />
                <button type="button" className="argus-btn" onClick={() => void handleOpenInAppBrowser()}>
                  Открыть внутри AsrX
                </button>
              </div>
            </div>
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
            <div style={{ fontWeight: 600, fontSize: 12 }}>
              Импорт Cookies для приватных сайтов и обхода 18+ / авторизации
            </div>
            <div style={{ display: 'flex', gap: 6 }}>
              <input
                type="text"
                className="argus-inp"
                style={{ width: 170, height: 26 }}
                value={cookieDomain}
                onChange={(e) => setCookieDomain(e.target.value)}
                placeholder="Домен (vk.com, youtube.com)"
              />
              <button type="button" className="argus-btn accent" onClick={() => void handleImportCookies()}>
                Сохранить Cookies
              </button>
            </div>
            <textarea
              className="argus-inp"
              rows={2}
              style={{ height: 52, padding: '6px 8px', resize: 'vertical', fontFamily: 'var(--font-mono)', fontSize: 11 }}
              value={cookieText}
              onChange={(e) => setCookieText(e.target.value)}
              placeholder="Вставьте cookies в формате Netscape (# Netscape HTTP Cookie File...) или строку Cookie: key=val; ..."
            />
          </div>
        </div>
      )}

      {/* Expandable LibreGet Settings Drawer */}
      {showSettings && cfg && (
        <div
          style={{
            padding: '10px 14px',
            background: 'var(--bg-surface)',
            borderBottom: '1px solid var(--border)',
            display: 'flex',
            flexDirection: 'column',
            gap: 8,
            flexShrink: 0,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
            <span style={{ fontSize: 11.5, color: 'var(--text-muted)', minWidth: 110 }}>Папка загрузок:</span>
            <input
              type="text"
              className="argus-inp"
              style={{ flex: '1 1 280px', height: 26 }}
              value={cfg.save_dir}
              onChange={(e) => setCfg({ ...cfg, save_dir: e.target.value })}
              placeholder={tools?.save_dir || 'По умолчанию: UserData/Downloads/LibreGet'}
            />
            <button
              type="button"
              className="argus-btn"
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
              className="argus-btn"
              onClick={() => void libregetBridge.openFolder(cfg.save_dir || tools?.save_dir)}
            >
              <ArgusIcon name="folder" size={12} />
              Открыть папку
            </button>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 14, flexWrap: 'wrap', fontSize: 11.8 }}>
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
              Использовать прокси AWG / Tor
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
              Отдавать файлы в Lampa ТВ и DLNA
            </label>
            <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
              Порт моста:
              <input
                type="number"
                className="argus-inp"
                style={{ width: 72, height: 24 }}
                value={cfg.bridge_port}
                onChange={(e) => setCfg({ ...cfg, bridge_port: Number(e.target.value) || 18765 })}
              />
            </label>
            <button
              type="button"
              className="argus-btn primary"
              style={{ marginLeft: 'auto' }}
              onClick={() => void handleSaveConfig({ ...cfg, default_quality: quality, embed_subs: embedSubs })}
            >
              Сохранить настройки
            </button>
          </div>
        </div>
      )}

      {/* Analyzed Probe Preview Card */}
      {probe && (
        <div
          style={{
            margin: '10px 12px 2px',
            padding: 12,
            borderRadius: 'var(--radius)',
            background: 'var(--bg-surface)',
            border: '1px solid rgba(var(--accent-rgb), 0.42)',
            display: 'flex',
            gap: 12,
            flexWrap: 'wrap',
            alignItems: 'center',
            flexShrink: 0,
          }}
        >
          {probe.thumbnail ? (
            <img
              src={probe.thumbnail}
              alt=""
              style={{ width: 128, height: 72, objectFit: 'cover', borderRadius: 4, border: '1px solid var(--border)' }}
            />
          ) : null}
          <div style={{ flex: '1 1 260px', minWidth: 0, display: 'flex', flexDirection: 'column', gap: 4 }}>
            <div style={{ fontWeight: 600, fontSize: 13.5, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
              {probe.title}
            </div>
            <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', fontSize: 11.2, color: 'var(--text-muted)' }}>
              <span>{probe.extractor}</span>
              {probe.uploader && <span>· {probe.uploader}</span>}
              {probe.duration_str && <span>· {probe.duration_str}</span>}
              {probe.is_playlist && <span>· Плейлист ({probe.playlist_count})</span>}
              {probe.proxy_used && <span style={{ color: 'var(--accent)' }}>· Прокси: {probe.proxy_used}</span>}
            </div>
            {probe.already_downloaded_path && (
              <div style={{ fontSize: 11.2, color: 'var(--amber)' }}>
                Уже скачано ранее: {probe.already_downloaded_path}
              </div>
            )}
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap', marginTop: 4 }}>
              {probe.formats.length > 0 && (
                <select
                  className="argus-select"
                  style={{ maxWidth: 320 }}
                  value={selectedFormatId}
                  onChange={(e) => setSelectedFormatId(e.target.value)}
                >
                  <option value="">По выбранному пресету ({quality})</option>
                  {probe.formats.map((f) => (
                    <option key={f.format_id} value={f.format_id}>
                      {f.resolution} · {f.ext.toUpperCase()}
                      {f.fps ? ` ${Math.round(f.fps)}fps` : ''}
                      {f.filesize_mb ? ` (~${f.filesize_mb.toFixed(1)} МБ)` : ''}
                      {f.has_video && !f.has_audio ? ' [без звука -> склейка]' : ''}
                    </option>
                  ))}
                </select>
              )}
              {probe.subtitles.length > 0 && (
                <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, fontSize: 11.5, cursor: 'pointer' }}>
                  <input type="checkbox" checked={embedSubs} onChange={(e) => setEmbedSubs(e.target.checked)} />
                  Субтитры ({probe.subtitles.slice(0, 4).join(', ')})
                </label>
              )}
              <button type="button" className="argus-btn primary" onClick={() => void handleStartDownload({ useProbe: true })}>
                <ArgusIcon name="libreget" size={13} />
                Начать загрузку
              </button>
              <button type="button" className="argus-btn" onClick={() => setProbe(null)}>
                Скрыть
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Filter & Queue Header */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 8,
          padding: '8px 12px',
          borderBottom: '1px solid var(--border-soft)',
          flexWrap: 'wrap',
          flexShrink: 0,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
          {(
            [
              ['all', `Все (${counts.all})`],
              ['active', `Активные (${counts.active})`],
              ['done', `Готовые (${counts.done})`],
              ['error', `Ошибки (${counts.error})`],
            ] as [QueueFilter, string][]
          ).map(([fid, flabel]) => (
            <button
              key={fid}
              type="button"
              className={`argus-btn xs ${filter === fid ? 'accent' : ''}`}
              onClick={() => setFilter(fid)}
            >
              {flabel}
            </button>
          ))}
          {(searchResults.length > 0 || isSearching || filter === 'search') && (
            <button
              type="button"
              className={`argus-btn xs ${filter === 'search' ? 'accent' : ''}`}
              onClick={() => setFilter('search')}
              style={{ color: 'var(--accent)', borderColor: filter === 'search' ? 'var(--accent)' : 'rgba(var(--accent-rgb),0.35)' }}
            >
              <ArgusIcon name="search" size={11} />
              {isSearching ? 'Поиск…' : `Результаты (${searchResults.length})`}
            </button>
          )}
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <input
            type="text"
            className="argus-inp"
            style={{ width: 200, height: 24, fontSize: 11.5 }}
            value={taskSearch}
            onChange={(e) => setTaskSearch(e.target.value)}
            placeholder="Фильтр по названию…"
          />
          <button
            type="button"
            className="argus-btn xs"
            onClick={() =>
              void libregetBridge.openFolder(cfg?.save_dir || tools?.save_dir).catch(() => undefined)
            }
          >
            <ArgusIcon name="folder" size={12} />
            Папка LibreGet
          </button>
          {counts.done + counts.error > 0 && (
            <button
              type="button"
              className="argus-btn xs"
              onClick={() =>
                void libregetBridge.clearCompleted().then(() => refreshAll())
              }
            >
              Очистить готовые
            </button>
          )}
        </div>
      </div>

      {/* Tasks List / Search Results */}
      <div style={{ flex: 1, minHeight: 0, overflowY: 'auto', padding: 12, display: 'flex', flexDirection: 'column', gap: 8 }}>
        {filter === 'search' ? (
          isSearching ? (
            <div
              style={{
                margin: '36px auto',
                maxWidth: 480,
                padding: 24,
                textAlign: 'center',
                borderRadius: 'var(--radius)',
                border: '1px dashed rgba(var(--accent-rgb), 0.4)',
                background: 'var(--bg-surface)',
                color: 'var(--text-muted)',
              }}
            >
              <div
                style={{
                  fontSize: 13.5,
                  fontWeight: 600,
                  color: 'var(--accent)',
                  marginBottom: 8,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  gap: 8,
                }}
              >
                <span className="dot pulse accent" />
                Поиск «{lastSearchQuery}»…
              </div>
              <div style={{ fontSize: 11.5 }}>
                Запрос отправлен в {searchProvider === 'soundcloud' ? 'SoundCloud' : 'YouTube'} через yt-dlp. Получение списка и метаданных…
              </div>
            </div>
          ) : searchResults.length === 0 ? (
            <div
              style={{
                margin: '36px auto',
                maxWidth: 480,
                padding: 24,
                textAlign: 'center',
                borderRadius: 'var(--radius)',
                border: '1px dashed var(--border)',
                background: 'var(--bg-surface)',
                color: 'var(--text-muted)',
                fontSize: 12,
                lineHeight: 1.5,
              }}
            >
              <div style={{ fontWeight: 600, color: 'var(--text)', marginBottom: 6 }}>
                Ничего не найдено
              </div>
              По запросу «{lastSearchQuery}» результатов нет. Попробуйте уточнить формулировку или сменить источник (YouTube / SoundCloud).
            </div>
          ) : (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  padding: '0 4px',
                  fontSize: 11.5,
                  color: 'var(--text-muted)',
                }}
              >
                <span>
                  Найдено <strong>{searchResults.length}</strong> результатов по запросу «
                  <span style={{ color: 'var(--text)' }}>{lastSearchQuery}</span>»:
                </span>
                <span style={{ fontSize: 11, color: 'var(--text-dim)' }}>
                  Качество: {QUALITY_OPTIONS.find((q) => q.id === quality)?.label}
                </span>
              </div>
              {searchResults.map((item) => (
                <div
                  key={item.id || item.url}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 12,
                    padding: '8px 12px',
                    borderRadius: 'var(--radius)',
                    background: 'var(--bg-surface)',
                    border: '1px solid var(--border)',
                    flexWrap: 'wrap',
                  }}
                >
                  <div
                    style={{
                      position: 'relative',
                      width: 96,
                      height: 56,
                      flexShrink: 0,
                      borderRadius: 4,
                      overflow: 'hidden',
                      background: 'var(--bg-elevated)',
                      border: '1px solid var(--border)',
                    }}
                  >
                    {item.thumbnail ? (
                      <img
                        src={item.thumbnail}
                        alt=""
                        style={{ width: '100%', height: '100%', objectFit: 'cover' }}
                      />
                    ) : (
                      <div
                        style={{
                          width: '100%',
                          height: '100%',
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                          fontSize: 10,
                          color: 'var(--text-dim)',
                        }}
                      >
                        {item.provider}
                      </div>
                    )}
                    {item.duration_str && item.duration_str !== '—' && (
                      <span
                        style={{
                          position: 'absolute',
                          right: 3,
                          bottom: 3,
                          padding: '1px 4px',
                          borderRadius: 3,
                          background: 'rgba(0,0,0,0.82)',
                          color: '#fff',
                          fontSize: 9.8,
                          fontWeight: 600,
                          fontFamily: 'var(--font-mono)',
                        }}
                      >
                        {item.duration_str}
                      </span>
                    )}
                    <span
                      style={{
                        position: 'absolute',
                        left: 3,
                        top: 3,
                        padding: '1px 4px',
                        borderRadius: 3,
                        background:
                          item.provider === 'SoundCloud'
                            ? 'rgba(245,158,11,0.9)'
                            : 'rgba(239,68,68,0.9)',
                        color: '#fff',
                        fontSize: 8.8,
                        fontWeight: 700,
                        textTransform: 'uppercase',
                      }}
                    >
                      {item.provider}
                    </span>
                  </div>

                  <div style={{ flex: '1 1 240px', minWidth: 0, display: 'flex', flexDirection: 'column', gap: 3 }}>
                    <div
                      style={{
                        fontWeight: 600,
                        fontSize: 12.8,
                        color: 'var(--text)',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                      title={item.title}
                    >
                      {item.title}
                    </div>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 11.2, color: 'var(--text-muted)' }}>
                      <span>{item.uploader}</span>
                      {item.view_count > 0 && (
                        <span>
                          ·{' '}
                          {item.view_count >= 1_000_000
                            ? `${(item.view_count / 1_000_000).toFixed(1)}M`
                            : item.view_count >= 1_000
                            ? `${(item.view_count / 1_000).toFixed(0)}K`
                            : item.view_count}{' '}
                          просмотров
                        </span>
                      )}
                    </div>
                  </div>

                  <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap', marginLeft: 'auto' }}>
                    <button
                      type="button"
                      className="argus-btn primary xs"
                      onClick={() => void handleDownloadSearchResult(item)}
                      title="Скачать в очередь в выбранном качестве"
                    >
                      <ArgusIcon name="libreget" size={11} />
                      Скачать
                    </button>
                    <button
                      type="button"
                      className="argus-btn xs"
                      onClick={() => void handleProbeSearchResult(item)}
                      title="Выбрать разрешение или битрейт (проверить форматы)"
                    >
                      <ArgusIcon name="info" size={11} />
                      Форматы
                    </button>
                    <button
                      type="button"
                      className="argus-btn xs"
                      onClick={() => void handlePlayAudioSearchResult(item)}
                      title="Слушать только аудио в мини-плеере"
                    >
                      <ArgusIcon name="music" size={11} />
                      Аудио
                    </button>
                    <button
                      type="button"
                      className="argus-btn xs"
                      onClick={() => void handlePlaySearchResult(item)}
                      title="Воспроизвести видео в плеере"
                    >
                      <ArgusIcon name="play" size={11} />
                      В плеер
                    </button>
                    <button
                      type="button"
                      className="argus-btn xs"
                      onClick={() => void handleCastSearchResult(item)}
                      title="Транслировать на Smart TV"
                    >
                      <ArgusIcon name="cast" size={11} />
                      На ТВ
                    </button>
                    <button
                      type="button"
                      className="argus-btn xs"
                      onClick={() => {
                        if (navigator.clipboard) void navigator.clipboard.writeText(item.url);
                        onToast('Ссылка скопирована');
                      }}
                      title="Скопировать ссылку"
                    >
                      <ArgusIcon name="copy" size={11} />
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )
        ) : visibleTasks.length === 0 ? (
          <div
            style={{
              margin: '32px auto',
              maxWidth: 520,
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
            <div style={{ fontWeight: 600, color: 'var(--text)', marginBottom: 6 }}>
              Очередь LibreGet пуста
            </div>
            Вставьте ссылку сверху, откройте сайт во встроенном браузере (с кнопкой «⬇ В LibreGet») или подключите расширение Chrome/Edge/Firefox на мост <span className="mono">{bridge?.endpoint || 'http://127.0.0.1:18765'}</span>.
            <br />
            Готовые видео и аудио автоматически видны в <strong>Lampa ТВ</strong>, по <strong>DLNA</strong> и запускаются в <strong>mpv</strong>.
          </div>
        ) : (
          visibleTasks.map((t) => {
            const st = statusBadge(t.status);
            const isVideoOrAudio = t.status === 'done' && Boolean(t.file_path) && t.ext !== 'gallery';
            return (
              <div
                key={t.id}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 10,
                  padding: '9px 11px',
                  borderRadius: 'var(--radius)',
                  background: 'var(--bg-surface)',
                  border: '1px solid var(--border)',
                  flexWrap: 'wrap',
                }}
              >
                {t.thumb_url ? (
                  <img
                    src={t.thumb_url}
                    alt=""
                    style={{ width: 64, height: 38, objectFit: 'cover', borderRadius: 4, border: '1px solid var(--border)', flexShrink: 0 }}
                  />
                ) : (
                  <div
                    style={{
                      width: 64,
                      height: 38,
                      borderRadius: 4,
                      border: '1px solid var(--border)',
                      background: 'var(--bg-elevated)',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      fontSize: 10.5,
                      fontWeight: 600,
                      color: 'var(--accent)',
                      flexShrink: 0,
                      textTransform: 'uppercase',
                    }}
                  >
                    {t.ext || t.tool}
                  </div>
                )}

                <div style={{ flex: '1 1 260px', minWidth: 0, display: 'flex', flexDirection: 'column', gap: 4 }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                    <span
                      style={{
                        fontWeight: 600,
                        fontSize: 12.8,
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                      title={t.title}
                    >
                      {t.title}
                    </span>
                    <span
                      style={{
                        fontSize: 10.5,
                        padding: '1px 6px',
                        borderRadius: 999,
                        color: st.color,
                        background: st.bg,
                        flexShrink: 0,
                      }}
                    >
                      {st.label}
                    </span>
                  </div>

                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 11, color: 'var(--text-muted)', flexWrap: 'wrap' }}>
                    <span>{t.extractor || t.tool}</span>
                    <span>· {t.quality}</span>
                    {t.size_bytes > 0 && <span className="tnum">· {formatBytesMb(t.size_bytes)}</span>}
                    {t.speed_text && <span className="tnum" style={{ color: 'var(--accent)' }}>· {t.speed_text}</span>}
                    {t.eta_text && t.status === 'downloading' && <span className="tnum">· ETA {t.eta_text}</span>}
                    {t.cookie_domain && <span>· 🍪 {t.cookie_domain}</span>}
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

                  {t.error_msg && (
                    <div style={{ fontSize: 11, color: 'var(--rose)' }}>{t.error_msg}</div>
                  )}
                </div>

                <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexShrink: 0, flexWrap: 'wrap' }}>
                  {isVideoOrAudio && (
                    <>
                      <button
                        type="button"
                        className="argus-btn xs accent"
                        onClick={() =>
                          void libregetBridge
                            .playFile(t.file_path)
                            .then((msg) => onToast(msg))
                            .catch((err) => onToast(err instanceof Error ? err.message : String(err)))
                        }
                        title="Воспроизвести через mpv / плеер"
                      >
                        <ArgusIcon name="play" size={11} />
                        Смотреть
                      </button>
                      <button
                        type="button"
                        className="argus-btn xs"
                        onClick={() => void handleCastTask(t)}
                        title="Отправить на Smart TV (Samsung / Philips / DLNA)"
                      >
                        <ArgusIcon name="tv" size={11} />
                        На ТВ
                      </button>
                    </>
                  )}
                  {(t.file_path || t.output_dir) && (
                    <button
                      type="button"
                      className="argus-btn xs"
                      onClick={() => void libregetBridge.openFolder(t.file_path || t.output_dir)}
                      title="Открыть папку с файлом"
                    >
                      <ArgusIcon name="folder" size={11} />
                    </button>
                  )}
                  {(t.status === 'downloading' || t.status === 'queued') && (
                    <button
                      type="button"
                      className="argus-btn xs"
                      onClick={() =>
                        void libregetBridge.pauseTask(t.id).then(() => refreshAll())
                      }
                      title="Остановить / пауза"
                    >
                      <ArgusIcon name="pause" size={11} />
                    </button>
                  )}
                  {(t.status === 'error' || t.status === 'paused') && (
                    <button
                      type="button"
                      className="argus-btn xs"
                      onClick={() =>
                        void libregetBridge.retryTask(t.id).then(() => refreshAll())
                      }
                      title="Повторить загрузку"
                    >
                      <ArgusIcon name="refresh" size={11} />
                    </button>
                  )}
                  <button
                    type="button"
                    className="argus-btn xs"
                    onClick={() =>
                      void libregetBridge
                        .removeTask(t.id)
                        .then(() => setTasks((prev) => prev.filter((x) => x.id !== t.id)))
                    }
                    title="Удалить из списка"
                  >
                    <ArgusIcon name="trash" size={11} />
                  </button>
                </div>
              </div>
            );
          })
        )}
      </div>
    </div>
  );
};
