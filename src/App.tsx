import React, { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { tauriBridge } from './api/tauriBridge';
import { tvTransport } from './api/tvTransport';
import { installGlobalActivityCapture, logUiAction } from './utils/activityLogger';
import { recordUiBootPhase, setUiContextProvider } from './utils/uiTraceContext';
import {
  readLastAudioOwner,
  writeLastAudioOwner,
  type AudioOwnerId,
} from './utils/audioSessionStore';
import { initPortableUiState } from './utils/portableUiState';
import {
  clearMetaCheckedKeys,
  getMetaMissRetryTtlMs,
  isMetaCheckedRecently,
  markMetaCheckedResult,
  META_DESC_ONLY_TTL_MS,
} from './utils/metaCheckedStore';
import {
  readLastActiveTab,
  readTabState,
  writeLastActiveTab,
  writeTabState,
} from './utils/tabStateStore';
import {
  ConfirmDeleteModal,
  type PendingDeleteRequest,
} from './components/table/ConfirmDeleteModal';
import {
  SYSTEM_FAVORITES_ID,
  SYSTEM_MUSIC_FAVORITES_ID,
  SYSTEM_FAVORITES_NAME,
  loadLocalTabPlaylists,
  createLocalTabPlaylist,
  renameLocalTabPlaylist,
  deleteLocalTabPlaylist,
  setActiveLocalTabPlaylist,
  toggleLocalTabPlaylistItem,
  moveLocalTabPlaylistItem,
  getStartupPlaylistPolicy,
  setStartupPlaylistPolicy,
  getLastUsedTabPlaylist,
  setLastUsedTabPlaylist,
  resolveStartupPlaylistId,
  TAB_PLAYLISTS_CHANGED_EVENT,
  type StartupPlaylistPolicy,
  type StartupPlaylistPolicyMode,
} from './utils/tabPlaylistsStore';

const RESTORABLE_TABS: readonly TabId[] = [
  'search_and_top', 'search', 'top', 'releases', 'offline_downloads',
  'offline_downloads_search', 'history', 'favorites', 'trash', 'all_playlists',
  'music', 'my_music', 'my_tracks', 'queue', 'music_playlists', 'my_wave',
  'hum', 'my_wave_sub', 'my_wave_all_playlists', 'libreget', 'community', 'settings',
];
const RESTORABLE_SETTINGS_TABS: readonly SettingsTabId[] = [
  'appearance', 'layout', 'tables_panels', 'system', 'animations', 'matrix', 'search_cfg',
  'metadata', 'downloads', 'vpn', 'webdav', 'storage', 'music', 'p2p',
  'notifications', 'diagnostics', 'about',
];
function metaNormTitleKey(title: string): string {
  const cleaned = title
    .toLowerCase()
    .replace(/\[[^\]]*\]/g, ' ')
    .replace(/\([^)]*\)/g, ' ')
    .replace(/\b(2160p|1080p|720p|4k|uhd|hdr\d*|sdr|dolby|vision|web-?dl\w*|webrip\w*|bdrip|hdtv\w*|avc|hevc|x26[45]|dovi|sub|rus|eng|dub|s\d+e?\d*)\b/gi, ' ')
    .replace(/[^a-zа-яё0-9]+/gi, ' ')
    .trim();
  return cleaned.split(' ').slice(0, 5).join(' ');
}
const isRawMetaDesc = isRawOrPlaceholderDesc;
function metaAttemptKey(r: Pick<MediaRow, 'title' | 'year' | 'topic_url' | 'poster_url' | 'description'>): string {
  const norm = metaNormTitleKey(r.title);
  if (norm.length < 2) return `${r.title.toLowerCase()}|${r.year > 1900 ? r.year : 0}|${r.topic_url || ''}`;
  const yPart = r.year > 1900 ? `|y:${r.year}` : '';
  return r.topic_url && (!r.poster_url || isRawMetaDesc(r.description)) ? `t:${norm}${yPart}|topic` : `t:${norm}${yPart}`;
}
function isSameTitleAndYear(
  a: Pick<MediaRow, 'title' | 'year'>,
  b: Pick<MediaRow, 'title' | 'year'>
): boolean {
  if (a.title.toLowerCase() !== b.title.toLowerCase()) return false;
  if (a.year > 1900 && b.year > 1900 && Math.abs(a.year - b.year) > 1) return false;
  return true;
}
function buildSearchMetaTitleKey(title: string, year?: number): string {
  const norm = metaNormTitleKey(title);
  if (!norm || norm.length < 2) return '';
  const y = year && year > 1900 ? year : 0;
  return `${norm}|${y}`;
}
function sortColToReleaseMode(colId?: string): string {
  if (!colId) return 'new';
  if (colId === 'title' || colId === 'name') return 'name';
  if (
    colId === 'added_at' ||
    colId === 'date' ||
    colId === 'new' ||
    colId === 'published_at' ||
    colId === 'updated_at'
  ) {
    return 'new';
  }
  if (colId === 'seeds' || colId === 'size' || colId === 'kp') return colId;
  return 'new';
}
type LampaSortMode = 'new' | 'name' | 'seeds' | 'size' | 'kp' | 'manual';
function mapTableColToLampaSort(
  colId: string | undefined,
  desc: boolean,
  isManual: boolean
): { mode: LampaSortMode; desc: boolean; fallback: boolean } {
  if (isManual || colId === 'position') {
    return { mode: 'manual', desc: false, fallback: false };
  }
  if (colId === 'title' || colId === 'name') {
    return { mode: 'name', desc, fallback: false };
  }
  if (colId === 'seeds') {
    return { mode: 'seeds', desc, fallback: false };
  }
  if (colId === 'size') {
    return { mode: 'size', desc, fallback: false };
  }
  if (colId === 'kp') {
    return { mode: 'kp', desc, fallback: false };
  }
  if (
    colId === 'added_at' ||
    colId === 'date' ||
    colId === 'new' ||
    colId === 'published_at' ||
    colId === 'updated_at'
  ) {
    return { mode: 'new', desc, fallback: false };
  }
  return { mode: 'new', desc: true, fallback: true };
}
import { ActivityTracePopover } from './components/ActivityTracePopover';
import { ArgusIcon } from './components/ArgusIcon';
import { BottomStatusBar, type LampaSortStatusBadge } from './components/BottomStatusBar';
import { HeaderStatusBar } from './components/HeaderStatusBar';
import type { ActivePlaylistControl } from './components/workspace/ActivePlaylistWidget';
import type { ActiveTopFeedControl } from './components/workspace/ActiveTopFeedWidget';
import { EdgeRestoreHandle } from './components/workspace/EdgeRestoreHandle';
import { LeftSidebar } from './components/LeftSidebar';
import { PanelSplitter } from './components/PanelSplitter';
import { RightInspector } from './components/RightInspector';
import { UiSurface } from './components/primitives/UiSurface';
import { UiStatusWidget } from './components/primitives/UiStatusWidget';
import { SettingsRightNav } from './components/settings/SettingsRightNav';
import type { TablesPanelsFocusRequest, TablesPanelsFocusSub } from './components/settings/TablesPanelsSettingsPanel';
import { SplashScreen } from './components/SplashScreen';
import { TelemetryStripBar } from './components/TelemetryStripBar';
import { UnifiedHeader } from './components/UnifiedHeader';
import { PlaylistPickerPopover } from './components/table/PlaylistPickerPopover';
import { TvQuickPopover } from './components/table/TvQuickPopover';
import { UnifiedTableV2 } from './components/table/UnifiedTableV2';

const SettingsView = lazy(() =>
  import('./components/SettingsView').then((m) => ({ default: m.SettingsView }))
);
const CommunityView = lazy(() =>
  import('./components/CommunityView').then((m) => ({ default: m.CommunityView }))
);
const HumView = lazy(() =>
  import('./components/workspace/HumView').then((m) => ({ default: m.HumView }))
);
const LibreGetView = lazy(() =>
  import('./components/workspace/LibreGetView').then((m) => ({ default: m.LibreGetView }))
);
const TableV2Modal = lazy(() =>
  import('./components/table/TableV2Modal').then((m) => ({ default: m.TableV2Modal }))
);
const AddTorrentModal = lazy(() =>
  import('./components/modals/AddTorrentModal').then((m) => ({ default: m.AddTorrentModal }))
);
import { DlnaRemoteBar } from './components/workspace/DlnaRemoteBar';
import { DownloadsControlBar, type DlFilterKey } from './components/workspace/DownloadsControlBar';
import { HumLyricsPanel } from './components/workspace/HumLyricsPanel';
import { HumPlayerBar } from './components/workspace/HumPlayerBar';
import { LibreGetPlayerBar } from './components/workspace/LibreGetPlayerBar';
import { LibreGetRightPanel, type LibreGetRightTab } from './components/workspace/LibreGetRightPanel';
import {
  DOWNLOADS_TOP_ITEMS,
  LAST_TOP_KEYS,
  LIBREGET_AUDIO_PRESETS,
  LIBREGET_VIDEO_PRESETS,
  MOVIES_TOP_ITEMS,
  readLastTopId,
  saveLastTopId,
  type DownloadsTopFeedId,
  type MoviesTopFeedId,
} from './data/topFeedsCatalog';
import { MusicDeckBar } from './components/workspace/MusicDeckBar';
import { MusicWaveFilterBar } from './components/workspace/MusicWaveFilterBar';
import { ReleasesControlBar, type ReleaseFilterKey } from './components/workspace/ReleasesControlBar';
import { notifyModuleVpnRoutesChanged } from './components/workspace/ModuleVpnToggle';
import { isNonMediaTorrentRow, isRawOrPlaceholderDesc } from './utils/mediaText';
import { metadataBridge } from './api/metadataBridge';
import { DEFAULT_METADATA_SETTINGS, type MetadataSettingsConfig } from './types/metadata';
import { modulesBridge } from './api/modulesBridge';
import { modulesExtBridge } from './api/modulesExtBridge';
import {
  buildCanonicalMediaKey,
  getCachedDlnaTv,
  getDlnaRemoteEnabled,
  getEffectiveDlnaCompat,
  getPreferredDlnaTv,
  parityBridge,
  rememberDlnaWorkingMode,
  type DlnaRemoteSession,
  type LampaTvPrefs,
  type ModuleVpnKey,
  type ModuleVpnMode,
  type TvStreamMode,
} from './api/parityBridge';
import { libregetBridge } from './api/libregetBridge';
import { humBridge } from './api/humBridge';
import {
  DEFAULT_DOWNLOAD_SETTINGS,
  DEFAULT_PLAYER_SETTINGS,
  DEFAULT_SEARCH_SETTINGS,
  type DownloadBackendKind,
  type DownloadSettingsConfig,
  type PlayerSettingsConfig,
  type SearchSettingsConfig,
} from './types/modules234';
import { classifySmartInput, type SmartInputMatch } from './utils/smartInputRouter';
import { pickBestRelease } from './utils/releaseAutoPicker';
import { BuiltinHlsPlayerModal, type BuiltinHlsPlayerRequest } from './components/player/BuiltinHlsPlayerModal';
import { PlaybackLaunchStatusBar, type PlaybackLaunchStatus } from './components/player/PlaybackLaunchStatusBar';
import { PlayerFallbackAskModal } from './components/player/PlayerFallbackAskModal';
import { SmartInputActionBar } from './components/workspace/SmartInputActionBar';
import { TopPlayPickBar, type TopPlayPickPrompt } from './components/workspace/TopPlayPickBar';
import { useMusicDeck } from './hooks/useMusicDeck';
import { formatHumTime, useHumPlayer } from './hooks/useHumPlayer';
import { useHumWorkspace } from './hooks/useHumWorkspace';
import { useLibreGetAudioPlayer } from './hooks/useLibreGetAudioPlayer';
import { useLibreGetWorkspace } from './hooks/useLibreGetWorkspace';
import { useSettingsSearch } from './hooks/useSettingsSearch';
import { buildInstantMediaRowsFromSqlite } from './utils/sqliteMediaRows';
import {
  applySidebarPowerExpanded,
  applyWorkspacePresetToState,
  isTabVisibleInNavOrder,
} from './utils/workspacePresets';
import { saveNavTreeMode } from './data/navTreeMeta';
import { addSearchHistory } from './utils/searchHistoryStore';
import { buildHumMiniAudio, buildLibreGetMiniAudio } from './utils/audioMiniProps';
import {
  getEpisodeItems,
  isLikelySeriesRow,
  parseSavedEpisodeRawIdx,
} from './utils/mediaEpisodes';
import {
  ARGUS_THEMES,
  DEFAULT_DESIGN,
  DEFAULT_LAYOUT,
  DEFAULT_SETTINGS,
  DEFAULT_WORKSPACE_PRESETS,
  NAV_GROUP_OF,
  isMusicTab,
  resolveOrderedNavItems,
} from './data/argusCatalog';
import { buildHeaderPreset, normalizeHeaderConfig } from './data/headerRegistry';
import {
  loadTopStatusConfig,
  saveTopStatusConfig,
  type TopStatusConfig,
} from './data/topStatusRegistry';
import {
  createDefaultPerTabStore,
  defaultTableV2ForTab,
  normalizePerTabTableStore,
} from './data/tablePresets';
import type {
  ActivityEvent,
  AppNotificationItem,
  AppSettingsSplit,
  CenterSlotKey,
  DesignConfig,
  DeviceProfileId,
  LayoutConfig,
  LeftBlockKey,
  LiveTelemetry,
  MediaRow,
  NotificationLevel,
  RuntimeInfo,
  SearchMusicSourceFilter,
  SearchPresetId,
  SearchQueryOptions,
  ServiceItem,
  SettingsTabId,
  TabId,
  TelemetryBarPosition,
  WorkspacePreset,
  ZoneId,
} from './types/argus';
import {
  DEFAULT_SEARCH_QUERY_OPTIONS,
  isSearchQueryOptionsDefault,
  resolveEffectiveSearchOptions,
} from './types/argus';
import type {
  HeaderConfig,
  PerTabTableStore,
  TableUndoAction,
  TableV2Config,
} from './types/tableV2';
import type { PlaylistsStatePayload, ProfileSnapshotMeta } from './types/stage3';
import { getSessionStartMs, hasActiveRunningTask } from './utils/activityFormat';
import { applyDesignToDocument } from './utils/applyDesignVars';
import { appendNotificationItem, loadNotificationPrefs } from './utils/notificationStore';
import {
  buildPlaylistMetaRecord,
  buildUnifiedReleasesPool,
  loadPlaylistMetaCache,
  mergePlaylistRowsWithMissing,
  mergeSqliteMetaRecord,
  updatePlaylistMetaCache,
  type CachedPlaylistMeta,
} from './utils/releaseHelpers';
import { generateStressRows, sortMediaRows } from './utils/tableCellValue';

const INITIAL_TELEMETRY: LiveTelemetry = {
  online: false,
  server_url: 'http://127.0.0.1:8090',
  dl_bps: 0,
  ul_bps: 0,
  cache_bytes: 0,
  ping_ms: 0,
  cpu_pct: 0,
  ram_mb: 0,
  awg_mode: 'auto',
  tor_on: false,
  webdav_rev: 0,
  active_torrents: 0,
  offline_count: 0,
  free_disk_gb: 0,
};

export default function App() {
  const [design, setDesign] = useState<DesignConfig>(DEFAULT_DESIGN);
  const [layout, setLayout] = useState<LayoutConfig>(DEFAULT_LAYOUT);
  const [settings, setSettings] = useState<AppSettingsSplit>(DEFAULT_SETTINGS);
  const [tableStore, setTableStore] = useState<PerTabTableStore>(() => createDefaultPerTabStore());
  const [headerConfig, setHeaderConfig] = useState<HeaderConfig>(() => buildHeaderPreset('compact'));
  const [topStatusConfig, setTopStatusConfig] = useState<TopStatusConfig>(() => loadTopStatusConfig());
  const [tablesPanelsFocus, setTablesPanelsFocus] = useState<TablesPanelsFocusRequest | null>(null);
  const [settingsFocusZone, setSettingsFocusZone] = useState<ZoneId | null>(null);
  const waveFilterInitRef = useRef(false);
  const [isTauri, setIsTauri] = useState(() => tauriBridge.isTauri());
  const [showSplash, setShowSplash] = useState(() => !tauriBridge.isTauri());
  const [splashReplay, setSplashReplay] = useState(false);
  const [bootProgress, setBootProgress] = useState(0);

  const initialSearchState = useMemo(
    () =>
      readTabState<{
        searchFeedMode: 'top24' | 'query';
        searchQuery: string;
        searchTabQuery: string;
        searchType: string;
        searchTracker: string;
        searchSort: string;
        searchPeriod: string;
        searchGenre: string;
        topSource: 'chart' | 'trackers';
        topPeriod: string;
        onlyMine: boolean;
        searchRows: MediaRow[];
      }>('search_state', {
        searchFeedMode: 'top24',
        searchQuery: '',
        searchTabQuery: '',
        searchType: 'all',
        searchTracker: 'all',
        searchSort: 'seeds',
        searchPeriod: 'all',
        searchGenre: 'all',
        topSource: 'chart',
        topPeriod: 'week',
        onlyMine: false,
        searchRows: [],
      }),
    []
  );
  const [activeTab, setActiveTab] = useState<TabId>(() => {
    const restored = readLastActiveTab(RESTORABLE_TABS, 'releases') as TabId;
    return restored === 'search_and_top' ||
      restored === 'search' ||
      restored === 'top' ||
      restored === 'favorites'
      ? 'releases'
      : restored;
  });
  const activeTabRef = useRef<TabId>(activeTab);
  activeTabRef.current = activeTab;
  const [lastWorkspaceTab, setLastWorkspaceTab] = useState<TabId>(() =>
    activeTab !== 'settings' && activeTab !== 'constructor' ? activeTab : 'releases'
  );
  useEffect(() => {
    if (activeTab !== 'settings' && activeTab !== 'constructor') {
      setLastWorkspaceTab(activeTab);
    }
  }, [activeTab]);
  const [settingsSubTab, setSettingsSubTab] = useState<SettingsTabId>(() => {
    const saved = readTabState<{ settingsSubTab?: string }>('app_shell', {}).settingsSubTab;
    return saved && (RESTORABLE_SETTINGS_TABS as readonly string[]).includes(saved)
      ? (saved as SettingsTabId)
      : 'appearance';
  });
  const [highlightTraceId, setHighlightTraceId] = useState<string | undefined>(undefined);

  const [mediaRows, setMediaRows] = useState<MediaRow[]>([]);
  const mediaRowsRef = useRef(mediaRows);
  mediaRowsRef.current = mediaRows;
  const [searchRows, setSearchRows] = useState<MediaRow[]>(() =>
    Array.isArray(initialSearchState.searchRows) ? initialSearchState.searchRows : []
  );
  const [historyRows, setHistoryRows] = useState<MediaRow[]>([]);
  const [trashRows, setTrashRows] = useState<MediaRow[]>([]);
  const [searchBusy, setSearchBusy] = useState(false);
  const top24InFlightRef = useRef(false);
  const top24AttemptedRef = useRef(false);
  const mpvPollTimerRef = useRef<number | null>(null);
  const [searchFeedMode, setSearchFeedMode] = useState<'top24' | 'query'>(
    initialSearchState.searchFeedMode === 'query' ? 'query' : 'top24'
  );
  const [searchQueryOptions, setSearchQueryOptions] = useState<SearchQueryOptions>(DEFAULT_SEARCH_QUERY_OPTIONS);
  const [searchPreset, setSearchPreset] = useState<SearchPresetId>(() => {
    try {
      const raw = window.localStorage.getItem('asrx_search_preset_v1');
      return raw === 'all_torrents' || raw === 'music' ? raw : 'movies';
    } catch {
      return 'movies';
    }
  });
  const [searchMusicSourceFilter, setSearchMusicSourceFilter] = useState<SearchMusicSourceFilter>('all');
  const [lanBridgeRunning, setLanBridgeRunning] = useState(false);
  const [showSearchInspector, setShowSearchInspector] = useState(true);
  const [dlnaRemoteEnabled, setDlnaRemoteEnabledState] = useState<boolean>(() => getDlnaRemoteEnabled());
  const [dlnaSession, setDlnaSession] = useState<DlnaRemoteSession | null>(null);
  const [loadingFilesId, setLoadingFilesId] = useState<string | null>(null);
  const [loadingFilesStatus, setLoadingFilesStatus] = useState<string>('');
  const loadFilesTokenRef = useRef<number>(0);
  const dlnaCastInFlightRef = useRef<boolean>(false);
  const lastSearchSigRef = useRef<{ key: string; at: number; busy: boolean }>({ key: '', at: 0, busy: false });
  const [pendingDelete, setPendingDelete] = useState<PendingDeleteRequest | null>(null);
  const [activeVideoPlayback, setActiveVideoPlayback] = useState<{
    infohash: string;
    source: 'mpv' | 'vlc' | 'dlna';
    paused: boolean;
    controlUrl?: string;
  } | null>(null);
  useEffect(() => {
    const onRemoteChange = (e: Event) => {
      const enabled = Boolean((e as CustomEvent<boolean>).detail);
      setDlnaRemoteEnabledState(enabled);
      if (!enabled) {
        setDlnaSession(null);
        setActiveVideoPlayback((prev) => (prev?.source === 'dlna' ? null : prev));
      }
    };
    window.addEventListener('asrx:dlna-remote-changed', onRemoteChange);
    return () => window.removeEventListener('asrx:dlna-remote-changed', onRemoteChange);
  }, []);
  const unmountedRef = useRef(false);
  const posterAttemptedRef = useRef<Set<string>>(new Set());
  const filesAutoLoadTriedRef = useRef<Set<string>>(new Set());
  const forceMetaKeysRef = useRef<Set<string>>(new Set());
  const clickMetaAttemptedRef = useRef<Set<string>>(new Set());
  const lastAlwaysRefreshKeyRef = useRef<string>('');
  const sqliteMetaCacheRef = useRef<Record<string, {
    infohash: string; title: string; year: number; type: string; studio: string;
    tracker: string; quality: string; hdr: string; size_gb: number; files: string[];
    poster_url?: string | null; kp?: number | null; imdb?: number | null;
    description?: string | null; topic_url?: string | null; kp_id?: number | null;
    imdb_id?: string | null; source: string;
  }>>({});
  const searchMetaCacheRef = useRef<Record<string, {
    infohash: string; title: string; year: number; type: string; studio: string;
    tracker: string; quality: string; hdr: string; size_gb: number; files: string[];
    poster_url?: string | null; kp?: number | null; imdb?: number | null;
    description?: string | null; topic_url?: string | null; kp_id?: number | null;
    imdb_id?: string | null; source: string;
  }>>({});
  const searchMetaTitleMapRef = useRef<Map<string, {
    infohash: string; title: string; year: number; type: string; studio: string;
    tracker: string; quality: string; hdr: string; size_gb: number; files: string[];
    poster_url?: string | null; kp?: number | null; imdb?: number | null;
    description?: string | null; topic_url?: string | null; kp_id?: number | null;
    imdb_id?: string | null; source: string;
  }>>(new Map());
  const playlistMetaSavedSigRef = useRef<Map<string, string>>(new Map());
  const [sqliteMetaVersion, setSqliteMetaVersion] = useState(0);
  const posterInFlightRef = useRef<Set<string>>(new Set());
  const visibleRowsRef = useRef<MediaRow[]>([]);
  const [posterBackfillTick, setPosterBackfillTick] = useState(0);
  const [metaCfg, setMetaCfg] = useState<MetadataSettingsConfig>(DEFAULT_METADATA_SETTINGS);
  const metaCfgRef = useRef<MetadataSettingsConfig>(metaCfg);
  metaCfgRef.current = metaCfg;
  const [musicRows, setMusicRows] = useState<MediaRow[]>([]);
  const musicRowsRef = useRef<MediaRow[]>(musicRows);
  musicRowsRef.current = musicRows;
  const [waveBusy, setWaveBusy] = useState(false);
  const waveAppendBusyRef = useRef(false);
  const musicAutoTriedRef = useRef(false);
  const [musicPlaylistLinks, setMusicPlaylistLinks] = useState<Record<string, string[]>>({});
  const [selectedMusicPlaylistId, setSelectedMusicPlaylistId] = useState<string>('');
  const [musicPlaylistTracks, setMusicPlaylistTracks] = useState<MediaRow[]>([]);
  const [newMusicPlaylistName, setNewMusicPlaylistName] = useState('');
  const [services, setServices] = useState<ServiceItem[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [checkedIds, setCheckedIds] = useState<Set<string>>(() => new Set());
  const [lampaTvPrefs, setLampaTvPrefs] = useState<LampaTvPrefs>({
    lampa_playlist_id: SYSTEM_FAVORITES_ID,
    seeds_refresh_minutes: 60,
    lampa_sort_col: '',
    lampa_sort_desc: true,
    playlist_sort_dirs: {},
  });
  const [playlistPicker, setPlaylistPicker] = useState<{
    row: MediaRow;
    anchor: { x: number; y: number };
  } | null>(null);
  const [tvPicker, setTvPicker] = useState<{
    row: MediaRow;
    anchor: { x: number; y: number };
  } | null>(null);
  const [seedsBusy, setSeedsBusy] = useState(false);
  const seedsAttemptedRef = useRef<Set<string>>(new Set());
  const seedsInflightRef = useRef<Set<string>>(new Set());
  const seedsLastRef = useRef<Map<string, number>>(new Map());
  const [tabFilterQueries, setTabFilterQueries] = useState<Record<string, string>>({});
  const [tabSearchQueries, setTabSearchQueries] = useState<Record<string, string>>({});
  const [inlineTabFeed, setInlineTabFeed] = useState<{
    releases?: { mode: 'query' | MoviesTopFeedId; query?: string; rows: MediaRow[] };
    offline_downloads?: { mode: 'query' | DownloadsTopFeedId; query?: string; rows: MediaRow[] };
    music?: { mode: 'query'; query: string; rows: MediaRow[] };
  }>({});
  const inlineTabFeedRef = useRef(inlineTabFeed);
  inlineTabFeedRef.current = inlineTabFeed;
  const isFreshAddSource = useCallback(() => {
    const tab = activeTabRef.current;
    if (tab === 'search_and_top' || tab === 'search' || tab === 'top' || tab === 'history') return true;
    const feed = inlineTabFeedRef.current;
    if (tab === 'releases' && Boolean(feed.releases)) return true;
    if (tab === 'offline_downloads' && Boolean(feed.offline_downloads)) return true;
    if (isMusicTab(tab) && Boolean(feed.music)) return true;
    return false;
  }, []);
  const [moviesTopBusy, setMoviesTopBusy] = useState(false);
  const [downloadsTopBusy, setDownloadsTopBusy] = useState(false);
  const [lastMoviesTopId, setLastMoviesTopId] = useState<MoviesTopFeedId>(() =>
    readLastTopId(
      LAST_TOP_KEYS.movies,
      MOVIES_TOP_ITEMS.map((it) => it.id),
      '24h'
    )
  );
  const [lastDownloadsTopId, setLastDownloadsTopId] = useState<DownloadsTopFeedId>(() =>
    readLastTopId(
      LAST_TOP_KEYS.downloads,
      DOWNLOADS_TOP_ITEMS.map((it) => it.id),
      'rt_music'
    )
  );
  const [lastLibreVideoTopId, setLastLibreVideoTopId] = useState<string>(() =>
    readLastTopId(
      LAST_TOP_KEYS.libregetVideo,
      LIBREGET_VIDEO_PRESETS.filter((p) => Boolean(p.query)).map((p) => p.id),
      'v_clips4k'
    )
  );
  const [lastLibreAudioTopId, setLastLibreAudioTopId] = useState<string>(() =>
    readLastTopId(
      LAST_TOP_KEYS.libregetAudio,
      LIBREGET_AUDIO_PRESETS.filter((p) => Boolean(p.query)).map((p) => p.id),
      'a_ru_top'
    )
  );
  const searchQuery = tabFilterQueries[activeTab] || '';
  const activeSearchQuery = tabSearchQueries[activeTab] || '';
  const setSearchQuery = useCallback((val: string) => {
    const tab = activeTabRef.current;
    setTabFilterQueries((prev) => {
      if ((prev[tab] || '') === val) return prev;
      if (!val) {
        const next = { ...prev };
        delete next[tab];
        return next;
      }
      return { ...prev, [tab]: val };
    });
  }, []);
  const setActiveSearchQuery = useCallback((val: string) => {
    const tab = activeTabRef.current;
    setTabSearchQueries((prev) => {
      if ((prev[tab] || '') === val) return prev;
      if (!val) {
        const next = { ...prev };
        delete next[tab];
        return next;
      }
      return { ...prev, [tab]: val };
    });
  }, []);
  const [searchTabQuery, setSearchTabQuery] = useState(initialSearchState.searchTabQuery || '');
  const [qualityFilter, setQualityFilter] = useState('Все');
  const [events, setEvents] = useState<ActivityEvent[]>([]);
  const hasRunningTask = useMemo(() => hasActiveRunningTask(events), [events]);
  const [telemetry, setTelemetry] = useState<LiveTelemetry>(INITIAL_TELEMETRY);
  const [snapshotsMeta, setSnapshotsMeta] = useState<ProfileSnapshotMeta[]>([]);

  const [simWidth, setSimWidth] = useState<'100%' | '1280px' | '960px' | '720px' | '480px'>('100%');
  const [leftCollapsed, setLeftCollapsed] = useState(false);
  const [editMode, setEditMode] = useState(false);
  const [tableModalOpen, setTableModalOpen] = useState(false);
  const [tableModalInitialTab, setTableModalInitialTab] = useState<'columns' | 'view'>('columns');
  const [addTorrentOpen, setAddTorrentOpen] = useState(false);
  const [playlistsState, setPlaylistsState] = useState<PlaylistsStatePayload>({
    playlists: [],
    links: {},
    music_playlists: [],
  });
  const [dbStatus, setDbStatus] = useState<{ inMemory: boolean; error: string | null; path: string }>({
    inMemory: false,
    error: null,
    path: '',
  });
  const [rqbitRows, setRqbitRows] = useState<MediaRow[]>([]);
  const [searchUxCfg, setSearchUxCfg] = useState<SearchSettingsConfig>(DEFAULT_SEARCH_SETTINGS);
  const [playerUxCfg, setPlayerUxCfg] = useState<PlayerSettingsConfig>(DEFAULT_PLAYER_SETTINGS);
  const [smartInputPrompt, setSmartInputPrompt] = useState<SmartInputMatch | null>(null);
  const [smartInputBusy, setSmartInputBusy] = useState(false);
  const [topPlayPrompt, setTopPlayPrompt] = useState<TopPlayPickPrompt | null>(null);
  const [builtinHlsRequest, setBuiltinHlsRequest] = useState<BuiltinHlsPlayerRequest | null>(null);
  const [fallbackAskState, setFallbackAskState] = useState<{ request: BuiltinHlsPlayerRequest; errorText: string } | null>(null);
  const [launchStatus, setLaunchStatus] = useState<PlaybackLaunchStatus | null>(null);
  const launchStatusTimerRef = useRef<number | null>(null);
  const launchGenRef = useRef<number>(0);
  const showLaunchStatus = useCallback(
    (next: PlaybackLaunchStatus | null, autoHideMs?: number) => {
      if (launchStatusTimerRef.current !== null) {
        window.clearTimeout(launchStatusTimerRef.current);
        launchStatusTimerRef.current = null;
      }
      if (next !== null && !playerUxCfg.startup_status_hints) {
        setLaunchStatus(null);
        return;
      }
      setLaunchStatus(next);
      if (next !== null && autoHideMs && autoHideMs > 0) {
        launchStatusTimerRef.current = window.setTimeout(() => {
          launchStatusTimerRef.current = null;
          setLaunchStatus(null);
        }, autoHideMs);
      }
    },
    [playerUxCfg.startup_status_hints]
  );
  useEffect(() => {
    let alive = true;
    void modulesBridge.loadPlayer().then((pc) => {
      if (alive) setPlayerUxCfg(pc);
    });
    const onPlayerCfg = (e: Event) => {
      const detail = (e as CustomEvent<{ cfg?: PlayerSettingsConfig }>).detail;
      if (detail?.cfg) {
        setPlayerUxCfg({ ...DEFAULT_PLAYER_SETTINGS, ...detail.cfg });
      }
    };
    window.addEventListener('asrx:player-settings-changed', onPlayerCfg);
    return () => {
      alive = false;
      window.removeEventListener('asrx:player-settings-changed', onPlayerCfg);
      if (launchStatusTimerRef.current !== null) {
        window.clearTimeout(launchStatusTimerRef.current);
        launchStatusTimerRef.current = null;
      }
    };
  }, []);
  const [tracePopOpen, setTracePopOpen] = useState(false);
  const [overlayInspOpen, setOverlayInspOpen] = useState(false);
  const [leftClosePreview, setLeftClosePreview] = useState(false);
  const [rightClosePreview, setRightClosePreview] = useState(false);
  const [skeletonMode, setSkeletonMode] = useState(false);
  const [stressMode, setStressMode] = useState(false);
  const [undoAction, setUndoAction] = useState<TableUndoAction | null>(null);
  const [toasts, setToasts] = useState<{
    id: number;
    msg: string;
    level: NotificationLevel;
    module: string;
    title: string;
    openNotifications?: boolean;
    openVpn?: boolean;
    snoozeKey?: string;
    switchAction?: { label: string; onClick: () => void };
  }[]>([]);
  const [dlFilter, setDlFilter] = useState<DlFilterKey>('all');
  const [releaseFilter, setReleaseFilter] = useState<ReleaseFilterKey>('all');
  const [releasePlaylist, setReleasePlaylist] = useState<string>(() => {
    try {
      const saved = window.localStorage.getItem('asrx_release_playlist_v1');
      if (saved) return saved;
    } catch {
      // ignore storage errors
    }
    return SYSTEM_FAVORITES_NAME;
  });
  const [dlPlaylistsState, setDlPlaylistsState] = useState(() =>
    loadLocalTabPlaylists('offline_downloads')
  );
  const [dlPlaylistId, setDlPlaylistId] = useState<string>(
    () => loadLocalTabPlaylists('offline_downloads').activeId
  );
  const [dlStartupPolicy, setDlStartupPolicy] = useState<StartupPlaylistPolicy>(() =>
    getStartupPlaylistPolicy('offline_downloads')
  );
  const [musicStartupPolicy, setMusicStartupPolicy] = useState<StartupPlaylistPolicy>(() =>
    getStartupPlaylistPolicy('music_playlists')
  );
  useEffect(() => {
    const syncLocal = () => {
      setDlPlaylistsState(loadLocalTabPlaylists('offline_downloads'));
      setDlStartupPolicy(getStartupPlaylistPolicy('offline_downloads'));
      setMusicStartupPolicy(getStartupPlaylistPolicy('music_playlists'));
    };
    window.addEventListener(TAB_PLAYLISTS_CHANGED_EVENT, syncLocal);
    return () => window.removeEventListener(TAB_PLAYLISTS_CHANGED_EVENT, syncLocal);
  }, []);
  const [restoreProgress, setRestoreProgress] = useState<{ active: boolean; done: number; total: number }>({
    active: false,
    done: 0,
    total: 0,
  });
  const restoreRunningRef = useRef<boolean>(false);
  const restoreAttemptedRef = useRef<Set<string>>(new Set());
  const [playlistMetaCache, setPlaylistMetaCache] = useState<Record<string, CachedPlaylistMeta>>(
    () => loadPlaylistMetaCache()
  );
  const [releaseSort, setReleaseSort] = useState<string>('new');
  const [releasesFeedSort, setReleasesFeedSort] = useState<string>(() => {
    try {
      return localStorage.getItem('asrx.releases_feed_sort') || 'seeds';
    } catch {
      return 'seeds';
    }
  });
  const [searchType, setSearchType] = useState<string>(initialSearchState.searchType || 'all');
  const [searchTracker, setSearchTracker] = useState<string>(initialSearchState.searchTracker || 'all');
  const [searchSort, setSearchSort] = useState<string>(initialSearchState.searchSort || 'seeds');
  const [searchPeriod, setSearchPeriod] = useState<string>(initialSearchState.searchPeriod || 'all');
  const [searchGenre, setSearchGenre] = useState<string>(initialSearchState.searchGenre || 'all');
  const [topSource, setTopSource] = useState<'chart' | 'trackers'>(
    initialSearchState.topSource === 'trackers' ? 'trackers' : 'chart'
  );
  const [topPeriod, setTopPeriod] = useState<string>(initialSearchState.topPeriod || 'week');
  const [onlyMine, setOnlyMine] = useState<boolean>(Boolean(initialSearchState.onlyMine));

  useEffect(() => {
    void initPortableUiState();
  }, []);

  useEffect(() => {
    writeLastActiveTab(activeTab);
    setCheckedIds(new Set());
  }, [activeTab]);

  useEffect(() => {
    writeTabState('app_shell', { settingsSubTab });
  }, [settingsSubTab]);

  useEffect(() => {
    writeTabState('search_state', {
      searchFeedMode,
      searchQuery: '',
      searchTabQuery,
      searchType,
      searchTracker,
      searchSort,
      searchPeriod,
      searchGenre,
      topSource,
      topPeriod,
      onlyMine,
      searchRows: searchRows.slice(0, 100),
    });
  }, [
    searchFeedMode,
    searchTabQuery,
    searchType,
    searchTracker,
    searchSort,
    searchPeriod,
    searchGenre,
    topSource,
    topPeriod,
    onlyMine,
    searchRows,
  ]);
  const [downloadCfg, setDownloadCfg] = useState<DownloadSettingsConfig>(DEFAULT_DOWNLOAD_SETTINGS);
  const [clipboardMonitor, setClipboardMonitor] = useState(true);
  const [runningSidecars, setRunningSidecars] = useState<string[]>([]);
  const [speedHistory, setSpeedHistory] = useState<number[]>(() => Array(24).fill(0));
  const [ulSpeedHistory, setUlSpeedHistory] = useState<number[]>(() => Array(24).fill(0));
  const [vpnSpeedHistory, setVpnSpeedHistory] = useState<number[]>(() => Array(20).fill(0));
  const [stripDropZone, setStripDropZone] = useState<'top' | 'bottom' | null>(null);

  const searchRef = useRef<HTMLInputElement | null>(null);
  const designRef = useRef(design);
  const tableStoreRef = useRef(tableStore);
  tableStoreRef.current = tableStore;
  const releaseSortRef = useRef(releaseSort);
  releaseSortRef.current = releaseSort;
  const inspectorOverlayRef = useRef(false);
  const assignRowToPlaylistByNameRef = useRef<(infohash: string, playlistName?: string) => Promise<void>>(
    async () => undefined
  );
  const toastSeq = useRef(1);
  const undoTimerRef = useRef<number | null>(null);
  const lastSeenClipRef = useRef<string>('');
  const prevOnlineRef = useRef<boolean>(false);
  const prevProxyUpRef = useRef<boolean>(false);
  const prevTabRef = useRef<TabId>(activeTab);
  const dbStatesRef = useRef<
    Record<
      string,
      {
        in_lib?: boolean;
        watched?: boolean;
        liked?: boolean;
        opens?: number;
        note?: string;
        position_secs?: number;
        duration_secs?: number;
        episode_idx?: number;
        episode_label?: string;
        resume_text?: string;
        last_source?: string;
      }
    >
  >({});
  const [lanInfo, setLanInfo] = useState<{ lanIp: string; port: number }>({ lanIp: '127.0.0.1', port: 8091 });
  const clearSearchAfterTorrentAddRef = useRef<() => void>(() => undefined);
  const [appVersion, setAppVersion] = useState<string>('1.7.45');
  const [enginesBooted, setEnginesBooted] = useState<boolean>(() => !tauriBridge.isTauri());
  const enginesBootedRef = useRef<boolean>(!tauriBridge.isTauri());
  const [winProxyPorts, setWinProxyPorts] = useState<{ awg: number; tor: number }>({ awg: 10808, tor: 10809 });
  const [winProxyEnabled, setWinProxyEnabled] = useState<boolean>(false);
  const [winProxyTarget, setWinProxyTarget] = useState<'AWG' | 'Tor'>('AWG');
  const [sessionShotCount, setSessionShotCount] = useState<number>(0);
  const metaQueueLogSigRef = useRef<string>('');
  const metaQueueGenRef = useRef<number>(0);
  const seenNotificationIdsRef = useRef<Set<string>>(new Set());
  const lastToastEchoRef = useRef<{ msg: string; ts: number }>({ msg: '', ts: 0 });
  const lastPresetApplyRef = useRef<{ id: string; ts: number }>({ id: '', ts: 0 });
  const eventsRef = useRef(events);
  eventsRef.current = events;
  const screenshotCtxRef = useRef({
    active_tab: 'releases',
    settings_sub_tab: 'appearance',
    active_playlist: 'Все',
    rows_total: 0,
    rows_visible: 0,
    search_query: '',
  });

  useEffect(() => {
    return () => {
      unmountedRef.current = true;
      if (mpvPollTimerRef.current !== null) {
        window.clearInterval(mpvPollTimerRef.current);
        mpvPollTimerRef.current = null;
      }
    };
  }, []);

  const updateSearchPreset = useCallback((next: SearchPresetId) => {
    setSearchPreset(next);
    try {
      window.localStorage.setItem('asrx_search_preset_v1', next);
    } catch {
      // ignore storage errors
    }
  }, []);

  const saveSearchMetaFromRow = useCallback((r: MediaRow, source: string) => {
    if ((metaCfgRef.current.meta_cache_ttl_days ?? 14) <= 0) return;
    const rec = buildPlaylistMetaRecord(r, source);
    if (!rec) return;
    if (!rec.poster_url && !rec.description && rec.kp == null && rec.imdb == null) return;
    const merged = mergeSqliteMetaRecord(searchMetaCacheRef.current[rec.infohash], rec);
    searchMetaCacheRef.current[merged.infohash] = merged;
    const tKey = buildSearchMetaTitleKey(merged.title, merged.year);
    if (tKey) searchMetaTitleMapRef.current.set(tKey, merged);
    if (isTauri) {
      void metadataBridge.saveSearchMetaEntry(merged);
    }
  }, [isTauri]);

  const mergeDbStates = useCallback((rows: MediaRow[]): MediaRow[] => {
    const map = dbStatesRef.current;
    const metaMap = sqliteMetaCacheRef.current;
    const searchMap = searchMetaCacheRef.current;
    const searchTitleMap = searchMetaTitleMapRef.current;
    const searchCacheOn = (metaCfgRef.current.meta_cache_ttl_days ?? 14) > 0;
    return rows.map((r) => {
      const h = r.infohash ? r.infohash.toLowerCase() : '';
      const tKey = searchCacheOn ? buildSearchMetaTitleKey(r.title || r.raw_name || '', r.year) : '';
      const meta =
        (h ? metaMap[h] : undefined) ??
        (searchCacheOn
          ? (h ? searchMap[h] : undefined) ?? (tKey ? searchTitleMap.get(tKey) : undefined)
          : undefined);
      const cleanMetaYear =
        meta &&
        meta.year === 2025 &&
        !/(?:^|[^\d])2025(?:[^\d]|$)/.test(`${r.raw_name || ''} ${r.title || ''}`)
          ? 0
          : meta?.year || 0;
      const safeFiles = Array.isArray(r.files) ? r.files : (Array.isArray(meta?.files) ? meta.files : []);
      const safeTitle = r.title || r.raw_name || (h ? `${h.slice(0, 10)}…` : 'Без названия');
      const normalized: MediaRow = {
        ...r,
        id: r.id || (h ? `row-${h}` : safeTitle),
        title: safeTitle,
        raw_name: r.raw_name || safeTitle,
        files: safeFiles,
        description: typeof r.description === 'string' ? r.description : (meta?.description || ''),
        note: typeof r.note === 'string' ? r.note : '',
        tracker: r.tracker || meta?.tracker || '—',
        studio: r.studio || meta?.studio || '—',
        playlist: r.playlist || '',
        quality: r.quality || meta?.quality || '—',
        hdr: r.hdr || meta?.hdr || '—',
        eta: r.eta || '—',
        poster_code: r.poster_code || 'HS',
        poster_tint: r.poster_tint || '148, 163, 184',
        year: Number.isFinite(r.year) ? r.year : 0,
        seeds: Number.isFinite(r.seeds) ? r.seeds : 0,
        leechers: Number.isFinite(r.leechers) ? r.leechers : 0,
        peers: Number.isFinite(r.peers) ? r.peers : 0,
        size_gb: Number.isFinite(r.size_gb) ? r.size_gb : 0,
        downloaded_gb: Number.isFinite(r.downloaded_gb) ? r.downloaded_gb : 0,
        speed_dl_mb: Number.isFinite(r.speed_dl_mb) ? r.speed_dl_mb : 0,
        speed_ul_mb: Number.isFinite(r.speed_ul_mb) ? r.speed_ul_mb : 0,
        progress: Number.isFinite(r.progress) ? r.progress : 0,
        ratio: Number.isFinite(r.ratio) ? r.ratio : 0,
        opens: Number.isFinite(r.opens) ? r.opens : 0,
        in_lib: Boolean(r.in_lib),
        watched: Boolean(r.watched),
      };
      const withMeta: MediaRow = meta
        ? {
            ...normalized,
            poster_url: normalized.poster_url || meta.poster_url || undefined,
            topic_url: normalized.topic_url || meta.topic_url || undefined,
            kp_id: normalized.kp_id && normalized.kp_id > 0 ? normalized.kp_id : (meta.kp_id && meta.kp_id > 0 ? meta.kp_id : undefined),
            imdb_id: normalized.imdb_id || meta.imdb_id || undefined,
            kp: normalized.kp && normalized.kp > 0 ? normalized.kp : (meta.kp ?? normalized.kp),
            imdb: normalized.imdb && normalized.imdb > 0 ? normalized.imdb : (meta.imdb ?? normalized.imdb),
            description: !isRawMetaDesc(normalized.description)
              ? normalized.description
              : !isRawMetaDesc(meta.description)
                ? (meta.description || normalized.description)
                : normalized.description,
            year: normalized.year > 0 ? normalized.year : cleanMetaYear || normalized.year,
            quality: normalized.quality && normalized.quality !== '—' ? normalized.quality : (meta.quality || normalized.quality),
            hdr: normalized.hdr && normalized.hdr !== '—' ? normalized.hdr : (meta.hdr || normalized.hdr),
          }
        : normalized;
      const st = h ? (map[h] as (Partial<MediaRow> & { resume_text?: string }) | undefined) : undefined;
      if (!st) return withMeta;
      const resume = st.resume_text && st.resume_text.trim() ? st.resume_text.trim() : withMeta.resume;
      return { ...withMeta, ...st, resume };
    });
  }, []);

  useEffect(() => {
    designRef.current = design;
  }, [design]);

  const dismissToast = useCallback((id: number) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  const showPopupToast = useCallback(
    (
      msg: string,
      opts?: {
        level?: NotificationLevel;
        module?: string;
        title?: string;
        openNotifications?: boolean;
        openVpn?: boolean;
        snoozeKey?: string;
        switchAction?: { label: string; onClick: () => void };
        forcePopup?: boolean;
      }
    ) => {
      const prefs = loadNotificationPrefs();
      if (!opts?.forcePopup && !prefs.show_popups) return;
      const now = Date.now();
      if (lastToastEchoRef.current.msg === msg && now - lastToastEchoRef.current.ts < 1200) {
        return;
      }
      lastToastEchoRef.current = { msg, ts: now };
      const id = toastSeq.current++;
      const mod = opts?.module || 'Система';
      const level = opts?.level || 'info';
      const title = opts?.title || mod;
      const maxKeep = Math.max(1, prefs.max_visible_popups || 5);
      const ttlMs = opts?.openVpn
        ? 10000
        : Math.max(2000, Math.min(15000, (prefs.popup_duration_sec || 4) * 1000));
      setToasts((prev) => [
        ...prev.slice(-(maxKeep - 1)),
        {
          id,
          msg,
          level,
          module: mod,
          title,
          openNotifications: opts?.openNotifications,
          openVpn: opts?.openVpn,
          snoozeKey: opts?.snoozeKey,
          switchAction: opts?.switchAction,
        },
      ]);
      window.setTimeout(() => {
        setToasts((prev) => prev.filter((t) => t.id !== id));
      }, ttlMs);
    },
    []
  );

  const pushToast = useCallback(
    (
      msg: string,
      opts?: {
        level?: NotificationLevel;
        module?: string;
        title?: string;
        important?: boolean;
        forcePopup?: boolean;
      }
    ) => {
      const saved = appendNotificationItem({
        message: msg,
        level: opts?.level,
        module: opts?.module,
        title: opts?.title,
        important: opts?.important,
      });
      const prefs = loadNotificationPrefs();
      const isVpnMod = saved.module === 'VPN' || saved.module === 'Tor';
      if (isVpnMod && !prefs.vpn_alerts && !opts?.forcePopup) return;
      showPopupToast(msg, {
        level: saved.level,
        module: saved.module,
        title: saved.title,
        openNotifications: isVpnMod || saved.level === 'warn' || saved.level === 'error',
        forcePopup: opts?.forcePopup,
      });
    },
    [showPopupToast]
  );

  const emptyWaveTriggerRef = useRef<(() => void) | null>(null);
  const waveAppendTriggerRef = useRef<(() => void) | null>(null);
  const recordMusicFeedback = useCallback(
    (
      track: MediaRow,
      action: 'like' | 'unlike' | 'dislike' | 'undislike' | 'play' | 'complete' | 'skip'
    ) => {
      if (!isTauri) return;
      const key = (track.id || track.infohash || '').trim();
      if (!key) return;
      void modulesExtBridge
        .recordMusicFeedback(key, track.artist || '', track.title, track.source || '', action)
        .catch(() => undefined);
    },
    [isTauri]
  );
  const deck = useMusicDeck(
    musicRows,
    pushToast,
    () => emptyWaveTriggerRef.current?.(),
    {
      onFeedback: (track, action) => recordMusicFeedback(track, action),
      onQueueLow: () => {
        const tab = activeTabRef.current;
        if (tab === 'my_wave' || tab === 'music' || tab === 'my_wave_sub') {
          waveAppendTriggerRef.current?.();
        }
      },
    }
  );
  const libreAudioPlayer = useLibreGetAudioPlayer(pushToast);
  const humPlayer = useHumPlayer(pushToast, undefined, deck.isPlaying || libreAudioPlayer.isPlaying);

  const prevDeckPlayRef = useRef(false);
  const prevHumPlayRef = useRef(false);
  const prevLibrePlayRef = useRef(false);
  useEffect(() => {
    if (humPlayer.isPlaying && !prevHumPlayRef.current && deck.isPlaying) {
      deck.stop();
    }
    if ((deck.isPlaying && !prevDeckPlayRef.current) || (libreAudioPlayer.isPlaying && !prevLibrePlayRef.current)) {
      if (humPlayer.isPlaying) {
        void humPlayer.stop();
      }
    }
    prevDeckPlayRef.current = deck.isPlaying;
    prevHumPlayRef.current = humPlayer.isPlaying;
    prevLibrePlayRef.current = libreAudioPlayer.isPlaying;
    void tauriBridge.setWebviewAudioActive(
      deck.isPlaying || humPlayer.isPlaying || libreAudioPlayer.isPlaying
    );
  }, [deck.isPlaying, humPlayer.isPlaying, libreAudioPlayer.isPlaying, deck.stop, humPlayer.stop]);

  const handleRebuildMusicWave = useCallback(() => {
    if (isTauri) {
      setWaveBusy(true);
      void modulesExtBridge
        .buildMusicWave(
          deck.waveFilters.genre,
          deck.waveFilters.language,
          deck.waveFilters.vibe,
          deck.waveFilters.subgenre,
          deck.waveFilters.familiarity
        )
        .then((rows) => {
          if (rows.length > 0) {
            setMusicRows(mergeDbStates(rows));
            pushToast(`«Моя волна» обновлена (${rows.length} треков)`);
          } else {
            pushToast('По выбранным фильтрам треки не найдены — попробуйте «Сброс»');
          }
        })
        .catch((err) => {
          pushToast(`Ошибка подбора волны: ${err instanceof Error ? err.message : String(err)}`);
        })
        .finally(() => setWaveBusy(false));
      return;
    }
    setMusicRows((prev) => [...prev].sort(() => Math.random() - 0.5));
    pushToast('«Моя волна» пересобрана');
  }, [deck.waveFilters.familiarity, deck.waveFilters.genre, deck.waveFilters.language, deck.waveFilters.subgenre, deck.waveFilters.vibe, isTauri, mergeDbStates, pushToast]);

  useEffect(() => {
    if (!waveFilterInitRef.current) {
      waveFilterInitRef.current = true;
      return;
    }
    const id = window.setTimeout(() => {
      handleRebuildMusicWave();
    }, 350);
    return () => window.clearTimeout(id);
  }, [deck.waveFilters.genre, deck.waveFilters.subgenre, deck.waveFilters.language, deck.waveFilters.vibe, deck.waveFilters.familiarity, handleRebuildMusicWave]);

  const handleAppendMusicWave = useCallback(() => {
    if (!isTauri || waveAppendBusyRef.current) return;
    waveAppendBusyRef.current = true;
    const excludeKeys = musicRowsRef.current
      .map((r) => (r.id || r.infohash || '').trim())
      .filter(Boolean);
    void modulesExtBridge
      .buildMusicWave(
        deck.waveFilters.genre,
        deck.waveFilters.language,
        deck.waveFilters.vibe,
        deck.waveFilters.subgenre,
        deck.waveFilters.familiarity,
        excludeKeys
      )
      .then((rows) => {
        if (!rows || rows.length === 0) return;
        const merged = mergeDbStates(rows);
        setMusicRows((prev) => {
          const seenIds = new Set(prev.map((x) => x.id));
          const seenTitles = new Set(
            prev.map((x) => `${(x.artist || '').toLowerCase()}|${x.title.toLowerCase()}`)
          );
          const fresh = merged.filter((x) => {
            const sig = `${(x.artist || '').toLowerCase()}|${x.title.toLowerCase()}`;
            if (seenIds.has(x.id) || seenTitles.has(sig)) return false;
            seenIds.add(x.id);
            seenTitles.add(sig);
            return true;
          });
          if (fresh.length === 0) return prev;
          return [...prev, ...fresh];
        });
      })
      .catch(() => undefined)
      .finally(() => {
        waveAppendBusyRef.current = false;
      });
  }, [
    deck.waveFilters.familiarity,
    deck.waveFilters.genre,
    deck.waveFilters.language,
    deck.waveFilters.subgenre,
    deck.waveFilters.vibe,
    isTauri,
    mergeDbStates,
  ]);

  useEffect(() => {
    emptyWaveTriggerRef.current = handleRebuildMusicWave;
    waveAppendTriggerRef.current = handleAppendMusicWave;
  }, [handleRebuildMusicWave, handleAppendMusicWave]);

  const showUndo = useCallback((label: string, restore: () => void) => {
    if (undoTimerRef.current !== null) {
      window.clearTimeout(undoTimerRef.current);
    }
    setUndoAction({ label, restore });
    undoTimerRef.current = window.setTimeout(() => {
      setUndoAction(null);
      undoTimerRef.current = null;
    }, 6000);
  }, []);

  useEffect(() => {
    return installGlobalActivityCapture();
  }, []);

  useEffect(() => {
    let alive = true;
    (async () => {
      const bootT0 = performance.now();
      const totalSteps = 10;
      let doneSteps = 0;
      void tauriBridge.reportBootProgress(18);
      const track = <T,>(p: Promise<T>): Promise<T> =>
        p.finally(() => {
          if (!alive) return;
          doneSteps += 1;
          const pct = Math.round(18 + (doneSteps / totalSteps) * 67);
          setBootProgress(pct);
          void tauriBridge.reportBootProgress(pct);
        });
      try {
        // STAGE 1: instant local/SQLite boot (ZERO network calls — never waits for MatriX or music!)
        const [info, d, l, s, svcs, tStore, hCfg, dbStates, plState, metaCache, searchMetaCache] = await Promise.all([
          track(tauriBridge.getRuntimeInfo().catch((): RuntimeInfo => ({
            is_tauri: tauriBridge.isTauri(),
            os: 'windows',
            arch: 'x86_64',
            version: '1.7.45',
            userdata_path: 'UserData/',
            portable_mode: true,
            db_in_memory: false,
            db_error: null,
            db_path: '',
          }))),
          track(tauriBridge.loadDesign()),
          track(tauriBridge.loadLayout()),
          track(tauriBridge.loadSettings()),
          track(tauriBridge.getServices().catch(() => [])),
          track(tauriBridge.loadTableTabs<PerTabTableStore>(createDefaultPerTabStore())),
          track(tauriBridge.loadHeaderConfig<HeaderConfig>(buildHeaderPreset('compact'))),
          track(tauriBridge.getMediaStatesMap().catch(() => ({} as Record<string, { in_lib?: boolean; watched?: boolean; liked?: boolean; opens?: number; note?: string }>))),
          track(tauriBridge.listPlaylistsState().catch((err) => {
            if (alive) {
              pushToast(`Ошибка загрузки плейлистов: ${err instanceof Error ? err.message : String(err)}`);
            }
            return null;
          })),
          track(parityBridge.getPlaylistMetaCache().catch(() => ({}))),
          track(metadataBridge.getSearchMetaCache()),
        ]);
        if (!alive) return;
        dbStatesRef.current = dbStates;
        sqliteMetaCacheRef.current = metaCache || {};
        const nextSearchMap = searchMetaCache || {};
        searchMetaCacheRef.current = nextSearchMap;
        const tMap = new Map<string, typeof nextSearchMap[string]>();
        for (const rec of Object.values(nextSearchMap)) {
          const tk = buildSearchMetaTitleKey(rec.title, rec.year);
          if (tk && !tMap.has(tk)) tMap.set(tk, rec);
        }
        searchMetaTitleMapRef.current = tMap;
        const instantMedia = info.is_tauri
          ? mergeDbStates(buildInstantMediaRowsFromSqlite(sqliteMetaCacheRef.current, plState))
          : mergeDbStates(await tauriBridge.getMediaRows().catch(() => []));
        if (instantMedia.length > 0 && info.is_tauri) {
          const sqlMs = Math.round(performance.now() - bootT0);
          recordUiBootPhase('sqliteCache', sqlMs);
          logUiAction(
            'Фильмы',
            'ok',
            'Мгновенный показ из кэша SQLite',
            `Отображено фильмов: ${instantMedia.length} (без ожидания MatriX)`,
            { source: 'SQLite', durationMs: sqlMs }
          );
        }
        const mergedMedia = instantMedia;
        setIsTauri(info.is_tauri);
        if (!info.is_tauri || info.engines_booted) {
          enginesBootedRef.current = true;
          setEnginesBooted(true);
        }
        if (info.started_minimized) {
          setShowSplash(false);
        }
        if (info.version) {
          setAppVersion(
            info.build_number ? `${info.version} (#${info.build_number})` : info.version
          );
        }
        if (info.is_tauri) {
          const inMem = Boolean(info.db_in_memory);
          const dbErr = info.db_error ?? null;
          const dbPath = info.db_path || `${info.userdata_path}/app_data.db`;
          setDbStatus({ inMemory: inMem, error: dbErr, path: dbPath });
          if (inMem) {
            pushToast(`ВНИМАНИЕ: SQLite работает в памяти — изменения не сохранятся! ${dbErr || ''}`.trim());
          }
        }
        setDesign(d);
        let nextLayout = l;
        let layoutMigrated = false;
        try {
          if (
            nextLayout.bottom_status_widgets &&
            nextLayout.bottom_status_widgets.length > 0 &&
            !nextLayout.bottom_status_widgets.includes('lampa_tv') &&
            window.localStorage.getItem('asrx.lampa_tv_sb_v1') !== '1'
          ) {
            window.localStorage.setItem('asrx.lampa_tv_sb_v1', '1');
            const arr = [...nextLayout.bottom_status_widgets];
            const webdavIdx = arr.indexOf('webdav');
            const actIdx = arr.indexOf('activity');
            const insertAt = webdavIdx >= 0 ? webdavIdx + 1 : actIdx >= 0 ? actIdx : arr.length;
            arr.splice(insertAt, 0, 'lampa_tv');
            nextLayout = { ...nextLayout, bottom_status_widgets: arr };
            layoutMigrated = true;
          }
          if (
            nextLayout.bottom_status_widgets &&
            nextLayout.bottom_status_widgets.length > 0 &&
            window.localStorage.getItem('asrx.bottom_status_extras_v1') !== '1'
          ) {
            window.localStorage.setItem('asrx.bottom_status_extras_v1', '1');
            const arr = [...nextLayout.bottom_status_widgets];
            for (const wid of ['services', 'power', 'mini_player'] as const) {
              if (!arr.includes(wid)) arr.push(wid);
            }
            nextLayout = { ...nextLayout, bottom_status_widgets: arr };
            layoutMigrated = true;
          }
          if (window.localStorage.getItem('asrx.top_lampa_tv_v1') !== '1') {
            window.localStorage.setItem('asrx.top_lampa_tv_v1', '1');
            setTopStatusConfig((prev) => {
              if (prev.perSection.releases.includes('lampa_tv')) return prev;
              const next = {
                ...prev,
                perSection: {
                  ...prev.perSection,
                  releases: [...prev.perSection.releases, 'lampa_tv'],
                },
              };
              saveTopStatusConfig(next);
              return next;
            });
          }
          if (
            nextLayout.bottom_status_widgets &&
            nextLayout.bottom_status_widgets.length > 0 &&
            !nextLayout.bottom_status_widgets.includes('vpn_speed') &&
            window.localStorage.getItem('asrx.bottom_add_vpn_speed_v1') !== '1'
          ) {
            window.localStorage.setItem('asrx.bottom_add_vpn_speed_v1', '1');
            const arr = [...nextLayout.bottom_status_widgets];
            const awgIdx = arr.indexOf('awg');
            const lampaIdx = arr.indexOf('lampa_tv');
            const actIdx = arr.indexOf('activity');
            const insertAt =
              awgIdx >= 0 ? awgIdx + 1 : lampaIdx >= 0 ? lampaIdx + 1 : actIdx >= 0 ? actIdx : arr.length;
            arr.splice(insertAt, 0, 'vpn_speed');
            nextLayout = { ...nextLayout, bottom_status_widgets: arr };
            layoutMigrated = true;
          }
          if (layoutMigrated) {
            void tauriBridge.saveLayout(nextLayout);
          }
        } catch {
          // ignore storage errors
        }
        setLayout(nextLayout);
        setSettings(s);
        if (l.active_device_profile === 'tablet') {
          setSimWidth('960px');
          setLeftCollapsed(true);
        } else if (l.active_device_profile === 'android') {
          setSimWidth('480px');
          setLeftCollapsed(true);
        } else if (l.active_device_profile === 'tv') {
          setSimWidth('1280px');
          setLeftCollapsed(false);
        }
        setMediaRows(mergedMedia);
        if (!info.is_tauri) {
          setHistoryRows(mergedMedia);
        }
        setServices(svcs);

        // STAGE 2: non-blocking background fetches (wait for engines/VPN boot before music charts on other tabs)
        const onMusicTabAtBoot =
          activeTabRef.current === 'music' ||
          activeTabRef.current === 'my_wave' ||
          activeTabRef.current === 'my_music' ||
          activeTabRef.current === 'hum';
        const fireMusicCharts = () => {
          if (!alive) return;
          void tauriBridge
            .getMusicRows()
            .then((muRows) => {
              if (alive) setMusicRows(mergeDbStates(muRows));
            })
            .catch((err) => {
              if (alive) {
                pushToast(`Музыка не загрузилась: ${err instanceof Error ? err.message : String(err)}`);
              }
            });
        };
        if (onMusicTabAtBoot || !info.is_tauri || info.engines_booted || enginesBootedRef.current) {
          fireMusicCharts();
        } else {
          const musicWaitStart = Date.now();
          const waitTimer = window.setInterval(() => {
            if (!alive) {
              window.clearInterval(waitTimer);
              return;
            }
            if (enginesBootedRef.current || Date.now() - musicWaitStart >= 9500) {
              window.clearInterval(waitTimer);
              fireMusicCharts();
            }
          }, 250);
        }
        if (info.is_tauri) {
          if (info.matrix_expected_at_boot === false) {
            logUiAction(
              'Фильмы',
              'ok',
              'Синхронизация с MatriX пропущена при старте',
              'restore_last не включал MatriX — список показан из SQLite без 5-кратного опроса',
              { source: 'MatriX' }
            );
          } else {
            void (async () => {
              const syncT0 = performance.now();
              const delays = [0, 1000, 2000, 4000, 6000];
              for (const waitMs of delays) {
                if (!alive) return;
                if (waitMs > 0) {
                  await new Promise((res) => window.setTimeout(res, waitMs));
                }
                if (!alive) return;
                try {
                  const live = await tauriBridge.listMatrixTorrents(true);
                  if (!alive) return;
                  if (live.length > 0) {
                    setMediaRows(mergeDbStates(live));
                    logUiAction(
                      'Фильмы',
                      'ok',
                      'Синхронизация с MatriX завершена',
                      `Получено раздач: ${live.length}`,
                      { source: 'MatriX', durationMs: Math.round(performance.now() - syncT0) }
                    );
                    return;
                  }
                } catch {
                  // retry on next backoff tick while MatriX starts up
                }
              }
            })();
          }
        }
        if (plState) {
          setPlaylistsState(plState);
          if (info.is_tauri) {
            void modulesExtBridge
              .listMusicPlaylistLinks()
              .then((links) => {
                if (alive && links) setMusicPlaylistLinks(links);
              })
              .catch(() => undefined);
          }
        }
        if (!top24InFlightRef.current) {
          const onSearchOrTopAtBoot =
            activeTabRef.current === 'search_and_top' || activeTabRef.current === 'top';
          const fireTop24 = () => {
            if (!alive || top24InFlightRef.current) return;
            top24InFlightRef.current = true;
            top24AttemptedRef.current = true;
            const topT0 = performance.now();
            void (async () => {
              setSearchBusy(true);
              try {
                const topRows = await tauriBridge.fetchTop24('24h');
                if (alive) {
                  const mergedTop = mergeDbStates(topRows);
                  setSearchRows(mergedTop);
                  setSearchFeedMode('top24');
                  if (mergedTop.length > 0) setSelectedId((prev) => prev || mergedTop[0].id);
                }
              } catch (err) {
                if (alive) {
                  pushToast(
                    `Топ RuTor не загрузился: ${err instanceof Error ? err.message : String(err)}`
                  );
                }
              } finally {
                recordUiBootPhase('top24', performance.now() - topT0);
                top24InFlightRef.current = false;
                if (alive) setSearchBusy(false);
              }
            })();
          };
          if (onSearchOrTopAtBoot) {
            if (!info.is_tauri || info.engines_booted || enginesBootedRef.current) {
              fireTop24();
            } else {
              const topWaitStart = Date.now();
              const topWaitTimer = window.setInterval(() => {
                if (!alive) {
                  window.clearInterval(topWaitTimer);
                  return;
                }
                if (enginesBootedRef.current || Date.now() - topWaitStart >= 9500) {
                  window.clearInterval(topWaitTimer);
                  window.setTimeout(() => {
                    if (alive) fireTop24();
                  }, 1200);
                }
              }, 250);
            }
          } else {
            // Non-search tabs (e.g. settings/releases) should not trigger RuTor Top-24 on boot
            // while amnezia-box is still handshaking; Top-24 loads lazily when user opens Search/Top.
            recordUiBootPhase('top24', 0);
          }
        }
        void tauriBridge.listTrashItems().then((tRows) => {
          if (alive) setTrashRows(mergeDbStates(Array.isArray(tRows) ? tRows : []));
        });
        if (info.is_tauri) {
          void tauriBridge.loadPlaylistMetaCache().then((cachedMeta) => {
            if (!alive || !cachedMeta || Object.keys(cachedMeta).length === 0) return;
            for (const [k, v] of Object.entries(cachedMeta)) {
              const low = (k || '').trim().toLowerCase();
              if (!low || !v || sqliteMetaCacheRef.current[low]) continue;
              sqliteMetaCacheRef.current[low] = {
                infohash: low,
                title: v.title || '',
                year: v.year || 0,
                type: v.type || 'Фильм',
                studio: v.studio || 'Плейлист',
                tracker: v.tracker && v.tracker !== 'SQLite' ? v.tracker : 'Плейлист',
                quality: v.quality || '—',
                hdr: v.hdr || '—',
                size_gb: v.size_gb || 0,
                files: v.files || [],
                poster_url: v.poster_url || null,
                kp: v.kp ?? null,
                imdb: v.imdb ?? null,
                description: v.description || null,
                topic_url: v.topic_url || null,
                kp_id: v.kp_id ?? null,
                imdb_id: v.imdb_id || null,
                source: 'sqlite_boot',
              };
            }
            setSqliteMetaVersion((x) => x + 1);
            setPlaylistMetaCache((prev) => {
              const merged: typeof prev = { ...prev };
              for (const [k, v] of Object.entries(cachedMeta)) {
                const old = prev[k];
                if (!old) {
                  merged[k] = v;
                  continue;
                }
                const newDesc = !isRawMetaDesc(v.description) ? (v.description || '').trim() : '';
                const oldDesc = !isRawMetaDesc(old.description) ? (old.description || '').trim() : '';
                merged[k] = {
                  ...old,
                  ...v,
                  poster_url: v.poster_url || old.poster_url,
                  kp: v.kp ?? old.kp ?? null,
                  imdb: v.imdb ?? old.imdb ?? null,
                  description: newDesc || oldDesc || undefined,
                  topic_url: v.topic_url || old.topic_url,
                  kp_id: v.kp_id || old.kp_id,
                  imdb_id: v.imdb_id || old.imdb_id,
                  files: (v.files?.length ?? 0) >= (old.files?.length ?? 0) ? v.files : old.files,
                };
              }
              try {
                window.localStorage.setItem('asrx_playlist_meta_cache_v1', JSON.stringify(merged));
              } catch {
                // ignore storage quota errors
              }
              return merged;
            });
          });
          void tauriBridge.rqbitListTorrents().then((list) => {
            if (alive) setRqbitRows(mergeDbStates(list));
          });
          void tauriBridge.listHistoryRows(150).then((hRows) => {
            if (alive) setHistoryRows(mergeDbStates(hRows));
          });
          void parityBridge.getLanBridgeStatus().then((st) => {
            if (!alive || !st) return;
            setLanBridgeRunning(st.running);
            if (st.lan_ip) setLanInfo({ lanIp: st.lan_ip, port: st.port || 8091 });
          }).catch(() => undefined);
          void modulesExtBridge.loadVpnConfig().then((vpnCfg) => {
            if (!alive || !vpnCfg) return;
            setWinProxyPorts({
              awg: vpnCfg.local_socks_port || 10808,
              tor: vpnCfg.tor?.local_socks_port || 10809,
            });
            setWinProxyEnabled(
              Boolean(vpnCfg.sys_proxy_enabled || (vpnCfg.route_mode === 'system_proxy' && vpnCfg.mode !== 'off'))
            );
          }).catch(() => undefined);
        }
        const normalized =
          tStore && typeof tStore === 'object' && 'shared' in tStore
            ? normalizePerTabTableStore(tStore)
            : null;
        if (plState && plState.playlists.length > 0) {
          const availableIds = plState.playlists.map((p) => p.id);
          let fallbackSavedName = normalized?.activeReleasePlaylist;
          if (!fallbackSavedName) {
            try {
              fallbackSavedName = window.localStorage.getItem('asrx_release_playlist_v1') || undefined;
            } catch {
              fallbackSavedName = undefined;
            }
          }
          const fallbackSavedId =
            fallbackSavedName === 'Все'
              ? 'all'
              : fallbackSavedName
                ? plState.playlists.find((p) => p.name === fallbackSavedName)?.id
                : undefined;
          const resolvedId = resolveStartupPlaylistId('releases', availableIds, fallbackSavedId);
          const targetPl = resolvedId === 'all' ? null : plState.playlists.find((p) => p.id === resolvedId) || null;
          const targetName = resolvedId === 'all' ? 'Все' : targetPl?.name || SYSTEM_FAVORITES_NAME;
          setReleasePlaylist(targetName);
          try {
            window.localStorage.setItem('asrx_release_playlist_v1', targetName);
          } catch {
            // ignore storage errors
          }
          if (targetName === 'Все') {
            const libTop = normalized?.perTab.releases?.sortStack?.[0];
            const mapped = mapTableColToLampaSort(libTop?.colId, libTop?.desc ?? true, false);
            setReleaseSort(mapped.fallback ? '' : mapped.mode);
          } else if (targetPl) {
            const scopeKey = `releases::pl:${targetPl.id}`;
            const savedCfg = normalized?.perTab[scopeKey];
            if (savedCfg && savedCfg.sortStack.length > 0 && targetPl.sort_mode !== 'manual') {
              setReleaseSort(sortColToReleaseMode(savedCfg.sortStack[0]?.colId));
            } else {
              setReleaseSort(targetPl.sort_mode);
            }
          }
        }
        let appliedLiteV9 = false;
        let finalTableStore = normalized;
        let finalHeaderConfig =
          hCfg && typeof hCfg === 'object' ? normalizeHeaderConfig(hCfg) : null;
        try {
          if (window.localStorage.getItem('asrx.lite_preset_sync_v9') !== '1') {
            window.localStorage.setItem('asrx.lite_preset_sync_v9', '1');
            window.localStorage.setItem('asrx.lite_preset_sync_v8', '1');
            const builtinLite = DEFAULT_WORKSPACE_PRESETS.find((p) => p.id === 'lite');
            if (builtinLite) {
              const basePresets =
                nextLayout.workspace_presets && nextLayout.workspace_presets.length > 0
                  ? nextLayout.workspace_presets
                  : DEFAULT_WORKSPACE_PRESETS;
              const hasLite = basePresets.some((p) => p.id === 'lite');
              const updatedPresets = hasLite
                ? basePresets.map((p) => (p.id === 'lite' ? builtinLite : p))
                : [...basePresets, builtinLite];
              const prevPresetId = nextLayout.active_workspace_preset_id || 'lite';
              let syncedLayout: LayoutConfig = {
                ...nextLayout,
                active_workspace_preset_id: 'lite',
                workspace_presets: updatedPresets,
              };
              const applied = applyWorkspacePresetToState(
                builtinLite,
                syncedLayout,
                normalized ?? createDefaultPerTabStore(),
                {
                  design: d,
                  headerConfig: finalHeaderConfig ?? buildHeaderPreset('compact'),
                  topStatusConfig: loadTopStatusConfig(),
                }
              );
              syncedLayout = {
                ...applied.nextLayout,
                active_workspace_preset_id: 'lite',
                workspace_presets: updatedPresets,
              };
              if (applied.nextTableStore) {
                finalTableStore = applied.nextTableStore;
                void tauriBridge.saveTableTabs(applied.nextTableStore).catch(() => undefined);
              }
              if (applied.nextDesign) {
                setDesign(applied.nextDesign);
                void tauriBridge.saveDesign(applied.nextDesign).catch(() => undefined);
              }
              if (applied.nextHeaderConfig) {
                finalHeaderConfig = applied.nextHeaderConfig;
                void tauriBridge.saveHeaderConfig(applied.nextHeaderConfig).catch(() => undefined);
              }
              if (applied.nextTopStatusConfig) {
                setTopStatusConfig(applied.nextTopStatusConfig);
                saveTopStatusConfig(applied.nextTopStatusConfig);
              }
              if (typeof applied.nextSidebarPowerExpanded === 'boolean') {
                applySidebarPowerExpanded(applied.nextSidebarPowerExpanded);
              }
              if (typeof applied.nextNavTreeMode === 'boolean') {
                saveNavTreeMode(applied.nextNavTreeMode);
              }
              if (typeof builtinLite.nav_collapsed === 'boolean') {
                setLeftCollapsed(builtinLite.nav_collapsed);
              }
              appliedLiteV9 = true;
              nextLayout = syncedLayout;
              setLayout(syncedLayout);
              void tauriBridge.saveLayout(syncedLayout).catch(() => undefined);
              logUiAction(
                'Раскладка',
                'ok',
                'Обновлён и применён пресет Лайт (v9)',
                `prev=${prevPresetId} → active=lite · default=lite · forced=true · audio=${builtinLite.left_blocks?.audio ?? false} · theme=${builtinLite.design_snapshot?.theme ?? '-'} · accent=${builtinLite.design_snapshot?.accent ?? '-'}`
              );
            }
          }
          if (window.localStorage.getItem('asrx.lite_preset_act_refresh_v1') !== '1') {
            window.localStorage.setItem('asrx.lite_preset_act_refresh_v1', '1');
            const builtinLite = DEFAULT_WORKSPACE_PRESETS.find((p) => p.id === 'lite');
            if (builtinLite) {
              const basePresets =
                nextLayout.workspace_presets && nextLayout.workspace_presets.length > 0
                  ? nextLayout.workspace_presets
                  : DEFAULT_WORKSPACE_PRESETS;
              const hasLite = basePresets.some((p) => p.id === 'lite');
              const updatedPresets = hasLite
                ? basePresets.map((p) => (p.id === 'lite' ? builtinLite : p))
                : [...basePresets, builtinLite];
              nextLayout = { ...nextLayout, workspace_presets: updatedPresets };
              setLayout(nextLayout);
              void tauriBridge.saveLayout(nextLayout).catch(() => undefined);
            }
            const activePresetId = nextLayout.active_workspace_preset_id || 'lite';
            if (activePresetId === 'lite' && !appliedLiteV9) {
              const baseStore = finalTableStore ?? createDefaultPerTabStore();
              const patchTabCols = (cols: TableV2Config['columns']) => {
                const existing = cols.find((c) => c.id === 'act_refresh') ?? {
                  id: 'act_refresh',
                  visible: true,
                  widthPx: 38,
                  pin: 'none' as const,
                };
                const enabledCol = { ...existing, visible: true, widthPx: existing.widthPx || 38 };
                const filtered = cols.filter((c) => c.id !== 'act_refresh');
                const delIdx = filtered.findIndex((c) => c.id === 'act_delete_disk');
                if (delIdx >= 0) filtered.splice(delIdx, 0, enabledCol);
                else filtered.push(enabledCol);
                return filtered;
              };
              const nextPerTab = { ...baseStore.perTab };
              let storeChanged = false;
              for (const tabKey of ['releases', 'offline_downloads'] as const) {
                const tabCfg = nextPerTab[tabKey];
                if (!tabCfg) continue;
                const patchedCols = patchTabCols(tabCfg.columns);
                nextPerTab[tabKey] = {
                  ...tabCfg,
                  columns: patchedCols,
                  revision: (tabCfg.revision || 0) + 1,
                };
                storeChanged = true;
              }
              if (storeChanged) {
                finalTableStore = { ...baseStore, perTab: nextPerTab };
                appliedLiteV9 = true;
                void tauriBridge.saveTableTabs(finalTableStore).catch(() => undefined);
                logUiAction(
                  'Раскладка',
                  'ok',
                  'Добавлен столбец «Обновить инфо» в пресет Лайт',
                  'act_refresh включён перед act_delete_disk в releases и offline_downloads'
                );
              }
            }
          }
        } catch {
          // ignore storage errors
        }
        if (finalTableStore) {
          setTableStore(finalTableStore);
          const rawVer = (tStore as { schemaVersion?: number } | null | undefined)?.schemaVersion;
          const rawHadCbOrAlways = Boolean(
            tStore &&
              typeof tStore === 'object' &&
              'perTab' in tStore &&
              Object.values(
                ((tStore as { perTab?: Record<string, { checkboxMode?: string; columns?: { id?: string; visible?: boolean }[] }> }).perTab) || {}
              ).some(
                (cfg) =>
                  cfg?.checkboxMode === 'always' ||
                  cfg?.columns?.some((c) => c.id === 'select_cb' && c.visible)
              )
          );
          if (!appliedLiteV9 && (typeof rawVer !== 'number' || rawVer < 3 || rawHadCbOrAlways)) {
            void tauriBridge.saveTableTabs(finalTableStore).catch(() => undefined);
          }
        }
        if (finalHeaderConfig) {
          setHeaderConfig(finalHeaderConfig);
        }
        void tauriBridge
          .listProfileSnapshotsMeta()
          .then((list) => {
            if (alive) setSnapshotsMeta(list);
          })
          .catch(() => undefined);
        void modulesBridge.loadDownloads().then((dlCfg) => {
          if (alive) setDownloadCfg(dlCfg);
        }).catch(() => undefined);

        // Let React commit & paint the hydrated Stage-1 UI inside the hidden main window before revealing.
        await new Promise<void>((resolve) => {
          requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
        });
        const splashDisabled =
          d.decorators.motion_level === 'off' ||
          !d.icon_system.enabled ||
          d.icon_system.splash.mode === 'off';
        if (info.is_tauri) {
          if (splashDisabled) {
            void tauriBridge.finishSplashTransition();
          }
        } else if (splashDisabled) {
          setShowSplash(false);
        }
      } catch (bootErr) {
        console.error('[AsrX Boot]', bootErr);
        void tauriBridge.finishSplashTransition();
      } finally {
        if (alive) {
          setBootProgress(100);
          void tauriBridge.reportBootProgress(100);
          if (tauriBridge.isTauri()) {
            window.setTimeout(() => {
              void tauriBridge.finishSplashTransition();
            }, 950);
          }
        }
      }
    })();
    const unsubTrace = tauriBridge.subscribeActivity(setEvents);
    const unsubTel = tauriBridge.subscribeTelemetry((t) => {
      setTelemetry((prev) =>
        prev.online === t.online &&
        prev.server_url === t.server_url &&
        prev.dl_bps === t.dl_bps &&
        prev.ul_bps === t.ul_bps &&
        prev.cache_bytes === t.cache_bytes &&
        prev.ping_ms === t.ping_ms &&
        prev.cpu_pct === t.cpu_pct &&
        prev.ram_mb === t.ram_mb &&
        prev.awg_mode === t.awg_mode &&
        prev.tor_on === t.tor_on &&
        prev.webdav_rev === t.webdav_rev &&
        prev.active_torrents === t.active_torrents &&
        prev.offline_count === t.offline_count &&
        prev.free_disk_gb === t.free_disk_gb &&
        (prev.vpn_dl_bps || 0) === (t.vpn_dl_bps || 0) &&
        (prev.vpn_ul_bps || 0) === (t.vpn_ul_bps || 0) &&
        (prev.vpn_session_bytes || 0) === (t.vpn_session_bytes || 0) &&
        (prev.vpn_active_conns || 0) === (t.vpn_active_conns || 0) &&
        (prev.matrix_dl_bps || 0) === (t.matrix_dl_bps || 0) &&
        (prev.matrix_ul_bps || 0) === (t.matrix_ul_bps || 0) &&
        (prev.rqbit_dl_bps || 0) === (t.rqbit_dl_bps || 0) &&
        (prev.rqbit_ul_bps || 0) === (t.rqbit_ul_bps || 0) &&
        (prev.p2p_session_bytes || 0) === (t.p2p_session_bytes || 0) &&
        (prev.p2p_month_bytes || 0) === (t.p2p_month_bytes || 0)
          ? prev
          : t
      );
      setSpeedHistory((prev) => {
        const nextVal = t.dl_bps > 0 ? t.dl_bps / (1024 * 1024) : 0;
        if (nextVal === 0 && prev.length >= 8 && prev.every((v) => v === 0)) {
          return prev;
        }
        return [...prev.slice(-23), Math.max(0, nextVal)];
      });
      setUlSpeedHistory((prev) => {
        const nextVal = t.ul_bps > 0 ? t.ul_bps / (1024 * 1024) : 0;
        if (nextVal === 0 && prev.length >= 8 && prev.every((v) => v === 0)) {
          return prev;
        }
        return [...prev.slice(-23), Math.max(0, nextVal)];
      });
      setVpnSpeedHistory((prev) => {
        const nextVal = Math.max(0, t.vpn_dl_bps || 0);
        if (nextVal === 0 && prev.length >= 6 && prev.every((v) => v === 0)) {
          return prev;
        }
        return [...prev.slice(-19), nextVal];
      });
    });
    const unsubLibreGet = libregetBridge.subscribeBridgeEvent((ev) => {
      pushToast(`LibreGet перехватил: ${ev.title || ev.domain || ev.url}`, {
        module: 'LibreGet',
        level: 'info',
      });
    });
    const unsubBrowserFallback = tauriBridge.subscribeBrowserProxyFallback((payload) => {
      const msg = payload?.message || 'Встроенный браузер открыт напрямую (без VPN)';
      pushToast(msg, { module: 'Браузер', level: 'warn', title: 'Браузер без VPN', important: true, forcePopup: true });
    });
    const unsubYoutubeBot = tauriBridge.subscribeYoutubeBotAlert((payload) => {
      const sk = payload?.snooze_key || `yt_bot_snooze_${payload?.profile_id || 'default'}`;
      try {
        const until = Number(window.localStorage.getItem(sk) || '0');
        if (until > Date.now()) return;
      } catch {
        // ignore storage errors
      }
      showPopupToast(
        payload?.message ||
          'YouTube запросил проверку на бота. При желании смените узел VPN в настройках.',
        {
          level: 'warn',
          module: payload?.module || 'VPN',
          title: payload?.title || 'YouTube ограничил узел VPN',
          openVpn: true,
          snoozeKey: sk,
          forcePopup: true,
        }
      );
    });
    const unsubMediaPos = tauriBridge.subscribeMediaPositionUpdated((payload) => {
      const h = (payload?.infohash || '').toLowerCase();
      if (!h) return;
      dbStatesRef.current[h] = {
        ...dbStatesRef.current[h],
        position_secs: payload.position_secs,
        duration_secs: payload.duration_secs,
        episode_idx: payload.episode_idx,
        episode_label: payload.episode_label,
        resume_text: payload.resume_text,
        last_source: payload.source,
        ...(payload.auto_watched ? { watched: true } : {}),
      };
      const apply = (list: MediaRow[]) =>
        list.map((x) =>
          (x.infohash || '').toLowerCase() === h
            ? {
                ...x,
                resume: payload.resume_text || '',
                watched: x.watched || Boolean(payload.auto_watched),
              }
            : x
        );
      setMediaRows(apply);
      setHistoryRows(apply);
      setSearchRows(apply);
    });
    const unsubModuleVpn = tauriBridge.subscribeModuleVpnAlert((payload) => {
      const sk = payload?.snooze_key || `asrx_modvpn_snooze_${payload?.module || 'all'}`;
      try {
        const until = Number(window.localStorage.getItem(sk) || '0');
        if (until > Date.now()) return;
      } catch {
        // ignore storage errors
      }
      const modKey = payload?.module as ModuleVpnKey;
      const targetMode = (payload?.suggested_mode === 'vpn' || payload?.suggested_mode === 'direct'
        ? payload.suggested_mode
        : 'auto') as ModuleVpnMode;
      const switchLabel =
        targetMode === 'vpn'
          ? 'Включить VPN'
          : targetMode === 'direct'
            ? 'Переключить на прямое'
            : 'Режим «Авто»';
      showPopupToast(
        payload?.message || 'Проверьте маршрут VPN/прямое соединение для текущей вкладки.',
        {
          level: 'warn',
          module: payload?.module_label || 'VPN',
          title: payload?.title || 'Проблема маршрута вкладки',
          openVpn: true,
          snoozeKey: sk,
          forcePopup: true,
          switchAction: modKey
            ? {
                label: switchLabel,
                onClick: () => {
                  void parityBridge
                    .setModuleVpnMode(modKey, targetMode)
                    .then((updated) => {
                      notifyModuleVpnRoutesChanged(updated);
                      logUiAction(
                        'VPN-маршрут',
                        'ok',
                        `Быстрое переключение: ${payload?.module_label || modKey}`,
                        `→ ${switchLabel}`
                      );
                      pushToast(`${payload?.module_label || modKey}: ${switchLabel}`);
                    })
                    .catch((err) => {
                      pushToast(`Ошибка переключения: ${err instanceof Error ? err.message : String(err)}`);
                    });
                },
              }
            : undefined,
        }
      );
    });
    const unsubNotifications = tauriBridge.subscribeNotifications((ntf: AppNotificationItem) => {
      if (seenNotificationIdsRef.current.has(ntf.id)) return;
      seenNotificationIdsRef.current.add(ntf.id);
      const saved = appendNotificationItem({
        id: ntf.id,
        module: ntf.module,
        level: ntf.level,
        title: ntf.title,
        message: ntf.message,
        timestamp_ms: ntf.timestamp_ms,
        important: true,
      });
      const prefs = loadNotificationPrefs();
      const isVpn = saved.module === 'VPN' || saved.module === 'Tor';
      if (prefs.show_popups && (prefs.vpn_alerts || !isVpn)) {
        showPopupToast(saved.message, {
          level: saved.level,
          module: saved.module,
          title: saved.title,
          openNotifications: true,
        });
      }
    });
    const unsubVpnState = tauriBridge.subscribeVpnStateChanged(() => {
      void modulesExtBridge
        .loadVpnConfig()
        .then((vpnCfg) => {
          if (!alive || !vpnCfg) return;
          setWinProxyPorts({
            awg: vpnCfg.local_socks_port || 10808,
            tor: vpnCfg.tor?.local_socks_port || 10809,
          });
          setWinProxyEnabled(Boolean(vpnCfg.sys_proxy_enabled));
        })
        .catch(() => undefined);
    });
    const unsubWebviewSleep = tauriBridge.subscribeWebviewSleep((sleeping) => {
      const next = Boolean(sleeping);
      document.documentElement.classList.toggle('asrx-webview-sleeping', next);
      window.dispatchEvent(new CustomEvent('asrx:webview-sleep', { detail: { sleeping: next } }));
    });
    return () => {
      alive = false;
      unsubTrace();
      unsubTel();
      unsubLibreGet();
      unsubBrowserFallback();
      unsubYoutubeBot();
      unsubMediaPos();
      unsubModuleVpn();
      unsubNotifications();
      unsubVpnState();
      unsubWebviewSleep();
      document.documentElement.classList.remove('asrx-webview-sleeping');
      if (undoTimerRef.current !== null) {
        window.clearTimeout(undoTimerRef.current);
      }
    };
  }, [pushToast, showPopupToast]);

  const sessionStartMs = useMemo(() => getSessionStartMs(events), [events]);

  useEffect(() => {
    if (!isTauri) return;
    void tauriBridge
      .listSessionScreenshots(sessionStartMs)
      .then((list) => setSessionShotCount(list.length))
      .catch(() => undefined);
  }, [isTauri, sessionStartMs]);

  useEffect(() => {
    applyDesignToDocument(design);
  }, [design]);

  const refreshPlaylists = useCallback(async () => {
    try {
      const next = await tauriBridge.listPlaylistsState();
      setPlaylistsState(next);
      if (isTauri) {
        const mLinks = await modulesExtBridge.listMusicPlaylistLinks().catch(() => null);
        if (mLinks) setMusicPlaylistLinks(mLinks);
      }
    } catch (err) {
      pushToast(`Ошибка чтения плейлистов (SQLite): ${err instanceof Error ? err.message : String(err)}`);
    }
  }, [isTauri, pushToast]);

  useEffect(() => {
    if (activeTab !== 'music_playlists') return;
    if (selectedMusicPlaylistId && playlistsState.music_playlists.some((p) => p.id === selectedMusicPlaylistId)) {
      return;
    }
    const availableIds = playlistsState.music_playlists.map((p) => p.id);
    if (availableIds.length === 0) return;
    const resolved = resolveStartupPlaylistId('music_playlists', availableIds, SYSTEM_MUSIC_FAVORITES_ID);
    const target = availableIds.includes(resolved) ? resolved : availableIds[0] || '';
    if (target !== selectedMusicPlaylistId) setSelectedMusicPlaylistId(target);
  }, [activeTab, playlistsState.music_playlists, selectedMusicPlaylistId]);

  useEffect(() => {
    if (!isTauri || activeTab !== 'music_playlists') return;
    if (!selectedMusicPlaylistId) {
      setMusicPlaylistTracks([]);
      return;
    }
    let alive = true;
    void modulesExtBridge
      .listMusicPlaylistTracks(selectedMusicPlaylistId)
      .then((rows) => {
        if (alive) setMusicPlaylistTracks(mergeDbStates(rows));
      })
      .catch(() => {
        if (alive) setMusicPlaylistTracks([]);
      });
    return () => {
      alive = false;
    };
  }, [activeTab, isTauri, mergeDbStates, selectedMusicPlaylistId]);

  const refreshRqbit = useCallback(async () => {
    if (!tauriBridge.isTauri()) return;
    const list = mergeDbStates(await tauriBridge.rqbitListTorrents());
    setRqbitRows((prev) =>
      list.map((r) => {
        const old = prev.find((p) => p.id === r.id);
        return old?.poster_url && !r.poster_url
          ? { ...r, poster_url: old.poster_url, kp: r.kp ?? old.kp, imdb: r.imdb ?? old.imdb }
          : r;
      })
    );
  }, [mergeDbStates]);

  const refreshRunningSidecars = useCallback(async () => {
    if (!tauriBridge.isTauri()) return;
    const list = await tauriBridge.getRunningSidecars();
    setRunningSidecars(list.map((s) => s.id));
  }, []);

  useEffect(() => {
    if (!isTauri) return;
    void refreshRunningSidecars();
    const unsubBooted = tauriBridge.subscribeEnginesBooted(() => {
      enginesBootedRef.current = true;
      setEnginesBooted(true);
      void refreshRunningSidecars();
      void parityBridge
        .getLanBridgeStatus()
        .then((st) => {
          if (!st) return;
          setLanBridgeRunning(st.running);
          if (st.lan_ip) setLanInfo({ lanIp: st.lan_ip, port: st.port || 8091 });
        })
        .catch(() => undefined);
    });
    const bootWatchdog = window.setTimeout(() => {
      if (!enginesBootedRef.current) {
        enginesBootedRef.current = true;
        setEnginesBooted(true);
      }
    }, 9500);
    const timer = window.setInterval(() => {
      if (!document.hidden && !document.documentElement.classList.contains('asrx-webview-sleeping')) {
        void refreshRunningSidecars();
      }
    }, 15000);
    return () => {
      window.clearTimeout(bootWatchdog);
      window.clearInterval(timer);
      unsubBooted();
    };
  }, [isTauri, refreshRunningSidecars]);

  // Reload MatriX list as soon as the auto-started engine finishes booting.
  useEffect(() => {
    if (!isTauri) return;
    if (telemetry.online && !prevOnlineRef.current) {
      void tauriBridge.listMatrixTorrents().then((list) => {
        setMediaRows(mergeDbStates(list));
      });
    }
    prevOnlineRef.current = telemetry.online;
  }, [isTauri, telemetry.online]);

  // Refresh MatriX list when returning to Movies from Settings so newly synced/added items stay fresh.
  useEffect(() => {
    if (!isTauri) {
      prevTabRef.current = activeTab;
      return;
    }
    if (prevTabRef.current === 'settings' && activeTab === 'releases' && telemetry.online) {
      void tauriBridge.listMatrixTorrents().then((list) => {
        setMediaRows(mergeDbStates(list));
      });
    }
    prevTabRef.current = activeTab;
  }, [isTauri, activeTab, telemetry.online]);

  // Retry missing posters automatically once AWG/Tor comes online after boot.
  useEffect(() => {
    if (!isTauri) return;
    const proxyUp =
      telemetry.awg_mode === 'on' ||
      telemetry.tor_on ||
      runningSidecars.includes('amnezia_box') ||
      runningSidecars.includes('tor');
    if (proxyUp && !enginesBootedRef.current) {
      enginesBootedRef.current = true;
      setEnginesBooted(true);
    }
    if (proxyUp && !prevProxyUpRef.current) {
      const noPosterKeys = new Set<string>();
      for (const r of [...mediaRows, ...searchRows, ...historyRows, ...rqbitRows]) {
        if (!r.poster_url && r.title) {
          noPosterKeys.add(`${r.title.toLowerCase()}|${r.topic_url || ''}`);
        }
      }
      if (noPosterKeys.size > 0) {
        for (const k of noPosterKeys) {
          posterAttemptedRef.current.delete(k);
        }
        setPosterBackfillTick((t) => t + 1);
      }
    }
    prevProxyUpRef.current = proxyUp;
  }, [isTauri, telemetry.awg_mode, telemetry.tor_on, runningSidecars, mediaRows, searchRows, historyRows, rqbitRows]);

  // Persist enriched release metadata/posters/ratings into SQLite `asrx_playlist_meta` (debounced).
  useEffect(() => {
    if (!isTauri || mediaRows.length === 0) return;
    const timer = window.setTimeout(() => {
      const toSave: Array<Parameters<typeof parityBridge.savePlaylistMetaCache>[0][number]> = [];
      for (const r of mediaRows) {
        const h = (r.infohash || '').trim().toLowerCase();
        if (!h || !r.title) continue;
        const hasRich =
          Boolean(r.poster_url) ||
          (r.kp ?? 0) > 0 ||
          (r.imdb ?? 0) > 0 ||
          !isRawMetaDesc(r.description) ||
          Boolean(r.topic_url && r.topic_url.trim()) ||
          Boolean(r.kp_id && r.kp_id > 0) ||
          Boolean(r.imdb_id && r.imdb_id.trim());
        if (!hasRich) continue;
        const rec = buildPlaylistMetaRecord(r, 'matrix_cache');
        if (!rec) continue;
        const merged = mergeSqliteMetaRecord(sqliteMetaCacheRef.current[h], rec);
        const sig = `${merged.poster_url || ''}|${merged.kp ?? ''}|${merged.imdb ?? ''}|${merged.topic_url || ''}|${merged.kp_id ?? ''}|${merged.imdb_id || ''}|${(merged.description || '').slice(0, 60)}`;
        if (playlistMetaSavedSigRef.current.get(h) === sig) continue;
        playlistMetaSavedSigRef.current.set(h, sig);
        sqliteMetaCacheRef.current[h] = merged;
        toSave.push(merged);
      }
      if (toSave.length > 0) {
        void parityBridge.savePlaylistMetaCache(toSave).catch(() => undefined);
      }
    }, 1500);
    return () => window.clearTimeout(timer);
  }, [isTauri, mediaRows]);

  // Real clipboard monitor (checks on window focus + 12s while focused; zero idle CPU/log spam).
  useEffect(() => {
    if (!clipboardMonitor || !isTauri) return;
    let active = true;
    let inFlight = false;
    const poll = async (forceFocusCheck = false) => {
      if (inFlight || document.hidden || document.documentElement.classList.contains('asrx-webview-sleeping')) return;
      if (!forceFocusCheck && !document.hasFocus()) return;
      inFlight = true;
      try {
        const raw = (await tauriBridge.readClipboardText()).trim();
        if (!active || !raw || raw === lastSeenClipRef.current) return;
        if (/^magnet:\?xt=urn:btih:/i.test(raw) || /^[0-9a-f]{40}$/i.test(raw)) {
          lastSeenClipRef.current = raw;
          const link = /^magnet:/i.test(raw) ? raw : `magnet:?xt=urn:btih:${raw}`;
          setSearchTabQuery(raw);
          pushToast('В буфере найдена magnet-ссылка — нажмите «+ Добавить»');
          if (activeTab === 'releases') {
            try {
              const cat = releasePlaylist === 'Все' ? SYSTEM_FAVORITES_NAME : releasePlaylist;
              const created = await tauriBridge.addMatrixTorrent({ link, category: cat });
              if (!active) return;
              setMediaRows((prev) => [created, ...prev.filter((r) => r.id !== created.id)]);
              setSelectedId(created.id);
              await assignRowToPlaylistByNameRef.current(created.infohash, cat);
              clearSearchAfterTorrentAddRef.current();
              pushToast(`Автодобавлено из буфера: ${created.title}`);
            } catch (err) {
              pushToast(`Буфер: ошибка добавления (${err instanceof Error ? err.message : String(err)})`);
            }
          }
        }
      } finally {
        inFlight = false;
      }
    };
    const onFocus = () => {
      void poll(true);
    };
    const id = window.setInterval(() => {
      void poll(false);
    }, 12000);
    window.addEventListener('focus', onFocus);
    return () => {
      active = false;
      window.clearInterval(id);
      window.removeEventListener('focus', onFocus);
    };
  }, [activeTab, clipboardMonitor, isTauri, pushToast, releasePlaylist]);

  useEffect(() => {
    if (!isTauri || activeTab !== 'offline_downloads') return;
    void refreshRqbit();
    const timer = window.setInterval(() => {
      if (document.hidden || document.documentElement.classList.contains('asrx-webview-sleeping')) return;
      void refreshRqbit();
    }, 8000);
    return () => window.clearInterval(timer);
  }, [isTauri, activeTab, refreshRqbit]);

  // Auto-load Music charts / fallback wave when opening Music tab with an empty list.
  useEffect(() => {
    const onMusicTab = activeTab === 'my_wave' || activeTab === 'music' || activeTab === 'my_wave_sub';
    if (!onMusicTab) {
      if (musicRows.length === 0) musicAutoTriedRef.current = false;
      return;
    }
    if (!isTauri || musicRows.length > 0 || waveBusy || musicAutoTriedRef.current) {
      return;
    }
    musicAutoTriedRef.current = true;
    let alive = true;
    const chartsT0 = performance.now();
    setWaveBusy(true);
    void modulesExtBridge
      .fetchMusicCharts(35)
      .then((rows) => {
        if (!alive) return;
        recordUiBootPhase('charts', performance.now() - chartsT0);
        const merged = mergeDbStates(rows);
        if (merged.length > 0) {
          setMusicRows(merged);
          setSelectedId((prev) => prev || merged[0].id);
        } else {
          pushToast('Треки не найдены — проверьте интернет или включите AWG/Tor');
        }
      })
      .catch((err) => {
        if (alive) {
          pushToast(`Музыка недоступна: ${err instanceof Error ? err.message : String(err)}`);
        }
      })
      .finally(() => {
        if (alive) setWaveBusy(false);
      });
    return () => {
      alive = false;
    };
  }, [activeTab, isTauri, mergeDbStates, musicRows.length, pushToast, waveBusy]);

  // Auto-load RuTor Top24 when opening Search/Top if list is empty (guarded against retry loops).
  useEffect(() => {
    if (
      (activeTab !== 'search_and_top' && activeTab !== 'top') ||
      searchRows.length > 0 ||
      searchBusy ||
      top24InFlightRef.current ||
      top24AttemptedRef.current ||
      searchFeedMode !== 'top24'
    ) {
      return;
    }
    let alive = true;
    top24InFlightRef.current = true;
    top24AttemptedRef.current = true;
    const topT0 = performance.now();
    setSearchBusy(true);
    void tauriBridge
      .fetchTop24('24h')
      .then((rows) => {
        if (alive && rows.length > 0) setSearchRows(mergeDbStates(rows));
      })
      .catch((err) => {
        if (alive) {
          pushToast(`Топ RuTor: ${err instanceof Error ? err.message : String(err)}`);
        }
      })
      .finally(() => {
        recordUiBootPhase('top24', performance.now() - topT0);
        top24InFlightRef.current = false;
        if (alive) setSearchBusy(false);
      });
    return () => {
      alive = false;
    };
  }, [activeTab, searchRows.length, searchBusy, searchFeedMode, mergeDbStates, pushToast]);

  // Background poster & rating loader for Releases and Search table rows (uses 14-day disk cache).
  useEffect(() => {
    let alive = true;
    void metadataBridge.loadConfig().then((c) => {
      if (alive) setMetaCfg(c);
    });
    const onCfg = (e: Event) => {
      const detail = (e as CustomEvent<MetadataSettingsConfig>).detail;
      if (detail) setMetaCfg(detail);
    };
    const onBackfill = () => {
      posterAttemptedRef.current.clear();
      setPosterBackfillTick((t) => t + 1);
    };
    const onSearchMetaCleared = () => {
      searchMetaCacheRef.current = {};
      searchMetaTitleMapRef.current.clear();
    };
    window.addEventListener('asrx:meta-settings-changed', onCfg);
    window.addEventListener('asrx:meta-backfill-missing', onBackfill);
    window.addEventListener('asrx:search-meta-cleared', onSearchMetaCleared);
    return () => {
      alive = false;
      window.removeEventListener('asrx:meta-settings-changed', onCfg);
      window.removeEventListener('asrx:meta-backfill-missing', onBackfill);
      window.removeEventListener('asrx:search-meta-cleared', onSearchMetaCleared);
    };
  }, []);

  useEffect(() => {
    let alive = true;
    void modulesBridge.loadSearch().then((sc) => {
      if (!alive) return;
      setShowSearchInspector(sc.show_search_inspector ?? true);
      setSearchUxCfg({ ...DEFAULT_SEARCH_SETTINGS, ...sc });
    });
    const onSearchCfg = (e: Event) => {
      const detail = (e as CustomEvent<Partial<SearchSettingsConfig>>).detail;
      if (!detail || typeof detail !== 'object') return;
      if (typeof detail.show_search_inspector === 'boolean') {
        setShowSearchInspector(detail.show_search_inspector);
      }
      setSearchUxCfg((prev) => ({ ...prev, ...detail }));
    };
    window.addEventListener('asrx:search-settings-changed', onSearchCfg);
    return () => {
      alive = false;
      window.removeEventListener('asrx:search-settings-changed', onSearchCfg);
    };
  }, []);

  useEffect(() => {
    const onCheckSeries = () => {
      if (!isTauri) {
        pushToast('Проверка новых серий доступна в Tauri v2');
        return;
      }
      const series = mediaRows.filter((r) => r.type === 'Сериал' && r.title).slice(0, 5);
      if (series.length === 0) {
        pushToast('В «Раздачах» пока нет сохранённых сериалов');
        return;
      }
      void Promise.all(
        series.map(async (s) => {
          const hits = await tauriBridge.searchTorrents(s.title).catch(() => []);
          const fresh = hits.filter((h) => h.date_ts > s.date_ts && h.infohash !== s.infohash).length;
          return { title: s.title, fresh, total: hits.length };
        })
      ).then((results) => {
        const updated = results.filter((r) => r.fresh > 0);
        if (updated.length > 0) {
          pushToast(`Найдены свежие раздачи серий: ${updated.map((u) => `${u.title} (+${u.fresh})`).join(', ')}`);
        } else {
          pushToast(`Проверено сериалов: ${results.length} — более свежих раздач не найдено`);
        }
      });
    };
    window.addEventListener('asrx:check-series-updates', onCheckSeries);
    return () => window.removeEventListener('asrx:check-series-updates', onCheckSeries);
  }, [isTauri, mediaRows, pushToast]);

  const favoritesPool = useMemo(() => {
    const seen = new Set<string>();
    const out: MediaRow[] = [];
    for (const r of [...mediaRows, ...searchRows, ...historyRows]) {
      if (!r.in_lib) continue;
      const key = (r.infohash || r.id).toLowerCase();
      if (seen.has(key)) continue;
      seen.add(key);
      out.push(r);
    }
    return out;
  }, [historyRows, mediaRows, searchRows]);

  const unifiedReleasePool = useMemo<MediaRow[]>(() => {
    void sqliteMetaVersion;
    return buildUnifiedReleasesPool(
      mediaRows,
      playlistsState,
      playlistMetaCache,
      sqliteMetaCacheRef.current
    );
  }, [mediaRows, playlistMetaCache, playlistsState, sqliteMetaVersion]);

  useEffect(() => {
    if (!isTauri || !metaCfg.auto_fetch || !enginesBooted) return;
    const devProf = layout.active_device_profile;
    const isRel = activeTab === 'releases';
    const isRelFeed = isRel && Boolean(inlineTabFeed.releases);
    const isSrch = activeTab === 'search_and_top' || activeTab === 'search' || activeTab === 'top';
    const isDl = activeTab === 'offline_downloads';
    const isHist = activeTab === 'history';
    const isFav = activeTab === 'favorites';
    if (!isRel && !isSrch && !isDl && !isHist && !isFav) return;
    if (isSrch && (searchPreset !== 'movies' || metaCfg.search_preview_scope === 'selected_only')) return;
    if (isRelFeed && metaCfg.search_preview_scope === 'selected_only') return;
    const activeRelPl =
      isRel && !isRelFeed && releasePlaylist !== 'Все'
        ? playlistsState.playlists.find((p) => p.name === releasePlaylist) || null
        : null;
    const activeRelPlSet = activeRelPl
      ? new Set((playlistsState.links[activeRelPl.id] || []).map((h) => h.trim().toLowerCase()))
      : null;
    const list = isRel
      ? isRelFeed
        ? inlineTabFeed.releases!.rows
        : activeRelPlSet
          ? unifiedReleasePool.filter((r) => activeRelPlSet.has((r.infohash || '').trim().toLowerCase()))
          : unifiedReleasePool
      : isSrch
        ? searchRows
        : isDl
          ? rqbitRows
          : isHist
            ? historyRows
            : favoritesPool;
    const isHexPlaceholder = (t: string) => /^[0-9a-f]{10,}…$/i.test(t.trim());
    const attemptKey = metaAttemptKey;
    const skipTypes = new Set(['Трек', 'Альбом', 'Игра', 'Софт', 'Файл', 'Книга', 'Журнал']);
    const isNonVideoTitle = (t: string) =>
      /(?:\s|\(|\[|\.)(?:pdf|djvu|epub|fb2|mobi|cbr|cbz)(?:\)|\]|\b)/i.test(t) ||
      /\bжурнал\b/i.test(t);
    const isRawSourceDesc = isRawMetaDesc;
    const metaCheckState = (r: MediaRow): 'need' | 'cached_skip' | 'sufficient_skip' | 'ok' => {
      if (skipTypes.has(r.type) || !r.title || isHexPlaceholder(r.title) || isNonVideoTitle(r.raw_name || r.title)) return 'ok';
      const k = attemptKey(r);
      if (posterInFlightRef.current.has(k) || posterAttemptedRef.current.has(k)) return 'ok';
      if (forceMetaKeysRef.current.has(k)) return 'need';
      const missingDesc = isRawSourceDesc(r.description);
      const hasPosterAndDesc = Boolean(r.poster_url) && !missingDesc;
      if (metaCfg.queue_skip_ratings_if_poster_desc && hasPosterAndDesc) return 'ok';
      const isSufficient = Boolean(r.poster_url) && (r.kp != null || r.imdb != null);
      if (isSufficient) {
        if (!missingDesc) return 'ok';
        return isMetaCheckedRecently(k, META_DESC_ONLY_TTL_MS) ? 'sufficient_skip' : 'need';
      }
      const neitherPosterNorDesc = !r.poster_url && missingDesc;
      const ttl = neitherPosterNorDesc
        ? getMetaMissRetryTtlMs(k)
        : META_DESC_ONLY_TTL_MS;
      return isMetaCheckedRecently(k, ttl) ? 'cached_skip' : 'need';
    };
    const needsMeta = (r: MediaRow) => metaCheckState(r) === 'need';

    const followSort = metaCfg.follow_table_sort ?? true;
    const rawPriority = visibleRowsRef.current.length > 0 ? visibleRowsRef.current : list;
    const isManualLibOrder = isRel && !isRelFeed && releaseSort === 'manual';
    const plMatch =
      isRel && !isRelFeed && releasePlaylist !== 'Все'
        ? playlistsState.playlists.find((p) => p.name === releasePlaylist) || null
        : null;
    const scopeKeyNow = isRelFeed
      ? 'releases::feed'
      : plMatch
        ? `releases::pl:${plMatch.id}`
        : activeTab;
    const currentSortStack =
      tableStore.perTab[scopeKeyNow]?.sortStack ??
      (isRelFeed
        ? [{ colId: releasesFeedSort === 'name' ? 'title' : releasesFeedSort === 'new' || releasesFeedSort === 'date' ? 'added_at' : releasesFeedSort || 'seeds', desc: releasesFeedSort !== 'name' }]
        : plMatch
          ? tableStore.perTab.releases?.sortStack
          : undefined) ??
      tableStore.perTab[activeTab]?.sortStack ??
      [];
    const sortedPriority =
      followSort && !isManualLibOrder && currentSortStack.length > 0
        ? sortMediaRows(rawPriority, currentSortStack)
        : rawPriority;

    const seenKeys = new Set<string>();
    const pending: MediaRow[] = [];
    let skippedCacheCount = 0;
    let skippedSufficientCount = 0;
    const batchLimit = isRelFeed && metaCfg.search_preview_scope === 'all_matching' ? 24 : 18;
    const pushIfNeeded = (r: MediaRow) => {
      const k = attemptKey(r);
      if (seenKeys.has(k)) return;
      seenKeys.add(k);
      const st = metaCheckState(r);
      if (st === 'need') pending.push(r);
      else if (st === 'cached_skip') skippedCacheCount += 1;
      else if (st === 'sufficient_skip') skippedSufficientCount += 1;
    };
    // Always prioritize currently selected row first
    const selNow = selectedId ? list.find((r) => r.id === selectedId) : undefined;
    if (selNow) pushIfNeeded(selNow);
    for (const r of sortedPriority) {
      if (pending.length >= batchLimit) break;
      pushIfNeeded(r);
    }
    for (const r of list) {
      if (pending.length >= batchLimit) break;
      pushIfNeeded(r);
    }
    const screenSample = sortedPriority.length > 0 ? sortedPriority.slice(0, 12) : list.slice(0, 12);
    const missingDescOnScreen = screenSample.filter((r) => isRawSourceDesc(r.description)).length;
    const sortTag = isManualLibOrder
      ? 'manual'
      : currentSortStack[0]
        ? `${currentSortStack[0].colId}:${currentSortStack[0].desc ? 'desc' : 'asc'}`
        : 'raw';
    const qSig = `${devProf}|${activeTab}|${isRelFeed ? inlineTabFeed.releases?.mode : 'lib'}|${sortTag}|${pending.length}|${skippedCacheCount}|${skippedSufficientCount}|${missingDescOnScreen}`;
    if ((pending.length > 0 || missingDescOnScreen > 0) && metaQueueLogSigRef.current !== qSig) {
      metaQueueLogSigRef.current = qSig;
      logUiAction(
        'Рейтинги',
        'ok',
        'Очередь метаданных',
        `источник=${isRelFeed ? `Топ/Поиск(${inlineTabFeed.releases?.mode})` : 'библиотека'} · сорт=${sortTag} · профиль=${devProf} · всего=${list.length} · в_очереди=${pending.length} · без_описания=${missingDescOnScreen} · пропущено_кэшем=${skippedCacheCount} · достаточно_7д=${skippedSufficientCount}`
      );
    }
    if (pending.length === 0) return;

    const myGen = ++metaQueueGenRef.current;
    let nextTimer: number | null = null;
    const queue = [...pending];
    const cfgConc = Math.max(1, Math.min(2, Number(metaCfg.meta_concurrency) || 2));
    const concurrency = Math.min(cfgConc, queue.length);

    const resolveEffectiveYear = (
      currentYear: number,
      rawName: string | undefined,
      title: string,
      metaYear: number | null | undefined
    ): number => {
      if (!metaYear || metaYear <= 1900) return currentYear;
      if (currentYear <= 1900) return metaYear;
      if (currentYear === 2025 && metaYear !== 2025) {
        const hay = `${rawName || ''} ${title || ''}`;
        if (!/(?:^|[^\d])2025(?:[^\d]|$)/.test(hay)) return metaYear;
      }
      return currentYear;
    };

    const applySingleResult = (
      orig: MediaRow,
      res: Awaited<ReturnType<typeof metadataBridge.resolveMediaMetadata>>,
      forceOverwrite = false
    ) => {
      if (unmountedRef.current || myGen !== metaQueueGenRef.current || !res) return;
      const resDesc = (res.description || '').trim();
      const apply = (prev: MediaRow[]) =>
        prev.map((row) => {
          if (row.id !== orig.id && !isSameTitleAndYear(row, orig)) return row;
          const nextPoster = forceOverwrite ? (res.poster_url || row.poster_url || undefined) : (row.poster_url || res.poster_url || undefined);
          const nextImdbId = forceOverwrite ? (res.imdb_id || row.imdb_id || undefined) : (row.imdb_id || res.imdb_id || undefined);
          const nextKpId = forceOverwrite ? (res.kp_id || row.kp_id || undefined) : (row.kp_id || res.kp_id || undefined);
          const nextTopicUrl = forceOverwrite ? (res.topic_url || row.topic_url || undefined) : (row.topic_url || res.topic_url || undefined);
          const nextKp = forceOverwrite ? (res.kp_rating ?? row.kp ?? null) : (row.kp ?? res.kp_rating ?? null);
          const nextImdb = forceOverwrite ? (res.imdb_rating ?? row.imdb ?? null) : (row.imdb ?? res.imdb_rating ?? null);
          const nextYear = forceOverwrite && res.year && res.year > 1900 ? res.year : resolveEffectiveYear(row.year, row.raw_name, row.title, res.year);
          const nextDescription =
            resDesc && (forceOverwrite || isRawSourceDesc(row.description)) ? resDesc : row.description;
          if (
            nextPoster === row.poster_url &&
            nextImdbId === row.imdb_id &&
            nextKpId === row.kp_id &&
            nextTopicUrl === row.topic_url &&
            nextKp === row.kp &&
            nextImdb === row.imdb &&
            nextYear === row.year &&
            nextDescription === row.description
          ) {
            return row;
          }
          return {
            ...row,
            poster_url: nextPoster,
            imdb_id: nextImdbId,
            kp_id: nextKpId,
            topic_url: nextTopicUrl,
            kp: nextKp,
            imdb: nextImdb,
            year: nextYear,
            description: nextDescription,
          };
        });
      const buildMergedForCache = (): MediaRow => ({
        ...orig,
        poster_url: forceOverwrite
          ? res.poster_url || orig.poster_url || undefined
          : orig.poster_url || res.poster_url || undefined,
        imdb_id: forceOverwrite
          ? res.imdb_id || orig.imdb_id || undefined
          : orig.imdb_id || res.imdb_id || undefined,
        kp_id: forceOverwrite
          ? res.kp_id || orig.kp_id || undefined
          : orig.kp_id || res.kp_id || undefined,
        topic_url: forceOverwrite
          ? res.topic_url || orig.topic_url || undefined
          : orig.topic_url || res.topic_url || undefined,
        kp: forceOverwrite ? res.kp_rating ?? orig.kp ?? null : orig.kp ?? res.kp_rating ?? null,
        imdb: forceOverwrite ? res.imdb_rating ?? orig.imdb ?? null : orig.imdb ?? res.imdb_rating ?? null,
        year:
          forceOverwrite && res.year && res.year > 1900
            ? res.year
            : resolveEffectiveYear(orig.year, orig.raw_name, orig.title, res.year),
        description:
          resDesc && (forceOverwrite || isRawSourceDesc(orig.description))
            ? resDesc
            : orig.description,
      });
      if (isRelFeed) {
        setInlineTabFeed((prev) =>
          prev.releases
            ? { ...prev, releases: { ...prev.releases, rows: apply(prev.releases.rows) } }
            : prev
        );
        setMediaRows(apply);
        saveSearchMetaFromRow(buildMergedForCache(), forceOverwrite ? 'search_force' : 'search_feed');
      } else if (isRel) {
        setMediaRows(apply);
        const updated = buildMergedForCache();
        const metaRec = buildPlaylistMetaRecord(updated, forceOverwrite ? 'meta_force_refresh' : 'meta_backfill');
        if (metaRec) {
          const mergedMeta = mergeSqliteMetaRecord(sqliteMetaCacheRef.current[metaRec.infohash], metaRec);
          sqliteMetaCacheRef.current[mergedMeta.infohash] = mergedMeta;
          playlistMetaSavedSigRef.current.set(
            mergedMeta.infohash,
            `${mergedMeta.poster_url || ''}|${mergedMeta.kp ?? ''}|${mergedMeta.imdb ?? ''}|${mergedMeta.topic_url || ''}|${mergedMeta.kp_id ?? ''}|${mergedMeta.imdb_id || ''}|${(mergedMeta.description || '').slice(0, 60)}`
          );
          void tauriBridge.savePlaylistMetaEntry(mergedMeta);
        }
        setPlaylistMetaCache((prev) => updatePlaylistMetaCache(prev, [updated]));
      } else if (isSrch) {
        setSearchRows(apply);
        saveSearchMetaFromRow(buildMergedForCache(), forceOverwrite ? 'search_force' : 'search_tab');
      } else if (isDl) {
        setRqbitRows(apply);
      } else if (isHist) {
        setHistoryRows(apply);
        setMediaRows(apply);
      } else {
        setMediaRows(apply);
        setSearchRows(apply);
        setHistoryRows(apply);
      }
    };

    const batchStats = { total: 0, withKp: 0, withImdb: 0, withPoster: 0, withDesc: 0, empty: 0 };
    const workers = Array.from({ length: concurrency }, async () => {
      while (!unmountedRef.current && myGen === metaQueueGenRef.current && activeTabRef.current !== 'settings') {
        const item = queue.shift();
        if (!item) break;
        const k = attemptKey(item);
        const forceThis = forceMetaKeysRef.current.has(k);
        if (posterInFlightRef.current.has(k) || posterAttemptedRef.current.has(k)) continue;
        posterInFlightRef.current.add(k);
        try {
          const topicMatch = item.description?.match(/https?:\/\/[^\s()]*rutor[^\s()]*\/torrent\/\d+[^\s()]*/i);
          const topicUrl = item.topic_url || (topicMatch ? topicMatch[0] : null);
          const res = await metadataBridge.resolveMediaMetadata(
            item.raw_name || item.title,
            item.year > 1900 ? item.year : null,
            isLikelySeriesRow(item),
            forceThis,
            item.infohash,
            topicUrl
          );
          batchStats.total += 1;
          if (!res) {
            batchStats.empty += 1;
          } else {
            if (res.kp_rating != null || item.kp != null) batchStats.withKp += 1;
            if (res.imdb_rating != null || item.imdb != null) batchStats.withImdb += 1;
            if (res.poster_url || item.poster_url) batchStats.withPoster += 1;
            if ((res.description || '').trim().length > 0) batchStats.withDesc += 1;
          }
          forceMetaKeysRef.current.delete(k);
          posterAttemptedRef.current.add(k);
          const hasPoster = Boolean(res?.poster_url || item.poster_url);
          const hasAnyRating =
            res?.kp_rating != null || item.kp != null || res?.imdb_rating != null || item.imdb != null;
          const hasDesc = Boolean((res?.description || '').trim());
          const diagLow = (res?.diag || '').toLowerCase();
          const isTransient =
            diagLow.includes('cooldown_429') ||
            diagLow.includes('http 429') ||
            diagLow.includes('error sending request') ||
            diagLow.includes('timed out') ||
            diagLow.includes('waf_202') ||
            diagLow.includes('waf_cooldown');
          if (hasPoster || hasAnyRating || hasDesc || !isTransient) {
            markMetaCheckedResult(
              k,
              hasPoster && hasAnyRating ? 'ok' : hasPoster || hasAnyRating || hasDesc ? 'partial' : 'miss'
            );
          }
          applySingleResult(item, res, forceThis);
        } catch {
          batchStats.total += 1;
          batchStats.empty += 1;
          forceMetaKeysRef.current.delete(k);
          posterAttemptedRef.current.add(k);
        } finally {
          posterInFlightRef.current.delete(k);
        }
      }
    });

    void Promise.all(workers).then(() => {
      if (unmountedRef.current || myGen !== metaQueueGenRef.current) return;
      if (batchStats.total > 0) {
        logUiAction(
          'Рейтинги',
          batchStats.empty === batchStats.total ? 'warn' : 'ok',
          'Итог метаданных',
          `Обработано ${batchStats.total}: КП ${batchStats.withKp}, IMDb ${batchStats.withImdb}, постеры ${batchStats.withPoster}, описания ${batchStats.withDesc}, пусто ${batchStats.empty}`,
          { source: 'MetaQueue' }
        );
      }
      const hasMore = posterAttemptedRef.current.size < 1200 && list.some(needsMeta);
      if (hasMore) {
        nextTimer = window.setTimeout(() => {
          if (!unmountedRef.current && myGen === metaQueueGenRef.current) {
            setPosterBackfillTick((t) => t + 1);
          }
        }, 60);
      }
    });

    return () => {
      if (metaQueueGenRef.current === myGen) {
        metaQueueGenRef.current += 1;
      }
      if (nextTimer !== null) window.clearTimeout(nextTimer);
    };
  }, [
    isTauri,
    activeTab,
    searchPreset,
    mediaRows.length,
    searchRows.length,
    rqbitRows.length,
    historyRows.length,
    favoritesPool.length,
    inlineTabFeed.releases?.mode,
    inlineTabFeed.releases?.query,
    inlineTabFeed.releases?.rows.length,
    releasesFeedSort,
    releaseSort,
    tableStore.perTab,
    playlistsState.playlists,
    selectedId,
    metaCfg.auto_fetch,
    metaCfg.search_preview_scope,
    metaCfg.follow_table_sort,
    metaCfg.meta_concurrency,
    metaCfg.queue_skip_ratings_if_poster_desc,
    metaCfg.meta_cache_ttl_days,
    posterBackfillTick,
    unifiedReleasePool.length,
    releasePlaylist,
    layout.active_device_profile,
    enginesBooted,
  ]);

  useEffect(() => {
    if (mediaRows.length === 0 && searchRows.length === 0) return;
    setPlaylistMetaCache((prev) => {
      const next = updatePlaylistMetaCache(prev, mediaRows);
      return searchRows.length > 0 ? updatePlaylistMetaCache(next, searchRows) : next;
    });
  }, [mediaRows, searchRows]);

  const patchLampaTvPrefs = useCallback((patch: Partial<LampaTvPrefs>) => {
    setLampaTvPrefs((prev) => {
      const next: LampaTvPrefs = {
        ...prev,
        ...patch,
        playlist_sort_dirs: patch.playlist_sort_dirs
          ? { ...prev.playlist_sort_dirs, ...patch.playlist_sort_dirs }
          : prev.playlist_sort_dirs,
      };
      void parityBridge.saveLampaTvPrefs(next);
      window.dispatchEvent(new CustomEvent('asrx:lampa-prefs-changed', { detail: next }));
      return next;
    });
  }, []);

  const handleChangeReleasePlaylist = useCallback(
    (name: string) => {
      setCheckedIds(new Set());
      setReleasePlaylist(name);
      try {
        window.localStorage.setItem('asrx_release_playlist_v1', name);
      } catch {
        // ignore storage errors
      }
      const resolvedPl = playlistsState.playlists.find((p) => p.name === name);
      setLastUsedTabPlaylist(
        'releases',
        name === 'Все' ? 'all' : resolvedPl?.id || name
      );
      if (name === 'Все') {
        const libTop = tableStoreRef.current.perTab.releases?.sortStack?.[0];
        const mapped = mapTableColToLampaSort(libTop?.colId, libTop?.desc ?? true, false);
        setReleaseSort(mapped.fallback ? '' : mapped.mode);
        patchLampaTvPrefs({
          lampa_sort_col: mapped.mode,
          lampa_sort_desc: mapped.desc,
        });
        setTableStore((prev) => {
          if (prev.activeReleasePlaylist === 'Все') return prev;
          const nextStore: PerTabTableStore = { ...prev, activeReleasePlaylist: 'Все' };
          tableStoreRef.current = nextStore;
          void tauriBridge.saveTableTabs(nextStore);
          return nextStore;
        });
      } else {
        const pl = resolvedPl;
        const mode = pl?.sort_mode || 'new';
        const scopeKey = pl ? `releases::pl:${pl.id}` : '';
        const savedCfg = scopeKey ? tableStoreRef.current.perTab[scopeKey] : undefined;
        if (savedCfg && savedCfg.sortStack.length > 0 && mode !== 'manual') {
          const topCol = savedCfg.sortStack[0]?.colId;
          const topDesc = savedCfg.sortStack[0]?.desc ?? true;
          setReleaseSort(sortColToReleaseMode(topCol));
          if (pl) {
            const mapped = mapTableColToLampaSort(topCol, topDesc, false);
            if (pl.sort_mode !== mapped.mode) {
              setPlaylistsState((prev) => ({
                ...prev,
                playlists: prev.playlists.map((p) =>
                  p.id === pl.id ? { ...p, sort_mode: mapped.mode } : p
                ),
              }));
              void tauriBridge.setPlaylistSortMode(pl.id, mapped.mode).then(() => refreshPlaylists()).catch(() => undefined);
            }
            if (lampaTvPrefs.playlist_sort_dirs[pl.id] !== mapped.desc) {
              patchLampaTvPrefs({
                playlist_sort_dirs: {
                  ...lampaTvPrefs.playlist_sort_dirs,
                  [pl.id]: mapped.desc,
                },
              });
            }
          }
        } else {
          setReleaseSort(mode);
        }
        setTableStore((prev) => {
          if (pl && mode !== 'manual') {
            const existingCfg = prev.perTab[scopeKey];
            if (existingCfg && existingCfg.sortStack.length > 0) {
              if (prev.activeReleasePlaylist === name) return prev;
              const nextStore: PerTabTableStore = { ...prev, activeReleasePlaylist: name };
              tableStoreRef.current = nextStore;
              void tauriBridge.saveTableTabs(nextStore);
              return nextStore;
            }
            const mappedCol =
              mode === 'name'
                ? 'title'
                : mode === 'new' || mode === 'date'
                  ? 'added_at'
                  : mode;
            const desc = lampaTvPrefs.playlist_sort_dirs[pl.id] ?? mode !== 'name';
            const baseCfg = prev.perTab.releases || defaultTableV2ForTab('releases');
            const nextStore: PerTabTableStore = {
              ...prev,
              activeReleasePlaylist: name,
              perTab: {
                ...prev.perTab,
                [scopeKey]: { ...baseCfg, sortStack: [{ colId: mappedCol, desc }] },
              },
            };
            tableStoreRef.current = nextStore;
            void tauriBridge.saveTableTabs(nextStore);
            return nextStore;
          }
          if (prev.activeReleasePlaylist === name) return prev;
          const nextStore: PerTabTableStore = { ...prev, activeReleasePlaylist: name };
          tableStoreRef.current = nextStore;
          void tauriBridge.saveTableTabs(nextStore);
          return nextStore;
        });
      }
    },
    [playlistsState.playlists, lampaTvPrefs.playlist_sort_dirs, patchLampaTvPrefs, refreshPlaylists]
  );

  const handleToggleTorrentPlaylist = useCallback(
    (playlistId: string, infohash: string, assigned: boolean) => {
      const h = infohash.trim().toLowerCase();
      setPlaylistsState((prev) => {
        const cur = new Set(prev.links[playlistId] || []);
        if (assigned) cur.add(h);
        else cur.delete(h);
        const nextArr = [...cur];
        return {
          ...prev,
          links: { ...prev.links, [playlistId]: nextArr },
          playlists: prev.playlists.map((p) => (p.id === playlistId ? { ...p, count: nextArr.length } : p)),
        };
      });
      if (playlistId === SYSTEM_FAVORITES_ID && h) {
        dbStatesRef.current[h] = { ...dbStatesRef.current[h], in_lib: assigned };
        setMediaRows((prev) =>
          prev.map((r) => (r.infohash.trim().toLowerCase() === h ? { ...r, in_lib: assigned } : r))
        );
        setSearchRows((prev) =>
          prev.map((r) => (r.infohash.trim().toLowerCase() === h ? { ...r, in_lib: assigned } : r))
        );
        void tauriBridge.toggleMediaFlag(h, 'in_lib', assigned);
      }
      const plName = playlistsState.playlists.find((p) => p.id === playlistId)?.name || playlistId;
      void tauriBridge.toggleTorrentPlaylist(playlistId, h, assigned).catch((err) => {
        pushToast(`Ошибка сохранения плейлиста: ${err instanceof Error ? err.message : String(err)}`);
        void refreshPlaylists();
      });
      pushToast(`Плейлист «${plName}» ${assigned ? 'назначен' : 'снят'}`);
    },
    [playlistsState.playlists, pushToast, refreshPlaylists]
  );

  const refreshTrash = useCallback(async () => {
    try {
      const items = await tauriBridge.listTrashItems();
      setTrashRows(mergeDbStates(Array.isArray(items) ? items : []));
    } catch {
      // ignore trash refresh errors
    }
  }, [mergeDbStates]);

  const sendRowsToTrash = useCallback(
    async (items: MediaRow[], sourceTab: string, playlistId = '') => {
      const payload = items
        .filter((r) => Boolean(r.title))
        .map((r) => ({
          item_key: `${sourceTab}:${(r.infohash || r.id).toLowerCase()}`,
          source_tab: sourceTab,
          playlist_id: playlistId,
          title: r.title,
          infohash: r.infohash || '',
          row: r,
        }));
      if (payload.length === 0) return;
      await tauriBridge.moveToTrash(payload).catch(() => 0);
      await refreshTrash();
    },
    [refreshTrash]
  );

  const handleRestoreTrashKeys = useCallback(
    async (keys: string[]) => {
      if (keys.length === 0) return;
      try {
        const restored = await tauriBridge.restoreTrashItems(keys);
        if (restored.length === 0) return;
        const restoredSet = new Set(restored.map((e) => e.item_key));
        setTrashRows((prev) =>
          prev.filter((r) => !restoredSet.has(r.trash_key || r.id.replace(/^trash-/, '')))
        );
        const needPl = restored.some((e) => Boolean(e.playlist_id));
        const needHist = restored.some((e) => e.source_tab === 'history');
        const needMtx = restored.some(
          (e) =>
            (e.source_tab === 'releases' || e.source_tab === 'offline_downloads') &&
            !e.row?.not_in_matrix
        );
        if (needPl) void refreshPlaylists();
        if (needHist && isTauri) {
          void tauriBridge.listHistoryRows(150).then((rows) => setHistoryRows(mergeDbStates(rows)));
        } else if (needHist && !isTauri) {
          setHistoryRows((prev) => [
            ...restored.filter((e) => e.source_tab === 'history').map((e) => e.row),
            ...prev,
          ]);
        }
        if (needMtx && isTauri) {
          void tauriBridge.listMatrixTorrents().then((rows) => setMediaRows(mergeDbStates(rows)));
        } else if (needMtx && !isTauri) {
          setMediaRows((prev) => [
            ...restored
              .filter((e) => e.source_tab === 'releases' || e.source_tab === 'offline_downloads')
              .map((e) => e.row),
            ...prev,
          ]);
        }
        pushToast(`Восстановлено из корзины: ${restored.length} шт.`);
      } catch (err) {
        pushToast(`Ошибка восстановления: ${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [isTauri, mergeDbStates, pushToast, refreshPlaylists]
  );

  const handleEmptyTrash = useCallback(async () => {
    if (trashRows.length === 0) return;
    if (!window.confirm(`Очистить корзину полностью (${trashRows.length} записей будут удалены навсегда)?`)) {
      return;
    }
    try {
      const removed = await tauriBridge.emptyTrash();
      setTrashRows([]);
      setCheckedIds(new Set());
      pushToast(`Корзина очищена (удалено ${removed})`);
    } catch (err) {
      pushToast(`Ошибка очистки корзины: ${err instanceof Error ? err.message : String(err)}`);
    }
  }, [pushToast, trashRows.length]);

  const handleClearMissingPlaylistRows = useCallback(async () => {
    const activePl = playlistsState.playlists.find((p) => p.name === releasePlaylist);
    if (!activePl) return;
    const hashes = playlistsState.links[activePl.id] || [];
    const live = new Set(mediaRows.map((r) => r.infohash.toLowerCase()));
    const missingHashes = hashes.filter((h) => !live.has(h.toLowerCase()));
    if (missingHashes.length === 0) return;
    const missingRows = mergePlaylistRowsWithMissing(
      [],
      activePl.name,
      missingHashes,
      playlistMetaCache,
      playlistsState.link_dates?.[activePl.id]
    );
    await sendRowsToTrash(missingRows, 'releases', activePl.id);
    const kept = hashes.filter((h) => live.has(h.toLowerCase()));
    setPlaylistsState((prev) => ({
      ...prev,
      links: { ...prev.links, [activePl.id]: kept },
      playlists: prev.playlists.map((p) => (p.id === activePl.id ? { ...p, count: kept.length } : p)),
    }));
    let removed = 0;
    for (const h of missingHashes) {
      try {
        await tauriBridge.toggleTorrentPlaylist(activePl.id, h, false);
        removed += 1;
      } catch {
        // continue cleaning remaining hashes
      }
    }
    await refreshPlaylists();
    pushToast(`Перемещено в корзину ${removed} отсутствующих записей из «${activePl.name}»`);
  }, [mediaRows, playlistMetaCache, playlistsState.link_dates, playlistsState.links, playlistsState.playlists, pushToast, refreshPlaylists, releasePlaylist, sendRowsToTrash]);

  const handleToggleLampaPlaylist = useCallback(
    (playlistId: string) => {
      const isClearing = lampaTvPrefs.lampa_playlist_id === playlistId;
      const nextId = isClearing ? '' : playlistId;
      patchLampaTvPrefs({ lampa_playlist_id: nextId });
      if (nextId) {
        const name = playlistsState.playlists.find((p) => p.id === nextId)?.name || nextId;
        pushToast(`Lampa ТВ теперь получает плейлист «${name}»`);
      } else {
        pushToast('Lampa ТВ теперь получает все раздачи');
      }
    },
    [lampaTvPrefs.lampa_playlist_id, patchLampaTvPrefs, playlistsState.playlists, pushToast]
  );

  const ensureRowInMatrix = useCallback(
    async (row: MediaRow, category: string): Promise<string> => {
      const h = (row.infohash || '').trim().toLowerCase();
      if (!h) throw new Error('У раздачи отсутствует infohash');
      const alreadyInMatrix = mediaRows.some(
        (r) => r.infohash.trim().toLowerCase() === h && !r.not_in_matrix
      );
      if (alreadyInMatrix) return h;

      if (!isTauri) {
        const localRow: MediaRow = {
          ...row,
          not_in_matrix: false,
          status: row.status && row.status !== 'Онлайн' ? row.status : 'В сети',
          in_lib: true,
        };
        setMediaRows((prev) => [localRow, ...prev.filter((x) => x.infohash.trim().toLowerCase() !== h)]);
        return h;
      }

      const isHexPlaceholder =
        /^[0-9a-f]{10,}…$/i.test((row.title || '').trim()) ||
        (row.title || '').trim().toLowerCase() === h;
      const link =
        row.magnet && row.magnet.startsWith('magnet:')
          ? row.magnet
          : `magnet:?xt=urn:btih:${h}`;
      const added = await tauriBridge.addMatrixTorrent({
        link,
        title: isHexPlaceholder ? '' : row.title,
        category,
      });
      const addedHash = (added.infohash || h).trim().toLowerCase();
      setMediaRows((prev) => [
        added,
        ...prev.filter((x) => x.infohash.trim().toLowerCase() !== addedHash),
      ]);
      setSearchRows((prev) =>
        prev.map((x) =>
          x.infohash.trim().toLowerCase() === addedHash
            ? { ...x, files: added.files, in_lib: true }
            : x
        )
      );
      return addedHash;
    },
    [isTauri, mediaRows]
  );

  const playlistMetaCacheRef = useRef(playlistMetaCache);
  playlistMetaCacheRef.current = playlistMetaCache;

  const persistPlaylistMetaSnapshot = useCallback(
    (row: MediaRow, source: string, overrideHash?: string) => {
      const effectiveRow = overrideHash ? { ...row, infohash: overrideHash } : row;
      setPlaylistMetaCache((prev) => updatePlaylistMetaCache(prev, [effectiveRow]));
      const rec = buildPlaylistMetaRecord(effectiveRow, source);
      if (!rec) return;
      const merged = mergeSqliteMetaRecord(sqliteMetaCacheRef.current[rec.infohash], rec);
      sqliteMetaCacheRef.current[merged.infohash] = merged;
      playlistMetaSavedSigRef.current.set(
        merged.infohash,
        `${merged.poster_url || ''}|${merged.kp ?? ''}|${merged.imdb ?? ''}|${merged.topic_url || ''}|${merged.kp_id ?? ''}|${merged.imdb_id || ''}|${(merged.description || '').slice(0, 60)}`
      );
      setSqliteMetaVersion((v) => v + 1);
      if (isTauri) {
        void tauriBridge.savePlaylistMetaEntry(merged);
      }
    },
    [isTauri]
  );

  const runPlaylistRestore = useCallback(
    async (forceAll = false) => {
      if (!isTauri || restoreRunningRef.current) return;
      if (forceAll) restoreAttemptedRef.current.clear();

      const live = new Set<string>();
      for (const r of mediaRowsRef.current) {
        if (r.infohash && !r.not_in_matrix) {
          live.add(r.infohash.trim().toLowerCase());
        }
      }

      const orderedPls = [...playlistsState.playlists].sort((a, b) => {
        if (a.name === releasePlaylist) return -1;
        if (b.name === releasePlaylist) return 1;
        return 0;
      });
      const seen = new Set<string>();
      const queue: { infohash: string; playlist_name: string }[] = [];
      for (const pl of orderedPls) {
        const hashes = playlistsState.links[pl.id] || [];
        for (const h of hashes) {
          const low = h.trim().toLowerCase();
          if (!low || live.has(low) || seen.has(low)) continue;
          if (!forceAll && restoreAttemptedRef.current.has(low)) continue;
          const cached = playlistMetaCacheRef.current[low];
          if (!forceAll && cached && cached.title && !/^[0-9a-f]{10,}…$/i.test(cached.title)) {
            continue;
          }
          seen.add(low);
          queue.push({ infohash: low, playlist_name: pl.name });
        }
      }
      if (queue.length === 0) {
        if (forceAll) {
          pushToast('Все раздачи плейлистов уже имеют метаданные');
        }
        return;
      }

      restoreRunningRef.current = true;
      setRestoreProgress({ active: true, done: 0, total: queue.length });
      let totalResolved = 0;
      let totalPending = 0;
      let totalFailed = 0;

      try {
        for (let i = 0; i < queue.length; i += 6) {
          const chunk = queue.slice(i, i + 6);
          for (const item of chunk) restoreAttemptedRef.current.add(item.infohash);
          const res = await tauriBridge.restoreMissingPlaylistTorrents(chunk);
          totalResolved += res.resolved;
          totalPending += res.pending;
          totalFailed += res.failed;
          if (res.rows.length > 0) {
            const merged = mergeDbStates(res.rows);
            setPlaylistMetaCache((prev) => updatePlaylistMetaCache(prev, merged));
            posterAttemptedRef.current.clear();
            setPosterBackfillTick((t) => t + 1);
          }
          setRestoreProgress({
            active: true,
            done: Math.min(queue.length, i + chunk.length),
            total: queue.length,
          });
        }
        if (forceAll || totalResolved > 0) {
          pushToast(
            `Плейлисты SQLite: обновлено инфо ${totalResolved}, без .torrent ${totalPending}${totalFailed > 0 ? `, ошибок ${totalFailed}` : ''}`
          );
        }
      } catch (err) {
        if (forceAll) {
          pushToast(`Ошибка обновления инфо: ${err instanceof Error ? err.message : String(err)}`);
        }
      } finally {
        restoreRunningRef.current = false;
        setRestoreProgress({ active: false, done: 0, total: 0 });
      }
    },
    [isTauri, mergeDbStates, playlistsState.links, playlistsState.playlists, pushToast, releasePlaylist]
  );

  useEffect(() => {
    const onManualRestore = () => {
      void runPlaylistRestore(true);
    };
    window.addEventListener('asrx:restore-missing-playlist-hashes', onManualRestore);
    return () => window.removeEventListener('asrx:restore-missing-playlist-hashes', onManualRestore);
  }, [runPlaylistRestore]);

  useEffect(() => {
    if (
      !isTauri ||
      !metaCfg.auto_fetch ||
      !metaCfg.auto_restore_playlist_hashes ||
      playlistsState.playlists.length === 0
    ) {
      return;
    }
    const timer = window.setTimeout(() => {
      void runPlaylistRestore(false);
    }, 1500);
    return () => window.clearTimeout(timer);
  }, [
    isTauri,
    metaCfg.auto_fetch,
    metaCfg.auto_restore_playlist_hashes,
    playlistsState.playlists.length,
    releasePlaylist,
    runPlaylistRestore,
  ]);

  const isMusicRow = useCallback((r: MediaRow) => {
    if (isMusicTab(activeTabRef.current)) return true;
    if (r.type === 'Трек') return true;
    const src = (r.source || '').trim();
    return (
      src === 'Hitmotop' ||
      src === 'Deezer Charts' ||
      src === 'Audius' ||
      src === 'Sefon' ||
      src === 'Drivemusic' ||
      src === 'SoundCloud' ||
      src === 'YouTube Music' ||
      src === 'Archive.org' ||
      src === 'Custom'
    );
  }, []);

  const handlePlaylistPickerToggle = useCallback(
    async (playlistId: string, row: MediaRow, assigned: boolean) => {
      if (activeTabRef.current === 'offline_downloads' && !isMusicRow(row)) {
        const dlKey = (row.infohash || row.id || '').trim().toLowerCase();
        if (!dlKey) {
          const msg = 'У загрузки нет идентификатора — нельзя добавить в плейлист';
          pushToast(msg);
          throw new Error(msg);
        }
        const res = toggleLocalTabPlaylistItem('offline_downloads', playlistId, dlKey, assigned, row);
        setDlPlaylistsState(loadLocalTabPlaylists('offline_downloads'));
        const plName = res.playlists.find((p) => p.id === playlistId)?.name || playlistId;
        logUiAction('Офлайн загрузки', 'ok', assigned ? 'Плейлист назначен' : 'Плейлист снят', `${row.title} → ${plName}`);
        pushToast(assigned ? `Добавлено в «${plName}» (Загрузки)` : `Убрано из «${plName}»`);
        return;
      }
      if (isMusicRow(row)) {
        const plName = playlistsState.music_playlists.find((p) => p.id === playlistId)?.name || playlistId;
        const trackKey = (row.id || row.infohash || '').trim();
        if (!trackKey) {
          const msg = 'У трека нет идентификатора — нельзя добавить в плейлист';
          pushToast(msg);
          throw new Error(msg);
        }
        setMusicPlaylistLinks((prev) => {
          const cur = new Set(prev[playlistId] || []);
          if (assigned) cur.add(trackKey);
          else cur.delete(trackKey);
          return { ...prev, [playlistId]: [...cur] };
        });
        if (playlistId === SYSTEM_MUSIC_FAVORITES_ID) {
          setMusicRows((prev) => prev.map((r) => (r.id === row.id ? { ...r, liked: assigned } : r)));
          setHistoryRows((prev) => prev.map((r) => (r.id === row.id ? { ...r, liked: assigned } : r)));
        }
        try {
          if (assigned && !isFreshAddSource()) {
            const srcMusicPl =
              activeTabRef.current === 'music_playlists' ? selectedMusicPlaylistId || null : null;
            await modulesExtBridge.transferMusicPlaylistTrack(srcMusicPl, playlistId, row, false, true);
          } else {
            await modulesExtBridge.toggleMusicPlaylistTrack(playlistId, row, assigned);
          }
          await refreshPlaylists();
          if (selectedMusicPlaylistId === playlistId) {
            const refreshed = await modulesExtBridge.listMusicPlaylistTracks(playlistId).catch(() => []);
            setMusicPlaylistTracks(mergeDbStates(refreshed));
          }
          pushToast(
            assigned
              ? `Добавлено в муз. плейлист «${plName}» (SQLite)`
              : `Убрано из муз. плейлиста «${plName}»`
          );
        } catch (err) {
          pushToast(`Ошибка муз. плейлиста: ${err instanceof Error ? err.message : String(err)}`);
          await refreshPlaylists();
          throw err;
        }
        return;
      }
      const plName = playlistsState.playlists.find((p) => p.id === playlistId)?.name || playlistId;
      let targetHash = (row.infohash || '').trim().toLowerCase();
      if (!targetHash) {
        const msg = 'У раздачи нет infohash — нельзя добавить в плейлист';
        pushToast(msg);
        throw new Error(msg);
      }
      let matrixPending = false;
      if (assigned) {
        try {
          targetHash = await ensureRowInMatrix(row, plName);
        } catch {
          matrixPending = true;
        }
        persistPlaylistMetaSnapshot(row, 'playlist_add', targetHash);
      }
      setPlaylistsState((prev) => {
        const cur = new Set(prev.links[playlistId] || []);
        if (assigned) cur.add(targetHash);
        else cur.delete(targetHash);
        const nextArr = [...cur];
        return {
          ...prev,
          links: { ...prev.links, [playlistId]: nextArr },
          playlists: prev.playlists.map((p) => (p.id === playlistId ? { ...p, count: nextArr.length } : p)),
        };
      });
      if (playlistId === SYSTEM_FAVORITES_ID) {
        dbStatesRef.current[targetHash] = { ...dbStatesRef.current[targetHash], in_lib: assigned };
        setMediaRows((prev) =>
          prev.map((r) => (r.infohash.trim().toLowerCase() === targetHash ? { ...r, in_lib: assigned } : r))
        );
        setSearchRows((prev) =>
          prev.map((r) => (r.infohash.trim().toLowerCase() === targetHash ? { ...r, in_lib: assigned } : r))
        );
        void tauriBridge.toggleMediaFlag(targetHash, 'in_lib', assigned);
      }
      try {
        if (assigned && !isFreshAddSource()) {
          const srcPlId =
            activeTabRef.current === 'releases' && releasePlaylist !== 'Все'
              ? playlistsState.playlists.find((p) => p.name === releasePlaylist)?.id || null
              : null;
          await tauriBridge.transferTorrentPlaylist(srcPlId, playlistId, targetHash, false, true);
        } else {
          await tauriBridge.toggleTorrentPlaylist(playlistId, targetHash, assigned);
        }
        await refreshPlaylists();
        pushToast(
          assigned
            ? matrixPending
              ? `Сохранено в «${plName}» (SQLite; MatriX недоступен)`
              : `Добавлено в «${plName}» (MatriX + SQLite)`
            : `Убрано из «${plName}»`
        );
      } catch (err) {
        pushToast(`Ошибка плейлиста: ${err instanceof Error ? err.message : String(err)}`);
        await refreshPlaylists();
        throw err;
      }
    },
    [
      ensureRowInMatrix,
      isMusicRow,
      mergeDbStates,
      persistPlaylistMetaSnapshot,
      playlistsState.music_playlists,
      playlistsState.playlists,
      pushToast,
      refreshPlaylists,
      releasePlaylist,
      selectedMusicPlaylistId,
    ]
  );

  const handlePlaylistPickerCreateAndAdd = useCallback(
    async (name: string, row: MediaRow) => {
      if (activeTabRef.current === 'offline_downloads' && !isMusicRow(row)) {
        const dlKey = (row.infohash || row.id || '').trim().toLowerCase();
        const rec = createLocalTabPlaylist('offline_downloads', name);
        if (dlKey) {
          toggleLocalTabPlaylistItem('offline_downloads', rec.id, dlKey, true, row);
        }
        setDlPlaylistsState(loadLocalTabPlaylists('offline_downloads'));
        logUiAction('Офлайн загрузки', 'ok', 'Создан плейлист и добавлена запись', `${rec.name}: ${row.title}`);
        pushToast(`Создан плейлист «${rec.name}» и добавлено`);
        return;
      }
      if (isMusicRow(row)) {
        try {
          const rec = await modulesExtBridge.createMusicPlaylist(name);
          if (!isFreshAddSource()) {
            const srcMusicPl =
              activeTabRef.current === 'music_playlists' ? selectedMusicPlaylistId || null : null;
            await modulesExtBridge.transferMusicPlaylistTrack(srcMusicPl, rec.id, row, false, true);
          } else {
            await modulesExtBridge.toggleMusicPlaylistTrack(rec.id, row, true);
          }
          await refreshPlaylists();
          setSelectedMusicPlaylistId((cur) => cur || rec.id);
          pushToast(`Создан муз. плейлист «${rec.name}» и добавлен трек`);
        } catch (err) {
          pushToast(`Ошибка создания муз. плейлиста: ${err instanceof Error ? err.message : String(err)}`);
          throw err;
        }
        return;
      }
      let recCreated: { id: string; name: string } | null = null;
      try {
        const rec = await tauriBridge.createPlaylist(name);
        recCreated = rec;
        let targetHash = (row.infohash || '').trim().toLowerCase();
        let matrixPending = false;
        try {
          targetHash = await ensureRowInMatrix(row, rec.name);
        } catch {
          matrixPending = true;
        }
        persistPlaylistMetaSnapshot(row, 'playlist_create_add', targetHash);
        if (!isFreshAddSource()) {
          const srcPlId =
            activeTabRef.current === 'releases' && releasePlaylist !== 'Все'
              ? playlistsState.playlists.find((p) => p.name === releasePlaylist)?.id || null
              : null;
          await tauriBridge.transferTorrentPlaylist(srcPlId, rec.id, targetHash, false, true);
        } else {
          await tauriBridge.toggleTorrentPlaylist(rec.id, targetHash, true);
        }
        pushToast(
          matrixPending
            ? `Создан «${rec.name}» (SQLite; MatriX недоступен)`
            : `Создан «${rec.name}» и добавлено (MatriX + SQLite)`
        );
      } catch (err) {
        pushToast(`Ошибка создания плейлиста: ${err instanceof Error ? err.message : String(err)}`);
        throw err;
      } finally {
        if (recCreated) await refreshPlaylists();
      }
    },
    [
      ensureRowInMatrix,
      isMusicRow,
      persistPlaylistMetaSnapshot,
      playlistsState.playlists,
      pushToast,
      refreshPlaylists,
      releasePlaylist,
      selectedMusicPlaylistId,
    ]
  );

  const handleDeleteMusicPlaylist = useCallback(
    async (playlistId: string) => {
      if (playlistId === SYSTEM_MUSIC_FAVORITES_ID) {
        pushToast(`Плейлист «${SYSTEM_FAVORITES_NAME}» защищён от удаления`);
        return;
      }
      try {
        await modulesExtBridge.deleteMusicPlaylist(playlistId);
        if (getLastUsedTabPlaylist('music_playlists') === playlistId) {
          setLastUsedTabPlaylist('music_playlists', SYSTEM_MUSIC_FAVORITES_ID);
        }
        await refreshPlaylists();
        if (selectedMusicPlaylistId === playlistId) {
          setSelectedMusicPlaylistId(SYSTEM_MUSIC_FAVORITES_ID);
        }
        pushToast('Музыкальный плейлист удалён');
      } catch (err) {
        pushToast(`Ошибка удаления муз. плейлиста: ${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [pushToast, refreshPlaylists, selectedMusicPlaylistId]
  );

  const handleMoveBetweenPlaylists = useCallback(
    async (fromPlaylistId: string, toPlaylistId: string, row: MediaRow) => {
      if (!toPlaylistId || fromPlaylistId === toPlaylistId) return;
      if (activeTabRef.current === 'offline_downloads' && !isMusicRow(row)) {
        const dlKey = (row.infohash || row.id || '').trim().toLowerCase();
        if (!dlKey) return;
        const nextList = moveLocalTabPlaylistItem(
          'offline_downloads',
          fromPlaylistId,
          toPlaylistId,
          dlKey,
          row
        );
        setDlPlaylistsState(loadLocalTabPlaylists('offline_downloads'));
        const toName = nextList.find((p) => p.id === toPlaylistId)?.name || toPlaylistId;
        logUiAction('Офлайн загрузки', 'ok', 'Перемещение между плейлистами', `${row.title}: ${fromPlaylistId} → ${toName}`);
        pushToast(`Перемещено в «${toName}»: ${row.title}`);
        return;
      }
      if (isMusicRow(row)) {
        const toName = playlistsState.music_playlists.find((p) => p.id === toPlaylistId)?.name || toPlaylistId;
        try {
          const srcMusicPl =
            fromPlaylistId && fromPlaylistId !== 'all' && fromPlaylistId !== toPlaylistId
              ? fromPlaylistId
              : null;
          await modulesExtBridge.transferMusicPlaylistTrack(srcMusicPl, toPlaylistId, row, Boolean(srcMusicPl), true);
          if (toPlaylistId === SYSTEM_MUSIC_FAVORITES_ID || fromPlaylistId === SYSTEM_MUSIC_FAVORITES_ID) {
            const nextLiked = toPlaylistId === SYSTEM_MUSIC_FAVORITES_ID;
            setMusicRows((prev) => prev.map((r) => (r.id === row.id ? { ...r, liked: nextLiked } : r)));
            setHistoryRows((prev) => prev.map((r) => (r.id === row.id ? { ...r, liked: nextLiked } : r)));
          }
          await refreshPlaylists();
          if (selectedMusicPlaylistId) {
            const refreshed = await modulesExtBridge.listMusicPlaylistTracks(selectedMusicPlaylistId).catch(() => []);
            setMusicPlaylistTracks(mergeDbStates(refreshed));
          }
          logUiAction('Музыка', 'ok', 'Перемещение между плейлистами', `${row.title}: ${fromPlaylistId} → ${toName}`);
          pushToast(`Перемещено в «${toName}»: ${row.title}`);
        } catch (err) {
          pushToast(`Ошибка перемещения: ${err instanceof Error ? err.message : String(err)}`);
        }
        return;
      }
      const h = (row.infohash || '').trim().toLowerCase();
      if (!h) {
        pushToast('У раздачи нет infohash — нельзя переместить');
        return;
      }
      const toName = playlistsState.playlists.find((p) => p.id === toPlaylistId)?.name || toPlaylistId;
      let targetHash = h;
      try {
        targetHash = await ensureRowInMatrix(row, toName);
      } catch {
        // fallback to SQLite even if MatriX is unavailable
      }
      persistPlaylistMetaSnapshot(row, 'playlist_move', targetHash);
      try {
        const srcPlId =
          fromPlaylistId && fromPlaylistId !== 'all' && fromPlaylistId !== 'Все' && fromPlaylistId !== toPlaylistId
            ? fromPlaylistId
            : null;
        await tauriBridge.transferTorrentPlaylist(srcPlId, toPlaylistId, targetHash, Boolean(srcPlId), true);
        if (toPlaylistId === SYSTEM_FAVORITES_ID || fromPlaylistId === SYSTEM_FAVORITES_ID) {
          const nextFav = toPlaylistId === SYSTEM_FAVORITES_ID;
          dbStatesRef.current[targetHash] = { ...dbStatesRef.current[targetHash], in_lib: nextFav };
          setMediaRows((prev) =>
            prev.map((r) => (r.infohash.trim().toLowerCase() === targetHash ? { ...r, in_lib: nextFav } : r))
          );
          setSearchRows((prev) =>
            prev.map((r) => (r.infohash.trim().toLowerCase() === targetHash ? { ...r, in_lib: nextFav } : r))
          );
          void tauriBridge.toggleMediaFlag(targetHash, 'in_lib', nextFav);
        }
        await refreshPlaylists();
        logUiAction('Фильмы', 'ok', 'Перемещение между плейлистами', `${row.title}: ${fromPlaylistId} → ${toName}`);
        pushToast(`Перемещено в «${toName}»: ${row.title}`);
      } catch (err) {
        pushToast(`Ошибка перемещения: ${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [
      ensureRowInMatrix,
      isMusicRow,
      mergeDbStates,
      persistPlaylistMetaSnapshot,
      playlistsState.music_playlists,
      playlistsState.playlists,
      pushToast,
      refreshPlaylists,
      selectedMusicPlaylistId,
    ]
  );

  const assignRowToPlaylistByName = useCallback(
    async (infohash: string, playlistName?: string) => {
      if (!playlistName || !infohash) return;
      const needle = playlistName.trim().toLowerCase();
      const pl = playlistsState.playlists.find((p) => p.name.trim().toLowerCase() === needle);
      if (!pl) return;
      const h = infohash.trim().toLowerCase();
      try {
        await tauriBridge.toggleTorrentPlaylist(pl.id, h, true);
        if (pl.id === SYSTEM_FAVORITES_ID) {
          dbStatesRef.current[h] = { ...dbStatesRef.current[h], in_lib: true };
          void tauriBridge.toggleMediaFlag(h, 'in_lib', true);
        }
        await refreshPlaylists();
      } catch (err) {
        pushToast(`Ошибка добавления в плейлист «${pl.name}»: ${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [playlistsState.playlists, pushToast, refreshPlaylists]
  );
  assignRowToPlaylistByNameRef.current = assignRowToPlaylistByName;

  const playlistMemberHashes = useMemo(() => {
    const s = new Set<string>();
    if (activeTab === 'offline_downloads') {
      for (const pl of dlPlaylistsState.playlists) {
        for (const k of pl.itemKeys) {
          const clean = k.trim().toLowerCase();
          if (clean) s.add(clean);
        }
      }
      return s;
    }
    const sourceLinks = isMusicTab(activeTab) ? musicPlaylistLinks : playlistsState.links;
    for (const arr of Object.values(sourceLinks)) {
      for (const h of arr) {
        const k = h.trim().toLowerCase();
        if (k) s.add(k);
      }
    }
    return s;
  }, [activeTab, dlPlaylistsState.playlists, musicPlaylistLinks, playlistsState.links]);

  const matrixHashSet = useMemo(() => {
    const s = new Set<string>();
    for (const r of mediaRows) {
      if (r.infohash && !r.not_in_matrix) s.add(r.infohash.trim().toLowerCase());
    }
    return s;
  }, [mediaRows]);

  const updateDesign = useCallback((next: DesignConfig) => {
    setDesign(next);
    void tauriBridge.saveDesign(next);
  }, []);

  const updateLayout = useCallback((next: LayoutConfig) => {
    setLayout(next);
    void tauriBridge.saveLayout(next);
  }, []);

  const updateSettings = useCallback((next: AppSettingsSplit) => {
    setSettings(next);
    void tauriBridge.saveSettings(next);
  }, []);

  const persistTableStore = useCallback((next: PerTabTableStore) => {
    tableStoreRef.current = next;
    setTableStore(next);
    void tauriBridge.saveTableTabs(next);
  }, []);

  const updateHeaderConfig = useCallback((next: HeaderConfig) => {
    const normalized = normalizeHeaderConfig(next);
    setHeaderConfig(normalized);
    void tauriBridge.saveHeaderConfig(normalized);
  }, []);

  const activeReleasePlaylist = useMemo(
    () =>
      activeTab === 'releases' && releasePlaylist !== 'Все'
        ? playlistsState.playlists.find((p) => p.name === releasePlaylist) || null
        : null,
    [activeTab, releasePlaylist, playlistsState.playlists]
  );

  const isRelFeedActive = activeTab === 'releases' && Boolean(inlineTabFeed.releases);
  const isDlFeedActive = activeTab === 'offline_downloads' && Boolean(inlineTabFeed.offline_downloads);
  const isMusicFeedActive = isMusicTab(activeTab) && Boolean(inlineTabFeed.music);

  const tableScopeKey = isRelFeedActive
    ? 'releases::feed'
    : isDlFeedActive
      ? 'offline_downloads::feed'
      : isMusicFeedActive
        ? 'music::feed'
        : activeReleasePlaylist
          ? `releases::pl:${activeReleasePlaylist.id}`
          : activeTab;

  const activeTableConfig = useMemo<TableV2Config>(() => {
    if (tableStore.perTab[tableScopeKey]) return tableStore.perTab[tableScopeKey];
    if (tableScopeKey === 'releases::feed') {
      const baseCfg = tableStore.perTab.releases || defaultTableV2ForTab('releases');
      const col =
        releasesFeedSort === 'name'
          ? 'title'
          : releasesFeedSort === 'new' || releasesFeedSort === 'date'
            ? 'added_at'
            : releasesFeedSort === 'size' || releasesFeedSort === 'kp'
              ? releasesFeedSort
              : 'seeds';
      return { ...baseCfg, sortStack: [{ colId: col, desc: col !== 'title' }] };
    }
    if (tableScopeKey === 'offline_downloads::feed') {
      const baseCfg = tableStore.perTab.offline_downloads || defaultTableV2ForTab('offline_downloads');
      return { ...baseCfg, sortStack: [{ colId: 'seeds', desc: true }] };
    }
    if (tableScopeKey === 'music::feed') {
      const baseCfg = tableStore.perTab[activeTab] || defaultTableV2ForTab(activeTab);
      return { ...baseCfg, sortStack: [{ colId: 'position', desc: false }] };
    }
    if (activeReleasePlaylist) {
      return tableStore.perTab.releases || defaultTableV2ForTab('releases');
    }
    return tableStore.perTab[activeTab] || defaultTableV2ForTab(activeTab);
  }, [tableStore, tableScopeKey, activeReleasePlaylist, activeTab, releasesFeedSort]);

  const handleUpdateTableConfig = useCallback(
    (next: TableV2Config, undoLabel?: string) => {
      const prevStore = tableStoreRef.current;
      const prevCfg = prevStore.perTab[tableScopeKey] || activeTableConfig;
      const updated: PerTabTableStore = {
        ...prevStore,
        perTab: { ...prevStore.perTab, [tableScopeKey]: next },
      };
      persistTableStore(updated);

      const prevTop = prevCfg.sortStack[0];
      const nextTop = next.sortStack[0];
      const sortChanged = prevTop?.colId !== nextTop?.colId || prevTop?.desc !== nextTop?.desc;
      if (sortChanged && nextTop) {
        logUiAction(
          'Таблицы',
          'ok',
          'Фиксация сортировки вкладки',
          `${tableScopeKey} → ${nextTop.colId}:${nextTop.desc ? 'desc' : 'asc'}`
        );
      }
      if (isRelFeedActive && nextTop && sortChanged) {
        const nextFeedMode = sortColToReleaseMode(nextTop.colId);
        setReleasesFeedSort(nextFeedMode);
        try {
          localStorage.setItem('asrx.releases_feed_sort', nextFeedMode);
        } catch {
          // ignore storage errors
        }
      }

      // One-way sync of sort mode & direction to SQLite + lampa_tv_prefs.json (only for library / playlists)
      const wasManual = releaseSortRef.current === 'manual';
      if (
        activeTab === 'releases' &&
        !isRelFeedActive &&
        nextTop &&
        (wasManual || sortChanged)
      ) {
        const lampaMapped = mapTableColToLampaSort(nextTop.colId, nextTop.desc, false);
        if (wasManual) {
          setReleaseSort(lampaMapped.fallback ? '' : lampaMapped.mode);
        }
        if (activeReleasePlaylist) {
          const targetPlId = activeReleasePlaylist.id;
          setPlaylistsState((prev) => ({
            ...prev,
            playlists: prev.playlists.map((p) =>
              p.id === targetPlId ? { ...p, sort_mode: lampaMapped.mode } : p
            ),
          }));
          void tauriBridge
            .setPlaylistSortMode(targetPlId, lampaMapped.mode)
            .then(() => refreshPlaylists())
            .catch((err) =>
              pushToast(`Ошибка сортировки плейлиста: ${err instanceof Error ? err.message : String(err)}`)
            );
          patchLampaTvPrefs({
            playlist_sort_dirs: {
              ...lampaTvPrefs.playlist_sort_dirs,
              [activeReleasePlaylist.id]: lampaMapped.desc,
            },
          });
        } else {
          patchLampaTvPrefs({
            lampa_sort_col: lampaMapped.mode,
            lampa_sort_desc: lampaMapped.desc,
          });
        }
        logUiAction(
          'Smart TV',
          'ok',
          'Сортировка Lampa TV',
          lampaMapped.fallback
            ? `Колонка ${nextTop.colId} не поддерживается в Lampa → откат на По дате (новые → старые)`
            : `${lampaMapped.mode} (${lampaMapped.desc ? 'desc' : 'asc'}) по колонке ${nextTop.colId}`
        );
      }

      if (undoLabel) {
        showUndo(undoLabel, () => {
          persistTableStore(prevStore);
          setUndoAction(null);
          pushToast('Изменение отменено');
        });
      }
    },
    [
      tableScopeKey,
      activeTableConfig,
      activeTab,
      isRelFeedActive,
      activeReleasePlaylist,
      lampaTvPrefs.playlist_sort_dirs,
      persistTableStore,
      patchLampaTvPrefs,
      refreshPlaylists,
      showUndo,
      pushToast,
    ]
  );

  const handleOpenPlaylistPicker = useCallback(
    (r: MediaRow, anchor: { x: number; y: number }) => setPlaylistPicker({ row: r, anchor }),
    []
  );

  const handleOpenTvPicker = useCallback(
    (r: MediaRow, anchor: { x: number; y: number }) => {
      setTvPicker({ row: r, anchor });
      logUiAction('Smart TV', 'ok', 'Открыто меню ТВ', r.title);
    },
    []
  );

  const openSettingsAt = useCallback(
    (
      subTab: SettingsTabId,
      opts?: {
        tablesPanelsFocus?: { sub: TablesPanelsFocusSub; tabId?: string };
        focusZone?: ZoneId;
      }
    ) => {
      if (opts?.tablesPanelsFocus) {
        setTablesPanelsFocus({ ...opts.tablesPanelsFocus, nonce: Date.now() });
      }
      if (opts?.focusZone) {
        setSettingsFocusZone(opts.focusZone);
      }
      setSettingsSubTab(subTab);
      setActiveTab('settings');
    },
    []
  );

  const openTableConfigAt = useCallback(
    (_sub?: 'columns' | 'view' | 'summary', tabId?: TabId) => {
      openSettingsAt('tables_panels', {
        tablesPanelsFocus: { sub: 'tables', tabId: tabId || tableScopeKey },
      });
    },
    [openSettingsAt, tableScopeKey]
  );

  const handleOpenTableModal = useCallback(
    (initialTab: 'columns' | 'view' | 'summary' = 'columns') => {
      openTableConfigAt(initialTab);
    },
    [openTableConfigAt]
  );
  const handleSelectRow = useCallback((row: MediaRow) => {
    setSelectedId(row.id);
    if (inspectorOverlayRef.current) setOverlayInspOpen(true);
  }, []);
  const handleExitManualSort = useCallback(() => {
    setReleaseSort((cur) => (cur === 'manual' ? '' : cur));
  }, []);
  const handleReorderPlaylistRows = useCallback(
    (orderedHashes: string[]) => {
      if (!activeReleasePlaylist) return;
      const plId = activeReleasePlaylist.id;
      setPlaylistsState((prev) => {
        const existing = prev.links[plId] || [];
        const orderedSet = new Set(orderedHashes);
        const rest = existing.filter((h) => !orderedSet.has(h.toLowerCase()));
        return {
          ...prev,
          links: { ...prev.links, [plId]: [...orderedHashes, ...rest] },
        };
      });
      void tauriBridge
        .reorderPlaylistTorrents(plId, orderedHashes)
        .then(() => refreshPlaylists())
        .catch((err) =>
          pushToast(`Ошибка порядка: ${err instanceof Error ? err.message : String(err)}`)
        );
    },
    [activeReleasePlaylist, pushToast, refreshPlaylists]
  );

  const perTabScopeMap = useMemo(() => {
    const out: Record<string, boolean> = {};
    for (const k of Object.keys(tableStore.perTab)) {
      out[k] = true;
    }
    if (activeReleasePlaylist) {
      out[tableScopeKey] = true;
    }
    return out;
  }, [activeReleasePlaylist, tableScopeKey, tableStore.perTab]);

  const handleUpdateTableConfigForTab = useCallback(
    (targetTabId: string, next: TableV2Config) => {
      if (targetTabId === tableScopeKey) {
        handleUpdateTableConfig(next);
        return;
      }
      const prevStore = tableStoreRef.current;
      persistTableStore({
        ...prevStore,
        perTab: { ...prevStore.perTab, [targetTabId]: next },
      });
    },
    [handleUpdateTableConfig, persistTableStore, tableScopeKey]
  );

  const handleToggleTableScopeForTab = useCallback(
    (targetTabId: string, perTab: boolean) => {
      if (perTab) {
        const baseCfg = tableStore.perTab[targetTabId] || defaultTableV2ForTab(targetTabId);
        persistTableStore({
          ...tableStore,
          perTab: { ...tableStore.perTab, [targetTabId]: structuredClone(baseCfg) },
        });
        pushToast('Вкладка переведена на собственный вид таблицы');
      } else {
        const nextPerTab = { ...tableStore.perTab };
        delete nextPerTab[targetTabId];
        persistTableStore({ ...tableStore, perTab: nextPerTab });
        pushToast('Вкладка сброшена к стандартному виду таблицы');
      }
    },
    [tableStore, persistTableStore, pushToast]
  );

  const handleApplyTableToTabsFromSource = useCallback(
    (sourceTabId: string, targetTabIds: string[]) => {
      const srcCfg =
        sourceTabId === tableScopeKey
          ? activeTableConfig
          : tableStore.perTab[sourceTabId] || defaultTableV2ForTab(sourceTabId);
      const nextPerTab = { ...tableStore.perTab };
      for (const tid of targetTabIds) {
        nextPerTab[tid] = structuredClone(srcCfg);
      }
      persistTableStore({ ...tableStore, perTab: nextPerTab });
      pushToast(`Вид таблицы применён к вкладкам: ${targetTabIds.length}`);
    },
    [activeTableConfig, persistTableStore, pushToast, tableScopeKey, tableStore]
  );

  const getCenterSlotVisible = useCallback(
    (tab: TabId, slot: CenterSlotKey): boolean => {
      return layout.tab_overrides[tab]?.center_slots?.[slot] !== false;
    },
    [layout.tab_overrides]
  );

  const setCenterSlotVisible = useCallback(
    (tab: TabId, slot: CenterSlotKey, visible: boolean) => {
      const curOv = layout.tab_overrides[tab] || {};
      const nextSlots: Partial<Record<CenterSlotKey, boolean>> = {
        ...(curOv.center_slots || {}),
        [slot]: visible,
      };
      if (visible) delete nextSlots[slot];
      const nextTabOverrides = { ...layout.tab_overrides };
      if (Object.keys(nextSlots).length === 0) {
        const { center_slots: _removed, ...restOv } = curOv;
        if (Object.keys(restOv).length === 0) {
          delete nextTabOverrides[tab];
        } else {
          nextTabOverrides[tab] = restOv;
        }
      } else {
        nextTabOverrides[tab] = { ...curOv, center_slots: nextSlots };
      }
      updateLayout({ ...layout, tab_overrides: nextTabOverrides });
    },
    [layout, updateLayout]
  );

  const restoreAllCenterSlots = useCallback(
    (tab: TabId) => {
      const curOv = layout.tab_overrides[tab];
      if (!curOv?.center_slots) return;
      const nextOv = { ...curOv };
      delete nextOv.center_slots;
      const nextTabOverrides = { ...layout.tab_overrides };
      if (Object.keys(nextOv).length === 0) delete nextTabOverrides[tab];
      else nextTabOverrides[tab] = nextOv;
      updateLayout({ ...layout, tab_overrides: nextTabOverrides });
      pushToast('Все скрытые блоки вкладки показаны');
    },
    [layout, pushToast, updateLayout]
  );

  const setLeftBlockVisible = useCallback(
    (block: LeftBlockKey, visible: boolean) => {
      updateLayout({
        ...layout,
        left_blocks: { ...(layout.left_blocks || {}), [block]: visible },
      });
    },
    [layout, updateLayout]
  );

  const dropdownValueForSortStack = useCallback((cfg: TableV2Config, fallback: string): string => {
    const colId = cfg.sortStack[0]?.colId;
    if (!colId) return fallback;
    if (colId === 'title' || colId === 'name') return 'name';
    if (colId === 'added_at' || colId === 'new') return activeTab === 'releases' ? 'new' : 'date';
    if (colId === 'date' || colId === 'published_at' || colId === 'updated_at') {
      return activeTab === 'releases' ? 'new' : 'date';
    }
    if (colId === 'seeds' || colId === 'size' || colId === 'kp' || colId === 'progress') {
      return colId;
    }
    return fallback;
  }, [activeTab]);

  const applySortFromDropdown = useCallback(
    (mode: string) => {
      const mappedCol =
        mode === 'name'
          ? 'title'
          : mode === 'new'
            ? 'added_at'
            : mode === 'date'
              ? 'date'
              : mode;
      const desc = mode !== 'name';
      handleUpdateTableConfig({
        ...activeTableConfig,
        sortStack: [{ colId: mappedCol, desc }],
      });
    },
    [activeTableConfig, handleUpdateTableConfig]
  );

  const handleRescueReset = useCallback(() => {
    const d = structuredClone(DEFAULT_DESIGN);
    const l = structuredClone(DEFAULT_LAYOUT);
    updateDesign(d);
    updateLayout(l);
    setEditMode(false);
    setTableModalOpen(false);
    setAddTorrentOpen(false);
    pushToast('Интерфейс восстановлен (Ctrl+Shift+R)');
    tauriBridge.pushActivity({
      trace_id: `tr-rescue-${Date.now()}`,
      action_title: 'Спасение интерфейса',
      module: 'Система',
      status: 'ok',
      message: 'Сброшены design.json и layout.json, кнопки «⚙» возвращены',
      source: 'Ctrl+Shift+R',
      duration_ms: 2,
    });
  }, [pushToast, updateDesign, updateLayout]);

  const handleCaptureScreenshot = useCallback(async () => {
    try {
      const meta = await tauriBridge.captureMonitorScreenshot(screenshotCtxRef.current);
      setSessionShotCount((n) => n + 1);
      if (isTauri) {
        void tauriBridge
          .listSessionScreenshots(getSessionStartMs(eventsRef.current))
          .then((list) => setSessionShotCount(list.length))
          .catch(() => undefined);
      }
      pushToast(
        `Скриншот (${meta.width}×${meta.height}, ${meta.capture_method}) привязан к Монитору`,
        {
          level: 'ok',
          module: 'Скриншот',
          title: 'Скриншот окна (F9)',
          important: true,
          forcePopup: true,
        }
      );
    } catch (err) {
      pushToast(`Ошибка скриншота (F9): ${err instanceof Error ? err.message : String(err)}`, {
        level: 'error',
        module: 'Скриншот',
        important: true,
        forcePopup: true,
      });
    }
  }, [isTauri, pushToast]);

  const handleCopySessionScreenshot = useCallback(async () => {
    try {
      const sinceMs = getSessionStartMs(eventsRef.current);
      const res = await tauriBridge.copySessionScreenshotsClipboard(sinceMs);
      pushToast(res.message, {
        level: res.count > 0 ? 'ok' : 'warn',
        module: 'Скриншот',
        title: 'Скриншоты сессии',
        important: true,
        forcePopup: true,
      });
    } catch (err) {
      pushToast(
        `Ошибка копирования скриншота: ${err instanceof Error ? err.message : String(err)}`,
        {
          level: 'error',
          module: 'Скриншот',
          important: true,
          forcePopup: true,
        }
      );
    }
  }, [pushToast]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'r') {
        e.preventDefault();
        handleRescueReset();
      } else if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'd') {
        e.preventDefault();
        const currentVisible = layout.show_dev_toolbar ?? !isTauri;
        const nextVisible = !currentVisible;
        updateLayout({ ...layout, show_dev_toolbar: nextVisible });
        pushToast(nextVisible ? 'Панель Argus Studio показана' : 'Панель Argus Studio скрыта');
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
        if (activeTab !== 'settings' && activeTab !== 'constructor' && activeTab !== 'community') {
          e.preventDefault();
          searchRef.current?.focus();
        }
      } else if (e.key === 'F9') {
        e.preventDefault();
        void handleCaptureScreenshot();
      } else if (e.key === 'Escape') {
        setTableModalOpen(false);
        setAddTorrentOpen(false);
        setTracePopOpen(false);
        setOverlayInspOpen(false);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [activeTab, handleCaptureScreenshot, handleRescueReset, isTauri, layout, pushToast, updateLayout]);

  const numericWidth = simWidth === '100%' ? 1440 : parseInt(simWidth, 10);
  const narrowHideLeft = numericWidth < 900;
  const inspectorOverlay = numericWidth < 1200;
  inspectorOverlayRef.current = inspectorOverlay;
  const bpClass = numericWidth < 640 ? 'bp-xs' : numericWidth < 900 ? 'bp-sm' : '';

  const dlCombinedPool = useMemo(() => {
    if (isTauri) {
      return rqbitRows;
    }
    return mediaRows.filter(
      (r) =>
        r.id.startsWith('rq-') ||
        (!r.not_in_matrix &&
          (r.status.includes('Офлайн') ||
            r.status.includes('Кэш') ||
            r.status === 'Загрузка' ||
            r.status === 'Пауза' ||
            r.status.startsWith('Разда') ||
            r.progress > 0 ||
            (r.downloaded_gb ?? 0) > 0))
    );
  }, [isTauri, mediaRows, rqbitRows]);

  const dlCounts = useMemo<Record<DlFilterKey, number>>(() => {
    const dlPool = isTauri
      ? dlCombinedPool.filter((r) => r.id.startsWith('rq-'))
      : dlCombinedPool;
    return {
      all: dlPool.length,
      active: dlPool.filter((r) => (r.status === 'Загрузка' || r.status === 'Пауза') && r.progress < 100).length,
      seeding: dlPool.filter((r) => r.status.startsWith('Разда')).length,
      done: dlPool.filter(
        (r) => r.progress >= 100 || r.status.includes('Офлайн') || r.status.includes('Кэш (Готово)')
      ).length,
      watched: dlPool.filter((r) => r.watched).length,
    };
  }, [dlCombinedPool, isTauri]);

  const releaseCounts = useMemo<Record<ReleaseFilterKey, number>>(() => {
    const activePl =
      releasePlaylist !== 'Все'
        ? playlistsState.playlists.find((p) => p.name === releasePlaylist) || null
        : null;
    const activePlOrder = activePl ? playlistsState.links[activePl.id] || [] : [];
    const activePlSet = activePl ? new Set(activePlOrder.map((h) => h.toLowerCase())) : null;
    const hasSysFav = playlistsState.playlists.some((p) => p.id === SYSTEM_FAVORITES_ID);
    const sysFavSet = new Set(
      (playlistsState.links[SYSTEM_FAVORITES_ID] || []).map((h) => h.trim().toLowerCase())
    );
    const effectiveReleasePool = activePlSet
      ? unifiedReleasePool.filter((r) => activePlSet.has(r.infohash.toLowerCase()))
      : unifiedReleasePool;
    return {
      all: effectiveReleasePool.length,
      fav: hasSysFav
        ? effectiveReleasePool.filter((r) => sysFavSet.has(r.infohash.trim().toLowerCase())).length
        : effectiveReleasePool.filter((r) => r.in_lib).length,
      '4k': effectiveReleasePool.filter((r) => r.quality === '2160p' || (r.hdr !== '—' && r.hdr !== 'SDR')).length,
      series: effectiveReleasePool.filter((r) => r.type === 'Сериал').length,
      cached: effectiveReleasePool.filter(
        (r) => r.status.includes('Кэш') || r.status === 'Активна' || r.status === 'Загрузка'
      ).length,
      done: effectiveReleasePool.filter(
        (r) => r.progress >= 100 || r.status.includes('Офлайн') || r.status.includes('Кэш (Готово)')
      ).length,
    };
  }, [
    playlistsState.links,
    playlistsState.playlists,
    releasePlaylist,
    unifiedReleasePool,
  ]);

  const missingPlaylistCount = useMemo(() => {
    if (activeTab !== 'releases' || releasePlaylist === 'Все') return 0;
    const activePl = playlistsState.playlists.find((p) => p.name === releasePlaylist);
    if (!activePl) return 0;
    const hashes = playlistsState.links[activePl.id] || [];
    const live = new Set(mediaRows.map((r) => r.infohash.toLowerCase()));
    return hashes.filter((h) => !live.has(h.toLowerCase())).length;
  }, [activeTab, mediaRows, playlistsState.links, playlistsState.playlists, releasePlaylist]);

  const isMusic = isMusicTab(activeTab);
  const isSearchTab = activeTab === 'search_and_top' || activeTab === 'search' || activeTab === 'top';
  const isHistFavTab = activeTab === 'history' || activeTab === 'favorites';
  const visibleRows = useMemo(() => {
    const activePl =
      activeTab === 'releases' && releasePlaylist !== 'Все'
        ? playlistsState.playlists.find((p) => p.name === releasePlaylist) || null
        : null;
    const activePlOrder = activePl ? playlistsState.links[activePl.id] || [] : [];
    const activePlSet = activePl ? new Set(activePlOrder.map((h) => h.toLowerCase())) : null;
    const hasSysFav = playlistsState.playlists.some((p) => p.id === SYSTEM_FAVORITES_ID);
    const sysFavSet = new Set(
      (playlistsState.links[SYSTEM_FAVORITES_ID] || []).map((h) => h.trim().toLowerCase())
    );
    const dlFavPl = dlPlaylistsState.playlists.find((p) => p.id === SYSTEM_FAVORITES_ID);
    const dlFavSet = new Set((dlFavPl?.itemKeys || []).map((k) => k.trim().toLowerCase()));
    const activeDlPl =
      activeTab === 'offline_downloads' && dlPlaylistId !== 'all'
        ? dlPlaylistsState.playlists.find((p) => p.id === dlPlaylistId) || dlFavPl || null
        : null;
    const activeDlKeySet = activeDlPl
      ? new Set(activeDlPl.itemKeys.map((k) => k.trim().toLowerCase()))
      : null;

    // Build infohash -> playlist names map so real MatriX rows show their actual playlist(s) instead of '—'
    const plNamesByHash = new Map<string, string[]>();
    if (activeTab === 'releases') {
      for (const pl of playlistsState.playlists) {
        const hs = playlistsState.links[pl.id] || [];
        for (const h of hs) {
          const low = h.toLowerCase();
          const list = plNamesByHash.get(low);
          if (list) {
            if (!list.includes(pl.name)) list.push(pl.name);
          } else {
            plNamesByHash.set(low, [pl.name]);
          }
        }
      }
    }

    const activePlDates = activePl ? playlistsState.link_dates?.[activePl.id] : undefined;
    const enrichedMatrixRows =
      activeTab === 'releases'
        ? unifiedReleasePool.map((row) => {
            const hashLow = row.infohash.toLowerCase();
            const names = plNamesByHash.get(hashLow);
            const joined =
              names && names.length > 0
                ? activePl && names.includes(activePl.name)
                  ? activePl.name
                  : names.join(', ')
                : row.playlist;
            const rawLinkTs = activePlDates?.[hashLow] ?? 0;
            const linkTsMs =
              rawLinkTs > 0
                ? rawLinkTs < 10_000_000_000
                  ? rawLinkTs * 1000
                  : rawLinkTs
                : row.date_ts;
            const nextInLib = hasSysFav ? sysFavSet.has(hashLow) : row.in_lib;
            if (joined === row.playlist && linkTsMs === row.date_ts && nextInLib === row.in_lib) return row;
            return { ...row, playlist: joined, date_ts: linkTsMs, in_lib: nextInLib };
          })
        : mediaRows;

    const releasesInlineFeed =
      activeTab === 'releases' && inlineTabFeed.releases
        ? {
            ...inlineTabFeed.releases,
            rows: hasSysFav
              ? inlineTabFeed.releases.rows.map((r) => ({
                  ...r,
                  in_lib: sysFavSet.has((r.infohash || '').trim().toLowerCase()),
                }))
              : inlineTabFeed.releases.rows,
          }
        : undefined;
    const downloadsInlineFeed =
      activeTab === 'offline_downloads' && inlineTabFeed.offline_downloads
        ? {
            ...inlineTabFeed.offline_downloads,
            rows: inlineTabFeed.offline_downloads.rows.map((r) => ({
              ...r,
              in_lib: dlFavSet.has((r.infohash || r.id || '').trim().toLowerCase()),
            })),
          }
        : undefined;
    const musicInlineFeed = isMusic ? inlineTabFeed.music : undefined;

    let dlTabBase: MediaRow[] = dlCombinedPool;
    if (activeTab === 'offline_downloads' && !downloadsInlineFeed) {
      const seenKeys = new Set<string>();
      const out: MediaRow[] = [];
      for (const r of dlCombinedPool) {
        const key = (r.infohash || r.id || '').trim().toLowerCase();
        if (key) seenKeys.add(key);
        const nextFav = dlFavSet.has(key);
        out.push(r.in_lib === nextFav ? r : { ...r, in_lib: nextFav });
      }
      if (activeDlKeySet && dlPlaylistsState.itemsByKey) {
        for (const k of activeDlKeySet) {
          if (seenKeys.has(k)) continue;
          const snap = dlPlaylistsState.itemsByKey[k] as MediaRow | undefined;
          if (snap && typeof snap === 'object' && snap.id && snap.title) {
            const isSnapDownload = isTauri
              ? snap.id.startsWith('rq-')
              : snap.id.startsWith('rq-') ||
                (!snap.not_in_matrix &&
                  (snap.status.includes('Офлайн') ||
                    snap.status.includes('Кэш') ||
                    snap.status === 'Загрузка' ||
                    snap.status === 'Пауза' ||
                    snap.status.startsWith('Разда') ||
                    snap.progress > 0 ||
                    (snap.downloaded_gb ?? 0) > 0));
            if (!isSnapDownload) continue;
            seenKeys.add(k);
            out.push({ ...snap, in_lib: dlFavSet.has(k) });
          }
        }
      }
      dlTabBase = out;
    }

    const rawBase =
      musicInlineFeed
        ? musicInlineFeed.rows
        : activeTab === 'music_playlists'
          ? musicPlaylistTracks
          : isMusic
            ? musicRows
            : isSearchTab
              ? searchRows
              : activeTab === 'history'
                ? historyRows
                : activeTab === 'trash'
                  ? trashRows
                  : activeTab === 'favorites'
                    ? favoritesPool
                    : downloadsInlineFeed
                      ? downloadsInlineFeed.rows
                      : activeTab === 'offline_downloads'
                        ? dlTabBase
                        : releasesInlineFeed
                          ? releasesInlineFeed.rows
                          : enrichedMatrixRows;
    const base = stressMode ? generateStressRows(rawBase, 1000) : rawBase;
    const toMs = (ts: number) => (ts > 0 && ts < 10_000_000_000 ? ts * 1000 : ts);
    const maxTsMs = base.reduce((acc, r) => Math.max(acc, toMs(r.date_ts)), 0);
    const periodRefMs = maxTsMs > 0 ? Math.max(maxTsMs, 0) : Date.now();
    const filtered = base.filter((row) => {
      if (activeTab === 'offline_downloads' && !downloadsInlineFeed) {
        const dlKey = (row.infohash || row.id || '').trim().toLowerCase();
        if (activeDlKeySet) {
          if (!dlKey || !activeDlKeySet.has(dlKey)) return false;
        } else {
          const inDl = isTauri
            ? row.id.startsWith('rq-')
            : row.id.startsWith('rq-') ||
              (!row.not_in_matrix &&
                (row.status.includes('Офлайн') ||
                  row.status.includes('Кэш') ||
                  row.status === 'Загрузка' ||
                  row.status === 'Пауза' ||
                  row.progress > 0 ||
                  (row.downloaded_gb ?? 0) > 0));
          if (!inDl) return false;
        }
        if (dlFilter === 'active' && ((row.status !== 'Загрузка' && row.status !== 'Пауза') || row.progress >= 100)) return false;
        if (dlFilter === 'seeding' && !row.status.startsWith('Разда')) return false;
        if (dlFilter === 'done' && row.progress < 100 && !row.status.includes('Офлайн') && !row.status.includes('Кэш (Готово)')) return false;
        if (dlFilter === 'watched' && !row.watched) return false;
      }
      if (activeTab === 'releases') {
        if (
          row.type === 'Трек' ||
          row.type === 'Альбом' ||
          row.type === 'Игра' ||
          row.type === 'Софт'
        ) {
          return false;
        }
        const hasVideoExt = (row.files || []).some((f) =>
          /\.(mkv|mp4|avi|mov|m2ts|ts|wmv|webm|flv|iso|vob|mpg|mpeg|m4v)$/i.test(f)
        );
        if (!hasVideoExt) {
          const hayMusic = `${row.raw_name || ''} ${row.title || ''}`.toLowerCase();
          if (
            /^infohash\s*:/i.test((row.title || '').trim()) ||
            /\b(flac|mp3|lossless|discography|320\s*kbps|kbps|vinyl|the best|best of|greatest hits|russian rock|classic rock|дискотека авария|авторадио|avtoradio|autoradio|disco90|radio90|сборник|дискография|альбом|хитов\s+\d+|100\s+hits)\b/i.test(
              hayMusic
            ) ||
            /\bpt\.\s*\d+\b/i.test(hayMusic)
          ) {
            return false;
          }
        }
        if (releaseFilter === 'fav' && !row.in_lib) return false;
        if (releaseFilter === '4k' && row.quality !== '2160p' && (row.hdr === '—' || row.hdr === 'SDR')) return false;
        if (releaseFilter === 'series' && row.type !== 'Сериал') return false;
        if (releaseFilter === 'cached' && !row.status.includes('Кэш') && row.status !== 'Активна' && row.status !== 'Загрузка') return false;
        if (releaseFilter === 'done' && row.progress < 100 && !row.status.includes('Офлайн') && !row.status.includes('Кэш (Готово)')) return false;
        if (activePlSet && !releasesInlineFeed) {
          if (!activePlSet.has(row.infohash.toLowerCase())) return false;
        }
      }
      if (activeTab === 'favorites' && !row.in_lib) return false;
      if (activeTab === 'my_tracks' && !row.liked && row.offline_state !== 'offline') return false;
      if (!isMusic && (isSearchTab || isHistFavTab)) {
        if (searchType === 'movie' && row.type !== 'Фильм') return false;
        if (searchType === 'series' && row.type !== 'Сериал') return false;
        if (
          searchType === 'anime' &&
          !`${row.title} ${row.raw_name} ${row.studio}`.toLowerCase().includes('аниме') &&
          !`${row.title} ${row.raw_name} ${row.studio}`.toLowerCase().includes('anime')
        ) return false;
        if (searchTracker !== 'all' && !row.tracker.toLowerCase().includes(searchTracker)) return false;
        if (searchPeriod !== 'all') {
          const days = searchPeriod === 'week' ? 7 : searchPeriod === 'month' ? 30 : 365;
          const cutoff = periodRefMs - days * 86_400_000;
          if (row.date_ts > 0 && toMs(row.date_ts) < cutoff) return false;
        }
        if (searchGenre !== 'all') {
          const hay = `${row.title} ${row.description} ${row.raw_name}`.toLowerCase();
          const map: Record<string, string[]> = {
            action: ['боевик', 'экшн', 'action', 'рыцарь', 'войн'],
            scifi: ['фантаст', 'космос', 'sci-fi', 'дюна', 'интерстеллар', 'бегущ', 'разделен'],
            drama: ['драм', 'триллер', 'drama', 'детектив'],
          };
          const terms = map[searchGenre] || [searchGenre];
          if (!terms.some((t) => hay.includes(t))) return false;
        }
        if (onlyMine && !row.in_lib && row.playlist !== 'Мой' && row.playlist !== SYSTEM_FAVORITES_NAME) return false;
      }
      if (isMusic && topSource === 'trackers') {
        if (row.has_p2p === false) return false;
      }
      if (isSearchTab && searchPreset === 'music') {
        const isTrackerMusic = row.source === 'tracker' || row.type === 'Альбом';
        if (searchMusicSourceFilter === 'parsers' && isTrackerMusic) return false;
        if (searchMusicSourceFilter === 'trackers' && !isTrackerMusic) return false;
      }
      if (qualityFilter !== 'Все') {
        if (isMusic) {
          if (qualityFilter === 'FLAC' && row.format !== 'FLAC') return false;
          if (qualityFilter === 'Офлайн' && row.offline_state !== 'offline') return false;
          if (qualityFilter === 'Раздаются' && !row.status.startsWith('Разда')) return false;
          if (qualityFilter === 'Понравившиеся' && !row.liked) return false;
        } else {
          if (qualityFilter === 'Сериал' && row.type !== 'Сериал') return false;
          if (qualityFilter === 'Офлайн' && row.status !== 'Офлайн') return false;
          if (qualityFilter === 'FLAC' && row.quality !== 'FLAC' && row.format !== 'FLAC') return false;
          if (qualityFilter === 'MP3' && row.quality !== 'MP3' && row.format !== 'MP3') return false;
          if ((qualityFilter === '2160p' || qualityFilter === '1080p') && row.quality !== qualityFilter) return false;
        }
      }
      if (searchQuery.trim() && !isSearchTab) {
        const q = searchQuery.toLowerCase();
        return (
          row.title.toLowerCase().includes(q) ||
          row.raw_name.toLowerCase().includes(q) ||
          row.tracker.toLowerCase().includes(q) ||
          row.studio.toLowerCase().includes(q) ||
          (row.artist || '').toLowerCase().includes(q)
        );
      }
      return true;
    });
    if (activeTab === 'releases' && !releasesInlineFeed && releaseSort === 'manual' && activePlOrder.length > 0) {
      const manualIdx = new Map<string, number>();
      activePlOrder.forEach((h, idx) => manualIdx.set(h.toLowerCase(), idx));
      return [...filtered].sort((a, b) => {
        const ia = manualIdx.get(a.infohash.toLowerCase()) ?? Number.MAX_SAFE_INTEGER;
        const ib = manualIdx.get(b.infohash.toLowerCase()) ?? Number.MAX_SAFE_INTEGER;
        return ia - ib;
      });
    }
    return filtered;
  }, [
    activeTab,
    dlCombinedPool,
    dlFilter,
    dlPlaylistId,
    dlPlaylistsState,
    favoritesPool,
    historyRows,
    inlineTabFeed,
    isHistFavTab,
    isMusic,
    isSearchTab,
    mediaRows,
    musicPlaylistTracks,
    musicRows,
    onlyMine,
    playlistsState,
    qualityFilter,
    releaseFilter,
    releasePlaylist,
    releaseSort,
    unifiedReleasePool,
    searchGenre,
    searchMusicSourceFilter,
    searchPeriod,
    searchPreset,
    searchQuery,
    searchRows,
    searchTracker,
    searchType,
    stressMode,
    topSource,
    trashRows,
  ]);
  visibleRowsRef.current = visibleRows;

  const lampaSortStatus = useMemo<LampaSortStatusBadge>(() => {
    const rawPlId = (lampaTvPrefs.lampa_playlist_id || '').trim();
    const targetPl = rawPlId
      ? playlistsState.playlists.find((p) => p.id === rawPlId)
      : undefined;
    const rawMode = targetPl ? targetPl.sort_mode : lampaTvPrefs.lampa_sort_col || 'new';
    const mode: LampaSortMode =
      rawMode === 'manual' || rawMode === 'custom'
        ? 'manual'
        : rawMode === 'name' || rawMode === 'title'
          ? 'name'
          : rawMode === 'seeds' || rawMode === 'seed' || rawMode === 'peers'
            ? 'seeds'
            : rawMode === 'size'
              ? 'size'
              : rawMode === 'kp'
                ? 'kp'
                : 'new';
    const defaultDesc = mode !== 'name' && mode !== 'manual';
    const desc = targetPl
      ? lampaTvPrefs.playlist_sort_dirs[targetPl.id] ?? defaultDesc
      : lampaTvPrefs.lampa_sort_desc ?? defaultDesc;

    const modeLabel =
      mode === 'manual'
        ? 'Ручная'
        : mode === 'name'
          ? 'Название'
          : mode === 'seeds'
            ? 'Сиды'
            : mode === 'size'
              ? 'Размер'
              : mode === 'kp'
                ? 'КП'
                : 'Новые';
    const fullLabel =
      mode === 'manual'
        ? 'Ручной порядок плейлиста'
        : mode === 'name'
          ? `По названию (${desc ? 'Я → А' : 'А → Я'})`
          : mode === 'seeds'
            ? `По сидам (${desc ? 'больше → меньше' : 'меньше → больше'})`
            : mode === 'size'
              ? `По размеру (${desc ? 'больше → меньше' : 'меньше → больше'})`
              : mode === 'kp'
                ? `По рейтингу КП (${desc ? 'выше → ниже' : 'ниже → выше'})`
                : `По дате (${desc ? 'новые → старые' : 'старые → новые'})`;
    const arrow = mode === 'manual' ? '' : desc ? ' ↓' : ' ↑';

    const scopeCfg =
      (targetPl ? tableStore.perTab[`releases::pl:${targetPl.id}`] : tableStore.perTab.releases) ||
      tableStore.perTab.releases;
    const libTop = scopeCfg?.sortStack?.[0];
    const libMapped = libTop ? mapTableColToLampaSort(libTop.colId, libTop.desc, false) : null;
    const targetPlCount = targetPl ? (playlistsState.links[targetPl.id] || []).length : -1;
    const isEmptyPl = Boolean(targetPl && targetPlCount === 0);
    const isFallback = Boolean((libMapped?.fallback && mode === 'new' && desc) || isEmptyPl);

    const sourceName = targetPl ? `Плейлист «${targetPl.name}» (${targetPlCount})` : 'Все раздачи';
    const emptyNote = isEmptyPl
      ? `\nВНИМАНИЕ: плейлист «${targetPl!.name}», выбранный для Lampa TV, сейчас пуст (0 записей). Перенесите фильмы обратно или выберите другой плейлист (например, «★ Избранное»).`
      : '';
    const openOtherNote =
      activeReleasePlaylist && activeReleasePlaylist.id !== rawPlId
        ? `\nСейчас в таблице открыт другой плейлист «${activeReleasePlaylist.name}». В статус-баре отображается только плейлист, который сейчас транслируется на ТВ.`
        : '';
    const fbNote =
      libMapped?.fallback && mode === 'new' && desc
        ? `\nАвтооткат: в таблице выбрана колонка «${libTop?.colId}» (в Lampa нет такой сортировки) → на ТВ отдаётся «По дате (новые → старые)».`
        : '';
    const howItWorks =
      'Порт Lampa TV: указывайте :8091 (НЕ :8090 MatriX напрямую). 6 колонок таблицы (Дата/Добавлено, Название, Сиды, Размер, КП, Порядок #) зеркалятся 1-в-1; любая другая колонка (IMDb, Год, Качество и др.) на ТВ автоматически идёт по дате (новые → старые).';
    const prefix = targetPl ? `${targetPl.name} · ` : 'Все · ';
    const shortValue = isEmptyPl
      ? `${prefix}пусто (0)`
      : isFallback
        ? `${prefix}Новые ↓ (откат)`
        : `${prefix}${modeLabel}${arrow}`;
    return {
      mode,
      desc,
      playlistName: targetPl?.name || '',
      shortValue,
      isFallback,
      tableColId: libTop?.colId || '',
      detailText: `Сортировка Lampa TV (:8091): ${fullLabel}\nИсточник ТВ: ${sourceName}${emptyNote}${openOtherNote}${fbNote}\n\n${howItWorks}\n\nНажмите, чтобы открыть настройки Lampa TV`,
    };
  }, [
    activeReleasePlaylist,
    lampaTvPrefs.lampa_playlist_id,
    lampaTvPrefs.lampa_sort_col,
    lampaTvPrefs.lampa_sort_desc,
    lampaTvPrefs.playlist_sort_dirs,
    playlistsState.links,
    playlistsState.playlists,
    tableStore.perTab,
  ]);

  const activeRowsPoolTotal =
    activeTab === 'music_playlists'
      ? musicPlaylistTracks.length
      : isMusic
        ? musicRows.length
        : isSearchTab
          ? searchRows.length
      : activeTab === 'history'
        ? historyRows.length
        : activeTab === 'trash'
          ? trashRows.length
          : activeTab === 'favorites'
            ? favoritesPool.length
            : activeTab === 'offline_downloads'
              ? dlCombinedPool.length
              : mediaRows.length;

  const isNonTableTab = activeTab === 'community' || activeTab === 'libreget' || activeTab === 'hum' || activeTab === 'settings';

  screenshotCtxRef.current = {
    active_tab: activeTab,
    settings_sub_tab: settingsSubTab,
    active_playlist: isNonTableTab ? '' : releasePlaylist,
    rows_total: isNonTableTab ? 0 : activeRowsPoolTotal,
    rows_visible: isNonTableTab ? 0 : visibleRows.length,
    search_query: searchQuery,
  };

  const uiLiveExtraRef = useRef<{ selected?: string; audio?: string; net?: string }>({});

  useEffect(() => {
    setUiContextProvider(() => {
      const curTab = screenshotCtxRef.current.active_tab;
      const nonTable = curTab === 'community' || curTab === 'libreget' || curTab === 'hum' || curTab === 'settings';
      return {
        tab: curTab,
        subTab: screenshotCtxRef.current.settings_sub_tab,
        playlist: nonTable ? undefined : screenshotCtxRef.current.active_playlist,
        rowsTotal: nonTable ? undefined : screenshotCtxRef.current.rows_total,
        rowsVisible: nonTable ? undefined : screenshotCtxRef.current.rows_visible,
        query: screenshotCtxRef.current.search_query,
        selected: uiLiveExtraRef.current.selected,
        audio: uiLiveExtraRef.current.audio,
        net: uiLiveExtraRef.current.net,
      };
    });
    return () => setUiContextProvider(null);
  }, []);

  useEffect(() => {
    const t0 = performance.now();
    const raf = window.requestAnimationFrame(() => {
      const ms = Math.max(0, Math.round(performance.now() - t0));
      const nonTable = activeTab === 'community' || activeTab === 'libreget' || activeTab === 'hum' || activeTab === 'settings';
      const vis = screenshotCtxRef.current.rows_visible;
      const tot = screenshotCtxRef.current.rows_total;
      const msg = nonTable
        ? `${activeTab} · ${ms} ms`
        : `${activeTab} · строк ${vis}/${tot} · ${ms} ms`;
      logUiAction('Навигация', ms >= 300 ? 'warn' : 'ok', 'Экран готов', msg, {
        source: 'Render',
        durationMs: ms,
      });
    });
    return () => window.cancelAnimationFrame(raf);
  }, [activeTab]);

  const selectedRow = useMemo(() => {
    const pool = isMusic
      ? (isMusicFeedActive ? inlineTabFeed.music!.rows : musicRows)
      : isSearchTab
        ? searchRows
        : activeTab === 'history'
          ? historyRows
          : activeTab === 'trash'
            ? trashRows
            : activeTab === 'favorites'
              ? favoritesPool
              : activeTab === 'offline_downloads'
                ? (isDlFeedActive ? inlineTabFeed.offline_downloads!.rows : dlCombinedPool)
                : (isRelFeedActive ? inlineTabFeed.releases!.rows : mediaRows);
    if (pool.length === 0 || (activeTab === 'offline_downloads' && !isDlFeedActive && visibleRows.length === 0)) return null;
    return pool.find((r) => r.id === selectedId) || visibleRows.find((r) => pool.some((p) => p.id === r.id)) || null;
  }, [activeTab, dlCombinedPool, favoritesPool, historyRows, inlineTabFeed, isDlFeedActive, isMusic, isMusicFeedActive, isRelFeedActive, isSearchTab, mediaRows, musicRows, searchRows, selectedId, trashRows, visibleRows]);

  uiLiveExtraRef.current = {
    selected: selectedRow?.title ? selectedRow.title.slice(0, 48) : undefined,
    audio: humPlayer.currentTrack && humPlayer.isPlaying
      ? `hum:play@${Math.round(humPlayer.progressSec)}s`
      : libreAudioPlayer.currentTrack && libreAudioPlayer.isPlaying
        ? `lg:play@${Math.round(libreAudioPlayer.progressSec)}s`
        : deck.currentTrack && deck.isPlaying
          ? `wave:play@${Math.round(deck.progressSec)}s`
          : humPlayer.currentTrack
            ? `hum:pause@${Math.round(humPlayer.progressSec)}s`
            : libreAudioPlayer.currentTrack
              ? `lg:pause@${Math.round(libreAudioPlayer.progressSec)}s`
              : deck.currentTrack
                ? `wave:pause@${Math.round(deck.progressSec)}s`
                : undefined,
    net: `AWG:${
      runningSidecars.includes('amnezia_box') || telemetry.awg_mode === 'on'
        ? 'вкл'
        : telemetry.awg_mode === 'auto'
          ? 'проверка'
          : 'выкл'
    } Tor:${telemetry.tor_on ? 'вкл' : 'выкл'} MatriX:${telemetry.online ? 'онл' : 'офф'}`,
  };

  useEffect(() => {
    let alive = true;
    void parityBridge.loadLampaTvPrefs().then((prefs) => {
      if (alive) setLampaTvPrefs(prefs);
    });
    const onChanged = (e: Event) => {
      const detail = (e as CustomEvent<LampaTvPrefs>).detail;
      if (detail) setLampaTvPrefs(detail);
    };
    window.addEventListener('asrx:lampa-prefs-changed', onChanged);
    return () => {
      alive = false;
      window.removeEventListener('asrx:lampa-prefs-changed', onChanged);
    };
  }, []);

  const refreshSeedsForRows = useCallback(
    async (rows: MediaRow[], showToast = false) => {
      const nowMs = Date.now();
      const targets = rows
        .filter((r) => {
          if (!r.infohash || r.not_in_matrix || r.id.startsWith('srch-') || r.infohash.length < 16) return false;
          const h = r.infohash.toLowerCase();
          if (showToast) return !seedsInflightRef.current.has(h);
          if (seedsInflightRef.current.has(h)) return false;
          const last = seedsLastRef.current.get(h) || 0;
          return nowMs - last >= 30_000;
        })
        .slice(0, 20)
        .map((r) => ({ infohash: r.infohash, title: r.title }));
      if (targets.length === 0) return;
      for (const t of targets) {
        const h = t.infohash.toLowerCase();
        seedsInflightRef.current.add(h);
        seedsLastRef.current.set(h, nowMs);
      }
      if (showToast) setSeedsBusy(true);
      try {
        const res = await parityBridge.refreshTorrentSeeds(targets);
        const updatedKeys = Object.keys(res);
        if (updatedKeys.length > 0) {
          setMediaRows((prev) =>
            prev.map((row) => {
              const entry = res[row.infohash.toLowerCase()];
              if (!entry) return row;
              return {
                ...row,
                seeds: entry.seeds,
                leechers: entry.leechers,
                peers: entry.peers,
                seeds_updated_at: entry.updated_at,
              } as MediaRow;
            })
          );
          if (showToast) {
            const withSeeds = Object.values(res).filter((v) => v.seeds > 0).length;
            pushToast(`Сиды обновлены: ${updatedKeys.length} раздач (живых: ${withSeeds})`);
          }
        } else if (showToast) {
          pushToast('Обновление сидов доступно в Tauri v2 (подключитесь к MatriX)');
        }
      } catch (err) {
        if (showToast) {
          pushToast(`Ошибка обновления сидов: ${err instanceof Error ? err.message : String(err)}`);
        }
      } finally {
        for (const t of targets) {
          seedsInflightRef.current.delete(t.infohash.toLowerCase());
        }
        if (showToast) setSeedsBusy(false);
      }
    },
    [pushToast]
  );

  // Periodic background seeds refresh (default: 60 minutes)
  useEffect(() => {
    const mins = lampaTvPrefs.seeds_refresh_minutes;
    if (!isTauri || mins <= 0) return;
    const timer = window.setInterval(() => {
      if (!document.hidden && !document.documentElement.classList.contains('asrx-webview-sleeping') && mediaRowsRef.current.length > 0) {
        void refreshSeedsForRows(mediaRowsRef.current, false);
      }
    }, mins * 60_000);
    return () => window.clearInterval(timer);
  }, [isTauri, lampaTvPrefs.seeds_refresh_minutes, refreshSeedsForRows]);

  // Instant single-item seeds + missing-metadata refresh when selecting a release row
  useEffect(() => {
    if (!isTauri || !enginesBooted || activeTab !== 'releases' || !selectedRow) {
      lastAlwaysRefreshKeyRef.current = '';
      return;
    }
    const h = (selectedRow.infohash || '').toLowerCase();
    const isTopOrSearchRow = isRelFeedActive || selectedRow.id.startsWith('srch-');
    if (!isTopOrSearchRow && !selectedRow.not_in_matrix && h && !seedsAttemptedRef.current.has(h)) {
      seedsAttemptedRef.current.add(h);
      void refreshSeedsForRows([selectedRow], false);
    }
    const skipTypes = new Set(['Трек', 'Альбом', 'Игра', 'Софт', 'Файл', 'Книга']);
    const isMissingDesc = isRawMetaDesc(selectedRow.description);
    const hasPosterAndDesc = Boolean(selectedRow.poster_url) && !isMissingDesc;
    const isMissingMeta =
      !selectedRow.poster_url || selectedRow.kp == null || selectedRow.imdb == null || isMissingDesc;
    const selPolicy = metaCfg.selected_fetch_policy || 'cache_first';
    if (skipTypes.has(selectedRow.type) || !selectedRow.title) return;
    if (selPolicy === 'cache_first' && !isMissingMeta) return;
    if (selPolicy === 'poster_desc_ok' && hasPosterAndDesc) return;
    const k = metaAttemptKey(selectedRow);
    // Fire `always_refresh` once per selected row identity instead of looping when setMediaRows updates selectedRow.
    if (selPolicy === 'always_refresh') {
      if (lastAlwaysRefreshKeyRef.current === k || posterInFlightRef.current.has(k)) return;
      lastAlwaysRefreshKeyRef.current = k;
    } else if (clickMetaAttemptedRef.current.has(k) || posterInFlightRef.current.has(k)) {
      return;
    }
    clickMetaAttemptedRef.current.add(k);
    posterInFlightRef.current.add(k);
    const target = selectedRow;
    const topicMatch = target.description?.match(/https?:\/\/[^\s()]*rutor[^\s()]*\/torrent\/\d+[^\s()]*/i);
    const topicUrl = target.topic_url || (topicMatch ? topicMatch[0] : null);
    void metadataBridge
      .resolveMediaMetadata(
        target.raw_name || target.title,
        target.year > 1900 ? target.year : null,
        isLikelySeriesRow(target),
        selPolicy === 'always_refresh',
        target.infohash,
        topicUrl
      )
      .then((res) => {
        const hasPoster = Boolean(res?.poster_url || target.poster_url);
        const hasAnyRating =
          res?.kp_rating != null || target.kp != null || res?.imdb_rating != null || target.imdb != null;
        const hasDesc = Boolean((res?.description || '').trim());
        const diagLow = (res?.diag || '').toLowerCase();
        const isTransient =
          diagLow.includes('cooldown_429') ||
          diagLow.includes('http 429') ||
          diagLow.includes('error sending request') ||
          diagLow.includes('timed out') ||
          diagLow.includes('waf_202') ||
          diagLow.includes('waf_cooldown');
        if (hasPoster || hasAnyRating || hasDesc || !isTransient) {
          markMetaCheckedResult(
            k,
            hasPoster && hasAnyRating ? 'ok' : hasPoster || hasAnyRating || hasDesc ? 'partial' : 'miss'
          );
        }
        posterAttemptedRef.current.add(k);
        if (!res || unmountedRef.current) return;
        const forceOverwrite = selPolicy === 'always_refresh';
        const resDesc = (res.description || '').trim();
        const apply = (prev: MediaRow[]) =>
          prev.map((row) => {
            if (row.id !== target.id && !isSameTitleAndYear(row, target)) return row;
            const nextPoster = forceOverwrite ? (res.poster_url || row.poster_url || undefined) : (row.poster_url || res.poster_url || undefined);
            const nextImdbId = forceOverwrite ? (res.imdb_id || row.imdb_id || undefined) : (row.imdb_id || res.imdb_id || undefined);
            const nextKpId = forceOverwrite ? (res.kp_id || row.kp_id || undefined) : (row.kp_id || res.kp_id || undefined);
            const nextTopicUrl = forceOverwrite ? (res.topic_url || row.topic_url || undefined) : (row.topic_url || res.topic_url || undefined);
            const nextKp = forceOverwrite ? (res.kp_rating ?? row.kp ?? null) : (row.kp ?? res.kp_rating ?? null);
            const nextImdb = forceOverwrite ? (res.imdb_rating ?? row.imdb ?? null) : (row.imdb ?? res.imdb_rating ?? null);
            const nextYear =
              forceOverwrite && res.year && res.year > 1900
                ? res.year
                : row.year > 1900 && !(row.year === 2025 && res.year && res.year !== 2025 && !/(?:^|[^\d])2025(?:[^\d]|$)/.test(`${row.raw_name || ''} ${row.title || ''}`))
                  ? row.year
                  : res.year || row.year;
            const rawRowDesc = isRawMetaDesc(row.description);
            const nextDesc = resDesc && (forceOverwrite || rawRowDesc) ? resDesc : row.description;
            return {
              ...row,
              poster_url: nextPoster,
              imdb_id: nextImdbId,
              kp_id: nextKpId,
              topic_url: nextTopicUrl,
              kp: nextKp,
              imdb: nextImdb,
              year: nextYear,
              description: nextDesc,
            };
          });
        setMediaRows(apply);
        setInlineTabFeed((prev) =>
          prev.releases
            ? { ...prev, releases: { ...prev.releases, rows: apply(prev.releases.rows) } }
            : prev
        );
        const updated: MediaRow = {
          ...target,
          poster_url: forceOverwrite ? (res.poster_url || target.poster_url || undefined) : (target.poster_url || res.poster_url || undefined),
          imdb_id: forceOverwrite ? (res.imdb_id || target.imdb_id || undefined) : (target.imdb_id || res.imdb_id || undefined),
          kp_id: forceOverwrite ? (res.kp_id || target.kp_id || undefined) : (target.kp_id || res.kp_id || undefined),
          topic_url: forceOverwrite ? (res.topic_url || target.topic_url || undefined) : (target.topic_url || res.topic_url || undefined),
          kp: forceOverwrite ? (res.kp_rating ?? target.kp ?? null) : (target.kp ?? res.kp_rating ?? null),
          imdb: forceOverwrite ? (res.imdb_rating ?? target.imdb ?? null) : (target.imdb ?? res.imdb_rating ?? null),
          year: forceOverwrite && res.year && res.year > 1900 ? res.year : target.year > 1900 ? target.year : res.year || target.year,
          description: resDesc && (forceOverwrite || isMissingDesc) ? resDesc : target.description,
        };
        if (isTopOrSearchRow) {
          saveSearchMetaFromRow(updated, forceOverwrite ? 'search_select_force' : 'search_select');
        } else {
          setPlaylistMetaCache((prev) => updatePlaylistMetaCache(prev, [updated]));
          const metaRec = buildPlaylistMetaRecord(updated, forceOverwrite ? 'meta_select_force' : 'meta_select');
          if (metaRec) {
            const mergedMeta = mergeSqliteMetaRecord(sqliteMetaCacheRef.current[metaRec.infohash], metaRec);
            sqliteMetaCacheRef.current[mergedMeta.infohash] = mergedMeta;
            playlistMetaSavedSigRef.current.set(
              mergedMeta.infohash,
              `${mergedMeta.poster_url || ''}|${mergedMeta.kp ?? ''}|${mergedMeta.imdb ?? ''}|${mergedMeta.topic_url || ''}|${mergedMeta.kp_id ?? ''}|${mergedMeta.imdb_id || ''}|${(mergedMeta.description || '').slice(0, 60)}`
            );
            void tauriBridge.savePlaylistMetaEntry(mergedMeta);
          }
        }
      })
      .catch(() => {
        // Do not poison the miss cache on transient IPC/network failures
      })
      .finally(() => {
        posterInFlightRef.current.delete(k);
      });
  }, [activeTab, enginesBooted, isRelFeedActive, isTauri, metaCfg.selected_fetch_policy, refreshSeedsForRows, selectedRow]);

  const applyInspectedFiles = useCallback(
    (hashLow: string, files: string[], mediaTypeHint?: string) => {
      if (!hashLow || files.length === 0) return;
      const patchRow = (r: MediaRow): MediaRow => {
        if ((r.infohash || '').toLowerCase() !== hashLow) return r;
        const nextRow: MediaRow = { ...r, files };
        const epCount = getEpisodeItems(nextRow).length;
        const isSeriesByFiles = epCount > 1 || mediaTypeHint === 'Сериал';
        if (
          isSeriesByFiles &&
          nextRow.type !== 'Трек' &&
          nextRow.type !== 'Альбом' &&
          nextRow.type !== 'Плейлист' &&
          nextRow.type !== 'Игра'
        ) {
          nextRow.type = 'Сериал';
        }
        return nextRow;
      };
      setMediaRows((prev) => prev.map(patchRow));
      setSearchRows((prev) => prev.map(patchRow));
      setHistoryRows((prev) => prev.map(patchRow));
      setInlineTabFeed((prev) => {
        let changed = false;
        const next = { ...prev };
        if (next.releases && next.releases.rows.some((r) => (r.infohash || '').toLowerCase() === hashLow)) {
          next.releases = { ...next.releases, rows: next.releases.rows.map(patchRow) };
          changed = true;
        }
        if (next.offline_downloads && next.offline_downloads.rows.some((r) => (r.infohash || '').toLowerCase() === hashLow)) {
          next.offline_downloads = { ...next.offline_downloads, rows: next.offline_downloads.rows.map(patchRow) };
          changed = true;
        }
        if (next.music && next.music.rows.some((r) => (r.infohash || '').toLowerCase() === hashLow)) {
          next.music = { ...next.music, rows: next.music.rows.map(patchRow) };
          changed = true;
        }
        return changed ? next : prev;
      });
    },
    []
  );

  const fetchFilesForHash = useCallback(
    async (hash: string, titleForLog?: string, topicUrl?: string) => {
      const hLow = hash.trim().toLowerCase();
      if (!/^[0-9a-f]{32,40}$/.test(hLow) || filesAutoLoadTriedRef.current.has(hLow)) return;
      filesAutoLoadTriedRef.current.add(hLow);
      try {
        const res = await tauriBridge.inspectTorrentFiles(hLow, true, topicUrl);
        if (res.files && res.files.length > 0) {
          applyInspectedFiles(hLow, res.files, res.media_type);
          const epCount = getEpisodeItems({
            id: hLow,
            title: titleForLog || hLow,
            year: 0,
            type: res.media_type === 'Сериал' ? 'Сериал' : 'Фильм',
            raw_name: '',
            studio: '',
            tracker: '',
            playlist: '',
            quality: '',
            hdr: '',
            kp: null,
            imdb: null,
            seeds: 0,
            leechers: 0,
            peers: 0,
            size_gb: 0,
            downloaded_gb: 0,
            speed_dl_mb: 0,
            speed_ul_mb: 0,
            progress: 0,
            ratio: 0,
            eta: '',
            status: '',
            date_ts: 0,
            in_lib: false,
            watched: false,
            resume: '',
            opens: 0,
            poster_tint: '',
            poster_code: '',
            infohash: hLow,
            note: '',
            files: res.files,
            description: '',
          }).length;
          logUiAction(
            'Фильмы',
            'ok',
            'Автозагрузка файлов/серий',
            `${titleForLog || hLow.slice(0, 8)} → файлов=${res.files.length}, видео=${epCount} (${res.source})`
          );
        }
      } catch {
        // silent background miss — user can still load manually via Play / DLNA / Refresh
      }
    },
    [applyInspectedFiles]
  );

  const prefetchSearchFiles = useCallback(
    (rows: MediaRow[]) => {
      if (!isTauri || rows.length === 0) return;
      // Only prefetch rows that actually carry a topic_url (direct .torrent lookup) so search/sort
      // never floods public torrent caches with 2.5s timeouts for unrelated rows.
      const targets = rows
        .filter((r) => {
          if (
            r.type === 'Трек' ||
            r.type === 'Альбом' ||
            r.type === 'Плейлист' ||
            isNonMediaTorrentRow(r) ||
            r.id.startsWith('rq-')
          ) {
            return false;
          }
          if ((r.files || []).length > 0) return false;
          if (!r.topic_url || !r.topic_url.trim()) return false;
          const h = (r.infohash || '').toLowerCase();
          return /^[0-9a-f]{32,40}$/.test(h) && !filesAutoLoadTriedRef.current.has(h);
        })
        .slice(0, 6);
      if (targets.length === 0) return;
      let cursor = 0;
      const worker = async () => {
        while (cursor < targets.length) {
          const item = targets[cursor++];
          if (!item) break;
          await fetchFilesForHash(item.infohash, item.title, item.topic_url);
        }
      };
      void Promise.all([worker(), worker()]);
    },
    [fetchFilesForHash, isTauri]
  );

  // Auto-load files when selecting a row (library always; search only when topic_url exists)
  useEffect(() => {
    if (!isTauri || !selectedRow) return;
    if (
      selectedRow.type === 'Трек' ||
      selectedRow.type === 'Альбом' ||
      selectedRow.type === 'Плейлист' ||
      isNonMediaTorrentRow(selectedRow) ||
      selectedRow.id.startsWith('rq-')
    ) {
      return;
    }
    if (selectedRow.id.startsWith('srch-') && (!selectedRow.topic_url || !selectedRow.topic_url.trim())) {
      return;
    }
    if ((selectedRow.files || []).length > 0) return;
    const hLow = (selectedRow.infohash || '').toLowerCase();
    if (!/^[0-9a-f]{32,40}$/.test(hLow) || filesAutoLoadTriedRef.current.has(hLow)) return;
    const tId = window.setTimeout(() => {
      void fetchFilesForHash(hLow, selectedRow.title, selectedRow.topic_url);
    }, 500);
    return () => window.clearTimeout(tId);
  }, [fetchFilesForHash, isTauri, selectedRow?.id, selectedRow?.infohash, selectedRow?.files?.length, selectedRow?.type, selectedRow?.title, selectedRow?.topic_url]);

  const loadTop24Feed = useCallback(
    async (period = '24h', showToastFeedback = false) => {
      if (top24InFlightRef.current && !showToastFeedback) return;
      top24InFlightRef.current = true;
      setSearchBusy(true);
      setSearchFeedMode('top24');
      try {
        const rows = mergeDbStates(await tauriBridge.fetchTop24(period));
        setSearchRows(rows);
        if (rows.length > 0) {
          setSelectedId(rows[0].id);
          prefetchSearchFiles(rows);
        }
        if (showToastFeedback) {
          pushToast(`Топ-24 RuTor: загружено ${rows.length}`);
        }
      } catch (err) {
        if (showToastFeedback) {
          pushToast(`Топ-24 недоступен: ${err instanceof Error ? err.message : String(err)}`);
        }
      } finally {
        top24InFlightRef.current = false;
        setSearchBusy(false);
      }
    },
    [prefetchSearchFiles, pushToast]
  );

  const handleSelectMoviesTop = useCallback(
    async (id: MoviesTopFeedId) => {
      setLastMoviesTopId(id);
      saveLastTopId(LAST_TOP_KEYS.movies, id);
      setMoviesTopBusy(true);
      setSearchBusy(true);
      const t0 = performance.now();
      try {
        const rows = mergeDbStates(await tauriBridge.fetchTop24(id));
        setInlineTabFeed((prev) => ({
          ...prev,
          releases: { mode: id, rows },
        }));
        if (rows.length > 0) setSelectedId(rows[0].id);
        logUiAction(
          'Фильмы',
          'ok',
          `Подборка Топ (${id})`,
          `загружено ${rows.length} раздач за ${Math.round(performance.now() - t0)}мс`
        );
        pushToast(`Подборка загружена: ${rows.length} раздач`);
      } catch (err) {
        logUiAction(
          'Фильмы',
          'error',
          `Ошибка подборки (${id})`,
          err instanceof Error ? err.message : String(err)
        );
        pushToast(`Подборка недоступна: ${err instanceof Error ? err.message : String(err)}`);
      } finally {
        setMoviesTopBusy(false);
        setSearchBusy(false);
      }
    },
    [mergeDbStates, pushToast]
  );

  const handleSelectDownloadsTop = useCallback(
    async (id: DownloadsTopFeedId) => {
      setLastDownloadsTopId(id);
      saveLastTopId(LAST_TOP_KEYS.downloads, id);
      setDownloadsTopBusy(true);
      setSearchBusy(true);
      const t0 = performance.now();
      const meta = DOWNLOADS_TOP_ITEMS.find((it) => it.id === id);
      try {
        const rows = mergeDbStates(await tauriBridge.fetchTop24(id));
        setInlineTabFeed((prev) => ({
          ...prev,
          offline_downloads: { mode: id, rows },
        }));
        if (rows.length > 0) setSelectedId(rows[0].id);
        logUiAction(
          'Торренты',
          'ok',
          `Раздел Топ (${meta?.label || id})`,
          `section=${id} · строк=${rows.length} · dur=${Math.round(performance.now() - t0)}ms · мета_кп=пропуск`
        );
        pushToast(`${meta?.label || 'Топ'}: загружено ${rows.length} раздач`);
      } catch (err) {
        logUiAction(
          'Торренты',
          'error',
          `Ошибка раздела Топ (${id})`,
          err instanceof Error ? err.message : String(err)
        );
        pushToast(`Раздел недоступен: ${err instanceof Error ? err.message : String(err)}`);
      } finally {
        setDownloadsTopBusy(false);
        setSearchBusy(false);
      }
    },
    [mergeDbStates, pushToast]
  );

  const handleSelectTab = (rawTab: TabId) => {
    const tab: TabId =
      rawTab === 'search_and_top' || rawTab === 'search' || rawTab === 'top'
        ? 'releases'
        : rawTab;
    if (tab === 'constructor') {
      setActiveTab('settings');
      setSettingsSubTab('layout');
      return;
    }
    const resettingReleasesFeed = tab === 'releases' && activeTab === 'releases' && Boolean(inlineTabFeed.releases);
    const resettingDlFeed = tab === 'offline_downloads' && activeTab === 'offline_downloads' && Boolean(inlineTabFeed.offline_downloads);
    const resettingMusicFeed = isMusicTab(tab) && activeTab === tab && Boolean(inlineTabFeed.music);
    if (resettingReleasesFeed || resettingDlFeed || resettingMusicFeed) {
      setInlineTabFeed((prev) => ({
        ...prev,
        ...(resettingReleasesFeed ? { releases: undefined } : {}),
        ...(resettingDlFeed ? { offline_downloads: undefined } : {}),
        ...(resettingMusicFeed ? { music: undefined } : {}),
      }));
      setSearchBusy(false);
      if (resettingReleasesFeed) {
        logUiAction('Навигация', 'ok', 'Сброс подборки Топ → Моя библиотека', 'повторный клик «Фильмы»');
      }
    }
    setActiveTab(tab);
    setQualityFilter('Все');
    if (tab === 'history' && isTauri) {
      void tauriBridge.listHistoryRows(150).then((rows) => {
        setHistoryRows(mergeDbStates(rows));
      });
    }
    if (tab === 'trash') {
      void refreshTrash();
    }
    const pool = isMusicTab(tab)
      ? (resettingMusicFeed ? musicRows : (inlineTabFeed.music?.rows ?? musicRows))
      : tab === 'history'
          ? historyRows
          : tab === 'trash'
            ? trashRows
            : tab === 'favorites'
              ? favoritesPool
              : tab === 'offline_downloads'
                ? (resettingDlFeed ? dlCombinedPool : (inlineTabFeed.offline_downloads?.rows ?? dlCombinedPool))
                : (resettingReleasesFeed ? mediaRows : (inlineTabFeed.releases?.rows ?? mediaRows));
    if (pool.length > 0) setSelectedId(pool[0].id);
  };

  const handleApplyWorkspacePreset = useCallback(
    (
      preset: WorkspacePreset,
      extra?: { workspace_presets?: WorkspacePreset[] }
    ) => {
      const nowMs = Date.now();
      if (
        !extra?.workspace_presets &&
        lastPresetApplyRef.current.id === preset.id &&
        nowMs - lastPresetApplyRef.current.ts < 250
      ) {
        return;
      }
      lastPresetApplyRef.current = { id: preset.id, ts: nowMs };
      const baseLayout = extra?.workspace_presets
        ? { ...layout, workspace_presets: extra.workspace_presets }
        : layout;
      const {
        nextLayout,
        nextTableStore,
        nextDesign,
        nextHeaderConfig,
        nextTopStatusConfig,
        nextSidebarPowerExpanded,
        nextNavTreeMode,
      } = applyWorkspacePresetToState(preset, baseLayout, tableStoreRef.current, {
        design,
        headerConfig,
        topStatusConfig,
      });
      updateLayout(
        extra?.workspace_presets
          ? { ...nextLayout, workspace_presets: extra.workspace_presets }
          : nextLayout
      );
      if (nextTableStore) {
        persistTableStore(nextTableStore);
        if (activeTab === 'releases') {
          const scopeKey = isRelFeedActive
            ? 'releases::feed'
            : activeReleasePlaylist
              ? `releases::pl:${activeReleasePlaylist.id}`
              : 'releases';
          const topSort =
            nextTableStore.perTab[scopeKey]?.sortStack?.[0] ||
            (scopeKey !== 'releases' ? nextTableStore.perTab.releases?.sortStack?.[0] : undefined);
          if (topSort?.colId) {
            setReleaseSort(sortColToReleaseMode(topSort.colId));
          }
        }
      }
      if (nextDesign) {
        updateDesign(nextDesign);
      }
      if (nextHeaderConfig) {
        updateHeaderConfig(nextHeaderConfig);
      }
      if (nextTopStatusConfig) {
        setTopStatusConfig(nextTopStatusConfig);
        saveTopStatusConfig(nextTopStatusConfig);
      }
      if (typeof nextSidebarPowerExpanded === 'boolean') {
        applySidebarPowerExpanded(nextSidebarPowerExpanded);
      }
      if (typeof nextNavTreeMode === 'boolean') {
        saveNavTreeMode(nextNavTreeMode);
      }
      if (typeof preset.nav_collapsed === 'boolean') {
        setLeftCollapsed(preset.nav_collapsed);
      }
      if (!isTabVisibleInNavOrder(nextLayout, activeTab)) {
        setActiveTab('releases');
      }
      const appliedParts: string[] = ['зоны'];
      if (nextTableStore) appliedParts.push('таблицы/сортировка');
      if (nextHeaderConfig) appliedParts.push('шапка');
      if (nextTopStatusConfig) appliedParts.push('виджеты');
      if (nextDesign) {
        appliedParts.push(
          preset.design_snapshot?.theme || preset.design_snapshot?.accent || preset.design_snapshot?.icon_system
            ? 'тема/акцент/иконки/геометрия'
            : 'геометрия/сетка'
        );
      }
      if (typeof nextSidebarPowerExpanded === 'boolean') appliedParts.push('блок_питания');
      if (typeof nextNavTreeMode === 'boolean') appliedParts.push('дерево_меню');
      const hasSortCount = nextTableStore
        ? Object.values(nextTableStore.perTab).filter((t) => (t.sortStack?.length ?? 0) > 0).length
        : 0;
      logUiAction(
        'Раскладка',
        'ok',
        'Применён пресет раскладки',
        `${preset.label} (${preset.id}) · ${appliedParts.join(', ')}${hasSortCount > 0 ? ` · sortTabs=${hasSortCount}` : ''}`
      );
      pushToast(`Применён пресет «${preset.label}»`);
    },
    [
      activeReleasePlaylist,
      activeTab,
      design,
      headerConfig,
      isRelFeedActive,
      layout,
      persistTableStore,
      pushToast,
      topStatusConfig,
      updateDesign,
      updateHeaderConfig,
      updateLayout,
    ]
  );

  const handleSelectProfile = useCallback(
    (profile: DeviceProfileId) => {
      updateLayout({ ...layout, active_device_profile: profile });
      if (profile === 'desktop') {
        setSimWidth('100%');
        setLeftCollapsed(false);
      } else if (profile === 'tablet') {
        setSimWidth('960px');
        setLeftCollapsed(true);
      } else if (profile === 'android') {
        setSimWidth('480px');
        setLeftCollapsed(true);
      } else if (profile === 'tv') {
        setSimWidth('1280px');
        setLeftCollapsed(false);
      }

      const labels: Record<DeviceProfileId, string> = {
        desktop: 'ПК (100%)',
        tablet: 'Планшет (960px)',
        android: 'Android (480px)',
        tv: 'ТВ (1280px)',
      };
      logUiAction('Раскладка', 'ok', 'Смена профиля экрана', `${layout.active_device_profile} → ${profile}`);
      pushToast(`Профиль экрана: ${labels[profile]}`);
    },
    [layout, pushToast, updateLayout]
  );

  const runSearchQuery = (
    rawQuery: string,
    presetOverride?: SearchPresetId,
    targetTabOverride?: TabId,
    optionsOverride?: SearchQueryOptions
  ) => {
    const q = rawQuery.trim();
    const curTab = targetTabOverride ?? activeTabRef.current;
    const isCurMusic = isMusicTab(curTab);
    const effectivePreset: SearchPresetId =
      presetOverride ??
      (isCurMusic
        ? 'music'
        : curTab === 'offline_downloads'
          ? 'all_torrents'
          : 'movies');
    const inlineSlot: 'releases' | 'offline_downloads' | 'music' =
      isCurMusic
        ? 'music'
        : curTab === 'offline_downloads'
          ? 'offline_downloads'
          : 'releases';

    setSearchTabQuery(q);
    if (q) {
      addSearchHistory(`tab_${curTab}`, q);
      setTabSearchQueries((prev) => {
        if (!prev[curTab]) return prev;
        const next = { ...prev };
        delete next[curTab];
        return next;
      });
    }
    if (!q) {
      if (inlineSlot === 'releases') {
        void handleSelectMoviesTop('24h');
      } else {
        pushToast('Введите запрос или вставьте magnet-ссылку');
      }
      return;
    }
    const effOptsEarly = resolveEffectiveSearchOptions(q, optionsOverride ?? searchQueryOptions);
    const sigKey = `${effectivePreset}|${inlineSlot}|${q.toLowerCase()}|${effOptsEarly.match_mode}|${effOptsEarly.scope}|${effOptsEarly.category}|${effOptsEarly.sort_by}|${effOptsEarly.sort_dir}`;
    const nowMs = Date.now();
    if (
      lastSearchSigRef.current.key === sigKey &&
      (lastSearchSigRef.current.busy || nowMs - lastSearchSigRef.current.at < 1500)
    ) {
      logUiAction('Поиск', 'skip', 'Пропуск дубля поиска', `«${q}» (${inlineSlot})`);
      return;
    }
    lastSearchSigRef.current = { key: sigKey, at: nowMs, busy: true };

    if (curTab !== 'releases' && curTab !== 'offline_downloads' && !isCurMusic) {
      setActiveTab('releases');
    }
    setSearchBusy(true);
    setSearchFeedMode('query');
    void (async () => {
      try {
        const searchCfg = await modulesBridge.loadSearch();
        const mirror =
          searchCfg.jacred_url && searchCfg.jacred_url !== 'auto'
            ? searchCfg.jacred_url
            : undefined;
        const found = mergeDbStates(
          await tauriBridge.searchTorrents(q, mirror, effectivePreset, effOptsEarly)
        );
        setSearchRows(found);
        setInlineTabFeed((prev) => ({
          ...prev,
          [inlineSlot]: { mode: 'query', query: q, rows: found },
        }));
        if (found.length > 0) {
          setSelectedId(found[0].id);
          prefetchSearchFiles(found);
        }
        const presetLabel =
          effectivePreset === 'all_torrents'
            ? 'Все торренты'
            : effectivePreset === 'music'
              ? 'Музыка'
              : 'Кино и Сериалы';
        const optsNote = isSearchQueryOptionsDefault(effOptsEarly)
          ? ''
          : ` | ${effOptsEarly.match_mode}/${effOptsEarly.scope}/cat=${effOptsEarly.category}/${effOptsEarly.sort_by}:${effOptsEarly.sort_dir}`;
        logUiAction(
          'Поиск',
          'ok',
          `Встроенный поиск [${presetLabel}]`,
          `«${q}» → ${found.length} результатов (${inlineSlot})${optsNote}`
        );
        pushToast(
          found.length > 0
            ? `Поиск [${presetLabel}] «${q}»: найдено ${found.length}`
            : `Поиск [${presetLabel}] «${q}»: ничего не найдено (попробуйте AWG/Tor или другое написание)`
        );
      } catch (err) {
        pushToast(`Ошибка поиска: ${err instanceof Error ? err.message : String(err)}`);
      } finally {
        if (lastSearchSigRef.current.key === sigKey) {
          lastSearchSigRef.current.busy = false;
        }
        setSearchBusy(false);
      }
    })();
  };

  const getRowPlayState = useCallback(
    (row: MediaRow): 'playing' | 'paused' | 'idle' => {
      const h = (row.infohash || '').toLowerCase();
      if (deck.currentTrack) {
        const curH = (deck.currentTrack.infohash || '').toLowerCase();
        if (deck.currentTrack.id === row.id || (h && curH && h === curH)) {
          return deck.isPlaying ? 'playing' : 'paused';
        }
      }
      if (
        activeVideoPlayback &&
        activeVideoPlayback.source !== 'dlna' &&
        h &&
        activeVideoPlayback.infohash === h
      ) {
        return activeVideoPlayback.paused ? 'paused' : 'playing';
      }
      return 'idle';
    },
    [activeVideoPlayback, deck.currentTrack, deck.isPlaying]
  );

  const handlePlayRow = (
    row: MediaRow,
    explicitFileIndex?: number,
    bypassTopAuto = false,
    startSecsOverride?: number
  ) => {
    if (isNonMediaTorrentRow(row)) {
      logUiAction('Загрузки', 'skip', 'Пропуск запуска плеера для не-медиа торрента', `${row.title} (${row.type})`);
      pushToast(`«${row.title}» — это ${row.type.toLowerCase()}, а не видео. Нажмите «Скачать» (rqbit).`);
      return;
    }
    const isHexHash = /^[0-9a-f]{32,40}$/i.test(row.infohash || '');
    const isCatalogTopCard =
      !bypassTopAuto &&
      !isHexHash &&
      !row.id.startsWith('rq-') &&
      !isMusic &&
      (row.id.startsWith('top-') || activeTab === 'search_and_top' || activeTab === 'top' || (activeTab === 'search' && searchFeedMode === 'top24'));
    if (isCatalogTopCard && searchUxCfg.top_play_mode !== 'list') {
      const q = `${row.title}${row.year > 1900 ? ` ${row.year}` : ''}`.trim();
      const myGen = ++launchGenRef.current;
      showLaunchStatus({ phase: 'searching', text: `Подбираю раздачу: ${row.title}…`, detail: searchUxCfg.top_release_profile });
      logUiAction('Поиск', 'ok', 'Автоподбор раздачи из Топа', `${q} | mode=${searchUxCfg.top_play_mode} | profile=${searchUxCfg.top_release_profile}`);
      void (async () => {
        try {
          const mirror = searchUxCfg.jacred_url && searchUxCfg.jacred_url !== 'auto' ? searchUxCfg.jacred_url : undefined;
          const found = mergeDbStates(await tauriBridge.searchTorrents(q, mirror, 'movies'));
          if (launchGenRef.current !== myGen) return;
          const pick = pickBestRelease(found, searchUxCfg.top_release_profile);
          if (!pick.picked) {
            showLaunchStatus({ phase: 'error', text: `Не нашёл живую раздачу для «${row.title}»` }, 4000);
            runSearchQuery(q, 'movies', 'releases');
            return;
          }
          setSearchRows(found);
          logUiAction('Поиск', 'ok', 'Выбрана лучшая раздача (Топ)', `${pick.picked.title} | ${pick.reason}`);
          if (searchUxCfg.top_play_mode === 'ask') {
            showLaunchStatus(null);
            setTopPlayPrompt({
              mode: 'ask',
              query: q,
              picked: pick.picked,
              reason: pick.reason,
              candidatesCount: pick.candidatesCount,
            });
            return;
          }
          setTopPlayPrompt({
            mode: 'played',
            query: q,
            picked: pick.picked,
            reason: pick.reason,
            candidatesCount: pick.candidatesCount,
          });
          handlePlayRow(pick.picked, undefined, true);
        } catch (err) {
          if (launchGenRef.current !== myGen) return;
          const msg = err instanceof Error ? err.message : String(err);
          showLaunchStatus({ phase: 'error', text: `Ошибка поиска раздачи: ${msg}` }, 4000);
          pushToast(`Ошибка подбора раздачи: ${msg}`);
        }
      })();
      return;
    }
    if (!row.id.startsWith('rq-') && (isMusic || row.type === 'Трек' || (row.type === 'Альбом' && !isHexHash))) {
      const cur = deck.currentTrack;
      const sameTrack =
        Boolean(cur) &&
        (cur!.id === row.id ||
          (Boolean(row.infohash) &&
            Boolean(cur!.infohash) &&
            row.infohash.toLowerCase() === cur!.infohash.toLowerCase()));
      if (sameTrack) {
        deck.togglePlay();
        logUiAction('Аудио', 'ok', deck.isPlaying ? 'Пауза плеера (таблица)' : 'Продолжить просмотр (таблица)', row.title);
        return;
      }
      deck.playTrack(row);
      pushToast(`Воспроизведение: ${row.title}`);
      return;
    }
    const rowEpisodes = getEpisodeItems(row);
    const rowHashLow = (row.infohash || '').toLowerCase();
    const savedEpIdxForRow = rowHashLow ? dbStatesRef.current[rowHashLow]?.episode_idx ?? 0 : 0;
    const fileIndex =
      explicitFileIndex && explicitFileIndex >= 1
        ? explicitFileIndex
        : isLikelySeriesRow(row)
          ? parseSavedEpisodeRawIdx(row.resume, rowEpisodes, savedEpIdxForRow) ??
            rowEpisodes[0]?.rawIdx ??
            1
          : 1;
    if (
      explicitFileIndex === undefined &&
      startSecsOverride === undefined &&
      rowHashLow &&
      activeVideoPlayback &&
      activeVideoPlayback.infohash === rowHashLow
    ) {
      if (isTauri && (activeVideoPlayback.source === 'mpv' || activeVideoPlayback.source === 'vlc')) {
        void parityBridge
          .toggleTrackedPlayerPause()
          .then((pausedNow) => {
            setActiveVideoPlayback((prev) => (prev ? { ...prev, paused: pausedNow } : null));
            logUiAction('Плеер', 'ok', pausedNow ? 'Пауза плеера (таблица)' : 'Продолжить просмотр (таблица)', row.title);
            pushToast(`${pausedNow ? 'Пауза плеера' : 'Продолжение просмотра'}: ${row.title}`);
          })
          .catch((err) => {
            const msg = err instanceof Error ? err.message : String(err);
            setActiveVideoPlayback(null);
            if (/os error 2|не подключ|pipe/i.test(msg)) {
              logUiAction('Плеер', 'warn', 'Плеер уже закрыт — перезапускаю', row.title);
              pushToast(`Плеер был закрыт — запускаю заново: ${row.title}`);
              handlePlayRow(row, fileIndex);
            } else {
              pushToast(`Плеер не ответил: ${msg}`);
            }
          });
        return;
      }
    }
    if (row.infohash) {
      const h = row.infohash.toLowerCase();
      const nextOpens = (dbStatesRef.current[h]?.opens ?? row.opens ?? 0) + 1;
      dbStatesRef.current[h] = { ...dbStatesRef.current[h], opens: nextOpens };
      const nowEntry: MediaRow = { ...row, opens: nextOpens, date_ts: Date.now() };
      setMediaRows((prev) => prev.map((r) => (r.infohash.toLowerCase() === h ? { ...r, opens: nextOpens } : r)));
      setSearchRows((prev) => prev.map((r) => (r.infohash.toLowerCase() === h ? { ...r, opens: nextOpens } : r)));
      setHistoryRows((prev) => [nowEntry, ...prev.filter((r) => r.infohash.toLowerCase() !== h)]);
      if (isTauri) {
        void tauriBridge.recordHistoryPlay(nowEntry);
      }
    }
    pushToast(`Запуск: ${row.title}`);
    if (deck.isPlaying) {
      void modulesExtBridge
        .loadMusicConfig()
        .then((mc) => {
          if (mc?.auto_pause_on_video) {
            deck.pause();
            pushToast('Музыка поставлена на паузу (запуск видео)');
          }
        })
        .catch(() => undefined);
    }
    if (isTauri) {
      void (async () => {
        try {
          const [playerCfg, autoResumeEnabled] = await Promise.all([
            modulesBridge.loadPlayer(),
            parityBridge.getPlayerAutoResume(),
          ]);
          const configuredMode = settings.portable.player_mode;
          const effectivePlayerMode: 'embedded_mpv' | 'external_exe' | 'system_default' =
            configuredMode === 'system_default'
              ? 'system_default'
              : configuredMode === 'external_exe' || !playerCfg.use_embedded_player
                ? 'external_exe'
                : 'embedded_mpv';
          const rawCustomPath =
            playerCfg.custom_exe_path?.trim() ||
            settings.device_local.external_player_path?.trim() ||
            '';
          const isWindowsEnv = typeof navigator !== 'undefined' && /win/i.test(navigator.platform || navigator.userAgent);
          const customPath =
            effectivePlayerMode === 'external_exe' &&
            rawCustomPath &&
            (isWindowsEnv || !/^[a-zA-Z]:\\/.test(rawCustomPath))
              ? rawCustomPath
              : undefined;
          const hash = (row.infohash || '').toLowerCase();
          const multiEp = isLikelySeriesRow(row) || rowEpisodes.length > 1;
          const epIdx = multiEp ? fileIndex : 0;
          const epLabel = multiEp ? `С${fileIndex}` : '';
          const playFileName = row.files?.[fileIndex - 1] || row.files?.[0] || '';
          const totalEps = multiEp ? rowEpisodes.length : 0;
          const playCanonKey = buildCanonicalMediaKey(row, !multiEp, epIdx, playFileName);
          const rememberPos = playerCfg.remember_position !== false;
          const prevState = hash ? dbStatesRef.current[hash] : undefined;
          let sameEp = !multiEp || !prevState?.episode_idx || (epIdx <= 1 && prevState.episode_idx === 0) || prevState.episode_idx === epIdx;
          let savedPos = sameEp ? (prevState?.position_secs ?? 0) : 0;
          if (
            startSecsOverride === undefined &&
            (hash || playCanonKey) &&
            rememberPos &&
            (multiEp || savedPos < 5)
          ) {
            const epSaved = await parityBridge.getMediaEpisodePosition(hash || '', epIdx, playCanonKey);
            if (epSaved && epSaved.position_secs >= 5) {
              savedPos = epSaved.position_secs;
              sameEp = true;
              if (epSaved.from_canonical) {
                pushToast(`Продолжено с другого релиза: ${Math.floor(savedPos)}с`);
              }
            } else if (epSaved && epSaved.position_secs === 0 && epIdx > 0 && prevState?.episode_idx !== epIdx) {
              savedPos = 0;
              sameEp = false;
            }
          }
          const startSecs =
            startSecsOverride === 0
              ? undefined
              : typeof startSecsOverride === 'number' && startSecsOverride >= 5
                ? Math.floor(startSecsOverride)
                : autoResumeEnabled && rememberPos && sameEp && savedPos >= 5
                  ? Math.floor(savedPos)
                  : undefined;
          if (startSecsOverride === 0) {
            logUiAction('Плеер', 'ok', 'Запуск сначала (00:00)', `${row.title}${multiEp ? ` · С${epIdx}` : ''}`);
          } else if (typeof startSecsOverride === 'number' && startSecsOverride >= 5) {
            logUiAction(
              'Плеер',
              'ok',
              'Продолжить с позиции',
              `${row.title}${multiEp ? ` · С${epIdx}` : ''} · ${Math.floor(startSecsOverride)}с`
            );
          }

          const startTrackedPolling = (trackHash: string, sourceLabel: 'mpv' | 'vlc', startPosHint = 0) => {
            if (mpvPollTimerRef.current !== null) {
              window.clearInterval(mpvPollTimerRef.current);
              mpvPollTimerRef.current = null;
            }
            let polls = 0;
            let wasConnected = false;
            let lastSavedPos = -1;
            let lastPaused = false;
            let lastPos = 0;
            let lastDur = 0;
            let hasTickPos = false;

            const flushPos = (
              pos: number,
              dur: number,
              src: string,
              force = false,
              reason: 'close' | 'pause' | 'tick' = 'tick'
            ) => {
              if (!rememberPos) {
                if (reason === 'close') {
                  logUiAction('Плеер', 'ok', 'Сохранение позиции пропущено', `${row.title} · remember_position выкл (${src})`);
                }
                return;
              }
              const p = Math.floor(pos);
              const d = Math.floor(dur);
              if (p < 5) return;
              if (!force && lastSavedPos >= 0 && Math.abs(p - lastSavedPos) < 5) return;
              lastSavedPos = p;
              void parityBridge
                .saveMediaPosition({
                  infohash: trackHash,
                  title: row.title,
                  position_secs: p,
                  duration_secs: d,
                  episode_idx: epIdx,
                  episode_label: epLabel,
                  is_movie: !multiEp,
                  file_name: playFileName,
                  total_episodes: totalEps,
                  pos_updated_at: Date.now(),
                  is_exact: true,
                  canonical_key: playCanonKey,
                  source: src,
                })
                .then((saved) => {
                  if (reason === 'close') {
                    if (!saved) {
                      logUiAction(
                        'Плеер',
                        'warn',
                        'Сохранение позиции при закрытии без ответа',
                        `${row.title} · ${p}с (src=${src})`
                      );
                      return;
                    }
                    const note = saved.stale_ignored
                      ? 'отклонено LWW'
                      : saved.approx_blocked
                        ? 'удержано approx'
                        : saved.resume_text || `${saved.position_secs}с`;
                    logUiAction(
                      'Плеер',
                      saved.stale_ignored || saved.approx_blocked ? 'warn' : 'ok',
                      'Сохранена позиция при закрытии',
                      `${row.title} → ${note} (${saved.position_secs}с, src=${src})`
                    );
                  }
                })
                .catch((err) => {
                  if (reason === 'close') {
                    logUiAction('Плеер', 'warn', 'Ошибка сохранения позиции при закрытии', `${row.title} (${src})`, {
                      details: err instanceof Error ? err.message : String(err),
                    });
                  }
                });
            };

            setActiveVideoPlayback({ infohash: trackHash, source: sourceLabel, paused: false });
            const runPollTick = (thisPollId: number) => {
              if (mpvPollTimerRef.current !== thisPollId) return;
              polls += 1;
              if (unmountedRef.current || polls > 4320) {
                window.clearInterval(thisPollId);
                if (mpvPollTimerRef.current === thisPollId) mpvPollTimerRef.current = null;
                return;
              }
              void parityBridge
                .trackedPlayerStatus()
                .then((st) => {
                  if (mpvPollTimerRef.current !== thisPollId) return;
                  const activeSrc = st.backend === 'vlc' ? 'vlc' : sourceLabel;
                  if (!st.connected) {
                    if (wasConnected) {
                      if (hasTickPos) {
                        flushPos(lastPos, lastDur, activeSrc, true, 'close');
                      }
                      const closeSummary = hasTickPos
                        ? `${row.title} · посл. ${Math.floor(lastPos)}с (${activeSrc})`
                        : `${row.title} · до первого тика (старт ${Math.floor(startPosHint)}с, ${activeSrc})`;
                      logUiAction('Плеер', 'ok', 'Плеер закрыт', closeSummary);
                      setActiveVideoPlayback((prev) => (prev?.infohash === trackHash ? null : prev));
                      window.clearInterval(thisPollId);
                      if (mpvPollTimerRef.current === thisPollId) mpvPollTimerRef.current = null;
                    } else if (polls >= 30) {
                      logUiAction('Плеер', 'warn', 'Таймаут подключения к плееру', `${row.title} (${sourceLabel}) — 60с без ответа`, {
                        source: sourceLabel,
                        details: st.error_hint || undefined,
                      });
                      setActiveVideoPlayback((prev) => (prev?.infohash === trackHash ? null : prev));
                      window.clearInterval(thisPollId);
                      if (mpvPollTimerRef.current === thisPollId) mpvPollTimerRef.current = null;
                    }
                    return;
                  }
                  if (!wasConnected) {
                    wasConnected = true;
                    logUiAction('Плеер', 'ok', `Трекер позиции подключён (${activeSrc})`, row.title);
                  }
                  setActiveVideoPlayback((prev) =>
                    prev && prev.infohash === trackHash && prev.paused === st.paused && prev.source === activeSrc
                      ? prev
                      : { infohash: trackHash, source: activeSrc, paused: Boolean(st.paused) }
                  );
                  if (st.position_secs > 0) {
                    hasTickPos = true;
                    lastPos = st.position_secs;
                  }
                  lastDur = st.duration_secs || lastDur;
                  if (st.paused && !lastPaused && st.position_secs >= 5) {
                    flushPos(st.position_secs, st.duration_secs, activeSrc, true, 'pause');
                    logUiAction('Плеер', 'ok', `Пауза (${activeSrc})`, `${row.title} · ${Math.floor(st.position_secs)}с`);
                  } else if (st.position_secs >= 5) {
                    flushPos(st.position_secs, st.duration_secs, activeSrc, false, 'tick');
                  }
                  lastPaused = st.paused;
                })
                .catch((err) => {
                  if (polls >= 30) {
                    logUiAction('Плеер', 'warn', 'Таймаут подключения к плееру', `${row.title} (${sourceLabel}) — 60с без ответа`, {
                      source: sourceLabel,
                      details: err instanceof Error ? err.message : String(err),
                    });
                    setActiveVideoPlayback((prev) => (prev?.infohash === trackHash ? null : prev));
                    window.clearInterval(thisPollId);
                    if (mpvPollTimerRef.current === thisPollId) mpvPollTimerRef.current = null;
                  }
                });
            };
            const pollId = window.setInterval(() => runPollTick(pollId), 2000);
            mpvPollTimerRef.current = pollId;
            window.setTimeout(() => runPollTick(pollId), 900);
          };

          if (row.id.startsWith('rq-')) {
            const rqId = row.id.slice(3);
            if (hash && rememberPos) {
              void parityBridge
                .saveMediaPosition({
                  infohash: hash,
                  title: row.title,
                  episode_idx: epIdx,
                  episode_label: epLabel,
                  is_movie: !multiEp,
                  file_name: playFileName,
                  total_episodes: totalEps,
                  source: 'mpv',
                })
                .catch(() => undefined);
            }
            const msg = await tauriBridge.openLocalRqbitFile(
              rqId,
              Math.max(0, fileIndex - 1),
              customPath,
              startSecs,
              row.title,
              effectivePlayerMode
            );
            pushToast(msg);
            if (hash && !msg.includes('не отслеживается')) {
              const srcGuess = msg.toLowerCase().includes('vlc') ? 'vlc' : 'mpv';
              startTrackedPolling(hash, srcGuess, startSecs);
            }
            return;
          }

          const myLaunchGen = ++launchGenRef.current;
          const isSearchResult =
            row.id.startsWith('srch-') ||
            activeTab === 'search_and_top' ||
            activeTab === 'search' ||
            activeTab === 'top';
          if (isSearchResult && /^[0-9a-f]{32,40}$/i.test(row.infohash)) {
            showLaunchStatus({ phase: 'matrix', text: `Подключаю MatriX: ${row.title}…` });
            const added = await tauriBridge.addMatrixTorrent({
              link: `magnet:?xt=urn:btih:${row.infohash}`,
              title: row.title,
              category: 'Поиск',
            });
            if (launchGenRef.current !== myLaunchGen) return;
            setMediaRows((prev) => [
              added,
              ...prev.filter((r) => r.infohash.toLowerCase() !== added.infohash.toLowerCase()),
            ]);
          }
          if (playerUxCfg.auto_pick_single_file && rowEpisodes.length === 1) {
            logUiAction('Плеер', 'ok', 'Автовыбор единственного файла', `${row.title} (file=${fileIndex})`);
          }
          showLaunchStatus({ phase: 'hls', text: `Запускаю плеер: ${row.title}…` });
          const streamUrl = await tauriBridge.getMatrixStreamUrl(row.infohash, fileIndex);
          if (launchGenRef.current !== myLaunchGen) return;
          const fallbackReq: BuiltinHlsPlayerRequest = {
            mediaUrl: streamUrl,
            title: row.title,
            infohash: hash,
            episodeIdx: epIdx,
            episodeLabel: epLabel,
            isMovie: !multiEp,
            fileName: playFileName,
            totalEpisodes: totalEps,
            startSecs,
            rememberPosition: rememberPos,
            engine: playerUxCfg.builtin_player_engine,
            audioMode: 'aac',
            canonicalKey: playCanonKey,
          };
          try {
            const launched = await parityBridge.launchTrackedPlayer(
              streamUrl,
              row.title,
              startSecs,
              customPath,
              effectivePlayerMode
            );
            if (launchGenRef.current !== myLaunchGen) return;
            showLaunchStatus({ phase: 'playing', text: `Воспроизведение: ${row.title}` }, 2200);
            pushToast(launched.message);

            if (hash) {
              const initialSrc = launched.mode === 'vlc_http' ? 'vlc' : launched.mode === 'mpv_ipc' ? 'mpv' : 'external';
              if (rememberPos) {
                void parityBridge
                  .saveMediaPosition({
                    infohash: hash,
                    title: row.title,
                    episode_idx: epIdx,
                    episode_label: epLabel,
                    is_movie: !multiEp,
                    file_name: playFileName,
                    total_episodes: totalEps,
                    canonical_key: playCanonKey,
                    source: initialSrc,
                  })
                  .catch(() => undefined);
              }
              if (launched.tracked) {
                startTrackedPolling(hash, launched.mode === 'vlc_http' ? 'vlc' : 'mpv', startSecs);
              }
            }
          } catch (playerErr) {
            const errMsg = playerErr instanceof Error ? playerErr.message : String(playerErr);
            if (playerUxCfg.player_fallback_mode === 'builtin_hls') {
              logUiAction('Плеер', 'warn', 'Откат на встроенный HLS-плеер', `${row.title} | ${errMsg}`);
              showLaunchStatus({ phase: 'hls', text: 'Открываю встроенный HLS-плеер…' }, 2000);
              setBuiltinHlsRequest(fallbackReq);
              pushToast('Внешний плеер не найден — открыт встроенный HLS-плеер');
              return;
            }
            if (playerUxCfg.player_fallback_mode === 'ask') {
              logUiAction('Плеер', 'warn', 'Запрос резервного HLS-плеера', `${row.title} | ${errMsg}`);
              showLaunchStatus(null);
              setFallbackAskState({ request: fallbackReq, errorText: errMsg });
              return;
            }
            throw playerErr;
          }
        } catch (err) {
          const msg = err instanceof Error ? err.message : String(err);
          showLaunchStatus({ phase: 'error', text: `Ошибка запуска: ${msg}` }, 4500);
          pushToast(`Ошибка запуска: ${msg}`);
        }
      })();
      return;
    }
    tauriBridge.pushActivity({
      trace_id: `tr-play-${Date.now()}`,
      action_title: 'Запуск медиа',
      module: 'Плеер',
      status: 'ok',
      message: `Передано в libmpv (файл #${fileIndex}): ${row.title}`,
      source: row.tracker,
      duration_ms: 118,
    });
  };

  const handleUpdateNote = (id: string, note: string) => {
    const target = [...mediaRows, ...musicRows, ...searchRows, ...historyRows].find((r) => r.id === id);
    setMediaRows((prev) => prev.map((r) => (r.id === id ? { ...r, note } : r)));
    setMusicRows((prev) => prev.map((r) => (r.id === id ? { ...r, note } : r)));
    setSearchRows((prev) => prev.map((r) => (r.id === id ? { ...r, note } : r)));
    setHistoryRows((prev) => prev.map((r) => (r.id === id ? { ...r, note } : r)));
    if (target) {
      const h = target.infohash.toLowerCase();
      dbStatesRef.current[h] = { ...dbStatesRef.current[h], note };
      void tauriBridge.upsertMediaNote(target.infohash, note);
    }
  };

  const handleSaveNote = useCallback(
    (row: MediaRow) => {
      if (!row.infohash) {
        pushToast('Нет infohash для сохранения заметки');
        return;
      }
      const h = row.infohash.toLowerCase();
      dbStatesRef.current[h] = { ...dbStatesRef.current[h], note: row.note };
      void tauriBridge
        .upsertMediaNote(row.infohash, row.note)
        .then(() => pushToast('Заметка сохранена в SQLite'))
        .catch((err) =>
          pushToast(`Ошибка сохранения заметки: ${err instanceof Error ? err.message : String(err)}`)
        );
    },
    [pushToast]
  );

  const handleLoadRowFiles = useCallback(
    async (r: MediaRow) => {
      if (!isTauri) {
        pushToast(`Подгрузка файлов (preview): ${r.title}`);
        return;
      }
      if (!r.infohash && !r.magnet) {
        pushToast('Нет infohash/magnet для загрузки списка файлов');
        return;
      }
      const token = ++loadFilesTokenRef.current;
      const hashLow = (r.infohash || '').trim().toLowerCase();
      setLoadingFilesId(r.id);
      setLoadingFilesStatus(
        r.topic_url ? 'Ищу .torrent на RuTor…' : 'Проверяю кэш и MatriX…'
      );
      try {
        // 1. Fast read-only probe: MatriX cache → direct RuTor `.torrent` → iTorrents/Torrage (zero MatriX pollution)
        if (/^[0-9a-f]{32,40}$/.test(hashLow)) {
          const probe = await tauriBridge.inspectTorrentFiles(hashLow, true, r.topic_url);
          if (loadFilesTokenRef.current !== token) return;
          if (probe.files && probe.files.length > 0) {
            applyInspectedFiles(hashLow, probe.files, probe.media_type);
            setLoadingFilesStatus('');
            logUiAction(
              'Фильмы',
              'ok',
              'Список серий загружен',
              `${r.title} → файлов=${probe.files.length} (${probe.source})`
            );
            pushToast(`Загружено файлов (${probe.source}): ${probe.files.length}`);
            return;
          }
        }

        // 2. Fallback: add magnet to MatriX and poll for DHT metadata up to ~15s
        if (loadFilesTokenRef.current !== token) return;
        setLoadingFilesStatus('Добавляю в MatriX и жду метаданные от пиров…');
        const link =
          r.magnet && r.magnet.startsWith('magnet:')
            ? r.magnet
            : `magnet:?xt=urn:btih:${r.infohash}`;
        const added = await tauriBridge.addMatrixTorrent({
          link,
          title: r.title,
          category: r.type === 'Сериал' ? 'Сериалы' : 'Поиск',
        });
        if (loadFilesTokenRef.current !== token) return;
        const hLow = added.infohash.toLowerCase();
        setMediaRows((prev) => [
          added,
          ...prev.filter((x) => x.infohash.toLowerCase() !== hLow),
        ]);
        if (added.files && added.files.length > 0) {
          applyInspectedFiles(hLow, added.files, added.type);
          setLoadingFilesStatus('');
          logUiAction('Фильмы', 'ok', 'Список серий загружен', `${r.title} → файлов=${added.files.length} (matrix)`);
          pushToast(`Загружено файлов из MatriX: ${added.files.length}`);
          return;
        }

        const maxPolls = 10;
        let foundFiles: string[] = [];
        let foundType: string | undefined;
        for (let attempt = 1; attempt <= maxPolls; attempt++) {
          if (loadFilesTokenRef.current !== token) return;
          setLoadingFilesStatus(`Жду список серий от пиров (${attempt}/${maxPolls})…`);
          await new Promise((resolve) => window.setTimeout(resolve, 1500));
          if (loadFilesTokenRef.current !== token) return;
          const polled = await tauriBridge.inspectTorrentFiles(hLow, false);
          if (polled.files && polled.files.length > 0) {
            foundFiles = polled.files;
            foundType = polled.media_type;
            break;
          }
        }
        if (foundFiles.length > 0) {
          applyInspectedFiles(hLow, foundFiles, foundType);
          setLoadingFilesStatus('');
          logUiAction('Фильмы', 'ok', 'Список серий получен после опроса MatriX', `${r.title} → файлов=${foundFiles.length}`);
          pushToast(`Загружено файлов из MatriX: ${foundFiles.length}`);
        } else {
          setLoadingFilesStatus('Пиры пока не отдали список серий — попробуйте ещё раз через пару секунд.');
          logUiAction('Фильмы', 'warn', 'Таймаут ожидания серий от пиров', `${r.title} (${hLow.slice(0, 8)}) — 0 файлов после ${maxPolls} опросов`);
          pushToast(`Не удалось получить серии для «${r.title}» — попробуйте позже`);
        }
      } catch (err) {
        if (loadFilesTokenRef.current === token) {
          setLoadingFilesStatus('Ошибка загрузки списка серий.');
        }
        pushToast(`Ошибка загрузки серий: ${err instanceof Error ? err.message : String(err)}`);
      } finally {
        if (loadFilesTokenRef.current === token) {
          setLoadingFilesId((prev) => (prev === r.id ? null : prev));
        }
      }
    },
    [applyInspectedFiles, isTauri, pushToast]
  );

  const handleCastToTv = useCallback(
    (
      r: MediaRow,
      preferredControlUrl?: string,
      fileIdxOverride?: number,
      labelOverride?: string,
      startSecsOverride?: number
    ) => {
      if (dlnaCastInFlightRef.current) {
        logUiAction('Smart TV', 'skip', 'DLNA отправка уже выполняется', r.title);
        pushToast('Отправка на ТВ уже выполняется — подождите завершения');
        return;
      }
      dlnaCastInFlightRef.current = true;
      // Clear any previous TV remote right away so polling errors never show the old movie title.
      setDlnaSession(null);
      setActiveVideoPlayback((prev) => (prev?.source === 'dlna' ? null : prev));
      void (async () => {
        try {
          let effectiveRow = r;
          const isSearchRow =
            r.id.startsWith('srch-') ||
            activeTab === 'search_and_top' ||
            activeTab === 'search' ||
            activeTab === 'top';
          if (isTauri && isSearchRow && /^[0-9a-f]{32,40}$/i.test(r.infohash)) {
            const existingRow = mediaRowsRef.current.find(
              (x) => !x.id.startsWith('srch-') && x.infohash.toLowerCase() === r.infohash.toLowerCase()
            );
            if (existingRow) {
              effectiveRow = existingRow;
            } else {
              const added = await tauriBridge.addMatrixTorrent({
                link: r.magnet && r.magnet.startsWith('magnet:') ? r.magnet : `magnet:?xt=urn:btih:${r.infohash}`,
                title: r.title,
                category: 'Поиск',
              });
              effectiveRow = added;
              setMediaRows((prev) => [
                added,
                ...prev.filter((x) => x.infohash.toLowerCase() !== added.infohash.toLowerCase()),
              ]);
            }
          }
          const targetKey = effectiveRow.id.startsWith('rq-') ? effectiveRow.id : effectiveRow.infohash;
          const episodes = getEpisodeItems(effectiveRow);
          const dlnaHash = (effectiveRow.infohash || '').toLowerCase();
          const savedEpIdx = dlnaHash ? dbStatesRef.current[dlnaHash]?.episode_idx ?? 0 : 0;
          const inferredRawIdx =
            fileIdxOverride && fileIdxOverride >= 1
              ? fileIdxOverride
              : parseSavedEpisodeRawIdx(effectiveRow.resume, episodes, savedEpIdx) ??
                episodes[0]?.rawIdx ??
                1;
          const chosenEp = episodes.find((e) => e.rawIdx === inferredRawIdx);
          const fileName = chosenEp?.fileName || effectiveRow.files?.[inferredRawIdx - 1] || effectiveRow.files?.[0];
          const url = await tauriBridge.getLanStreamUrl(targetKey, inferredRawIdx, fileName);
          const cachedPreferred = preferredControlUrl || getPreferredDlnaTv();
          const freshCachedTv = cachedPreferred ? getCachedDlnaTv(cachedPreferred, 0) : getCachedDlnaTv(undefined, 10 * 60 * 1000);
          const savedCtrl = cachedPreferred || freshCachedTv?.control_url || '';
          const cachedCompat = getEffectiveDlnaCompat(savedCtrl, freshCachedTv, dlnaHash);
          const [playerCfg, dlnaAutoResumeRaw] = isTauri
            ? await Promise.all([
                modulesBridge.loadPlayer().catch(() => ({ remember_position: true })),
                parityBridge.getPlayerAutoResume(),
              ])
            : [{ remember_position: true }, true];
          const dlnaRememberPos = playerCfg.remember_position !== false;
          const dlnaAutoResume = dlnaAutoResumeRaw && dlnaRememberPos;
          const dlnaMultiEp = isLikelySeriesRow(effectiveRow) || episodes.length > 1;
          const dlnaCanonKey = buildCanonicalMediaKey(
            effectiveRow,
            !dlnaMultiEp,
            dlnaMultiEp ? inferredRawIdx : 0,
            fileName || ''
          );
          let dlnaSavedPos = 0;
          if (startSecsOverride === undefined && dlnaRememberPos && (dlnaHash || dlnaCanonKey)) {
            if (dlnaMultiEp || (dbStatesRef.current[dlnaHash]?.position_secs ?? 0) < 5) {
              const epSaved = await parityBridge.getMediaEpisodePosition(
                dlnaHash || '',
                dlnaMultiEp ? inferredRawIdx : 0,
                dlnaCanonKey
              );
              if (epSaved && epSaved.position_secs >= 5) {
                dlnaSavedPos = epSaved.position_secs;
                if (epSaved.from_canonical) {
                  pushToast(`ТВ: продолжено с другого релиза (${Math.floor(dlnaSavedPos)}с)`);
                }
              } else if (
                dlnaMultiEp &&
                (!fileIdxOverride || savedEpIdx === inferredRawIdx) &&
                (!savedEpIdx || savedEpIdx === inferredRawIdx)
              ) {
                dlnaSavedPos = dbStatesRef.current[dlnaHash]?.position_secs ?? 0;
              }
            } else {
              dlnaSavedPos = dbStatesRef.current[dlnaHash]?.position_secs ?? 0;
            }
          } else if (typeof startSecsOverride === 'number' && startSecsOverride >= 5) {
            dlnaSavedPos = Math.floor(startSecsOverride);
          }
          const dlnaStartSecs =
            startSecsOverride === 0
              ? undefined
              : typeof startSecsOverride === 'number' && startSecsOverride >= 5
                ? Math.floor(startSecsOverride)
                : dlnaAutoResume && dlnaSavedPos >= 5
                  ? Math.floor(dlnaSavedPos)
                  : undefined;
          const chosenLabel =
            labelOverride || chosenEp?.shortLabel || (dlnaMultiEp ? `С${inferredRawIdx}` : '');
          const castTitle =
            dlnaMultiEp && chosenLabel ? `${effectiveRow.title} · ${chosenLabel}` : effectiveRow.title;
          const dlnaEpCtx = {
            targetKey,
            episodeIdx: dlnaMultiEp ? inferredRawIdx : 0,
            episodeLabel: dlnaMultiEp ? chosenLabel : '',
            fileName: fileName || undefined,
            totalEpisodes: dlnaMultiEp ? episodes.length : 0,
            episodes:
              episodes.length > 0
                ? episodes.map((e) => ({
                    rawIdx: e.rawIdx,
                    label: e.label,
                    shortLabel: e.shortLabel,
                    fileName: e.fileName,
                  }))
                : undefined,
            isMovie: !dlnaMultiEp,
            autoResume: startSecsOverride === 0 ? false : dlnaAutoResume,
            rememberPosition: dlnaRememberPos,
            savedPositionSecs: dlnaSavedPos >= 5 ? Math.floor(dlnaSavedPos) : 0,
            canonicalKey: dlnaCanonKey || undefined,
          };
          if (mpvPollTimerRef.current !== null) {
            window.clearInterval(mpvPollTimerRef.current);
            mpvPollTimerRef.current = null;
          }
          const castWithAutoFallback = async (
            ctrl: string,
            protoHint: 'dlna' | 'cast' | 'kodi' | undefined,
            compat: ReturnType<typeof getEffectiveDlnaCompat>
          ) => {
            const proto: 'dlna' | 'cast' | 'kodi' =
              protoHint || (ctrl.startsWith('cast://') ? 'cast' : ctrl.startsWith('kodi://') ? 'kodi' : 'dlna');
            const initialMode: TvStreamMode =
              compat.effectiveStreamMode === 'hls'
                ? 'hls'
                : compat.effectiveStreamMode === 'mpegts' || compat.remuxMode === 'always'
                  ? 'mpegts'
                  : 'direct';
            const stages: TvStreamMode[] =
              compat.remuxMode === 'off'
                ? [initialMode === 'mpegts' && proto !== 'dlna' ? 'direct' : initialMode]
                : proto === 'cast'
                  ? initialMode === 'hls'
                    ? ['hls', 'direct']
                    : initialMode === 'direct'
                      ? ['direct', 'hls']
                      : ['auto', 'hls']
                  : proto === 'kodi'
                    ? initialMode === 'hls'
                      ? ['hls', 'direct']
                      : ['direct', 'hls']
                    : initialMode === 'hls'
                      ? ['hls', 'mpegts', 'direct']
                      : initialMode === 'mpegts'
                        ? ['mpegts', 'hls', 'direct']
                        : ['direct', 'mpegts', 'hls'];
            const modeLabel = (m: TvStreamMode) =>
              m === 'hls' ? 'HLS' : m === 'mpegts' ? 'MPEG-TS' : m === 'auto' ? 'Авто' : 'Direct';
            let lastErr: unknown = null;
            for (let i = 0; i < stages.length; i++) {
              const stage = stages[i];
              try {
                const res = await tvTransport.castMedia(ctrl, url, castTitle, {
                  posterUrl: effectiveRow.poster_url,
                  remuxLegacy: stage === 'mpegts' ? true : stage === 'direct' ? false : compat.remuxMode === 'always',
                  remuxMode: stage === 'mpegts' ? 'always' : stage === 'direct' ? 'off' : compat.remuxMode,
                  videoMode: stage === 'direct' ? 'off' : i > 0 && stage === 'hls' ? 'always' : compat.videoMode,
                  audioMode: stage === 'direct' ? 'auto' : compat.audioMode,
                  encoderMode: compat.encoderMode,
                  streamMode: stage,
                  isLegacyTv: compat.isLegacyTv,
                  isSamsung: compat.isSamsung,
                  startSecs: dlnaStartSecs,
                  protocol: protoHint,
                });
                if (i > 0) {
                  const won: 'direct' | 'mpegts' | 'hls' =
                    stage === 'hls' || res?.mode === 'hls' ? 'hls' : stage === 'mpegts' ? 'mpegts' : 'direct';
                  rememberDlnaWorkingMode(ctrl, won, {
                    infohash: dlnaHash,
                    isLegacyTv: compat.isLegacyTv,
                  });
                  logUiAction('Smart TV', 'ok', `${proto.toUpperCase()} автопереключение при старте сработало`, `${castTitle} → ${modeLabel(stage)}`);
                }
                return { castRes: res, usedMode: stage };
              } catch (err) {
                lastErr = err;
                const msg = err instanceof Error ? err.message : String(err);
                if (/MatriX вернул HTTP/i.test(msg) || i + 1 >= stages.length) {
                  throw err;
                }
                const nextStage = stages[i + 1];
                pushToast(`${modeLabel(stage)} не подошёл — пробую ${modeLabel(nextStage)}…`);
                logUiAction(
                  'Smart TV',
                  'retry',
                  `${proto.toUpperCase()} автооткат при старте: ${modeLabel(stage)} → ${modeLabel(nextStage)}`,
                  `${castTitle}: ${msg}`
                );
              }
            }
            throw lastErr ?? new Error('Не удалось отправить на ТВ');
          };
          if (isTauri) {
            if (savedCtrl) {
              try {
                const { castRes, usedMode } = await castWithAutoFallback(savedCtrl, freshCachedTv?.protocol, cachedCompat);
                if (effectiveRow.infohash) {
                  const h = effectiveRow.infohash.toLowerCase();
                  const protoTag = castRes?.protocol === 'cast' ? 'Cast' : castRes?.protocol === 'kodi' ? 'Kodi' : 'DLNA';
                  const nowEntry: MediaRow = {
                    ...effectiveRow,
                    studio: effectiveRow.studio || (freshCachedTv?.name ? `${protoTag} · ${freshCachedTv.name}` : protoTag),
                    date_ts: Date.now(),
                  };
                  setHistoryRows((prev) => [nowEntry, ...prev.filter((x) => x.infohash.toLowerCase() !== h)]);
                  void tauriBridge.recordHistoryPlay(nowEntry);
                }
                if (dlnaRemoteEnabled) {
                  setDlnaSession({
                    controlUrl: savedCtrl,
                    renderingControlUrl: freshCachedTv?.rendering_control_url || '',
                    tvName: freshCachedTv?.name || 'Smart TV',
                    mediaUrl: url,
                    title: effectiveRow.title,
                    infohash: effectiveRow.infohash,
                    posterUrl: effectiveRow.poster_url,
                    isLegacyTv: cachedCompat.isLegacyTv,
                    isSamsung: cachedCompat.isSamsung,
                    initialRemuxActive: Boolean(castRes?.remux_active),
                    initialOffsetSecs: castRes?.start_secs ?? 0,
                    initialDurationSecs: castRes?.duration_secs ?? 0,
                    protocol: castRes?.protocol,
                    streamMode: usedMode,
                    hlsSessionId: castRes?.hls_session_id,
                    initialCastDetail: castRes?.detail,
                    ...dlnaEpCtx,
                    startedAt: Date.now(),
                  });
                }
                if (effectiveRow.infohash) {
                  setActiveVideoPlayback({
                    infohash: effectiveRow.infohash.toLowerCase(),
                    source: 'dlna',
                    paused: false,
                    controlUrl: savedCtrl,
                  });
                }
                pushToast(`Отправлено на ТВ: ${castTitle}`);
                if (isTauri && telemetry.online) {
                  void tauriBridge.listMatrixTorrents().then((list) => {
                    setMediaRows(mergeDbStates(list));
                  });
                }
                if (deck.isPlaying) {
                  void modulesExtBridge
                    .loadMusicConfig()
                    .then((mc) => {
                      if (mc?.auto_pause_on_video) {
                        deck.pause();
                        pushToast('Музыка поставлена на паузу (отправка на ТВ)');
                      }
                    })
                    .catch(() => undefined);
                }
                return;
              } catch (castErr) {
                const msg = castErr instanceof Error ? castErr.message : String(castErr);
                // Do NOT blindly run discoverTvs + retry castUrlToTv when the saved TV failed or MatriX returned HTTP 4xx/5xx:
                // that doubled hangs to 53+s and locked Samsung UPnP.
                logUiAction('Smart TV', 'warn', 'Ошибка отправки на сохранённый ТВ', `${castTitle}: ${msg}`);
                throw new Error(msg);
              }
            }
            const tvs = await parityBridge.discoverAllTvs(2400).catch(() => []);
            if (tvs.length > 0) {
              const tvCompat = getEffectiveDlnaCompat(tvs[0].control_url, tvs[0], dlnaHash);
              const { castRes, usedMode } = await castWithAutoFallback(tvs[0].control_url, tvs[0].protocol, tvCompat);
              if (effectiveRow.infohash) {
                const h = effectiveRow.infohash.toLowerCase();
                const protoTag = castRes?.protocol === 'cast' ? 'Cast' : castRes?.protocol === 'kodi' ? 'Kodi' : 'DLNA';
                const nowEntry: MediaRow = {
                  ...effectiveRow,
                  studio: `${protoTag} · ${tvs[0].name}`,
                  date_ts: Date.now(),
                };
                setHistoryRows((prev) => [nowEntry, ...prev.filter((x) => x.infohash.toLowerCase() !== h)]);
                void tauriBridge.recordHistoryPlay(nowEntry);
              }
              if (dlnaRemoteEnabled) {
                setDlnaSession({
                  controlUrl: tvs[0].control_url,
                  renderingControlUrl: tvs[0].rendering_control_url || '',
                  tvName: tvs[0].name,
                  mediaUrl: url,
                  title: effectiveRow.title,
                  infohash: effectiveRow.infohash,
                  posterUrl: effectiveRow.poster_url,
                  isLegacyTv: tvCompat.isLegacyTv,
                  isSamsung: tvCompat.isSamsung,
                  initialRemuxActive: Boolean(castRes?.remux_active),
                  initialOffsetSecs: castRes?.start_secs ?? 0,
                  initialDurationSecs: castRes?.duration_secs ?? 0,
                  protocol: castRes?.protocol,
                  streamMode: usedMode,
                  hlsSessionId: castRes?.hls_session_id,
                  initialCastDetail: castRes?.detail,
                  ...dlnaEpCtx,
                  startedAt: Date.now(),
                });
              }
              if (effectiveRow.infohash) {
                setActiveVideoPlayback({
                  infohash: effectiveRow.infohash.toLowerCase(),
                  source: 'dlna',
                  paused: false,
                  controlUrl: tvs[0].control_url,
                });
              }
              pushToast(`Отправлено на ${tvs[0].name}: ${castTitle}`);
              if (isTauri && telemetry.online) {
                void tauriBridge.listMatrixTorrents().then((list) => {
                  setMediaRows(mergeDbStates(list));
                });
              }
              if (deck.isPlaying) {
                void modulesExtBridge
                  .loadMusicConfig()
                  .then((mc) => {
                    if (mc?.auto_pause_on_video) {
                      deck.pause();
                      pushToast('Музыка поставлена на паузу (отправка на ТВ)');
                    }
                  })
                  .catch(() => undefined);
              }
              return;
            }
          }
          navigator.clipboard?.writeText(url).catch(() => undefined);
          pushToast(`ТВ не найден — LAN-ссылка скопирована: ${url}`);
        } catch (err) {
          pushToast(`Ошибка Smart TV: ${err instanceof Error ? err.message : String(err)}`);
        } finally {
          dlnaCastInFlightRef.current = false;
        }
      })();
    },
    [activeTab, deck, dlnaRemoteEnabled, isTauri, mergeDbStates, pushToast, telemetry.online]
  );

  const handleDlnaSwitchEpisode = useCallback(
    async (rawIdx: number, label: string) => {
      if (!dlnaSession) return;
      const targetKey = dlnaSession.targetKey || dlnaSession.infohash || '';
      if (!targetKey) {
        pushToast('Не найден ключ раздачи для переключения серии');
        return;
      }
      try {
        const epOpt = dlnaSession.episodes?.find((e) => e.rawIdx === rawIdx);
        const url = await tauriBridge.getLanStreamUrl(targetKey, rawIdx, epOpt?.fileName);
        const epCompat = getEffectiveDlnaCompat(
          dlnaSession.controlUrl,
          {
            name: dlnaSession.tvName,
            is_legacy_tv: dlnaSession.isLegacyTv,
            is_samsung: dlnaSession.isSamsung,
          },
          dlnaSession.infohash
        );
        const remuxMode = epCompat.remuxMode;
        const remuxLegacy = remuxMode === 'always';
        const rememberEp = dlnaSession.rememberPosition !== false;
        const epCanonKey = dlnaSession.canonicalKey
          ? dlnaSession.canonicalKey.replace(/:(s\d+e\d+|e\d+|0)$/i, `:e${String(Math.max(1, rawIdx)).padStart(2, '0')}`)
          : '';
        let epSavedSecs = 0;
        if (rememberEp && (dlnaSession.infohash || epCanonKey)) {
          const epSaved = await parityBridge.getMediaEpisodePosition(
            dlnaSession.infohash || '',
            rawIdx,
            epCanonKey || undefined
          );
          if (epSaved && epSaved.position_secs >= 5) {
            epSavedSecs = Math.floor(epSaved.position_secs);
            if (epSaved.from_canonical) {
              pushToast(`ТВ: серия продолжена с другого релиза (${epSavedSecs}с)`);
            }
          }
        }
        const castTitle = `${dlnaSession.title} · ${label}`;
        const castRes = await tvTransport.castMedia(dlnaSession.controlUrl, url, castTitle, {
          posterUrl: dlnaSession.posterUrl,
          remuxLegacy,
          remuxMode,
          videoMode: epCompat.videoMode,
          audioMode: epCompat.audioMode,
          encoderMode: epCompat.encoderMode,
          streamMode: dlnaSession.streamMode ?? epCompat.effectiveStreamMode,
          isLegacyTv: epCompat.isLegacyTv,
          isSamsung: epCompat.isSamsung,
          startSecs: dlnaSession.autoResume && rememberEp && epSavedSecs >= 5 ? epSavedSecs : undefined,
          protocol: dlnaSession.protocol,
        });
        setDlnaSession((prev) =>
          prev
            ? {
                ...prev,
                mediaUrl: url,
                episodeIdx: rawIdx,
                episodeLabel: label,
                fileName: epOpt?.fileName,
                savedPositionSecs: epSavedSecs,
                initialRemuxActive: Boolean(castRes?.remux_active),
                initialOffsetSecs: castRes?.start_secs ?? 0,
                initialDurationSecs: castRes?.duration_secs ?? 0,
                hlsSessionId: castRes?.hls_session_id,
                canonicalKey: epCanonKey || prev.canonicalKey,
                startedAt: Date.now(),
              }
            : prev
        );
        if (dlnaSession.infohash && rememberEp) {
          void parityBridge
            .saveMediaPosition({
              infohash: dlnaSession.infohash,
              title: dlnaSession.title,
              position_secs: epSavedSecs,
              duration_secs: 0,
              episode_idx: rawIdx,
              episode_label: label,
              file_name: epOpt?.fileName || '',
              total_episodes: dlnaSession.totalEpisodes || dlnaSession.episodes?.length || 0,
              device_label: dlnaSession.tvName,
              pos_updated_at: epSavedSecs >= 5 ? Date.now() : 0,
              is_exact: true,
              canonical_key: epCanonKey || '',
              is_movie: false,
              source: 'dlna',
            })
            .catch(() => undefined);
        }
        pushToast(`ТВ переключён: ${castTitle}`);
      } catch (err) {
        pushToast(`Ошибка переключения серии: ${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [dlnaSession, pushToast]
  );

  const handleDlnaLoadEpisodes = useCallback(async () => {
    if (!dlnaSession) return;
    if (!isTauri) {
      pushToast('Подгрузка файлов (preview)');
      return;
    }
    const key = dlnaSession.targetKey || dlnaSession.infohash || '';
    if (!key) return;
    try {
      const link = key.startsWith('magnet:') ? key : `magnet:?xt=urn:btih:${key}`;
      const added = await tauriBridge.addMatrixTorrent({
        link,
        title: dlnaSession.title,
        category: dlnaSession.isMovie ? 'Поиск' : 'Сериалы',
      });
      const hLow = added.infohash.toLowerCase();
      setMediaRows((prev) => [
        added,
        ...prev.filter((x) => x.infohash.toLowerCase() !== hLow),
      ]);
      const epList = getEpisodeItems(added);
      applyInspectedFiles(hLow, added.files || [], epList.length > 1 ? 'Сериал' : undefined);
      const eps = epList.map((e) => ({
        rawIdx: e.rawIdx,
        label: e.label,
        shortLabel: e.shortLabel,
        fileName: e.fileName,
      }));
      setDlnaSession((prev) =>
        prev
          ? {
              ...prev,
              episodes: eps,
              isMovie: eps.length > 1 ? false : prev.isMovie,
            }
          : prev
      );
      pushToast(`Загружено серий/файлов для ТВ: ${eps.length}`);
    } catch (err) {
      pushToast(`Не удалось загрузить файлы из MatriX: ${err instanceof Error ? err.message : String(err)}`);
    }
  }, [applyInspectedFiles, dlnaSession, isTauri, pushToast]);

  const handleCastUrlToTv = useCallback(
    async (url: string, title: string, posterUrl?: string) => {
      try {
        const preferredCtrl = getPreferredDlnaTv();
        const cachedTv = preferredCtrl ? getCachedDlnaTv(preferredCtrl, 0) : getCachedDlnaTv(undefined, 10 * 60 * 1000);
        const savedCtrl = preferredCtrl || cachedTv?.control_url || '';
        const cachedCompat = getEffectiveDlnaCompat(savedCtrl, cachedTv);
        if (isTauri) {
          if (savedCtrl) {
            try {
              const castRes = await tvTransport.castMedia(savedCtrl, url, title, {
                posterUrl,
                remuxLegacy: cachedCompat.remuxMode === 'always',
                remuxMode: cachedCompat.remuxMode,
                videoMode: cachedCompat.videoMode,
                audioMode: cachedCompat.audioMode,
                encoderMode: cachedCompat.encoderMode,
                streamMode: cachedCompat.effectiveStreamMode,
                isLegacyTv: cachedCompat.isLegacyTv,
                isSamsung: cachedCompat.isSamsung,
                protocol: cachedTv?.protocol,
              });
              if (dlnaRemoteEnabled) {
                setDlnaSession({
                  controlUrl: savedCtrl,
                  renderingControlUrl: cachedTv?.rendering_control_url || '',
                  tvName: cachedTv?.name || 'Smart TV',
                  mediaUrl: url,
                  title,
                  posterUrl,
                  isLegacyTv: cachedCompat.isLegacyTv,
                  isSamsung: cachedCompat.isSamsung,
                  initialRemuxActive: Boolean(castRes?.remux_active),
                  initialOffsetSecs: castRes?.start_secs ?? 0,
                  initialDurationSecs: castRes?.duration_secs ?? 0,
                  protocol: castRes?.protocol,
                  streamMode: cachedCompat.effectiveStreamMode,
                  hlsSessionId: castRes?.hls_session_id,
                  startedAt: Date.now(),
                });
              }
              pushToast(`Отправлено на ${cachedTv?.name || 'ТВ'}: ${title}`);
              return;
            } catch {
              // Fallback to live discovery
            }
          }
          const tvs = await parityBridge.discoverAllTvs(2400).catch(() => []);
          if (tvs.length > 0) {
            const tvCompat = getEffectiveDlnaCompat(tvs[0].control_url, tvs[0]);
            const castRes = await tvTransport.castMedia(tvs[0].control_url, url, title, {
              posterUrl,
              remuxLegacy: tvCompat.remuxMode === 'always',
              remuxMode: tvCompat.remuxMode,
              videoMode: tvCompat.videoMode,
              audioMode: tvCompat.audioMode,
              encoderMode: tvCompat.encoderMode,
              streamMode: tvCompat.effectiveStreamMode,
              isLegacyTv: tvCompat.isLegacyTv,
              isSamsung: tvCompat.isSamsung,
              protocol: tvs[0].protocol,
            });
            if (dlnaRemoteEnabled) {
              setDlnaSession({
                controlUrl: tvs[0].control_url,
                renderingControlUrl: tvs[0].rendering_control_url || '',
                tvName: tvs[0].name,
                mediaUrl: url,
                title,
                posterUrl,
                isLegacyTv: tvCompat.isLegacyTv,
                isSamsung: tvCompat.isSamsung,
                initialRemuxActive: Boolean(castRes?.remux_active),
                initialOffsetSecs: castRes?.start_secs ?? 0,
                initialDurationSecs: castRes?.duration_secs ?? 0,
                protocol: castRes?.protocol,
                streamMode: tvCompat.effectiveStreamMode,
                hlsSessionId: castRes?.hls_session_id,
                startedAt: Date.now(),
              });
            }
            pushToast(`Отправлено на ${tvs[0].name}: ${title}`);
            return;
          }
        }
        navigator.clipboard?.writeText(url).catch(() => undefined);
        pushToast(`ТВ не найден — LAN-ссылка скопирована: ${url}`);
      } catch (err) {
        pushToast(`Ошибка Smart TV: ${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [dlnaRemoteEnabled, isTauri, pushToast]
  );

  const settingsSearch = useSettingsSearch(
    activeTab === 'constructor' ? 'layout' : settingsSubTab,
    (id) => {
      if (activeTab === 'constructor') setActiveTab('settings');
      setSettingsSubTab(id);
    },
    activeTab === 'settings' || activeTab === 'constructor'
  );

  const humWs = useHumWorkspace(humPlayer, pushToast, () => {
    if (inspectorOverlayRef.current) setOverlayInspOpen(true);
    else if (!layout.zones.inspector.visible) {
      updateLayout({
        ...layout,
        zones: { ...layout.zones, inspector: { ...layout.zones.inspector, visible: true } },
      });
    }
  });

  const libreWs = useLibreGetWorkspace(libreAudioPlayer, pushToast, handleCastUrlToTv, () => {
    if (inspectorOverlayRef.current) setOverlayInspOpen(true);
    else if (!layout.zones.inspector.visible) {
      updateLayout({
        ...layout,
        zones: { ...layout.zones, inspector: { ...layout.zones.inspector, visible: true } },
      });
    }
  });

  const activePlaylistControl = useMemo<ActivePlaylistControl | undefined>(() => {
    const onManage = () => openSettingsAt('playlists');
    if (activeTab === 'releases') {
      const lampaPlId = (lampaTvPrefs.lampa_playlist_id || '').trim();
      const options = [
        {
          id: 'Все',
          name: 'Все',
          count: mediaRows.length,
          isSystem: true,
          isLampa: !lampaPlId,
          lampaTargetId: '',
        },
        ...playlistsState.playlists.map((p) => ({
          id: p.name,
          name: p.name,
          count: (playlistsState.links[p.id] || []).length,
          isSystem: p.is_system,
          isLampa: lampaPlId === p.id,
          lampaTargetId: p.id,
        })),
      ];
      const curOpt = options.find((o) => o.id === releasePlaylist) || options[0];
      const returnToReleasePlaylist = (id: string) => {
        setInlineTabFeed((prev) => {
          if (!prev.releases) return prev;
          const next = { ...prev };
          delete next.releases;
          return next;
        });
        handleChangeReleasePlaylist(id);
      };
      return {
        currentId: curOpt.id,
        currentName: curOpt.name,
        currentCount: curOpt.count,
        dimmed: isRelFeedActive,
        dimmedHint: 'Сейчас открыт топ / поиск — нажмите, чтобы вернуться к библиотеке',
        options,
        onSelect: returnToReleasePlaylist,
        onPrimaryClick: () => returnToReleasePlaylist(curOpt.id),
        onToggleLampa: (targetId) => {
          if (!targetId) {
            if (lampaPlId) {
              patchLampaTvPrefs({ lampa_playlist_id: '' });
              pushToast('Lampa ТВ теперь получает все раздачи');
            }
            return;
          }
          handleToggleLampaPlaylist(targetId);
        },
        onManage,
      };
    }
    if (activeTab === 'offline_downloads') {
      const options = [
        { id: 'all', name: 'Все', count: dlCombinedPool.length, isSystem: true },
        ...dlPlaylistsState.playlists.map((p) => ({
          id: p.id,
          name: p.name,
          count: p.itemKeys.length,
          isSystem: Boolean(p.is_system || p.id === SYSTEM_FAVORITES_ID),
        })),
      ];
      const curOpt = options.find((o) => o.id === dlPlaylistId) || options[0];
      const returnToDlPlaylist = (id: string) => {
        setInlineTabFeed((prev) => {
          if (!prev.offline_downloads) return prev;
          const next = { ...prev };
          delete next.offline_downloads;
          return next;
        });
        setCheckedIds(new Set());
        setDlPlaylistId(id);
        setActiveLocalTabPlaylist('offline_downloads', id);
      };
      return {
        currentId: curOpt.id,
        currentName: curOpt.name,
        currentCount: curOpt.count,
        dimmed: isDlFeedActive,
        dimmedHint: 'Сейчас открыт топ / поиск — нажмите, чтобы вернуться к загрузкам',
        options,
        onSelect: returnToDlPlaylist,
        onPrimaryClick: () => returnToDlPlaylist(curOpt.id),
        onManage,
      };
    }
    if (activeTab === 'music_playlists') {
      const options = playlistsState.music_playlists.map((mp) => ({
        id: mp.id,
        name: mp.name,
        count: (musicPlaylistLinks[mp.id] || []).length || mp.track_count,
        isSystem: mp.id === SYSTEM_MUSIC_FAVORITES_ID,
      }));
      if (options.length === 0) return undefined;
      const curOpt = options.find((o) => o.id === selectedMusicPlaylistId) || options[0];
      const returnToMusicPlaylist = (id: string) => {
        setInlineTabFeed((prev) => {
          if (!prev.music) return prev;
          const next = { ...prev };
          delete next.music;
          return next;
        });
        setCheckedIds(new Set());
        setSelectedMusicPlaylistId(id);
        setLastUsedTabPlaylist('music_playlists', id);
      };
      return {
        currentId: curOpt.id,
        currentName: curOpt.name,
        currentCount: curOpt.count,
        dimmed: isMusicFeedActive,
        dimmedHint: 'Сейчас открыт поиск — нажмите, чтобы вернуться к плейлисту',
        options,
        onSelect: returnToMusicPlaylist,
        onPrimaryClick: () => returnToMusicPlaylist(curOpt.id),
        onManage,
      };
    }
    if (activeTab === 'hum') {
      const options = humWs.tabPlaylists.map((p) => ({
        id: p.id,
        name: p.name,
        count: p.id === SYSTEM_FAVORITES_ID ? humWs.likedTracks.length : p.itemKeys.length,
        isSystem: Boolean(p.is_system || p.id === SYSTEM_FAVORITES_ID),
      }));
      if (options.length === 0) return undefined;
      const curOpt =
        options.find((o) => o.id === humWs.libTab) ||
        { id: humWs.libTab, name: humWs.libTab === 'history' ? 'История' : options[0].name, count: humWs.rows.length };
      return {
        currentId: curOpt.id,
        currentName: curOpt.name,
        currentCount: curOpt.count,
        options,
        onSelect: (id) => humWs.setLibTab(id),
        onPrimaryClick: () => humWs.setLibTab(curOpt.id),
        onManage,
      };
    }
    if (activeTab === 'libreget') {
      const options = [
        { id: 'all', name: 'Все', count: libreWs.rows.length, isSystem: true },
        ...libreWs.tabPlaylists.map((p) => ({
          id: p.id,
          name: p.name,
          count: p.id === SYSTEM_FAVORITES_ID ? libreWs.favoriteItems.length : p.itemKeys.length,
          isSystem: Boolean(p.is_system || p.id === SYSTEM_FAVORITES_ID),
        })),
      ];
      const curId = libreWs.activePlaylistId || 'all';
      const curOpt = options.find((o) => o.id === curId) || options[0];
      const isLibreSearchActive = Boolean(libreWs.lastSearchQuery);
      const returnToLibrePlaylist = (id: string) => {
        if (libreWs.lastSearchQuery) {
          libreWs.setUrlInput('');
          void libreWs.handleSearch('', 'all');
        }
        libreWs.setFilter(
          id === 'all' ? 'all' : id === SYSTEM_FAVORITES_ID ? SYSTEM_FAVORITES_ID : `pl:${id}`
        );
      };
      return {
        currentId: curOpt.id,
        currentName: curOpt.name,
        currentCount: curOpt.count,
        dimmed: isLibreSearchActive,
        dimmedHint: 'Сейчас открыта подборка / поиск — нажмите, чтобы вернуться к плейлисту',
        options,
        onSelect: returnToLibrePlaylist,
        onPrimaryClick: () => returnToLibrePlaylist(curOpt.id),
        onManage,
      };
    }
    return undefined;
  }, [
    activeTab,
    dlCombinedPool.length,
    dlPlaylistId,
    dlPlaylistsState.playlists,
    handleChangeReleasePlaylist,
    handleToggleLampaPlaylist,
    humWs,
    isDlFeedActive,
    isMusicFeedActive,
    isRelFeedActive,
    lampaTvPrefs.lampa_playlist_id,
    libreWs,
    mediaRows.length,
    musicPlaylistLinks,
    openSettingsAt,
    patchLampaTvPrefs,
    playlistsState.links,
    playlistsState.music_playlists,
    playlistsState.playlists,
    pushToast,
    releasePlaylist,
    selectedMusicPlaylistId,
  ]);

  const moviesTopControl = useMemo<ActiveTopFeedControl | undefined>(() => {
    if (activeTab !== 'releases') return undefined;
    const feed = inlineTabFeed.releases;
    const mode = feed?.mode ?? 'library';
    const topMatch = MOVIES_TOP_ITEMS.find((it) => it.id === mode);
    const lastMatch = MOVIES_TOP_ITEMS.find((it) => it.id === lastMoviesTopId) || MOVIES_TOP_ITEMS[0];
    const isQuery = mode === 'query';
    const isActiveFeed = mode !== 'library';
    const label = isQuery
      ? `Поиск: «${(feed?.query || '').slice(0, 18)}»`
      : topMatch?.label || lastMatch.label;
    const targetId: MoviesTopFeedId = topMatch ? topMatch.id : lastMatch.id;
    return {
      eyebrow: 'Топы',
      menuTitle: 'Топы и подборки (Фильмы)',
      currentId: mode,
      currentLabel: label,
      currentIcon: isQuery ? 'search' : topMatch?.icon || lastMatch.icon,
      inactiveLabel: lastMatch.label,
      inactiveIcon: lastMatch.icon,
      primaryTitle: topMatch
        ? `Топы: ${topMatch.label}\nНажмите слева, чтобы обновить подборку`
        : `Топы: «${lastMatch.label}»\nНажмите слева, чтобы сразу открыть последний выбранный топ`,
      isActiveFeed,
      busy: moviesTopBusy || searchBusy,
      count: isActiveFeed ? feed?.rows.length : undefined,
      resetId: 'library',
      resetLabel: 'Моя библиотека',
      resetIcon: 'layers',
      resetTitle: 'Вернуться к вашей библиотеке и плейлистам MatriX',
      options: MOVIES_TOP_ITEMS.map((it) => ({
        id: it.id,
        label: it.label,
        icon: it.icon,
        title: it.title,
        group: it.group,
      })),
      onSelect: (id) => {
        void handleSelectMoviesTop(id as MoviesTopFeedId);
      },
      onPrimaryClick: () => {
        void handleSelectMoviesTop(targetId);
      },
      onReset: () => {
        setInlineTabFeed((prev) => {
          if (!prev.releases) return prev;
          const next = { ...prev };
          delete next.releases;
          return next;
        });
      },
    };
  }, [activeTab, handleSelectMoviesTop, inlineTabFeed.releases, lastMoviesTopId, moviesTopBusy, searchBusy]);

  const downloadsTopControl = useMemo<ActiveTopFeedControl | undefined>(() => {
    if (activeTab !== 'offline_downloads') return undefined;
    const feed = inlineTabFeed.offline_downloads;
    const mode = feed?.mode ?? 'library';
    const topMatch = DOWNLOADS_TOP_ITEMS.find((it) => it.id === mode);
    const lastMatch = DOWNLOADS_TOP_ITEMS.find((it) => it.id === lastDownloadsTopId) || DOWNLOADS_TOP_ITEMS[0];
    const isQuery = mode === 'query';
    const isActiveFeed = mode !== 'library';
    const label = isQuery
      ? `Поиск: «${(feed?.query || '').slice(0, 18)}»`
      : topMatch?.label || lastMatch.label;
    const targetId: DownloadsTopFeedId = topMatch ? topMatch.id : lastMatch.id;
    return {
      eyebrow: 'Топы RuTor',
      menuTitle: 'Категории RuTor /top (Оффлайн)',
      currentId: mode,
      currentLabel: label,
      currentIcon: isQuery ? 'search' : topMatch?.icon || lastMatch.icon,
      inactiveLabel: lastMatch.label,
      inactiveIcon: lastMatch.icon,
      primaryTitle: topMatch
        ? `Топы RuTor: ${topMatch.label}\nНажмите слева, чтобы обновить раздел`
        : `Топы RuTor: «${lastMatch.label}»\nНажмите слева, чтобы сразу открыть последний выбранный раздел`,
      isActiveFeed,
      busy: downloadsTopBusy || searchBusy,
      count: isActiveFeed ? feed?.rows.length : undefined,
      resetId: 'library',
      resetLabel: 'Мои загрузки',
      resetIcon: 'download',
      resetTitle: 'Вернуться к вашим оффлайн загрузкам (rqbit / MatriX)',
      options: DOWNLOADS_TOP_ITEMS.map((it) => ({
        id: it.id,
        label: it.label,
        icon: it.icon,
        title: it.title,
        group: it.group,
      })),
      onSelect: (id) => {
        void handleSelectDownloadsTop(id as DownloadsTopFeedId);
      },
      onPrimaryClick: () => {
        void handleSelectDownloadsTop(targetId);
      },
      onReset: () => {
        setInlineTabFeed((prev) => {
          if (!prev.offline_downloads) return prev;
          const next = { ...prev };
          delete next.offline_downloads;
          return next;
        });
      },
    };
  }, [activeTab, downloadsTopBusy, handleSelectDownloadsTop, inlineTabFeed.offline_downloads, lastDownloadsTopId, searchBusy]);

  const libreGetTopControl = useMemo<ActiveTopFeedControl | undefined>(() => {
    if (activeTab !== 'libreget') return undefined;
    const isAudio = libreWs.viewMode === 'audio';
    const presets = isAudio ? LIBREGET_AUDIO_PRESETS : LIBREGET_VIDEO_PRESETS;
    const lastId = isAudio ? lastLibreAudioTopId : lastLibreVideoTopId;
    const lastPreset =
      presets.find((p) => p.id === lastId && Boolean(p.query)) ||
      presets.find((p) => Boolean(p.query)) ||
      presets[0];
    const matched = presets.find(
      (p) => Boolean(p.query) && libreWs.lastSearchQuery === p.query
    );
    const isActiveFeed = Boolean(libreWs.lastSearchQuery);
    const targetPreset = matched || lastPreset;
    const applyPreset = (preset: (typeof presets)[number]) => {
      if (preset.query) {
        if (isAudio) {
          setLastLibreAudioTopId(preset.id);
          saveLastTopId(LAST_TOP_KEYS.libregetAudio, preset.id);
        } else {
          setLastLibreVideoTopId(preset.id);
          saveLastTopId(LAST_TOP_KEYS.libregetVideo, preset.id);
        }
      }
      libreWs.setMediaCategory(preset.cat);
      libreWs.setInputMode('search');
      if (preset.query) {
        libreWs.setUrlInput(preset.query);
        void libreWs.handleSearch(preset.query, preset.cat);
      } else if (libreWs.urlInput.trim() && !/^https?:\/\//i.test(libreWs.urlInput.trim())) {
        void libreWs.handleSearch(libreWs.urlInput, preset.cat);
      }
    };
    const eyebrow = isAudio ? 'Подборки' : 'Топ клипов';
    return {
      eyebrow,
      menuTitle: isAudio ? 'Аудио-подборки (LibreGet)' : 'Топ клипов (LibreGet)',
      currentId: matched?.id || (isActiveFeed ? 'query' : 'all'),
      currentLabel: matched?.label || (isActiveFeed ? `«${libreWs.lastSearchQuery.slice(0, 18)}»` : lastPreset.label),
      currentIcon: matched?.icon || (isActiveFeed ? 'search' : lastPreset.icon),
      inactiveLabel: lastPreset.label,
      inactiveIcon: lastPreset.icon,
      primaryTitle: matched
        ? `${eyebrow}: ${matched.label}\nНажмите слева, чтобы обновить подборку`
        : `${eyebrow}: «${lastPreset.label}»\nНажмите слева, чтобы сразу открыть последнюю выбранную подборку`,
      isActiveFeed,
      busy: libreWs.isSearching,
      count: isActiveFeed ? libreWs.searchResults.length : undefined,
      resetId: 'all',
      resetLabel: 'Все категории',
      resetIcon: 'layers',
      resetTitle: 'Сбросить подборку и показать все категории',
      options: presets.map((p) => ({
        id: p.id,
        label: p.label,
        icon: p.icon,
        title: p.title,
      })),
      onSelect: (id) => {
        const preset = presets.find((p) => p.id === id);
        if (preset) applyPreset(preset);
      },
      onPrimaryClick: () => applyPreset(targetPreset),
      onReset: () => {
        libreWs.setMediaCategory('all');
        libreWs.setUrlInput('');
        void libreWs.handleSearch('', 'all');
      },
    };
  }, [activeTab, lastLibreAudioTopId, lastLibreVideoTopId, libreWs]);

  const handleReorderTopWidgets = useCallback(
    (section: keyof TopStatusConfig['perSection'], nextIds: string[]) => {
      setTopStatusConfig((prev) => {
        const next: TopStatusConfig = {
          ...prev,
          perSection: { ...prev.perSection, [section]: nextIds },
        };
        saveTopStatusConfig(next);
        return next;
      });
    },
    []
  );

  const [lastAudioOwner, setLastAudioOwner] = useState<AudioOwnerId | null>(() =>
    readLastAudioOwner()
  );

  useEffect(() => {
    const onExclusive = (ev: Event) => {
      const owner = (ev as CustomEvent<{ owner?: string }>).detail?.owner;
      if (owner === 'music' || owner === 'hum' || owner === 'libreget') {
        setLastAudioOwner(owner);
        writeLastAudioOwner(owner);
      }
    };
    window.addEventListener('asrx:audio-exclusive', onExclusive);
    return () => window.removeEventListener('asrx:audio-exclusive', onExclusive);
  }, []);

  const handleToggleCheck = useCallback((id: string) => {
    setCheckedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }, []);

  const handleToggleCheckAll = useCallback(() => {
    const targetRows =
      activeTab === 'hum'
        ? humWs.rows
        : activeTab === 'libreget'
          ? libreWs.rows
          : visibleRows;
    setCheckedIds((prev) => {
      if (targetRows.length > 0 && targetRows.every((r) => prev.has(r.id))) {
        return new Set();
      }
      return new Set(targetRows.map((r) => r.id));
    });
  }, [activeTab, humWs.rows, libreWs.rows, visibleRows]);

  const clearSearchAfterTorrentAdd = useCallback(() => {
    setTabSearchQueries((prev) => {
      if (!prev.releases && !prev.offline_downloads) return prev;
      const next = { ...prev };
      delete next.releases;
      delete next.offline_downloads;
      return next;
    });
    setSearchTabQuery((prev) => (/^magnet:\?|^[0-9a-f]{32,40}$/i.test(prev.trim()) ? '' : prev));
  }, []);
  clearSearchAfterTorrentAddRef.current = clearSearchAfterTorrentAdd;

  const applyResolvedMetaToApp = useCallback(
    (
      targetRow: MediaRow,
      meta: NonNullable<Awaited<ReturnType<typeof metadataBridge.resolveMediaMetadata>>>,
      forceOverwrite = false
    ) => {
      const resDesc = (meta.description || '').trim();
      const isRawDesc = (d?: string | null) => {
        const s = (d || '').trim();
        return !s || /^источник:/i.test(s) || /^загружено напрямую из/i.test(s);
      };
      const resolveYear = (cur: number, rawName: string | undefined, title: string) => {
        const my = meta.year;
        if (!my || my <= 1900) return cur;
        if (forceOverwrite) return my;
        if (cur <= 1900) return my;
        if (cur === 2025 && my !== 2025 && !/(?:^|[^\d])2025(?:[^\d]|$)/.test(`${rawName || ''} ${title || ''}`)) {
          return my;
        }
        return cur;
      };
      const apply = (prev: MediaRow[]) =>
        prev.map((item) => {
          if (item.id !== targetRow.id && !isSameTitleAndYear(item, targetRow)) return item;
          const nextPoster = forceOverwrite
            ? meta.poster_url || item.poster_url || undefined
            : item.poster_url || meta.poster_url || undefined;
          const nextImdbId = forceOverwrite
            ? meta.imdb_id || item.imdb_id || undefined
            : item.imdb_id || meta.imdb_id || undefined;
          const nextKpId = forceOverwrite
            ? meta.kp_id || item.kp_id || undefined
            : item.kp_id || meta.kp_id || undefined;
          const nextTopicUrl = forceOverwrite
            ? meta.topic_url || item.topic_url || undefined
            : item.topic_url || meta.topic_url || undefined;
          const nextKp = forceOverwrite
            ? meta.kp_rating ?? item.kp ?? null
            : item.kp ?? meta.kp_rating ?? null;
          const nextImdb = forceOverwrite
            ? meta.imdb_rating ?? item.imdb ?? null
            : item.imdb ?? meta.imdb_rating ?? null;
          const nextYear = resolveYear(item.year, item.raw_name, item.title);
          const nextDescription =
            resDesc && (forceOverwrite || isRawDesc(item.description))
              ? resDesc
              : item.description;
          if (
            nextPoster === item.poster_url &&
            nextImdbId === item.imdb_id &&
            nextKpId === item.kp_id &&
            nextTopicUrl === item.topic_url &&
            nextKp === item.kp &&
            nextImdb === item.imdb &&
            nextYear === item.year &&
            nextDescription === item.description
          ) {
            return item;
          }
          return {
            ...item,
            poster_url: nextPoster,
            imdb_id: nextImdbId,
            kp_id: nextKpId,
            topic_url: nextTopicUrl,
            kp: nextKp,
            imdb: nextImdb,
            year: nextYear,
            description: nextDescription,
          };
        });
      setMediaRows(apply);
      setSearchRows(apply);
      setInlineTabFeed((prev) =>
        prev.releases
          ? { ...prev, releases: { ...prev.releases, rows: apply(prev.releases.rows) } }
          : prev
      );
      setRqbitRows(apply);
      setHistoryRows(apply);
      const updatedForCache: MediaRow = {
        ...targetRow,
        poster_url: forceOverwrite
          ? meta.poster_url || targetRow.poster_url || undefined
          : targetRow.poster_url || meta.poster_url || undefined,
        imdb_id: forceOverwrite
          ? meta.imdb_id || targetRow.imdb_id || undefined
          : targetRow.imdb_id || meta.imdb_id || undefined,
        kp_id: forceOverwrite
          ? meta.kp_id || targetRow.kp_id || undefined
          : targetRow.kp_id || meta.kp_id || undefined,
        topic_url: forceOverwrite
          ? meta.topic_url || targetRow.topic_url || undefined
          : targetRow.topic_url || meta.topic_url || undefined,
        kp: forceOverwrite
          ? meta.kp_rating ?? targetRow.kp ?? null
          : targetRow.kp ?? meta.kp_rating ?? null,
        imdb: forceOverwrite
          ? meta.imdb_rating ?? targetRow.imdb ?? null
          : targetRow.imdb ?? meta.imdb_rating ?? null,
        year: resolveYear(targetRow.year, targetRow.raw_name, targetRow.title),
        description:
          resDesc && (forceOverwrite || isRawDesc(targetRow.description))
            ? resDesc
            : targetRow.description,
      };
      const isSearchTarget = targetRow.id.startsWith('srch-') || isRelFeedActive;
      if (isSearchTarget) {
        saveSearchMetaFromRow(
          updatedForCache,
          forceOverwrite ? 'search_manual_refresh' : 'search_inspector'
        );
      } else {
        setPlaylistMetaCache((prev) => updatePlaylistMetaCache(prev, [updatedForCache]));
        if (isTauri) {
          const metaRec = buildPlaylistMetaRecord(
            updatedForCache,
            forceOverwrite ? 'meta_manual_refresh' : 'meta_inspector'
          );
          if (metaRec) {
            const mergedMeta = mergeSqliteMetaRecord(sqliteMetaCacheRef.current[metaRec.infohash], metaRec);
            sqliteMetaCacheRef.current[mergedMeta.infohash] = mergedMeta;
            playlistMetaSavedSigRef.current.set(
              mergedMeta.infohash,
              `${mergedMeta.poster_url || ''}|${mergedMeta.kp ?? ''}|${mergedMeta.imdb ?? ''}|${mergedMeta.topic_url || ''}|${mergedMeta.kp_id ?? ''}|${mergedMeta.imdb_id || ''}|${(mergedMeta.description || '').slice(0, 60)}`
            );
            void tauriBridge.savePlaylistMetaEntry(mergedMeta);
          }
        }
      }
    },
    [isRelFeedActive, isTauri, saveSearchMetaFromRow]
  );

  const handleRowAction = useCallback(
    (actionId: string, row: MediaRow) => {
      const toggleField = (field: 'in_lib' | 'liked' | 'watched', labelOn: string, labelOff: string) => {
        const updater = (prev: MediaRow[]) =>
          prev.map((r) => (r.id === row.id || (row.infohash && r.infohash.toLowerCase() === row.infohash.toLowerCase()) ? { ...r, [field]: !row[field] } : r));
        setMediaRows(updater);
        setSearchRows(updater);
        setMusicRows(updater);
        setRqbitRows(updater);
        setHistoryRows(updater);
        const nowOn = !row[field];
        const h = (row.infohash || '').toLowerCase();
        if (h) {
          dbStatesRef.current[h] = { ...dbStatesRef.current[h], [field]: nowOn };
          void tauriBridge.toggleMediaFlag(row.infohash, field, nowOn);
        }
        pushToast(`${nowOn ? labelOn : labelOff}: ${row.title}`);
      };

      switch (actionId) {
        case 'act_play':
        case 'act_resume':
          handlePlayRow(row);
          break;
        case 'act_favorite': {
          if (activeTab === 'offline_downloads' && !isMusicRow(row)) {
            const dlKey = (row.infohash || row.id || '').trim().toLowerCase();
            if (!dlKey) break;
            const res = toggleLocalTabPlaylistItem('offline_downloads', SYSTEM_FAVORITES_ID, dlKey, undefined, row);
            setDlPlaylistsState(loadLocalTabPlaylists('offline_downloads'));
            logUiAction('Офлайн загрузки', 'ok', res.assignedNow ? 'Добавлено в ★ Избранное' : 'Убрано из ★ Избранного', row.title);
            pushToast(`${res.assignedNow ? 'В ★ Избранном' : 'Убрано из ★ Избранного'}: ${row.title}`);
            break;
          }
          if (isMusicRow(row) || isMusic) {
            const nowOn = !row.liked;
            toggleField('liked', 'В ★ Избранном', 'Убрано из ★ Избранного');
            if (isMusicRow(row)) {
              recordMusicFeedback(row, nowOn ? 'like' : 'unlike');
            }
            if (isTauri) {
              void modulesExtBridge
                .toggleMusicPlaylistTrack(SYSTEM_MUSIC_FAVORITES_ID, row, nowOn)
                .then(async () => {
                  await refreshPlaylists();
                  if (activeTabRef.current === 'music_playlists' && selectedMusicPlaylistId === SYSTEM_MUSIC_FAVORITES_ID) {
                    const refreshed = await modulesExtBridge.listMusicPlaylistTracks(SYSTEM_MUSIC_FAVORITES_ID).catch(() => []);
                    setMusicPlaylistTracks(mergeDbStates(refreshed));
                  }
                })
                .catch(() => undefined);
            }
            break;
          }
          const h = (row.infohash || '').trim().toLowerCase();
          const hasSysFav = playlistsState.playlists.some((p) => p.id === SYSTEM_FAVORITES_ID);
          const currentlyFav =
            h && hasSysFav
              ? (playlistsState.links[SYSTEM_FAVORITES_ID] || []).some((x) => x.trim().toLowerCase() === h)
              : Boolean(row.in_lib);
          const nowOn = !currentlyFav;
          const updater = (prev: MediaRow[]) =>
            prev.map((r) =>
              r.id === row.id || (h && r.infohash.toLowerCase() === h)
                ? { ...r, in_lib: nowOn }
                : r
            );
          setMediaRows(updater);
          setSearchRows(updater);
          setRqbitRows(updater);
          setHistoryRows(updater);
          if (h) {
            dbStatesRef.current[h] = { ...dbStatesRef.current[h], in_lib: nowOn };
            void tauriBridge.toggleMediaFlag(row.infohash, 'in_lib', nowOn).catch((err) => {
              const msg = err instanceof Error ? err.message : String(err);
              logUiAction('Таблица', 'error', 'Ошибка сохранения ★ Избранное', `${row.title}: ${msg}`);
              pushToast(`Ошибка сохранения «★ Избранное»: ${msg}`);
            });
            if (isTauri) {
              void (async () => {
                try {
                  let targetHash = h;
                  if (nowOn) {
                    try {
                      targetHash = await ensureRowInMatrix(row, SYSTEM_FAVORITES_NAME);
                    } catch {
                      // fallback to SQLite even if MatriX is unavailable
                    }
                    persistPlaylistMetaSnapshot(row, 'favorite_add', targetHash);
                  }
                  if (nowOn && !isFreshAddSource()) {
                    const srcPlId =
                      activeTabRef.current === 'releases' && releasePlaylist !== 'Все'
                        ? playlistsState.playlists.find((p) => p.name === releasePlaylist)?.id || null
                        : null;
                    await tauriBridge.transferTorrentPlaylist(srcPlId, SYSTEM_FAVORITES_ID, targetHash, false, true);
                  } else {
                    await tauriBridge.toggleTorrentPlaylist(SYSTEM_FAVORITES_ID, targetHash, nowOn);
                  }
                  await refreshPlaylists();
                } catch (err) {
                  const msg = err instanceof Error ? err.message : String(err);
                  logUiAction('Плейлисты', 'error', 'Ошибка синхронизации ★ Избранное', `${row.title}: ${msg}`);
                  pushToast(`Ошибка синхронизации «★ Избранное»: ${msg}`);
                }
              })();
            }
          }
          logUiAction('Таблица', 'ok', nowOn ? 'Добавлено в ★ Избранное' : 'Убрано из ★ Избранного', row.title);
          pushToast(`${nowOn ? 'В ★ Избранном' : 'Убрано из ★ Избранного'}: ${row.title}`);
          break;
        }
        case 'act_like': {
          const nowOn = !row.liked;
          toggleField('liked', 'Нравится', 'Лайк снят');
          if (isMusicRow(row)) {
            recordMusicFeedback(row, nowOn ? 'like' : 'unlike');
          }
          if (isTauri && (isMusicRow(row) || isMusic)) {
            const favPromise =
              nowOn && !isFreshAddSource()
                ? modulesExtBridge.transferMusicPlaylistTrack(
                    activeTabRef.current === 'music_playlists' ? selectedMusicPlaylistId || null : null,
                    SYSTEM_MUSIC_FAVORITES_ID,
                    row,
                    false,
                    true
                  )
                : modulesExtBridge.toggleMusicPlaylistTrack(SYSTEM_MUSIC_FAVORITES_ID, row, nowOn);
            void favPromise
              .then(async () => {
                await refreshPlaylists();
                if (activeTabRef.current === 'music_playlists' && selectedMusicPlaylistId === SYSTEM_MUSIC_FAVORITES_ID) {
                  const refreshed = await modulesExtBridge.listMusicPlaylistTracks(SYSTEM_MUSIC_FAVORITES_ID).catch(() => []);
                  setMusicPlaylistTracks(mergeDbStates(refreshed));
                }
              })
              .catch(() => undefined);
          }
          if (isTauri && !row.liked && row.stream_url && (row.type === 'Трек' || row.type === 'Альбом')) {
            void modulesExtBridge
              .loadMusicConfig()
              .then((mc) => {
                if (!mc?.auto_download_liked) return;
                return modulesExtBridge
                  .saveMusicTrackOffline(row.stream_url!, row.artist || 'Unknown', row.title)
                  .then((savedPath) => {
                    setMusicRows((prev) =>
                      prev.map((r) => (r.id === row.id ? { ...r, offline_state: 'offline' } : r))
                    );
                    pushToast(`Лайк сохранён офлайн: ${savedPath}`);
                  });
              })
              .catch(() => undefined);
          }
          break;
        }
        case 'act_watched':
          toggleField('watched', 'Просмотрено', 'Снята отметка просмотрено');
          break;
        case 'act_save_offline':
          if (isTauri && row.stream_url && row.offline_state !== 'offline') {
            pushToast(`Сохранение трека: ${row.title}…`);
            void modulesExtBridge
              .saveMusicTrackOffline(row.stream_url, row.artist || 'Unknown', row.title)
              .then((savedPath) => {
                setMusicRows((prev) =>
                  prev.map((r) => (r.id === row.id ? { ...r, offline_state: 'offline' } : r))
                );
                pushToast(`Трек сохранён: ${savedPath}`);
              })
              .catch((err) =>
                pushToast(`Ошибка сохранения: ${err instanceof Error ? err.message : String(err)}`)
              );
            break;
          }
          setMusicRows((prev) =>
            prev.map((r) =>
              r.id === row.id
                ? { ...r, offline_state: r.offline_state === 'offline' ? 'online' : 'offline' }
                : r
            )
          );
          pushToast(
            row.offline_state === 'offline'
              ? `Удалено из офлайна: ${row.title}`
              : `Сохранено офлайн: ${row.title}`
          );
          break;
        case 'act_download': {
          if (isMusic || row.type === 'Трек') {
            if (isTauri && row.stream_url && row.offline_state !== 'offline') {
              pushToast(`Сохранение трека: ${row.title}…`);
              void modulesExtBridge
                .saveMusicTrackOffline(row.stream_url, row.artist || 'Unknown', row.title)
                .then((savedPath) => {
                  setMusicRows((prev) =>
                    prev.map((r) => (r.id === row.id ? { ...r, offline_state: 'offline' } : r))
                  );
                  pushToast(`Трек сохранён: ${savedPath}`);
                })
                .catch((err) =>
                  pushToast(`Ошибка сохранения: ${err instanceof Error ? err.message : String(err)}`)
                );
            } else {
              pushToast(
                row.offline_state === 'offline'
                  ? `Трек уже сохранён офлайн: ${row.title}`
                  : `У трека «${row.title}» нет прямой ссылки для скачивания`
              );
            }
            break;
          }
          const magnetLink =
            row.magnet && row.magnet.trim().startsWith('magnet:')
              ? row.magnet.trim()
              : /^[0-9a-z]{32,40}$/i.test(row.infohash)
                ? `magnet:?xt=urn:btih:${row.infohash}`
                : '';
          if (isTauri) {
            if (!magnetLink) {
              logUiAction('Загрузки', 'warn', 'Нет magnet-ссылки', row.title);
              pushToast(`Нет magnet-ссылки для «${row.title}»`);
              break;
            }
            const dlBackend = String(downloadCfg.backend || 'rqbit').toLowerCase();
            logUiAction('Загрузки', 'ok', `Кнопка «Скачать» (${dlBackend})`, row.title);
            if (dlBackend === 'matrix') {
              pushToast(`Добавление в MatriX: ${row.title}…`);
              void tauriBridge
                .addMatrixTorrent({ link: magnetLink, title: row.title, category: row.playlist || SYSTEM_FAVORITES_NAME })
                .then((added) => {
                  setMediaRows((prev) => [
                    added,
                    ...prev.filter((r) => r.infohash.toLowerCase() !== added.infohash.toLowerCase()),
                  ]);
                  pushToast(`Добавлено в MatriX: ${added.title}`);
                })
                .catch((err) => {
                  const msg = err instanceof Error ? err.message : String(err);
                  logUiAction('MatriX', 'error', 'Ошибка добавления раздачи', `${row.title}: ${msg}`);
                  pushToast(`Ошибка MatriX: ${msg}`);
                });
              break;
            }
            pushToast(`Добавление в rqbit: ${row.title}…`);
            void tauriBridge
              .rqbitAddTorrent(magnetLink)
              .then(() => {
                void refreshRqbit();
                pushToast(`Добавлено в «Загрузки (Офлайн)»: ${row.title}`);
              })
              .catch((err) => {
                const msg = err instanceof Error ? err.message : String(err);
                logUiAction('rqbit', 'error', 'Ошибка добавления в rqbit', `${row.title}: ${msg}`);
                pushToast(`Ошибка rqbit: ${msg}`);
              });
            break;
          }
          setMediaRows((prev) =>
            prev.map((r) =>
              r.id === row.id
                ? { ...r, status: 'Загрузка', progress: Math.max(r.progress, 12) }
                : r
            )
          );
          pushToast(`Добавлено в «Загрузки офлайн»: ${row.title}`);
          break;
        }
        case 'act_dislike': {
          const prev = musicRows;
          recordMusicFeedback(row, 'dislike');
          setMusicRows((cur) => cur.filter((x) => x.id !== row.id));
          if (deck.currentTrack?.id === row.id) deck.nextTrack(true);
          showUndo(`Скрыто из волны: ${row.title}`, () => {
            recordMusicFeedback(row, 'undislike');
            setMusicRows(prev);
            setUndoAction(null);
          });
          break;
        }
        case 'act_queue_add':
          setMusicRows((prev) => {
            const rest = prev.filter((x) => x.id !== row.id);
            return [...rest, row];
          });
          pushToast(`В конец очереди: ${row.title}`);
          break;
        case 'act_play_next':
          setMusicRows((prev) => {
            const rest = prev.filter((x) => x.id !== row.id);
            const curIdx = rest.findIndex((x) => x.id === deck.currentTrack?.id);
            const insertAt = curIdx >= 0 ? curIdx + 1 : 0;
            rest.splice(insertAt, 0, row);
            return rest;
          });
          pushToast(`Сыграет следующим: ${row.title}`);
          break;
        case 'act_add_playlist':
          setPlaylistPicker({
            row,
            anchor: { x: Math.max(24, Math.round(window.innerWidth / 2 - 134)), y: 120 },
          });
          break;
        case 'act_lyrics': {
          const url = `https://www.google.com/search?q=${encodeURIComponent(`${row.artist || ''} ${row.title} текст песни`)}`;
          void tauriBridge.openExternalUrl(url).catch((err) => {
            pushToast(`Ошибка открытия ссылки: ${err instanceof Error ? err.message : String(err)}`);
          });
          pushToast(`Поиск текста: ${row.title}`);
          break;
        }
        case 'act_add_matrix':
          if (!isTauri) {
            pushToast(`Добавление в MatriX (preview): ${row.title}`);
            break;
          }
          void (async () => {
            try {
              const link =
                row.magnet && row.magnet.startsWith('magnet:')
                  ? row.magnet
                  : `magnet:?xt=urn:btih:${row.infohash}`;
              const added = await tauriBridge.addMatrixTorrent({ link, title: row.title, category: 'Поиск' });
              setMediaRows((prev) => [added, ...prev.filter((x) => x.infohash.toLowerCase() !== added.infohash.toLowerCase())]);
              setSearchRows((prev) =>
                prev.map((x) =>
                  x.infohash.toLowerCase() === added.infohash.toLowerCase() ? { ...x, files: added.files } : x
                )
              );
              pushToast(`Загружено файлов из MatriX: ${added.files.length}`);
            } catch (err) {
              pushToast(`Ошибка MatriX: ${err instanceof Error ? err.message : String(err)}`);
            }
          })();
          break;
        case 'act_pause': {
          if (isTauri && !row.id.startsWith('rq-')) {
            logUiAction('Загрузки', 'skip', 'Пауза недоступна для недобавленной раздачи', `${row.title} (${row.id})`);
            pushToast(`Сначала добавьте «${row.title}» в загрузки (кнопка «Скачать»).`);
            break;
          }
          const isRowPaused =
            row.paused === true || row.status === 'Пауза' || row.status === 'Ошибка';
          if (isTauri && row.id.startsWith('rq-')) {
            const nextAction = isRowPaused ? 'start' : 'pause';
            void tauriBridge
              .rqbitControlTorrent(row.id.slice(3), nextAction)
              .then(() => refreshRqbit())
              .then(() => {
                logUiAction(
                  'Загрузки',
                  'ok',
                  isRowPaused ? 'Продолжена загрузка (rqbit)' : 'Пауза загрузки (rqbit)',
                  `${row.title} (${row.id}) · action=${nextAction}`
                );
                pushToast(`${isRowPaused ? 'Продолжено' : 'На паузе'}: ${row.title}`);
              })
              .catch((err) => {
                void refreshRqbit();
                logUiAction(
                  'Загрузки',
                  'error',
                  'Ошибка паузы/старта (rqbit)',
                  `${row.title}: ${err instanceof Error ? err.message : String(err)}`
                );
                pushToast(`Ошибка ${isRowPaused ? 'запуска' : 'паузы'}: ${err instanceof Error ? err.message : String(err)}`);
              });
            break;
          }
          const nextStatus = isRowPaused
            ? row.progress >= 100
              ? 'Раздаётся'
              : 'Загрузка'
            : 'Пауза';
          setMediaRows((prev) =>
            prev.map((r) =>
              r.id === row.id ? { ...r, paused: !isRowPaused, status: nextStatus } : r
            )
          );
          logUiAction(
            'Загрузки',
            'ok',
            isRowPaused ? 'Продолжена загрузка' : 'Пауза загрузки',
            `${row.title} (${row.id}) -> ${nextStatus}`
          );
          pushToast(`${isRowPaused ? 'Продолжено' : 'На паузе'}: ${row.title}`);
          break;
        }
        case 'act_seed':
          if (isTauri && row.id.startsWith('rq-')) {
            const nextAction = row.status === 'Загрузка' || row.status === 'Раздаётся' ? 'pause' : 'start';
            void tauriBridge
              .rqbitControlTorrent(row.id.slice(3), nextAction)
              .then(() => refreshRqbit())
              .then(() => pushToast(`${nextAction === 'start' ? 'Запущено / раздаётся' : 'На паузе'}: ${row.title}`))
              .catch((err) => {
                void refreshRqbit();
                pushToast(`Ошибка rqbit: ${err instanceof Error ? err.message : String(err)}`);
              });
            break;
          }
          setMediaRows((prev) =>
            prev.map((r) =>
              r.id === row.id
                ? { ...r, status: r.status === 'Пауза' ? 'Раздаётся' : 'Пауза' }
                : r
            )
          );
          pushToast(`Состояние изменено: ${row.title}`);
          break;
        case 'act_lan': {
          const lanBase = `http://${lanInfo.lanIp}:${lanInfo.port}`;
          if (isTauri && (row.id.startsWith('rq-') || row.infohash)) {
            void tauriBridge
              .getLanStreamUrl(row.id.startsWith('rq-') ? row.id : row.infohash, 1, row.files?.[0])
              .then((lanUrl) => {
                navigator.clipboard?.writeText(lanUrl).catch(() => undefined);
                pushToast(`LAN-ссылка скопирована: ${lanUrl}`);
              })
              .catch(() => {
                const fallback = `${lanBase}/play/${row.infohash}`;
                navigator.clipboard?.writeText(fallback).catch(() => undefined);
                pushToast(`LAN-ссылка скопирована: ${fallback}`);
              });
            break;
          }
          const lanUrl = row.id.startsWith('rq-') ? `${lanBase}/offline.m3u` : `${lanBase}/play/${row.infohash}`;
          navigator.clipboard?.writeText(lanUrl).catch(() => undefined);
          pushToast(`LAN-ссылка скопирована: ${lanUrl}`);
          break;
        }
        case 'act_reveal':
          void tauriBridge
            .revealDownloadsFolder(row.id.startsWith('rq-') ? row.output_folder : undefined)
            .then((msg) => pushToast(`Открыто: ${msg}`))
            .catch((err) => pushToast(`Ошибка папки: ${err instanceof Error ? err.message : String(err)}`));
          break;
        case 'act_tv':
          handleCastToTv(row);
          break;
        case 'act_versions': {
          // Strip leaked director names / bilingual concatenated suffixes / trailing parentheticals from "Все версии" query.
          let vQuery = (row.title || '')
            .replace(/\s*\[[^\]]*\]\s*/g, ' ')
            .replace(/\s*\([^)]*\)\s*$/g, '')
            .trim();
          const slashIdx = vQuery.indexOf('/');
          if (slashIdx > 1) vQuery = vQuery.slice(0, slashIdx).trim();
          // When a title concatenates Russian + English (+ leaked author like "Ярроу"), keep the Russian title.
          const bilingualMatch = vQuery.match(/^([А-Яа-яЁё0-9:,.'!?\s-]{3,}?)\s+[A-Za-z]{2,}\s+[A-Za-z]{2,}.*$/);
          if (bilingualMatch) {
            const ruLead = bilingualMatch[1].trim();
            if (ruLead.length >= 3) vQuery = ruLead;
          }
          const artistTokens = (row.artist || '')
            .split(/[,;/|]+/)
            .flatMap((part) => part.trim().split(/\s+/))
            .map((tok) => tok.trim().toLowerCase())
            .filter((tok) => tok.length >= 4);
          if (artistTokens.length > 0) {
            const parts = vQuery.split(/\s+/);
            while (parts.length > 1 && artistTokens.includes(parts[parts.length - 1].toLowerCase().replace(/[^a-zа-яё]/gi, ''))) {
              parts.pop();
            }
            vQuery = parts.join(' ').trim();
          }
          if (!vQuery) vQuery = row.title;
          setActiveTab('releases');
          setTabSearchQueries((prev) => ({ ...prev, releases: vQuery }));
          runSearchQuery(vQuery, 'movies', 'releases');
          break;
        }
        case 'act_trailer': {
          if (isNonMediaTorrentRow(row)) {
            pushToast(`Трейлеры не используются для «${row.type}».`);
            break;
          }
          const directTrailer = row.trailer_url?.trim();
          const url =
            directTrailer && /^https?:\/\//i.test(directTrailer)
              ? directTrailer
              : `https://www.youtube.com/results?search_query=${encodeURIComponent(`${row.title} ${row.year > 1900 ? row.year : ''} трейлер`.trim())}`;
          logUiAction(
            'Таблица',
            'ok',
            'Открыт трейлер',
            `${row.title}${directTrailer && /^https?:\/\//i.test(directTrailer) ? ' (прямая ссылка)' : ' (поиск YouTube)'}`
          );
          void tauriBridge.openExternalUrl(url).catch((err) => {
            pushToast(`Ошибка открытия трейлера: ${err instanceof Error ? err.message : String(err)}`);
          });
          pushToast(`Открытие трейлера: ${row.title}`);
          break;
        }
        case 'act_share': {
          let link =
            row.magnet && row.magnet.trim().startsWith('magnet:')
              ? row.magnet.trim()
              : `magnet:?xt=urn:btih:${row.infohash}`;
          if (!/[?&]dn=/i.test(link) && row.title?.trim()) {
            link += `&dn=${encodeURIComponent(row.title.trim())}`;
          }
          navigator.clipboard?.writeText(link).catch(() => undefined);
          logUiAction('Таблица', 'ok', 'Скопирована ссылка Поделиться (&dn)', row.title);
          pushToast(`Ссылка скопирована для отправки: ${row.title}`);
          break;
        }
        case 'act_readd': {
          if (activeTab === 'trash') {
            const trashKey = row.trash_key || (row.id.startsWith('trash-') ? row.id.slice(6) : row.id);
            void handleRestoreTrashKeys([trashKey]);
            break;
          }
          const link =
            row.magnet && row.magnet.trim().startsWith('magnet:')
              ? row.magnet.trim()
              : /^[0-9a-f]{32,40}$/i.test(row.infohash)
                ? `magnet:?xt=urn:btih:${row.infohash}`
                : '';
          if (!link) {
            pushToast(`Нет magnet-ссылки для «${row.title}»`);
            break;
          }
          if (!isTauri) {
            pushToast(`Повторно добавлено в MatriX (preview): ${row.title}`);
            break;
          }
          void tauriBridge
            .addMatrixTorrent({ link, title: row.title, category: row.playlist || SYSTEM_FAVORITES_NAME })
            .then((added) => {
              setMediaRows((prev) => [
                added,
                ...prev.filter((x) => x.infohash.toLowerCase() !== added.infohash.toLowerCase()),
              ]);
              pushToast(`Добавлено в MatriX: ${added.title}`);
            })
            .catch((err) =>
              pushToast(`Ошибка MatriX: ${err instanceof Error ? err.message : String(err)}`)
            );
          break;
        }
        case 'act_open_web': {
          const urlMatch = (row.description || '').match(/https?:\/\/[^\s)>"']+/i);
          const url = urlMatch
            ? urlMatch[0]
            : `https://www.google.com/search?q=${encodeURIComponent(`${row.title} ${row.year > 1900 ? row.year : ''}`.trim())}`;
          void tauriBridge.openExternalUrl(url).catch((err) => {
            pushToast(`Ошибка открытия ссылки: ${err instanceof Error ? err.message : String(err)}`);
          });
          pushToast(`Открыта страница: ${row.title}`);
          break;
        }
        case 'act_copy_magnet': {
          const magnet = `magnet:?xt=urn:btih:${row.infohash}`;
          navigator.clipboard?.writeText(magnet).catch(() => undefined);
          pushToast(`Magnet скопирован: ${row.title}`);
          break;
        }
        case 'act_copy_hash':
          navigator.clipboard?.writeText(row.infohash).catch(() => undefined);
          pushToast(`InfoHash скопирован: ${row.infohash.slice(0, 10)}…`);
          break;
        case 'act_refresh': {
          const k = metaAttemptKey(row);
          if (posterInFlightRef.current.has(k)) {
            pushToast(`Уже обновляется: ${row.title}`);
            break;
          }
          if (!isTauri) {
            pushToast(`Инфо обновлено: ${row.title}`);
            break;
          }
          logUiAction(
            activeTab === 'offline_downloads' ? 'Офлайн загрузки' : 'Таблица',
            'ok',
            'Обновить инфо (строка)',
            `${row.title} (${row.id.startsWith('rq-') ? 'rqbit' : 'MatriX'})`
          );
          if (row.id.startsWith('rq-')) {
            void refreshRqbit().then(() => pushToast(`Данные rqbit обновлены: ${row.title}`)).catch((err) => {
              pushToast(`Ошибка обновления rqbit: ${err instanceof Error ? err.message : String(err)}`);
            });
          } else if (!row.not_in_matrix && row.infohash) {
            void tauriBridge
              .refreshMatrixTorrent(row.infohash)
              .then((fresh) => {
                if (fresh) {
                  setMediaRows((prev) => prev.map((x) => (x.id === row.id ? { ...x, ...fresh } : x)));
                }
                pushToast(`Инфо обновлено из MatriX: ${row.title}`);
              })
              .catch((err) =>
                pushToast(`Ошибка обновления: ${err instanceof Error ? err.message : String(err)}`)
              );
            void refreshSeedsForRows([row], true);
          } else if (row.infohash) {
            void refreshSeedsForRows([row], true);
          }
          const skipMeta = isNonMediaTorrentRow(row) || isMusicRow(row);
          if (skipMeta || !row.title) {
            if (row.not_in_matrix && !row.id.startsWith('rq-')) {
              pushToast(`Торрент-инфо обновлено: ${row.title}`);
            }
            break;
          }
          posterInFlightRef.current.add(k);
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
                applyResolvedMetaToApp(row, res, true);
                markMetaCheckedResult(
                  k,
                  (res.poster_url || row.poster_url) && (res.kp_rating != null || res.imdb_rating != null)
                    ? 'ok'
                    : 'partial'
                );
                pushToast(
                  res.poster_url || res.kp_rating != null || res.imdb_rating != null
                    ? `Инфо и метаданные обновлены: ${row.title}`
                    : `Новые метаданные не найдены: ${row.title}`
                );
              } else {
                pushToast(`Метаданные не найдены: ${row.title}`);
              }
            })
            .catch((err) => {
              pushToast(`Ошибка обновления метаданных: ${err instanceof Error ? err.message : String(err)}`);
            })
            .finally(() => {
              posterInFlightRef.current.delete(k);
            });
          break;
        }
        case 'act_remove_list':
        case 'act_delete_disk': {
          const activePlObj =
            activeTab === 'releases' && releasePlaylist !== 'Все'
              ? playlistsState.playlists.find((p) => p.name === releasePlaylist)
              : undefined;
          const activeMusicPlObj =
            activeTab === 'music_playlists' && selectedMusicPlaylistId
              ? playlistsState.music_playlists.find((p) => p.id === selectedMusicPlaylistId)
              : undefined;
          const activeDlPlObj =
            activeTab === 'offline_downloads' && dlPlaylistId && dlPlaylistId !== 'all'
              ? dlPlaylistsState.playlists.find((p) => p.id === dlPlaylistId)
              : undefined;
          const activePlId = activePlObj?.id || activeMusicPlObj?.id || activeDlPlObj?.id || '';
          const activePlName = activePlObj?.name || activeMusicPlObj?.name || activeDlPlObj?.name || releasePlaylist;

          if (activeTab === 'trash') {
            setPendingDelete({
              actionId: 'act_delete_disk',
              row,
              title: 'Удалить навсегда из корзины?',
              description: 'Запись будет удалена без возможности восстановления.',
              confirmLabel: 'Удалить навсегда',
              variant: 'danger',
              mode: 'trash_forever',
            });
            break;
          }
          if (actionId === 'act_remove_list' && activeTab === 'favorites') {
            setPendingDelete({
              actionId,
              row,
              title: 'Убрать из избранного?',
              description: 'Запись будет убрана только из «Избранного». Из MatriX и с диска она не удаляется.',
              confirmLabel: 'Убрать из избранного',
              variant: 'warn',
              mode: 'favorite_remove',
            });
            break;
          }
          if (actionId === 'act_remove_list' && activeTab === 'history') {
            setPendingDelete({
              actionId,
              row,
              title: 'Убрать из истории?',
              description: 'Запись переместится в Корзину (можно восстановить). Сама раздача в MatriX не удаляется.',
              confirmLabel: 'Убрать из истории',
              variant: 'warn',
              mode: 'history_remove',
            });
            break;
          }
          if (
            actionId === 'act_remove_list' &&
            activePlId &&
            (Boolean(row.infohash) || activeTab === 'music_playlists' || activeTab === 'offline_downloads')
          ) {
            setPendingDelete({
              actionId,
              row,
              title: `Убрать из плейлиста «${activePlName}»?`,
              description:
                activeTab === 'music_playlists'
                  ? 'Трек будет убран только из этого музыкального плейлиста.'
                  : activeTab === 'offline_downloads'
                    ? 'Запись будет убрана только из этого плейлиста загрузок. Файлы и задача rqbit останутся.'
                    : 'Запись будет убрана только из этого плейлиста. В MatriX и остальных разделах она останется.',
              confirmLabel: 'Убрать из плейлиста',
              variant: 'warn',
              mode: 'playlist_only',
              activePlId,
              activePlName,
            });
            break;
          }
          if (row.id.startsWith('rq-')) {
            const isDisk = actionId === 'act_delete_disk';
            setPendingDelete({
              actionId,
              row,
              title: isDisk ? 'Удалить загрузку и файлы с диска?' : 'Убрать из списка загрузок?',
              description: isDisk
                ? 'Задача rqbit и скачанные файлы будут удалены с диска. Копия записи сохранится в Корзине.'
                : 'Задача уберётся из списка rqbit, но скачанные файлы останутся на диске.',
              confirmLabel: isDisk ? 'Удалить с диска' : 'Убрать из списка',
              variant: isDisk ? 'danger' : 'warn',
              mode: isDisk ? 'rqbit_delete' : 'rqbit_forget',
            });
            break;
          }
          if (actionId === 'act_delete_disk') {
            setPendingDelete({
              actionId,
              row,
              title: 'Удалить фильм отовсюду?',
              description: !row.not_in_matrix
                ? 'Раздача будет удалена из MatriX и всех плейлистов одним нажатием. Копия записи сохранится в Корзине.'
                : 'Запись будет удалена из всех плейлистов одним нажатием. Копия сохранится в Корзине.',
              confirmLabel: 'Удалить отовсюду',
              variant: 'danger',
              mode: !row.not_in_matrix ? 'matrix_delete' : 'list_remove',
              activePlId,
              activePlName,
            });
            break;
          }
          setPendingDelete({
            actionId,
            row,
            title: 'Удалить фильм отовсюду?',
            description: 'Запись удалится из плейлистов и переместится в Корзину (можно восстановить).',
            confirmLabel: 'Удалить отовсюду',
            variant: 'warn',
            mode: 'list_remove',
            activePlId,
            activePlName,
          });
          break;
        }
        default:
          pushToast(`Действие (${actionId}): ${row.title}`);
          tauriBridge.pushActivity({
            trace_id: `tr-act-${Date.now()}`,
            action_title: `Действие: ${actionId}`,
            module: isMusic ? 'Музыка' : 'Таблица',
            status: 'ok',
            message: `${row.title} (${row.tracker})`,
            source: isTauri ? 'Rust Core' : 'Mock IPC',
            duration_ms: 14,
          });
      }
    },
    [
      activeTab,
      applyResolvedMetaToApp,
      deck.currentTrack?.id,
      deck.nextTrack,
      dlPlaylistId,
      dlPlaylistsState.playlists,
      downloadCfg.backend,
      ensureRowInMatrix,
      handleCastToTv,
      handlePlayRow,
      handleRestoreTrashKeys,
      isMusic,
      isMusicRow,
      isTauri,
      lanInfo,
      mergeDbStates,
      musicRows,
      playlistsState.links,
      playlistsState.music_playlists,
      playlistsState.playlists,
      pushToast,
      recordMusicFeedback,
      refreshPlaylists,
      refreshRqbit,
      refreshSeedsForRows,
      releasePlaylist,
      runSearchQuery,
      selectedMusicPlaylistId,
      showUndo,
    ]
  );

  const executePendingDelete = useCallback(() => {
    const req = pendingDelete;
    if (!req) return;
    setPendingDelete(null);
    const { row, mode, activePlId, activePlName } = req;
    logUiAction('Таблица', mode === 'matrix_delete' || mode === 'rqbit_delete' || mode === 'trash_forever' ? 'warn' : 'ok', `Подтверждено: ${req.confirmLabel}`, `${row.title} (mode=${mode})`);
    if (mode === 'trash_forever') {
      const trashKey = row.trash_key || (row.id.startsWith('trash-') ? row.id.slice(6) : row.id);
      void tauriBridge
        .deleteTrashItems([trashKey])
        .then(() => {
          setTrashRows((prev) => prev.filter((r) => r.id !== row.id));
          pushToast(`Удалено из корзины навсегда: ${row.title}`);
        })
        .catch((err) =>
          pushToast(`Ошибка удаления: ${err instanceof Error ? err.message : String(err)}`)
        );
      return;
    }
    if (mode === 'favorite_remove') {
      const nextVal = false;
      setMediaRows((prev) => prev.map((r) => (r.id === row.id ? { ...r, in_lib: nextVal } : r)));
      setSearchRows((prev) => prev.map((r) => (r.id === row.id ? { ...r, in_lib: nextVal } : r)));
      if (isTauri && row.infohash) {
        const h = row.infohash.toLowerCase();
        dbStatesRef.current[h] = { ...dbStatesRef.current[h], in_lib: nextVal };
        void tauriBridge.toggleMediaFlag(row.infohash, 'in_lib', nextVal);
      }
      pushToast(`Убрано из избранного: ${row.title}`);
      return;
    }
    if (mode === 'history_remove') {
      const prevHistory = historyRows;
      setHistoryRows((prev) => prev.filter((r) => r.id !== row.id));
      void sendRowsToTrash([row], 'history');
      if (isTauri && row.infohash) {
        void tauriBridge.removeHistoryRow(row.infohash);
      }
      showUndo(`Перемещено в корзину: ${row.title}`, () => {
        setHistoryRows(prevHistory);
        const k = `history:${(row.infohash || row.id).toLowerCase()}`;
        void tauriBridge.restoreTrashItems([k]).then(() => refreshTrash());
        setUndoAction(null);
      });
      return;
    }
    if (mode === 'playlist_only' && activePlId) {
      if (activeTab === 'music_playlists') {
        void modulesExtBridge
          .toggleMusicPlaylistTrack(activePlId, row, false)
          .then(async () => {
            if (activePlId === SYSTEM_MUSIC_FAVORITES_ID) {
              setMusicRows((prev) => prev.map((r) => (r.id === row.id ? { ...r, liked: false } : r)));
            }
            await refreshPlaylists();
            const refreshed = await modulesExtBridge.listMusicPlaylistTracks(activePlId).catch(() => []);
            setMusicPlaylistTracks(mergeDbStates(refreshed));
            pushToast(`Убрано из муз. плейлиста «${activePlName || ''}»: ${row.title}`);
          })
          .catch((err) => pushToast(`Ошибка муз. плейлиста: ${err instanceof Error ? err.message : String(err)}`));
        return;
      }
      if (activeTab === 'offline_downloads') {
        const dlKey = (row.infohash || row.id || '').trim().toLowerCase();
        if (dlKey) {
          toggleLocalTabPlaylistItem('offline_downloads', activePlId, dlKey, false);
          setDlPlaylistsState(loadLocalTabPlaylists('offline_downloads'));
          pushToast(`Убрано из плейлиста «${activePlName || ''}»: ${row.title}`);
        }
        return;
      }
      if (row.infohash) {
        const h = row.infohash.trim().toLowerCase();
        if (activePlId === SYSTEM_FAVORITES_ID) {
          dbStatesRef.current[h] = { ...dbStatesRef.current[h], in_lib: false };
          setMediaRows((prev) => prev.map((r) => (r.infohash.trim().toLowerCase() === h ? { ...r, in_lib: false } : r)));
          void tauriBridge.toggleMediaFlag(h, 'in_lib', false);
        }
        void tauriBridge
          .toggleTorrentPlaylist(activePlId, row.infohash, false)
          .then(() => refreshPlaylists())
          .then(() => pushToast(`Убрано из плейлиста «${activePlName || ''}»: ${row.title}`))
          .catch((err) => pushToast(`Ошибка плейлиста: ${err instanceof Error ? err.message : String(err)}`));
        return;
      }
    }
    if (mode === 'rqbit_forget' || mode === 'rqbit_delete') {
      const rqId = row.id.slice(3);
      if (mode === 'rqbit_delete') {
        void sendRowsToTrash([row], activeTab, activePlId);
      }
      if (isTauri) {
        void tauriBridge
          .rqbitControlTorrent(rqId, mode === 'rqbit_delete' ? 'delete' : 'forget')
          .then(() => refreshRqbit())
          .catch((err) => pushToast(`Ошибка rqbit: ${err instanceof Error ? err.message : String(err)}`));
      }
      pushToast(mode === 'rqbit_delete' ? `Удалено с диска (сохранено в Корзине): ${row.title}` : `Убрано из списка (файлы на диске сохранены): ${row.title}`);
      return;
    }
    // One-click delete everywhere (matrix_delete or list_remove): remove from ALL playlists + MatriX + keep copy in Trash.
    void sendRowsToTrash([row], activeTab, activePlId);
    const prevMedia = mediaRows;
    const prevMusic = musicRows;
    const delHash = (row.infohash || '').trim().toLowerCase();
    const linkedPlIds: string[] = delHash
      ? Array.from(
          new Set([
            ...Object.entries(playlistsState.links)
              .filter(([, hashes]) => hashes.some((x) => x.trim().toLowerCase() === delHash))
              .map(([pid]) => pid),
            ...(activePlId ? [activePlId] : []),
          ])
        )
      : [];
    setMediaRows((prev) => prev.filter((r) => r.id !== row.id && (!delHash || (r.infohash || '').trim().toLowerCase() !== delHash)));
    setMusicRows((prev) => prev.filter((r) => r.id !== row.id));
    if (isTauri && delHash && linkedPlIds.length > 0) {
      if (linkedPlIds.includes(SYSTEM_FAVORITES_ID)) {
        dbStatesRef.current[delHash] = { ...dbStatesRef.current[delHash], in_lib: false };
        void tauriBridge.toggleMediaFlag(delHash, 'in_lib', false);
      }
      void Promise.all(
        linkedPlIds.map((pid) => tauriBridge.toggleTorrentPlaylist(pid, delHash, false).catch(() => undefined))
      ).then(() => refreshPlaylists());
    }
    logUiAction(
      'Таблица',
      mode === 'matrix_delete' ? 'warn' : 'ok',
      'Удаление отовсюду',
      `${row.title} · плейлистов=${linkedPlIds.length} · matrix=${mode === 'matrix_delete' && !row.not_in_matrix}`
    );
    if (mode === 'matrix_delete' && isTauri && !row.not_in_matrix) {
      void tauriBridge
        .removeMatrixTorrent(row.infohash)
        .then(() => {
          pushToast(
            linkedPlIds.length > 0
              ? `Удалено отовсюду (MatriX + плейлистов: ${linkedPlIds.length}, копия в Корзине): ${row.title}`
              : `Удалено из MatriX (копия в Корзине): ${row.title}`
          );
        })
        .catch((err) => {
          const msg = err instanceof Error ? err.message : String(err);
          setMediaRows(prevMedia);
          setMusicRows(prevMusic);
          void refreshPlaylists();
          logUiAction('Фильмы', 'error', 'Ошибка удаления из MatriX', `${row.title}: ${msg}`);
          pushToast(`Не удалось удалить из MatriX: ${msg}`);
        });
    } else {
      showUndo(`Удалено отовсюду (в Корзине): ${row.title}`, () => {
        setMediaRows(prevMedia);
        setMusicRows(prevMusic);
        if (isTauri && delHash && linkedPlIds.length > 0) {
          void Promise.all(
            linkedPlIds.map((pid) => tauriBridge.toggleTorrentPlaylist(pid, delHash, true).catch(() => undefined))
          ).then(() => refreshPlaylists());
        }
        const k = `${activeTab}:${(row.infohash || row.id).toLowerCase()}`;
        void handleRestoreTrashKeys([k]);
        setUndoAction(null);
      });
    }
  }, [activeTab, handleRestoreTrashKeys, historyRows, isTauri, mediaRows, mergeDbStates, musicRows, pendingDelete, playlistsState.links, pushToast, refreshPlaylists, refreshRqbit, refreshTrash, sendRowsToTrash, showUndo]);

  const handleToggleInspector = useCallback(() => {
    if (inspectorOverlay) {
      setOverlayInspOpen((v) => !v);
    } else {
      updateLayout({
        ...layout,
        zones: {
          ...layout.zones,
          inspector: { ...layout.zones.inspector, visible: !layout.zones.inspector.visible },
        },
      });
    }
  }, [inspectorOverlay, layout, updateLayout]);

  const liveServices = useMemo<ServiceItem[]>(() => {
    if (!isTauri) return services;
    const matrixUrl = telemetry.server_url || `http://${lanInfo.lanIp}:8090`;
    const matrixHost = matrixUrl.replace(/^https?:\/\//, '');
    const isLoopbackLan = !lanInfo.lanIp || lanInfo.lanIp === '127.0.0.1' || lanInfo.lanIp === 'localhost';
    const lanHost = `${lanInfo.lanIp}:${lanInfo.port}`;
    const mtxHostResolved = matrixHost.includes('127.0.0.1') ? `${lanInfo.lanIp}:8090` : matrixHost;
    const mtxIsLoopback = mtxHostResolved.includes('127.0.0.1') || mtxHostResolved.includes('localhost');
    return [
      {
        id: 'browser',
        label: 'Браузер (AWG/Tor)',
        value: telemetry.tor_on ? 'Tor' : telemetry.awg_mode === 'on' ? 'AWG' : 'Авто',
        status: 'accent',
        group: 'browser',
      },
      {
        id: 'rqbit',
        label: 'rqbit · Раздач',
        value: String(rqbitRows.length),
        status: runningSidecars.includes('rqbit') || rqbitRows.length > 0 ? 'ok' : 'muted',
        action: 'refresh_rqbit',
      },
      {
        id: 'lampa',
        label: 'Lampa LAN',
        value: isLoopbackLan ? `localhost:${lanInfo.port}` : lanHost,
        status: lanBridgeRunning ? (isLoopbackLan ? 'warn' : 'ok') : 'muted',
        copy_value: `http://${lanHost}`,
      },
      {
        id: 'matrix',
        label: 'MatriX LAN',
        value: mtxIsLoopback ? 'localhost:8090' : mtxHostResolved,
        status: telemetry.online ? (mtxIsLoopback ? 'warn' : 'ok') : 'muted',
        copy_value: matrixUrl.includes('127.0.0.1') ? `http://${lanInfo.lanIp}:8090` : matrixUrl,
      },
      {
        id: 'matrix_web',
        label: 'MatriX Web',
        value: 'Открыть',
        status: telemetry.online ? 'ok' : 'muted',
        action: 'open_matrix',
      },
      {
        id: 'awg',
        label: 'amnezia-box',
        value: telemetry.awg_mode === 'on' ? 'Вкл' : telemetry.awg_mode === 'auto' ? 'Авто' : 'Выкл',
        status:
          runningSidecars.includes('amnezia_box') || telemetry.awg_mode === 'on'
            ? 'ok'
            : telemetry.awg_mode === 'auto'
              ? 'accent'
              : 'muted',
        action: 'toggle_awg',
      },
      {
        id: 'webdav',
        label: 'WebDAV',
        value: `лок. rev. ${telemetry.webdav_rev}`,
        status: 'muted',
        action: 'sync_webdav',
      },
    ];
  }, [isTauri, lanBridgeRunning, lanInfo, rqbitRows.length, runningSidecars, services, telemetry]);

  const handleToggleAwgService = useCallback(() => {
    if (isTauri) {
      const isOn = telemetry.awg_mode === 'on' || runningSidecars.includes('amnezia_box');
      void (isOn ? tauriBridge.stopSidecar('amnezia_box') : tauriBridge.startSidecar('amnezia_box'))
        .then(() => {
          void refreshRunningSidecars();
          pushToast(isOn ? 'amnezia-box остановлен' : 'amnezia-box запущен');
        })
        .catch((err) =>
          pushToast(`amnezia-box: ${err instanceof Error ? err.message : String(err)}`)
        );
      return;
    }
    setTelemetry((prev) => ({
      ...prev,
      awg_mode: prev.awg_mode === 'auto' ? 'on' : prev.awg_mode === 'on' ? 'off' : 'auto',
    }));
    pushToast('Режим amnezia-box переключён');
  }, [isTauri, pushToast, refreshRunningSidecars, runningSidecars, telemetry.awg_mode]);

  const handleServiceAction = (svc: ServiceItem) => {
    if (svc.id === 'browser') {
      void tauriBridge.openRutrackerAuthWindow();
      pushToast('Открыто окно авторизации / браузер (AWG/Tor)');
      return;
    }
    if (svc.action === 'open_matrix') {
      void tauriBridge.openExternalUrl(telemetry.server_url || 'http://127.0.0.1:8090');
      pushToast('Открыта веб-панель MatriX');
      return;
    }
    if (svc.action === 'refresh_rqbit') {
      setActiveTab('offline_downloads');
      void refreshRqbit();
      return;
    }
    if (svc.action === 'sync_webdav') {
      setActiveTab('settings');
      setSettingsSubTab('webdav');
      return;
    }
    if (svc.action === 'toggle_awg') {
      handleToggleAwgService();
      return;
    }
    if (svc.copy_value) {
      navigator.clipboard?.writeText(svc.copy_value).catch(() => undefined);
      pushToast(`Скопировано: ${svc.copy_value}`);
      return;
    }
    pushToast(`Служба: ${svc.label}`);
  };

  const handleRefreshService = (svc: ServiceItem) => {
    if (svc.id === 'rqbit') {
      void refreshRqbit().then(() => pushToast('Статус rqbit обновлён'));
    } else if (svc.id.includes('matrix')) {
      void tauriBridge.listMatrixTorrents().then((list) => {
        setMediaRows(mergeDbStates(list));
        pushToast(`Синхронизировано с MatriX: ${list.length}`);
      });
    }
  };

  const refreshSnapshotsMeta = useCallback(async () => {
    try {
      const list = await tauriBridge.listProfileSnapshotsMeta();
      setSnapshotsMeta(list);
    } catch (err) {
      pushToast(`Ошибка списка снимков: ${err instanceof Error ? err.message : String(err)}`);
    }
  }, [pushToast]);

  const handleSaveSnapshot = useCallback(async () => {
    try {
      const label = `Снимок пользователя · ${new Date().toLocaleTimeString('ru-RU')}`;
      const list = await tauriBridge.saveProfileSnapshotMeta(label, design, layout);
      setSnapshotsMeta(list);
      pushToast('Снимок профиля сохранён');
    } catch (err) {
      pushToast(`Ошибка сохранения снимка: ${err instanceof Error ? err.message : String(err)}`);
    }
  }, [design, layout, pushToast]);

  const handleRestoreSnapshotById = useCallback(
    async (id: string, label: string) => {
      try {
        const snap = await tauriBridge.loadProfileSnapshotPayload(id);
        if (snap.design) updateDesign(snap.design);
        if (snap.layout) updateLayout(snap.layout);
        pushToast(`Откат к «${label}»`);
      } catch (err) {
        pushToast(`Ошибка отката снимка: ${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [pushToast, updateDesign, updateLayout]
  );

  const handleDeleteSnapshotById = useCallback(
    async (id: string, label: string) => {
      try {
        const list = await tauriBridge.deleteProfileSnapshotMeta(id);
        setSnapshotsMeta(list);
        pushToast(`Снимок «${label}» удалён`);
      } catch (err) {
        pushToast(`Ошибка удаления снимка: ${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [pushToast]
  );

  const handleExportProfileZip = useCallback(async () => {
    try {
      const res = await tauriBridge.exportProfileArchiveZip();
      pushToast(`Архив сохранён: ${res.files_count} файл(ов), ${Math.round(res.size_bytes / 1024)} КБ`);
    } catch (err) {
      pushToast(`Ошибка экспорта архива: ${err instanceof Error ? err.message : String(err)}`);
    }
  }, [pushToast]);

  const handleRevealUserData = useCallback(async () => {
    try {
      const msg = await tauriBridge.revealUserDataFolder();
      pushToast(msg);
    } catch (err) {
      pushToast(`Ошибка открытия UserData: ${err instanceof Error ? err.message : String(err)}`);
    }
  }, [pushToast]);

  const handleSwapPanels = useCallback(() => {
    const nextSwapped = !layout.panels_swapped;
    updateLayout({ ...layout, panels_swapped: nextSwapped });
    pushToast(nextSwapped ? 'Панели поменяны местами' : 'Стандартное расположение панелей');
  }, [layout, pushToast, updateLayout]);

  const handleChangeTelemetryPosition = useCallback(
    (pos: TelemetryBarPosition) => {
      updateLayout({ ...layout, telemetry_bar_position: pos });
      const labels: Record<TelemetryBarPosition, string> = {
        above_table: 'Полоса телеметрии: над таблицей',
        above_bottom: 'Полоса телеметрии: над нижним статус-баром',
        hidden: 'Полоса телеметрии скрыта',
      };
      pushToast(labels[pos]);
    },
    [layout, pushToast, updateLayout]
  );

  const clampLeftW = (w: number) => Math.max(150, Math.min(400, Math.round(w)));
  const clampRightW = (w: number) => Math.max(220, Math.min(560, Math.round(w)));

  const handleStripDragOver = (zone: 'top' | 'bottom') => (e: React.DragEvent) => {
    if (!e.dataTransfer.types.includes('text/asrx-strip')) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = 'move';
    if (stripDropZone !== zone) setStripDropZone(zone);
  };

  const handleStripDrop = (zone: 'top' | 'bottom') => (e: React.DragEvent) => {
    const isStrip = e.dataTransfer.getData('text/asrx-strip') === 'telemetry';
    setStripDropZone(null);
    if (!isStrip) return;
    e.preventDefault();
    const target: TelemetryBarPosition = zone === 'top' ? 'above_table' : 'above_bottom';
    if ((layout.telemetry_bar_position ?? 'above_table') !== target) {
      handleChangeTelemetryPosition(target);
    }
  };

  const rootClasses = [
    'argus-root',
    ARGUS_THEMES[design.theme]?.light ? 'is-light' : '',
    `profile-${layout.active_device_profile}`,
    design.hide_gear_buttons ? 'clean-mode' : '',
    editMode ? 'edit-mode' : '',
    `motion-${design.decorators.motion_level}`,
    design.decorators.panel_depth_contrast ? 'opt-panel-depth' : '',
    design.decorators.accent_thead_tint ? 'opt-thead-tint' : '',
    design.decorators.expanded_card_accent ? 'opt-card-accent' : '',
    design.decorators.soft_metric_pills ? 'opt-soft-pills' : '',
    bpClass,
  ]
    .filter(Boolean)
    .join(' ');

  return (
    <div className={rootClasses}>
      {showSplash && (
        <SplashScreen
          design={design}
          loadProgress={splashReplay ? undefined : bootProgress}
          onFinish={() => {
            setShowSplash(false);
            setSplashReplay(false);
          }}
        />
      )}

      <div className="app-window" style={{ width: simWidth }}>
        {/* Preview / Developer utility toolbar (hidden by default in desktop Tauri) */}
        {(layout.show_dev_toolbar ?? !isTauri) && (
        <div className="win-chrome">
          <div className="chrome-l">
            <strong style={{ fontSize: 12, whiteSpace: 'nowrap' }}>AsrX · Argus Studio</strong>
            <span className="mono" style={{ fontSize: 10.5, color: 'var(--text-muted)' }}>
              {isTauri ? 'Tauri v2' : 'Live Preview'}
            </span>
          </div>
          <div className="chrome-c">
            <div className="width-pills">
              {(['100%', '1280px', '960px', '720px', '480px'] as const).map((w) => (
                <button
                  key={w}
                  type="button"
                  className={`wp-btn${simWidth === w ? ' active' : ''}`}
                  onClick={() => setSimWidth(w)}
                >
                  {w}
                </button>
              ))}
            </div>
          </div>
          <div className="chrome-r">
            <button
              type="button"
              className={`argus-btn xs${editMode ? ' active' : ''}`}
              onClick={() => setEditMode((v) => !v)}
            >
              <ArgusIcon name={editMode ? 'unlock' : 'lock'} size={12} />
              <span>{editMode ? 'Фиксировать' : 'Раскладка'}</span>
            </button>
            <button
              type="button"
              className={`argus-btn xs${design.hide_gear_buttons ? ' active' : ''}`}
              onClick={() => updateDesign({ ...design, hide_gear_buttons: !design.hide_gear_buttons })}
            >
              {design.hide_gear_buttons ? 'Показать ⚙' : 'Чистый экран'}
            </button>
            <button
              type="button"
              className="argus-btn xs accent"
              onClick={() => openSettingsAt('tables_panels')}
            >
              Студия
            </button>
            <button
              type="button"
              className={`argus-btn xs${stressMode ? ' active' : ''}`}
              onClick={() => {
                setStressMode((v) => !v);
                pushToast(!stressMode ? 'Стресс-тест: 1000 строк (виртуализация)' : 'Обычный список восстановлен');
              }}
              title="Проверить виртуализацию UnifiedTableV2 на 1000 строках"
            >
              1000 строк
            </button>
            <button
              type="button"
              className={`argus-btn xs${skeletonMode ? ' active' : ''}`}
              onClick={() => setSkeletonMode((v) => !v)}
            >
              Skeleton
            </button>
            <button type="button" className="argus-btn xs" onClick={handleRescueReset} title="Ctrl+Shift+R">
              Сброс
            </button>
          </div>
        </div>
        )}

        {editMode && (
          <div className="edit-banner">
            <span>Режим редактирования раскладки: нажмите «⚙» на любой зоне для сетки, капсул и области действия.</span>
            <button type="button" className="argus-btn xs primary" onClick={() => setEditMode(false)}>
              Зафиксировать
            </button>
          </div>
        )}

        {(layout.nav_position === 'top' || layout.active_device_profile === 'android' || numericWidth < 640) && (
          <nav className="top-nav-bar">
            {resolveOrderedNavItems(layout.nav_order).map((item, idx, arr) => {
              const prevGroup = idx > 0 ? NAV_GROUP_OF[arr[idx - 1].id] : undefined;
              const curGroup = NAV_GROUP_OF[item.id];
              const showSep = idx > 0 && prevGroup && curGroup && prevGroup !== curGroup;
              return (
                <React.Fragment key={item.id}>
                  {showSep && <span className="tnav-sep" aria-hidden />}
                  <button
                    type="button"
                    className={`tnav-tab${activeTab === item.id ? ' active' : ''}`}
                    onClick={() => handleSelectTab(item.id)}
                  >
                    <ArgusIcon name={item.icon} size={13} />
                    <span>
                      {item.label}
                      {item.subLabel && (
                        <span className="z1-sublabel" aria-hidden="true">
                          {item.subLabel}
                        </span>
                      )}
                    </span>
                  </button>
                </React.Fragment>
              );
            })}
          </nav>
        )}

        {(() => {
          const swapped = Boolean(layout.panels_swapped);
          const telPos: TelemetryBarPosition = layout.telemetry_bar_position ?? 'above_table';
          const isSettingsView = activeTab === 'settings' || activeTab === 'constructor';
          const isTableScreen =
            !isSettingsView &&
            activeTab !== 'community' &&
            activeTab !== 'hum' &&
            activeTab !== 'libreget';
          const isSearchTabScreen =
            activeTab === 'search_and_top' || activeTab === 'search' || activeTab === 'top';
          const isLeftRail = leftCollapsed || narrowHideLeft;
          const showLeftPanel =
            layout.zones.left_nav.visible &&
            layout.nav_position !== 'top' &&
            layout.active_device_profile !== 'android';
          const showLeftSplitter = showLeftPanel && !isLeftRail;
          const inspectorZoneVisible =
            layout.tab_overrides[activeTab]?.zone_overrides?.inspector?.visible ??
            layout.zones.inspector.visible;
          const showRightPanel =
            inspectorZoneVisible && !(isSearchTabScreen && !showSearchInspector);
          const showRightSplitter = showRightPanel && !inspectorOverlay;
          const rightVisible = inspectorOverlay
            ? overlayInspOpen && !(isSearchTabScreen && !showSearchInspector)
            : showRightPanel;
          const inspGrid =
            layout.zones.inspector.grid === 'inherit'
              ? design.grid.mode
              : layout.zones.inspector.grid;
          const inspCaps =
            layout.zones.inspector.capsules === 'inherit'
              ? (design.capsules.enabled ? design.capsules.style : 'off')
              : layout.zones.inspector.capsules;

          const sharedPowerModes: boolean[] = [
            telemetry.online || runningSidecars.includes('matrix'),
            telemetry.offline_count > 0 || runningSidecars.includes('rqbit'),
            telemetry.tor_on || runningSidecars.includes('tor'),
            runningSidecars.includes('asrx_p2p'),
            lanBridgeRunning,
            telemetry.awg_mode === 'on' || runningSidecars.includes('amnezia_box'),
          ];
          const sharedMiniAudio = (() => {
            const lgMini = buildLibreGetMiniAudio(libreAudioPlayer, () => setActiveTab('libreget'), 'LG');
            const humMini = buildHumMiniAudio(humPlayer, () => setActiveTab('hum'), pushToast, { sourceLabel: 'Hum', exclusive: true });
            const waveMini = deck.currentTrack
              ? {
                  title: deck.currentTrack.title,
                  subtitle: deck.currentTrack.artist,
                  source: 'Волна',
                  coverUrl: deck.currentTrack.poster_url || undefined,
                  isPlaying: deck.isPlaying,
                  isResolving: deck.isResolving,
                  progressSec: deck.progressSec,
                  durationSec: deck.durationSec,
                  muted: deck.muted,
                  liked: Boolean(deck.currentTrack.liked),
                  onTogglePlay: () => {
                    if (!deck.isPlaying) {
                      window.dispatchEvent(new CustomEvent('asrx:audio-exclusive', { detail: { owner: 'music' } }));
                    }
                    deck.togglePlay();
                  },
                  onStop: deck.stop,
                  onPrev: () => deck.prevTrack(),
                  onNext: () => deck.nextTrack(),
                  onSeek: (sec: number) => deck.setProgressSec(sec),
                  onToggleMute: () => deck.toggleMute(),
                  onToggleLike: () => {
                    if (deck.currentTrack) handleRowAction('act_like', deck.currentTrack);
                  },
                  onOpenSource: () => setActiveTab('my_wave'),
                }
              : null;
            if (lastAudioOwner === 'hum' && humMini) return humMini;
            if (lastAudioOwner === 'music' && waveMini) return waveMini;
            if (lastAudioOwner === 'libreget' && lgMini) return lgMini;
            return lgMini || humMini || waveMini || null;
          })();
          const handleChangeWinProxyTarget = (next: 'AWG' | 'Tor') => {
            setWinProxyTarget(next);
            if (!winProxyEnabled || !isTauri) return;
            const port = next === 'Tor' ? winProxyPorts.tor : winProxyPorts.awg;
            void parityBridge
              .setWindowsSystemProxy(true, `127.0.0.1:${port}`)
              .then(() => {
                logUiAction('VPN', 'ok', 'Win Прокси переключён', `${next}: 127.0.0.1:${port}`);
                pushToast(`Системный прокси ОС переключён (${next}: 127.0.0.1:${port})`);
              })
              .catch((err) => {
                const msg = err instanceof Error ? err.message : String(err);
                logUiAction('VPN', 'error', 'Ошибка переключения Win Прокси', `${next}:${port} — ${msg}`);
                pushToast(`Ошибка переключения Win Прокси: ${msg}`);
              });
          };
          const handleSharedTogglePower = (idx: number, lbl: string) => {
            if (idx === 4) {
              if (!isTauri) {
                setLanBridgeRunning((v) => !v);
                pushToast(`Lampa LAN-мост: ${!lanBridgeRunning ? 'вкл' : 'выкл'} (preview)`);
                return;
              }
              void (lanBridgeRunning ? parityBridge.stopLanBridge() : parityBridge.startLanBridge())
                .then((st) => {
                  setLanBridgeRunning(st.running);
                  pushToast(st.running ? `Lampa LAN-мост запущен: ${st.base_url}` : 'Lampa LAN-мост остановлен');
                })
                .catch((err) => pushToast(`Lampa LAN: ${err instanceof Error ? err.message : String(err)}`));
              return;
            }
            const idMap: Record<number, string> = {
              0: 'matrix',
              1: 'rqbit',
              2: 'tor',
              3: 'asrx_p2p',
              5: 'amnezia_box',
            };
            const sid = idMap[idx];
            if (!sid) return;
            const currentlyOn =
              idx === 0
                ? telemetry.online || runningSidecars.includes('matrix')
                : idx === 1
                  ? runningSidecars.includes('rqbit') || telemetry.offline_count > 0
                  : idx === 2
                    ? telemetry.tor_on || runningSidecars.includes('tor')
                    : idx === 5
                      ? telemetry.awg_mode === 'on' || runningSidecars.includes('amnezia_box')
                      : runningSidecars.includes(sid);
            if (!isTauri) {
              pushToast(`${lbl}: ${currentlyOn ? 'выкл' : 'вкл'} (в предпросмотре)`);
              return;
            }
            void (async () => {
              try {
                if (currentlyOn) {
                  await tauriBridge.stopSidecar(sid);
                  pushToast(`${lbl} остановлен`);
                } else {
                  await tauriBridge.startSidecar(sid);
                  pushToast(`${lbl} запущен`);
                }
                await refreshRunningSidecars();
              } catch (err) {
                pushToast(`${lbl}: ${err instanceof Error ? err.message : String(err)}`);
              }
            })();
          };

          const leftNode = (
            <>
              {swapped && showLeftSplitter && (
                <PanelSplitter
                  side="right"
                  getInitialWidth={() => designRef.current.sizes.left_nav_px}
                  onResizeDelta={(directed, initW) => {
                    const rawW = initW + directed;
                    if (rawW < 110) {
                      setLeftClosePreview(true);
                      return;
                    }
                    setLeftClosePreview(false);
                    const nextW = clampLeftW(rawW);
                    setDesign((prev) => ({
                      ...prev,
                      sizes: { ...prev.sizes, left_nav_px: nextW },
                    }));
                  }}
                  onResizeCommit={(finalW) => {
                    setLeftClosePreview(false);
                    if (finalW < 110) {
                      logUiAction('Интерфейс', 'ok', 'Левая панель скрыта перетаскиванием до края', `rawW=${Math.round(finalW)}px (swapped)`);
                      updateLayout({
                        ...layout,
                        zones: {
                          ...layout.zones,
                          left_nav: { ...layout.zones.left_nav, visible: false },
                        },
                      });
                      return;
                    }
                    const nextW = clampLeftW(finalW);
                    updateDesign({
                      ...designRef.current,
                      sizes: { ...designRef.current.sizes, left_nav_px: nextW },
                    });
                  }}
                  onDoubleClick={() => {
                    logUiAction('Интерфейс', 'ok', 'Двойной клик по разделителю левой панели', 'toggle_left_nav (swapped)');
                    updateLayout({
                      ...layout,
                      zones: {
                        ...layout.zones,
                        left_nav: { ...layout.zones.left_nav, visible: !layout.zones.left_nav.visible },
                      },
                    });
                  }}
                  title="Потяните, чтобы изменить ширину (до края — скрыть, двойной клик — свернуть)"
                />
              )}
              <LeftSidebar
                activeTab={activeTab}
                onSelectTab={handleSelectTab}
                design={design}
                layout={layout}
                services={liveServices}
                collapsed={leftCollapsed}
                closingPreview={leftClosePreview}
                onToggleCollapse={() => setLeftCollapsed((v) => !v)}
                onOpenZoneModal={(z) => openSettingsAt('layout', { focusZone: z })}
                onHideSidebar={() =>
                  updateLayout({
                    ...layout,
                    zones: {
                      ...layout.zones,
                      left_nav: { ...layout.zones.left_nav, visible: false },
                    },
                  })
                }
                onToggleLeftBlock={setLeftBlockVisible}
                onServiceAction={handleServiceAction}
                onRefreshService={handleRefreshService}
                winProxyPorts={winProxyPorts}
                winProxyEnabled={winProxyEnabled}
                winProxyTarget={winProxyTarget}
                onChangeWinProxyEnabled={setWinProxyEnabled}
                onChangeWinProxyTarget={handleChangeWinProxyTarget}
                hasRunningTask={hasRunningTask}
                editMode={editMode}
                narrowHide={narrowHideLeft}
                releasesCount={releaseCounts.all}
                downloadsCount={dlCounts.all}
                trashCount={trashRows.length}
                onRight={swapped}
                onSwapSides={handleSwapPanels}
                powerModes={sharedPowerModes}
                onToast={pushToast}
                miniAudio={sharedMiniAudio}
                onTogglePower={handleSharedTogglePower}
              />
              {!swapped && showLeftSplitter && (
                <PanelSplitter
                  side="left"
                  getInitialWidth={() => designRef.current.sizes.left_nav_px}
                  onResizeDelta={(directed, initW) => {
                    const rawW = initW + directed;
                    if (rawW < 110) {
                      setLeftClosePreview(true);
                      return;
                    }
                    setLeftClosePreview(false);
                    const nextW = clampLeftW(rawW);
                    setDesign((prev) => ({
                      ...prev,
                      sizes: { ...prev.sizes, left_nav_px: nextW },
                    }));
                  }}
                  onResizeCommit={(finalW) => {
                    setLeftClosePreview(false);
                    if (finalW < 110) {
                      logUiAction('Интерфейс', 'ok', 'Левая панель скрыта перетаскиванием до края', `rawW=${Math.round(finalW)}px`);
                      updateLayout({
                        ...layout,
                        zones: {
                          ...layout.zones,
                          left_nav: { ...layout.zones.left_nav, visible: false },
                        },
                      });
                      return;
                    }
                    const nextW = clampLeftW(finalW);
                    updateDesign({
                      ...designRef.current,
                      sizes: { ...designRef.current.sizes, left_nav_px: nextW },
                    });
                  }}
                  onDoubleClick={() => {
                    logUiAction('Интерфейс', 'ok', 'Двойной клик по разделителю левой панели', 'toggle_left_nav');
                    updateLayout({
                      ...layout,
                      zones: {
                        ...layout.zones,
                        left_nav: { ...layout.zones.left_nav, visible: !layout.zones.left_nav.visible },
                      },
                    });
                  }}
                  title="Потяните, чтобы изменить ширину (до края — скрыть, двойной клик — свернуть)"
                />
              )}
            </>
          );

          const hideRightPanel = () => {
            if (inspectorOverlay) {
              setOverlayInspOpen(false);
            } else {
              updateLayout({
                ...layout,
                zones: {
                  ...layout.zones,
                  inspector: { ...layout.zones.inspector, visible: false },
                },
              });
            }
          };

          const rightNode = rightVisible ? (
            <>
              {!swapped && showRightSplitter && (
                <PanelSplitter
                  side="right"
                  getInitialWidth={() => designRef.current.sizes.inspector_px}
                  onResizeDelta={(directed, initW) => {
                    const rawW = initW + directed;
                    if (rawW < 140) {
                      setRightClosePreview(true);
                      return;
                    }
                    setRightClosePreview(false);
                    const nextW = clampRightW(rawW);
                    setDesign((prev) => ({
                      ...prev,
                      sizes: { ...prev.sizes, inspector_px: nextW },
                    }));
                  }}
                  onResizeCommit={(finalW) => {
                    setRightClosePreview(false);
                    if (finalW < 140) {
                      logUiAction('Интерфейс', 'ok', 'Правая панель скрыта перетаскиванием до края', `rawW=${Math.round(finalW)}px`);
                      updateLayout({
                        ...layout,
                        zones: {
                          ...layout.zones,
                          inspector: { ...layout.zones.inspector, visible: false },
                        },
                      });
                      return;
                    }
                    const nextW = clampRightW(finalW);
                    updateDesign({
                      ...designRef.current,
                      sizes: { ...designRef.current.sizes, inspector_px: nextW },
                    });
                  }}
                  onDoubleClick={() => {
                    logUiAction('Интерфейс', 'ok', 'Двойной клик по разделителю правой панели', 'toggle_inspector');
                    handleToggleInspector();
                  }}
                  title="Потяните, чтобы изменить ширину (до края — скрыть, двойной клик — свернуть)"
                />
              )}
              {inspectorOverlay && overlayInspOpen && (
                <div className="insp-backdrop" onClick={() => setOverlayInspOpen(false)} />
              )}
              <UiSurface
                as="aside"
                className={`right-panel${inspectorOverlay ? ' overlay' : ''}${swapped ? ' on-left' : ''}${rightClosePreview ? ' closing-preview' : ''}`}
                gridMode={inspGrid}
                capsuleStyle={inspCaps}
                editable={editMode}
                style={
                  isTableScreen && design.decorators.ambient_poster_tint && selectedRow?.poster_tint
                    ? {
                        backgroundImage: `radial-gradient(circle at 30% 10%, rgba(${selectedRow.poster_tint}, 0.16), transparent 55%)`,
                      }
                    : undefined
                }
              >
                {isSettingsView ? (
                  <SettingsRightNav
                    embedded
                    activeSubTab={activeTab === 'constructor' ? 'layout' : settingsSubTab}
                    showGlobalResults={settingsSearch.showGlobalResults}
                    query={settingsSearch.query}
                    trimmedQuery={settingsSearch.trimmedQuery}
                    totalHits={settingsSearch.globalHits.length}
                    countsByTab={settingsSearch.countsByTab}
                    unreadNotifications={settingsSearch.unreadNotifications}
                    capsulesEnabled={design.capsules.enabled}
                    searchInputRef={settingsSearch.searchInputRef}
                    mobileOpen={overlayInspOpen}
                    onCloseMobile={() => setOverlayInspOpen(false)}
                    onHidePanel={hideRightPanel}
                    onChangeQuery={(val) => {
                      settingsSearch.setQuery(val);
                      settingsSearch.setSearchMode('global');
                    }}
                    onClearQuery={settingsSearch.clearQuery}
                    onToggleCapsules={() =>
                      updateDesign({
                        ...design,
                        capsules: { ...design.capsules, enabled: !design.capsules.enabled },
                      })
                    }
                    onSelectSubTab={(id) => {
                      if (activeTab === 'constructor') setActiveTab('settings');
                      setSettingsSubTab(id);
                      if (id !== 'diagnostics') setHighlightTraceId(undefined);
                      settingsSearch.setSearchMode('tab');
                      if (inspectorOverlay) setOverlayInspOpen(false);
                    }}
                  />
                ) : activeTab === 'hum' ? (
                  <HumLyricsPanel
                    variant="embedded"
                    track={humPlayer.currentTrack}
                    progressSec={humPlayer.progressSec}
                    lyrics={humPlayer.lyrics}
                    lyricsLoading={humPlayer.lyricsLoading}
                    streamInfo={humPlayer.streamInfo}
                    prefetchedVideoId={humPlayer.prefetchedVideoId}
                    nextVideoId={humWs.nextQueueTrack?.video_id ?? null}
                    isActivePlayingTrack={Boolean(humPlayer.currentTrack && humPlayer.isPlaying)}
                    onSeekTo={(sec) => void humPlayer.seekTo(sec)}
                    onRefreshLyrics={humPlayer.refreshLyrics}
                    onClose={hideRightPanel}
                  />
                ) : activeTab === 'libreget' ? (
                  <LibreGetRightPanel
                    embedded
                    activeTab={libreWs.rightTab}
                    onSelectTab={libreWs.setRightTab}
                    onClose={hideRightPanel}
                    probe={libreWs.probe}
                    probing={libreWs.probing}
                    quality={libreWs.quality}
                    selectedFormatId={libreWs.selectedFormatId}
                    embedSubs={libreWs.embedSubs}
                    onChangeFormatId={libreWs.setSelectedFormatId}
                    onToggleEmbedSubs={libreWs.setEmbedSubs}
                    onStartProbeDownload={() => void libreWs.handleStartDownload()}
                    onClearProbe={() => libreWs.setProbe(null)}
                    onProbeInputUrl={() => void libreWs.handleProbe()}
                    player={libreAudioPlayer}
                    bridge={libreWs.bridge}
                    browserUrl={libreWs.browserUrl}
                    cookieDomain={libreWs.cookieDomain}
                    cookieText={libreWs.cookieText}
                    onChangeBrowserUrl={libreWs.setBrowserUrl}
                    onChangeCookieDomain={libreWs.setCookieDomain}
                    onChangeCookieText={libreWs.setCookieText}
                    onExportExtension={() => void libreWs.handleExportExtension()}
                    onOpenInAppBrowser={() => void libreWs.handleOpenInAppBrowser()}
                    onImportCookies={() => void libreWs.handleImportCookies()}
                  />
                ) : (
                  <RightInspector
                    embedded
                    enginesBooted={enginesBooted}
                    row={selectedRow}
                    forceHidden={isSearchTab && !showSearchInspector}
                    design={design}
                    layout={layout}
                    overlayMode={inspectorOverlay}
                    overlayOpen={overlayInspOpen}
                    onCloseOverlay={() => setOverlayInspOpen(false)}
                    onHidePanel={hideRightPanel}
                    onOpenZoneModal={(z) => openSettingsAt('layout', { focusZone: z })}
                    onPlayRow={(r) => handlePlayRow(r)}
                    onPlayFile={(r, idx) => handlePlayRow(r, idx)}
                    playState={selectedRow ? getRowPlayState(selectedRow) : 'idle'}
                    onOpenTrailer={(r) => {
                      const url = `https://www.youtube.com/results?search_query=${encodeURIComponent(`${r.title} ${r.year > 1900 ? r.year : ''} трейлер`.trim())}`;
                      void tauriBridge.openExternalUrl(url).catch((err) => {
                        pushToast(`Ошибка открытия трейлера: ${err instanceof Error ? err.message : String(err)}`);
                      });
                      pushToast(`Открытие трейлера: ${r.title}`);
                    }}
                    onQuickSearch={(q) => {
                      setActiveTab('releases');
                      setTabSearchQueries((prev) => ({ ...prev, releases: q }));
                      runSearchQuery(q, 'movies', 'releases');
                    }}
                    onRowAction={handleRowAction}
                    onUpdateNote={handleUpdateNote}
                    onSaveNote={handleSaveNote}
                    onToast={pushToast}
                    editMode={editMode}
                    activeTab={activeTab}
                    onLeft={swapped}
                    onSwapSides={handleSwapPanels}
                    playlists={
                      activeTab === 'offline_downloads'
                        ? dlPlaylistsState.playlists.map((p, idx) => ({
                            id: p.id,
                            name: p.name,
                            is_system: Boolean(p.is_system || p.id === SYSTEM_FAVORITES_ID),
                            revision: 1,
                            updated_at: p.createdAt,
                            position: idx,
                            sort_mode: 'manual',
                            count: p.itemKeys.length,
                          }))
                        : playlistsState.playlists
                    }
                    playlistLinks={
                      activeTab === 'offline_downloads'
                        ? Object.fromEntries(dlPlaylistsState.playlists.map((p) => [p.id, p.itemKeys]))
                        : playlistsState.links
                    }
                    activePlaylistId={
                      activeTab === 'offline_downloads'
                        ? dlPlaylistId !== 'all'
                          ? dlPlaylistId
                          : undefined
                        : activeReleasePlaylist?.id
                    }
                    activePlaylistName={
                      activeTab === 'offline_downloads'
                        ? dlPlaylistsState.playlists.find((p) => p.id === dlPlaylistId)?.name
                        : activeReleasePlaylist?.name
                    }
                    onToggleTorrentPlaylist={
                      activeTab === 'offline_downloads'
                        ? (plId, hashOrId, assigned) => {
                            if (selectedRow) {
                              void handlePlaylistPickerToggle(plId, selectedRow, assigned);
                            } else {
                              toggleLocalTabPlaylistItem('offline_downloads', plId, hashOrId, assigned);
                              setDlPlaylistsState(loadLocalTabPlaylists('offline_downloads'));
                            }
                          }
                        : handleToggleTorrentPlaylist
                    }
                    onMoveBetweenPlaylists={handleMoveBetweenPlaylists}
                    onOpenPlaylistsManager={() => openSettingsAt('playlists')}
                    onMetadataResolved={(targetRow, meta, forceOverwrite = false) => {
                      applyResolvedMetaToApp(targetRow, meta, forceOverwrite);
                    }}
                    onRefreshInfo={(r) => {
                      if (!isTauri) {
                        pushToast(`Инфо обновлено: ${r.title}`);
                        return;
                      }
                      if (r.id.startsWith('rq-')) {
                        void refreshRqbit().then(() => pushToast(`Данные rqbit обновлены: ${r.title}`));
                        return;
                      }
                      void tauriBridge
                        .refreshMatrixTorrent(r.infohash)
                        .then((fresh) => {
                          if (fresh) {
                            setMediaRows((prev) => prev.map((x) => (x.id === r.id ? { ...x, ...fresh } : x)));
                          }
                          pushToast(`Инфо обновлено из MatriX: ${r.title}`);
                        })
                        .catch((err) =>
                          pushToast(`Ошибка обновления: ${err instanceof Error ? err.message : String(err)}`)
                        );
                    }}
                    onCastToTv={handleCastToTv}
                    onOpenTvPicker={handleOpenTvPicker}
                    onExportM3u={(r) => {
                      void tauriBridge
                        .exportPlaylistsM3u(r.title, [[r.title, r.infohash]])
                        .then((res) => pushToast(`M3U сохранён: ${res.path}`))
                        .catch((err) =>
                          pushToast(`Ошибка M3U: ${err instanceof Error ? err.message : String(err)}`)
                        );
                    }}
                    downloadCfg={downloadCfg}
                    onUpdateDownloadCfg={(next) => {
                      setDownloadCfg(next);
                      void modulesBridge.saveDownloads(next);
                    }}
                    lanInfo={lanInfo}
                    lanBridgeRunning={lanBridgeRunning}
                    onToggleLanBridge={(enable) => {
                      if (!isTauri) {
                        setLanBridgeRunning(enable);
                        pushToast(`LAN-мост: ${enable ? 'вкл' : 'выкл'} (preview)`);
                        return;
                      }
                      void (enable ? parityBridge.startLanBridge() : parityBridge.stopLanBridge())
                        .then((st) => {
                          setLanBridgeRunning(st.running);
                          if (st.lan_ip) setLanInfo({ lanIp: st.lan_ip, port: st.port || 8091 });
                          pushToast(st.running ? `LAN-мост запущен: ${st.base_url}` : 'LAN-мост остановлен');
                        })
                        .catch((err) => pushToast(`LAN-мост: ${err instanceof Error ? err.message : String(err)}`));
                    }}
                    freeDiskGb={telemetry.free_disk_gb}
                    downloadRows={dlCombinedPool}
                    onOpenStorageSettings={() => openSettingsAt('storage')}
                  />
                )}
              </UiSurface>
              {swapped && showRightSplitter && (
                <PanelSplitter
                  side="left"
                  getInitialWidth={() => designRef.current.sizes.inspector_px}
                  onResizeDelta={(directed, initW) => {
                    const rawW = initW + directed;
                    if (rawW < 140) {
                      setRightClosePreview(true);
                      return;
                    }
                    setRightClosePreview(false);
                    const nextW = clampRightW(rawW);
                    setDesign((prev) => ({
                      ...prev,
                      sizes: { ...prev.sizes, inspector_px: nextW },
                    }));
                  }}
                  onResizeCommit={(finalW) => {
                    setRightClosePreview(false);
                    if (finalW < 140) {
                      logUiAction('Интерфейс', 'ok', 'Правая панель скрыта перетаскиванием до края', `rawW=${Math.round(finalW)}px (swapped)`);
                      updateLayout({
                        ...layout,
                        zones: {
                          ...layout.zones,
                          inspector: { ...layout.zones.inspector, visible: false },
                        },
                      });
                      return;
                    }
                    const nextW = clampRightW(finalW);
                    updateDesign({
                      ...designRef.current,
                      sizes: { ...designRef.current.sizes, inspector_px: nextW },
                    });
                  }}
                  onDoubleClick={() => {
                    logUiAction('Интерфейс', 'ok', 'Двойной клик по разделителю правой панели', 'toggle_inspector (swapped)');
                    handleToggleInspector();
                  }}
                  title="Потяните, чтобы изменить ширину (до края — скрыть, двойной клик — свернуть)"
                />
              )}
            </>
          ) : null;

          const bottomSlotNode = (
            <div
              className={`telemetry-drop-zone${stripDropZone === 'bottom' ? ' drop-active-bottom' : ''}`}
              onDragOver={handleStripDragOver('bottom')}
              onDragLeave={() => setStripDropZone((z) => (z === 'bottom' ? null : z))}
              onDrop={handleStripDrop('bottom')}
              style={{ flexShrink: 0 }}
            >
              {telPos === 'above_bottom' && (
                <TelemetryStripBar
                  telemetry={telemetry}
                  speedHistory={speedHistory}
                  position={telPos}
                  widgets={layout.telemetry_bar_widgets}
                  onChangePosition={handleChangeTelemetryPosition}
                  onOpenSettings={() =>
                    openSettingsAt('tables_panels', { tablesPanelsFocus: { sub: 'bottom_status' } })
                  }
                />
              )}
              {dlnaSession && dlnaRemoteEnabled && (
                <DlnaRemoteBar
                  session={dlnaSession}
                  onClose={() => {
                    setDlnaSession(null);
                    setActiveVideoPlayback((prev) => (prev?.source === 'dlna' ? null : prev));
                  }}
                  onToast={pushToast}
                  onSwitchEpisode={handleDlnaSwitchEpisode}
                  onLoadEpisodes={handleDlnaLoadEpisodes}
                  onStateChange={(st) => {
                    const isPausedNow = st.includes('PAUS') || st.includes('STOP');
                    setActiveVideoPlayback((prev) =>
                      prev?.source === 'dlna' && prev.paused !== isPausedNow
                        ? { ...prev, paused: isPausedNow }
                        : prev
                    );
                  }}
                  onRemoteEnded={(reason) => {
                    setDlnaSession(null);
                    setActiveVideoPlayback((prev) => (prev?.source === 'dlna' ? null : prev));
                    pushToast(reason);
                  }}
                />
              )}
              {(() => {
                const isLibreAudioTab = activeTab === 'libreget' && libreWs.viewMode === 'audio';
                const wantHum = activeTab === 'hum';
                const wantLibreAudio = isLibreAudioTab;
                const wantMusicDeck = isMusic;

                if (wantMusicDeck) {
                  return (
                    <MusicDeckBar
                      placement="bottom"
                      onChangePlacement={() =>
                        pushToast('Полноценный аудиоплеер закреплён снизу над статус-баром')
                      }
                      activeTab={activeTab}
                      currentTrack={deck.currentTrack}
                      isPlaying={deck.isPlaying}
                      isResolving={deck.isResolving}
                      progressSec={deck.progressSec}
                      durationSec={deck.durationSec}
                      volume={deck.volume}
                      muted={deck.muted}
                      shuffle={deck.shuffle}
                      repeatMode={deck.repeatMode}
                      sleepTimerMin={deck.sleepTimerMin}
                      replayGain={deck.replayGain}
                      crossfade={deck.crossfade}
                      tvCast={deck.tvCast}
                      libraryCount={musicRows.filter((r) => r.liked || r.offline_state === 'offline').length}
                      queueCount={musicRows.length}
                      waveBusy={waveBusy}
                      onTogglePlay={deck.togglePlay}
                      onStop={deck.stop}
                      onPrev={deck.prevTrack}
                      onNext={deck.nextTrack}
                      onSeek={deck.setProgressSec}
                      onVolumeChange={deck.setVolume}
                      onToggleMute={deck.toggleMute}
                      onToggleShuffle={deck.toggleShuffle}
                      onCycleRepeat={deck.cycleRepeat}
                      onToggleLike={(r) => handleRowAction('act_like', r)}
                      onDislike={(r) => {
                        const prev = musicRows;
                        recordMusicFeedback(r, 'dislike');
                        setMusicRows((cur) => cur.filter((x) => x.id !== r.id));
                        deck.nextTrack(true);
                        showUndo(`Скрыто из волны: ${r.title}`, () => {
                          recordMusicFeedback(r, 'undislike');
                          setMusicRows(prev);
                          setUndoAction(null);
                        });
                      }}
                      onToggleSaveOffline={(r) => handleRowAction('act_save_offline', r)}
                      onToggleTvCast={() => {
                        const track = deck.currentTrack;
                        if (!track) {
                          deck.toggleTvCast();
                          return;
                        }
                        if (deck.tvCast) {
                          deck.toggleTvCast();
                          pushToast('Трансляция аудио на ТВ остановлена');
                          return;
                        }
                        if (!isTauri) {
                          deck.toggleTvCast();
                          pushToast(`Превью: отправка «${track.title}» на Smart TV`);
                          return;
                        }
                        void (async () => {
                          try {
                            const rawUrl = deck.resolvedUrl || track.stream_url || '';
                            if (!rawUrl) {
                              pushToast(`У трека «${track.title}» нет прямой ссылки для ТВ`);
                              return;
                            }
                            const playable = rawUrl.startsWith('http')
                              ? rawUrl
                              : await modulesExtBridge.resolveMusicStreamUrl(rawUrl);
                            const trackTitle = `${track.artist || ''} — ${track.title}`.trim();
                            const savedCtrl = getPreferredDlnaTv();
                            if (savedCtrl) {
                              try {
                                const cachedTv = getCachedDlnaTv(savedCtrl);
                                const castRes = await parityBridge.castUrlToTv(savedCtrl, playable, trackTitle, {
                                  posterUrl: track.poster_url,
                                });
                                if (dlnaRemoteEnabled) {
                                  setDlnaSession({
                                    controlUrl: savedCtrl,
                                    renderingControlUrl: cachedTv?.rendering_control_url || '',
                                    tvName: cachedTv?.name || 'Smart TV',
                                    mediaUrl: playable,
                                    title: trackTitle,
                                    posterUrl: track.poster_url,
                                    initialRemuxActive: Boolean(castRes?.remux_active),
                                    initialOffsetSecs: castRes?.start_secs ?? 0,
                                    initialDurationSecs: castRes?.duration_secs ?? 0,
                                    startedAt: Date.now(),
                                  });
                                }
                                deck.toggleTvCast();
                                logUiAction('Smart TV', 'ok', 'Каст музыки на DLNA ТВ', `${cachedTv?.name || 'ТВ'}: ${trackTitle}`);
                                pushToast(`Аудио отправлено на ТВ: ${track.title}`);
                                return;
                              } catch {
                                // fallback to SSDP scan
                              }
                            }
                            const tvs = await parityBridge.discoverTvs(2400).catch(() => []);
                            if (tvs.length === 0) {
                              navigator.clipboard?.writeText(playable).catch(() => undefined);
                              pushToast('DLNA ТВ не найден — ссылка на аудио скопирована');
                              return;
                            }
                            const castRes = await parityBridge.castUrlToTv(tvs[0].control_url, playable, trackTitle, {
                              posterUrl: track.poster_url,
                            });
                            if (dlnaRemoteEnabled) {
                              setDlnaSession({
                                controlUrl: tvs[0].control_url,
                                renderingControlUrl: tvs[0].rendering_control_url || '',
                                tvName: tvs[0].name,
                                mediaUrl: playable,
                                title: trackTitle,
                                posterUrl: track.poster_url,
                                initialRemuxActive: Boolean(castRes?.remux_active),
                                initialOffsetSecs: castRes?.start_secs ?? 0,
                                initialDurationSecs: castRes?.duration_secs ?? 0,
                                startedAt: Date.now(),
                              });
                            }
                            deck.toggleTvCast();
                            logUiAction('Smart TV', 'ok', 'Каст музыки на DLNA ТВ', `${tvs[0].name}: ${trackTitle}`);
                            pushToast(`Аудио отправлено на ${tvs[0].name}: ${track.title}`);
                          } catch (err) {
                            pushToast(`Ошибка DLNA-аудио: ${err instanceof Error ? err.message : String(err)}`);
                          }
                        })();
                      }}
                      onCycleSleepTimer={deck.cycleSleepTimer}
                      onToggleReplayGain={deck.toggleReplayGain}
                      onToggleCrossfade={deck.toggleCrossfade}
                      onRebuildWave={handleRebuildMusicWave}
                      onSeedAll={() => {
                        setMusicRows((prev) =>
                          prev.map((r) => (r.offline_state === 'offline' ? { ...r, status: 'Раздача' } : r))
                        );
                        pushToast('Запущена раздача всех сохранённых треков');
                      }}
                      onClearQueue={() => {
                        const prev = musicRows;
                        setMusicRows([]);
                        showUndo('Очередь музыки очищена', () => {
                          setMusicRows(prev);
                          setUndoAction(null);
                        });
                      }}
                      onToast={pushToast}
                    />
                  );
                }
                if (wantHum) {
                  return (
                    <HumPlayerBar
                      player={humPlayer}
                      placement="bottom"
                      showLyrics={inspectorOverlay ? overlayInspOpen : showRightPanel}
                      onChangePlacement={() =>
                        pushToast('Полноценный аудиоплеер закреплён снизу над статус-баром')
                      }
                      onToggleLyrics={handleToggleInspector}
                      onToggleLike={(t) => void humWs.handleToggleLike(t)}
                      onSaveOffline={(t) => void humWs.handleSaveOffline(t)}
                    />
                  );
                }
                if (wantLibreAudio) {
                  return (
                    <LibreGetPlayerBar
                      player={libreAudioPlayer}
                      placement="bottom"
                      queueOpen={(inspectorOverlay ? overlayInspOpen : showRightPanel) && libreWs.rightTab === 'queue'}
                      onChangePlacement={() =>
                        pushToast('Полноценный аудиоплеер закреплён снизу над статус-баром')
                      }
                      onOpenQueue={() => {
                        libreWs.setRightTab('queue');
                        if (inspectorOverlay) {
                          setOverlayInspOpen(true);
                        } else if (!layout.zones.inspector.visible) {
                          updateLayout({
                            ...layout,
                            zones: {
                              ...layout.zones,
                              inspector: { ...layout.zones.inspector, visible: true },
                            },
                          });
                        }
                      }}
                      onDownloadItem={(item) => void libreWs.handleDownloadQueueItem(item)}
                      onCastItem={(item) => void handleCastUrlToTv(item.url, item.title, item.thumb_url)}
                      onOpenInMpv={(item) =>
                        void parityBridge
                          .mpvLaunchIpc(item.url, item.title)
                          .catch((err: unknown) => pushToast(err instanceof Error ? err.message : String(err)))
                      }
                      onCopyUrl={libreWs.handleCopyUrl}
                    />
                  );
                }
                return null;
              })()}
              <PlaybackLaunchStatusBar
                status={launchStatus}
                onCancel={() => {
                  launchGenRef.current += 1;
                  showLaunchStatus(null);
                }}
              />
              <BottomStatusBar
                isTauri={isTauri}
                appVersion={appVersion}
                telemetry={telemetry}
                speedHistory={speedHistory}
                ulSpeedHistory={ulSpeedHistory}
                design={design}
                layout={layout}
                events={events}
                lampaSortStatus={lampaSortStatus}
                services={liveServices}
                onServiceAction={handleServiceAction}
                onRefreshService={handleRefreshService}
                powerModes={sharedPowerModes}
                onTogglePower={handleSharedTogglePower}
                winProxyEnabled={winProxyEnabled}
                winProxyTarget={winProxyTarget}
                winProxyPorts={winProxyPorts}
                onChangeWinProxyEnabled={setWinProxyEnabled}
                onChangeWinProxyTarget={handleChangeWinProxyTarget}
                miniAudio={sharedMiniAudio}
                onReorderWidgets={(nextIds) => {
                  updateLayout({ ...layout, bottom_status_widgets: nextIds });
                }}
                onToggleTracePopover={() => setTracePopOpen((v) => !v)}
                onToast={pushToast}
                onApplyPreset={handleApplyWorkspacePreset}
                onOpenLayoutPresets={() => openSettingsAt('layout')}
                onOpenLampaSettings={() => openSettingsAt('downloads')}
                onOpenVpnSettings={() => openSettingsAt('vpn')}
                onOpenEngineSettings={() => openSettingsAt('matrix')}
                onOpenDiagnostics={() => openSettingsAt('diagnostics')}
                onToggleAwg={() => {
                  if (isTauri) {
                    const isOn = telemetry.awg_mode === 'on' || runningSidecars.includes('amnezia_box');
                    void (isOn ? tauriBridge.stopSidecar('amnezia_box') : tauriBridge.startSidecar('amnezia_box'))
                      .then(() => {
                        void refreshRunningSidecars();
                        pushToast(isOn ? 'amnezia-box остановлен' : 'amnezia-box запущен');
                      })
                      .catch((err) =>
                        pushToast(`amnezia-box: ${err instanceof Error ? err.message : String(err)}`)
                      );
                    return;
                  }
                  setTelemetry((prev) => ({
                    ...prev,
                    awg_mode: prev.awg_mode === 'auto' ? 'on' : prev.awg_mode === 'on' ? 'off' : 'auto',
                  }));
                }}
                onOpenSettings={() =>
                  openSettingsAt('tables_panels', { tablesPanelsFocus: { sub: 'bottom_status' } })
                }
                sessionShotCount={sessionShotCount}
                onCopySessionScreenshot={handleCopySessionScreenshot}
                editMode={editMode}
              />
            </div>
          );

          return (
            <>
            <div className="app-middle">
              {!showLeftPanel &&
                layout.nav_position !== 'top' &&
                layout.active_device_profile !== 'android' && (
                <button
                  type="button"
                  className={`panel-edge-restore${swapped ? ' right' : ' left'}`}
                  onClick={() =>
                    updateLayout({
                      ...layout,
                      zones: {
                        ...layout.zones,
                        left_nav: { ...layout.zones.left_nav, visible: true },
                      },
                    })
                  }
                  title="Показать левое меню"
                >
                  <ArgusIcon name={swapped ? 'chevron-left' : 'chevron-right'} size={13} />
                </button>
              )}

              {swapped ? rightNode : leftNode}

              <div className="center-workspace">
                <audio
                  ref={libreAudioPlayer.audioRef}
                  style={{ display: 'none' }}
                  onTimeUpdate={(e) => libreAudioPlayer.handleTimeUpdate(e.currentTarget)}
                  onLoadedMetadata={(e) => libreAudioPlayer.handleLoadedMetadata(e.currentTarget)}
                  onEnded={() => libreAudioPlayer.handleEnded()}
                  onError={() => libreAudioPlayer.handleError()}
                />

                {/* Slot 1: Виджеты (HeaderStatusBar на всех вкладках основного режима) */}
                <HeaderStatusBar
                  activeTab={activeTab}
                  rows={
                    activeTab === 'hum'
                      ? humWs.rows
                      : activeTab === 'libreget'
                        ? libreWs.rows
                        : visibleRows
                  }
                  selectedIds={checkedIds}
                  tableConfig={activeTableConfig}
                  telemetry={telemetry}
                  speedHistory={speedHistory}
                  ulSpeedHistory={ulSpeedHistory}
                  vpnSpeedHistory={vpnSpeedHistory}
                  ecoMode={settings.portable.eco_mode}
                  design={design}
                  layout={layout}
                  topStatusConfig={topStatusConfig}
                  onOpenTopStatusModal={() =>
                    openSettingsAt('tables_panels', {
                      tablesPanelsFocus: { sub: 'top_status', tabId: activeTab },
                    })
                  }
                  onOpenHeaderModal={() =>
                    openSettingsAt('tables_panels', {
                      tablesPanelsFocus: { sub: 'header', tabId: activeTab },
                    })
                  }
                  onOpenTableModal={() => openTableConfigAt('columns', activeTab)}
                  onOpenTracePopover={() => setTracePopOpen(true)}
                  onHideSlot={() => setCenterSlotVisible(activeTab, 'widgets', false)}
                  forceHidden={!getCenterSlotVisible(activeTab, 'widgets')}
                  onUpdateDesign={updateDesign}
                  onToast={pushToast}
                  lampaSortStatus={lampaSortStatus}
                  onOpenLampaSettings={() => openSettingsAt('downloads')}
                  onOpenVpnSettings={() => openSettingsAt('vpn')}
                  onOpenEngineSettings={() => openSettingsAt('matrix')}
                  onOpenDiagnostics={() => openSettingsAt('diagnostics')}
                  activePlaylistControl={activePlaylistControl}
                  moviesTopControl={moviesTopControl}
                  downloadsTopControl={downloadsTopControl}
                  libreGetTopControl={libreGetTopControl}
                  onReorderWidgets={handleReorderTopWidgets}
                  humWidgetNodes={
                    activeTab === 'hum'
                      ? {
                          proxy: (
                            <UiStatusWidget
                              label="Сеть"
                              value={humWs.proxyInfo.label}
                              tone={humWs.proxyInfo.mode === 'direct' ? 'default' : 'accent'}
                            />
                          ),
                          engine: (
                            <UiStatusWidget
                              label="Движок"
                              value={humPlayer.engineMode === 'mpv' ? 'mpv' : 'WebAudio'}
                              tone="accent"
                              onClick={() =>
                                humPlayer.setEngineMode(humPlayer.engineMode === 'mpv' ? 'webaudio' : 'mpv')
                              }
                              title="Переключить аудиодвижок Hum (mpv / WebAudio)"
                            />
                          ),
                          buffer: (
                            <UiStatusWidget
                              label="Буфер"
                              value={humPlayer.prefetchedVideoId ? 'Предзагр.' : 'Авто'}
                              tone={humPlayer.prefetchedVideoId ? 'emerald' : 'default'}
                            />
                          ),
                        }
                      : undefined
                  }
                  libreGetWidgetNodes={
                    activeTab === 'libreget'
                      ? {
                          queue: (
                            <UiStatusWidget
                              label="Очередь"
                              value={`${libreWs.counts.active} акт · ${libreWs.counts.done} гот`}
                              tone={libreWs.counts.active > 0 ? 'accent' : 'default'}
                            />
                          ),
                          ytdlp: (
                            <UiStatusWidget
                              label="yt-dlp"
                              value={libreWs.tools?.ytdlp_found ? 'OK' : 'Нет'}
                              tone={libreWs.tools?.ytdlp_found ? 'emerald' : 'amber'}
                              onClick={() => {
                                libreWs.setRightTab('bridge');
                                if (inspectorOverlay) setOverlayInspOpen(true);
                                else if (!layout.zones.inspector.visible) {
                                  updateLayout({
                                    ...layout,
                                    zones: {
                                      ...layout.zones,
                                      inspector: { ...layout.zones.inspector, visible: true },
                                    },
                                  });
                                }
                              }}
                              title="Открыть инструменты и мост LibreGet"
                            />
                          ),
                          bridge: (
                            <UiStatusWidget
                              label="Мост"
                              value={libreWs.bridge?.running ? 'Вкл' : 'Выкл'}
                              tone={libreWs.bridge?.running ? 'emerald' : 'default'}
                              dot
                              onClick={() => void libreWs.handleToggleBridge()}
                              title="Включить/выключить мост расширений браузера"
                            />
                          ),
                        }
                      : undefined
                  }
                  editMode={editMode}
                  searchFeedMode={searchFeedMode}
                  searchQuery={activeSearchQuery}
                />

                {/* Полноценные аудиоплееры перенесены в единый нижний док (bottomSlotNode) */}

                {/* Slot 3: Плашка восстановления скрытых слотов текущей вкладки */}
                {(() => {
                  const slotDefs: { key: CenterSlotKey; label: string }[] = [
                    { key: 'widgets', label: 'Виджеты' },
                    { key: 'search', label: 'Поиск' },
                    { key: 'quick_1', label: 'Команды 1' },
                    { key: 'quick_2', label: 'Команды 2' },
                    { key: 'playlists', label: 'Плейлисты' },
                    ...(activeTab === 'releases' || activeTab === 'libreget'
                      ? []
                      : [{ key: 'albums' as CenterSlotKey, label: 'Альбомы' }]),
                  ];
                  if (layout.show_slot_restore_bar === false && !editMode) return null;
                  const hiddenSlots = slotDefs.filter((s) => !getCenterSlotVisible(activeTab, s.key));
                  if (hiddenSlots.length === 0) return null;
                  return (
                    <div className="slot-restore-bar">
                      <span className="slot-restore-label">Скрытые панели:</span>
                      {hiddenSlots.map((s) => (
                        <button
                          key={s.key}
                          type="button"
                          className="slot-restore-pill"
                          onClick={() => setCenterSlotVisible(activeTab, s.key, true)}
                          title={`Показать блок «${s.label}» на этой вкладке`}
                        >
                          <ArgusIcon name="plus" size={11} />
                          <span>{s.label}</span>
                        </button>
                      ))}
                      {hiddenSlots.length > 1 && (
                        <button
                          type="button"
                          className="slot-restore-pill accent"
                          onClick={() => restoreAllCenterSlots(activeTab)}
                          style={{ marginLeft: 'auto' }}
                        >
                          Показать все
                        </button>
                      )}
                    </div>
                  );
                })()}

                {isSettingsView ? (
                  <Suspense fallback={<div style={{ padding: 24, color: 'var(--text-muted)', fontSize: 12 }}>Загрузка настроек…</div>}>
                    <SettingsView
                      isTauri={isTauri}
                      activeSubTab={activeTab === 'constructor' ? 'layout' : settingsSubTab}
                      activeWorkspaceTab={lastWorkspaceTab}
                      onSelectSubTab={(id) => {
                        if (activeTab === 'constructor') setActiveTab('settings');
                        setSettingsSubTab(id);
                        if (id !== 'diagnostics') setHighlightTraceId(undefined);
                      }}
                      searchController={settingsSearch}
                      tablesPanelsFocus={tablesPanelsFocus}
                      focusZone={settingsFocusZone}
                      showSearchSlot={getCenterSlotVisible(activeTab, 'search')}
                      onHideSearchSlot={() => setCenterSlotVisible(activeTab, 'search', false)}
                      onOpenRightMobile={() => setOverlayInspOpen(true)}
                      design={design}
                      layout={layout}
                      settings={settings}
                      events={events}
                      highlightTraceId={highlightTraceId}
                      onClearHighlightTraceId={() => setHighlightTraceId(undefined)}
                      onUpdateDesign={updateDesign}
                      onUpdateLayout={updateLayout}
                      onUpdateSettings={updateSettings}
                      onSelectProfile={handleSelectProfile}
                      onApplyPreset={handleApplyWorkspacePreset}
                      navCollapsed={leftCollapsed}
                      onReplaySplash={() => {
                        setSplashReplay(true);
                        setShowSplash(true);
                      }}
                      onToast={pushToast}
                      snapshotsMeta={snapshotsMeta}
                      onSaveSnapshot={handleSaveSnapshot}
                      onRestoreSnapshotById={handleRestoreSnapshotById}
                      onDeleteSnapshotById={handleDeleteSnapshotById}
                      onRefreshSnapshots={refreshSnapshotsMeta}
                      onExportZip={handleExportProfileZip}
                      onRevealUserData={handleRevealUserData}
                      onRescueReset={handleRescueReset}
                      onSetSidebarCollapsed={setLeftCollapsed}
                      sessionShotCount={sessionShotCount}
                      onCopySessionScreenshot={handleCopySessionScreenshot}
                      onCaptureScreenshot={handleCaptureScreenshot}
                      appVersion={appVersion}
                      tableStore={tableStore}
                      perTabScopeMap={perTabScopeMap}
                      headerConfig={headerConfig}
                      topStatusConfig={topStatusConfig}
                      onUpdateTableConfig={handleUpdateTableConfigForTab}
                      onToggleTableScope={handleToggleTableScopeForTab}
                      onApplyTableToTabs={handleApplyTableToTabsFromSource}
                      onUpdateHeaderConfig={updateHeaderConfig}
                      onUpdateTopStatusConfig={(next) => {
                        setTopStatusConfig(next);
                        saveTopStatusConfig(next);
                      }}
                      playlistsPanelProps={{
                        playlists: playlistsState.playlists,
                        playlistLinks: playlistsState.links,
                        musicPlaylists: playlistsState.music_playlists,
                        musicPlaylistLinks,
                        mediaRows: unifiedReleasePool,
                        downloadRows: dlCombinedPool,
                        musicRows,
                        lampaPlaylistId: lampaTvPrefs.lampa_playlist_id,
                        dbStatus: isTauri ? dbStatus : undefined,
                        onCreateReleasePlaylist: async (name) => {
                          const rec = await tauriBridge.createPlaylist(name);
                          await refreshPlaylists();
                          return rec;
                        },
                        onRenameReleasePlaylist: async (id, name) => {
                          await tauriBridge.renamePlaylist(id, name);
                          await refreshPlaylists();
                          pushToast(`Переименовано в «${name}»`);
                        },
                        onDeleteReleasePlaylist: async (id) => {
                          const target = playlistsState.playlists.find((p) => p.id === id);
                          await tauriBridge.deletePlaylist(id);
                          if (target && releasePlaylist === target.name) {
                            setReleasePlaylist('Все');
                            try { window.localStorage.setItem('asrx_release_playlist_v1', 'Все'); } catch { /* ignore */ }
                          }
                          if (lampaTvPrefs.lampa_playlist_id === id) patchLampaTvPrefs({ lampa_playlist_id: '' });
                          await refreshPlaylists();
                          pushToast(`Удалён плейлист «${target?.name || id}»`);
                        },
                        onReorderReleasePlaylists: async (ids) => {
                          await tauriBridge.reorderPlaylists(ids);
                          await refreshPlaylists();
                        },
                        onSetReleaseSortMode: async (id, sortMode) => {
                          await tauriBridge.setPlaylistSortMode(id, sortMode);
                          patchLampaTvPrefs({
                            playlist_sort_dirs: {
                              ...lampaTvPrefs.playlist_sort_dirs,
                              [id]: sortMode !== 'name' && sortMode !== 'manual',
                            },
                          });
                          await refreshPlaylists();
                        },
                        onSetLampaPlaylist: handleToggleLampaPlaylist,
                        onRefreshPlaylists: refreshPlaylists,
                        onImportSlintDb: async () => {
                          const rep = await tauriBridge.importPlaylistsFromSlintDb();
                          if (!rep) return;
                          await refreshPlaylists();
                          pushToast(`Импорт из Slint: +${rep.playlists_imported} пл., +${rep.links_imported} связей`);
                        },
                        onExportJson: async () => {
                          const res = await tauriBridge.exportPlaylistsJson();
                          pushToast(`Экспорт JSON: ${res.playlists_count} пл., ${res.items_count} связей`);
                        },
                        onImportJson: async () => {
                          const rep = await tauriBridge.importPlaylistsJson();
                          if (!rep) return;
                          await refreshPlaylists();
                          pushToast(`Импорт JSON: +${rep.playlists_imported} пл., +${rep.links_imported} связей`);
                        },
                        onExportM3uAll: async () => {
                          const res = await tauriBridge.exportPlaylistsM3u('asrx_playlists', mediaRows.map((r) => [r.title, r.infohash]));
                          pushToast(`M3U сохранён: ${res.items_count} шт.`);
                        },
                      }}
                    />
                  </Suspense>
                ) : activeTab === 'hum' ? (
                  <Suspense fallback={<div style={{ padding: 24, color: 'var(--text-muted)', fontSize: 12 }}>Загрузка Hum…</div>}>
                    <HumView
                      ws={humWs}
                      player={humPlayer}
                      design={design}
                      layout={layout}
                      tableConfig={activeTableConfig}
                      selectedId={selectedId}
                      checkedIds={checkedIds}
                      editMode={editMode}
                      skeletonMode={skeletonMode}
                      showSearchSlot={getCenterSlotVisible(activeTab, 'search')}
                      showQuick1Slot={getCenterSlotVisible(activeTab, 'quick_1')}
                      showQuick2Slot={getCenterSlotVisible(activeTab, 'quick_2')}
                      showPlaylistsSlot={getCenterSlotVisible(activeTab, 'playlists')}
                      showAlbumsSlot={getCenterSlotVisible(activeTab, 'albums')}
                      searchInputRef={searchRef}
                      telemetryBar={
                        telPos === 'above_table' ? (
                          <TelemetryStripBar
                            telemetry={telemetry}
                            speedHistory={speedHistory}
                            position={telPos}
                            widgets={layout.telemetry_bar_widgets}
                            onChangePosition={handleChangeTelemetryPosition}
                            onOpenSettings={() =>
                              openSettingsAt('tables_panels', {
                                tablesPanelsFocus: { sub: 'bottom_status' },
                              })
                            }
                          />
                        ) : null
                      }
                      onHideCenterSlot={(slot) => setCenterSlotVisible(activeTab, slot, false)}
                      onSelectRow={handleSelectRow}
                      onToggleCheck={handleToggleCheck}
                      onToggleCheckAll={handleToggleCheckAll}
                      onClearSelection={() => setCheckedIds(new Set())}
                      onUpdateTableConfig={handleUpdateTableConfig}
                      onOpenTableConfig={(t) => openTableConfigAt(t, activeTab)}
                      onToast={pushToast}
                    />
                  </Suspense>
                ) : activeTab === 'libreget' ? (
                  <Suspense fallback={<div style={{ padding: 24, color: 'var(--text-muted)', fontSize: 12 }}>Загрузка LibreGet…</div>}>
                    <LibreGetView
                      ws={libreWs}
                      audioPlayer={libreAudioPlayer}
                      design={design}
                      layout={layout}
                      tableConfig={activeTableConfig}
                      selectedId={selectedId}
                      checkedIds={checkedIds}
                      editMode={editMode}
                      skeletonMode={skeletonMode}
                      showSearchSlot={getCenterSlotVisible(activeTab, 'search')}
                      showQuick1Slot={getCenterSlotVisible(activeTab, 'quick_1')}
                      showQuick2Slot={getCenterSlotVisible(activeTab, 'quick_2')}
                      searchInputRef={searchRef}
                      telemetryBar={
                        telPos === 'above_table' ? (
                          <TelemetryStripBar
                            telemetry={telemetry}
                            speedHistory={speedHistory}
                            position={telPos}
                            widgets={layout.telemetry_bar_widgets}
                            onChangePosition={handleChangeTelemetryPosition}
                            onOpenSettings={() =>
                              openSettingsAt('tables_panels', {
                                tablesPanelsFocus: { sub: 'bottom_status' },
                              })
                            }
                          />
                        ) : null
                      }
                      rightPanelOpen={inspectorOverlay ? overlayInspOpen : showRightPanel}
                      onToggleRightPanel={handleToggleInspector}
                      onOpenRightTab={(t) => {
                        libreWs.setRightTab(t);
                        if (inspectorOverlay) {
                          setOverlayInspOpen(true);
                        } else if (!layout.zones.inspector.visible) {
                          updateLayout({
                            ...layout,
                            zones: {
                              ...layout.zones,
                              inspector: { ...layout.zones.inspector, visible: true },
                            },
                          });
                        }
                      }}
                      onOpenLibreGetSettings={() => openSettingsAt('downloads')}
                      onHideCenterSlot={(slot) => setCenterSlotVisible(activeTab, slot, false)}
                      onSelectRow={handleSelectRow}
                      onToggleCheck={handleToggleCheck}
                      onToggleCheckAll={handleToggleCheckAll}
                      onClearSelection={() => setCheckedIds(new Set())}
                      onUpdateTableConfig={handleUpdateTableConfig}
                      onOpenTableConfig={(t) => openTableConfigAt(t, activeTab)}
                    />
                  </Suspense>
                ) : activeTab === 'community' ? (
                  <Suspense fallback={<div style={{ padding: 24, color: 'var(--text-muted)', fontSize: 12 }}>Загрузка сообщества…</div>}>
                    <CommunityView
                      onToast={pushToast}
                      onOpenP2pSettings={() => openSettingsAt('p2p')}
                    />
                  </Suspense>
                ) : (
                  <>
                    <UnifiedHeader
                      activeTab={activeTab}
                      onSelectTab={handleSelectTab}
                      searchQuery={activeSearchQuery}
                      onSearchChange={(q) => {
                        setActiveSearchQuery(q);
                        if (!q.trim()) {
                          const slot = isMusic
                            ? 'music'
                            : activeTab === 'offline_downloads'
                              ? 'offline_downloads'
                              : activeTab === 'releases'
                                ? 'releases'
                                : null;
                          if (slot) {
                            setInlineTabFeed((prev) => {
                              if (!prev[slot] || prev[slot]?.mode !== 'query') return prev;
                              const next = { ...prev };
                              delete next[slot];
                              return next;
                            });
                          }
                        }
                      }}
                      tableFilter={searchQuery}
                      onTableFilterChange={setSearchQuery}
                      tableFilterPlaceholder={
                        isMusic
                          ? 'Фильтр треков…'
                          : activeTab === 'offline_downloads'
                            ? 'Фильтр загрузок…'
                            : activeTab === 'releases'
                              ? 'Фильтр фильмов…'
                              : 'Фильтр таблицы…'
                      }
                      searchInputRef={searchRef}
                      design={design}
                      layout={layout}
                      headerConfig={headerConfig}
                      telemetry={telemetry}
                      showSearchSlot={getCenterSlotVisible(activeTab, 'search')}
                      showQuick1Slot={getCenterSlotVisible(activeTab, 'quick_1')}
                      showQuick2Slot={getCenterSlotVisible(activeTab, 'quick_2')}
                      onHideCenterSlot={(slot) => setCenterSlotVisible(activeTab, slot, false)}
                      onOpenHeaderModal={() =>
                        openSettingsAt('tables_panels', {
                          tablesPanelsFocus: { sub: 'header', tabId: activeTab },
                        })
                      }
                      onOpenZoneModal={(z) => openSettingsAt('layout', { focusZone: z })}
                      onToggleInspector={handleToggleInspector}
                      smartInputBadge={
                        searchUxCfg.smart_omnibox_enabled
                          ? (() => {
                              const m = classifySmartInput(activeSearchQuery);
                              return m.kind !== 'text' ? { label: m.badgeLabel, tone: m.badgeTone } : null;
                            })()
                          : null
                      }
                      belowSearchSlot={
                        smartInputPrompt ? (
                          <SmartInputActionBar
                            match={smartInputPrompt}
                            busy={smartInputBusy}
                            onPlay={
                              smartInputPrompt.canPlayDirect
                                ? () => {
                                    const m = smartInputPrompt;
                                    setSmartInputBusy(true);
                                    void (async () => {
                                      try {
                                        if (m.kind === 'direct_media') {
                                          setSmartInputPrompt(null);
                                          setBuiltinHlsRequest({
                                            mediaUrl: m.normalized,
                                            title: m.raw.split('/').pop() || 'Видео URL',
                                            directPlay: true,
                                            engine: playerUxCfg.builtin_player_engine,
                                          });
                                        } else {
                                          const added = await tauriBridge.addMatrixTorrent({
                                            link: m.normalized,
                                            category: 'Поиск',
                                          });
                                          setMediaRows((prev) => [
                                            added,
                                            ...prev.filter((r) => r.infohash.toLowerCase() !== added.infohash.toLowerCase()),
                                          ]);
                                          setSmartInputPrompt(null);
                                          handlePlayRow(added, undefined, true);
                                        }
                                      } catch (err) {
                                        pushToast(`Ошибка: ${err instanceof Error ? err.message : String(err)}`);
                                      } finally {
                                        setSmartInputBusy(false);
                                      }
                                    })();
                                  }
                                : undefined
                            }
                            onSendToTv={
                              smartInputPrompt.canSendToTv
                                ? () => {
                                    const m = smartInputPrompt;
                                    setSmartInputBusy(true);
                                    void (async () => {
                                      try {
                                        if (m.kind === 'direct_media') {
                                          await handleCastUrlToTv(m.normalized, m.raw.split('/').pop() || 'Видео URL');
                                        } else {
                                          const added = await tauriBridge.addMatrixTorrent({
                                            link: m.normalized,
                                            category: 'Поиск',
                                          });
                                          setMediaRows((prev) => [
                                            added,
                                            ...prev.filter((r) => r.infohash.toLowerCase() !== added.infohash.toLowerCase()),
                                          ]);
                                          setSmartInputPrompt(null);
                                          await handleCastToTv(added);
                                        }
                                        setSmartInputPrompt(null);
                                      } catch (err) {
                                        pushToast(`Ошибка отправки на ТВ: ${err instanceof Error ? err.message : String(err)}`);
                                      } finally {
                                        setSmartInputBusy(false);
                                      }
                                    })();
                                  }
                                : undefined
                            }
                            onDownload={() => {
                              const m = smartInputPrompt;
                              setSmartInputPrompt(null);
                              if (m.kind === 'web_video' || m.kind === 'direct_media') {
                                setActiveTab('libreget');
                                libreWs.setInputMode('url');
                                libreWs.setUrlInput(m.normalized);
                                pushToast(`Ссылка передана в LibreGet (${m.badgeLabel})`);
                              } else {
                                void tauriBridge
                                  .rqbitAddTorrent(m.normalized)
                                  .then(() => {
                                    pushToast('Торрент добавлен в загрузки (rqbit)');
                                    setActiveTab('offline_downloads');
                                  })
                                  .catch((err) =>
                                    pushToast(`Ошибка добавления: ${err instanceof Error ? err.message : String(err)}`)
                                  );
                              }
                            }}
                            onDismiss={() => setSmartInputPrompt(null)}
                          />
                        ) : topPlayPrompt ? (
                          <TopPlayPickBar
                            prompt={topPlayPrompt}
                            onPlayPicked={() => {
                              const picked = topPlayPrompt.picked;
                              setTopPlayPrompt(null);
                              handlePlayRow(picked, undefined, true);
                            }}
                            onShowAll={() => {
                              const q = topPlayPrompt.query;
                              setTopPlayPrompt(null);
                              runSearchQuery(q, 'movies', 'releases');
                            }}
                            onDismiss={() => setTopPlayPrompt(null)}
                          />
                        ) : null
                      }
                      onPrimaryAction={(overrideQuery) => {
                        const q = (overrideQuery ?? activeSearchQuery).trim();
                        if (searchUxCfg.smart_omnibox_enabled && q) {
                          const match = classifySmartInput(q);
                          if (match.kind !== 'text') {
                            if (overrideQuery) setActiveSearchQuery(overrideQuery);
                            setSmartInputPrompt(match);
                            logUiAction('Поиск', 'ok', `SmartInput: ${match.badgeLabel}`, match.raw);
                            return;
                          }
                        } else {
                          const isMagnet = /^magnet:\?|^[0-9a-f]{32,40}$/i.test(q);
                          if (isMagnet) {
                            if (overrideQuery) setActiveSearchQuery(overrideQuery);
                            setAddTorrentOpen(true);
                            return;
                          }
                        }
                        if (isMusic) {
                          if (q) {
                            runSearchQuery(q, 'music', activeTab);
                            return;
                          }
                          if (isTauri) {
                            setWaveBusy(true);
                            void modulesExtBridge
                              .fetchMusicCharts(35)
                              .then((rows) => {
                                const merged = mergeDbStates(rows);
                                setMusicRows(merged);
                                setInlineTabFeed((prev) => {
                                  if (!prev.music) return prev;
                                  const next = { ...prev };
                                  delete next.music;
                                  return next;
                                });
                                if (merged.length > 0) setSelectedId(merged[0].id);
                                pushToast(`Чарт обновлён: ${merged.length} треков`);
                              })
                              .catch((err) =>
                                pushToast(`Ошибка поиска музыки: ${err instanceof Error ? err.message : String(err)}`)
                              )
                              .finally(() => setWaveBusy(false));
                          } else {
                            pushToast('Чарт музыки (preview)');
                          }
                          return;
                        }
                        if (activeTab === 'releases') {
                          if (q) {
                            runSearchQuery(q, 'movies', 'releases');
                            return;
                          }
                          setAddTorrentOpen(true);
                          return;
                        }
                        if (activeTab === 'offline_downloads') {
                          if (q) {
                            runSearchQuery(q, 'all_torrents', 'offline_downloads');
                            return;
                          }
                          if (isTauri) {
                            const targets = rqbitRows.filter((r) => r.status === 'Пауза' || r.status === 'Офлайн');
                            if (targets.length === 0) {
                              pushToast('Все раздачи rqbit уже активны');
                              return;
                            }
                            void Promise.all(
                              targets.map((r) => tauriBridge.rqbitControlTorrent(r.id.slice(3), 'start'))
                            )
                              .then(() => refreshRqbit())
                              .then(() => pushToast(`Запущена раздача: ${targets.length} торр.`))
                              .catch((err) =>
                                pushToast(`Ошибка rqbit: ${err instanceof Error ? err.message : String(err)}`)
                              );
                            return;
                          }
                          setMediaRows((prev) =>
                            prev.map((r) =>
                              r.status === 'Пауза' || r.status.includes('Офлайн')
                                ? { ...r, status: 'Раздаётся' }
                                : r
                            )
                          );
                          pushToast('Запущена раздача всех офлайн-загрузок');
                          return;
                        }
                        if (isHistFavTab) {
                          if (q) {
                            setTabSearchQueries((prev) => ({ ...prev, releases: q }));
                            setActiveTab('releases');
                            runSearchQuery(q, 'movies', 'releases');
                          } else if (activeTab === 'history' && isTauri) {
                            void tauriBridge.listHistoryRows(150).then((rows) => {
                              setHistoryRows(mergeDbStates(rows));
                              pushToast(`История обновлена: ${rows.length}`);
                            });
                          }
                          return;
                        }
                        runSearchQuery(q);
                      }}
                      onOpenRutrackerAuth={() => {
                        void tauriBridge.openRutrackerAuthWindow();
                        pushToast('Запрос окна авторизации RuTracker');
                      }}
                      onRefresh={() => {
                        if (isTauri && activeTab === 'offline_downloads') {
                          void Promise.all([tauriBridge.listMatrixTorrents(), tauriBridge.rqbitListTorrents()]).then(
                            ([mList, rList]) => {
                              setMediaRows(mergeDbStates(mList));
                              setRqbitRows(mergeDbStates(rList));
                              pushToast(`Синхронизировано: rqbit ${rList.length}, MatriX ${mList.length}`);
                            }
                          );
                          return;
                        }
                        if (isTauri && activeTab === 'releases') {
                          void tauriBridge.listMatrixTorrents().then((list) => {
                            setMediaRows(mergeDbStates(list));
                            pushToast(`Синхронизировано с MatriX: ${list.length}`);
                          });
                          return;
                        }
                        if (isMusic && isTauri) {
                          setWaveBusy(true);
                          void modulesExtBridge
                            .fetchMusicCharts(35)
                            .then((rows) => {
                              const merged = mergeDbStates(rows);
                              setMusicRows(merged);
                              pushToast(`Чарт музыки обновлён: ${merged.length} треков`);
                            })
                            .catch((err) =>
                              pushToast(`Ошибка чарта: ${err instanceof Error ? err.message : String(err)}`)
                            )
                            .finally(() => setWaveBusy(false));
                          return;
                        }
                        if (activeTab === 'history' && isTauri) {
                          void tauriBridge.listHistoryRows(150).then((rows) => {
                            setHistoryRows(mergeDbStates(rows));
                            pushToast(`История обновлена: ${rows.length}`);
                          });
                          return;
                        }
                        if (isSearchTab) {
                          if (searchFeedMode === 'query' && searchTabQuery.trim()) {
                            runSearchQuery(searchTabQuery);
                          } else {
                            void loadTop24Feed('24h', true);
                          }
                          return;
                        }
                        pushToast('Список обновлён');
                        tauriBridge.pushActivity({
                          trace_id: `tr-ref-${Date.now()}`,
                          action_title: 'Обновление списка',
                          module: 'Поиск',
                          status: 'ok',
                          message: `Обновлено записей: ${visibleRows.length}`,
                          source: isTauri ? 'Rust Core' : 'Mock IPC',
                          duration_ms: 64,
                        });
                      }}
                      onToggleVpn={handleToggleAwgService}
                      qualityFilter={qualityFilter}
                      onQualityFilterChange={setQualityFilter}
                      searchType={searchType}
                      onSearchTypeChange={setSearchType}
                      searchTracker={searchTracker}
                      onSearchTrackerChange={setSearchTracker}
                      searchSort={dropdownValueForSortStack(activeTableConfig, isHistFavTab ? 'date' : searchSort)}
                      onSearchSortChange={(nextSort) => {
                        setSearchSort(nextSort);
                        applySortFromDropdown(nextSort);
                      }}
                      searchPeriod={searchPeriod}
                      onSearchPeriodChange={setSearchPeriod}
                      searchGenre={searchGenre}
                      onSearchGenreChange={setSearchGenre}
                      topSource={topSource}
                      onTopSourceChange={(v) => {
                        setTopSource(v);
                        pushToast(v === 'chart' ? 'Источник музыки: Чарт' : 'Источник музыки: Трекеры');
                      }}
                      topPeriod={topPeriod}
                      onTopPeriodChange={(v) => {
                        setTopPeriod(v);
                        if (isSearchTab) {
                          if (searchPreset === 'movies') {
                            void loadTop24Feed(v === 'month' ? 'month' : v === 'year' ? 'year' : '24h', true);
                          } else if (searchPreset === 'music' && isTauri) {
                            setSearchFeedMode('top24');
                            setSearchBusy(true);
                            void modulesExtBridge
                              .fetchMusicCharts(35)
                              .then((rows) => {
                                setSearchRows(mergeDbStates(rows));
                                pushToast(`Топ музыки (${v === 'month' ? 'Месяц' : v === 'year' ? 'Год' : '24 часа'}): ${rows.length}`);
                              })
                              .catch((err) => pushToast(`Ошибка топа музыки: ${err instanceof Error ? err.message : String(err)}`))
                              .finally(() => setSearchBusy(false));
                          }
                        } else {
                          pushToast(`Период топа: ${v === 'day' ? '24ч' : v === 'month' ? 'Месяц' : v === 'year' ? 'Год' : 'Неделя'}`);
                        }
                      }}
                      onlyMine={onlyMine}
                      onToggleOnlyMine={() => setOnlyMine((v) => !v)}
                      downloadBackend={downloadCfg.backend}
                      onDownloadBackendChange={(backend: DownloadBackendKind) => {
                        const next = { ...downloadCfg, backend };
                        setDownloadCfg(next);
                        void modulesBridge.saveDownloads(next);
                        const lbl = backend === 'rqbit' ? 'librqbit (встроен.)' : 'TorrServer MatriX';
                        pushToast(`Движок загрузок: ${lbl}`);
                      }}
                      releasePlaylist={releasePlaylist}
                      onReleasePlaylistChange={handleChangeReleasePlaylist}
                      playlists={playlistsState.playlists}
                      musicTracksCount={musicRows.filter((r) => r.liked || r.offline_state === 'offline').length}
                      musicQueueCount={musicRows.length}
                      historyCount={historyRows.length}
                      favoritesCount={favoritesPool.length}
                      onOpenMusicFolder={() => {
                        void tauriBridge
                          .revealDownloadsFolder('Music')
                          .then((msg) => pushToast(`Открыто: ${msg}`))
                          .catch((err) => pushToast(`Ошибка папки: ${err instanceof Error ? err.message : String(err)}`));
                      }}
                      onSeedAllMusic={() => {
                        setMusicRows((prev) =>
                          prev.map((r) => (r.offline_state === 'offline' ? { ...r, status: 'Раздача' } : r))
                        );
                        pushToast('↑ Статус сохранённых треков обновлён (локальная библиотека)');
                      }}
                      onOpenMusicSettings={() => {
                        setActiveTab('settings');
                        setSettingsSubTab('music');
                      }}
                      onOpenSearchSettings={() => {
                        setActiveTab('settings');
                        setSettingsSubTab('search_cfg');
                      }}
                      onOpenImportExport={() => openSettingsAt('playlists')}
                      hideSpeedInRow2={(layout.telemetry_bar_position ?? 'above_table') === 'above_table'}
                      trashCount={trashRows.length}
                      onRestoreAllTrash={() =>
                        void handleRestoreTrashKeys(
                          trashRows.map((r) => r.trash_key || (r.id.startsWith('trash-') ? r.id.slice(6) : r.id))
                        )
                      }
                      onEmptyTrash={() => void handleEmptyTrash()}
                      onClearHistory={() => {
                        if (isTauri) {
                          if (!window.confirm('Очистить всю историю просмотров и сбросить счётчики запусков?')) {
                            return;
                          }
                          void tauriBridge
                            .clearHistoryRows()
                            .then(() => {
                              setHistoryRows([]);
                              for (const k of Object.keys(dbStatesRef.current)) {
                                if (dbStatesRef.current[k].opens) {
                                  dbStatesRef.current[k] = { ...dbStatesRef.current[k], opens: 0 };
                                }
                              }
                              setMediaRows((cur) => cur.map((r) => ({ ...r, opens: 0 })));
                              setSearchRows((cur) => cur.map((r) => ({ ...r, opens: 0 })));
                              pushToast('История просмотров очищена');
                            })
                            .catch((err) =>
                              pushToast(`Ошибка очистки истории: ${err instanceof Error ? err.message : String(err)}`)
                            );
                          return;
                        }
                        const prev = historyRows;
                        setHistoryRows([]);
                        setMediaRows((cur) => cur.map((r) => ({ ...r, opens: 0 })));
                        showUndo('История просмотров очищена', () => {
                          setHistoryRows(prev);
                          setUndoAction(null);
                        });
                      }}
                      editMode={editMode}
                      searchBusy={searchBusy}
                      onToast={pushToast}
                      searchPreset={searchPreset}
                      searchQueryOptions={searchQueryOptions}
                      onSearchQueryOptionsChange={setSearchQueryOptions}
                      onApplySearchOptions={(nextOpts) => {
                        const q = activeSearchQuery.trim();
                        if (q && !/^magnet:\?|^[0-9a-f]{32,40}$/i.test(q)) {
                          const targetPreset: SearchPresetId = isMusic
                            ? 'music'
                            : activeTab === 'offline_downloads'
                              ? 'all_torrents'
                              : activeTab === 'releases'
                                ? 'movies'
                                : searchPreset;
                          runSearchQuery(q, targetPreset, activeTab, nextOpts);
                        } else {
                          pushToast(
                            isSearchQueryOptionsDefault(nextOpts)
                              ? 'Параметры поиска и сортировки сброшены'
                              : 'Параметры поиска сохранены для следующего запроса'
                          );
                        }
                      }}
                      onSelectSearchPreset={(nextPreset) => {
                        updateSearchPreset(nextPreset);
                        setQualityFilter('Все');
                        if (searchTabQuery.trim()) {
                          runSearchQuery(searchTabQuery, nextPreset);
                        } else if (nextPreset === 'movies') {
                          void loadTop24Feed(topPeriod === 'month' ? 'month' : topPeriod === 'year' ? 'year' : '24h', false);
                        } else if (nextPreset === 'music' && isTauri) {
                          setSearchFeedMode('top24');
                          setSearchBusy(true);
                          void modulesExtBridge
                            .fetchMusicCharts(35)
                            .then((rows) => setSearchRows(mergeDbStates(rows)))
                            .catch((err) => pushToast(`Ошибка топа музыки: ${err instanceof Error ? err.message : String(err)}`))
                            .finally(() => setSearchBusy(false));
                        }
                      }}
                      isTopFeedMode={searchFeedMode === 'top24'}
                      onToggleTopMode={() => {
                        if (searchFeedMode === 'top24') {
                          setSearchFeedMode('query');
                          return;
                        }
                        if (searchPreset === 'music' && isTauri) {
                          setSearchFeedMode('top24');
                          setSearchBusy(true);
                          void modulesExtBridge
                            .fetchMusicCharts(35)
                            .then((rows) => {
                              setSearchRows(mergeDbStates(rows));
                              pushToast(`Топ музыки: ${rows.length}`);
                            })
                            .catch((err) => pushToast(`Ошибка топа музыки: ${err instanceof Error ? err.message : String(err)}`))
                            .finally(() => setSearchBusy(false));
                        } else {
                          void loadTop24Feed(topPeriod === 'month' ? 'month' : topPeriod === 'year' ? 'year' : '24h', true);
                        }
                      }}
                      musicSourceFilter={searchMusicSourceFilter}
                      onMusicSourceFilterChange={setSearchMusicSourceFilter}
                      searchResultCount={visibleRows.length}
                      waveFilters={deck.waveFilters}
                      onWaveFiltersChange={deck.setWaveFilters}
                      onResetWaveFilters={deck.resetWaveFilters}
                    />
                    {headerConfig.preset !== 'compact' &&
                      getCenterSlotVisible(activeTab, 'quick_2') &&
                      (activeTab === 'my_wave' || activeTab === 'music' || activeTab === 'my_wave_sub') && (
                      <MusicWaveFilterBar
                        filters={deck.waveFilters}
                        qualityFilter={qualityFilter}
                        onQualityFilterChange={setQualityFilter}
                        onChange={(next) => {
                          deck.setWaveFilters(next);
                        }}
                        onReset={deck.resetWaveFilters}
                        onHideSlot={() => setCenterSlotVisible(activeTab, 'quick_2', false)}
                      />
                    )}
                    {activeTab === 'offline_downloads' && getCenterSlotVisible(activeTab, 'quick_2') && (
                      <DownloadsControlBar
                        compact={headerConfig.preset === 'compact'}
                        activeFilter={dlFilter}
                        counts={dlCounts}
                        selectedCount={checkedIds.size}
                        ecoMode={settings.portable.eco_mode}
                        telemetry={telemetry}
                        qualityFilter={qualityFilter}
                        onQualityFilterChange={setQualityFilter}
                        sortMode={dropdownValueForSortStack(activeTableConfig, 'progress')}
                        onSortModeChange={(nextSort) => {
                          setSearchSort(nextSort);
                          applySortFromDropdown(nextSort);
                        }}
                        onSelectFilter={setDlFilter}
                        onToggleEco={() => {
                          const nextEco = !settings.portable.eco_mode;
                          updateSettings({ ...settings, portable: { ...settings.portable, eco_mode: nextEco } });
                          pushToast(nextEco ? 'Эко-режим: движки спят при простое' : 'Эко-режим отключён');
                        }}
                        onOpenAddMagnet={() => setAddTorrentOpen(true)}
                        onResumeAll={() => {
                          if (isTauri) {
                            const targets = rqbitRows.filter((r) => r.status === 'Пауза');
                            void Promise.all(
                              targets.map((r) => tauriBridge.rqbitControlTorrent(r.id.slice(3), 'start'))
                            ).then(() => refreshRqbit());
                          }
                          setMediaRows((prev) => prev.map((r) => (r.status === 'Пауза' ? { ...r, status: 'Загрузка' } : r)));
                          pushToast('Все приостановленные загрузки возобновлены');
                        }}
                        onPauseAll={() => {
                          if (isTauri) {
                            const targets = rqbitRows.filter((r) => r.status === 'Загрузка');
                            void Promise.all(
                              targets.map((r) => tauriBridge.rqbitControlTorrent(r.id.slice(3), 'pause'))
                            ).then(() => refreshRqbit());
                          }
                          setMediaRows((prev) => prev.map((r) => (r.status === 'Загрузка' ? { ...r, status: 'Пауза' } : r)));
                          pushToast('Активные загрузки поставлены на паузу');
                        }}
                        onOpenFolder={() => {
                          void tauriBridge
                            .revealDownloadsFolder(selectedRow?.id.startsWith('rq-') ? selectedRow.output_folder : undefined)
                            .then((msg) => pushToast(`Открыто: ${msg}`))
                            .catch((err) => pushToast(`Ошибка: ${err instanceof Error ? err.message : String(err)}`));
                        }}
                        onClearWatched={() => {
                          const targets = dlCombinedPool.filter(
                            (r) => r.watched && (r.progress >= 100 || r.status.includes('Офлайн'))
                          );
                          if (targets.length === 0) {
                            pushToast('Нет завершённых просмотренных загрузок');
                            return;
                          }
                          if (isTauri && !window.confirm(`Удалить завершённые просмотренные загрузки (${targets.length} шт.) с диска?`)) {
                            return;
                          }
                          if (isTauri) {
                            const rqWatched = targets.filter((r) => r.id.startsWith('rq-'));
                            if (rqWatched.length > 0) {
                              void Promise.all(
                                rqWatched.map((r) => tauriBridge.rqbitControlTorrent(r.id.slice(3), 'delete'))
                              ).then(() => refreshRqbit());
                            }
                            setMediaRows((cur) => cur.filter((r) => !(r.watched && (r.progress >= 100 || r.status.includes('Офлайн')))));
                            pushToast(`Удалено просмотренных: ${targets.length}`);
                            return;
                          }
                          const prev = mediaRows;
                          setMediaRows((cur) => cur.filter((r) => !(r.watched && (r.progress >= 100 || r.status.includes('Офлайн')))));
                          showUndo('Просмотренные загрузки удалены', () => {
                            setMediaRows(prev);
                            setUndoAction(null);
                          });
                        }}
                        onBulkStart={() => {
                          if (isTauri) {
                            const rqIds = [...checkedIds].filter((id) => id.startsWith('rq-'));
                            void Promise.all(
                              rqIds.map((id) => tauriBridge.rqbitControlTorrent(id.slice(3), 'start'))
                            ).then(() => refreshRqbit());
                          }
                          setMediaRows((prev) => prev.map((r) => (checkedIds.has(r.id) ? { ...r, status: 'Загрузка' } : r)));
                          pushToast(`Запущено загрузок: ${checkedIds.size}`);
                        }}
                        onBulkPause={() => {
                          if (isTauri) {
                            const rqIds = [...checkedIds].filter((id) => id.startsWith('rq-'));
                            void Promise.all(
                              rqIds.map((id) => tauriBridge.rqbitControlTorrent(id.slice(3), 'pause'))
                            ).then(() => refreshRqbit());
                          }
                          setMediaRows((prev) => prev.map((r) => (checkedIds.has(r.id) ? { ...r, status: 'Пауза' } : r)));
                          pushToast(`На паузе: ${checkedIds.size}`);
                        }}
                        onBulkVerify={() => {
                          const rqIds = [...checkedIds].filter((id) => id.startsWith('rq-'));
                          if (isTauri && rqIds.length > 0) {
                            void Promise.all(rqIds.map((id) => tauriBridge.verifyRqbitFiles(id.slice(3))))
                              .then((msgs) => pushToast(msgs[0] || `Проверено: ${rqIds.length} шт.`))
                              .catch((err) =>
                                pushToast(`Ошибка проверки: ${err instanceof Error ? err.message : String(err)}`)
                              );
                            return;
                          }
                          pushToast(`Выберите загрузки rqbit для проверки файлов (${checkedIds.size} шт.)`);
                        }}
                        onBulkDelete={() => {
                          const targets = dlCombinedPool.filter((r) => checkedIds.has(r.id));
                          const count = checkedIds.size;
                          if (count === 0) return;
                          if (isTauri && !window.confirm(`Удалить выбранные загрузки (${count} шт.) с диска? Копии сохранятся в Корзине.`)) {
                            return;
                          }
                          void sendRowsToTrash(targets, 'offline_downloads');
                          if (isTauri) {
                            const rqIds = [...checkedIds].filter((id) => id.startsWith('rq-'));
                            if (rqIds.length > 0) {
                              void Promise.all(
                                rqIds.map((id) => tauriBridge.rqbitControlTorrent(id.slice(3), 'delete'))
                              ).then(() => refreshRqbit());
                            }
                            setMediaRows((cur) => cur.filter((r) => !checkedIds.has(r.id)));
                            setCheckedIds(new Set());
                            pushToast(`Удалено загрузок (в Корзине): ${count}`);
                            return;
                          }
                          const prev = mediaRows;
                          setMediaRows((cur) => cur.filter((r) => !checkedIds.has(r.id)));
                          setCheckedIds(new Set());
                          showUndo('Выбранные загрузки в корзине', () => {
                            setMediaRows(prev);
                            void handleRestoreTrashKeys(targets.map((r) => `offline_downloads:${(r.infohash || r.id).toLowerCase()}`));
                            setUndoAction(null);
                          });
                        }}
                        onClearSelection={() => setCheckedIds(new Set())}
                        onOpenEngineSettings={() => openSettingsAt('downloads')}
                        onOpenStorageSettings={() => openSettingsAt('storage')}
                        onHideSlot={() => setCenterSlotVisible(activeTab, 'quick_2', false)}
                        playlists={dlPlaylistsState.playlists}
                        activePlaylistId={dlPlaylistId}
                        totalDownloadsCount={dlCounts.all}
                        startupPolicy={dlStartupPolicy}
                        onSelectPlaylist={(plId) => {
                          setCheckedIds(new Set());
                          setDlPlaylistId(plId);
                          setActiveLocalTabPlaylist('offline_downloads', plId);
                        }}
                        onCreatePlaylist={(name) => {
                          try {
                            const rec = createLocalTabPlaylist('offline_downloads', name);
                            setDlPlaylistsState(loadLocalTabPlaylists('offline_downloads'));
                            setDlPlaylistId(rec.id);
                            setActiveLocalTabPlaylist('offline_downloads', rec.id);
                            pushToast(`Создан плейлист «${rec.name}»`);
                          } catch (err) {
                            pushToast(err instanceof Error ? err.message : String(err));
                          }
                        }}
                        onRenamePlaylist={(plId, name) => {
                          try {
                            renameLocalTabPlaylist('offline_downloads', plId, name);
                            setDlPlaylistsState(loadLocalTabPlaylists('offline_downloads'));
                            pushToast(`Плейлист переименован в «${name}»`);
                          } catch (err) {
                            pushToast(err instanceof Error ? err.message : String(err));
                          }
                        }}
                        onDeletePlaylist={(plId) => {
                          try {
                            deleteLocalTabPlaylist('offline_downloads', plId);
                            const reloaded = loadLocalTabPlaylists('offline_downloads');
                            setDlPlaylistsState(reloaded);
                            if (dlPlaylistId === plId) setDlPlaylistId(reloaded.activeId);
                            pushToast('Плейлист удалён');
                          } catch (err) {
                            pushToast(err instanceof Error ? err.message : String(err));
                          }
                        }}
                        onChangeStartupPolicy={(policy) => {
                          setStartupPlaylistPolicy(policy, 'offline_downloads');
                          setDlStartupPolicy(policy);
                        }}
                      />
                    )}
                    {activeTab === 'releases' && getCenterSlotVisible(activeTab, 'quick_2') && (
                      <ReleasesControlBar
                        compact={headerConfig.preset === 'compact'}
                        activeFilter={releaseFilter}
                        counts={releaseCounts}
                        selectedCount={checkedIds.size}
                        clipboardMonitor={clipboardMonitor}
                        telemetry={telemetry}
                        speedHistory={speedHistory}
                        onSelectFilter={setReleaseFilter}
                        onToggleClipboard={() => {
                          setClipboardMonitor((v) => {
                            pushToast(!v ? 'Мониторинг буфера обмена включён' : 'Мониторинг буфера обмена выключен');
                            return !v;
                          });
                        }}
                        onOpenAddTorrent={() => setAddTorrentOpen(true)}
                        onDropRamCache={() => {
                          void modulesBridge.dropMatrixCache().then((msg) => pushToast(msg));
                        }}
                        onExportM3uAll={() => {
                          const items: [string, string][] = visibleRows.map((r) => [r.title, r.infohash]);
                          void tauriBridge
                            .exportPlaylistsM3u(releasePlaylist === 'Все' ? 'asrx_all' : releasePlaylist, items)
                            .then((res) => pushToast(`M3U сохранён: ${res.items_count} шт. (${res.path})`))
                            .catch((err) =>
                              pushToast(`Ошибка M3U: ${err instanceof Error ? err.message : String(err)}`)
                            );
                        }}
                        onExportJson={() => {
                          void tauriBridge
                            .exportPlaylistsJson()
                            .then((res) => pushToast(`JSON сохранён: ${res.playlists_count} пл., ${res.items_count} связей`))
                            .catch((err) =>
                              pushToast(`Ошибка JSON: ${err instanceof Error ? err.message : String(err)}`)
                            );
                        }}
                        onBulkPlay={() => {
                          const first = visibleRows.find((r) => checkedIds.has(r.id));
                          if (first) handlePlayRow(first);
                        }}
                        onBulkFavorite={() => {
                          const targets = visibleRows.filter((r) => checkedIds.has(r.id));
                          setMediaRows((prev) => prev.map((r) => (checkedIds.has(r.id) ? { ...r, in_lib: true } : r)));
                          for (const r of targets) {
                            const h = (r.infohash || '').toLowerCase();
                            if (!h) continue;
                            dbStatesRef.current[h] = { ...dbStatesRef.current[h], in_lib: true };
                            void tauriBridge.toggleMediaFlag(r.infohash, 'in_lib', true);
                            if (isTauri) {
                              void tauriBridge.toggleTorrentPlaylist(SYSTEM_FAVORITES_ID, h, true);
                            }
                          }
                          if (isTauri && targets.length > 0) {
                            void refreshPlaylists();
                          }
                          pushToast(`Добавлено в «${SYSTEM_FAVORITES_NAME}»: ${targets.length}`);
                        }}
                        onBulkCopyMagnet={() => {
                          const magnets = visibleRows
                            .filter((r) => checkedIds.has(r.id) && r.infohash)
                            .map((r) => `magnet:?xt=urn:btih:${r.infohash}`)
                            .join('\n');
                          navigator.clipboard?.writeText(magnets).catch(() => undefined);
                          pushToast(`Скопировано magnet-ссылок: ${checkedIds.size}`);
                        }}
                        onBulkDelete={() => {
                          const targets = visibleRows.filter((r) => checkedIds.has(r.id));
                          if (targets.length === 0) return;
                          if (isTauri && !window.confirm(`Удалить выбранные раздачи (${targets.length} шт.)? Копии сохранятся в Корзине.`)) {
                            return;
                          }
                          const activePlId = activeReleasePlaylist?.id || '';
                          void sendRowsToTrash(targets, 'releases', activePlId);
                          if (isTauri) {
                            const matrixTargets = targets.filter((r) => !r.not_in_matrix && r.infohash);
                            const missingTargets = targets.filter((r) => r.not_in_matrix && r.infohash);
                            if (matrixTargets.length > 0) {
                              void Promise.all(matrixTargets.map((r) => tauriBridge.removeMatrixTorrent(r.infohash)));
                            }
                            if (missingTargets.length > 0 && activePlId) {
                              void Promise.all(
                                missingTargets.map((r) => tauriBridge.toggleTorrentPlaylist(activePlId, r.infohash, false))
                              ).then(() => refreshPlaylists());
                            }
                            setMediaRows((cur) => cur.filter((r) => !checkedIds.has(r.id)));
                            setCheckedIds(new Set());
                            pushToast(`Удалено (в Корзине): ${targets.length}`);
                            return;
                          }
                          const prev = mediaRows;
                          setMediaRows((cur) => cur.filter((r) => !checkedIds.has(r.id)));
                          setCheckedIds(new Set());
                          showUndo('Выбранные раздачи в корзине', () => {
                            setMediaRows(prev);
                            void handleRestoreTrashKeys(targets.map((r) => `releases:${(r.infohash || r.id).toLowerCase()}`));
                            setUndoAction(null);
                          });
                        }}
                        onClearSelection={() => setCheckedIds(new Set())}
                        playlistFilter={releasePlaylist}
                        onPlaylistFilterChange={handleChangeReleasePlaylist}
                        sortMode={
                          isRelFeedActive
                            ? dropdownValueForSortStack(activeTableConfig, releasesFeedSort)
                            : releaseSort === 'manual'
                              ? 'manual'
                              : dropdownValueForSortStack(activeTableConfig, releaseSort)
                        }
                        onSortModeChange={(mode) => {
                          if (isRelFeedActive) {
                            const nextFeedSort = mode === 'manual' ? 'seeds' : mode;
                            setReleasesFeedSort(nextFeedSort);
                            applySortFromDropdown(nextFeedSort);
                            try {
                              localStorage.setItem('asrx.releases_feed_sort', nextFeedSort);
                            } catch {
                              // ignore storage errors
                            }
                            logUiAction('Фильмы', 'ok', 'Сортировка Топ/Поиска (отдельно от плейлиста)', nextFeedSort);
                            return;
                          }
                          setReleaseSort(mode);
                          if (mode !== 'manual') {
                            applySortFromDropdown(mode);
                          }
                          const desc = mode !== 'name' && mode !== 'manual';
                          if (activeReleasePlaylist) {
                            const targetPlId = activeReleasePlaylist.id;
                            setPlaylistsState((prev) => ({
                              ...prev,
                              playlists: prev.playlists.map((p) =>
                                p.id === targetPlId ? { ...p, sort_mode: mode } : p
                              ),
                            }));
                            void tauriBridge.setPlaylistSortMode(targetPlId, mode).then(() => refreshPlaylists());
                            patchLampaTvPrefs({
                              playlist_sort_dirs: {
                                ...lampaTvPrefs.playlist_sort_dirs,
                                [activeReleasePlaylist.id]: desc,
                              },
                            });
                          } else {
                            patchLampaTvPrefs({
                              lampa_sort_col: mode === 'manual' ? 'new' : mode,
                              lampa_sort_desc: desc,
                            });
                          }
                        }}
                        playlists={playlistsState.playlists}
                        playlistLinks={playlistsState.links}
                        lampaPlaylistId={lampaTvPrefs.lampa_playlist_id}
                        onToggleLampaPlaylist={handleToggleLampaPlaylist}
                        missingPlaylistCount={missingPlaylistCount}
                        onClearMissingPlaylistRows={() => void handleClearMissingPlaylistRows()}
                        restoreProgress={restoreProgress}
                        onRestoreMissingPlaylistRows={() => void runPlaylistRestore(true)}
                        onOpenPlaylistsManager={() => openSettingsAt('playlists')}
                        seedsBusy={seedsBusy}
                        onRefreshSeeds={() => {
                          const scope = visibleRows.length > 0 ? visibleRows : mediaRows;
                          seedsAttemptedRef.current.clear();
                          void refreshSeedsForRows(scope, true);
                          const missingKeys = scope
                            .filter((r) => !r.poster_url || r.kp == null || r.imdb == null || isRawMetaDesc(r.description))
                            .map((r) => metaAttemptKey(r));
                          if (missingKeys.length > 0) {
                            clearMetaCheckedKeys(missingKeys);
                            for (const k of missingKeys) {
                              posterAttemptedRef.current.delete(k);
                              clickMetaAttemptedRef.current.delete(k);
                            }
                            setPosterBackfillTick((t) => t + 1);
                            logUiAction('Фильмы', 'ok', 'Обновление недостающих данных', `Строк без полных оценок/постера/описания: ${missingKeys.length}`, { source: 'UI' });
                            pushToast(`Обновление недостающих постеров, описаний и оценок (${missingKeys.length})…`);
                          } else {
                            pushToast('Все постеры, описания и оценки уже загружены');
                          }
                        }}
                        onForceRefreshAllMeta={() => {
                          const scope = inlineTabFeed.releases
                            ? inlineTabFeed.releases.rows
                            : visibleRows.length > 0
                              ? visibleRows
                              : mediaRows;
                          seedsAttemptedRef.current.clear();
                          void refreshSeedsForRows(scope, true);
                          clearMetaCheckedKeys();
                          posterAttemptedRef.current.clear();
                          clickMetaAttemptedRef.current.clear();
                          for (const r of scope) {
                            forceMetaKeysRef.current.add(metaAttemptKey(r));
                            const n = metaNormTitleKey(r.title);
                            if (n.length >= 2) forceMetaKeysRef.current.add(`t:${n}|topic`);
                          }
                          setPosterBackfillTick((t) => t + 1);
                          logUiAction('Фильмы', 'ok', 'Полная перепроверка метаданных', `Запущен force_refresh для ${scope.length} строк (постеры, описания, оценки)`, { source: 'UI' });
                          pushToast(`Перепроверка постеров, описаний и оценок (${scope.length})…`);
                        }}
                        onPickTorrentFile={() => {
                          if (!isTauri) {
                            setAddTorrentOpen(true);
                            return;
                          }
                          const cat = releasePlaylist === 'Все' ? SYSTEM_FAVORITES_NAME : releasePlaylist;
                          void tauriBridge
                            .pickAndAddTorrentFile('matrix', cat)
                            .then((res) => {
                              if (!res) return;
                              const created = res as MediaRow;
                              setMediaRows((prev) => [created, ...prev.filter((r) => r.id !== created.id)]);
                              setSelectedId(created.id);
                              void assignRowToPlaylistByName(created.infohash, cat);
                              clearSearchAfterTorrentAdd();
                              pushToast(`Загружен .torrent: ${created.title}`);
                            })
                            .catch((err) =>
                              pushToast(`Ошибка .torrent: ${err instanceof Error ? err.message : String(err)}`)
                            );
                        }}
                        onPasteFromClipboard={() => {
                          void tauriBridge.readClipboardText().then((raw) => {
                            const clean = raw.trim();
                            if (/^magnet:\?|^[0-9a-f]{32,40}$/i.test(clean)) {
                              const cat = releasePlaylist === 'Все' ? SYSTEM_FAVORITES_NAME : releasePlaylist;
                              void tauriBridge
                                .addMatrixTorrent({ link: clean, category: cat })
                                .then((created) => {
                                  setMediaRows((prev) => [created, ...prev.filter((r) => r.id !== created.id)]);
                                  setSelectedId(created.id);
                                  void assignRowToPlaylistByName(created.infohash, cat);
                                  clearSearchAfterTorrentAdd();
                                  pushToast(`Добавлено из буфера: ${created.title}`);
                                })
                                .catch((err) =>
                                  pushToast(`Ошибка добавления: ${err instanceof Error ? err.message : String(err)}`)
                                );
                            } else {
                              setAddTorrentOpen(true);
                              if (clean) pushToast('В буфере не найдена magnet-ссылка');
                            }
                          });
                        }}
                        onQuickAddMagnet={(link) => {
                          void (async () => {
                            try {
                              const cat = releasePlaylist === 'Все' ? SYSTEM_FAVORITES_NAME : releasePlaylist;
                              const created = await tauriBridge.addMatrixTorrent({ link, category: cat });
                              setMediaRows((prev) => [created, ...prev.filter((r) => r.id !== created.id)]);
                              setSelectedId(created.id);
                              await assignRowToPlaylistByName(created.infohash, cat);
                              clearSearchAfterTorrentAdd();
                              pushToast(`Добавлено в MatriX: ${created.title}`);
                            } catch (err) {
                              pushToast(`Ошибка добавления: ${err instanceof Error ? err.message : String(err)}`);
                            }
                          })();
                        }}
                        onHideSlot={() => setCenterSlotVisible(activeTab, 'quick_2', false)}
                      />
                    )}
                    <div
                      className={`telemetry-drop-zone${stripDropZone === 'top' ? ' drop-active' : ''}`}
                      onDragOver={handleStripDragOver('top')}
                      onDragLeave={() => setStripDropZone((z) => (z === 'top' ? null : z))}
                      onDrop={handleStripDrop('top')}
                      style={{ display: 'flex', flexDirection: 'column', flex: 1, minHeight: 0, minWidth: 0 }}
                    >
                      {telPos === 'above_table' && !isMusic && !isSearchTab && !isHistFavTab && (
                        <TelemetryStripBar
                          telemetry={telemetry}
                          speedHistory={speedHistory}
                          position={telPos}
                          widgets={layout.telemetry_bar_widgets}
                          onChangePosition={handleChangeTelemetryPosition}
                          onOpenSettings={() =>
                            openSettingsAt('tables_panels', {
                              tablesPanelsFocus: { sub: 'bottom_status' },
                            })
                          }
                        />
                      )}
                      {activeTab === 'music_playlists' && getCenterSlotVisible('music_playlists', 'playlists') && (
                        <div
                          className="center-slot-bar"
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            flexWrap: 'wrap',
                            gap: 6,
                            padding: '6px 10px',
                            background: 'var(--bg-surface)',
                            borderBottom: '1px solid var(--border)',
                            fontSize: 11.5,
                          }}
                        >
                          <span style={{ color: 'var(--text-dim)', fontSize: 10.5, marginRight: 2 }}>
                            Муз. плейлисты (SQLite):
                          </span>
                          {playlistsState.music_playlists.length === 0 ? (
                            <span style={{ color: 'var(--text-dim)', fontSize: 11 }}>
                              пока нет — создайте справа
                            </span>
                          ) : (
                            playlistsState.music_playlists.map((mp) => {
                              const active = selectedMusicPlaylistId === mp.id;
                              const cnt = (musicPlaylistLinks[mp.id] || []).length || mp.track_count;
                              return (
                                <button
                                  key={mp.id}
                                  type="button"
                                  className={`argus-btn xs${active ? ' accent' : ''}`}
                                  onClick={() => {
                                    setCheckedIds(new Set());
                                    setSelectedMusicPlaylistId(mp.id);
                                    setLastUsedTabPlaylist('music_playlists', mp.id);
                                  }}
                                >
                                  <span>{mp.name}</span>
                                  <span className="mono tnum" style={{ opacity: 0.7 }}>{cnt}</span>
                                </button>
                              );
                            })
                          )}
                          {selectedMusicPlaylistId && selectedMusicPlaylistId !== SYSTEM_MUSIC_FAVORITES_ID && (
                            <button
                              type="button"
                              className="argus-btn xs"
                              title="Удалить выбранный музыкальный плейлист"
                              onClick={() => {
                                const cur = playlistsState.music_playlists.find((p) => p.id === selectedMusicPlaylistId);
                                if (cur && window.confirm(`Удалить музыкальный плейлист «${cur.name}»?`)) {
                                  void handleDeleteMusicPlaylist(cur.id);
                                }
                              }}
                            >
                              <ArgusIcon name="trash" size={11} />
                            </button>
                          )}
                          <select
                            className="argus-inp"
                            value={
                              musicStartupPolicy.mode === 'specific' && musicStartupPolicy.specificId
                                ? `specific:${musicStartupPolicy.specificId}`
                                : musicStartupPolicy.mode === 'all'
                                  ? 'last_used'
                                  : musicStartupPolicy.mode
                            }
                            onChange={(e) => {
                              const val = e.target.value;
                              const next: StartupPlaylistPolicy = val.startsWith('specific:')
                                ? { mode: 'specific', specificId: val.slice('specific:'.length) }
                                : { mode: val as StartupPlaylistPolicyMode };
                              setStartupPlaylistPolicy(next, 'music_playlists');
                              setMusicStartupPolicy(next);
                            }}
                            title="Какой музыкальный плейлист открывать при старте программы"
                            style={{ height: 24, fontSize: 11, width: 'min(185px, 44vw)' }}
                          >
                            <option value="last_used">Старт: Последний (по ум.: ★)</option>
                            <option value="always_favorites">Старт: Всегда «★ Избранное»</option>
                            {playlistsState.music_playlists.map((mp) => (
                              <option key={mp.id} value={`specific:${mp.id}`}>
                                Старт: {mp.name}
                              </option>
                            ))}
                          </select>
                          <form
                            onSubmit={(e) => {
                              e.preventDefault();
                              const trimmed = newMusicPlaylistName.trim();
                              if (!trimmed) return;
                              void modulesExtBridge
                                .createMusicPlaylist(trimmed)
                                .then(async (rec) => {
                                  setNewMusicPlaylistName('');
                                  await refreshPlaylists();
                                  setSelectedMusicPlaylistId(rec.id);
                                  setLastUsedTabPlaylist('music_playlists', rec.id);
                                  pushToast(`Создан муз. плейлист «${rec.name}»`);
                                })
                                .catch((err) =>
                                  pushToast(`Ошибка создания: ${err instanceof Error ? err.message : String(err)}`)
                                );
                            }}
                            style={{ display: 'flex', alignItems: 'center', gap: 4, marginLeft: 'auto' }}
                          >
                            <input
                              type="text"
                              className="argus-inp"
                              value={newMusicPlaylistName}
                              onChange={(e) => setNewMusicPlaylistName(e.target.value)}
                              placeholder="Новый муз. плейлист…"
                              style={{ width: 'min(170px, 42vw)', height: 24, fontSize: 11 }}
                            />
                            <button
                              type="submit"
                              className="argus-btn xs primary"
                              disabled={!newMusicPlaylistName.trim()}
                            >
                              <ArgusIcon name="plus" size={11} />
                            </button>
                          </form>
                          <button
                            type="button"
                            className="slot-hide-btn"
                            onClick={() => setCenterSlotVisible('music_playlists', 'playlists', false)}
                            title="Скрыть панель «Плейлисты» на этой вкладке"
                          >
                            Скрыть
                          </button>
                        </div>
                      )}
                      {activeTab === 'offline_downloads' && inlineTabFeed.offline_downloads && (
                        <div
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            flexWrap: 'wrap',
                            gap: 8,
                            padding: '5px 12px',
                            background: 'rgba(var(--accent-rgb), 0.1)',
                            borderBottom: '1px solid rgba(var(--accent-rgb), 0.25)',
                            fontSize: 11.5,
                          }}
                        >
                          <ArgusIcon
                            name={inlineTabFeed.offline_downloads.mode === 'query' ? 'search' : 'flame'}
                            size={12}
                          />
                          <span style={{ color: 'var(--text-muted)' }}>
                            {inlineTabFeed.offline_downloads.mode === 'query' ? 'Поиск торрентов: ' : 'Топ RuTor: '}
                            <strong style={{ color: 'var(--text)' }}>
                              {inlineTabFeed.offline_downloads.mode === 'query'
                                ? `«${inlineTabFeed.offline_downloads.query || ''}»`
                                : DOWNLOADS_TOP_ITEMS.find((it) => it.id === inlineTabFeed.offline_downloads?.mode)?.label ||
                                  inlineTabFeed.offline_downloads.mode}
                            </strong>{' '}
                            ({inlineTabFeed.offline_downloads.rows.length})
                          </span>
                          <button
                            type="button"
                            className="argus-btn xs"
                            style={{ marginLeft: 'auto' }}
                            onClick={() => {
                              setInlineTabFeed((prev) => {
                                const next = { ...prev };
                                delete next.offline_downloads;
                                return next;
                              });
                            }}
                          >
                            ← К загрузкам
                          </button>
                        </div>
                      )}
                      {isMusic && inlineTabFeed.music && (
                        <div
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            flexWrap: 'wrap',
                            gap: 8,
                            padding: '5px 12px',
                            background: 'rgba(var(--accent-rgb), 0.1)',
                            borderBottom: '1px solid rgba(var(--accent-rgb), 0.25)',
                            fontSize: 11.5,
                          }}
                        >
                          <ArgusIcon name="music" size={12} />
                          <span style={{ color: 'var(--text-muted)' }}>
                            Поиск музыки:{' '}
                            <strong style={{ color: 'var(--text)' }}>
                              «{inlineTabFeed.music.query}»
                            </strong>{' '}
                            ({inlineTabFeed.music.rows.length})
                          </span>
                          <button
                            type="button"
                            className="argus-btn xs"
                            style={{ marginLeft: 'auto' }}
                            onClick={() => {
                              setInlineTabFeed((prev) => {
                                const next = { ...prev };
                                delete next.music;
                                return next;
                              });
                            }}
                          >
                            ← К фонотеке
                          </button>
                        </div>
                      )}
                      {!isSearchTab && searchQuery.trim() && (
                        <div
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            flexWrap: 'wrap',
                            gap: 8,
                            padding: '5px 10px',
                            background: 'rgba(var(--accent-rgb), 0.1)',
                            borderBottom: '1px solid rgba(var(--accent-rgb), 0.25)',
                            fontSize: 11.5,
                          }}
                        >
                          <ArgusIcon name="filter" size={12} />
                          <span style={{ color: 'var(--text-muted)' }}>
                            Фильтр таблицы:{' '}
                            <strong style={{ color: 'var(--text)' }}>«{searchQuery.trim()}»</strong>
                          </span>
                          <button
                            type="button"
                            className="argus-btn xs"
                            onClick={() => setSearchQuery('')}
                            style={{ marginLeft: 'auto' }}
                          >
                            <ArgusIcon name="x" size={11} /> Сбросить
                          </button>
                        </div>
                      )}
                      <UnifiedTableV2
                        rows={visibleRows}
                        config={activeTableConfig}
                        design={design}
                        layout={layout}
                        selectedId={selectedRow?.id || null}
                        checkedIds={checkedIds}
                        skeletonMode={skeletonMode || (isSearchTab && searchBusy) || (isMusic && waveBusy)}
                        editMode={editMode}
                        isTrashTab={activeTab === 'trash'}
                        manualSortActive={activeTab === 'releases' && !isRelFeedActive && releaseSort === 'manual' && Boolean(activeReleasePlaylist)}
                        playlistMemberHashes={playlistMemberHashes}
                        onOpenPlaylistPicker={handleOpenPlaylistPicker}
                        onOpenTvPicker={handleOpenTvPicker}
                        onReorderRows={activeTab === 'releases' && !isRelFeedActive && activeReleasePlaylist ? handleReorderPlaylistRows : undefined}
                        onExitManualSort={handleExitManualSort}
                        onSelect={handleSelectRow}
                        onInspectRow={(row) => {
                          handleSelectRow(row);
                          if (inspectorOverlayRef.current) setOverlayInspOpen(true);
                          else if (!layout.zones.inspector.visible) {
                            updateLayout({
                              ...layout,
                              zones: { ...layout.zones, inspector: { ...layout.zones.inspector, visible: true } },
                            });
                          }
                        }}
                        onToggleCheck={handleToggleCheck}
                        onToggleCheckAll={handleToggleCheckAll}
                        onRowAction={handleRowAction}
                        onPlayFile={(r, idx, startOverride) => handlePlayRow(r, idx, false, startOverride)}
                        onLoadFiles={handleLoadRowFiles}
                        loadingFilesId={loadingFilesId}
                        loadingFilesStatus={loadingFilesStatus}
                        getSavedEpisodeIdx={(r) => {
                          const h = (r.infohash || '').toLowerCase();
                          return h ? dbStatesRef.current[h]?.episode_idx ?? null : null;
                        }}
                        getSavedRowState={(r) => {
                          const h = (r.infohash || '').trim().toLowerCase();
                          return h ? dbStatesRef.current[h] ?? null : null;
                        }}
                        getRowPlayState={getRowPlayState}
                        onUpdateConfig={handleUpdateTableConfig}
                        onOpenTableConfig={handleOpenTableModal}
                        lanBaseUrl={
                          lanInfo.lanIp && lanInfo.lanIp !== '127.0.0.1' && lanInfo.lanIp !== 'localhost'
                            ? `http://${lanInfo.lanIp}:${lanInfo.port}`
                            : ''
                        }
                        emptyActionLabel={
                          searchQuery.trim() || releaseFilter !== 'all'
                            ? 'Сбросить фильтры'
                            : undefined
                        }
                        onEmptyAction={() => {
                          setSearchQuery('');
                          setReleaseFilter('all');
                        }}
                      />
                    </div>
                  </>
                )}

                {bottomSlotNode}
              </div>

              {swapped ? leftNode : rightNode}

              {!showLeftPanel &&
                layout.nav_position !== 'top' &&
                layout.active_device_profile !== 'android' && (
                  <EdgeRestoreHandle
                    edge={swapped ? 'right' : 'left'}
                    panelLabel="левую панель"
                    onOpen={() => {
                      logUiAction('Интерфейс', 'ok', 'Левая панель открыта (язычок)', 'edge_restore_handle');
                      updateLayout({
                        ...layout,
                        zones: {
                          ...layout.zones,
                          left_nav: { ...layout.zones.left_nav, visible: true },
                        },
                      });
                    }}
                  />
                )}
              {!rightVisible && !(isSearchTabScreen && !showSearchInspector) && (
                <EdgeRestoreHandle
                  edge={swapped ? 'left' : 'right'}
                  onOpen={() => {
                    logUiAction('Интерфейс', 'ok', 'Правая панель открыта (язычок)', 'edge_restore_handle');
                    if (inspectorOverlay) {
                      setOverlayInspOpen(true);
                    } else {
                      updateLayout({
                        ...layout,
                        zones: {
                          ...layout.zones,
                          inspector: { ...layout.zones.inspector, visible: true },
                        },
                      });
                    }
                  }}
                />
              )}
            </div>
            </>
          );
        })()}
      </div>

      {addTorrentOpen && (
        <Suspense fallback={null}>
          <AddTorrentModal
            initialLink={/^magnet:\?|^[0-9a-f]{32,40}$/i.test(activeSearchQuery.trim()) ? activeSearchQuery.trim() : ''}
            defaultPlaylistName={releasePlaylist !== 'Все' ? releasePlaylist : SYSTEM_FAVORITES_NAME}
            isTauri={isTauri}
            targetEngine={activeTab === 'offline_downloads' ? 'rqbit' : 'matrix'}
            playlists={playlistsState.playlists}
          onSubmit={async (payload) => {
            if (activeTab === 'offline_downloads' && isTauri) {
              await tauriBridge.rqbitAddTorrent(payload.link);
              await refreshRqbit();
              clearSearchAfterTorrentAdd();
              pushToast('Добавлено в офлайн-загрузчик rqbit');
              return;
            }
            const created = await tauriBridge.addMatrixTorrent(payload);
            setMediaRows((prev) => [created, ...prev.filter((r) => r.id !== created.id)]);
            setSelectedId(created.id);
            await assignRowToPlaylistByName(created.infohash, payload.category);
            clearSearchAfterTorrentAdd();
            pushToast(`Добавлено: ${created.title}`);
          }}
          onPickTorrentFile={
            isTauri
              ? async (cat) => {
                  const target = activeTab === 'offline_downloads' ? 'rqbit' : 'matrix';
                  const res = await tauriBridge.pickAndAddTorrentFile(target, cat);
                  if (!res) return;
                  if (target === 'rqbit') {
                    await refreshRqbit();
                    clearSearchAfterTorrentAdd();
                    pushToast('.torrent добавлен в rqbit');
                    return;
                  }
                  const created = res as MediaRow;
                  setMediaRows((prev) => [created, ...prev.filter((r) => r.id !== created.id)]);
                  setSelectedId(created.id);
                  await assignRowToPlaylistByName(created.infohash, cat);
                  clearSearchAfterTorrentAdd();
                  pushToast(`Загружен .torrent: ${created.title}`);
                }
              : undefined
          }
          onClose={() => setAddTorrentOpen(false)}
        />
        </Suspense>
      )}

      {playlistPicker && (() => {
        const pickerIsMusic = isMusicRow(playlistPicker.row);
        const pickerIsLocal = activeTab === 'offline_downloads' && !pickerIsMusic;
        const dlAsRecords = dlPlaylistsState.playlists.map((p, idx) => ({
          id: p.id,
          name: p.name,
          is_system: Boolean(p.is_system || p.id === SYSTEM_FAVORITES_ID),
          revision: 1,
          updated_at: p.createdAt,
          position: idx,
          sort_mode: 'manual',
          count: p.itemKeys.length,
        }));
        const dlLinksMap: Record<string, string[]> = {};
        for (const p of dlPlaylistsState.playlists) {
          dlLinksMap[p.id] = p.itemKeys;
        }
        const musicAsRecords = playlistsState.music_playlists.map((mp, idx) => ({
          id: mp.id,
          name: mp.name,
          is_system: mp.id === SYSTEM_MUSIC_FAVORITES_ID,
          revision: 1,
          updated_at: mp.updated_at,
          position: idx,
          sort_mode: 'manual',
          count: (musicPlaylistLinks[mp.id] || []).length || mp.track_count,
        }));
        const currentPlId = pickerIsLocal
          ? dlPlaylistId !== 'all'
            ? dlPlaylistId
            : undefined
          : pickerIsMusic
            ? activeTab === 'music_playlists'
              ? selectedMusicPlaylistId
              : undefined
            : activeTab === 'releases'
              ? activeReleasePlaylist?.id
              : undefined;
        const currentPlName = pickerIsLocal
          ? dlPlaylistsState.playlists.find((p) => p.id === currentPlId)?.name
          : pickerIsMusic
            ? playlistsState.music_playlists.find((p) => p.id === currentPlId)?.name
            : activeReleasePlaylist?.name;
        return (
          <PlaylistPickerPopover
            row={playlistPicker.row}
            anchor={playlistPicker.anchor}
            mode={pickerIsLocal ? 'local' : pickerIsMusic ? 'music' : 'media'}
            playlists={pickerIsLocal ? dlAsRecords : pickerIsMusic ? musicAsRecords : playlistsState.playlists}
            playlistLinks={pickerIsLocal ? dlLinksMap : pickerIsMusic ? musicPlaylistLinks : playlistsState.links}
            lampaPlaylistId={lampaTvPrefs.lampa_playlist_id}
            isInMatrix={matrixHashSet.has((playlistPicker.row.infohash || '').trim().toLowerCase())}
            currentPlaylistId={currentPlId}
            currentPlaylistName={currentPlName}
            onToggle={handlePlaylistPickerToggle}
            onMoveToPlaylist={handleMoveBetweenPlaylists}
            onCreateAndAdd={handlePlaylistPickerCreateAndAdd}
            onToggleLampaPlaylist={handleToggleLampaPlaylist}
            onDeleteMusicPlaylist={pickerIsMusic ? handleDeleteMusicPlaylist : undefined}
            onClose={() => setPlaylistPicker(null)}
          />
        );
      })()}

      {tvPicker && (() => {
        const tvHash = (tvPicker.row.infohash || '').trim().toLowerCase();
        const liveTvRow =
          mediaRows.find((r) => r.id === tvPicker.row.id || (tvHash && r.infohash?.toLowerCase() === tvHash)) ??
          searchRows.find((r) => r.id === tvPicker.row.id || (tvHash && r.infohash?.toLowerCase() === tvHash)) ??
          historyRows.find((r) => r.id === tvPicker.row.id || (tvHash && r.infohash?.toLowerCase() === tvHash)) ??
          tvPicker.row;
        const tvSaved = tvHash ? dbStatesRef.current[tvHash] : undefined;
        return (
          <TvQuickPopover
            row={liveTvRow}
            anchor={tvPicker.anchor}
            savedEpisodeIdx={tvSaved?.episode_idx ?? null}
            savedPositionSecs={tvSaved?.position_secs ?? null}
            onLoadFiles={handleLoadRowFiles}
            onCastToTv={handleCastToTv}
            onOpenTvSettings={() => openSettingsAt('downloads')}
            onToast={pushToast}
            onClose={() => setTvPicker(null)}
          />
        );
      })()}

      {tracePopOpen && (
        <ActivityTracePopover
          events={events}
          sessionShotCount={sessionShotCount}
          onCopySessionScreenshot={handleCopySessionScreenshot}
          onClose={() => setTracePopOpen(false)}
          onOpenDiagnostics={(traceId) => {
            setTracePopOpen(false);
            setHighlightTraceId(traceId);
            setActiveTab('settings');
            setSettingsSubTab('diagnostics');
          }}
        />
      )}

      {builtinHlsRequest && (
        <BuiltinHlsPlayerModal
          request={builtinHlsRequest}
          onClose={() => setBuiltinHlsRequest(null)}
          onToast={pushToast}
        />
      )}

      {fallbackAskState && (
        <PlayerFallbackAskModal
          title={fallbackAskState.request.title}
          errorText={fallbackAskState.errorText}
          onUseBuiltinHls={() => {
            const req = fallbackAskState.request;
            setFallbackAskState(null);
            setBuiltinHlsRequest(req);
          }}
          onPickExternal={() => {
            setFallbackAskState(null);
            openSettingsAt('matrix');
          }}
          onClose={() => setFallbackAskState(null)}
        />
      )}

      <div className="toast-wrap">
        {undoAction && (
          <div className="toast level-info" style={{ flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}>
            <span>{undoAction.label}</span>
            <button type="button" className="argus-btn xs primary" onClick={undoAction.restore}>
              Отменить
            </button>
          </div>
        )}
        {toasts.map((t) => (
          <div key={t.id} className={`toast level-${t.level}`}>
            <div className="toast-head">
              <span className="toast-title">
                <span
                  className={`dot ${
                    t.level === 'ok'
                      ? 'emerald'
                      : t.level === 'warn'
                        ? 'amber'
                        : t.level === 'error'
                          ? 'rose'
                          : 'accent'
                  }`}
                />
                {t.title}
              </span>
              <button
                type="button"
                className="toast-close"
                onClick={() => dismissToast(t.id)}
                title="Закрыть уведомление"
                aria-label="Закрыть уведомление"
              >
                ×
              </button>
            </div>
            <div className="toast-msg">{t.msg}</div>
            {(t.switchAction || t.openVpn || t.openNotifications) && (
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 10, alignItems: 'center' }}>
                {t.switchAction && (
                  <button
                    type="button"
                    className="toast-link"
                    onClick={() => {
                      dismissToast(t.id);
                      t.switchAction!.onClick();
                    }}
                  >
                    {t.switchAction.label}
                  </button>
                )}
                {t.openVpn && (
                  <button
                    type="button"
                    className="toast-link"
                    onClick={() => {
                      dismissToast(t.id);
                      setActiveTab('settings');
                      setSettingsSubTab('vpn');
                    }}
                  >
                    Открыть VPN ↗
                  </button>
                )}
                {t.openVpn && t.snoozeKey && (
                  <button
                    type="button"
                    className="toast-link"
                    style={{ opacity: 0.8 }}
                    onClick={() => {
                      try {
                        window.localStorage.setItem(t.snoozeKey!, String(Date.now() + 60 * 60 * 1000));
                      } catch {
                        // ignore storage errors
                      }
                      dismissToast(t.id);
                    }}
                  >
                    Скрыть на 1 ч
                  </button>
                )}
                {t.openNotifications && (
                  <button
                    type="button"
                    className="toast-link"
                    onClick={() => {
                      dismissToast(t.id);
                      setActiveTab('settings');
                      setSettingsSubTab('notifications');
                    }}
                  >
                    Открыть «Уведомления» ↗
                  </button>
                )}
              </div>
            )}
          </div>
        ))}
      </div>
      {pendingDelete && (
        <ConfirmDeleteModal
          request={pendingDelete}
          onConfirm={executePendingDelete}
          onCancel={() => {
            logUiAction('Таблица', 'ok', 'Удаление отменено', `${pendingDelete.row.title} (${pendingDelete.actionId})`);
            setPendingDelete(null);
          }}
        />
      )}
    </div>
  );
}
