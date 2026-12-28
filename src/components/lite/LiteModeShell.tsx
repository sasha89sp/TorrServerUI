import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Film, Music, Video, Download, Settings, Menu, X, Play, SlidersHorizontal } from 'lucide-react';
import type { ActivityEvent, DesignConfig, LayoutConfig, LiveTelemetry, MediaRow } from '../../types/argus';
import type { RowDisplaySettings, TableV2Config } from '../../types/tableV2';
import type { DlnaRemoteSession } from '../../api/parityBridge';
import type { HumTrack } from '../../types/hum';
import type { LibreGetSearchResult } from '../../types/libreget';
import type { HumPlayerController } from '../../hooks/useHumPlayer';
import type { LibreGetAudioController } from '../../hooks/useLibreGetAudioPlayer';
import { DEFAULT_DESIGN, DEFAULT_LAYOUT } from '../../data/argusCatalog';
import { defaultTableV2ForTab } from '../../data/tablePresets';
import { libregetBridge } from '../../api/libregetBridge';
import { humBridge } from '../../api/humBridge';
import { logUiAction } from '../../utils/activityLogger';
import { hasActiveRunningTask } from '../../utils/activityFormat';
import {
  DEFAULT_EXPANDED_HEADER_SCALE_PCT,
  DEFAULT_EXPANDED_POSTER_PX,
} from '../../utils/mediaText';
import { addSearchHistory } from '../../utils/searchHistoryStore';
import { readTabState, writeTabState } from '../../utils/tabStateStore';
import {
  LIBREGET_FAVORITES_EVENT,
  loadLibreGetFavorites,
  toggleLibreGetFavorite,
} from '../../utils/libregetFavoritesStore';
import { buildHumMiniAudio, buildLibreGetMiniAudio } from '../../utils/audioMiniProps';
import { AsrxIconCanvas } from '../AsrxIconCanvas';
import { UnifiedTableV2 } from '../table/UnifiedTableV2';
import { DlnaRemoteBar } from '../workspace/DlnaRemoteBar';
import { HumLyricsPanel } from '../workspace/HumLyricsPanel';
import { SidebarMiniPlayer } from '../workspace/SidebarMiniPlayer';
import { deriveLiteVpnState, LiteAlertBar } from './LiteAlertBar';
import { LiteCastModal } from './LiteCastModal';
import { LiteConfirmModal } from './LiteConfirmModal';
import { LiteHelpModal } from './LiteHelpModal';
import { LiteMusicView } from './LiteMusicView';
import { LiteClipsView } from './LiteClipsView';
import { LiteSettingsPanel } from './LiteSettingsPanel';
import { clipToQueueItem, LiteTopBar } from './LiteTopBar';
import { useLiteMediaFeeds } from './useLiteMediaFeeds';
import { clipTaskToMediaRow, filterLiteVideoRows, getClipFilePath } from './liteDownloadsHelper';
import {
  readLiteLockColumns,
  readLiteProtectExit,
  readLiteScale,
  readLiteUiSnapshot,
  saveLiteLockColumns,
  saveLiteProtectExit,
  saveLiteScale,
  writeLiteUiSnapshot,
  type LiteScaleId,
  type LiteSortState,
} from './litePrefsStore';
import {
  createDefaultLiteColumns,
  loadLiteColumnsState,
  reorderLiteColumn,
  saveLiteColumnsState,
  setLiteColumnWidth,
  toggleLiteColumnVisibility,
  type LiteColumnsState,
  type LiteTableId,
} from './liteColumnConfig';
import {
  getLiteHistoryScope,
  LITE_CLIP_PRESETS,
  LITE_MUSIC_PRESETS,
  type LiteDownloadChip,
  type LiteMovieChip,
  type LiteSection,
  type LiteTorrentSearchChip,
  type LiteTopPreset,
} from './litePresets';

const DEFAULT_LITE_ROW_DISPLAY: RowDisplaySettings = {
  rowViewMode: 'expanded_poster',
  expandedPosterPx: DEFAULT_EXPANDED_POSTER_PX,
  expandedHeaderScalePct: DEFAULT_EXPANDED_HEADER_SCALE_PCT,
  expandedShowDesc: true,
};

interface LiteModeShellProps {
  isTauri: boolean;
  telemetry: LiveTelemetry;
  runningSidecars: string[];
  mediaRows: MediaRow[];
  favoritesPool: MediaRow[];
  searchRows: MediaRow[];
  searchBusy: boolean;
  downloadRows: MediaRow[];
  events: ActivityEvent[];
  dlnaSession: DlnaRemoteSession | null;
  humPlayer: HumPlayerController;
  libreAudioPlayer: LibreGetAudioController;
  getRowPlayState: (row: MediaRow) => 'playing' | 'paused' | 'idle';
  onPlayRow: (row: MediaRow, fileIndex?: number) => void;
  onRowAction: (actionId: string, row: MediaRow) => void;
  onCastToTv: (row: MediaRow, preferredControlUrl?: string) => void;
  onCastUrlToTv: (url: string, title: string, posterUrl?: string) => Promise<void>;
  onCloseDlna: () => void;
  onRunSearch: (query: string) => void;
  onFetchTop24: () => void;
  onToggleAwg: () => void;
  onRestartMatrix: () => void;
  onOpenFullSettings: () => void;
  onToast: (msg: string) => void;
  onMetaContextChange?: (ctx: { section: LiteSection; isSearch: boolean }) => void;
  onVisibleRowsChange?: (rows: MediaRow[]) => void;
  design?: DesignConfig;
  layout?: LayoutConfig;
  lanBaseUrl?: string;
  playlistMemberHashes?: Set<string>;
  moviesTableConfig?: TableV2Config;
  downloadsTableConfig?: TableV2Config;
  onUpdateTableConfig?: (scopeKey: 'lite::movies' | 'lite::downloads', next: TableV2Config) => void;
  onOpenTableConfig?: (scopeKey: 'lite::movies' | 'lite::downloads', initialTab?: 'columns' | 'view' | 'summary') => void;
  hasRunningTask?: boolean;
  isLightTheme?: boolean;
  onToggleTheme?: () => void;
  bottomBar: React.ReactNode;
}

const NAV_ITEMS: { id: LiteSection; label: string; icon: React.ReactNode }[] = [
  { id: 'movies', label: 'Фильмы', icon: <Film size={20} /> },
  { id: 'music', label: 'Музыка', icon: <Music size={20} /> },
  { id: 'clips', label: 'Видеоклипы', icon: <Video size={20} /> },
  { id: 'downloads', label: 'Загрузки', icon: <Download size={20} /> },
  { id: 'settings', label: 'Настройки', icon: <Settings size={20} /> },
];

export const LiteModeShell: React.FC<LiteModeShellProps> = ({
  isTauri,
  telemetry,
  runningSidecars,
  mediaRows,
  favoritesPool,
  searchRows,
  searchBusy,
  downloadRows,
  events,
  dlnaSession,
  humPlayer,
  libreAudioPlayer,
  getRowPlayState,
  onPlayRow,
  onRowAction,
  onCastToTv,
  onCastUrlToTv,
  onCloseDlna,
  onRunSearch,
  onFetchTop24,
  onToggleAwg,
  onRestartMatrix,
  onOpenFullSettings,
  onToast,
  onMetaContextChange,
  onVisibleRowsChange,
  design = DEFAULT_DESIGN,
  layout = DEFAULT_LAYOUT,
  lanBaseUrl = '',
  playlistMemberHashes,
  moviesTableConfig,
  downloadsTableConfig,
  onUpdateTableConfig,
  onOpenTableConfig,
  hasRunningTask,
  isLightTheme = false,
  onToggleTheme,
  bottomBar,
}) => {
  const initialSnap = useMemo(() => readLiteUiSnapshot(), []);
  const settingsScrollRef = useRef<HTMLDivElement | null>(null);
  const scrollTopsRef = useRef<Partial<Record<LiteSection, number>>>({ ...initialSnap.scrollTops });

  const [section, setSection] = useState<LiteSection>(initialSnap.section);
  const [scale, setScale] = useState<LiteScaleId>(() => readLiteScale());
  const [lockColumns, setLockColumns] = useState<boolean>(() => readLiteLockColumns());
  const [protectExitLite, setProtectExitLite] = useState<boolean>(() => readLiteProtectExit());
  const [favoriteClips, setFavoriteClips] = useState<LibreGetSearchResult[]>(() => loadLibreGetFavorites());
  const [lyricsTrack, setLyricsTrack] = useState<HumTrack | null>(null);
  const [columnsState, setColumnsState] = useState<LiteColumnsState>(() => loadLiteColumnsState());
  const [movieChip, setMovieChip] = useState<LiteMovieChip>(initialSnap.movieChip);
  const [downloadChip, setDownloadChip] = useState<LiteDownloadChip>(initialSnap.downloadChip);
  const [torrentChip, setTorrentChip] = useState<LiteTorrentSearchChip>(initialSnap.torrentChip);
  const [queries, setQueries] = useState(initialSnap.queries);
  const [submittedSearch, setSubmittedSearch] = useState(initialSnap.submittedSearch);
  const [sorts, setSorts] = useState<Partial<Record<Exclude<LiteSection, 'settings'>, LiteSortState>>>(initialSnap.sorts);
  const [dismissedAlert, setDismissedAlert] = useState<string | null>(null);
  const [castRow, setCastRow] = useState<MediaRow | null>(null);
  const [castModalOpen, setCastModalOpen] = useState(false);
  const [helpOpen, setHelpOpen] = useState(false);
  const [pendingDeleteRow, setPendingDeleteRow] = useState<MediaRow | null>(null);
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);
  const [logoHovered, setLogoHovered] = useState(false);
  const [logoReplay, setLogoReplay] = useState(0);
  const [logoBurstActive, setLogoBurstActive] = useState(false);
  const [selectedRowId, setSelectedRowId] = useState<string | null>(null);
  const [checkedIds, setCheckedIds] = useState<Set<string>>(() => new Set());

  const [fallbackMoviesCfg, setFallbackMoviesCfg] = useState<TableV2Config>(() => defaultTableV2ForTab('lite::movies'));
  const [fallbackDownloadsCfg, setFallbackDownloadsCfg] = useState<TableV2Config>(() => defaultTableV2ForTab('lite::downloads'));
  const resolvedMoviesCfg = moviesTableConfig ?? fallbackMoviesCfg;
  const resolvedDownloadsCfg = downloadsTableConfig ?? fallbackDownloadsCfg;

  const [musicRowDisplay, setMusicRowDisplay] = useState<RowDisplaySettings>(() =>
    readTabState<RowDisplaySettings>('lite::music', DEFAULT_LITE_ROW_DISPLAY)
  );
  const [clipsRowDisplay, setClipsRowDisplay] = useState<RowDisplaySettings>(() =>
    readTabState<RowDisplaySettings>('lite::clips', DEFAULT_LITE_ROW_DISPLAY)
  );

  const handleChangeMusicRowDisplay = useCallback((next: RowDisplaySettings) => {
    setMusicRowDisplay(next);
    writeTabState('lite::music', next);
  }, []);

  const handleChangeClipsRowDisplay = useCallback((next: RowDisplaySettings) => {
    setClipsRowDisplay(next);
    writeTabState('lite::clips', next);
  }, []);

  const handleUpdateLiteTableCfg = useCallback(
    (scopeKey: 'lite::movies' | 'lite::downloads', next: TableV2Config) => {
      if (onUpdateTableConfig) {
        onUpdateTableConfig(scopeKey, next);
      } else if (scopeKey === 'lite::downloads') {
        setFallbackDownloadsCfg(next);
      } else {
        setFallbackMoviesCfg(next);
      }
    },
    [onUpdateTableConfig]
  );

  useEffect(() => {
    if (logoReplay <= 0) return;
    setLogoBurstActive(true);
    const id = window.setTimeout(() => setLogoBurstActive(false), 1800);
    return () => window.clearTimeout(id);
  }, [logoReplay]);

  const ic = design.icon_system;
  const activeTask = hasRunningTask ?? hasActiveRunningTask(events);
  const logoMode =
    ic.header.idle_mode === 'scatter_hover'
      ? 'scatter_hover'
      : logoBurstActive
        ? ic.header.hover_click_mode
        : activeTask && ic.header.active_task_live && logoHovered
          ? 'live'
          : 'off';

  const feeds = useLiteMediaFeeds({ section, onCastUrlToTv, onToast });
  const vpnState = deriveLiteVpnState(telemetry, runningSidecars);
  const currentQuery = section === 'settings' ? '' : queries[section];
  const isMovieSearchActive = section === 'movies' && (submittedSearch.movies.length > 0 || movieChip === 'top24');
  const isDownloadSearchActive = section === 'downloads' && submittedSearch.downloads.length > 0;
  const musicPreset = feeds.musicPreset === 'fav' ? 'fav' : feeds.musicPreset;
  const clipPreset = feeds.clipPreset === 'fav' ? 'fav' : feeds.clipPreset;

  useEffect(() => {
    onMetaContextChange?.({
      section,
      isSearch: section === 'movies' ? isMovieSearchActive : section === 'downloads' ? isDownloadSearchActive : false,
    });
  }, [onMetaContextChange, section, isMovieSearchActive, isDownloadSearchActive]);

  const persistSnapshot = useCallback((overrides?: Partial<typeof initialSnap>) => {
    writeLiteUiSnapshot({
      section,
      movieChip,
      downloadChip,
      torrentChip,
      musicPreset: feeds.musicPreset,
      clipPreset: feeds.clipPreset,
      queries,
      submittedSearch,
      sorts,
      scrollTops: scrollTopsRef.current,
      ...overrides,
    });
  }, [section, movieChip, downloadChip, torrentChip, feeds.musicPreset, feeds.clipPreset, queries, submittedSearch, sorts]);

  useEffect(() => {
    persistSnapshot();
  }, [persistSnapshot]);

  useEffect(() => {
    if (section === 'settings' && settingsScrollRef.current && (scrollTopsRef.current.settings ?? 0) > 0) {
      settingsScrollRef.current.scrollTop = scrollTopsRef.current.settings ?? 0;
    }
  }, [section]);

  useEffect(() => {
    const syncFavClips = () => setFavoriteClips(loadLibreGetFavorites());
    window.addEventListener(LIBREGET_FAVORITES_EVENT, syncFavClips);
    return () => window.removeEventListener(LIBREGET_FAVORITES_EVENT, syncFavClips);
  }, []);

  const recordScroll = (sec: LiteSection, top: number) => {
    scrollTopsRef.current[sec] = Math.round(top);
    persistSnapshot({ scrollTops: scrollTopsRef.current });
  };

  const updateColumns = (tableId: LiteTableId, fn: (cols: LiteColumnsState[LiteTableId]) => LiteColumnsState[LiteTableId]) => {
    setColumnsState((prev) => {
      const next = { ...prev, [tableId]: fn(prev[tableId]) };
      saveLiteColumnsState(next);
      return next;
    });
  };

  const resetSectionSearch = (sec: Exclude<LiteSection, 'settings'>) => {
    setQueries((prev) => ({ ...prev, [sec]: '' }));
    if (sec === 'movies') {
      setSubmittedSearch((prev) => ({ ...prev, movies: '' }));
      setMovieChip('all');
    } else if (sec === 'downloads') {
      setSubmittedSearch((prev) => ({ ...prev, downloads: '' }));
      setDownloadChip('all');
      setTorrentChip('all');
    } else if (sec === 'music') {
      const def = LITE_MUSIC_PRESETS.find((p) => p.isHome) || LITE_MUSIC_PRESETS[0];
      void feeds.loadMusicPreset(def);
    } else if (sec === 'clips') {
      void feeds.loadClipsPreset(LITE_CLIP_PRESETS[0]);
    }
    logUiAction('Лайт-режим', 'ok', 'Сброшен поиск', sec);
  };

  const executeSearch = (sec: Exclude<LiteSection, 'settings'>, raw: string) => {
    const trimmed = raw.trim();
    if (!trimmed) { resetSectionSearch(sec); return; }
    setQueries((p) => ({ ...p, [sec]: trimmed }));
    addSearchHistory(getLiteHistoryScope(sec), trimmed);
    if (sec === 'music') { void feeds.loadMusicPreset({ id: 'search', label: `Поиск: ${trimmed}`, query: trimmed }, trimmed); return; }
    if (sec === 'clips') { void feeds.loadClipsPreset({ id: 'search', label: `Поиск: ${trimmed}`, query: trimmed }, trimmed); return; }
    if (sec === 'movies') {
      setSubmittedSearch((prev) => ({ ...prev, movies: trimmed }));
      setMovieChip('all');
      logUiAction('Лайт-режим', 'ok', 'Поиск фильмов', trimmed);
      onRunSearch(trimmed);
      return;
    }
    setSubmittedSearch((prev) => ({ ...prev, downloads: trimmed }));
    setTorrentChip('all');
    logUiAction('Лайт-режим', 'ok', 'Свободный поиск торрентов в Загрузках', trimmed);
    onRunSearch(trimmed);
  };

  const handleSelectSection = (next: LiteSection) => {
    if (next === section && next !== 'settings') resetSectionSearch(next);
    else { setSection(next); feeds.ensureSectionLoaded(next); }
    setMobileMenuOpen(false);
    setCheckedIds(new Set());
    logUiAction('Лайт-режим', 'ok', 'Переход в раздел', next);
  };

  const handleSelectMusicPreset = (p: LiteTopPreset) => {
    setQueries((prev) => ({ ...prev, music: '' }));
    if (p.id === 'fav') { void feeds.loadMusicPreset(p, ''); return; }
    void feeds.loadMusicPreset(p);
  };

  const handleSelectClipPreset = (p: LiteTopPreset) => {
    setQueries((prev) => ({ ...prev, clips: '' }));
    if (p.id === 'fav') { void feeds.loadClipsPreset(p, ''); return; }
    void feeds.loadClipsPreset(p);
  };

  const combinedDownloads = useMemo(
    () => [...downloadRows, ...feeds.clipTasks.map(clipTaskToMediaRow)],
    [downloadRows, feeds.clipTasks]
  );

  const favoriteCounts = useMemo(
    () => ({
      movies: favoritesPool.length,
      music: feeds.likedMusicTracks.length,
      clips: favoriteClips.length,
    }),
    [favoritesPool.length, feeds.likedMusicTracks.length, favoriteClips.length]
  );

  const visibleVideoRows = useMemo(
    () => filterLiteVideoRows({
      section, isMovieSearchActive, isDownloadSearchActive, mediaRows, searchRows, combinedDownloads,
      movieChip, downloadChip, torrentChip, favoritesPool,
    }),
    [section, isMovieSearchActive, isDownloadSearchActive, mediaRows, searchRows, combinedDownloads, movieChip, downloadChip, torrentChip, favoritesPool]
  );

  const continueRow = useMemo(() => {
    if (section !== 'movies') return null;
    return visibleVideoRows.find((r) => !r.watched && r.resume && r.resume.trim() && r.resume.trim() !== '—') || null;
  }, [section, visibleVideoRows]);

  const humTrack = humPlayer.currentTrack;
  const clipTrack = libreAudioPlayer.currentTrack;
  const useClipMini = Boolean(clipTrack && (libreAudioPlayer.isPlaying || !humTrack || (!humPlayer.isPlaying && clipTrack)));
  const sharedMiniAudio = useClipMini
    ? buildLibreGetMiniAudio(libreAudioPlayer, () => handleSelectSection('clips'), 'Клип', true)
    : buildHumMiniAudio(humPlayer, () => handleSelectSection('music'), onToast, {
        sourceLabel: 'Музыка',
        exclusive: true,
        lyricsOpen: Boolean(lyricsTrack),
        onToggleLyrics: humTrack ? () => setLyricsTrack((prev) => (prev ? null : humTrack)) : undefined,
      });

  const handlePlayAnyRow = (row: MediaRow, fileIndex = 1) => {
    const clipPath = row.source === 'LibreGet' ? getClipFilePath(row) : '';
    if (clipPath) { void libregetBridge.playFile(clipPath).catch((err) => onToast(String(err))); return; }
    logUiAction('Лайт-режим', 'ok', `Запуск #${fileIndex}`, row.title);
    onPlayRow(row, fileIndex);
  };

  const handleCastAnyRow = (row: MediaRow) => {
    const clipPath = row.source === 'LibreGet' ? getClipFilePath(row) : '';
    if (clipPath) {
      void libregetBridge.getLanUrl(clipPath)
        .then((url) => onCastUrlToTv(url, row.title, row.poster_url))
        .catch((err) => onToast(String(err)));
      return;
    }
    setCastRow(row);
    setCastModalOpen(true);
    logUiAction('Лайт-режим', 'ok', 'Открыт выбор телевизора', row.title);
  };

  const executeDeleteDownload = (row: MediaRow) => {
    if (row.source === 'LibreGet') {
      const taskId = row.id.replace(/^lg-/, '');
      void libregetBridge.removeTask(taskId).then(() => feeds.ensureSectionLoaded('downloads')).catch((e) => onToast(String(e)));
      return;
    }
    onRowAction('act_delete_disk', row);
  };

  const handleRevealDownload = (row: MediaRow) => {
    if (row.source === 'LibreGet') {
      void libregetBridge.openFolder(row.output_folder || getClipFilePath(row)).catch((e) => onToast(String(e)));
      return;
    }
    onRowAction('act_reveal', row);
  };

  const handleLiteTableRowAction = (actionId: string, row: MediaRow) => {
    if (actionId === 'act_play') {
      handlePlayAnyRow(row, 1);
      return;
    }
    if (actionId === 'act_tv') {
      handleCastAnyRow(row);
      return;
    }
    if (actionId === 'act_reveal') {
      handleRevealDownload(row);
      return;
    }
    if (actionId === 'act_delete_disk') {
      setPendingDeleteRow(row);
      return;
    }
    if (actionId === 'act_trailer') {
      logUiAction('Лайт-режим', 'ok', 'Открыт трейлер', row.title);
    } else if (actionId === 'act_favorite') {
      logUiAction('Лайт-режим', 'ok', row.in_lib ? 'Убрано из избранного' : 'Добавлено в избранное', row.title);
    } else if (actionId === 'act_download') {
      logUiAction('Лайт-режим', 'ok', 'Нажато Скачать', row.title);
    }
    onRowAction(actionId, row);
  };

  const handlePlayClipAsAudio = (clip: LibreGetSearchResult, allClips: LibreGetSearchResult[]) => {
    if (libreAudioPlayer.currentTrack?.url === clip.url) { void libreAudioPlayer.togglePlay(); return; }
    if (humPlayer.isPlaying) humPlayer.stop();
    logUiAction('Лайт-режим', 'ok', 'Клип запущен как аудио', clip.title);
    void libreAudioPlayer.playItem(clipToQueueItem(clip), allClips.map(clipToQueueItem));
  };

  const activeSearchLabel =
    section === 'movies' && submittedSearch.movies.length > 0
      ? submittedSearch.movies
      : section === 'downloads' && isDownloadSearchActive ? submittedSearch.downloads : '';
  const activeSearchBusy =
    section === 'music'
      ? feeds.musicBusy
      : section === 'clips'
        ? feeds.clipsBusy
        : searchBusy && (isMovieSearchActive || isDownloadSearchActive);

  const activeVideoScopeKey = section === 'downloads' ? 'lite::downloads' : 'lite::movies';
  const activeVideoCfg = section === 'downloads' ? resolvedDownloadsCfg : resolvedMoviesCfg;
  const activeVideoViewMode = activeVideoCfg.rowViewMode ?? 'expanded_poster';

  return (
    <div className={`lite-shell lite-scale-${scale}${isLightTheme ? ' is-light' : ''}`}>
      <div className="lite-body">
        {mobileMenuOpen && <div className="lite-nav-backdrop" onClick={() => setMobileMenuOpen(false)} aria-hidden="true" />}

        <aside className={`lite-sidebar${mobileMenuOpen ? ' open' : ''}`} aria-label="Меню простого режима">
          <div className="lite-brand">
            <button
              type="button"
              className="lite-brand-logo-btn"
              onMouseEnter={() => setLogoHovered(true)}
              onMouseLeave={() => setLogoHovered(false)}
              onClick={() => setLogoReplay((n) => n + 1)}
              title="AsrX — наведите или кликните для анимации"
            >
              <AsrxIconCanvas
                size={36}
                styleId={ic.header.style}
                mode={logoMode}
                gridSize={ic.grid_size}
                seamOpacityPct={ic.seam_opacity_pct}
                enabled={ic.enabled && design.decorators.motion_level !== 'off'}
                hovered={logoHovered}
                activeTaskLive={activeTask && ic.header.active_task_live}
                replayKey={logoReplay}
              />
              <div className="lite-brand-text"><strong>AsrX</strong><span>Простой режим</span></div>
            </button>
            <button type="button" className="lite-mobile-close" onClick={() => setMobileMenuOpen(false)} aria-label="Закрыть меню">
              <X size={20} />
            </button>
          </div>
          <nav className="lite-nav">
            {NAV_ITEMS.map((item) => {
              const count = item.id === 'downloads' ? combinedDownloads.length : item.id === 'movies' ? mediaRows.length : 0;
              return (
                <button key={item.id} type="button" className={`lite-nav-item${section === item.id ? ' active' : ''}`} onClick={() => handleSelectSection(item.id)}>
                  <span className="lite-nav-ico">{item.icon}</span>
                  <span className="lite-nav-label">{item.label}</span>
                  {count > 0 && <span className="lite-nav-badge">{count}</span>}
                </button>
              );
            })}
          </nav>
          {sharedMiniAudio && (
            <div className="lite-shared-mini-wrap">
              <SidebarMiniPlayer miniAudio={sharedMiniAudio} isRail={false} />
            </div>
          )}
        </aside>

        <main className="lite-main">
          <LiteAlertBar
            vpnState={vpnState}
            vpnLabel=""
            telemetry={telemetry}
            runningSidecars={runningSidecars}
            isTauri={isTauri}
            downloadRows={combinedDownloads}
            hasTvSession={Boolean(dlnaSession)}
            events={events}
            dismissedKey={dismissedAlert}
            onDismiss={setDismissedAlert}
            onToggleVpn={onToggleAwg}
            onRestartMatrix={onRestartMatrix}
            onOpenDownloads={() => handleSelectSection('downloads')}
            onOpenTvPicker={() => { setCastRow(null); setCastModalOpen(true); }}
            onOpenHelp={() => setHelpOpen(true)}
            isLightTheme={isLightTheme}
            onToggleTheme={onToggleTheme}
          />

          {dlnaSession && <DlnaRemoteBar variant="lite" session={dlnaSession} onClose={onCloseDlna} onToast={onToast} />}

          {section !== 'settings' && (
            <LiteTopBar
              section={section}
              currentQuery={currentQuery}
              activeSearchLabel={activeSearchLabel}
              searchBusy={activeSearchBusy}
              isDownloadSearchActive={isDownloadSearchActive}
              movieChip={movieChip}
              downloadChip={downloadChip}
              torrentChip={torrentChip}
              musicPreset={musicPreset}
              clipPreset={clipPreset}
              favoriteCounts={favoriteCounts}
              onChangeQuery={(val) => setQueries((p) => ({ ...p, [section]: val }))}
              onSubmitSearch={(e) => { e.preventDefault(); executeSearch(section, queries[section]); }}
              onPickHistoryQuery={(q) => executeSearch(section, q)}
              onResetSearch={() => resetSectionSearch(section)}
              onOpenMobileMenu={() => setMobileMenuOpen(true)}
              onSelectMovieChip={(chipId) => {
                setMovieChip(chipId);
                setQueries((p) => ({ ...p, movies: '' }));
                setSubmittedSearch((p) => ({ ...p, movies: '' }));
                if (chipId === 'top24') onFetchTop24();
                logUiAction('Лайт-режим', 'ok', 'Выбран фильтр фильмов', chipId);
              }}
              onSelectDownloadChip={setDownloadChip}
              onSelectTorrentChip={setTorrentChip}
              onSelectMusicPreset={handleSelectMusicPreset}
              onSelectClipPreset={handleSelectClipPreset}
            />
          )}

          {section === 'settings' && (
            <div className="lite-list-scroll" ref={settingsScrollRef} onScroll={(e) => recordScroll('settings', e.currentTarget.scrollTop)}>
              <div className="lite-settings-head-row">
                <button type="button" className="lite-menu-toggle" onClick={() => setMobileMenuOpen(true)} aria-label="Открыть меню"><Menu size={22} /></button>
                <h1 className="lite-section-title">Настройки простого режима</h1>
              </div>
              <LiteSettingsPanel
                scale={scale}
                lockColumns={lockColumns}
                protectExitLite={protectExitLite}
                vpnState={vpnState}
                moviesTableConfig={resolvedMoviesCfg}
                downloadsTableConfig={resolvedDownloadsCfg}
                musicRowDisplay={musicRowDisplay}
                clipsRowDisplay={clipsRowDisplay}
                onUpdateTableConfig={handleUpdateLiteTableCfg}
                onChangeMusicRowDisplay={handleChangeMusicRowDisplay}
                onChangeClipsRowDisplay={handleChangeClipsRowDisplay}
                onOpenTableConfig={onOpenTableConfig}
                onChangeScale={(next) => { setScale(next); saveLiteScale(next); logUiAction('Лайт-режим', 'ok', 'Изменён масштаб текста', next); }}
                onChangeLockColumns={(v) => { setLockColumns(v); saveLiteLockColumns(v); onToast(v ? 'Колонки зафиксированы' : 'Колонки можно перетаскивать'); }}
                onChangeProtectExitLite={(v) => { setProtectExitLite(v); saveLiteProtectExit(v); onToast(v ? 'Защита выхода включена' : 'Защита выхода выключена'); }}
                onToggleVpn={onToggleAwg}
                onOpenFullSettings={onOpenFullSettings}
                onToast={onToast}
              />
            </div>
          )}

          {section === 'music' && (
            <LiteMusicView
              tracks={feeds.musicTracks} columns={columnsState.music} favoriteTracks={feeds.likedMusicTracks}
              showFavoritesOnly={feeds.musicPreset === 'fav'} lockColumns={lockColumns}
              initialSort={sorts.music} initialScrollTop={scrollTopsRef.current.music ?? 0}
              busy={feeds.musicBusy} error={feeds.musicError} searchQuery={currentQuery}
              humPlayer={humPlayer} lyricsTrackId={lyricsTrack?.video_id ?? null}
              rowDisplay={musicRowDisplay}
              onChangeRowDisplay={handleChangeMusicRowDisplay}
              onToggleFavorite={(t) => {
                void humBridge.toggleLike(t)
                  .then((nextLiked) => humPlayer.syncTrackLikedFlag(t.video_id, nextLiked))
                  .catch((err) => onToast(err instanceof Error ? err.message : String(err)));
              }}
              onToggleLyrics={(t) => setLyricsTrack((prev) => (prev?.video_id === t.video_id ? null : t))}
              onSortChange={(s) => setSorts((prev) => ({ ...prev, music: s }))}
              onScrollChange={(top) => recordScroll('music', top)}
              onReorderColumn={(from, to) => updateColumns('music', (c) => reorderLiteColumn(c, from, to))}
              onResizeColumn={(cid, w) => updateColumns('music', (c) => setLiteColumnWidth(c, cid, w))}
              onToggleColumn={(cid) => updateColumns('music', (c) => toggleLiteColumnVisibility(c, cid))}
              onToggleLockColumns={(v) => { setLockColumns(v); saveLiteLockColumns(v); onToast(v ? 'Колонки зафиксированы' : 'Колонки можно менять'); }}
              onResetColumns={() => updateColumns('music', () => createDefaultLiteColumns().music)}
              onRefresh={() => { const p = LITE_MUSIC_PRESETS.find((x) => x.id === feeds.musicPreset) || LITE_MUSIC_PRESETS[1]; void feeds.loadMusicPreset(p, undefined, true); }}
            />
          )}

          {section === 'clips' && (
            <LiteClipsView
              clips={feeds.clips} tasks={feeds.clipTasks} columns={columnsState.clips} favoriteClips={favoriteClips}
              showFavoritesOnly={feeds.clipPreset === 'fav'} lockColumns={lockColumns}
              initialSort={sorts.clips} initialScrollTop={scrollTopsRef.current.clips ?? 0}
              busy={feeds.clipsBusy} error={feeds.clipsError} searchQuery={currentQuery}
              playingAudioUrl={libreAudioPlayer.currentTrack?.url ?? null} isAudioPlaying={libreAudioPlayer.isPlaying}
              rowDisplay={clipsRowDisplay}
              onChangeRowDisplay={handleChangeClipsRowDisplay}
              onToggleFavorite={(c) => setFavoriteClips(toggleLibreGetFavorite(c))}
              onSortChange={(s) => setSorts((prev) => ({ ...prev, clips: s }))}
              onScrollChange={(top) => recordScroll('clips', top)}
              onReorderColumn={(from, to) => updateColumns('clips', (c) => reorderLiteColumn(c, from, to))}
              onResizeColumn={(cid, w) => updateColumns('clips', (c) => setLiteColumnWidth(c, cid, w))}
              onToggleColumn={(cid) => updateColumns('clips', (c) => toggleLiteColumnVisibility(c, cid))}
              onToggleLockColumns={(v) => { setLockColumns(v); saveLiteLockColumns(v); onToast(v ? 'Колонки зафиксированы' : 'Колонки можно менять'); }}
              onResetColumns={() => updateColumns('clips', () => createDefaultLiteColumns().clips)}
              onPlayClip={(clip, task) => void feeds.handlePlayClip(clip, task)}
              onPlayClipAsAudio={handlePlayClipAsAudio}
              onCastClip={(clip, task) => void feeds.handleCastClip(clip, task)}
              onDownloadClip={(clip) => void feeds.handleDownloadClip(clip)}
              onRefresh={() => { const p = LITE_CLIP_PRESETS.find((x) => x.id === feeds.clipPreset) || LITE_CLIP_PRESETS[0]; void feeds.loadClipsPreset(p); }}
            />
          )}

          {(section === 'movies' || section === 'downloads') && (
            <div className="lite-unified-table-wrap">
              {continueRow && (
                <div className="lite-continue-bar" role="region" aria-label="Продолжить просмотр">
                  <div className="lite-continue-info">
                    <span className="lite-badge lite-badge-resume">Продолжить</span>
                    <strong>{continueRow.title}</strong>
                    <span className="lite-continue-pos">{continueRow.resume}</span>
                  </div>
                  <div className="lite-continue-actions">
                    <button
                      type="button"
                      className="lite-btn lite-btn-play lite-btn-sm"
                      onClick={() => handlePlayAnyRow(continueRow, 1)}
                    >
                      <Play size={15} />
                      <span>Продолжить</span>
                    </button>
                  </div>
                </div>
              )}

              <div className="lite-table-toolbar">
                <div className="lite-table-toolbar-group">
                  <button
                    type="button"
                    className={`lite-chip${activeVideoViewMode === 'compact' ? ' active' : ''}`}
                    onClick={() => {
                      logUiAction('Лайт-режим', 'ok', 'Изменён вид строк', `Компактный (${section})`);
                      handleUpdateLiteTableCfg(activeVideoScopeKey, { ...activeVideoCfg, rowViewMode: 'compact' });
                    }}
                  >
                    Компактный
                  </button>
                  <button
                    type="button"
                    className={`lite-chip${activeVideoViewMode === 'expanded_poster' ? ' active' : ''}`}
                    onClick={() => {
                      logUiAction('Лайт-режим', 'ok', 'Изменён вид строк', `Расширенный с постером (${section})`);
                      handleUpdateLiteTableCfg(activeVideoScopeKey, { ...activeVideoCfg, rowViewMode: 'expanded_poster' });
                    }}
                  >
                    Расширенный с постером
                  </button>
                </div>

                {onOpenTableConfig && (
                  <button
                    type="button"
                    className="lite-btn lite-btn-sm"
                    onClick={() => onOpenTableConfig(activeVideoScopeKey, 'view')}
                    title="Настроить столбцы, вид строк, размер постера и пресеты"
                  >
                    <SlidersHorizontal size={14} />
                    <span>Настройка таблицы</span>
                  </button>
                )}
              </div>

              <UnifiedTableV2
                rows={visibleVideoRows}
                config={activeVideoCfg}
                design={design}
                layout={layout}
                selectedId={selectedRowId}
                checkedIds={checkedIds}
                skeletonMode={searchBusy && (isMovieSearchActive || isDownloadSearchActive)}
                editMode={false}
                playlistMemberHashes={playlistMemberHashes}
                lanBaseUrl={lanBaseUrl}
                onSelect={(r) => setSelectedRowId(r.id)}
                onToggleCheck={(id) =>
                  setCheckedIds((prev) => {
                    const next = new Set(prev);
                    if (next.has(id)) next.delete(id);
                    else next.add(id);
                    return next;
                  })
                }
                onToggleCheckAll={() =>
                  setCheckedIds((prev) =>
                    prev.size === visibleVideoRows.length ? new Set() : new Set(visibleVideoRows.map((r) => r.id))
                  )
                }
                onRowAction={handleLiteTableRowAction}
                onPlayFile={handlePlayAnyRow}
                getRowPlayState={getRowPlayState}
                onUpdateConfig={(next) => handleUpdateLiteTableCfg(activeVideoScopeKey, next)}
                onOpenTableConfig={(tab) => onOpenTableConfig?.(activeVideoScopeKey, tab)}
                onVisibleRowsChange={onVisibleRowsChange}
                initialScrollTop={scrollTopsRef.current[section] ?? 0}
                onScrollChange={(top) => recordScroll(section, top)}
                emptyText={
                  searchBusy && (isMovieSearchActive || isDownloadSearchActive) ? 'Ищем по торрентам…'
                    : movieChip === 'fav' && section === 'movies' ? 'В «Избранном» пока нет фильмов. Нажимайте звёздочку рядом с названием.'
                      : section === 'downloads' && isDownloadSearchActive ? 'По этому запросу ничего не найдено.'
                        : section === 'downloads' ? 'Здесь появятся скачанные фильмы, клипы и файлы.'
                          : 'По этому фильтру пока ничего нет.'
                }
                emptyActionLabel={section === 'downloads' && !isDownloadSearchActive ? 'Перейти к фильмам' : undefined}
                onEmptyAction={section === 'downloads' ? () => handleSelectSection('movies') : undefined}
              />
            </div>
          )}
        </main>

        {lyricsTrack && (
          <HumLyricsPanel
            variant="lite"
            track={lyricsTrack}
            progressSec={humPlayer.progressSec}
            isActivePlayingTrack={humPlayer.currentTrack?.video_id === lyricsTrack.video_id}
            lyrics={humPlayer.currentTrack?.video_id === lyricsTrack.video_id ? humPlayer.lyrics : undefined}
            lyricsLoading={humPlayer.currentTrack?.video_id === lyricsTrack.video_id ? humPlayer.lyricsLoading : undefined}
            streamInfo={humPlayer.currentTrack?.video_id === lyricsTrack.video_id ? humPlayer.streamInfo : null}
            onSeekTo={(sec) => humPlayer.seekTo(sec)}
            onRefreshLyrics={humPlayer.currentTrack?.video_id === lyricsTrack.video_id ? () => void humPlayer.refreshLyrics() : undefined}
            onClose={() => setLyricsTrack(null)}
          />
        )}
      </div>

      {bottomBar}

      {castModalOpen && <LiteCastModal row={castRow} isTauri={isTauri} onClose={() => setCastModalOpen(false)} onCastToTv={onCastToTv} onToast={onToast} />}
      {helpOpen && <LiteHelpModal onClose={() => setHelpOpen(false)} />}
      {pendingDeleteRow && (
        <LiteConfirmModal
          title="Удалить файл?"
          message={`Точно удалить «${pendingDeleteRow.title}»? Действие нельзя отменить.`}
          confirmLabel="Удалить" cancelLabel="Отмена" danger
          onCancel={() => setPendingDeleteRow(null)}
          onConfirm={() => { const target = pendingDeleteRow; setPendingDeleteRow(null); executeDeleteDownload(target); }}
        />
      )}
    </div>
  );
};
