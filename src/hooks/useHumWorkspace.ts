import { useCallback, useEffect, useMemo, useState } from 'react';
import { humBridge } from '../api/humBridge';
import type { HumPlayerController } from './useHumPlayer';
import type {
  HumBrowseResult,
  HumProxyInfo,
  HumSearchFilter,
  HumSearchResult,
  HumSubView,
  HumTrack,
} from '../types/hum';
import type { MediaRow } from '../types/argus';
import { logUiAction } from '../utils/activityLogger';
import { humTrackToMediaRow } from '../utils/humTableAdapter';
import { addSearchHistory } from '../utils/searchHistoryStore';
import { readTabState, writeTabState } from '../utils/tabStateStore';

interface HumPersistedState {
  subView: HumSubView;
  query: string;
  filter: HumSearchFilter;
  activePreset: string;
  libTab: 'liked' | 'history';
  showAlbums: boolean;
  homeData: HumSearchResult | null;
  searchData: HumSearchResult | null;
  browseData: HumBrowseResult | null;
}

export function useHumWorkspace(
  player: HumPlayerController,
  onToast: (msg: string) => void,
  onFocusLyrics?: () => void
) {
  const initState = useMemo(
    () =>
      readTabState<HumPersistedState>('hum', {
        subView: 'explore',
        query: '',
        filter: 'songs',
        activePreset: '',
        libTab: 'liked',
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
  const [proxyInfo, setProxyInfo] = useState<HumProxyInfo>({
    mode: 'auto',
    label: 'Прямое',
    proxy_url: null,
  });
  const [homeData, setHomeData] = useState<HumSearchResult | null>(initState.homeData);
  const [searchData, setSearchData] = useState<HumSearchResult | null>(initState.searchData);
  const [browseData, setBrowseData] = useState<HumBrowseResult | null>(initState.browseData);
  const [likedTracks, setLikedTracks] = useState<HumTrack[]>([]);
  const [historyTracks, setHistoryTracks] = useState<HumTrack[]>([]);
  const [libTab, setLibTab] = useState<'liked' | 'history'>(initState.libTab);
  const [showAlbums, setShowAlbums] = useState(initState.showAlbums);
  const [activePreset, setActivePreset] = useState(initState.activePreset);
  const [savingId, setSavingId] = useState<string | null>(null);

  useEffect(() => {
    writeTabState<HumPersistedState>('hum', {
      subView,
      query,
      filter,
      activePreset,
      libTab,
      showAlbums,
      homeData: homeData
        ? { ...homeData, tracks: homeData.tracks.slice(0, 60), albums: homeData.albums.slice(0, 24) }
        : null,
      searchData: searchData
        ? {
            ...searchData,
            tracks: searchData.tracks.slice(0, 60),
            albums: searchData.albums.slice(0, 24),
          }
        : null,
      browseData: browseData
        ? { ...browseData, tracks: browseData.tracks.slice(0, 80) }
        : null,
    });
  }, [subView, query, filter, activePreset, libTab, showAlbums, homeData, searchData, browseData]);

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
      addSearchHistory('tab_hum', q);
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

  const queueMode = subView === 'queue';

  const activeTracks = useMemo<HumTrack[]>(() => {
    if (subView === 'explore') return homeData?.tracks || [];
    if (subView === 'search') return searchData?.tracks || [];
    if (subView === 'browse') return browseData?.tracks || [];
    if (subView === 'queue') return player.queue;
    return libTab === 'liked' ? likedTracks : historyTracks;
  }, [subView, homeData?.tracks, searchData?.tracks, browseData?.tracks, player.queue, libTab, likedTracks, historyTracks]);

  const { rows, trackLookup } = useMemo(() => {
    const map = new Map<string, { track: HumTrack; idx: number }>();
    const adapted: MediaRow[] = activeTracks.map((tr, idx) => {
      const r = humTrackToMediaRow(tr, idx, {
        queueMode,
        currentTrackId: player.currentTrack?.video_id,
        currentIndex: player.currentIndex,
        isPlaying: player.isPlaying,
        durationSec: player.durationSec,
      });
      map.set(r.id, { track: tr, idx });
      return r;
    });
    return { rows: adapted, trackLookup: map };
  }, [activeTracks, queueMode, player.currentTrack?.video_id, player.currentIndex, player.isPlaying, player.durationSec]);

  const getRowPlayState = useCallback(
    (row: MediaRow): 'playing' | 'paused' | 'idle' => {
      const found = trackLookup.get(row.id);
      if (!found) return 'idle';
      const isCur =
        player.currentTrack?.video_id === found.track.video_id &&
        (!queueMode || found.idx === player.currentIndex);
      if (!isCur) return 'idle';
      return player.isPlaying ? 'playing' : 'paused';
    },
    [trackLookup, player.currentTrack?.video_id, player.currentIndex, player.isPlaying, queueMode]
  );

  const handleRowAction = useCallback(
    (actionId: string, row: MediaRow) => {
      const found = trackLookup.get(row.id);
      if (!found) return;
      const { track, idx } = found;
      const isCurrent =
        player.currentTrack?.video_id === track.video_id &&
        (!queueMode || idx === player.currentIndex);

      switch (actionId) {
        case 'act_play': {
          const isPlayingNow = isCurrent && player.isPlaying;
          logUiAction('Hum', 'ok', isPlayingNow ? 'Пауза в Hum' : 'Запуск трека Hum', track.title);
          if (isCurrent) {
            void player.togglePlay();
          } else {
            void player.playTrack(track, activeTracks);
          }
          break;
        }
        case 'act_like':
        case 'act_favorite':
          void handleToggleLike(track);
          break;
        case 'act_play_next':
          player.playNext(track);
          onToast(`Следующий в очереди: ${track.title}`);
          break;
        case 'act_queue_add':
          void player.startRadioFromTrack(track);
          break;
        case 'act_download':
          void handleSaveOffline(track);
          break;
        case 'act_lyrics':
          if (!isCurrent) {
            void player.playTrack(track, activeTracks);
          }
          onFocusLyrics?.();
          break;
        case 'act_remove_list':
        case 'act_delete_disk':
          if (queueMode) {
            player.removeFromQueue(idx);
          }
          break;
        case 'act_copy_magnet':
        case 'act_share':
          if (navigator.clipboard) {
            void navigator.clipboard.writeText(`https://music.youtube.com/watch?v=${track.video_id}`);
          }
          onToast('Ссылка YouTube Music скопирована');
          break;
        default:
          break;
      }
    },
    [trackLookup, player, queueMode, activeTracks, handleToggleLike, handleSaveOffline, onToast, onFocusLyrics]
  );

  const curAlbumCount =
    subView === 'explore'
      ? homeData?.albums.length || 0
      : subView === 'search'
        ? searchData?.albums.length || 0
        : 0;

  const emptyText = useMemo(() => {
    if (subView === 'explore') {
      return loading
        ? 'Загрузка подборки YouTube Music…'
        : 'Нет треков. Нажмите «РФ» или проверьте AWG/Tor в сайдбаре.';
    }
    if (subView === 'search') {
      return loading
        ? 'Поиск в YouTube Music…'
        : 'Введите запрос выше, чтобы искать песни, альбомы, артистов или плейлисты.';
    }
    if (subView === 'browse') {
      return loading ? 'Загрузка альбома / плейлиста…' : 'Треки не найдены.';
    }
    if (subView === 'queue') {
      return 'Очередь пуста. Запустите любой трек или Радио ∞.';
    }
    return libTab === 'liked'
      ? 'Отмечайте треки сердцем — они сохранятся в SQLite навсегда.'
      : 'История прослушиваний Hum пока пуста.';
  }, [subView, loading, libTab]);

  return {
    subView,
    setSubView,
    query,
    setQuery,
    filter,
    setFilter,
    loading,
    proxyInfo,
    homeData,
    searchData,
    browseData,
    likedTracks,
    historyTracks,
    libTab,
    setLibTab,
    showAlbums,
    setShowAlbums,
    activePreset,
    setActivePreset,
    savingId,
    nextQueueTrack,
    activeTracks,
    rows,
    curAlbumCount,
    emptyText,
    refreshLibrary,
    loadExplore,
    runSearch,
    openBrowse,
    handleToggleLike,
    handleSaveOffline,
    getRowPlayState,
    handleRowAction,
  };
}

export type HumWorkspaceController = ReturnType<typeof useHumWorkspace>;
