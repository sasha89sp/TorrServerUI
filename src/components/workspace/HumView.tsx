import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { humBridge } from '../../api/humBridge';
import { formatHumTime, type HumPlayerController } from '../../hooks/useHumPlayer';
import type {
  HumAlbum,
  HumArtist,
  HumBrowseResult,
  HumPlaylist,
  HumProxyInfo,
  HumSearchFilter,
  HumSearchResult,
  HumSubView,
  HumTrack,
} from '../../types/hum';
import { ArgusIcon } from '../ArgusIcon';
import { readTabState, writeTabState } from '../../utils/tabStateStore';
import { HumLyricsPanel } from './HumLyricsPanel';
import { HumPlayerBar } from './HumPlayerBar';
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

const HUM_QUICK_PRESETS: { label: string; query: string }[] = [
  { label: 'РФ', query: 'русские хиты новинки' },
  { label: 'Зарубеж.', query: 'top global pop hits' },
  { label: 'Рок', query: 'русский рок лучшие' },
  { label: 'Электро', query: 'deep house electronic mix' },
  { label: 'Lo-Fi', query: 'lofi chill beats' },
  { label: 'В дорогу', query: 'музыка в дорогу хиты' },
];

interface HumViewProps {
  player: HumPlayerController;
  onToast: (msg: string) => void;
}

const FILTER_LABELS: { id: HumSearchFilter; label: string }[] = [
  { id: 'songs', label: 'Песни' },
  { id: 'albums', label: 'Альбомы' },
  { id: 'artists', label: 'Артисты' },
  { id: 'playlists', label: 'Плейлисты' },
  { id: 'all', label: 'Все' },
];

const HumAlbumCover: React.FC<{ url?: string; size?: number }> = ({ url, size = 118 }) => {
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    setFailed(false);
  }, [url]);

  if (!url || failed) {
    return (
      <div
        style={{
          width: '100%',
          height: size,
          borderRadius: 4,
          marginBottom: 6,
          background: 'linear-gradient(135deg, var(--bg-elevated), var(--bg-input))',
          border: '1px solid var(--border-soft)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          color: 'var(--text-dim)',
        }}
      >
        <ArgusIcon name="disc" size={28} />
      </div>
    );
  }

  return (
    <img
      src={url}
      alt=""
      loading="lazy"
      onError={() => setFailed(true)}
      style={{
        width: '100%',
        height: size,
        objectFit: 'cover',
        borderRadius: 4,
        marginBottom: 6,
        border: '1px solid var(--border-soft)',
        display: 'block',
      }}
    />
  );
};

interface HumPersistedState {
  subView: HumSubView;
  query: string;
  filter: HumSearchFilter;
  activePreset: string;
  libTab: 'liked' | 'history';
  showLyrics: boolean;
  showAlbums: boolean;
  homeData: HumSearchResult | null;
  searchData: HumSearchResult | null;
  browseData: HumBrowseResult | null;
  rowHeightPx?: number;
  widthScalePct?: number;
  rowViewMode?: RowViewMode;
  expandedPosterPx?: number;
  expandedHeaderScalePct?: number;
  expandedShowDesc?: boolean;
}

export const HumView: React.FC<HumViewProps> = ({ player, onToast }) => {
  const initState = useMemo(
    () =>
      readTabState<HumPersistedState>('hum', {
        subView: 'explore',
        query: '',
        filter: 'songs',
        activePreset: '',
        libTab: 'liked',
        showLyrics: true,
        showAlbums: true,
        homeData: null,
        searchData: null,
        browseData: null,
      }),
    []
  );
  const [subView, setSubView] = useState<HumSubView>(initState.subView);
  const [query, setQuery] = useState(initState.query);
  const [filter, setFilter] = useState<HumSearchFilter>(initState.filter);
  const [loading, setLoading] = useState(false);
  const [proxyInfo, setProxyInfo] = useState<HumProxyInfo>({ mode: 'auto', label: 'Прямое', proxy_url: null });
  const [homeData, setHomeData] = useState<HumSearchResult | null>(initState.homeData);
  const [searchData, setSearchData] = useState<HumSearchResult | null>(initState.searchData);
  const [browseData, setBrowseData] = useState<HumBrowseResult | null>(initState.browseData);
  const [likedTracks, setLikedTracks] = useState<HumTrack[]>([]);
  const [historyTracks, setHistoryTracks] = useState<HumTrack[]>([]);
  const [libTab, setLibTab] = useState<'liked' | 'history'>(initState.libTab);
  const [showLyrics, setShowLyrics] = useState(() =>
    typeof window !== 'undefined' && window.innerWidth < 960 ? false : initState.showLyrics
  );
  const [showAlbums, setShowAlbums] = useState(initState.showAlbums);
  const [activePreset, setActivePreset] = useState(initState.activePreset);
  const [savingId, setSavingId] = useState<string | null>(null);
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
  const [showRowSizing, setShowRowSizing] = useState(false);

  useEffect(() => {
    writeTabState<HumPersistedState>('hum', {
      subView,
      query,
      filter,
      activePreset,
      libTab,
      showLyrics,
      showAlbums,
      homeData: homeData ? { ...homeData, tracks: homeData.tracks.slice(0, 60), albums: homeData.albums.slice(0, 24) } : null,
      searchData: searchData ? { ...searchData, tracks: searchData.tracks.slice(0, 60), albums: searchData.albums.slice(0, 24) } : null,
      browseData: browseData ? { ...browseData, tracks: browseData.tracks.slice(0, 80) } : null,
      rowHeightPx,
      widthScalePct: widthScalePct === 100 ? undefined : widthScalePct,
      rowViewMode: rowViewMode === 'compact' ? undefined : rowViewMode,
      expandedPosterPx: expandedPosterPx === DEFAULT_EXPANDED_POSTER_PX ? undefined : expandedPosterPx,
      expandedHeaderScalePct:
        expandedHeaderScalePct === DEFAULT_EXPANDED_HEADER_SCALE_PCT ? undefined : expandedHeaderScalePct,
      expandedShowDesc: expandedShowDesc ? undefined : false,
    });
  }, [
    subView,
    query,
    filter,
    activePreset,
    libTab,
    showLyrics,
    showAlbums,
    homeData,
    searchData,
    browseData,
    rowHeightPx,
    widthScalePct,
    rowViewMode,
    expandedPosterPx,
    expandedHeaderScalePct,
    expandedShowDesc,
  ]);
  const [playerPos, setPlayerPos] = useState<MusicPlayerPosition>(() => {
    try {
      return localStorage.getItem('asrx.music_player_position') === 'top' ? 'top' : 'bottom';
    } catch {
      return 'bottom';
    }
  });

  useEffect(() => {
    const onPos = (e: Event) => {
      const p = (e as CustomEvent<string>).detail;
      if (p === 'top' || p === 'bottom') setPlayerPos(p);
    };
    window.addEventListener('asrx:music-player-position', onPos);
    return () => window.removeEventListener('asrx:music-player-position', onPos);
  }, []);

  const changePlayerPos = (pos: MusicPlayerPosition) => {
    setPlayerPos(pos);
    try {
      localStorage.setItem('asrx.music_player_position', pos);
    } catch {
      // ignore
    }
    window.dispatchEvent(new CustomEvent('asrx:music-player-position', { detail: pos }));
  };

  const refreshLibrary = useCallback(() => {
    void humBridge
      .getLibrary()
      .then((res) => {
        setLikedTracks(res.liked);
        setHistoryTracks(res.history);
      })
      .catch(() => undefined);
  }, []);

  const loadExplore = useCallback(async () => {
    setLoading(true);
    try {
      const [picks, px] = await Promise.all([
        humBridge.homePicks(),
        humBridge.getProxyInfo().catch(() => ({ mode: 'auto', label: 'Прямое', proxy_url: null })),
      ]);
      setHomeData(picks);
      setProxyInfo(px);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [onToast]);

  useEffect(() => {
    if (!initState.homeData) {
      void loadExplore();
    } else {
      void humBridge
        .getProxyInfo()
        .then(setProxyInfo)
        .catch(() => undefined);
    }
    refreshLibrary();
    const onLibChange = () => refreshLibrary();
    window.addEventListener('asrx:hum-library-changed', onLibChange);
    return () => window.removeEventListener('asrx:hum-library-changed', onLibChange);
  }, [initState.homeData, loadExplore, refreshLibrary]);

  const runSearch = useCallback(
    async (nextFilter = filter, overrideQuery?: string) => {
      const q = (overrideQuery ?? query).trim();
      if (!q) {
        setSubView('explore');
        return;
      }
      setSubView('search');
      setLoading(true);
      try {
        const res = await humBridge.search(q, nextFilter);
        setSearchData(res);
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      } finally {
        setLoading(false);
      }
    },
    [filter, query, onToast]
  );

  const openBrowse = useCallback(
    async (browseId: string) => {
      if (!browseId) return;
      setSubView('browse');
      setLoading(true);
      try {
        const res = await humBridge.browse(browseId);
        setBrowseData(res);
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      } finally {
        setLoading(false);
      }
    },
    [onToast]
  );

  const handleToggleLike = useCallback(
    async (track: HumTrack) => {
      try {
        const nextLiked = await humBridge.toggleLike(track);
        player.syncTrackLikedFlag(track.video_id, nextLiked);
        const patchList = (items: HumTrack[]) =>
          items.map((t) => (t.video_id === track.video_id ? { ...t, liked: nextLiked } : t));
        setHomeData((d) => (d ? { ...d, tracks: patchList(d.tracks) } : d));
        setSearchData((d) => (d ? { ...d, tracks: patchList(d.tracks) } : d));
        setBrowseData((d) => (d ? { ...d, tracks: patchList(d.tracks) } : d));
        refreshLibrary();
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      }
    },
    [player, refreshLibrary, onToast]
  );

  const handleSaveOffline = useCallback(
    async (track: HumTrack) => {
      setSavingId(track.video_id);
      try {
        const savedPath = await humBridge.saveOffline(track);
        onToast(`Сохранено в Downloads/Music: ${savedPath.split(/[\\/]/).pop() || track.title}`);
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      } finally {
        setSavingId(null);
      }
    },
    [onToast]
  );

  const nextQueueTrack = useMemo(() => {
    if (player.currentIndex < 0) return null;
    return player.queue[player.currentIndex + 1] || null;
  }, [player.queue, player.currentIndex]);

  const handleCoverToggle = (track: HumTrack, listContext: HumTrack[], isCurrent: boolean, e: React.MouseEvent) => {
    e.stopPropagation();
    const isPlayingNow = isCurrent && player.isPlaying;
    logUiAction('Hum', 'ok', isPlayingNow ? 'Пауза по обложке' : 'Запуск по обложке', track.title);
    if (isCurrent) {
      void player.togglePlay();
    } else {
      void player.playTrack(track, listContext);
    }
  };

  const renderTrackTable = (tracks: HumTrack[], listContext: HumTrack[], emptyText: string, queueMode = false) => {
    if (!tracks.length) {
      return (
        <div style={{ padding: 28, textAlign: 'center', color: 'var(--text-dim)', fontSize: 12.5 }}>
          {emptyText}
        </div>
      );
    }
    if (rowViewMode === 'expanded_poster') {
      const posterPx = clampExpandedPosterPx(expandedPosterPx);
      const scale = clampExpandedHeaderScalePct(expandedHeaderScalePct) / 100;
      const estUpperH = Math.round(70 * scale);
      const lineH = Math.round(17 * Math.max(0.9, Math.min(1.15, scale)));
      const availDescH = Math.max(0, posterPx - estUpperH - 22);
      const clampLines = expandedShowDesc && availDescH >= lineH ? Math.max(1, Math.min(5, Math.floor(availDescH / lineH))) : 0;

      return (
        <div className="vt-exp-list">
          {tracks.map((track, idx) => {
            const isCurrent =
              player.currentTrack?.video_id === track.video_id &&
              (!queueMode || idx === player.currentIndex);
            const isPlayingThis = isCurrent && player.isPlaying;
            const displayDuration =
              isCurrent && player.durationSec > 0 && (!track.duration || track.duration === '—')
                ? formatHumTime(player.durationSec)
                : track.duration || '—';
            const descParts = [
              track.album ? `Альбом: ${track.album}` : '',
              track.artist ? `Исполнитель: ${track.artist}` : '',
              'YouTube Music · Hum Audio',
            ].filter(Boolean);

            return (
              <div
                key={`${track.video_id}-${idx}`}
                className={`vt-exp-card${isCurrent ? ' is-playing' : ''}`}
                style={
                  {
                    '--exp-poster-h': `${posterPx}px`,
                    '--exp-poster-w': `${posterPx}px`,
                    '--exp-scale': String(scale),
                  } as React.CSSProperties
                }
                onDoubleClick={() => void player.playTrack(track, listContext)}
              >
                <div className="vt-exp-poster-col">
                  <button
                    type="button"
                    className={`vt-exp-poster-btn${isPlayingThis ? ' is-playing' : ''}`}
                    title={isPlayingThis ? 'Пауза' : 'Слушать'}
                    aria-label={`${isPlayingThis ? 'Пауза' : 'Слушать'}: ${track.title}`}
                    style={{
                      background: 'linear-gradient(145deg, rgba(var(--accent-rgb), 0.25), rgba(15, 23, 42, 0.95))',
                    }}
                    onClick={(e) => handleCoverToggle(track, listContext, isCurrent, e)}
                    onDoubleClick={(e) => e.stopPropagation()}
                  >
                    {track.cover_url ? (
                      <img src={track.cover_url} alt={track.title} loading="lazy" />
                    ) : (
                      <ArgusIcon name="music" size={Math.max(22, Math.round(posterPx * 0.28))} />
                    )}
                    <span className="vt-exp-poster-overlay" aria-hidden="true">
                      <ArgusIcon name={isPlayingThis ? 'pause' : 'play'} size={posterPx >= 130 ? 22 : 17} />
                      {posterPx >= 120 && <span>{isPlayingThis ? 'Пауза' : 'Слушать'}</span>}
                    </span>
                  </button>
                </div>

                <div className="vt-exp-body">
                  <div className="vt-exp-top">
                    <div className="vt-exp-title-row">
                      <span className="vt-exp-title" title={track.title}>{track.title}</span>
                      {isPlayingThis && <span className="vt-exp-tag accent">Играет</span>}
                      {track.liked && <span className="vt-exp-tag emerald">Любимое</span>}
                    </div>

                    <div className="vt-exp-subtitle">
                      {track.artist_id ? (
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            void openBrowse(track.artist_id!);
                          }}
                          style={{
                            background: 'none',
                            border: 'none',
                            padding: 0,
                            color: 'inherit',
                            font: 'inherit',
                            cursor: 'pointer',
                            textDecoration: 'underline',
                            textDecorationColor: 'var(--border)',
                          }}
                        >
                          {track.artist}
                        </button>
                      ) : (
                        track.artist || '—'
                      )}
                      {track.album ? ` · ${track.album}` : ''}
                    </div>

                    <div className="vt-exp-meta-bar" onClick={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
                      <div className="vt-exp-actions">
                        <button
                          type="button"
                          className={`vt-act-btn${isCurrent ? ' active' : ''}`}
                          title={isPlayingThis ? 'Пауза' : 'Слушать'}
                          onClick={(e) => handleCoverToggle(track, listContext, isCurrent, e)}
                        >
                          <ArgusIcon name={isPlayingThis ? 'pause' : 'play'} size={13} />
                        </button>
                        <button
                          type="button"
                          className="vt-act-btn"
                          title="Запустить бесконечное Hum Radio по треку"
                          onClick={() => void player.startRadioFromTrack(track)}
                        >
                          <ArgusIcon name="radio" size={13} />
                        </button>
                        {!queueMode && (
                          <button
                            type="button"
                            className="vt-act-btn"
                            title="Включить следующим в очередь"
                            onClick={() => player.playNext(track)}
                          >
                            <ArgusIcon name="list-plus" size={13} />
                          </button>
                        )}
                        <button
                          type="button"
                          className={`vt-act-btn${track.liked ? ' active' : ''}`}
                          title={track.liked ? 'Убрать из любимого' : 'В любимое'}
                          onClick={() => void handleToggleLike(track)}
                        >
                          <ArgusIcon name="heart" size={13} />
                        </button>
                        <button
                          type="button"
                          className="vt-act-btn"
                          title="Сохранить офлайн в Downloads/Music"
                          disabled={savingId === track.video_id}
                          onClick={() => void handleSaveOffline(track)}
                        >
                          <ArgusIcon name={savingId === track.video_id ? 'refresh' : 'download'} size={13} />
                        </button>
                        {queueMode && (
                          <button
                            type="button"
                            className="vt-act-btn"
                            title="Убрать из очереди"
                            onClick={() => player.removeFromQueue(idx)}
                          >
                            <ArgusIcon name="x" size={13} />
                          </button>
                        )}
                      </div>

                      <div className="vt-exp-chips">
                        <span className="vt-exp-muted tnum">{displayDuration}</span>
                        <span className="vt-exp-pill engine">Hum</span>
                        {track.liked && <span className="vt-exp-pill mine">Мой</span>}
                      </div>
                    </div>
                  </div>

                  {expandedShowDesc && clampLines > 0 && (
                    <div className="vt-exp-desc-wrap">
                      <div className="vt-exp-desc" style={{ WebkitLineClamp: clampLines }}>
                        {descParts.join(' · ')}
                      </div>
                      {track.album_id && posterPx >= 130 && (
                        <div className="vt-exp-footer">
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              void openBrowse(track.album_id!);
                            }}
                            style={{
                              background: 'none',
                              border: 'none',
                              padding: 0,
                              color: 'var(--accent)',
                              font: 'inherit',
                              cursor: 'pointer',
                            }}
                          >
                            Открыть альбом: {track.album || 'перейти'}
                          </button>
                        </div>
                      )}
                    </div>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      );
    }

    const hasAnyAlbum = tracks.some((t) => Boolean(t.album && t.album.trim() && t.album !== '—'));
    const effRowH = rowHeightPx ?? 38;
    const scale = Math.max(0.6, Math.min(1.8, widthScalePct / 100));
    const thumbPx = Math.max(18, Math.min(56, effRowH - 8));
    const colThumb = Math.max(24, thumbPx + 6);
    const colDur = Math.max(44, Math.round(56 * scale));
    const colAct = Math.max(96, Math.round(120 * Math.min(1.35, Math.max(0.85, scale))));
    const gridCols = hasAnyAlbum
      ? `32px ${colThumb}px minmax(${Math.round(160 * scale)}px, 1.4fr) minmax(${Math.round(110 * scale)}px, 1fr) ${colDur}px ${colAct}px`
      : `32px ${colThumb}px minmax(${Math.round(180 * scale)}px, 1fr) ${colDur}px ${colAct}px`;
    const listMinW = Math.round((hasAnyAlbum ? 512 : 420) * scale);
    return (
      <div
        style={{
          display: 'flex',
          flexDirection: 'column',
          overflowX: 'auto',
          minWidth: 0,
          '--row-h': `${effRowH}px`,
        } as React.CSSProperties}
      >
        <div
          style={{
            display: 'grid',
            gridTemplateColumns: gridCols,
            minWidth: listMinW,
            width: scale > 1 ? `${Math.round(scale * 100)}%` : '100%',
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
            letterSpacing: '0.03em',
          }}
        >
          <span />
          <span />
          <span>Трек и исполнитель</span>
          {hasAnyAlbum && <span>Альбом</span>}
          <span style={{ textAlign: 'right' }}>Время</span>
          <span style={{ textAlign: 'right' }}>Действия</span>
        </div>
        {tracks.map((track, idx) => {
          const isCurrent =
            player.currentTrack?.video_id === track.video_id &&
            (!queueMode || idx === player.currentIndex);
          const isPlayingThis = isCurrent && player.isPlaying;
          const displayDuration =
            isCurrent && player.durationSec > 0 && (!track.duration || track.duration === '—')
              ? formatHumTime(player.durationSec)
              : track.duration || '—';
          return (
            <div
              key={`${track.video_id}-${idx}`}
              onDoubleClick={() => void player.playTrack(track, listContext)}
              style={{
                display: 'grid',
                gridTemplateColumns: gridCols,
                minWidth: listMinW,
                width: scale > 1 ? `${Math.round(scale * 100)}%` : '100%',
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
                title={isPlayingThis ? 'Пауза' : 'Играть'}
                onClick={() =>
                  isCurrent ? void player.togglePlay() : void player.playTrack(track, listContext)
                }
              >
                <ArgusIcon name={isPlayingThis ? 'pause' : 'play'} size={13} />
              </button>

              <button
                type="button"
                className={`vt-cover-btn${isPlayingThis ? ' is-playing' : ''}`}
                style={{ width: thumbPx, height: thumbPx }}
                title={isPlayingThis ? 'Пауза' : 'Слушать'}
                aria-label={`${isPlayingThis ? 'Пауза' : 'Слушать'}: ${track.title}`}
                onClick={(e) => handleCoverToggle(track, listContext, isCurrent, e)}
                onDoubleClick={(e) => e.stopPropagation()}
              >
                {track.cover_url ? (
                  <img src={track.cover_url} alt="" loading="lazy" />
                ) : (
                  <ArgusIcon name="music" size={Math.max(11, Math.min(18, Math.round(thumbPx * 0.48)))} />
                )}
                <span className="vt-cover-overlay" aria-hidden="true">
                  <ArgusIcon name={isPlayingThis ? 'pause' : 'play'} size={Math.max(10, Math.min(14, Math.round(thumbPx * 0.45)))} />
                </span>
              </button>

              <div style={{ minWidth: 0 }}>
                <div
                  style={{
                    fontSize: 12.6,
                    fontWeight: isCurrent ? 600 : 500,
                    color: isCurrent ? 'var(--accent)' : 'var(--text)',
                    whiteSpace: 'nowrap',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                  }}
                  title={track.title}
                >
                  {track.title}
                </div>
                <div
                  style={{
                    fontSize: 11.2,
                    color: 'var(--text-muted)',
                    whiteSpace: 'nowrap',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                  }}
                >
                  {track.artist_id ? (
                    <button
                      type="button"
                      onClick={() => void openBrowse(track.artist_id!)}
                      style={{
                        background: 'none',
                        border: 'none',
                        padding: 0,
                        color: 'inherit',
                        font: 'inherit',
                        cursor: 'pointer',
                        textDecoration: 'underline',
                        textDecorationColor: 'var(--border)',
                      }}
                    >
                      {track.artist}
                    </button>
                  ) : (
                    track.artist
                  )}
                </div>
              </div>

              {hasAnyAlbum && (
                <div
                  style={{
                    minWidth: 0,
                    fontSize: 11.5,
                    color: 'var(--text-muted)',
                    whiteSpace: 'nowrap',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                  }}
                >
                  {track.album_id ? (
                    <button
                      type="button"
                      onClick={() => void openBrowse(track.album_id!)}
                      style={{
                        background: 'none',
                        border: 'none',
                        padding: 0,
                        color: 'inherit',
                        font: 'inherit',
                        cursor: 'pointer',
                        textAlign: 'left',
                        maxWidth: '100%',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                      }}
                      title={`Открыть альбом: ${track.album}`}
                    >
                      {track.album || '—'}
                    </button>
                  ) : (
                    track.album || '—'
                  )}
                </div>
              )}

              <div className="tnum" style={{ fontSize: 11.5, color: isCurrent ? 'var(--accent)' : 'var(--text-dim)', textAlign: 'right' }}>
                {displayDuration}
              </div>

              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'flex-end', gap: 3 }}>
                <button
                  type="button"
                  className="btn-icon"
                  title="Запустить бесконечное Hum Radio по треку"
                  onClick={() => void player.startRadioFromTrack(track)}
                >
                  <ArgusIcon name="radio" size={13} />
                </button>
                {!queueMode && (
                  <button
                    type="button"
                    className="btn-icon"
                    title="Включить следующим в очередь"
                    onClick={() => player.playNext(track)}
                  >
                    <ArgusIcon name="list-plus" size={13} />
                  </button>
                )}
                <button
                  type="button"
                  className={`btn-icon ${track.liked ? 'rose' : ''}`}
                  title={track.liked ? 'Убрать из любимого' : 'В любимое'}
                  onClick={() => void handleToggleLike(track)}
                >
                  <ArgusIcon name="heart" size={13} />
                </button>
                <button
                  type="button"
                  className="btn-icon"
                  title="Сохранить офлайн в Downloads/Music"
                  disabled={savingId === track.video_id}
                  onClick={() => void handleSaveOffline(track)}
                >
                  <ArgusIcon name={savingId === track.video_id ? 'refresh' : 'download'} size={13} />
                </button>
                {queueMode && (
                  <button
                    type="button"
                    className="btn-icon rose"
                    title="Убрать из очереди"
                    onClick={() => player.removeFromQueue(idx)}
                  >
                    <ArgusIcon name="x" size={13} />
                  </button>
                )}
              </div>
            </div>
          );
        })}
      </div>
    );
  };

  const renderCollectionCards = (
    albums: HumAlbum[],
    artists: HumArtist[],
    playlists: HumPlaylist[]
  ) => {
    if (!showAlbums || (!albums.length && !artists.length && !playlists.length)) return null;
    return (
      <div style={{ padding: '10px 12px', borderBottom: '1px solid var(--border-soft)', display: 'flex', flexDirection: 'column', gap: 10 }}>
        {albums.length > 0 && (
          <div>
            <div style={{ fontSize: 11, color: 'var(--text-dim)', textTransform: 'uppercase', marginBottom: 6 }}>
              Альбомы
            </div>
            <div style={{ display: 'flex', gap: 8, overflowX: 'auto', paddingBottom: 4 }}>
              {albums.map((a) => {
                const subtitle = [a.artist, a.year].filter(Boolean).join(' · ');
                return (
                  <button
                    key={a.browse_id}
                    type="button"
                    onClick={() => void openBrowse(a.browse_id)}
                    style={{
                      width: 96,
                      flexShrink: 0,
                      textAlign: 'left',
                      padding: 5,
                      borderRadius: 'var(--radius)',
                      border: '1px solid var(--border)',
                      background: 'var(--bg-surface)',
                      color: 'var(--text)',
                      cursor: 'pointer',
                      fontFamily: 'inherit',
                      display: 'flex',
                      flexDirection: 'column',
                    }}
                  >
                    <HumAlbumCover url={a.cover_url} size={82} />
                    <div
                      style={{
                        fontSize: 12,
                        fontWeight: 600,
                        whiteSpace: 'nowrap',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                      }}
                      title={a.title}
                    >
                      {a.title}
                    </div>
                    <div
                      style={{
                        fontSize: 11,
                        color: 'var(--text-muted)',
                        whiteSpace: 'nowrap',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                      }}
                      title={subtitle}
                    >
                      {subtitle || 'Альбом'}
                    </div>
                  </button>
                );
              })}
            </div>
          </div>
        )}

        {artists.length > 0 && (
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
            {artists.map((ar) => (
              <button
                key={ar.browse_id}
                type="button"
                className="argus-btn"
                onClick={() => void openBrowse(ar.browse_id)}
              >
                <ArgusIcon name="mic" size={12} />
                <span>{ar.name}</span>
                {ar.subscribers && <span style={{ color: 'var(--text-dim)', fontSize: 10.5 }}>· {ar.subscribers}</span>}
              </button>
            ))}
          </div>
        )}

        {playlists.length > 0 && (
          <div>
            <div style={{ fontSize: 11, color: 'var(--text-dim)', textTransform: 'uppercase', marginBottom: 6 }}>
              Плейлисты
            </div>
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
              {playlists.map((pl) => (
                <button
                  key={pl.browse_id}
                  type="button"
                  className="argus-btn"
                  onClick={() => void openBrowse(pl.browse_id)}
                >
                  <ArgusIcon name="list-music" size={13} />
                  <span>{pl.title}</span>
                  {pl.author && <span style={{ color: 'var(--text-dim)', fontSize: 10.5 }}>· {pl.author}</span>}
                </button>
              ))}
            </div>
          </div>
        )}
      </div>
    );
  };

  const curTrackCount =
    subView === 'explore'
      ? homeData?.tracks.length || 0
      : subView === 'search'
        ? searchData?.tracks.length || 0
        : subView === 'queue'
          ? player.queue.length
          : subView === 'library'
            ? libTab === 'liked' ? likedTracks.length : historyTracks.length
            : browseData?.tracks.length || 0;
  const curAlbumCount =
    subView === 'explore'
      ? homeData?.albums.length || 0
      : subView === 'search'
        ? searchData?.albums.length || 0
        : 0;
  const streamCodecLabel = player.streamInfo?.mime_type
    ? player.streamInfo.mime_type.includes('webm') || player.streamInfo.mime_type.includes('opus')
      ? 'OPUS'
      : 'M4A'
    : 'Поток';
  const streamBitrate = player.streamInfo?.bitrate || 0;
  const humPlayerNode = (
    <HumPlayerBar
      player={player}
      placement={playerPos}
      showLyrics={showLyrics}
      onChangePlacement={changePlayerPos}
      onToggleLyrics={() => setShowLyrics((v) => !v)}
      onToggleLike={(tr) => void handleToggleLike(tr)}
      onSaveOffline={(tr) => void handleSaveOffline(tr)}
    />
  );

  return (
    <div style={{ display: 'flex', flex: 1, minHeight: 0, overflow: 'hidden', background: 'var(--bg-table)' }}>
      {/* CENTER COLUMN: owns player (top or bottom) + 64px status bar + header + chips + content */}
      <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
        {playerPos === 'top' && humPlayerNode}

        {/* Unified 64px Hum Status Bar */}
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
          <GaugeTile
            label={streamCodecLabel}
            value={streamBitrate > 0 ? `${streamBitrate}k` : 'Авто'}
            pct={streamBitrate > 0 ? Math.min(100, (streamBitrate / 192) * 100) : 0}
            color="var(--accent)"
          />
          <MetricTile label="Треков" value={String(curTrackCount)} />
          <MetricTile label="Альбомов" value={String(curAlbumCount)} />
          <MetricTile
            label="Движок"
            value={player.engineMode === 'mpv' ? 'mpv IPC' : 'WebAudio'}
            tone="accent"
          />
          <MetricTile
            label="Маршрут"
            value={proxyInfo.label}
            tone={proxyInfo.proxy_url ? 'emerald' : 'default'}
          />
          {player.sleepTimerMin > 0 && (
            <MetricTile label="Таймер" value={formatHumTime(player.sleepRemainingSec)} tone="amber" />
          )}
          <div style={{ flex: 1, minWidth: 8 }} />
          <ModuleVpnToggle module="hum" compact onToast={onToast} />
          <span style={{ fontSize: 10.5, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>
            ● Hum · LRCLIB
          </span>
        </div>

        {/* Clean 1-row Header + Quick Preset Chips */}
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
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6, flexWrap: 'wrap' }}>
            <div className="seg-row" style={{ width: 'auto', flexShrink: 0 }}>
              <button type="button" className={`seg-btn${subView === 'explore' ? ' active' : ''}`} style={{ padding: '0 8px' }} onClick={() => setSubView('explore')}>
                Подборка
              </button>
              <button type="button" className={`seg-btn${subView === 'search' ? ' active' : ''}`} style={{ padding: '0 8px' }} onClick={() => setSubView('search')}>
                Поиск
              </button>
              <button type="button" className={`seg-btn${subView === 'queue' ? ' active' : ''}`} style={{ padding: '0 8px' }} onClick={() => setSubView('queue')}>
                Очередь ({player.queue.length})
              </button>
              <button
                type="button"
                className={`seg-btn${subView === 'library' ? ' active' : ''}`}
                style={{ padding: '0 8px' }}
                onClick={() => {
                  refreshLibrary();
                  setSubView('library');
                }}
              >
                Медиатека ({likedTracks.length})
              </button>
            </div>

            <form
              onSubmit={(e) => {
                e.preventDefault();
                setActivePreset('');
                void runSearch(filter);
              }}
              style={{ flex: '1 1 200px', maxWidth: 420, display: 'flex', alignItems: 'center', gap: 5 }}
            >
              <div className="search-box" style={{ flex: 1 }}>
                <span className="search-ico" style={{ left: 9 }}>
                  <ArgusIcon name="search" size={13} />
                </span>
                <input
                  className="argus-inp"
                  style={{ width: '100%', paddingLeft: 28, paddingRight: 10, height: 26 }}
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder="Hum: трек, артист, альбом…"
                />
              </div>
              <button type="submit" className="argus-btn xs primary" style={{ height: 26 }} disabled={loading}>
                {loading ? '…' : 'Найти'}
              </button>
            </form>

            <button
              type="button"
              className="btn-icon"
              disabled={loading}
              onClick={() => void loadExplore()}
              title="Обновить подборку"
            >
              <ArgusIcon name="refresh" size={13} />
            </button>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 5, flexWrap: 'wrap' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
              {HUM_QUICK_PRESETS.map((p) => (
                <button
                  key={p.label}
                  type="button"
                  className={`argus-btn xs${activePreset === p.label ? ' accent' : ''}`}
                  onClick={() => {
                    setActivePreset(p.label);
                    setQuery(p.query);
                    void runSearch('songs', p.query);
                  }}
                >
                  {p.label}
                </button>
              ))}
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
              <button
                type="button"
                className={`argus-btn xs${showRowSizing || rowViewMode === 'expanded_poster' ? ' accent' : ''}`}
                onClick={() => setShowRowSizing((v) => !v)}
                title="Вид строк (Компактный / Расширенный с постером), размер и масштаб Hum"
              >
                <ArgusIcon name="sliders" size={11} />
                <span>{rowViewMode === 'expanded_poster' ? 'Вид: Постеры' : 'Строки'}</span>
              </button>
              {(subView === 'explore' || subView === 'search') && (
                <button type="button" className="argus-btn xs" onClick={() => setShowAlbums((v) => !v)}>
                  {showAlbums ? 'Свернуть альбомы' : 'Альбомы'}
                </button>
              )}
              {subView === 'explore' && homeData?.tracks.length ? (
                <button
                  type="button"
                  className="argus-btn xs accent"
                  onClick={() => void player.playTrack(homeData.tracks[0], homeData.tracks)}
                >
                  <ArgusIcon name="play" size={11} />
                  <span>Играть всё</span>
                </button>
              ) : null}
            </div>
          </div>

          {showRowSizing && (
            <RowSizeSliders
              compact
              scopeLabel="Hum"
              rowHeightPx={rowHeightPx ?? 38}
              defaultRowHeightPx={38}
              isCustomHeight={rowHeightPx !== undefined}
              widthScalePct={widthScalePct}
              rowViewMode={rowViewMode}
              expandedPosterPx={expandedPosterPx}
              expandedHeaderScalePct={expandedHeaderScalePct}
              expandedShowDesc={expandedShowDesc}
              descCheckboxLabel="Показывать альбом и детали трека"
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

          {subView === 'search' && (
            <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
              {FILTER_LABELS.map((f) => (
                <button
                  key={f.id}
                  type="button"
                  className={`argus-btn xs ${filter === f.id ? 'active' : ''}`}
                  onClick={() => {
                    setFilter(f.id);
                    if (query.trim()) void runSearch(f.id);
                  }}
                >
                  {f.label}
                </button>
              ))}
            </div>
          )}
        </div>

        {/* Scrollable main content */}
        <div style={{ flex: 1, minHeight: 0, overflowY: 'auto' }}>
          {subView === 'explore' && (
            <>
              {homeData && renderCollectionCards(homeData.albums, homeData.artists, homeData.playlists)}
              {renderTrackTable(
                homeData?.tracks || [],
                homeData?.tracks || [],
                loading ? 'Загрузка подборки YouTube Music…' : 'Нет треков. Нажмите «РФ» или проверьте AWG/Tor в сайдбаре.'
              )}
            </>
          )}

          {subView === 'search' && (
            <>
              {searchData && renderCollectionCards(searchData.albums, searchData.artists, searchData.playlists)}
              {renderTrackTable(
                searchData?.tracks || [],
                searchData?.tracks || [],
                loading ? 'Поиск в YouTube Music…' : 'Введите запрос выше, чтобы искать песни, альбомы, артистов или плейлисты.'
              )}
            </>
          )}

          {subView === 'browse' && (
            <>
              <div
                style={{
                  padding: '10px 12px',
                  borderBottom: '1px solid var(--border-soft)',
                  display: 'flex',
                  alignItems: 'center',
                  gap: 10,
                  background: 'var(--bg-surface)',
                }}
              >
                <button type="button" className="argus-btn xs" onClick={() => setSubView(searchData ? 'search' : 'explore')}>
                  ← Назад
                </button>
                {browseData?.cover_url && (
                  <img
                    src={browseData.cover_url}
                    alt=""
                    style={{ width: 42, height: 42, borderRadius: 5, objectFit: 'cover', border: '1px solid var(--border)' }}
                  />
                )}
                <div style={{ minWidth: 0, flex: 1 }}>
                  <div style={{ fontSize: 13.5, fontWeight: 600 }}>{browseData?.title || 'Загрузка…'}</div>
                  <div style={{ fontSize: 11.2, color: 'var(--text-muted)' }}>{browseData?.subtitle}</div>
                </div>
                {browseData?.tracks.length ? (
                  <div style={{ display: 'flex', gap: 5 }}>
                    <button
                      type="button"
                      className="argus-btn primary"
                      onClick={() => void player.playTrack(browseData.tracks[0], browseData.tracks)}
                    >
                      <ArgusIcon name="play" size={12} />
                      <span>Играть всё</span>
                    </button>
                    <button
                      type="button"
                      className="argus-btn"
                      onClick={() => void player.startRadioFromTrack(browseData.tracks[0])}
                    >
                      <ArgusIcon name="radio" size={12} />
                      <span>Радио ∞</span>
                    </button>
                  </div>
                ) : null}
              </div>
              {browseData && renderCollectionCards(browseData.albums, [], browseData.playlists)}
              {renderTrackTable(
                browseData?.tracks || [],
                browseData?.tracks || [],
                loading ? 'Загрузка альбома / плейлиста…' : 'Треки не найдены.'
              )}
            </>
          )}

          {subView === 'queue' && (
            <>
              <div
                style={{
                  padding: '8px 12px',
                  borderBottom: '1px solid var(--border-soft)',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                }}
              >
                <span style={{ fontSize: 12, fontWeight: 600 }}>
                  Очередь воспроизведения ({player.queue.length}) ·{' '}
                  <span style={{ color: player.radioEnabled ? 'var(--emerald)' : 'var(--text-dim)' }}>
                    Бесконечное радио {player.radioEnabled ? 'ВКЛ' : 'ВЫКЛ'}
                  </span>
                </span>
                <div style={{ display: 'flex', gap: 5 }}>
                  <button type="button" className="argus-btn xs" onClick={player.toggleRadio}>
                    <ArgusIcon name="radio" size={11} />
                    <span>{player.radioEnabled ? 'Выкл радио' : 'Вкл радио'}</span>
                  </button>
                  <button type="button" className="argus-btn xs rose" onClick={player.clearQueue}>
                    Очистить
                  </button>
                </div>
              </div>
              {renderTrackTable(player.queue, player.queue, 'Очередь пуста. Запустите любой трек или Радио ∞.', true)}
            </>
          )}

          {subView === 'library' && (
            <>
              <div
                style={{
                  padding: '7px 12px',
                  borderBottom: '1px solid var(--border-soft)',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                }}
              >
                <div style={{ display: 'flex', gap: 5 }}>
                  <button
                    type="button"
                    className={`argus-btn xs ${libTab === 'liked' ? 'active' : ''}`}
                    onClick={() => setLibTab('liked')}
                  >
                    Любимые ({likedTracks.length})
                  </button>
                  <button
                    type="button"
                    className={`argus-btn xs ${libTab === 'history' ? 'active' : ''}`}
                    onClick={() => setLibTab('history')}
                  >
                    История ({historyTracks.length})
                  </button>
                </div>
                {libTab === 'history' && historyTracks.length > 0 && (
                  <button
                    type="button"
                    className="argus-btn xs rose"
                    onClick={() =>
                      void humBridge.clearHistory().then(() => {
                        refreshLibrary();
                        onToast('История Hum очищена');
                      })
                    }
                  >
                    Очистить историю
                  </button>
                )}
              </div>
              {libTab === 'liked'
                ? renderTrackTable(likedTracks, likedTracks, 'Отмечайте треки сердцем — они сохранятся в SQLite навсегда.')
                : renderTrackTable(historyTracks, historyTracks, 'История прослушиваний Hum пока пуста.')}
            </>
          )}
        </div>
        {playerPos === 'bottom' && humPlayerNode}
      </div>

      {/* FULL-HEIGHT RIGHT LYRICS PANEL (never overlapped by player) */}
      {showLyrics && (
        <HumLyricsPanel
          track={player.currentTrack}
          progressSec={player.progressSec}
          lyrics={player.lyrics}
          lyricsLoading={player.lyricsLoading}
          streamInfo={player.streamInfo}
          prefetchedVideoId={player.prefetchedVideoId}
          nextVideoId={nextQueueTrack?.video_id}
          onSeekTo={(sec) => void player.seekTo(sec)}
          onRefreshLyrics={player.refreshLyrics}
          onClose={() => setShowLyrics(false)}
        />
      )}
    </div>
  );
};
