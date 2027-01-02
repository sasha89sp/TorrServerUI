import React, { useEffect, useState } from 'react';
import { metadataBridge } from '../api/metadataBridge';
import type { DesignConfig, LayoutConfig, MediaRow, TabId, ZoneId } from '../types/argus';
import { DEFAULT_METADATA_SETTINGS, type MetadataSettingsConfig, type ResolvedMetadata } from '../types/metadata';
import type { PlaylistRecord } from '../types/stage3';
import type { DownloadSettingsConfig } from '../types/modules234';
import { ArgusIcon } from './ArgusIcon';
import { isLikelySeriesRow } from '../utils/mediaEpisodes';
import { cleanMediaDescription, isRawOrPlaceholderDesc } from '../utils/mediaText';
import { buildPosterCandidates, logPosterLoadFailure } from '../utils/posterFallback';
import { UiBadge } from './primitives/UiBadge';
import { UiButton } from './primitives/UiControl';
import { UiSurface } from './primitives/UiSurface';
import { DownloadsInspectorTabs, type DlInspectorTab } from './workspace/DownloadsInspectorTabs';

interface RightInspectorProps {
  row: MediaRow | null;
  design: DesignConfig;
  layout: LayoutConfig;
  overlayMode: boolean;
  overlayOpen: boolean;
  onCloseOverlay: () => void;
  onOpenZoneModal: (zone: ZoneId) => void;
  onPlayRow: (row: MediaRow) => void;
  onRowAction: (actionId: string, row: MediaRow) => void;
  onUpdateNote: (id: string, note: string) => void;
  onSaveNote?: (row: MediaRow) => void;
  onToast: (msg: string) => void;
  editMode: boolean;
  activeTab?: TabId;
  onPlayFile?: (row: MediaRow, fileIndex: number) => void;
  onOpenTrailer?: (row: MediaRow) => void;
  onQuickSearch?: (query: string) => void;
  onLeft?: boolean;
  onSwapSides?: () => void;
  playlists?: PlaylistRecord[];
  playlistLinks?: Record<string, string[]>;
  activePlaylistId?: string;
  activePlaylistName?: string;
  onToggleTorrentPlaylist?: (playlistId: string, infohash: string, assigned: boolean) => void;
  onMoveBetweenPlaylists?: (fromPlaylistId: string, toPlaylistId: string, row: MediaRow) => Promise<void> | void;
  onOpenPlaylistsManager?: () => void;
  onRefreshInfo?: (row: MediaRow) => void;
  onCastToTv?: (row: MediaRow, controlUrl?: string) => void;
  onOpenTvPicker?: (row: MediaRow, anchor: { x: number; y: number }) => void;
  onExportM3u?: (row: MediaRow) => void;
  forceHidden?: boolean;
  downloadCfg?: DownloadSettingsConfig;
  onUpdateDownloadCfg?: (next: DownloadSettingsConfig) => void;
  lanInfo?: { lanIp: string; port: number };
  lanBridgeRunning?: boolean;
  onToggleLanBridge?: (enable: boolean) => void;
  freeDiskGb?: number;
  downloadRows?: MediaRow[];
  onOpenStorageSettings?: () => void;
  onMetadataResolved?: (row: MediaRow, meta: ResolvedMetadata, forceOverwrite?: boolean) => void;
  playState?: 'playing' | 'paused' | 'idle';
  embedded?: boolean;
  onHidePanel?: () => void;
  enginesBooted?: boolean;
}

type InspectorTab = 'overview' | 'files' | 'peers' | 'frames';
const checkedMetaInSession = new Set<string>();

export const RightInspector: React.FC<RightInspectorProps> = ({
  row,
  design,
  layout,
  overlayMode,
  overlayOpen,
  onCloseOverlay,
  onOpenZoneModal,
  onPlayRow,
  onRowAction,
  onUpdateNote,
  onSaveNote,
  onToast,
  editMode,
  activeTab,
  onPlayFile,
  onOpenTrailer,
  onQuickSearch,
  onLeft = false,
  onSwapSides,
  playlists,
  playlistLinks,
  activePlaylistId,
  activePlaylistName,
  onToggleTorrentPlaylist,
  onMoveBetweenPlaylists,
  onOpenPlaylistsManager,
  onRefreshInfo,
  onCastToTv,
  onOpenTvPicker,
  onExportM3u,
  forceHidden = false,
  downloadCfg,
  onUpdateDownloadCfg,
  lanInfo,
  lanBridgeRunning = false,
  onToggleLanBridge,
  freeDiskGb = 0,
  downloadRows = [],
  onOpenStorageSettings,
  onMetadataResolved,
  playState = 'idle',
  embedded = false,
  onHidePanel,
  enginesBooted = true,
}) => {
  const [tab, setTab] = useState<InspectorTab>('overview');
  const [dlTab, setDlTab] = useState<DlInspectorTab>('file');
  const [onlyVideo, setOnlyVideo] = useState(false);
  const [selectedFiles, setSelectedFiles] = useState<Set<string>>(() => new Set());
  const [dragOver, setDragOver] = useState(false);
  const [resolvedMetaState, setResolvedMetaState] = useState<{
    rowId: string;
    meta: ResolvedMetadata;
  } | null>(null);
  const resolvedMeta =
    row && resolvedMetaState && resolvedMetaState.rowId === row.id
      ? resolvedMetaState.meta
      : null;
  const [posterCandIdx, setPosterCandIdx] = useState(0);
  const [posterRefreshing, setPosterRefreshing] = useState(false);
  const [metaCfg, setMetaCfg] = useState<MetadataSettingsConfig>(DEFAULT_METADATA_SETTINGS);

  const posterProxyBase = lanBridgeRunning ? `http://127.0.0.1:${lanInfo?.port || 8091}` : '';
  const posterCandidates = React.useMemo(
    () =>
      buildPosterCandidates(
        resolvedMeta?.poster_url || row?.poster_url,
        resolvedMeta?.imdb_id || row?.imdb_id,
        posterProxyBase
      ),
    [resolvedMeta?.poster_url, row?.poster_url, resolvedMeta?.imdb_id, row?.imdb_id, posterProxyBase]
  );
  const activePosterUrl = posterCandidates[posterCandIdx];

  const handleForceRefreshPoster = () => {
    if (!row || posterRefreshing) return;
    setPosterRefreshing(true);
    setPosterCandIdx(0);
    const metaSessionKey = row.infohash ? row.infohash.trim().toLowerCase() : row.title;
    checkedMetaInSession.add(metaSessionKey);
    const topicMatch = row.description?.match(/https?:\/\/[^\s()]*rutor[^\s()]*\/torrent\/\d+[^\s()]*/i);
    const topicUrl = row.topic_url || (topicMatch ? topicMatch[0] : null);
    void metadataBridge
      .resolveMediaMetadata(
        row.raw_name || row.title,
        row.year > 1900 ? row.year : null,
        isLikelySeriesRow(row),
        true,
        row.infohash,
        topicUrl
      )
      .then((res) => {
        if (res) {
          setResolvedMetaState({ rowId: row.id, meta: res });
          setPosterCandIdx(0);
          onMetadataResolved?.(row, res, true);
          onToast(res.poster_url || res.kp_rating != null || res.imdb_rating != null ? 'Инфо и метаданные обновлены' : 'Новые метаданные не найдены');
        } else {
          onToast('Метаданные не найдены');
        }
      })
      .finally(() => setPosterRefreshing(false));
  };

  useEffect(() => {
    let alive = true;
    void metadataBridge.loadConfig().then((c) => {
      if (alive) setMetaCfg(c);
    });
    const onChange = (e: Event) => {
      const detail = (e as CustomEvent<MetadataSettingsConfig>).detail;
      if (detail) setMetaCfg(detail);
    };
    window.addEventListener('asrx:meta-settings-changed', onChange);
    return () => {
      alive = false;
      window.removeEventListener('asrx:meta-settings-changed', onChange);
    };
  }, []);

  useEffect(() => {
    setPosterCandIdx(0);
    setResolvedMetaState(null);
    if (!row) {
      setSelectedFiles(new Set());
      return;
    }
    const initialFiles = Array.isArray(row.files) ? row.files : [];
    setSelectedFiles(new Set(initialFiles.slice(0, 1)));
    const isMusic = row.type === 'Трек' || row.type === 'Альбом' || row.type === 'Плейлист';
    if (isMusic || row.not_in_matrix || !metaCfg.auto_fetch || !enginesBooted) return;
    const hasRealDesc = !isRawOrPlaceholderDesc(row.description);
    const hasCompleteMeta =
      Boolean(row.poster_url) && row.kp != null && row.imdb != null && hasRealDesc;
    const hasPosterAndDesc = Boolean(row.poster_url) && hasRealDesc;
    const policy = metaCfg.selected_fetch_policy || 'cache_first';
    const metaSessionKey = row.infohash ? row.infohash.trim().toLowerCase() : row.title;
    if (
      (policy === 'cache_first' && (hasCompleteMeta || checkedMetaInSession.has(metaSessionKey))) ||
      (policy === 'poster_desc_ok' && (hasPosterAndDesc || checkedMetaInSession.has(metaSessionKey)))
    ) {
      return;
    }
    checkedMetaInSession.add(metaSessionKey);
    let alive = true;
    const reqRowId = row.id;
    const topicMatch = row.description?.match(/https?:\/\/[^\s()]*rutor[^\s()]*\/torrent\/\d+[^\s()]*/i);
    const topicUrl = row.topic_url || (topicMatch ? topicMatch[0] : null);
    void metadataBridge
      .resolveMediaMetadata(
        row.raw_name || row.title,
        row.year > 1900 ? row.year : null,
        isLikelySeriesRow(row),
        policy === 'always_refresh',
        row.infohash,
        topicUrl
      )
      .then((res) => {
        if (alive && res) {
          setResolvedMetaState({ rowId: reqRowId, meta: res });
          onMetadataResolved?.(row, res);
        }
      });
    return () => {
      alive = false;
    };
  }, [row?.id, row?.infohash, metaCfg.auto_fetch, metaCfg.selected_fetch_policy, enginesBooted]);

  if (!embedded && (forceHidden || !layout.zones.inspector.visible)) return null;
  if (!embedded && overlayMode && !overlayOpen) return null;

  const gridMode =
    layout.zones.inspector.grid === 'inherit' ? design.grid.mode : layout.zones.inspector.grid;

  const rowFiles = Array.isArray(row?.files) ? row.files : [];
  const isMusicRow = row?.type === 'Трек' || row?.type === 'Альбом' || row?.type === 'Плейлист';
  const isOnlineMusic = Boolean(isMusicRow && row && rowFiles.length === 0 && row.tracker !== 'rqbit');
  const activeInspTab: InspectorTab = isOnlineMusic ? 'overview' : tab;
  const healthPct = row
    ? Math.max(5, Math.min(100, Math.round((row.seeds / Math.max(1, row.seeds + row.leechers)) * 100)))
    : 0;
  const progressPct = row ? Math.max(0, Math.min(100, Math.round(row.progress))) : 0;
  const peersUnchecked = Boolean(
    row && row.seeds === 0 && row.leechers === 0 && !row.seeds_updated_at
  );

  const toggleFile = (file: string) => {
    setSelectedFiles((prev) => {
      const next = new Set(prev);
      if (next.has(file)) next.delete(file);
      else next.add(file);
      return next;
    });
  };

  const innerContent = (
    <>
        <div className="z6-tabs">
          <div style={{ display: 'flex', height: '100%' }}>
            {activeTab === 'offline_downloads'
              ? (
                  [
                    ['file', 'Файл'],
                    ['tv', 'ТВ/LAN'],
                    ['engine', 'Движок'],
                    ['space', 'Место'],
                  ] as [DlInspectorTab, string][]
                ).map(([id, label]) => (
                  <button
                    key={id}
                    type="button"
                    className={`z6-tab${dlTab === id ? ' active' : ''}`}
                    onClick={() => setDlTab(id)}
                  >
                    {label}
                  </button>
                ))
              : (
                  (isOnlineMusic
                    ? ([['overview', 'Обзор']] as [InspectorTab, string][])
                    : ([
                        ['overview', 'Обзор'],
                        ['files', row && (rowFiles.length > 0 || row.size_gb <= 0) ? `Файлы (${rowFiles.length})` : 'Файлы'],
                        ['peers', 'Пиры'],
                        ['frames', 'Кадры'],
                      ] as [InspectorTab, string][])
                  )
                ).map(([id, label]) => (
                  <button
                    key={id}
                    type="button"
                    className={`z6-tab${activeInspTab === id ? ' active' : ''}`}
                    onClick={() => setTab(id)}
                  >
                    {label}
                  </button>
                ))}
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 2 }}>
            {!overlayMode && onSwapSides && (
              <button
                type="button"
                draggable
                className="btn-icon gear-btn dnd-grip"
                style={{ width: 20, height: 20 }}
                onDragStart={(e) => {
                  e.dataTransfer.setData('text/asrx-panel', 'right');
                  e.dataTransfer.effectAllowed = 'move';
                }}
                onClick={onSwapSides}
                title="Перетащите к противоположной панели или нажмите, чтобы поменять стороны"
              >
                <ArgusIcon name="grip" size={12} />
              </button>
            )}
            <button
              type="button"
              className="btn-icon gear-btn"
              onClick={() => onOpenZoneModal('inspector')}
              title="Настройки правого меню в Настройках"
            >
              <ArgusIcon name="gear" size={13} />
            </button>
            {onHidePanel && !overlayMode && (
              <button
                type="button"
                className="slot-hide-btn"
                onClick={onHidePanel}
                title="Скрыть правое меню (центр расширится)"
              >
                Скрыть
              </button>
            )}
            {overlayMode && (
              <button type="button" className="btn-icon" onClick={onCloseOverlay}>
                <ArgusIcon name="x" size={13} />
              </button>
            )}
          </div>
        </div>

        {!row ? (
          <div style={{ padding: 20, color: 'var(--text-muted)', fontSize: 12 }}>
            Выберите строку в таблице для просмотра деталей, файлов и пиров.
          </div>
        ) : (
          <>
            <div className="z6-body">
              <div className="z6-block">
                <div style={{ display: 'flex', gap: 10 }}>
                  <div
                    style={{
                      width: 62,
                      height: 86,
                      borderRadius: 5,
                      flexShrink: 0,
                      overflow: 'hidden',
                      background: `linear-gradient(155deg, rgba(${row.poster_tint}, 0.92), rgba(${row.poster_tint}, 0.3))`,
                      border: '1px solid rgba(255,255,255,0.14)',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      fontWeight: 700,
                      fontSize: 16,
                      color: '#f8fafc',
                    }}
                  >
                    {activePosterUrl ? (
                      <img
                        src={activePosterUrl}
                        alt={row.title}
                        referrerPolicy="no-referrer"
                        onError={() => {
                          if (posterCandIdx + 1 >= posterCandidates.length) {
                            logPosterLoadFailure(resolvedMeta?.poster_url || row.poster_url || activePosterUrl, row.title);
                          }
                          setPosterCandIdx((prev) => prev + 1);
                        }}
                        style={{ width: '100%', height: '100%', objectFit: 'cover', display: 'block' }}
                      />
                    ) : (
                      row.poster_code
                    )}
                  </div>
                  <div style={{ minWidth: 0, flex: 1 }}>
                    <div style={{ fontWeight: 600, fontSize: 13.5, lineHeight: 1.25 }}>
                      {row.title}
                    </div>
                    <div style={{ fontSize: 11.2, color: 'var(--text-muted)', marginTop: 3 }}>
                      {isMusicRow
                        ? `${row.artist || 'Неизвестный'} · ${row.album || row.source || row.tracker}`
                        : `${resolvedMeta?.year || row.year || '—'} · ${row.type} · ${row.tracker}`}
                    </div>
                    {!isMusicRow && rowFiles.length > 0 && (() => {
                      const primaryFile =
                        rowFiles.find((f) => /\.(mkv|mp4|avi|mov|m4v|ts|m2ts)$/i.test(f)) || rowFiles[0];
                      const base = (primaryFile || '').split(/[\\/]/).pop()?.replace(/\.[^.]+$/, '') || '';
                      const norm = (s: string) => s.toLowerCase().replace(/[^a-zа-яё0-9]+/gi, '');
                      const nb = norm(base);
                      const nt = norm(row.title);
                      if (!base || !nb || (nt && nb.includes(nt.slice(0, Math.min(8, nt.length))))) return null;
                      return (
                        <div
                          className="mono"
                          style={{
                            fontSize: 10.1,
                            color: 'var(--text-dim)',
                            marginTop: 2,
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                          }}
                          title={`Файл в раздаче: ${primaryFile}`}
                        >
                          Файл: {base}
                        </div>
                      );
                    })()}
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, marginTop: 7 }}>
                      {metaCfg.show_ratings_overview && (row.kp || resolvedMeta?.kp_rating) && (
                        <UiBadge tone="amber">КП {(row.kp || resolvedMeta?.kp_rating)!.toFixed(1)}</UiBadge>
                      )}
                      {metaCfg.show_ratings_overview && (row.imdb || resolvedMeta?.imdb_rating) && (
                        <UiBadge tone="accent">IMDb {(row.imdb || resolvedMeta?.imdb_rating)!.toFixed(1)}</UiBadge>
                      )}
                      {resolvedMeta?.source && <UiBadge tone="default">{resolvedMeta.source}</UiBadge>}
                      {row.format && <UiBadge tone="accent">{row.format}</UiBadge>}
                      {row.rgain && <UiBadge tone="emerald">RG {row.rgain}</UiBadge>}
                    </div>
                  </div>
                </div>
                {progressPct > 0 && progressPct < 100 && (
                  <div style={{ marginTop: 10 }}>
                    <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10.5, color: 'var(--text-muted)', marginBottom: 4 }}>
                      <span>Загружено: {row.downloaded_gb.toFixed(1)} / {row.size_gb.toFixed(1)} ГБ</span>
                      <span className="mono tnum">{progressPct}%</span>
                    </div>
                    <div style={{ height: 4, borderRadius: 2, background: 'var(--bg-elevated)', overflow: 'hidden' }}>
                      <div style={{ width: `${progressPct}%`, height: '100%', background: 'var(--accent)' }} />
                    </div>
                  </div>
                )}
              </div>

              {activeTab === 'offline_downloads' ? (
                <DownloadsInspectorTabs
                  tab={dlTab}
                  row={row}
                  selectedFiles={selectedFiles}
                  onToggleFile={toggleFile}
                  onRowAction={onRowAction}
                  onPlayFile={onPlayFile}
                  onCastToTv={onCastToTv}
                  downloadCfg={downloadCfg}
                  onUpdateDownloadCfg={onUpdateDownloadCfg}
                  lanInfo={lanInfo}
                  lanBridgeRunning={lanBridgeRunning}
                  onToggleLanBridge={onToggleLanBridge}
                  freeDiskGb={freeDiskGb}
                  downloadRows={downloadRows}
                  onOpenStorageSettings={onOpenStorageSettings}
                  onToast={onToast}
                />
              ) : activeInspTab === 'overview' ? (
                <>
                  {!isMusicRow && (
                    <div className="z6-block" style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
                      {metaCfg.show_trailer_button && (
                        <UiButton
                          size="xs"
                          onClick={() =>
                            onOpenTrailer
                              ? onOpenTrailer(row)
                              : onToast(`Открытие трейлера: ${row.title}`)
                          }
                        >
                          Трейлер
                        </UiButton>
                      )}
                      <UiButton
                        size="xs"
                        onClick={() =>
                          onQuickSearch
                            ? onQuickSearch(row.title)
                            : onToast(`Поиск всех версий: ${row.title}`)
                        }
                      >
                        Все версии
                      </UiButton>
                      <UiButton
                        size="xs"
                        onClick={() =>
                          onQuickSearch
                            ? onQuickSearch(`${row.title} 2160p`)
                            : onToast(`Поиск 4K HDR: ${row.title}`)
                        }
                      >
                        Найти 4K
                      </UiButton>
                      {activeTab === 'releases' && (
                        <>
                          <UiButton
                            size="xs"
                            disabled={posterRefreshing}
                            onClick={() => {
                              onRefreshInfo?.(row);
                              handleForceRefreshPoster();
                            }}
                          >
                            {posterRefreshing ? 'Обновляю…' : 'Обновить инфо'}
                          </UiButton>
                          <UiButton size="xs" onClick={() => onRowAction('act_watched', row)}>✓ Просмотрено</UiButton>
                          <UiButton size="xs" onClick={() => onRowAction('act_delete_disk', row)}>Удалить везде</UiButton>
                        </>
                      )}
                    </div>
                  )}

                  {!isMusicRow && (activeTab === 'releases' || (playlists && playlists.length > 0)) && (
                    <div className="z6-block">
                      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 5 }}>
                        <span style={{ fontSize: 10.6, color: 'var(--text-dim)' }}>Плейлисты раздачи</span>
                        {onOpenPlaylistsManager && (
                          <button
                            type="button"
                            className="btn-icon"
                            style={{ width: 20, height: 20 }}
                            onClick={onOpenPlaylistsManager}
                            title="Управление плейлистами (импорт из Slint / JSON / M3U)"
                          >
                            <ArgusIcon name="gear" size={11} />
                          </button>
                        )}
                      </div>
                      <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
                        {(playlists || [])
                          .filter((pl, idx, arr) => {
                            const k = pl.name.trim().toLowerCase();
                            return arr.findIndex((p) => p.name.trim().toLowerCase() === k) === idx;
                          })
                          .map((pl) => {
                            const hashLower = (row.infohash || '').toLowerCase();
                            const assigned = Boolean(hashLower && playlistLinks?.[pl.id]?.includes(hashLower));
                            const inActivePlaylist = Boolean(
                              hashLower &&
                                activePlaylistId &&
                                activePlaylistId !== 'all' &&
                                playlistLinks?.[activePlaylistId]?.includes(hashLower)
                            );
                            const canMoveHere = Boolean(
                              onMoveBetweenPlaylists &&
                                activePlaylistId &&
                                pl.id !== activePlaylistId &&
                                inActivePlaylist
                            );
                            return (
                              <div key={pl.id} style={{ display: 'inline-flex', alignItems: 'center', gap: 2 }}>
                                <UiButton
                                  size="xs"
                                  variant={assigned ? 'accent' : 'default'}
                                  onClick={() => {
                                    if (onToggleTorrentPlaylist) {
                                      onToggleTorrentPlaylist(pl.id, hashLower, !assigned);
                                    } else {
                                      onToast(`Плейлист «${pl.name}» ${assigned ? 'снят' : 'назначен'}`);
                                    }
                                  }}
                                >
                                  {assigned ? `✓ ${pl.name}` : `+ ${pl.name}`}
                                </UiButton>
                                {canMoveHere && activePlaylistId && (
                                  <button
                                    type="button"
                                    className="btn-icon"
                                    style={{
                                      width: 20,
                                      height: 20,
                                      border: '1px solid var(--border-soft)',
                                      borderRadius: 4,
                                      color: 'var(--accent)',
                                    }}
                                    title={`Переместить в «${pl.name}» (убрать из «${activePlaylistName || activePlaylistId}»)`}
                                    onClick={() => void onMoveBetweenPlaylists?.(activePlaylistId, pl.id, row)}
                                  >
                                    <ArgusIcon name="refresh" size={10} />
                                  </button>
                                )}
                              </div>
                            );
                          })}
                        {(!playlists || playlists.length === 0) && (
                          <span style={{ fontSize: 10.6, color: 'var(--text-dim)' }}>Плейлисты не загружены</span>
                        )}
                      </div>
                    </div>
                  )}

                  <div className="z6-block">
                    <table className="z6-kv tnum">
                      <tbody>
                        {isMusicRow ? (
                          <>
                            <tr><td>Формат</td><td>{row.format || '—'} {row.bitrate ? `${row.bitrate} kbps` : ''}</td></tr>
                            <tr><td>Длительность</td><td className="mono">{row.duration || '—'}</td></tr>
                            <tr><td>Источник</td><td>{row.source || row.tracker}</td></tr>
                            <tr><td>Статус</td><td>{row.offline_state === 'offline' ? 'Офлайн' : row.offline_state === 'cached' ? 'В кэше' : 'Онлайн'}</td></tr>
                          </>
                        ) : (
                          <>
                            <tr><td>Качество</td><td>{row.quality} {row.hdr !== '—' ? row.hdr : ''}</td></tr>
                            <tr><td>Размер</td><td className="mono">{row.size_gb >= 1 ? `${row.size_gb.toFixed(1)} ГБ` : `${Math.round(row.size_gb * 1024)} МБ`}</td></tr>
                            <tr><td>Сиды / Личи</td><td className="mono">{peersUnchecked ? '— / —' : `${row.seeds} / ${row.leechers}`}</td></tr>
                            <tr><td>Статус</td><td>{row.status}</td></tr>
                            <tr><td>Infohash</td><td className="mono">{row.infohash ? `${row.infohash.slice(0, 16)}…` : '—'}</td></tr>
                          </>
                        )}
                      </tbody>
                    </table>
                  </div>

                  <div className="z6-block">
                    {(() => {
                      const resolvedDesc = resolvedMeta?.description?.trim() || '';
                      const hasResolvedReal = !isRawOrPlaceholderDesc(resolvedDesc);
                      const cleanedRow = cleanMediaDescription(row);
                      const showPlaceholder = !hasResolvedReal && cleanedRow.isPlaceholder;
                      return (
                        <>
                          <div style={{ fontSize: 11, color: 'var(--text-dim)', marginBottom: 5 }}>
                            Описание
                            {hasResolvedReal
                              ? ` (${resolvedMeta?.source})`
                              : !cleanedRow.isPlaceholder && row.tracker
                                ? ` (${row.tracker})`
                                : ''}
                          </div>
                          <div
                            style={{
                              fontSize: 11.6,
                              color: showPlaceholder ? 'var(--text-dim)' : 'var(--text-muted)',
                              fontStyle: showPlaceholder ? 'italic' : 'normal',
                              lineHeight: 1.45,
                              overflowWrap: 'anywhere',
                              wordBreak: 'break-word',
                            }}
                          >
                            {hasResolvedReal ? resolvedDesc : cleanedRow.text}
                          </div>
                        </>
                      );
                    })()}
                    <div style={{ fontSize: 11, color: 'var(--text-dim)', marginTop: 10, marginBottom: 4 }}>
                      Личная заметка (SQLite)
                    </div>
                    <textarea
                      className="argus-inp"
                      rows={2}
                      value={row.note}
                      onChange={(e) => onUpdateNote(row.id, e.target.value)}
                      placeholder="Добавить заметку…"
                      style={{ width: '100%', height: 'auto', padding: '6px 8px', resize: 'vertical' }}
                    />
                    <div style={{ display: 'flex', justifyContent: 'flex-end', marginTop: 5 }}>
                      <UiButton
                        size="xs"
                        onClick={() =>
                          onSaveNote ? onSaveNote(row) : onToast('Заметка сохранена в SQLite')
                        }
                      >
                        Сохранить
                      </UiButton>
                    </div>
                  </div>
                </>
              ) : null}

              {activeTab !== 'offline_downloads' && activeInspTab === 'files' && (() => {
                const visibleFiles = rowFiles.filter(
                  (f) => !onlyVideo || /\.(mkv|mp4|avi|mov|ts|m2ts)$/i.test(f)
                );
                const allVisibleSelected =
                  visibleFiles.length > 0 && visibleFiles.every((f) => selectedFiles.has(f));
                return (
                <div className="z6-block">
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8, gap: 6, flexWrap: 'wrap' }}>
                    <label style={{ display: 'flex', alignItems: 'center', gap: 5, fontSize: 11, color: 'var(--text-muted)', cursor: 'pointer' }}>
                      <input type="checkbox" checked={onlyVideo} onChange={(e) => setOnlyVideo(e.target.checked)} style={{ accentColor: 'var(--accent)' }} />
                      Только видео
                    </label>
                    <UiButton
                      size="xs"
                      onClick={() => {
                        if (allVisibleSelected) setSelectedFiles(new Set());
                        else setSelectedFiles(new Set(visibleFiles));
                      }}
                    >
                      {allVisibleSelected ? 'Снять всё' : 'Выбрать все'}
                    </UiButton>
                  </div>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                    {rowFiles.length === 0 && (
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 6, fontSize: 11, color: 'var(--text-dim)', padding: '10px 8px', borderRadius: 4, border: '1px dashed var(--border-soft)', lineHeight: 1.45 }}>
                        <span>Список файлов пока пуст. Добавьте раздачу в MatriX, чтобы подтянуть список файлов.</span>
                        {!isMusicRow && (
                          <UiButton size="xs" variant="primary" onClick={() => onRowAction('act_add_matrix', row)}>
                            <ArgusIcon name="plus" size={11} /> Загрузить файлы (в MatriX)
                          </UiButton>
                        )}
                      </div>
                    )}
                    {visibleFiles.map((f) => {
                      const checked = selectedFiles.has(f);
                      return (
                        <button
                          key={f}
                          type="button"
                          onClick={() => toggleFile(f)}
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            gap: 6,
                            width: '100%',
                            textAlign: 'left',
                            fontSize: 10.6,
                            padding: '5px 7px',
                            borderRadius: 4,
                            background: checked ? 'rgba(var(--accent-rgb), 0.12)' : 'var(--bg-input)',
                            border: `1px solid ${checked ? 'rgba(var(--accent-rgb), 0.45)' : 'var(--border-soft)'}`,
                            color: 'var(--text)',
                            cursor: 'pointer',
                          }}
                        >
                          <ArgusIcon name={checked ? 'check-square' : 'square'} size={12} />
                          <span className="mono" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', flex: 1 }}>
                            {f}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                  <div style={{ display: 'flex', gap: 6, marginTop: 10 }}>
                    <UiButton
                      size="xs"
                      variant="primary"
                      style={{ flex: 1 }}
                      disabled={visibleFiles.length === 0}
                      onClick={() => {
                        const firstSelected = visibleFiles.find((f) => selectedFiles.has(f)) || visibleFiles[0];
                        const idx = firstSelected ? rowFiles.indexOf(firstSelected) + 1 : 1;
                        if (onPlayFile) {
                          onPlayFile(row, idx);
                        } else {
                          onPlayRow(row);
                        }
                      }}
                    >
                      <ArgusIcon name="play" size={11} /> Воспр.
                    </UiButton>
                    <UiButton
                      size="xs"
                      style={{ flex: 1 }}
                      disabled={selectedFiles.size === 0}
                      onClick={() => onRowAction('act_download', row)}
                    >
                      <ArgusIcon name="download" size={11} /> Скачать
                    </UiButton>
                  </div>
                </div>
                );
              })()}

              {activeTab !== 'offline_downloads' && activeInspTab === 'peers' && (
                <div className="z6-block">
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 6 }}>
                    <span style={{ fontSize: 11, color: 'var(--text-dim)' }}>Здоровье раздачи</span>
                    <UiBadge tone={healthPct >= 60 ? 'emerald' : healthPct >= 30 ? 'amber' : 'rose'}>
                      {healthPct}%
                    </UiBadge>
                  </div>
                  <div style={{ height: 5, borderRadius: 3, background: 'var(--bg-elevated)', overflow: 'hidden', marginBottom: 12 }}>
                    <div
                      style={{
                        width: `${healthPct}%`,
                        height: '100%',
                        background: healthPct >= 60 ? 'var(--emerald)' : healthPct >= 30 ? 'var(--amber)' : 'var(--rose)',
                      }}
                    />
                  </div>
                  <table className="z6-kv tnum">
                    <tbody>
                      <tr><td>Трекер</td><td>{row.tracker}</td></tr>
                      <tr><td>Сиды</td><td className="mono" style={{ color: 'var(--emerald)' }}>{peersUnchecked ? '—' : row.seeds}</td></tr>
                      <tr><td>Личи</td><td className="mono" style={{ color: 'var(--amber)' }}>{peersUnchecked ? '—' : row.leechers}</td></tr>
                      <tr><td>Пиры (всего)</td><td className="mono">{peersUnchecked ? '—' : row.peers}</td></tr>
                      <tr><td>Скорость ↓ / ↑</td><td className="mono">{row.speed_dl_mb.toFixed(1)} / {row.speed_ul_mb.toFixed(1)} МБ/с</td></tr>
                      <tr><td>Рейтинг (Ratio)</td><td className="mono">{row.ratio.toFixed(2)}</td></tr>
                      <tr><td>ETA</td><td className="mono">{row.eta || '—'}</td></tr>
                    </tbody>
                  </table>
                  <div style={{ display: 'flex', gap: 6, marginTop: 12 }}>
                    <UiButton size="xs" style={{ flex: 1 }} onClick={() => onRowAction('act_copy_magnet', row)}>
                      <ArgusIcon name="copy" size={11} /> Magnet
                    </UiButton>
                    <UiButton
                      size="xs"
                      style={{ flex: 1 }}
                      title="Выбрать ТВ, проверить или отправить"
                      onClick={(e) => {
                        if (onOpenTvPicker) {
                          const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
                          onOpenTvPicker(row, { x: rect.left, y: rect.bottom });
                        } else if (onCastToTv) {
                          onCastToTv(row);
                        } else {
                          onToast(`Отправлено на Smart TV / LAN-мост: ${row.title}`);
                        }
                      }}
                    >
                      <ArgusIcon name="tv" size={11} /> На ТВ
                    </UiButton>
                  </div>
                </div>
              )}

              {activeTab !== 'offline_downloads' && activeInspTab === 'frames' && (
                <div className="z6-block">
                  <div style={{ fontSize: 11, color: 'var(--text-dim)', marginBottom: 8 }}>
                    Постер и кадры
                  </div>
                  {activePosterUrl ? (
                    <div
                      style={{
                        borderRadius: 6,
                        overflow: 'hidden',
                        border: '1px solid var(--border-soft)',
                        maxHeight: 260,
                        background: 'var(--bg-input)',
                      }}
                    >
                      <img
                        src={activePosterUrl}
                        alt={row.title}
                        referrerPolicy="no-referrer"
                        onError={() => {
                          if (posterCandIdx + 1 >= posterCandidates.length) {
                            logPosterLoadFailure(resolvedMeta?.poster_url || row.poster_url || activePosterUrl, row.title);
                          }
                          setPosterCandIdx((prev) => prev + 1);
                        }}
                        style={{ width: '100%', height: 'auto', maxHeight: 260, objectFit: 'contain', display: 'block' }}
                      />
                    </div>
                  ) : (
                    <div
                      style={{
                        padding: '16px 10px',
                        borderRadius: 5,
                        border: '1px dashed var(--border-soft)',
                        color: 'var(--text-dim)',
                        fontSize: 11,
                        textAlign: 'center',
                        lineHeight: 1.45,
                      }}
                    >
                      Обложка и превью-кадры ещё не загружены.
                    </div>
                  )}
                  <div style={{ marginTop: 8, display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                    <UiButton size="xs" onClick={handleForceRefreshPoster} disabled={posterRefreshing}>
                      <ArgusIcon name="refresh" size={11} />
                      {posterRefreshing ? 'Поиск…' : 'Переискать постер'}
                    </UiButton>
                  </div>
                  <div style={{ fontSize: 11, color: 'var(--text-muted)', marginTop: 10, lineHeight: 1.4 }}>
                    Источники обложек настраиваются в «Настройки → Метаданные» (iTunes / RuWikipedia / TVMaze / IMDb / TMDB / Кинопоиск).
                  </div>
                </div>
              )}
            </div>

            <div
              style={{
                padding: '9px 11px',
                borderTop: '1px solid var(--border)',
                background: 'var(--bg-surface)',
                display: 'flex',
                gap: 6,
              }}
            >
              <UiButton variant="primary" style={{ flex: 1 }} onClick={() => onPlayRow(row)}>
                <ArgusIcon name={playState === 'playing' ? 'pause' : 'play'} size={13} />
                {playState === 'playing'
                  ? 'Пауза'
                  : playState === 'paused'
                    ? 'Продолжить'
                    : isMusicRow
                      ? 'Слушать'
                      : row.status === 'Офлайн' || row.status === 'Офлайн автономно'
                        ? 'Открыть'
                        : 'Смотреть'}
              </UiButton>
              <UiButton
                title={isMusicRow ? 'Сохранить офлайн' : row.id.startsWith('rq-') ? 'Показать в папке' : 'Скачать'}
                onClick={() =>
                  onRowAction(
                    isMusicRow ? 'act_save_offline' : row.id.startsWith('rq-') ? 'act_reveal' : 'act_download',
                    row
                  )
                }
              >
                <ArgusIcon name={row.id.startsWith('rq-') ? 'folder' : 'download'} size={13} />
              </UiButton>
              <UiButton
                title={isMusicRow ? 'Нравится' : 'В избранное'}
                onClick={() => onRowAction(isMusicRow ? 'act_like' : 'act_favorite', row)}
              >
                <ArgusIcon name={isMusicRow ? 'heart' : 'star'} size={13} />
              </UiButton>
              <UiButton
                title="На ТВ: выбор и проверка"
                onClick={(e) => {
                  if (onOpenTvPicker) {
                    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
                    onOpenTvPicker(row, { x: rect.left, y: rect.bottom });
                  } else if (onCastToTv) {
                    onCastToTv(row);
                  } else {
                    onToast(`Отправка на Smart TV: ${row.title}`);
                  }
                }}
              >
                <ArgusIcon name="tv" size={13} />
              </UiButton>
              <UiButton
                title="Экспорт .m3u"
                onClick={() =>
                  onExportM3u
                    ? onExportM3u(row)
                    : onToast(`Экспортирован .m3u: ${row.title}`)
                }
              >
                <span className="mono" style={{ fontSize: 10 }}>.m3u</span>
              </UiButton>
            </div>
          </>
        )}
    </>
  );

  if (embedded) {
    return (
      <div style={{ display: 'flex', flexDirection: 'column', flex: 1, minHeight: 0, overflow: 'hidden' }}>
        {innerContent}
      </div>
    );
  }

  return (
    <>
      {overlayMode && overlayOpen && <div className="insp-backdrop" onClick={onCloseOverlay} />}
      <UiSurface
        as="aside"
        className={`right-panel${overlayMode ? ' overlay' : ''}${onLeft ? ' on-left' : ''}${dragOver ? ' panel-drag-over' : ''}`}
        gridMode={gridMode}
        editable={editMode}
        style={
          design.decorators.ambient_poster_tint && row?.poster_tint
            ? {
                backgroundImage: `radial-gradient(circle at 30% 10%, rgba(${row.poster_tint}, 0.16), transparent 55%)`,
              }
            : undefined
        }
        onDragOver={(e) => {
          if (overlayMode || !e.dataTransfer.types.includes('text/asrx-panel')) return;
          e.preventDefault();
          e.dataTransfer.dropEffect = 'move';
          if (!dragOver) setDragOver(true);
        }}
        onDragLeave={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setDragOver(false);
        }}
        onDrop={(e) => {
          const src = e.dataTransfer.getData('text/asrx-panel');
          setDragOver(false);
          if (!overlayMode && src === 'left' && onSwapSides) {
            e.preventDefault();
            onSwapSides();
          }
        }}
      >
        {innerContent}
      </UiSurface>
    </>
  );
};
