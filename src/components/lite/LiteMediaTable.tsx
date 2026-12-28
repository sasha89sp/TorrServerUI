import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  Play,
  Pause,
  Tv,
  Download,
  Clapperboard,
  Trash2,
  FolderOpen,
  Star,
  ChevronDown,
  ChevronUp,
} from 'lucide-react';
import type { MediaRow } from '../../types/argus';
import type { LiteColumnDef } from './liteColumnConfig';
import type { LiteSortState } from './litePrefsStore';
import {
  fmtSize,
  formatLiteDescription,
  formatQuality,
  getEpisodeFiles,
  qualityScore,
  qualityTooltip,
  ratingScore,
  speedLabel,
} from './liteMediaHelpers';
import { cleanEpisodeLabel } from './litePresets';
import { LitePoster } from './LitePoster';
import { LiteTableHeaderRow } from './LiteTableHeaderRow';
import { useLiteVirtualWindow } from './useLiteVirtualWindow';
import { formatDateV2, normalizeTsMs } from '../../utils/tableCellValue';

type SortKey = 'title' | 'rating' | 'quality' | 'size' | 'seeds' | 'date' | 'progress';
type SortDir = 'asc' | 'desc';

export interface LiteMediaTableProps {
  rows: MediaRow[];
  columns: LiteColumnDef[];
  favoriteIds: string[];
  lockColumns?: boolean;
  posterZoom?: number;
  isDownloadView?: boolean;
  isTorrentSearchInDownloads?: boolean;
  defaultSortKey?: SortKey;
  initialSort?: LiteSortState;
  initialScrollTop?: number;
  emptyText: string;
  emptyActionLabel?: string;
  onEmptyAction?: () => void;
  onSortChange?: (sort: LiteSortState) => void;
  onScrollChange?: (scrollTop: number) => void;
  onVisibleRowsChange?: (rows: MediaRow[]) => void;
  onReorderColumn: (fromId: string, toId: string) => void;
  onResizeColumn: (colId: string, width: number | undefined) => void;
  onToggleColumn: (colId: string) => void;
  onToggleLockColumns: (locked: boolean) => void;
  onResetColumns: () => void;
  onToggleFavorite: (row: MediaRow) => void;
  getRowPlayState: (row: MediaRow) => 'playing' | 'paused' | 'idle';
  onPlayRow: (row: MediaRow, fileIndex?: number) => void;
  onTrailer: (row: MediaRow) => void;
  onCastToTv: (row: MediaRow) => void;
  onDownload: (row: MediaRow) => void;
  onToggleDownloadPause: (row: MediaRow) => void;
  onRevealFolder: (row: MediaRow) => void;
  onDeleteDownload: (row: MediaRow) => void;
}

export const LiteMediaTable: React.FC<LiteMediaTableProps> = ({
  rows,
  columns,
  favoriteIds,
  lockColumns = false,
  posterZoom = 110,
  isDownloadView = false,
  isTorrentSearchInDownloads = false,
  defaultSortKey = 'seeds',
  initialSort,
  initialScrollTop = 0,
  emptyText,
  emptyActionLabel,
  onEmptyAction,
  onSortChange,
  onScrollChange,
  onVisibleRowsChange,
  onReorderColumn,
  onResizeColumn,
  onToggleColumn,
  onToggleLockColumns,
  onResetColumns,
  onToggleFavorite,
  getRowPlayState,
  onPlayRow,
  onTrailer,
  onCastToTv,
  onDownload,
  onToggleDownloadPause,
  onRevealFolder,
  onDeleteDownload,
}) => {
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const restoredScrollRef = useRef(false);
  const [sortKey, setSortKey] = useState<SortKey>((initialSort?.key as SortKey) || defaultSortKey);
  const [sortDir, setSortDir] = useState<SortDir>(initialSort?.dir || (defaultSortKey === 'title' ? 'asc' : 'desc'));
  const [expandedId, setExpandedId] = useState<string | null>(null);

  useEffect(() => {
    const nextKey = (initialSort?.key as SortKey) || defaultSortKey;
    const nextDir = initialSort?.dir || (nextKey === 'title' ? 'asc' : 'desc');
    setSortKey(nextKey);
    setSortDir(nextDir);
  }, [defaultSortKey, initialSort?.key, initialSort?.dir]);

  const visibleCols = useMemo(() => columns.filter((c) => c.visible || c.locked), [columns]);
  const useTwoRowCard = !isDownloadView;
  const favSet = useMemo(() => new Set(favoriteIds), [favoriteIds]);

  useEffect(() => {
    if (restoredScrollRef.current || !wrapRef.current || initialScrollTop <= 0) return;
    wrapRef.current.scrollTop = initialScrollTop;
    restoredScrollRef.current = true;
  }, [initialScrollTop, rows.length]);

  const toggleSort = (colId: string) => {
    const next = colId as SortKey;
    const nextDir: SortDir = sortKey === next ? (sortDir === 'asc' ? 'desc' : 'asc') : (next === 'title' ? 'asc' : 'desc');
    setSortKey(next);
    setSortDir(nextDir);
    onSortChange?.({ key: next, dir: nextDir });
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
        case 'date': return (normalizeTsMs(a.date_ts || 0) - normalizeTsMs(b.date_ts || 0)) * mult;
        case 'progress':
          return isTorrentSearchInDownloads
            ? ((a.seeds || 0) - (b.seeds || 0)) * mult
            : ((a.progress || 0) - (b.progress || 0)) * mult;
        default: return 0;
      }
    });
  }, [rows, sortKey, sortDir, isTorrentSearchInDownloads]);

  const continueRow = useMemo(() => {
    if (isDownloadView) return null;
    return rows.find((r) => !r.watched && r.resume && r.resume.trim() && r.resume.trim() !== '—') || null;
  }, [rows, isDownloadView]);

  const estimatedRowH = useTwoRowCard
    ? Math.round(98 * (posterZoom / 100) + 28)
    : 86;
  const virtualWin = useLiteVirtualWindow({
    scrollRef: wrapRef,
    itemCount: sorted.length,
    estimatedRowHeight: estimatedRowH,
    enabled: !expandedId,
    overscan: 6,
  });
  const visibleRows = sorted.slice(virtualWin.startIndex, virtualWin.endIndex);
  const fullColSpan = visibleCols.length + (useTwoRowCard ? 1 : 0);

  const visibleHeadSig = visibleRows.slice(0, 12).map((r) => r.id).join('|');
  useEffect(() => {
    if (!onVisibleRowsChange) return;
    onVisibleRowsChange(sorted.slice(virtualWin.startIndex, Math.min(sorted.length, virtualWin.startIndex + 24)));
  }, [onVisibleRowsChange, visibleHeadSig, sorted, virtualWin.startIndex]);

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
    const isFav = favSet.has(row.id);
    const pct = Math.max(0, Math.min(100, Math.round(row.progress || 0)));
    const isDone = pct >= 100;
    const isPausedDl = row.status === 'Пауза';
    const isClipItem = row.source === 'LibreGet';
    const seeds = row.seeds || 0;
    const sp = speedLabel(seeds);
    const resumeText = (row.resume || '').trim();

    switch (col.id) {
      case 'title':
        if (useTwoRowCard) {
          return (
            <td key={col.id} className={`${col.className} is-card-top`}>
              <div className="lite-row-title-line is-nowrap">
                <button
                  type="button"
                  className={`lite-fav-btn${isFav ? ' active' : ''}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    onToggleFavorite(row);
                  }}
                  title={isFav ? 'Убрать из избранного' : 'Добавить в избранное'}
                  aria-label={isFav ? 'Убрать из избранного' : 'Добавить в избранное'}
                >
                  <Star size={15} fill={isFav ? 'currentColor' : 'none'} />
                </button>
                <span className="lite-row-title" title={row.title}>{row.title}</span>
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
                <p className="lite-cell-desc">{formatLiteDescription(row)}</p>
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
            <span className="lite-badge lite-badge-quality" title={qualityTooltip(row)}>{formatQuality(row)}</span>
          </td>
        );
      case 'size':
        return (
          <td key={col.id} className={col.className}>
            <span className="lite-val-bold tnum">{fmtSize(row.size_gb)}</span>
          </td>
        );
      case 'seeds':
        return (
          <td key={col.id} className={col.className}>
            {seeds > 0 ? (
              <span className={`lite-seeds ${sp.cls}`} title={`Источников (сидов): ${seeds}`}>
                <span className="lite-seeds-dot" />
                <span>{sp.text}</span>
                <small className="lite-seeds-num tnum">({seeds})</small>
              </span>
            ) : <span className="lite-muted-val">—</span>}
          </td>
        );
      case 'date': {
        const dateText = formatDateV2(row.date_ts || 0, 'dd.mm.yy');
        return (
          <td key={col.id} className={col.className}>
            <span className="lite-val-muted tnum">{dateText}</span>
          </td>
        );
      }
      case 'progress':
        if (isTorrentSearchInDownloads) {
          return (
            <td key={col.id} className={col.className}>
              {seeds > 0 ? (
                <span className={`lite-seeds ${sp.cls}`} title={`Источников (сидов): ${seeds}`}>
                  <span className="lite-seeds-dot" />
                  <span>{sp.text} ({seeds})</span>
                </span>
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
                  <Play size={14} /><span>Открыть</span>
                </button>
                <button type="button" className="lite-btn lite-btn-dl" onClick={() => onTrailer(row)} title="Трейлер">
                  <Clapperboard size={14} /><span>Трейлер</span>
                </button>
                <button type="button" className="lite-btn lite-btn-tv" onClick={() => onCastToTv(row)} title="На ТВ">
                  <Tv size={14} /><span>На ТВ</span>
                </button>
                <button type="button" className="lite-btn lite-btn-dl" onClick={() => onDownload(row)} title="Скачать">
                  <Download size={14} /><span>Скачать</span>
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
                  {isPlaying ? <Pause size={14} /> : <Play size={14} />}
                  <span>{isPlaying ? 'Пауза' : 'Смотреть'}</span>
                </button>
                <button type="button" className="lite-btn lite-btn-tv" onClick={() => onCastToTv(row)}>
                  <Tv size={14} /><span>На ТВ</span>
                </button>
                {!isDone && !isClipItem ? (
                  <button type="button" className="lite-btn lite-btn-dl" onClick={() => onToggleDownloadPause(row)}>
                    {isPausedDl ? <Play size={13} /> : <Pause size={13} />}
                    <span>{isPausedDl ? 'Дальше' : 'Пауза'}</span>
                  </button>
                ) : (
                  <span className="lite-action-spacer" aria-hidden="true" />
                )}
                <button type="button" className="lite-btn lite-btn-icon" onClick={() => onRevealFolder(row)} title="Открыть папку" aria-label="Открыть папку">
                  <FolderOpen size={15} />
                </button>
                <button type="button" className="lite-btn lite-btn-icon danger" onClick={() => onDeleteDownload(row)} title="Удалить" aria-label="Удалить загрузку">
                  <Trash2 size={15} />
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
                  {isExpanded ? <ChevronUp size={14} /> : <ChevronDown size={14} />}
                  <span>Серии</span>
                </button>
              ) : (
                <button type="button" className={`lite-btn lite-btn-play${isPlaying ? ' active' : ''}`} onClick={() => onPlayRow(row, 1)}>
                  {isPlaying ? <Pause size={14} /> : <Play size={14} />}
                  <span>{isPlaying ? 'Пауза' : 'Смотреть'}</span>
                </button>
              )}
              <button type="button" className="lite-btn lite-btn-dl" onClick={() => onTrailer(row)} title="Смотреть трейлер">
                <Clapperboard size={14} /><span>Трейлер</span>
              </button>
              <button type="button" className="lite-btn lite-btn-tv" onClick={() => onCastToTv(row)} title="Передать на телевизор">
                <Tv size={14} /><span>На ТВ</span>
              </button>
              <button type="button" className="lite-btn lite-btn-dl" onClick={() => onDownload(row)} title="Скачать оффлайн">
                <Download size={14} /><span>Скачать</span>
              </button>
            </div>
          </td>
        );
      default:
        return <td key={col.id} className={col.className}>—</td>;
    }
  };

  return (
    <div
      className="lite-table-wrap"
      ref={wrapRef}
      onScroll={(e) => onScrollChange?.(e.currentTarget.scrollTop)}
    >
      {continueRow && (
        <div className="lite-continue-bar" role="region" aria-label="Продолжить просмотр">
          <div className="lite-continue-info">
            <span className="lite-badge lite-badge-resume">Вы смотрели</span>
            <strong>{continueRow.title}</strong>
            <span className="lite-continue-pos">{continueRow.resume}</span>
          </div>
          <div className="lite-continue-actions">
            <button type="button" className="lite-btn lite-btn-play lite-btn-sm" onClick={() => onPlayRow(continueRow, 1)}>
              <Play size={14} /><span>Продолжить</span>
            </button>
            <button type="button" className="lite-btn lite-btn-tv lite-btn-sm" onClick={() => onCastToTv(continueRow)}>
              <Tv size={14} /><span>На ТВ</span>
            </button>
          </div>
        </div>
      )}

      <table className={`lite-table is-fixed${useTwoRowCard ? ' is-movie-cards' : ''}`}>
        <LiteTableHeaderRow
          allColumns={columns}
          visibleColumns={visibleCols}
          hasPosterSlot={useTwoRowCard}
          lockColumns={lockColumns}
          sortKey={sortKey}
          sortDir={sortDir}
          getLabel={(col) =>
            isTorrentSearchInDownloads && col.id === 'progress'
              ? 'Сиды'
              : col.id === 'seeds'
                ? 'Сиды'
                : col.label
          }
          onToggleSort={toggleSort}
          onReorderColumn={onReorderColumn}
          onResizeColumn={onResizeColumn}
          onToggleColumn={onToggleColumn}
          onToggleLockColumns={onToggleLockColumns}
          onResetColumns={onResetColumns}
        />
        <tbody>
          {virtualWin.topSpacerPx > 0 && (
            <tr className="lite-virtual-spacer" aria-hidden="true">
              <td colSpan={fullColSpan} style={{ height: virtualWin.topSpacerPx }} />
            </tr>
          )}
          {visibleRows.map((row, localIdx) => {
            const rowIdx = virtualWin.startIndex + localIdx;
            const epFiles = getEpisodeFiles(row);
            const isSeries = !isDownloadView && (row.type === 'Сериал' || epFiles.length > 1);
            const isExpanded = isSeries && expandedId === row.id;
            const isPlaying = getRowPlayState(row) === 'playing';
            const resumeText = (row.resume || '').trim();
            const desc = formatLiteDescription(row);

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
                    <td colSpan={fullColSpan}>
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
                    <td colSpan={fullColSpan} />
                  </tr>
                )}
              </React.Fragment>
            );
          })}
          {virtualWin.bottomSpacerPx > 0 && (
            <tr className="lite-virtual-spacer" aria-hidden="true">
              <td colSpan={fullColSpan} style={{ height: virtualWin.bottomSpacerPx }} />
            </tr>
          )}
        </tbody>
      </table>
    </div>
  );
};
