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
import { HumLyricsPanel } from './HumLyricsPanel';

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

export const HumView: React.FC<HumViewProps> = ({ player, onToast }) => {
  const [subView, setSubView] = useState<HumSubView>('explore');
  const [query, setQuery] = useState('');
  const [filter, setFilter] = useState<HumSearchFilter>('songs');
  const [loading, setLoading] = useState(false);
  const [proxyInfo, setProxyInfo] = useState<HumProxyInfo>({ mode: 'auto', label: 'Прямое', proxy_url: null });
  const [homeData, setHomeData] = useState<HumSearchResult | null>(null);
  const [searchData, setSearchData] = useState<HumSearchResult | null>(null);
  const [browseData, setBrowseData] = useState<HumBrowseResult | null>(null);
  const [likedTracks, setLikedTracks] = useState<HumTrack[]>([]);
  const [historyTracks, setHistoryTracks] = useState<HumTrack[]>([]);
  const [libTab, setLibTab] = useState<'liked' | 'history'>('liked');
  const [showLyrics, setShowLyrics] = useState(true);
  const [savingId, setSavingId] = useState<string | null>(null);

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
    void loadExplore();
    refreshLibrary();
  }, [loadExplore, refreshLibrary]);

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

  const renderTrackTable = (tracks: HumTrack[], listContext: HumTrack[], emptyText: string, queueMode = false) => {
    if (!tracks.length) {
      return (
        <div style={{ padding: 28, textAlign: 'center', color: 'var(--text-dim)', fontSize: 12.5 }}>
          {emptyText}
        </div>
      );
    }
    return (
      <div style={{ display: 'flex', flexDirection: 'column' }}>
        <div
          style={{
            display: 'grid',
            gridTemplateColumns: '32px 34px minmax(160px, 1.4fr) minmax(110px, 1fr) 56px 120px',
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
          <span>Альбом</span>
          <span style={{ textAlign: 'right' }}>Время</span>
          <span style={{ textAlign: 'right' }}>Действия</span>
        </div>
        {tracks.map((track, idx) => {
          const isCurrent =
            player.currentTrack?.video_id === track.video_id &&
            (!queueMode || idx === player.currentIndex);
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
                gridTemplateColumns: '32px 34px minmax(160px, 1.4fr) minmax(110px, 1fr) 56px 120px',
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
                title={isCurrent && player.isPlaying ? 'Пауза' : 'Играть'}
                onClick={() =>
                  isCurrent ? void player.togglePlay() : void player.playTrack(track, listContext)
                }
              >
                <ArgusIcon name={isCurrent && player.isPlaying ? 'pause' : 'play'} size={13} />
              </button>

              {track.cover_url ? (
                <img
                  src={track.cover_url}
                  alt=""
                  loading="lazy"
                  style={{
                    width: 28,
                    height: 28,
                    borderRadius: 4,
                    objectFit: 'cover',
                    border: '1px solid var(--border-soft)',
                  }}
                />
              ) : (
                <div
                  style={{
                    width: 28,
                    height: 28,
                    borderRadius: 4,
                    background: 'var(--bg-elevated)',
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    color: 'var(--text-dim)',
                  }}
                >
                  <ArgusIcon name="music" size={13} />
                </div>
              )}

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
    if (!albums.length && !artists.length && !playlists.length) return null;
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
                      width: 132,
                      flexShrink: 0,
                      textAlign: 'left',
                      padding: 6,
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
                    <HumAlbumCover url={a.cover_url} size={118} />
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

  return (
    <div style={{ display: 'flex', flexDirection: 'column', flex: 1, minHeight: 0, overflow: 'hidden', background: 'var(--bg-table)' }}>
      {/* Top Toolbar */}
      <div
        style={{
          background: 'var(--bg-surface)',
          borderBottom: '1px solid var(--border)',
          padding: '6px 10px',
          display: 'flex',
          flexDirection: 'column',
          gap: 6,
          flexShrink: 0,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
            <button
              type="button"
              className={`argus-btn ${subView === 'explore' ? 'active' : ''}`}
              onClick={() => setSubView('explore')}
            >
              <ArgusIcon name="sparkles" size={13} />
              <span>Подборка</span>
            </button>
            <button
              type="button"
              className="argus-btn"
              title="Подобрать свежие русские треки через YouTube Music / yt-dlp"
              onClick={() => {
                setQuery('русские хиты новинки');
                void runSearch('songs', 'русские хиты новинки');
              }}
            >
              <ArgusIcon name="music" size={13} />
              <span>Русская</span>
            </button>
            <button
              type="button"
              className={`argus-btn ${subView === 'search' ? 'active' : ''}`}
              onClick={() => setSubView('search')}
            >
              <ArgusIcon name="search" size={13} />
              <span>Поиск</span>
            </button>
            <button
              type="button"
              className={`argus-btn ${subView === 'queue' ? 'active' : ''}`}
              onClick={() => setSubView('queue')}
            >
              <ArgusIcon name="list-music" size={13} />
              <span className="tnum">Очередь ({player.queue.length})</span>
            </button>
            <button
              type="button"
              className={`argus-btn ${subView === 'library' ? 'active' : ''}`}
              onClick={() => {
                refreshLibrary();
                setSubView('library');
              }}
            >
              <ArgusIcon name="heart" size={13} />
              <span className="tnum">Медиатека ({likedTracks.length})</span>
            </button>
          </div>

          <form
            onSubmit={(e) => {
              e.preventDefault();
              void runSearch(filter);
            }}
            style={{ flex: '1 1 240px', maxWidth: 420, display: 'flex', alignItems: 'center', gap: 5 }}
          >
            <div className="search-box" style={{ flex: 1 }}>
              <span className="search-ico" style={{ left: 9 }}>
                <ArgusIcon name="search" size={13} />
              </span>
              <input
                className="argus-inp"
                style={{ width: '100%', paddingLeft: 28, paddingRight: 10, height: 28 }}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Hum: трек, артист, альбом, плейлист YouTube Music…"
              />
            </div>
            <button type="submit" className="argus-btn primary" disabled={loading}>
              {loading ? '…' : 'Найти'}
            </button>
          </form>

          <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
            <span
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 5,
                fontSize: 11,
                color: 'var(--text-muted)',
                padding: '0 8px',
                height: 24,
                borderRadius: 4,
                border: '1px solid var(--border)',
                background: 'var(--bg-input)',
                whiteSpace: 'nowrap',
              }}
              title="Активный маршрут YouTube Music и LRCLIB"
            >
              <span className={`dot ${proxyInfo.proxy_url ? 'emerald' : 'accent'}`} />
              <span>{proxyInfo.label}</span>
            </span>

            <select
              className="argus-select compact"
              value={player.engineMode}
              onChange={(e) => player.setEngineMode(e.target.value as 'webaudio' | 'mpv')}
              title="Движок воспроизведения Hum"
            >
              <option value="webaudio">Движок: WebAudio</option>
              <option value="mpv">Движок: mpv.exe (IPC)</option>
            </select>

            <button
              type="button"
              className={`argus-btn xs ${player.normalize ? 'accent' : ''}`}
              title="Нормализация громкости ReplayGain"
              onClick={player.toggleNormalize}
            >
              RG
            </button>
            <button
              type="button"
              className={`argus-btn xs ${player.sleepTimerMin > 0 ? 'accent' : ''}`}
              title="Таймер сна с плавным затуханием"
              onClick={player.cycleSleepTimer}
            >
              <ArgusIcon name="timer" size={12} />
              <span className="tnum">
                {player.sleepTimerMin > 0 ? formatHumTime(player.sleepRemainingSec) : 'Сон'}
              </span>
            </button>
          </div>
        </div>

        {/* Search filter bar */}
        {subView === 'search' && (
          <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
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

      {/* Main Split Workspace */}
      <div style={{ display: 'flex', flex: 1, minHeight: 0, overflow: 'hidden' }}>
        <div style={{ flex: 1, minWidth: 0, overflowY: 'auto' }}>
          {subView === 'explore' && (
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
                  Hum · Подборка YouTube Music {loading ? '(загрузка…)' : ''}
                </span>
                <div style={{ display: 'flex', gap: 5 }}>
                  {homeData?.tracks.length ? (
                    <button
                      type="button"
                      className="argus-btn xs accent"
                      onClick={() => void player.playTrack(homeData.tracks[0], homeData.tracks)}
                    >
                      <ArgusIcon name="play" size={11} />
                      <span>Играть всё</span>
                    </button>
                  ) : null}
                  <button type="button" className="argus-btn xs" onClick={() => void loadExplore()}>
                    <ArgusIcon name="refresh" size={11} />
                    <span>Обновить</span>
                  </button>
                </div>
              </div>
              {homeData && renderCollectionCards(homeData.albums, homeData.artists, homeData.playlists)}
              {renderTrackTable(
                homeData?.tracks || [],
                homeData?.tracks || [],
                loading ? 'Загрузка подборки YouTube Music…' : 'Нет треков. Проверьте поиск или включите AWG/Tor в сайдбаре.'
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

      {/* Bottom Docked Hum Player Bar */}
      <div
        style={{
          height: 54,
          flexShrink: 0,
          background: 'var(--bg-surface)',
          borderTop: '1px solid var(--border)',
          padding: '0 12px',
          display: 'grid',
          gridTemplateColumns: 'minmax(160px, 1fr) minmax(240px, 1.4fr) auto',
          alignItems: 'center',
          gap: 12,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 9, minWidth: 0 }}>
          {player.currentTrack?.cover_url ? (
            <img
              src={player.currentTrack.cover_url}
              alt=""
              style={{ width: 36, height: 36, borderRadius: 4, objectFit: 'cover', border: '1px solid var(--border)', flexShrink: 0 }}
            />
          ) : (
            <div
              style={{
                width: 36,
                height: 36,
                borderRadius: 4,
                background: 'var(--bg-elevated)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                color: 'var(--accent)',
                flexShrink: 0,
              }}
            >
              <ArgusIcon name="radio" size={16} />
            </div>
          )}
          <div style={{ minWidth: 0, flex: 1 }}>
            <div style={{ fontSize: 12.4, fontWeight: 600, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
              {player.currentTrack ? player.currentTrack.title : 'Hum готов к запуску'}
            </div>
            <div style={{ fontSize: 11, color: 'var(--text-muted)', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
              {player.currentTrack
                ? player.loadingStream
                  ? 'Загрузка аудиопотока…'
                  : player.currentTrack.artist
                : 'YouTube Music · LRCLIB · Бесконечное радио'}
            </div>
          </div>
          {player.currentTrack && (
            <button
              type="button"
              className={`btn-icon ${player.currentTrack.liked ? 'rose' : ''}`}
              onClick={() => void handleToggleLike(player.currentTrack!)}
              title="Нравится"
            >
              <ArgusIcon name="heart" size={14} />
            </button>
          )}
        </div>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 6 }}>
            <button
              type="button"
              className={`btn-icon ${player.shuffle ? 'accent' : ''}`}
              onClick={player.toggleShuffle}
              title="Перемешать"
            >
              <ArgusIcon name="shuffle" size={13} />
            </button>
            <button type="button" className="btn-icon" onClick={() => void player.prevTrack()} title="Предыдущий">
              <ArgusIcon name="skip-back" size={14} />
            </button>
            <button
              type="button"
              className="btn-icon accent"
              style={{
                width: 28,
                height: 28,
                borderRadius: '50%',
                border: '1px solid rgba(var(--accent-rgb), 0.5)',
                background: 'rgba(var(--accent-rgb), 0.14)',
              }}
              onClick={() => void player.togglePlay()}
              title={player.isPlaying ? 'Пауза' : 'Воспроизвести'}
            >
              <ArgusIcon name={player.loadingStream ? 'refresh' : player.isPlaying ? 'pause' : 'play'} size={14} />
            </button>
            <button type="button" className="btn-icon" onClick={() => void player.nextTrack()} title="Следующий">
              <ArgusIcon name="skip-forward" size={14} />
            </button>
            <button
              type="button"
              className={`btn-icon ${player.repeatMode !== 'off' ? 'accent' : ''}`}
              onClick={player.cycleRepeat}
              title={`Повтор: ${player.repeatMode}`}
            >
              <ArgusIcon name="repeat" size={13} />
            </button>
            <button type="button" className="btn-icon" onClick={() => void player.stop()} title="Стоп">
              <ArgusIcon name="square" size={12} />
            </button>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 7 }}>
            <span className="tnum" style={{ fontSize: 10.5, color: 'var(--text-dim)', minWidth: 32, textAlign: 'right' }}>
              {formatHumTime(player.progressSec)}
            </span>
            <input
              type="range"
              min={0}
              max={Math.max(1, player.durationSec)}
              value={Math.min(player.progressSec, Math.max(1, player.durationSec))}
              onChange={(e) => void player.seekTo(Number(e.target.value))}
              style={{ flex: 1, accentColor: 'var(--accent)', height: 4, cursor: 'pointer' }}
            />
            <span className="tnum" style={{ fontSize: 10.5, color: 'var(--text-dim)', minWidth: 32 }}>
              {formatHumTime(player.durationSec)}
            </span>
          </div>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <button
            type="button"
            className={`argus-btn xs ${player.radioEnabled ? 'accent' : ''}`}
            onClick={player.toggleRadio}
            title="Автоподбор следующих треков (Hum Radio)"
          >
            <ArgusIcon name="radio" size={11} />
            <span>Радио</span>
          </button>
          <button type="button" className="btn-icon" onClick={player.toggleMute} title="Звук">
            <ArgusIcon name={player.muted || player.volume === 0 ? 'volume-x' : 'volume'} size={14} />
          </button>
          <input
            type="range"
            min={0}
            max={100}
            value={Math.round((player.muted ? 0 : player.volume) * 100)}
            onChange={(e) => player.setVolume(Number(e.target.value) / 100)}
            style={{ width: 68, accentColor: 'var(--accent)', height: 4, cursor: 'pointer' }}
          />
          <button
            type="button"
            className={`argus-btn xs ${showLyrics ? 'active' : ''}`}
            onClick={() => setShowLyrics((v) => !v)}
            title="Синхронизированный текст песни LRCLIB"
          >
            Текст
          </button>
        </div>
      </div>
    </div>
  );
};
