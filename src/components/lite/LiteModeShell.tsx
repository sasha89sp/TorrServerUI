import React, { useMemo, useState } from 'react';
import { Film, Music, Video, Download, Settings, Menu, X } from 'lucide-react';
import type { ActivityEvent, LiveTelemetry, MediaRow } from '../../types/argus';
import type { DlnaRemoteSession } from '../../api/parityBridge';
import type { HumTrack } from '../../types/hum';
import type { LibreGetSearchResult } from '../../types/libreget';
import type { HumPlayerController } from '../../hooks/useHumPlayer';
import type { LibreGetAudioController } from '../../hooks/useLibreGetAudioPlayer';
import { libregetBridge } from '../../api/libregetBridge';
import { logUiAction } from '../../utils/activityLogger';
import { deriveLiteVpnState, LiteAlertBar } from './LiteAlertBar';
import { LiteMediaTable } from './LiteMediaTable';
import { LiteCastModal } from './LiteCastModal';
import { LiteMusicView } from './LiteMusicView';
import { LiteClipsView } from './LiteClipsView';
import { LiteLyricsPanel } from './LiteLyricsPanel';
import { LiteSidebarMiniPlayer } from './LiteSidebarMiniPlayer';
import { LiteSettingsPanel, type LiteScaleId } from './LiteSettingsPanel';
import {
  clipToQueueItem,
  LITE_POSTER_ZOOM_KEY,
  LITE_SCALE_KEY,
  LiteTopBar,
  readLitePosterZoom,
  readLiteScale,
} from './LiteTopBar';
import { useLiteMediaFeeds } from './useLiteMediaFeeds';
import { clipTaskToMediaRow, filterLiteVideoRows, getClipFilePath } from './liteDownloadsHelper';
import {
  createDefaultLiteColumns,
  loadLiteColumnsState,
  moveLiteColumnByStep,
  reorderLiteColumn,
  saveLiteColumnsState,
  toggleLiteColumnVisibility,
  type LiteColumnsState,
  type LiteTableId,
} from './liteColumnConfig';
import {
  LITE_CLIP_PRESETS,
  LITE_MUSIC_PRESETS,
  type LiteDownloadChip,
  type LiteMovieChip,
  type LiteSection,
  type LiteTorrentSearchChip,
} from './litePresets';

interface LiteModeShellProps {
  isTauri: boolean;
  telemetry: LiveTelemetry;
  runningSidecars: string[];
  mediaRows: MediaRow[];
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
  onRunSearch: (query: string) => void;
  onFetchTop24: () => void;
  onToggleAwg: () => void;
  onRestartMatrix: () => void;
  onOpenFullSettings: () => void;
  onToast: (msg: string) => void;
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
  onRunSearch,
  onFetchTop24,
  onToggleAwg,
  onRestartMatrix,
  onOpenFullSettings,
  onToast,
  bottomBar,
}) => {
  const [section, setSection] = useState<LiteSection>('movies');
  const [scale, setScale] = useState<LiteScaleId>(() => readLiteScale());
  const [posterZoom, setPosterZoom] = useState<number>(() => readLitePosterZoom());
  const [lyricsTrack, setLyricsTrack] = useState<HumTrack | null>(null);
  const [columnsState, setColumnsState] = useState<LiteColumnsState>(() => loadLiteColumnsState());
  const [movieChip, setMovieChip] = useState<LiteMovieChip>('all');
  const [downloadChip, setDownloadChip] = useState<LiteDownloadChip>('all');
  const [torrentChip, setTorrentChip] = useState<LiteTorrentSearchChip>('all');
  const [queries, setQueries] = useState<Record<Exclude<LiteSection, 'settings'>, string>>({
    movies: '', music: '', clips: '', downloads: '',
  });
  const [submittedSearch, setSubmittedSearch] = useState<{ movies: string; downloads: string }>({
    movies: '', downloads: '',
  });
  const [dismissedAlert, setDismissedAlert] = useState<string | null>(null);
  const [castRow, setCastRow] = useState<MediaRow | null>(null);
  const [castModalOpen, setCastModalOpen] = useState(false);
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);

  const feeds = useLiteMediaFeeds({ section, onCastUrlToTv, onToast });
  const vpnState = deriveLiteVpnState(telemetry, runningSidecars);
  const currentQuery = section === 'settings' ? '' : queries[section];
  const isMovieSearchActive = section === 'movies' && (submittedSearch.movies.length > 0 || movieChip === 'top24');
  const isDownloadSearchActive = section === 'downloads' && submittedSearch.downloads.length > 0;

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

  const handleSelectSection = (next: LiteSection) => {
    if (next === section && next !== 'settings') {
      resetSectionSearch(next);
    } else {
      setSection(next);
      feeds.ensureSectionLoaded(next);
    }
    setMobileMenuOpen(false);
    logUiAction('Лайт-режим', 'ok', 'Переход в раздел', next);
  };

  const handleSearchSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (section === 'settings') return;
    const trimmed = queries[section].trim();
    if (!trimmed) {
      resetSectionSearch(section);
      return;
    }
    if (section === 'music') {
      void feeds.loadMusicPreset({ id: 'search', label: `Поиск: ${trimmed}`, query: trimmed }, trimmed);
      return;
    }
    if (section === 'clips') {
      void feeds.loadClipsPreset({ id: 'search', label: `Поиск: ${trimmed}`, query: trimmed }, trimmed);
      return;
    }
    if (section === 'movies') {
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

  const combinedDownloads = useMemo(() => {
    const clipRows = feeds.clipTasks.map(clipTaskToMediaRow);
    return [...downloadRows, ...clipRows];
  }, [downloadRows, feeds.clipTasks]);

  const visibleVideoRows = useMemo(
    () =>
      filterLiteVideoRows({
        section,
        isMovieSearchActive,
        isDownloadSearchActive,
        mediaRows,
        searchRows,
        combinedDownloads,
        movieChip,
        downloadChip,
        torrentChip,
      }),
    [section, isMovieSearchActive, isDownloadSearchActive, mediaRows, searchRows, combinedDownloads, movieChip, downloadChip, torrentChip]
  );

  const handlePlayAnyRow = (row: MediaRow, fileIndex = 1) => {
    const clipPath = row.source === 'LibreGet' ? getClipFilePath(row) : '';
    if (clipPath) {
      void libregetBridge.playFile(clipPath).catch((err) => onToast(String(err)));
      return;
    }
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

  const handleTrailer = (row: MediaRow) => {
    logUiAction('Лайт-режим', 'ok', 'Открыт трейлер', row.title);
    onRowAction('act_trailer', row);
  };

  const handleClipAction = (action: 'reveal' | 'delete', row: MediaRow) => {
    if (row.source === 'LibreGet') {
      const taskId = row.id.replace(/^lg-/, '');
      if (action === 'reveal') void libregetBridge.openFolder(row.output_folder || getClipFilePath(row)).catch((e) => onToast(String(e)));
      else void libregetBridge.removeTask(taskId).then(() => feeds.ensureSectionLoaded('downloads')).catch((e) => onToast(String(e)));
      return;
    }
    onRowAction(action === 'reveal' ? 'act_reveal' : 'act_delete_disk', row);
  };

  const activeSearchLabel =
    section === 'movies' && isMovieSearchActive
      ? movieChip === 'top24' && !submittedSearch.movies ? 'Топ 24ч' : submittedSearch.movies
      : section === 'downloads' && isDownloadSearchActive
        ? submittedSearch.downloads
        : '';

  const handleToggleLyricsForTrack = (track: HumTrack) => {
    setLyricsTrack((prev) => (prev?.video_id === track.video_id ? null : track));
  };

  const handleToggleMiniLyrics = () => {
    if (lyricsTrack) {
      setLyricsTrack(null);
      return;
    }
    if (humPlayer.currentTrack) setLyricsTrack(humPlayer.currentTrack);
  };

  const handlePlayClipAsAudio = (clip: LibreGetSearchResult, allClips: LibreGetSearchResult[]) => {
    if (libreAudioPlayer.currentTrack?.url === clip.url) {
      void libreAudioPlayer.togglePlay();
      return;
    }
    if (humPlayer.isPlaying) humPlayer.stop();
    logUiAction('Лайт-режим', 'ok', 'Клип запущен как аудио', clip.title);
    void libreAudioPlayer.playItem(clipToQueueItem(clip), allClips.map(clipToQueueItem));
  };

  return (
    <div
      className={`lite-shell lite-scale-${scale}`}
      style={{ '--lite-poster-zoom': String(posterZoom / 100) } as React.CSSProperties}
    >
      <div className="lite-body">
        {mobileMenuOpen && <div className="lite-nav-backdrop" onClick={() => setMobileMenuOpen(false)} aria-hidden="true" />}

        <aside className={`lite-sidebar${mobileMenuOpen ? ' open' : ''}`} aria-label="Меню простого режима">
          <div className="lite-brand">
            <div className="lite-brand-mark">X</div>
            <div className="lite-brand-text"><strong>AsrX</strong><span>Простой режим</span></div>
            <button type="button" className="lite-mobile-close" onClick={() => setMobileMenuOpen(false)} aria-label="Закрыть меню">
              <X size={20} />
            </button>
          </div>
          <nav className="lite-nav">
            {NAV_ITEMS.map((item) => {
              const count = item.id === 'downloads' ? combinedDownloads.length : item.id === 'movies' ? mediaRows.length : 0;
              return (
                <button
                  key={item.id}
                  type="button"
                  className={`lite-nav-item${section === item.id ? ' active' : ''}`}
                  onClick={() => handleSelectSection(item.id)}
                >
                  <span className="lite-nav-ico">{item.icon}</span>
                  <span className="lite-nav-label">{item.label}</span>
                  {count > 0 && <span className="lite-nav-badge">{count}</span>}
                </button>
              );
            })}
          </nav>
          <LiteSidebarMiniPlayer
            humPlayer={humPlayer}
            libreAudioPlayer={libreAudioPlayer}
            lyricsOpen={Boolean(lyricsTrack)}
            onToggleLyrics={handleToggleMiniLyrics}
            onOpenSourceSection={(target) => handleSelectSection(target)}
          />
        </aside>

        <main className="lite-main">
          <LiteAlertBar
            vpnState={vpnState}
            vpnLabel=""
            matrixOnline={telemetry.online}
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
          />

          {section !== 'settings' && (
            <LiteTopBar
              section={section}
              currentQuery={currentQuery}
              activeSearchLabel={activeSearchLabel}
              isDownloadSearchActive={isDownloadSearchActive}
              movieChip={movieChip}
              downloadChip={downloadChip}
              torrentChip={torrentChip}
              musicPreset={feeds.musicPreset}
              clipPreset={feeds.clipPreset}
              onChangeQuery={(val) => setQueries((p) => ({ ...p, [section]: val }))}
              onSubmitSearch={handleSearchSubmit}
              onResetSearch={() => resetSectionSearch(section)}
              onOpenMobileMenu={() => setMobileMenuOpen(true)}
              onSelectMovieChip={(chipId) => {
                setMovieChip(chipId);
                if (chipId === 'top24') {
                  setSubmittedSearch((p) => ({ ...p, movies: '' }));
                  onFetchTop24();
                } else if (movieChip === 'top24') {
                  setSubmittedSearch((p) => ({ ...p, movies: '' }));
                }
              }}
              onSelectDownloadChip={setDownloadChip}
              onSelectTorrentChip={setTorrentChip}
              onSelectMusicPreset={(p) => void feeds.loadMusicPreset(p)}
              onSelectClipPreset={(p) => void feeds.loadClipsPreset(p)}
            />
          )}

          {section === 'settings' && (
            <div className="lite-list-scroll">
              <div className="lite-settings-head-row">
                <button type="button" className="lite-menu-toggle" onClick={() => setMobileMenuOpen(true)} aria-label="Открыть меню"><Menu size={22} /></button>
                <h1 className="lite-section-title">Настройки простого режима</h1>
              </div>
              <LiteSettingsPanel
                scale={scale}
                posterZoom={posterZoom}
                vpnState={vpnState}
                columnsState={columnsState}
                onChangeScale={(next) => {
                  setScale(next);
                  try { localStorage.setItem(LITE_SCALE_KEY, next); } catch { /* ignore */ }
                  logUiAction('Лайт-режим', 'ok', 'Изменён масштаб текста', next);
                }}
                onChangePosterZoom={(next) => {
                  setPosterZoom(next);
                  try { localStorage.setItem(LITE_POSTER_ZOOM_KEY, String(next)); } catch { /* ignore */ }
                  logUiAction('Лайт-режим', 'ok', 'Изменён размер постера', `${next}%`);
                }}
                onToggleVpn={onToggleAwg}
                onToggleColumn={(tid, cid) => updateColumns(tid, (c) => toggleLiteColumnVisibility(c, cid))}
                onMoveColumn={(tid, cid, delta) => updateColumns(tid, (c) => moveLiteColumnByStep(c, cid, delta))}
                onResetColumns={(tid) => updateColumns(tid, () => createDefaultLiteColumns()[tid])}
                onOpenFullSettings={onOpenFullSettings}
                onToast={onToast}
              />
            </div>
          )}

          {section === 'music' && (
            <LiteMusicView
              tracks={feeds.musicTracks}
              columns={columnsState.music}
              busy={feeds.musicBusy}
              error={feeds.musicError}
              searchQuery={currentQuery}
              humPlayer={humPlayer}
              lyricsTrackId={lyricsTrack?.video_id ?? null}
              onToggleLyrics={handleToggleLyricsForTrack}
              onReorderColumn={(from, to) => updateColumns('music', (c) => reorderLiteColumn(c, from, to))}
              onRefresh={() => {
                const p = LITE_MUSIC_PRESETS.find((x) => x.id === feeds.musicPreset) || LITE_MUSIC_PRESETS[1];
                void feeds.loadMusicPreset(p);
              }}
            />
          )}

          {section === 'clips' && (
            <LiteClipsView
              clips={feeds.clips}
              tasks={feeds.clipTasks}
              columns={columnsState.clips}
              busy={feeds.clipsBusy}
              error={feeds.clipsError}
              searchQuery={currentQuery}
              playingAudioUrl={libreAudioPlayer.currentTrack?.url ?? null}
              isAudioPlaying={libreAudioPlayer.isPlaying}
              onReorderColumn={(from, to) => updateColumns('clips', (c) => reorderLiteColumn(c, from, to))}
              onPlayClip={(clip, task) => void feeds.handlePlayClip(clip, task)}
              onPlayClipAsAudio={handlePlayClipAsAudio}
              onCastClip={(clip, task) => void feeds.handleCastClip(clip, task)}
              onDownloadClip={(clip) => void feeds.handleDownloadClip(clip)}
              onRefresh={() => {
                const p = LITE_CLIP_PRESETS.find((x) => x.id === feeds.clipPreset) || LITE_CLIP_PRESETS[0];
                void feeds.loadClipsPreset(p);
              }}
            />
          )}

          {(section === 'movies' || section === 'downloads') && (
            <LiteMediaTable
              rows={visibleVideoRows}
              columns={section === 'downloads' ? columnsState.downloads : columnsState.movies}
              isDownloadView={section === 'downloads'}
              isTorrentSearchInDownloads={isDownloadSearchActive}
              defaultSortKey={section === 'downloads' && !isDownloadSearchActive ? 'progress' : 'seeds'}
              emptyText={
                searchBusy && (isMovieSearchActive || isDownloadSearchActive)
                  ? 'Ищем по торрентам…'
                  : section === 'downloads' && isDownloadSearchActive
                    ? 'По этому запросу ничего не найдено.'
                    : section === 'downloads'
                      ? 'Здесь появятся скачанные фильмы, клипы и файлы.'
                      : 'По этому фильтру пока ничего нет.'
              }
              emptyActionLabel={section === 'downloads' && !isDownloadSearchActive ? 'Перейти к фильмам' : undefined}
              onEmptyAction={section === 'downloads' ? () => handleSelectSection('movies') : undefined}
              onReorderColumn={(from, to) => updateColumns(section, (c) => reorderLiteColumn(c, from, to))}
              getRowPlayState={getRowPlayState}
              onPlayRow={handlePlayAnyRow}
              onTrailer={handleTrailer}
              onCastToTv={handleCastAnyRow}
              onDownload={(r) => { logUiAction('Лайт-режим', 'ok', 'Нажато Скачать', r.title); onRowAction('act_download', r); }}
              onToggleDownloadPause={(r) => onRowAction('act_seed', r)}
              onRevealFolder={(r) => handleClipAction('reveal', r)}
              onDeleteDownload={(r) => handleClipAction('delete', r)}
            />
          )}
        </main>

        {lyricsTrack && (
          <LiteLyricsPanel
            track={lyricsTrack}
            progressSec={humPlayer.progressSec}
            isActivePlayingTrack={humPlayer.currentTrack?.video_id === lyricsTrack.video_id}
            onSeek={(sec) => humPlayer.seekTo(sec)}
            onClose={() => setLyricsTrack(null)}
          />
        )}
      </div>

      {bottomBar}

      {castModalOpen && (
        <LiteCastModal row={castRow} isTauri={isTauri} onClose={() => setCastModalOpen(false)} onCastToTv={onCastToTv} onToast={onToast} />
      )}
    </div>
  );
};
