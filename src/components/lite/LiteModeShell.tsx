import React, { useMemo, useState } from 'react';
import {
  Film,
  Search,
  Music,
  Download,
  Settings,
  Menu,
  X,
} from 'lucide-react';
import type { ActivityEvent, LiveTelemetry, MediaRow } from '../../types/argus';
import type { DlnaRemoteSession } from '../../api/parityBridge';
import { logUiAction } from '../../utils/activityLogger';
import { deriveLiteVpnState, LiteAlertBar } from './LiteAlertBar';
import { LiteMediaRow } from './LiteMediaRow';
import { LiteSeriesModal } from './LiteSeriesModal';
import { LiteCastModal } from './LiteCastModal';
import { LiteMusicView, type LiteMusicDeckProps } from './LiteMusicView';
import { LiteSettingsPanel, type LiteScaleId } from './LiteSettingsPanel';

type LiteSection = 'movies' | 'search' | 'music' | 'downloads' | 'settings';
type LiteChip = 'all' | 'movie' | 'series' | 'animation' | '4k';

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
  musicRows: MediaRow[];
  musicBusy: boolean;
  downloadRows: MediaRow[];
  events: ActivityEvent[];
  dlnaSession: DlnaRemoteSession | null;
  deck: LiteMusicDeckProps;
  getRowPlayState: (row: MediaRow) => 'playing' | 'paused' | 'idle';
  onPlayRow: (row: MediaRow, fileIndex?: number) => void;
  onRowAction: (actionId: string, row: MediaRow) => void;
  onCastToTv: (row: MediaRow, preferredControlUrl?: string) => void;
  onRunSearch: (query: string) => void;
  onRefreshMusic: () => void;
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
  { id: 'downloads', label: 'Загрузки', icon: <Download size={20} /> },
  { id: 'settings', label: 'Настройки', icon: <Settings size={20} /> },
];

const CHIPS: { id: LiteChip; label: string }[] = [
  { id: 'all', label: 'Все' },
  { id: 'movie', label: 'Фильмы' },
  { id: 'series', label: 'Сериалы' },
  { id: 'animation', label: 'Мультфильмы' },
  { id: '4k', label: '4K' },
];

const ANIMATION_RE = /мульт|анимац|animation|cartoon|anime|аниме|pixar|disney|dreamworks/i;

export const LiteModeShell: React.FC<LiteModeShellProps> = ({
  isTauri,
  telemetry,
  runningSidecars,
  mediaRows,
  searchRows,
  searchBusy,
  musicRows,
  musicBusy,
  downloadRows,
  events,
  dlnaSession,
  deck,
  getRowPlayState,
  onPlayRow,
  onRowAction,
  onCastToTv,
  onRunSearch,
  onRefreshMusic,
  onToggleAwg,
  onRestartMatrix,
  onOpenFullSettings,
  onToast,
  bottomBar,
}) => {
  const [section, setSection] = useState<LiteSection>('movies');
  const [scale, setScale] = useState<LiteScaleId>(() => readLiteScale());
  const [chip, setChip] = useState<LiteChip>('all');
  const [query, setQuery] = useState('');
  const [dismissedAlert, setDismissedAlert] = useState<string | null>(null);
  const [seriesRow, setSeriesRow] = useState<MediaRow | null>(null);
  const [castRow, setCastRow] = useState<MediaRow | null>(null);
  const [castModalOpen, setCastModalOpen] = useState(false);
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);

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
    setChip('all');
    if (next === 'music' && musicRows.length === 0) {
      onRefreshMusic();
    }
    logUiAction('Лайт-режим', 'ok', 'Переход в раздел', next);
  };

  const handlePlayOrOpen = (row: MediaRow) => {
    const isSeries =
      section !== 'downloads' &&
      (row.type === 'Сериал' || (row.files && row.files.length > 1));
    if (isSeries) {
      setSeriesRow(row);
      logUiAction('Лайт-режим', 'ok', 'Открыт выбор серий', row.title);
      return;
    }
    logUiAction('Лайт-режим', 'ok', 'Нажато Смотреть/Пауза', row.title);
    onPlayRow(row, 1);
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
        if (chip === 'movie' && r.type !== 'Фильм') return false;
        if (chip === 'series' && r.type !== 'Сериал') return false;
        if (chip === 'animation') {
          const hay = `${r.title} ${r.raw_name || ''} ${r.description || ''}`;
          if (!ANIMATION_RE.test(hay)) return false;
        }
        if (chip === '4k') {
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
  }, [section, mediaRows, searchRows, downloadRows, chip, query]);

  const handleSearchSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = query.trim();
    if (!trimmed) return;
    if (section !== 'search' && section !== 'music') {
      setSection('search');
    }
    if (section !== 'music') {
      logUiAction('Лайт-режим', 'ok', 'Поиск в Лайт-режиме', trimmed);
      onRunSearch(trimmed);
    }
  };

  return (
    <div className={`lite-shell lite-scale-${scale}`}>
      <div className="lite-body">
        {mobileMenuOpen && (
          <div
            className="lite-nav-backdrop"
            onClick={() => setMobileMenuOpen(false)}
            aria-hidden="true"
          />
        )}

        <aside className={`lite-sidebar${mobileMenuOpen ? ' open' : ''}`} aria-label="Меню простого режима">
          <div className="lite-brand">
            <div className="lite-brand-mark">X</div>
            <div className="lite-brand-text">
              <strong>AsrX</strong>
              <span>Простой режим</span>
            </div>
            <button
              type="button"
              className="lite-mobile-close"
              onClick={() => setMobileMenuOpen(false)}
              aria-label="Закрыть меню"
            >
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
        </aside>

        <main className="lite-main">
          <LiteAlertBar
            vpnState={vpnState}
            vpnLabel=""
            matrixOnline={telemetry.online}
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

          {section !== 'settings' && (
            <header className="lite-topbar">
              <form className="lite-search-row" onSubmit={handleSearchSubmit}>
                <button
                  type="button"
                  className="lite-menu-toggle"
                  onClick={() => setMobileMenuOpen(true)}
                  aria-label="Открыть меню"
                >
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
                        : section === 'downloads'
                          ? 'Фильтр среди скачанных фильмов…'
                          : 'Найти фильм или сериал…'
                    }
                    aria-label="Поиск"
                  />
                </div>
                {section !== 'downloads' && section !== 'music' && (
                  <button type="submit" className="lite-btn lite-btn-play lite-search-btn">
                    Найти
                  </button>
                )}
              </form>

              {(section === 'movies' || section === 'search') && (
                <div className="lite-chips">
                  {CHIPS.map((c) => (
                    <button
                      key={c.id}
                      type="button"
                      className={`lite-chip${chip === c.id ? ' active' : ''}`}
                      onClick={() => setChip(c.id)}
                    >
                      {c.label}
                    </button>
                  ))}
                </div>
              )}
            </header>
          )}

          {section === 'settings' && (
            <div className="lite-list-scroll">
              <div className="lite-settings-head-row">
                <button
                  type="button"
                  className="lite-menu-toggle"
                  onClick={() => setMobileMenuOpen(true)}
                  aria-label="Открыть меню"
                >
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
              rows={musicRows}
              busy={musicBusy}
              searchQuery={query}
              deck={deck}
              onPlayTrack={(track) => {
                logUiAction('Лайт-режим', 'ok', 'Нажато Слушать', track.title);
                onPlayRow(track, 1);
              }}
              onRefresh={onRefreshMusic}
            />
          )}

          {(section === 'movies' || section === 'search' || section === 'downloads') && (
            <div className="lite-list-scroll">
              {section === 'search' && searchBusy && visibleVideoRows.length === 0 ? (
                <div className="lite-empty">Ищем фильмы и сериалы…</div>
              ) : visibleVideoRows.length === 0 ? (
                <div className="lite-empty">
                  {section === 'search'
                    ? 'Введите название фильма сверху и нажмите «Найти».'
                    : section === 'downloads'
                      ? 'Здесь появятся фильмы, которые вы нажмёте «Скачать».'
                      : 'По этому фильтру пока ничего нет.'}
                </div>
              ) : (
                visibleVideoRows.map((row) => (
                  <LiteMediaRow
                    key={row.id}
                    row={row}
                    playState={getRowPlayState(row)}
                    isDownloadItem={section === 'downloads'}
                    onPlayOrOpen={handlePlayOrOpen}
                    onCastToTv={(r) => handleOpenCast(r)}
                    onDownload={handleDownload}
                    onToggleDownloadPause={(r) => onRowAction('act_seed', r)}
                    onRevealFolder={(r) => onRowAction('act_reveal', r)}
                    onDeleteDownload={(r) => onRowAction('act_delete_disk', r)}
                  />
                ))
              )}
            </div>
          )}
        </main>
      </div>

      {bottomBar}

      {seriesRow && (
        <LiteSeriesModal
          row={seriesRow}
          onClose={() => setSeriesRow(null)}
          onPlayEpisode={(r, epIdx) => {
            logUiAction('Лайт-режим', 'ok', `Запуск серии #${epIdx}`, r.title);
            onPlayRow(r, epIdx);
          }}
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
