import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { libregetBridge } from '../../api/libregetBridge';
import { tauriBridge } from '../../api/tauriBridge';
import type {
  LibreGetBridgeStatus,
  LibreGetConfig,
  LibreGetProbeResult,
  LibreGetQualityPreset,
  LibreGetTask,
  LibreGetToolChoice,
  LibreGetToolsStatus,
} from '../../types/libreget';
import { ArgusIcon } from '../ArgusIcon';

interface LibreGetViewProps {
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

type QueueFilter = 'all' | 'active' | 'done' | 'error';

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

export const LibreGetView: React.FC<LibreGetViewProps> = ({ onToast, onCastUrlToTv }) => {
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

  const [cfg, setCfg] = useState<LibreGetConfig | null>(null);
  const [tools, setTools] = useState<LibreGetToolsStatus | null>(null);
  const [bridge, setBridge] = useState<LibreGetBridgeStatus | null>(null);
  const [installingTool, setInstallingTool] = useState<string | null>(null);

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

  const handleProbe = async () => {
    const raw = urlInput.trim();
    if (!raw) {
      onToast('Вставьте ссылку на видео, аудио или галерею');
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
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    } finally {
      setInstallingTool(null);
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
              <button
                type="button"
                className="argus-btn xs"
                onClick={() => !tools.ytdlp_found && void handleInstallTool('ytdlp')}
                disabled={installingTool === 'ytdlp'}
                title={tools.ytdlp_found ? tools.ytdlp_path : 'Нажмите, чтобы скачать yt-dlp'}
                style={{
                  color: tools.ytdlp_found ? 'var(--emerald)' : 'var(--amber)',
                  borderColor: tools.ytdlp_found ? 'rgba(52,211,153,0.3)' : 'rgba(245,158,11,0.4)',
                }}
              >
                {installingTool === 'ytdlp' ? 'Установка…' : tools.ytdlp_found ? 'yt-dlp ✓' : 'Установить yt-dlp'}
              </button>
              <button
                type="button"
                className="argus-btn xs"
                onClick={() => !tools.gallerydl_found && void handleInstallTool('gallerydl')}
                disabled={installingTool === 'gallerydl'}
                title={tools.gallerydl_found ? tools.gallerydl_path : 'Нажмите, чтобы скачать gallery-dl'}
                style={{
                  color: tools.gallerydl_found ? 'var(--emerald)' : 'var(--amber)',
                  borderColor: tools.gallerydl_found ? 'rgba(52,211,153,0.3)' : 'rgba(245,158,11,0.4)',
                }}
              >
                {installingTool === 'gallerydl' ? 'Установка…' : tools.gallerydl_found ? 'gallery-dl ✓' : 'Установить gallery-dl'}
              </button>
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

      {/* URL Input & Quality Bar */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 6,
          padding: '8px 12px',
          background: 'var(--bg-chrome)',
          borderBottom: '1px solid var(--border)',
          flexWrap: 'wrap',
          flexShrink: 0,
        }}
      >
        <button type="button" className="argus-btn" onClick={() => void handlePaste()} title="Вставить ссылку из буфера">
          <ArgusIcon name="copy" size={13} />
          Вставить
        </button>
        <input
          type="text"
          className="argus-inp"
          style={{ flex: '1 1 280px', minWidth: 200 }}
          value={urlInput}
          onChange={(e) => setUrlInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void handleProbe();
          }}
          placeholder="Вставьте URL видео, плейлиста, аудио или галереи (YouTube, VK, RuTube, Twitch, Pixiv, Reddit…)"
        />
        <select
          className="argus-select"
          value={toolChoice}
          onChange={(e) => setToolChoice(e.target.value as LibreGetToolChoice)}
          title="Движок загрузки"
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
        <button type="button" className="argus-btn" onClick={() => void handleProbe()} disabled={probing}>
          <ArgusIcon name="search" size={13} />
          {probing ? 'Анализ…' : 'Проверить'}
        </button>
        <button type="button" className="argus-btn primary" onClick={() => void handleStartDownload()}>
          <ArgusIcon name="libreget" size={13} />
          Скачать
        </button>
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

      {/* Tasks List */}
      <div style={{ flex: 1, minHeight: 0, overflowY: 'auto', padding: 12, display: 'flex', flexDirection: 'column', gap: 8 }}>
        {visibleTasks.length === 0 ? (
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
