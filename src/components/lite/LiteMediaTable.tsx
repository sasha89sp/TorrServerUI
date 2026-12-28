import React, { useMemo, useState } from 'react';
import {
  Play,
  Pause,
  Tv,
  Download,
  Clapperboard,
  Trash2,
  FolderOpen,
  ArrowUpDown,
  ArrowUp,
  ArrowDown,
} from 'lucide-react';
import type { MediaRow } from '../../types/argus';
import { LitePoster } from './LitePoster';

type SortKey = 'title' | 'rating' | 'quality' | 'size' | 'seeds' | 'progress';
type SortDir = 'asc' | 'desc';

interface LiteMediaTableProps {
  rows: MediaRow[];
  isDownloadView?: boolean;
  defaultSortKey?: SortKey;
  emptyText: string;
  emptyActionLabel?: string;
  onEmptyAction?: () => void;
  getRowPlayState: (row: MediaRow) => 'playing' | 'paused' | 'idle';
  onOpenDetails: (row: MediaRow) => void;
  onPlayRow: (row: MediaRow) => void;
  onTrailer: (row: MediaRow) => void;
  onCastToTv: (row: MediaRow) => void;
  onDownload: (row: MediaRow) => void;
  onToggleDownloadPause: (row: MediaRow) => void;
  onRevealFolder: (row: MediaRow) => void;
  onDeleteDownload: (row: MediaRow) => void;
}

function fmtSize(sizeGb: number): string {
  if (!Number.isFinite(sizeGb) || sizeGb <= 0) return '—';
  return sizeGb < 1 ? `${Math.round(sizeGb * 1024)} МБ` : `${sizeGb.toFixed(1)} ГБ`;
}

function qualityScore(row: MediaRow): number {
  const s = `${row.quality || ''} ${row.hdr || ''} ${row.raw_name || ''}`.toUpperCase();
  if (s.includes('2160') || s.includes('4K')) return 40 + (s.includes('HDR') || s.includes('DV') ? 5 : 0);
  if (s.includes('1080')) return 20;
  if (s.includes('720')) return 10;
  return 0;
}

function ratingScore(row: MediaRow): number {
  if (row.kp && row.kp > 0) return row.kp;
  if (row.imdb && row.imdb > 0) return row.imdb;
  return 0;
}

function formatQuality(row: MediaRow): string {
  const parts = [row.quality, row.hdr && row.hdr !== 'SDR' ? row.hdr : '']
    .map((x) => (x || '').trim())
    .filter((x) => x && x !== '—' && x !== '-');
  return parts.join(' ') || '—';
}

export const LiteMediaTable: React.FC<LiteMediaTableProps> = ({
  rows,
  isDownloadView = false,
  defaultSortKey = 'seeds',
  emptyText,
  emptyActionLabel,
  onEmptyAction,
  getRowPlayState,
  onOpenDetails,
  onPlayRow,
  onTrailer,
  onCastToTv,
  onDownload,
  onToggleDownloadPause,
  onRevealFolder,
  onDeleteDownload,
}) => {
  const [sortKey, setSortKey] = useState<SortKey>(isDownloadView ? 'progress' : defaultSortKey);
  const [sortDir, setSortDir] = useState<SortDir>(sortKey === 'title' ? 'asc' : 'desc');

  const toggleSort = (next: SortKey) => {
    if (sortKey === next) {
      setSortDir((d) => (d === 'asc' ? 'desc' : 'asc'));
    } else {
      setSortKey(next);
      setSortDir(next === 'title' ? 'asc' : 'desc');
    }
  };

  const sorted = useMemo(() => {
    const copy = [...rows];
    const mult = sortDir === 'asc' ? 1 : -1;
    copy.sort((a, b) => {
      switch (sortKey) {
        case 'title':
          return (a.title || '').localeCompare(b.title || '', 'ru') * mult;
        case 'rating':
          return (ratingScore(a) - ratingScore(b)) * mult;
        case 'quality':
          return (qualityScore(a) - qualityScore(b)) * mult;
        case 'size':
          return ((a.size_gb || 0) - (b.size_gb || 0)) * mult;
        case 'seeds':
          return ((a.seeds || 0) - (b.seeds || 0)) * mult;
        case 'progress':
          return ((a.progress || 0) - (b.progress || 0)) * mult;
        default:
          return 0;
      }
    });
    return copy;
  }, [rows, sortKey, sortDir]);

  const SortIcon = ({ col }: { col: SortKey }) =>
    sortKey !== col ? <ArrowUpDown size={14} opacity={0.5} /> : sortDir === 'asc' ? <ArrowUp size={14} /> : <ArrowDown size={14} />;

  if (sorted.length === 0) {
    return (
      <div className="lite-empty">
        <p>{emptyText}</p>
        {emptyActionLabel && onEmptyAction && (
          <button type="button" className="lite-btn lite-btn-play lite-btn-lg" onClick={onEmptyAction}>
            {emptyActionLabel}
          </button>
        )}
      </div>
    );
  }

  return (
    <div className="lite-table-wrap">
      <table className="lite-table">
        <thead>
          <tr>
            <th className="col-title">
              <button type="button" className={`lite-th-btn${sortKey === 'title' ? ' active' : ''}`} onClick={() => toggleSort('title')}>
                <span>Название</span>
                <SortIcon col="title" />
              </button>
            </th>
            {!isDownloadView ? (
              <>
                <th className="col-rating">
                  <button type="button" className={`lite-th-btn${sortKey === 'rating' ? ' active' : ''}`} onClick={() => toggleSort('rating')}>
                    <span>Рейтинг</span>
                    <SortIcon col="rating" />
                  </button>
                </th>
                <th className="col-quality">
                  <button type="button" className={`lite-th-btn${sortKey === 'quality' ? ' active' : ''}`} onClick={() => toggleSort('quality')}>
                    <span>Качество</span>
                    <SortIcon col="quality" />
                  </button>
                </th>
                <th className="col-size">
                  <button type="button" className={`lite-th-btn${sortKey === 'size' ? ' active' : ''}`} onClick={() => toggleSort('size')}>
                    <span>Размер</span>
                    <SortIcon col="size" />
                  </button>
                </th>
                <th className="col-seeds">
                  <button type="button" className={`lite-th-btn${sortKey === 'seeds' ? ' active' : ''}`} onClick={() => toggleSort('seeds')}>
                    <span>Сиды</span>
                    <SortIcon col="seeds" />
                  </button>
                </th>
              </>
            ) : (
              <>
                <th className="col-size">
                  <button type="button" className={`lite-th-btn${sortKey === 'size' ? ' active' : ''}`} onClick={() => toggleSort('size')}>
                    <span>Размер</span>
                    <SortIcon col="size" />
                  </button>
                </th>
                <th className="col-progress">
                  <button type="button" className={`lite-th-btn${sortKey === 'progress' ? ' active' : ''}`} onClick={() => toggleSort('progress')}>
                    <span>Прогресс</span>
                    <SortIcon col="progress" />
                  </button>
                </th>
              </>
            )}
            <th className="col-actions">Действия</th>
          </tr>
        </thead>
        <tbody>
          {sorted.map((row) => {
            const isSeries = !isDownloadView && (row.type === 'Сериал' || (row.files && row.files.length > 1));
            const playState = getRowPlayState(row);
            const isPlaying = playState === 'playing';
            const pct = Math.max(0, Math.min(100, Math.round(row.progress || 0)));
            const isDone = pct >= 100;
            const isPausedDl = row.status === 'Пауза';
            const seeds = row.seeds || 0;
            const seedsCls = seeds >= 50 ? 'fast' : seeds >= 10 ? 'medium' : 'low';

            return (
              <tr
                key={row.id}
                className={isPlaying ? 'is-playing' : undefined}
                onClick={() => onOpenDetails(row)}
              >
                <td className="col-title">
                  <div className="lite-cell-media">
                    <LitePoster posterUrl={row.poster_url} imdbId={row.imdb_id} title={row.title} tint={row.poster_tint} size="row" />
                    <div className="lite-cell-text">
                      <div className="lite-row-title-line">
                        <span className="lite-row-title">{row.title}</span>
                        {row.year > 1900 && <span className="lite-row-year">{row.year}</span>}
                        {isSeries && <span className="lite-badge lite-badge-series">Сериал</span>}
                      </div>
                      {row.description && (
                        <span className="lite-cell-desc">{row.description}</span>
                      )}
                    </div>
                  </div>
                </td>

                {!isDownloadView ? (
                  <>
                    <td className="col-rating">
                      <div className="lite-stack-badges">
                        {row.kp != null && row.kp > 0 && <span className="lite-badge lite-badge-kp">КП {row.kp.toFixed(1)}</span>}
                        {row.imdb != null && row.imdb > 0 && <span className="lite-badge lite-badge-imdb">IMDb {row.imdb.toFixed(1)}</span>}
                        {!row.kp && !row.imdb && <span className="lite-muted-val">—</span>}
                      </div>
                    </td>
                    <td className="col-quality">
                      <span className="lite-badge lite-badge-quality">{formatQuality(row)}</span>
                    </td>
                    <td className="col-size">
                      <span className="lite-val-bold">{fmtSize(row.size_gb)}</span>
                    </td>
                    <td className="col-seeds">
                      {seeds > 0 ? (
                        <span className={`lite-seeds ${seedsCls}`}>
                          <span className="lite-seeds-dot" />
                          {seeds}
                        </span>
                      ) : (
                        <span className="lite-muted-val">—</span>
                      )}
                    </td>
                  </>
                ) : (
                  <>
                    <td className="col-size">
                      <span className="lite-val-bold">{fmtSize(row.size_gb)}</span>
                    </td>
                    <td className="col-progress">
                      <div className="lite-dl-cell">
                        <span className={`lite-badge ${isDone ? 'lite-badge-done' : 'lite-badge-size'}`}>
                          {isDone ? 'Готово к просмотру' : isPausedDl ? `Пауза · ${pct}%` : `Загрузка · ${pct}%`}
                          {row.speed_dl_mb > 0.05 ? ` · ${row.speed_dl_mb.toFixed(1)} МБ/с` : ''}
                        </span>
                        <div className="lite-dl-progress">
                          <div className="lite-dl-progress-fill" style={{ width: `${pct}%` }} />
                        </div>
                      </div>
                    </td>
                  </>
                )}

                <td className="col-actions" onClick={(e) => e.stopPropagation()}>
                  <div className="lite-row-actions">
                    <button
                      type="button"
                      className={`lite-btn lite-btn-play${isPlaying ? ' active' : ''}`}
                      onClick={() => onPlayRow(row)}
                    >
                      {isPlaying ? <Pause size={16} /> : <Play size={16} />}
                      <span>{isPlaying ? 'Пауза' : isSeries ? 'Серии' : 'Смотреть'}</span>
                    </button>
                    {!isDownloadView && (
                      <button
                        type="button"
                        className="lite-btn lite-btn-dl"
                        onClick={() => onTrailer(row)}
                        title="Смотреть трейлер"
                      >
                        <Clapperboard size={16} />
                        <span>Трейлер</span>
                      </button>
                    )}
                    <button
                      type="button"
                      className="lite-btn lite-btn-tv"
                      onClick={() => onCastToTv(row)}
                      title="Передать на телевизор"
                    >
                      <Tv size={16} />
                      <span>На ТВ</span>
                    </button>
                    {!isDownloadView ? (
                      <button
                        type="button"
                        className="lite-btn lite-btn-dl"
                        onClick={() => onDownload(row)}
                        title="Скачать оффлайн"
                      >
                        <Download size={16} />
                        <span>Скачать</span>
                      </button>
                    ) : (
                      <>
                        {!isDone && (
                          <button
                            type="button"
                            className="lite-btn lite-btn-dl"
                            onClick={() => onToggleDownloadPause(row)}
                          >
                            {isPausedDl ? <Play size={15} /> : <Pause size={15} />}
                            <span>{isPausedDl ? 'Дальше' : 'Пауза'}</span>
                          </button>
                        )}
                        <button
                          type="button"
                          className="lite-btn lite-btn-icon"
                          onClick={() => onRevealFolder(row)}
                          title="Открыть папку"
                          aria-label="Открыть папку"
                        >
                          <FolderOpen size={16} />
                        </button>
                        <button
                          type="button"
                          className="lite-btn lite-btn-icon danger"
                          onClick={() => onDeleteDownload(row)}
                          title="Удалить"
                          aria-label="Удалить загрузку"
                        >
                          <Trash2 size={16} />
                        </button>
                      </>
                    )}
                  </div>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
};
