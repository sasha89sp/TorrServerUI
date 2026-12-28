import React, { useMemo, useState } from 'react';
import {
  Play,
  Pause,
  Tv,
  Download,
  Clapperboard,
  Trash2,
  FolderOpen,
  ChevronDown,
  ChevronUp,
  ArrowUpDown,
  ArrowUp,
  ArrowDown,
  GripVertical,
} from 'lucide-react';
import type { MediaRow } from '../../types/argus';
import type { LiteColumnDef } from './liteColumnConfig';
import { cleanEpisodeLabel } from './litePresets';
import { LitePoster } from './LitePoster';
import { useLiteColDrag } from './useLiteColDrag';

type SortKey = 'title' | 'rating' | 'quality' | 'size' | 'seeds' | 'progress';
type SortDir = 'asc' | 'desc';

export interface LiteMediaTableProps {
  rows: MediaRow[];
  columns: LiteColumnDef[];
  isDownloadView?: boolean;
  isTorrentSearchInDownloads?: boolean;
  defaultSortKey?: SortKey;
  emptyText: string;
  emptyActionLabel?: string;
  onEmptyAction?: () => void;
  onReorderColumn: (fromId: string, toId: string) => void;
  getRowPlayState: (row: MediaRow) => 'playing' | 'paused' | 'idle';
  onPlayRow: (row: MediaRow, fileIndex?: number) => void;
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
  return row.kp && row.kp > 0 ? row.kp : row.imdb && row.imdb > 0 ? row.imdb : 0;
}

function formatQuality(row: MediaRow): string {
  return [row.quality, row.hdr && row.hdr !== 'SDR' ? row.hdr : '']
    .map((x) => (x || '').trim())
    .filter((x) => x && x !== '—' && x !== '-')
    .join(' ') || '—';
}

function getEpisodeFiles(row: MediaRow): string[] {
  const files = (row.files || []).filter(Boolean);
  const video = files.filter((f) => /\.(mkv|mp4|avi|mov|m4v|webm|ts)$/i.test(f));
  return video.length > 0 ? video : files;
}

export const LiteMediaTable: React.FC<LiteMediaTableProps> = ({
  rows,
  columns,
  isDownloadView = false,
  isTorrentSearchInDownloads = false,
  defaultSortKey = 'seeds',
  emptyText,
  emptyActionLabel,
  onEmptyAction,
  onReorderColumn,
  getRowPlayState,
  onPlayRow,
  onTrailer,
  onCastToTv,
  onDownload,
  onToggleDownloadPause,
  onRevealFolder,
  onDeleteDownload,
}) => {
  const [sortKey, setSortKey] = useState<SortKey>(defaultSortKey);
  const [sortDir, setSortDir] = useState<SortDir>(defaultSortKey === 'title' ? 'asc' : 'desc');
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const { overColId, getHeaderDragProps } = useLiteColDrag(onReorderColumn);

  const visibleCols = useMemo(() => columns.filter((c) => c.visible || c.locked), [columns]);
  const useTwoRowCard = !isDownloadView;

  const toggleSort = (next: SortKey) => {
    if (sortKey === next) setSortDir((d) => (d === 'asc' ? 'desc' : 'asc'));
    else {
      setSortKey(next);
      setSortDir(next === 'title' ? 'asc' : 'desc');
    }
  };

  const sorted = useMemo(() => {
    const mult = sortDir === 'asc' ? 1 : -1;
    return [...rows].sort((a, b) => {
      switch (sortKey) {
        case 'title': return (a.title || '').localeCompare(b.title || '', 'ru') * mult;
        case 'rating': return (ratingScore(a) - ratingScore(b)) * mult;
        case 'quality': return (qualityScore(a) - qualityScore(b)) * mult;
        case 'size': return ((a.size_gb || 0) - (b.size_gb || 0)) * mult;
        case 'seeds': return ((a.seeds || 0) - (b.seeds || 0)) * mult;
        case 'progress':
          return isTorrentSearchInDownloads
            ? ((a.seeds || 0) - (b.seeds || 0)) * mult
            : ((a.progress || 0) - (b.progress || 0)) * mult;
        default: return 0;
      }
    });
  }, [rows, sortKey, sortDir, isTorrentSearchInDownloads]);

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

  const renderCell = (col: LiteColumnDef, row: MediaRow) => {
    const epFiles = getEpisodeFiles(row);
    const isSeries = !isDownloadView && (row.type === 'Сериал' || epFiles.length > 1);
    const isExpanded = expandedId === row.id;
    const isPlaying = getRowPlayState(row) === 'playing';
    const pct = Math.max(0, Math.min(100, Math.round(row.progress || 0)));
    const isDone = pct >= 100;
    const isPausedDl = row.status === 'Пауза';
    const isClipItem = row.source === 'LibreGet';
    const seeds = row.seeds || 0;
    const seedsCls = seeds >= 50 ? 'fast' : seeds >= 10 ? 'medium' : 'low';
    const resumeText = (row.resume || '').trim();

    switch (col.id) {
      case 'title':
        if (useTwoRowCard) {
          return (
            <td key={col.id} className={`${col.className} is-card-top`}>
              <div className="lite-row-title-line is-nowrap">
                <span className="lite-row-title">{row.title}</span>
                {row.year > 1900 && <span className="lite-row-year">{row.year}</span>}
                {isSeries && <span className="lite-badge lite-badge-series">Сериал</span>}
                {resumeText && resumeText !== '—' && (
                  <span className="lite-badge lite-badge-resume">Продолжить: {resumeText}</span>
                )}
                {row.watched && (!resumeText || resumeText === '—') && (
                  <span className="lite-badge lite-badge-done">Досмотрено</span>
                )}
              </div>
            </td>
          );
        }
        return (
          <td key={col.id} className={col.className}>
            <div className="lite-cell-media">
              <LitePoster
                posterUrl={row.poster_url}
                imdbId={row.imdb_id}
                title={row.title}
                tint={row.poster_tint}
                size={isClipItem ? 'clip' : 'row'}
              />
              <div className="lite-cell-text">
                <div className="lite-row-title-line">
                  <span className="lite-row-title">{row.title}</span>
                  {row.year > 1900 && <span className="lite-row-year">{row.year}</span>}
                  {!isTorrentSearchInDownloads && (
                    <span className="lite-badge lite-badge-size">
                      {isClipItem ? 'Клип' : row.type === 'Сериал' ? 'Сериал' : 'Файл'}
                    </span>
                  )}
                </div>
                {row.description?.trim() && (
                  <p className="lite-cell-desc">{row.description}</p>
                )}
              </div>
            </div>
          </td>
        );
      case 'rating':
        return (
          <td key={col.id} className={col.className}>
            <div className={useTwoRowCard ? 'lite-inline-badges' : 'lite-stack-badges'}>
              {row.kp != null && row.kp > 0 && <span className="lite-badge lite-badge-kp">КП {row.kp.toFixed(1)}</span>}
              {row.imdb != null && row.imdb > 0 && <span className="lite-badge lite-badge-imdb">IMDb {row.imdb.toFixed(1)}</span>}
              {!row.kp && !row.imdb && <span className="lite-muted-val">—</span>}
            </div>
          </td>
        );
      case 'quality':
        return (
          <td key={col.id} className={col.className}>
            <span className="lite-badge lite-badge-quality">{formatQuality(row)}</span>
          </td>
        );
      case 'size':
        return (
          <td key={col.id} className={col.className}>
            <span className="lite-val-bold">{fmtSize(row.size_gb)}</span>
          </td>
        );
      case 'seeds':
        return (
          <td key={col.id} className={col.className}>
            {seeds > 0 ? (
              <span className={`lite-seeds ${seedsCls}`}><span className="lite-seeds-dot" />{seeds}</span>
            ) : <span className="lite-muted-val">—</span>}
          </td>
        );
      case 'progress':
        if (isTorrentSearchInDownloads) {
          return (
            <td key={col.id} className={col.className}>
              {seeds > 0 ? (
                <span className={`lite-seeds ${seedsCls}`}><span className="lite-seeds-dot" />{seeds} сидов</span>
              ) : <span className="lite-muted-val">Торрент</span>}
            </td>
          );
        }
        return (
          <td key={col.id} className={col.className}>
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
        );
      case 'actions':
        if (isTorrentSearchInDownloads) {
          return (
            <td key={col.id} className={col.className}>
              <div className="lite-actions-grid cols-4">
                <button type="button" className="lite-btn lite-btn-play" onClick={() => onPlayRow(row, 1)}>
                  <Play size={15} /><span>Открыть</span>
                </button>
                <button type="button" className="lite-btn lite-btn-dl" onClick={() => onTrailer(row)}>
                  <Clapperboard size={15} /><span>Трейлер</span>
                </button>
                <button type="button" className="lite-btn lite-btn-tv" onClick={() => onCastToTv(row)}>
                  <Tv size={15} /><span>На ТВ</span>
                </button>
                <button type="button" className="lite-btn lite-btn-dl" onClick={() => onDownload(row)}>
                  <Download size={15} /><span>Скачать</span>
                </button>
              </div>
            </td>
          );
        }
        if (isDownloadView) {
          return (
            <td key={col.id} className={col.className}>
              <div className="lite-actions-grid cols-dl">
                <button type="button" className={`lite-btn lite-btn-play${isPlaying ? ' active' : ''}`} onClick={() => onPlayRow(row, 1)}>
                  {isPlaying ? <Pause size={15} /> : <Play size={15} />}
                  <span>{isPlaying ? 'Пауза' : 'Смотреть'}</span>
                </button>
                <button type="button" className="lite-btn lite-btn-tv" onClick={() => onCastToTv(row)}>
                  <Tv size={15} /><span>На ТВ</span>
                </button>
                {!isDone && !isClipItem ? (
                  <button type="button" className="lite-btn lite-btn-dl" onClick={() => onToggleDownloadPause(row)}>
                    {isPausedDl ? <Play size={14} /> : <Pause size={14} />}
                    <span>{isPausedDl ? 'Дальше' : 'Пауза'}</span>
                  </button>
                ) : (
                  <span className="lite-action-spacer" aria-hidden="true" />
                )}
                <button type="button" className="lite-btn lite-btn-icon" onClick={() => onRevealFolder(row)} title="Открыть папку" aria-label="Открыть папку">
                  <FolderOpen size={16} />
                </button>
                <button type="button" className="lite-btn lite-btn-icon danger" onClick={() => onDeleteDownload(row)} title="Удалить" aria-label="Удалить загрузку">
                  <Trash2 size={16} />
                </button>
              </div>
            </td>
          );
        }
        return (
          <td key={col.id} className={col.className}>
            <div className="lite-actions-grid cols-4">
              {isSeries ? (
                <button type="button" className={`lite-btn lite-btn-play${isExpanded ? ' active' : ''}`} onClick={() => setExpandedId(isExpanded ? null : row.id)}>
                  {isExpanded ? <ChevronUp size={16} /> : <ChevronDown size={16} />}
                  <span>Серии</span>
                </button>
              ) : (
                <button type="button" className={`lite-btn lite-btn-play${isPlaying ? ' active' : ''}`} onClick={() => onPlayRow(row, 1)}>
                  {isPlaying ? <Pause size={15} /> : <Play size={15} />}
                  <span>{isPlaying ? 'Пауза' : 'Смотреть'}</span>
                </button>
              )}
              <button type="button" className="lite-btn lite-btn-dl" onClick={() => onTrailer(row)} title="Смотреть трейлер">
                <Clapperboard size={15} /><span>Трейлер</span>
              </button>
              <button type="button" className="lite-btn lite-btn-tv" onClick={() => onCastToTv(row)} title="Передать на телевизор">
                <Tv size={15} /><span>На ТВ</span>
              </button>
              <button type="button" className="lite-btn lite-btn-dl" onClick={() => onDownload(row)} title="Скачать оффлайн">
                <Download size={15} /><span>Скачать</span>
              </button>
            </div>
          </td>
        );
      default:
        return <td key={col.id} className={col.className}>—</td>;
    }
  };

  return (
    <div className="lite-table-wrap">
      <table className={`lite-table${useTwoRowCard ? ' is-movie-cards' : ''}`}>
        <thead>
          <tr>
            {useTwoRowCard && <th className="col-poster-slot" aria-label="Постер" />}
            {visibleCols.map((col) => {
              const sortable = col.sortable && col.id !== 'actions';
              const sKey = col.id as SortKey;
              return (
                <th
                  key={col.id}
                  className={`${col.className}${overColId === col.id ? ' is-drag-over' : ''}`}
                  {...getHeaderDragProps(col.id)}
                >
                  <div className="lite-th-inner" title="Перетащите заголовок, чтобы поменять порядок колонок">
                    <GripVertical size={13} className="lite-th-grip" aria-hidden="true" />
                    {sortable ? (
                      <button type="button" className={`lite-th-btn${sortKey === sKey ? ' active' : ''}`} onClick={() => toggleSort(sKey)}>
                        <span>{isTorrentSearchInDownloads && col.id === 'progress' ? 'Сиды' : col.label}</span>
                        <SortIcon col={sKey} />
                      </button>
                    ) : (
                      <span>{col.label}</span>
                    )}
                  </div>
                </th>
              );
            })}
          </tr>
        </thead>
        <tbody>
          {sorted.map((row, rowIdx) => {
            const epFiles = getEpisodeFiles(row);
            const isSeries = !isDownloadView && (row.type === 'Сериал' || epFiles.length > 1);
            const isExpanded = isSeries && expandedId === row.id;
            const isPlaying = getRowPlayState(row) === 'playing';
            const resumeText = (row.resume || '').trim();
            const desc = row.description?.trim() || 'Описание пока не загружено.';

            return (
              <React.Fragment key={row.id}>
                <tr className={`${useTwoRowCard ? 'lite-movie-top-row ' : ''}${isPlaying ? 'is-playing' : ''}${isExpanded ? ' is-expanded' : ''}`}>
                  {useTwoRowCard && (
                    <td rowSpan={2} className="col-poster-slot">
                      <LitePoster
                        posterUrl={row.poster_url}
                        imdbId={row.imdb_id}
                        title={row.title}
                        tint={row.poster_tint}
                        size="row"
                        trailerAction={() => onTrailer(row)}
                      />
                    </td>
                  )}
                  {visibleCols.map((col) => renderCell(col, row))}
                </tr>
                {useTwoRowCard && (
                  <tr className={`lite-movie-desc-row${isPlaying ? ' is-playing' : ''}${isExpanded ? ' is-expanded' : ''}`}>
                    <td colSpan={visibleCols.length} className="lite-movie-desc-cell">
                      <div className="lite-movie-desc-fill">{desc}</div>
                    </td>
                  </tr>
                )}
                {isExpanded && (
                  <tr className="lite-ep-drawer-row">
                    <td colSpan={visibleCols.length + (useTwoRowCard ? 1 : 0)}>
                      <div className="lite-ep-drawer">
                        <div className="lite-ep-drawer-head">
                          <strong>Серии: {row.title}</strong>
                          {resumeText && resumeText !== '—' && (
                            <span className="lite-badge lite-badge-resume">Вы остановились: {resumeText}</span>
                          )}
                          <button type="button" className="lite-btn lite-btn-play lite-btn-sm" onClick={() => onPlayRow(row, 1)}>
                            <Play size={14} /><span>Смотреть с 1 серии</span>
                          </button>
                        </div>
                        <div className="lite-ep-grid">
                          {epFiles.slice(0, 60).map((f, idx) => (
                            <button key={`${f}-${idx}`} type="button" className="lite-ep-btn" onClick={() => onPlayRow(row, idx + 1)}>
                              <span className="lite-ep-name">{cleanEpisodeLabel(f, idx)}</span>
                              <span className="lite-ep-play"><Play size={13} /> Смотреть</span>
                            </button>
                          ))}
                        </div>
                      </div>
                    </td>
                  </tr>
                )}
                {useTwoRowCard && rowIdx < sorted.length - 1 && (
                  <tr className="lite-movie-gap-row" aria-hidden="true">
                    <td colSpan={visibleCols.length + 1} />
                  </tr>
                )}
              </React.Fragment>
            );
          })}
        </tbody>
      </table>
    </div>
  );
};
