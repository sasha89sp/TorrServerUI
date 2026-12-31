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
import type { PlaylistRecord } from '../types/stage3';
import { logUiAction } from '../utils/activityLogger';
import { humTrackToMediaRow } from '../utils/humTableAdapter';
import { addSearchHistory } from '../utils/searchHistoryStore';
import {
  SYSTEM_FAVORITES_ID,
  TAB_PLAYLISTS_CHANGED_EVENT,
  createLocalTabPlaylist,
  deleteLocalTabPlaylist,
  getStartupPlaylistPolicy,
  loadLocalTabPlaylists,
  moveLocalTabPlaylistItem,
  renameLocalTabPlaylist,
  resolveStartupPlaylistId,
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

interface HumPersistedState {
  subView: HumSubView;
  query: string;
  filter: HumSearchFilter;
  activePreset: string;
  libTab: string;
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
        libTab: SYSTEM_FAVORITES_ID,
        showAlbums: true,
        homeData: null,
        searchData: null,
        browseData: null,
      }),
    []
  );

  const [tabPlaylists, setTabPlaylists] = useState<LocalTabPlaylist[]>(
    () => loadLocalTabPlaylists('hum').playlists
  );
  const [itemsByKey, setItemsByKey] = useState<Record<string, unknown>>(
    () => loadLocalTabPlaylists('hum').itemsByKey
  );
  const [startupPolicy, setStartupPolicyState] = useState<StartupPlaylistPolicy>(() =>
    getStartupPlaylistPolicy('hum')
  );

  const [subView, setSubView] = useState<HumSubView>(() => {
    const policy = getStartupPlaylistPolicy('hum');
    if (policy.mode === 'always_favorites' || policy.mode === 'specific') {
      return 'library';
    }
    return initState.subView;
  });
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
  const [libTab, setLibTabState] = useState<string>(() => {
    const loaded = loadLocalTabPlaylists('hum');
    const normalizedSaved = initState.libTab === 'liked' ? SYSTEM_FAVORITES_ID : initState.libTab;
    if (normalizedSaved === 'history' && getStartupPlaylistPolicy('hum').mode === 'last_used') {
      return 'history';
    }
    return resolveStartupPlaylistId(
      'hum',
      loaded.playlists.map((p) => p.id),
      normalizedSaved
    );
  });
  const [showAlbums, setShowAlbums] = useState(initState.showAlbums);
  const [activePreset, setActivePreset] = useState(initState.activePreset);
  const [savingId, setSavingId] = useState<string | null>(null);
  const [playlistPicker, setPlaylistPicker] = useState<{
    row: MediaRow;
    anchor: { x: number; y: number };
  } | null>(null);

  const syncLocalPlaylistsFromStore = useCallback(() => {
    const loaded = loadLocalTabPlaylists('hum');
    setTabPlaylists(loaded.playlists);
    setItemsByKey(loaded.itemsByKey);
    setStartupPolicyState(getStartupPlaylistPolicy('hum'));
  }, []);

  useEffect(() => {
    window.addEventListener(TAB_PLAYLISTS_CHANGED_EVENT, syncLocalPlaylistsFromStore);
    return () => window.removeEventListener(TAB_PLAYLISTS_CHANGED_EVENT, syncLocalPlaylistsFromStore);
  }, [syncLocalPlaylistsFromStore]);

  const setLibTab = useCallback((nextId: string) => {
    setLibTabState(nextId);
    if (nextId === 'history') {
      setLastUsedTabPlaylist('hum', 'history');
    } else {
      setActiveLocalTabPlaylist('hum', nextId);
    }
  }, []);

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
        const snap: Record<string, HumTrack> = {};
        for (const tr of res.liked) {
          snap[tr.video_id] = tr;
        }
        syncFavoritesItemKeys(
          'hum',
          res.liked.map((t) => t.video_id),
          snap
        );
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
        toggleLocalTabPlaylistItem('hum', SYSTEM_FAVORITES_ID, track.video_id, nextLiked, {
          ...track,
          liked: nextLiked,
        });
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
    if (libTab === 'history') return historyTracks;
    if (libTab === SYSTEM_FAVORITES_ID || libTab === 'liked') return likedTracks;
    const pl = tabPlaylists.find((p) => p.id === libTab);
    if (!pl) return likedTracks;
    const knownMap = new Map<string, HumTrack>();
    for (const tr of [...likedTracks, ...historyTracks, ...(homeData?.tracks || []), ...(searchData?.tracks || []), ...(browseData?.tracks || [])]) {
      knownMap.set(tr.video_id, tr);
    }
    const list: HumTrack[] = [];
    for (const key of pl.itemKeys) {
      const stored = itemsByKey[key] as HumTrack | undefined;
      const tr = stored && typeof stored.video_id === 'string' ? stored : knownMap.get(key);
      if (tr) list.push(tr);
    }
    return list;
  }, [
    subView,
    homeData?.tracks,
    searchData?.tracks,
    browseData?.tracks,
    player.queue,
    libTab,
    likedTracks,
    historyTracks,
    tabPlaylists,
    itemsByKey,
  ]);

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

  const resolveTrackFromRow = useCallback(
    (row: MediaRow): HumTrack => {
      const found = trackLookup.get(row.id);
      if (found) return found.track;
      const vid = row.infohash || row.topic_url || row.id;
      const stored = itemsByKey[vid] as HumTrack | undefined;
      if (stored && typeof stored.video_id === 'string') return stored;
      return {
        video_id: vid,
        title: row.title,
        artist: row.artist || 'Неизвестный',
        album: row.album && row.album !== '—' ? row.album : '',
        duration: row.duration && row.duration !== '—' ? row.duration : '',
        duration_sec: 0,
        cover_url: row.poster_url || '',
        source: row.source || 'hum',
        liked: Boolean(row.liked),
      };
    },
    [trackLookup, itemsByKey]
  );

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

  const handleCreatePlaylist = useCallback(
    (name: string) => {
      try {
        const rec = createLocalTabPlaylist('hum', name);
        syncLocalPlaylistsFromStore();
        setLibTab(rec.id);
        setSubView('library');
        onToast(`Плейлист «${rec.name}» создан`);
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      }
    },
    [syncLocalPlaylistsFromStore, setLibTab, onToast]
  );

  const handleRenamePlaylist = useCallback(
    (playlistId: string, name: string) => {
      try {
        renameLocalTabPlaylist('hum', playlistId, name);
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
        deleteLocalTabPlaylist('hum', playlistId);
        if (libTab === playlistId) {
          setLibTab(SYSTEM_FAVORITES_ID);
        }
        syncLocalPlaylistsFromStore();
        onToast('Плейлист удалён');
      } catch (err) {
        onToast(err instanceof Error ? err.message : String(err));
      }
    },
    [libTab, setLibTab, syncLocalPlaylistsFromStore, onToast]
  );

  const handleChangeStartupPolicy = useCallback(
    (policy: StartupPlaylistPolicy) => {
      setStartupPlaylistPolicy(policy, 'hum');
      setStartupPolicyState(policy);
      onToast('Настройка стартового плейлиста Hum сохранена');
    },
    [onToast]
  );

  const handleTogglePlaylistTrack = useCallback(
    async (playlistId: string, row: MediaRow, assigned: boolean) => {
      const track = resolveTrackFromRow(row);
      if (playlistId === SYSTEM_FAVORITES_ID) {
        const isCurrentlyLiked = likedTracks.some((t) => t.video_id === track.video_id);
        if (isCurrentlyLiked !== assigned) {
          await handleToggleLike(track);
        }
        onToast(assigned ? `Добавлено в «★ Избранное»: ${track.title}` : `Убрано из «★ Избранное»: ${track.title}`);
        return;
      }
      toggleLocalTabPlaylistItem('hum', playlistId, track.video_id, assigned, track);
      syncLocalPlaylistsFromStore();
      const plName = tabPlaylists.find((p) => p.id === playlistId)?.name || 'плейлист';
      onToast(assigned ? `Добавлено в «${plName}»: ${track.title}` : `Убрано из «${plName}»: ${track.title}`);
    },
    [resolveTrackFromRow, likedTracks, handleToggleLike, syncLocalPlaylistsFromStore, tabPlaylists, onToast]
  );

  const handleMoveBetweenPlaylists = useCallback(
    async (fromPlaylistId: string, toPlaylistId: string, row: MediaRow) => {
      if (!fromPlaylistId || fromPlaylistId === toPlaylistId || fromPlaylistId === 'history') return;
      const track = resolveTrackFromRow(row);
      if (toPlaylistId === SYSTEM_FAVORITES_ID) {
        const isCurrentlyLiked = likedTracks.some((t) => t.video_id === track.video_id);
        if (!isCurrentlyLiked) {
          await handleToggleLike(track);
        }
        if (fromPlaylistId !== SYSTEM_FAVORITES_ID) {
          toggleLocalTabPlaylistItem('hum', fromPlaylistId, track.video_id, false, track);
        }
      } else {
        moveLocalTabPlaylistItem(
          'hum',
          fromPlaylistId === SYSTEM_FAVORITES_ID ? undefined : fromPlaylistId,
          toPlaylistId,
          track.video_id,
          track
        );
        if (fromPlaylistId === SYSTEM_FAVORITES_ID) {
          const isCurrentlyLiked = likedTracks.some((t) => t.video_id === track.video_id);
          if (isCurrentlyLiked) {
            await handleToggleLike(track);
          }
        }
      }
      syncLocalPlaylistsFromStore();
      const toName = tabPlaylists.find((p) => p.id === toPlaylistId)?.name || 'плейлист';
      onToast(`Перемещено в «${toName}»: ${track.title}`);
    },
    [resolveTrackFromRow, likedTracks, handleToggleLike, syncLocalPlaylistsFromStore, tabPlaylists, onToast]
  );

  const handleCreateAndAddPlaylist = useCallback(
    async (name: string, row: MediaRow) => {
      const track = resolveTrackFromRow(row);
      const rec = createLocalTabPlaylist('hum', name);
      toggleLocalTabPlaylistItem('hum', rec.id, track.video_id, true, track);
      syncLocalPlaylistsFromStore();
      onToast(`Создан «${rec.name}» и добавлен трек: ${track.title}`);
    },
    [resolveTrackFromRow, syncLocalPlaylistsFromStore, onToast]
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
      const tracks: HumTrack[] = [];
      for (const row of targetRows) {
        const t = resolveTrackFromRow(row);
        if (!t.video_id || seen.has(t.video_id)) continue;
        seen.add(t.video_id);
        tracks.push(t);
      }
      if (tracks.length === 0) return;

      const validFrom =
        fromPlaylistId && fromPlaylistId !== 'history' ? fromPlaylistId : undefined;
      const moving = Boolean(!copyOnly && validFrom && validFrom !== toPlaylistId);
      const entries = tracks.map((t) => ({ key: t.video_id, snapshot: t }));
      const likedSet = new Set(likedTracks.map((t) => t.video_id));
      let libraryDirty = false;

      const syncUiLiked = (ids: Set<string>, nextLiked: boolean) => {
        const patch = (items: HumTrack[]) =>
          items.map((t) => (ids.has(t.video_id) ? { ...t, liked: nextLiked } : t));
        setHomeData((d) => (d ? { ...d, tracks: patch(d.tracks) } : d));
        setSearchData((d) => (d ? { ...d, tracks: patch(d.tracks) } : d));
        setBrowseData((d) => (d ? { ...d, tracks: patch(d.tracks) } : d));
      };

      if (toPlaylistId === SYSTEM_FAVORITES_ID) {
        const toggledIds = new Set<string>();
        for (const t of tracks) {
          if (!likedSet.has(t.video_id)) {
            await humBridge.toggleLike(t);
            player.syncTrackLikedFlag(t.video_id, true);
            toggledIds.add(t.video_id);
            libraryDirty = true;
          }
        }
        if (toggledIds.size > 0) syncUiLiked(toggledIds, true);
        toggleLocalTabPlaylistItems(
          'hum',
          SYSTEM_FAVORITES_ID,
          entries.map((e) => ({ key: e.key, snapshot: { ...(e.snapshot as HumTrack), liked: true } })),
          true
        );
        if (moving && validFrom && validFrom !== SYSTEM_FAVORITES_ID) {
          toggleLocalTabPlaylistItems('hum', validFrom, entries, false);
        }
      } else {
        if (moving && validFrom && validFrom !== SYSTEM_FAVORITES_ID) {
          moveLocalTabPlaylistItems('hum', validFrom, toPlaylistId, entries);
        } else {
          toggleLocalTabPlaylistItems('hum', toPlaylistId, entries, true);
        }
        if (moving && validFrom === SYSTEM_FAVORITES_ID) {
          const untoggledIds = new Set<string>();
          for (const t of tracks) {
            if (likedSet.has(t.video_id)) {
              await humBridge.toggleLike(t);
              player.syncTrackLikedFlag(t.video_id, false);
              untoggledIds.add(t.video_id);
              libraryDirty = true;
            }
          }
          if (untoggledIds.size > 0) syncUiLiked(untoggledIds, false);
          toggleLocalTabPlaylistItems('hum', SYSTEM_FAVORITES_ID, entries, false);
        }
      }

      if (libraryDirty) refreshLibrary();
      syncLocalPlaylistsFromStore();
      const toName =
        toNameOverride || tabPlaylists.find((p) => p.id === toPlaylistId)?.name || 'плейлист';
      logUiAction(
        'Hum',
        'ok',
        moving ? 'Массовый перенос между плейлистами' : 'Массовое добавление в плейлист',
        `${tracks.length} шт. → «${toName}»`
      );
      onToast(
        moving
          ? `Перенесено в «${toName}»: ${tracks.length} шт.`
          : `Добавлено в «${toName}»: ${tracks.length} шт.`
      );
    },
    [resolveTrackFromRow, likedTracks, player, refreshLibrary, syncLocalPlaylistsFromStore, tabPlaylists, onToast]
  );

  const handleBulkCreateAndMovePlaylist = useCallback(
    async (name: string, fromPlaylistId: string | undefined, targetRows: MediaRow[]) => {
      const rec = createLocalTabPlaylist('hum', name);
      await handleBulkMoveBetweenPlaylists(fromPlaylistId, rec.id, targetRows, false, rec.name);
    },
    [handleBulkMoveBetweenPlaylists]
  );

  const handleBulkRemoveFromPlaylist = useCallback(
    async (fromPlaylistId: string, targetRows: MediaRow[]) => {
      if (!fromPlaylistId || fromPlaylistId === 'history' || targetRows.length === 0) return;
      const seen = new Set<string>();
      const tracks: HumTrack[] = [];
      for (const row of targetRows) {
        const t = resolveTrackFromRow(row);
        if (!t.video_id || seen.has(t.video_id)) continue;
        seen.add(t.video_id);
        tracks.push(t);
      }
      if (tracks.length === 0) return;
      const entries = tracks.map((t) => ({ key: t.video_id, snapshot: t }));

      if (fromPlaylistId === SYSTEM_FAVORITES_ID) {
        const likedSet = new Set(likedTracks.map((t) => t.video_id));
        const removedIds = new Set<string>();
        for (const t of tracks) {
          if (likedSet.has(t.video_id)) {
            await humBridge.toggleLike(t);
            player.syncTrackLikedFlag(t.video_id, false);
            removedIds.add(t.video_id);
          }
        }
        if (removedIds.size > 0) {
          const patch = (items: HumTrack[]) =>
            items.map((t) => (removedIds.has(t.video_id) ? { ...t, liked: false } : t));
          setHomeData((d) => (d ? { ...d, tracks: patch(d.tracks) } : d));
          setSearchData((d) => (d ? { ...d, tracks: patch(d.tracks) } : d));
          setBrowseData((d) => (d ? { ...d, tracks: patch(d.tracks) } : d));
        }
        toggleLocalTabPlaylistItems('hum', SYSTEM_FAVORITES_ID, entries, false);
        refreshLibrary();
      } else {
        toggleLocalTabPlaylistItems('hum', fromPlaylistId, entries, false);
      }
      syncLocalPlaylistsFromStore();
      const fromName = tabPlaylists.find((p) => p.id === fromPlaylistId)?.name || 'плейлист';
      logUiAction('Hum', 'ok', 'Массово убрано из плейлиста', `${tracks.length} шт. из «${fromName}»`);
      onToast(`Убрано из «${fromName}»: ${tracks.length} шт.`);
    },
    [resolveTrackFromRow, likedTracks, player, refreshLibrary, syncLocalPlaylistsFromStore, tabPlaylists, onToast]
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
        case 'act_add_playlist':
          setPlaylistPicker({
            row,
            anchor: { x: Math.round(window.innerWidth * 0.45), y: 180 },
          });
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
          } else if (subView === 'library') {
            if (libTab === SYSTEM_FAVORITES_ID) {
              void handleToggleLike(track);
            } else if (libTab !== 'history') {
              toggleLocalTabPlaylistItem('hum', libTab, track.video_id, false, track);
              syncLocalPlaylistsFromStore();
              onToast(`Убрано из плейлиста: ${track.title}`);
            }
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
    [
      trackLookup,
      player,
      queueMode,
      activeTracks,
      handleToggleLike,
      handleSaveOffline,
      onToast,
      onFocusLyrics,
      subView,
      libTab,
      syncLocalPlaylistsFromStore,
    ]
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
    if (libTab === 'history') {
      return 'История прослушиваний Hum пока пуста.';
    }
    if (libTab === SYSTEM_FAVORITES_ID || libTab === 'liked') {
      return 'Отмечайте треки сердцем/звездой — они сразу попадут в «★ Избранное» (SQLite).';
    }
    return 'В этом плейлисте Hum пока пусто. Нажмите «+ в плейлист» у любого трека.';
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
    tabPlaylists,
    startupPolicy,
    playlistPicker,
    setPlaylistPicker,
    playlistRecordsForPicker,
    playlistLinksForPicker,
    playlistMemberHashes,
    handleCreatePlaylist,
    handleRenamePlaylist,
    handleDeletePlaylist,
    handleChangeStartupPolicy,
    handleTogglePlaylistTrack,
    handleMoveBetweenPlaylists,
    handleCreateAndAddPlaylist,
    handleBulkMoveBetweenPlaylists,
    handleBulkCreateAndMovePlaylist,
    handleBulkRemoveFromPlaylist,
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

