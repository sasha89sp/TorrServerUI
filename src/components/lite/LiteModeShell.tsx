import React, { useMemo, useState } from 'react';
import {
  Film,
  Search,
  Music,
  Video,
  Download,
  Settings,
  Menu,
  X,
} from 'lucide-react';
import type { ActivityEvent, LiveTelemetry, MediaRow } from '../../types/argus';
import type { DlnaRemoteSession } from '../../api/parityBridge';
import type { HumPlayerController } from '../../hooks/useHumPlayer';
import { logUiAction } from '../../utils/activityLogger';
import { deriveLiteVpnState, LiteAlertBar } from './LiteAlertBar';
import { LiteMediaTable } from './LiteMediaTable';
import { LiteSeriesModal } from './LiteSeriesModal';
import { LiteCastModal } from './LiteCastModal';
import { LiteMusicView } from './LiteMusicView';
import { LiteClipsView } from './LiteClipsView';
import { LiteSidebarMiniPlayer } from './LiteSidebarMiniPlayer';
import { LiteSettingsPanel, type LiteScaleId } from './LiteSettingsPanel';
import { useLiteMediaFeeds } from './useLiteMediaFeeds';
import {
  LITE_ANIMATION_RE,
  LITE_CLIP_PRESETS,
  LITE_MOVIE_CHIPS,
  LITE_MUSIC_PRESETS,
  type LiteMovieChip,
  type LiteSection,
} from './litePresets';

const LITE_SCALE_KEY = 'asrx.lite.scale.v1';

function readLiteScale(): LiteScaleId {
  try {
    const v = localStorage.getItem(LITE_SCALE_KEY);
    if (v === 'normal' || v === 'large' || v === 'xlarge') return v;
  } catch {
    // ignore storage errors
  }
  return 'large';
}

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
  { id: 'search', label: 'Поиск', icon: <Search size={20} /> },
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
  const [movieChip, setMovieChip] = useState<LiteMovieChip>('all');
  const [query, setQuery] = useState('');
  const [dismissedAlert, setDismissedAlert] = useState<string | null>(null);
  const [detailsRow, setDetailsRow] = useState<MediaRow | null>(null);
  const [castRow, setCastRow] = useState<MediaRow | null>(null);
  const [castModalOpen, setCastModalOpen] = useState(false);
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);

  const feeds = useLiteMediaFeeds({ section, onCastUrlToTv, onToast });
  const vpnState = deriveLiteVpnState(telemetry, runningSidecars);

  const handleScaleChange = (next: LiteScaleId) => {
    setScale(next);
    try {
      localStorage.setItem(LITE_SCALE_KEY, next);
    } catch {
      // ignore storage errors
    }
    logUiAction('Лайт-режим', 'ok', 'Изменён масштаб текста', next);
  };

  const handleSelectSection = (next: LiteSection) => {
    setSection(next);
    setMobileMenuOpen(false);
    feeds.ensureSectionLoaded(next);
    logUiAction('Лайт-режим', 'ok', 'Переход в раздел', next);
  };

  const handleMovieChipClick = (chipId: LiteMovieChip) => {
    setMovieChip(chipId);
    if (chipId === 'top24') {
      setSection('search');
      logUiAction('Лайт-режим', 'ok', 'Открыт Топ 24ч', 'Запрос из верхней панели');
      onFetchTop24();
    }
  };

  const handlePlayOrOpen = (row: MediaRow) => {
    const isSeries =
      section !== 'downloads' &&
      (row.type === 'Сериал' || (row.files && row.files.length > 1));
    if (isSeries) {
      setDetailsRow(row);
      logUiAction('Лайт-режим', 'ok', 'Открыт выбор серий', row.title);
      return;
    }
    logUiAction('Лайт-режим', 'ok', 'Нажато Смотреть/Пауза', row.title);
    onPlayRow(row, 1);
  };

  const handleTrailer = (row: MediaRow) => {
    logUiAction('Лайт-режим', 'ok', 'Открыт трейлер', row.title);
    onRowAction('act_trailer', row);
  };

  const handleOpenCast = (row: MediaRow | null) => {
    setCastRow(row);
    setCastModalOpen(true);
    logUiAction('Лайт-режим', 'ok', 'Открыт выбор телевизора', row?.title || 'общий');
  };

  const handleDownload = (row: MediaRow) => {
    logUiAction('Лайт-режим', 'ok', 'Нажато Скачать', row.title);
    onRowAction('act_download', row);
  };

  const visibleVideoRows = useMemo(() => {
    const source =
      section === 'search'
        ? searchRows
        : section === 'downloads'
          ? downloadRows
          : mediaRows;
    const q = query.trim().toLowerCase();
    return source.filter((r) => {
      if (section !== 'downloads') {
        if (movieChip === 'movie' && r.type !== 'Фильм') return false;
        if (movieChip === 'series' && r.type !== 'Сериал') return false;
        if (movieChip === 'animation') {
          const hay = `${r.title} ${r.raw_name || ''} ${r.description || ''}`;
          if (!LITE_ANIMATION_RE.test(hay)) return false;
        }
        if (movieChip === '4k') {
          const qStr = `${r.quality || ''} ${r.hdr || ''} ${r.raw_name || ''}`.toUpperCase();
          if (!qStr.includes('4K') && !qStr.includes('2160')) return false;
        }
      }
      if (q && section !== 'search') {
        return (
          (r.title || '').toLowerCase().includes(q) ||
          (r.raw_name || '').toLowerCase().includes(q)
        );
      }
      return true;
    });
  }, [section, mediaRows, searchRows, downloadRows, movieChip, query]);

  const handleSearchSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = query.trim();
    if (!trimmed) return;
    if (section === 'music') {
      void feeds.loadMusicPreset({ id: 'search', label: `Поиск: ${trimmed}`, query: trimmed }, trimmed);
      return;
    }
    if (section === 'clips') {
      void feeds.loadClipsPreset({ id: 'search', label: `Поиск: ${trimmed}`, query: trimmed }, trimmed);
      return;
    }
    setSection('search');
    setMovieChip('all');
    logUiAction('Лайт-режим', 'ok', 'Поиск в Лайт-режиме', trimmed);
    onRunSearch(trimmed);
  };

  const showTopPicks =
    section === 'movies' || section === 'search' || section === 'music' || section === 'clips';

  return (
    <div className={`lite-shell lite-scale-${scale}`}>
      <div className="lite-body">
        {mobileMenuOpen && (
          <div className="lite-nav-backdrop" onClick={() => setMobileMenuOpen(false)} aria-hidden="true" />
        )}

        <aside className={`lite-sidebar${mobileMenuOpen ? ' open' : ''}`} aria-label="Меню простого режима">
          <div className="lite-brand">
            <div className="lite-brand-mark">X</div>
            <div className="lite-brand-text">
              <strong>AsrX</strong>
              <span>Простой режим</span>
            </div>
            <button type="button" className="lite-mobile-close" onClick={() => setMobileMenuOpen(false)} aria-label="Закрыть меню">
              <X size={20} />
            </button>
          </div>

          <nav className="lite-nav">
            {NAV_ITEMS.map((item) => {
              const count =
                item.id === 'downloads'
                  ? downloadRows.length
                  : item.id === 'movies'
                    ? mediaRows.length
                    : 0;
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
            onOpenMusic={() => handleSelectSection('music')}
          />
        </aside>

        <main className="lite-main">
          <LiteAlertBar
            vpnState={vpnState}
            vpnLabel=""
            matrixOnline={telemetry.online}
            runningSidecars={runningSidecars}
            isTauri={isTauri}
            downloadRows={downloadRows}
            hasTvSession={Boolean(dlnaSession)}
            events={events}
            dismissedKey={dismissedAlert}
            onDismiss={setDismissedAlert}
            onToggleVpn={() => {
              logUiAction('Лайт-режим', 'ok', 'Переключение VPN', vpnState === 'on' ? 'Выключение' : 'Включение');
              onToggleAwg();
            }}
            onRestartMatrix={() => {
              logUiAction('Лайт-режим', 'ok', 'Запуск сервиса просмотра', 'Запрос из баннера Лайт-режима');
              onRestartMatrix();
            }}
            onOpenDownloads={() => handleSelectSection('downloads')}
            onOpenTvPicker={() => handleOpenCast(null)}
          />

          {showTopPicks && (
            <div className="lite-top-picks" role="region" aria-label="Подборки и топы">
              {(section === 'movies' || section === 'search') &&
                LITE_MOVIE_CHIPS.map((c) => (
                  <button
                    key={c.id}
                    type="button"
                    className={`lite-chip${movieChip === c.id ? ' active' : ''}`}
                    onClick={() => handleMovieChipClick(c.id)}
                  >
                    {c.label}
                  </button>
                ))}
              {section === 'music' &&
                LITE_MUSIC_PRESETS.map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    className={`lite-chip${feeds.musicPreset === p.id ? ' active' : ''}`}
                    onClick={() => void feeds.loadMusicPreset(p)}
                  >
                    {p.label}
                  </button>
                ))}
              {section === 'clips' &&
                LITE_CLIP_PRESETS.map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    className={`lite-chip${feeds.clipPreset === p.id ? ' active' : ''}`}
                    onClick={() => void feeds.loadClipsPreset(p)}
                  >
                    {p.label}
                  </button>
                ))}
            </div>
          )}

          {section !== 'settings' && (
            <header className="lite-topbar">
              <form className="lite-search-row" onSubmit={handleSearchSubmit}>
                <button type="button" className="lite-menu-toggle" onClick={() => setMobileMenuOpen(true)} aria-label="Открыть меню">
                  <Menu size={22} />
                </button>
                <div className="lite-search-wrap">
                  <Search size={20} className="lite-search-ico" />
                  <input
                    type="search"
                    className="lite-search-input"
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                    placeholder={
                      section === 'music'
                        ? 'Найти песню или исполнителя…'
                        : section === 'clips'
                          ? 'Найти видеоклип, концерт или исполнителя…'
                          : section === 'downloads'
                            ? 'Фильтр среди скачанных фильмов…'
                            : 'Найти фильм или сериал…'
                    }
                    aria-label="Поиск"
                  />
                </div>
                {section !== 'downloads' && (
                  <button type="submit" className="lite-btn lite-btn-play lite-search-btn">
                    Найти
                  </button>
                )}
              </form>
            </header>
          )}

          {section === 'settings' && (
            <div className="lite-list-scroll">
              <div className="lite-settings-head-row">
                <button type="button" className="lite-menu-toggle" onClick={() => setMobileMenuOpen(true)} aria-label="Открыть меню">
                  <Menu size={22} />
                </button>
                <h1 className="lite-section-title">Настройки простого режима</h1>
              </div>
              <LiteSettingsPanel
                scale={scale}
                vpnState={vpnState}
                onChangeScale={handleScaleChange}
                onToggleVpn={onToggleAwg}
                onOpenFullSettings={onOpenFullSettings}
                onToast={onToast}
              />
            </div>
          )}

          {section === 'music' && (
            <LiteMusicView
              tracks={feeds.musicTracks}
              busy={feeds.musicBusy}
              error={feeds.musicError}
              searchQuery={query}
              humPlayer={humPlayer}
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
              busy={feeds.clipsBusy}
              error={feeds.clipsError}
              searchQuery={query}
              onPlayClip={(clip, task) => void feeds.handlePlayClip(clip, task)}
              onCastClip={(clip, task) => void feeds.handleCastClip(clip, task)}
              onDownloadClip={(clip) => void feeds.handleDownloadClip(clip)}
              onRefresh={() => {
                const p = LITE_CLIP_PRESETS.find((x) => x.id === feeds.clipPreset) || LITE_CLIP_PRESETS[0];
                void feeds.loadClipsPreset(p);
              }}
            />
          )}

          {(section === 'movies' || section === 'search' || section === 'downloads') && (
            <LiteMediaTable
              rows={visibleVideoRows}
              isDownloadView={section === 'downloads'}
              defaultSortKey={section === 'downloads' ? 'progress' : 'seeds'}
              emptyText={
                section === 'search' && searchBusy
                  ? 'Ищем фильмы и сериалы…'
                  : section === 'search'
                    ? 'Введите название фильма сверху или нажмите «Топ 24ч».'
                    : section === 'downloads'
                      ? 'Здесь появятся фильмы, которые вы нажмёте «Скачать».'
                      : 'По этому фильтру пока ничего нет.'
              }
              emptyActionLabel={section === 'downloads' ? 'Перейти к фильмам' : undefined}
              onEmptyAction={section === 'downloads' ? () => handleSelectSection('movies') : undefined}
              getRowPlayState={getRowPlayState}
              onOpenDetails={(r) => {
                setDetailsRow(r);
                logUiAction('Лайт-режим', 'ok', 'Открыта карточка фильма', r.title);
              }}
              onPlayRow={handlePlayOrOpen}
              onTrailer={handleTrailer}
              onCastToTv={(r) => handleOpenCast(r)}
              onDownload={handleDownload}
              onToggleDownloadPause={(r) => onRowAction('act_seed', r)}
              onRevealFolder={(r) => onRowAction('act_reveal', r)}
              onDeleteDownload={(r) => onRowAction('act_delete_disk', r)}
            />
          )}
        </main>
      </div>

      {bottomBar}

      {detailsRow && (
        <LiteSeriesModal
          row={detailsRow}
          onClose={() => setDetailsRow(null)}
          onPlayEpisode={(r, epIdx) => {
            logUiAction('Лайт-режим', 'ok', `Запуск серии #${epIdx}`, r.title);
            onPlayRow(r, epIdx);
          }}
          onTrailer={handleTrailer}
          onCastToTv={(r) => handleOpenCast(r)}
          onDownload={handleDownload}
        />
      )}

      {castModalOpen && (
        <LiteCastModal
          row={castRow}
          isTauri={isTauri}
          onClose={() => setCastModalOpen(false)}
          onCastToTv={onCastToTv}
          onToast={onToast}
        />
      )}
    </div>
  );
};
