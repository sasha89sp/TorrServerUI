import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  Play,
  Pause,
  Headphones,
  Tv,
  Download,
  Star,
  RefreshCw,
  SlidersHorizontal,
  Film,
} from 'lucide-react';
import type { LibreGetSearchResult, LibreGetTask } from '../../types/libreget';
import type { RowDisplaySettings } from '../../types/tableV2';
import type { LiteColumnDef } from './liteColumnConfig';
import type { LiteSortState } from './litePrefsStore';
import { LitePoster } from './LitePoster';
import { LiteTableHeaderRow } from './LiteTableHeaderRow';
import { RowSizeSliders } from '../table/RowSizeSliders';
import {
  clampExpandedHeaderScalePct,
  clampExpandedPosterPx,
} from '../../utils/mediaText';
import { logUiAction } from '../../utils/activityLogger';

type ClipSortKey = 'title' | 'uploader' | 'duration';
type SortDir = 'asc' | 'desc';

interface LiteClipsViewProps {
  clips: LibreGetSearchResult[];
  tasks: LibreGetTask[];
  columns: LiteColumnDef[];
  favoriteClips: LibreGetSearchResult[];
  showFavoritesOnly?: boolean;
  lockColumns?: boolean;
  initialSort?: LiteSortState;
  initialScrollTop?: number;
  busy: boolean;
  error: string | null;
  searchQuery: string;
  playingAudioUrl: string | null;
  isAudioPlaying: boolean;
  rowDisplay: RowDisplaySettings;
  onChangeRowDisplay: (next: RowDisplaySettings) => void;
  onToggleFavorite: (clip: LibreGetSearchResult) => void;
  onSortChange?: (sort: LiteSortState) => void;
  onScrollChange?: (scrollTop: number) => void;
  onReorderColumn: (fromId: string, toId: string) => void;
  onResizeColumn: (colId: string, width: number | undefined) => void;
  onToggleColumn: (colId: string) => void;
  onToggleLockColumns: (locked: boolean) => void;
  onResetColumns: () => void;
  onPlayClip: (clip: LibreGetSearchResult, localTask?: LibreGetTask) => void;
  onPlayClipAsAudio: (clip: LibreGetSearchResult, allClips: LibreGetSearchResult[]) => void;
  onCastClip: (clip: LibreGetSearchResult, localTask?: LibreGetTask) => void;
  onDownloadClip: (clip: LibreGetSearchResult) => void;
  onRefresh: () => void;
}

export const LiteClipsView: React.FC<LiteClipsViewProps> = ({
  clips,
  tasks,
  columns,
  favoriteClips,
  showFavoritesOnly = false,
  lockColumns = false,
  initialSort,
  initialScrollTop = 0,
  busy,
  error,
  searchQuery,
  playingAudioUrl,
  isAudioPlaying,
  rowDisplay,
  onChangeRowDisplay,
  onToggleFavorite,
  onSortChange,
  onScrollChange,
  onReorderColumn,
  onResizeColumn,
  onToggleColumn,
  onToggleLockColumns,
  onResetColumns,
  onPlayClip,
  onPlayClipAsAudio,
  onCastClip,
  onDownloadClip,
  onRefresh,
}) => {
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const restoredScrollRef = useRef(false);
  const [sortKey, setSortKey] = useState<ClipSortKey>((initialSort?.key as ClipSortKey) || 'title');
  const [sortDir, setSortDir] = useState<SortDir>(initialSort?.dir || 'asc');
  const [showSliders, setShowSliders] = useState(false);

  const visibleCols = useMemo(() => columns.filter((c) => c.visible || c.locked), [columns]);
  const favUrls = useMemo(() => new Set(favoriteClips.map((c) => c.url)), [favoriteClips]);
  const isExpanded = rowDisplay.rowViewMode === 'expanded_poster';

  const toggleSort = (colId: string) => {
    const next = colId as ClipSortKey;
    const nextDir: SortDir = sortKey === next ? (sortDir === 'asc' ? 'desc' : 'asc') : (next === 'duration' ? 'desc' : 'asc');
    setSortKey(next);
    setSortDir(nextDir);
    onSortChange?.({ key: next, dir: nextDir });
  };

  const taskByUrl = useMemo(() => {
    const m = new Map<string, LibreGetTask>();
    for (const t of tasks) {
      if (t.url) m.set(t.url, t);
    }
    return m;
  }, [tasks]);

  const sourceList = showFavoritesOnly ? favoriteClips : clips;

  const sorted = useMemo(() => {
    const q = showFavoritesOnly ? searchQuery.trim().toLowerCase() : '';
    const list = q
      ? sourceList.filter(
          (c) =>
            (c.title || '').toLowerCase().includes(q) ||
            (c.uploader || '').toLowerCase().includes(q)
        )
      : sourceList;
    const mult = sortDir === 'asc' ? 1 : -1;
    return [...list].sort((a, b) => {
      if (sortKey === 'title') return (a.title || '').localeCompare(b.title || '', 'ru') * mult;
      if (sortKey === 'uploader') return (a.uploader || '').localeCompare(b.uploader || '', 'ru') * mult;
      return ((a.duration_sec || 0) - (b.duration_sec || 0)) * mult;
    });
  }, [sourceList, showFavoritesOnly, searchQuery, sortKey, sortDir]);

  useEffect(() => {
    if (restoredScrollRef.current || !wrapRef.current || initialScrollTop <= 0) return;
    wrapRef.current.scrollTop = initialScrollTop;
    restoredScrollRef.current = true;
  }, [initialScrollTop, sorted.length]);

  const handlePlayFromPoster = (clip: LibreGetSearchResult, task?: LibreGetTask) => {
    logUiAction('Лайт-режим', 'ok', 'Запуск видеоклипа по превью', clip.title);
    onPlayClip(clip, task);
  };

  const switchMode = (nextMode: RowDisplaySettings['rowViewMode']) => {
    logUiAction('Лайт-режим', 'ok', 'Изменён вид строк', `${nextMode === 'expanded_poster' ? 'Расширенный с постером' : 'Компактный'} (Видеоклипы)`);
    onChangeRowDisplay({ ...rowDisplay, rowViewMode: nextMode });
  };

  if (busy && sorted.length === 0 && !showFavoritesOnly) {
    return <div className="lite-empty">Ищем видеоклипы…</div>;
  }

  if (sorted.length === 0) {
    return (
      <div className="lite-empty">
        <p>
          {showFavoritesOnly
            ? 'В «Избранном» пока нет видеоклипов. Нажимайте звёздочку рядом с понравившимся клипом.'
            : (error || 'Введите название клипа сверху или выберите подборку.')}
        </p>
        {!showFavoritesOnly && (
          <button type="button" className="lite-btn lite-btn-play lite-btn-lg" onClick={onRefresh}>
            <RefreshCw size={17} />
            <span>Загрузить клипы</span>
          </button>
        )}
      </div>
    );
  }

  const posterPx = clampExpandedPosterPx(rowDisplay.expandedPosterPx);
  const posterW = Math.round((posterPx * 16) / 9);
  const scale = clampExpandedHeaderScalePct(rowDisplay.expandedHeaderScalePct) / 100;
  const estUpperH = Math.round(70 * scale);
  const lineH = Math.round(17 * Math.max(0.9, Math.min(1.15, scale)));
  const availDescH = Math.max(0, posterPx - estUpperH - 22);
  const clampLines = rowDisplay.expandedShowDesc && availDescH >= lineH ? Math.max(1, Math.min(5, Math.floor(availDescH / lineH))) : 0;

  return (
    <div className="lite-unified-table-wrap">
      <div className="lite-table-toolbar">
        <div className="lite-table-toolbar-group">
          <button
            type="button"
            className={`lite-chip${!isExpanded ? ' active' : ''}`}
            onClick={() => switchMode('compact')}
          >
            Компактный
          </button>
          <button
            type="button"
            className={`lite-chip${isExpanded ? ' active' : ''}`}
            onClick={() => switchMode('expanded_poster')}
          >
            Расширенный с постером
          </button>
          {isExpanded && (
            <>
              <button
                type="button"
                className={`lite-chip${sortKey === 'title' ? ' active' : ''}`}
                onClick={() => toggleSort('title')}
              >
                Название {sortKey === 'title' ? (sortDir === 'asc' ? '↑' : '↓') : ''}
              </button>
              <button
                type="button"
                className={`lite-chip${sortKey === 'uploader' ? ' active' : ''}`}
                onClick={() => toggleSort('uploader')}
              >
                Канал {sortKey === 'uploader' ? (sortDir === 'asc' ? '↑' : '↓') : ''}
              </button>
              <button
                type="button"
                className={`lite-chip${sortKey === 'duration' ? ' active' : ''}`}
                onClick={() => toggleSort('duration')}
              >
                Длина {sortKey === 'duration' ? (sortDir === 'asc' ? '↑' : '↓') : ''}
              </button>
            </>
          )}
        </div>

        <button
          type="button"
          className={`lite-btn lite-btn-sm${showSliders ? ' active-lyrics' : ''}`}
          onClick={() => setShowSliders((v) => !v)}
          title="Настроить размер превью, верхний блок и описание"
        >
          <SlidersHorizontal size={14} />
          <span>Настройка вида</span>
        </button>
      </div>

      {showSliders && (
        <div className="lite-inline-sliders">
          <RowSizeSliders
            compact
            hideWidthScale
            scopeLabel="Видеоклипы (Лайт)"
            rowHeightPx={56}
            defaultRowHeightPx={56}
            isCustomHeight={false}
            widthScalePct={100}
            rowViewMode={rowDisplay.rowViewMode}
            expandedPosterPx={rowDisplay.expandedPosterPx}
            expandedHeaderScalePct={rowDisplay.expandedHeaderScalePct}
            expandedShowDesc={rowDisplay.expandedShowDesc}
            descCheckboxLabel="Показывать канал, просмотры и детали клипа"
            onChangeRowViewMode={(m) => onChangeRowDisplay({ ...rowDisplay, rowViewMode: m })}
            onChangeExpandedPosterPx={(px) => onChangeRowDisplay({ ...rowDisplay, expandedPosterPx: px })}
            onChangeExpandedHeaderScalePct={(pct) => onChangeRowDisplay({ ...rowDisplay, expandedHeaderScalePct: pct })}
            onChangeExpandedShowDesc={(show) => onChangeRowDisplay({ ...rowDisplay, expandedShowDesc: show })}
            onChangeRowHeight={() => undefined}
            onResetRowHeight={() => undefined}
            onChangeWidthScale={() => undefined}
            onResetWidthScale={() => undefined}
          />
        </div>
      )}

      <div
        className="lite-table-wrap"
        ref={wrapRef}
        onScroll={(e) => onScrollChange?.(e.currentTarget.scrollTop)}
      >
        <div className="lite-clips-hint">
          Обычно клип открывается как видео. Нажмите <strong>«Как аудио»</strong>, чтобы слушать только звук в фоне через мини-плеер слева.
        </div>

        {isExpanded ? (
          <div className="lite-exp-list">
            {sorted.map((clip) => {
              const task = taskByUrl.get(clip.url);
              const isDownloaded = Boolean(task && task.status === 'done' && task.file_path);
              const isAudioCurrent = playingAudioUrl === clip.url;
              const isAudioActive = isAudioCurrent && isAudioPlaying;
              const isFav = favUrls.has(clip.url);
              const viewsStr =
                clip.view_count >= 1_000_000
                  ? `${(clip.view_count / 1_000_000).toFixed(1)}M просм.`
                  : clip.view_count >= 1_000
                    ? `${(clip.view_count / 1_000).toFixed(0)}K просм.`
                    : clip.view_count > 0
                      ? `${clip.view_count} просм.`
                      : '';
              const descLine = [
                clip.uploader ? `Канал: ${clip.uploader}` : '',
                viewsStr,
                clip.provider ? `Источник: ${clip.provider}` : '',
              ]
                .filter(Boolean)
                .join(' · ');

              return (
                <div
                  key={`${clip.provider}-${clip.id}`}
                  className={`vt-exp-card${isAudioActive ? ' is-playing' : ''}`}
                  style={
                    {
                      '--exp-poster-h': `${posterPx}px`,
                      '--exp-poster-w': `${posterW}px`,
                      '--exp-scale': String(scale),
                    } as React.CSSProperties
                  }
                  onClick={() => onPlayClip(clip, task)}
                >
                  <div className="vt-exp-poster-col is-clip">
                    <button
                      type="button"
                      className="vt-exp-poster-btn"
                      title="Смотреть клип"
                      aria-label={`Смотреть клип: ${clip.title}`}
                      style={{
                        background: 'linear-gradient(145deg, rgba(var(--accent-rgb), 0.22), rgba(15, 23, 42, 0.95))',
                      }}
                      onClick={(e) => {
                        e.stopPropagation();
                        handlePlayFromPoster(clip, task);
                      }}
                    >
                      {clip.thumbnail ? (
                        <img src={clip.thumbnail} alt={clip.title} loading="lazy" referrerPolicy="no-referrer" />
                      ) : (
                        <Film size={Math.max(22, Math.round(posterPx * 0.28))} />
                      )}
                      <span className="vt-exp-poster-overlay" aria-hidden="true">
                        <Play size={posterPx >= 130 ? 22 : 17} fill="currentColor" />
                        {posterPx >= 120 && <span>Смотреть</span>}
                      </span>
                    </button>
                  </div>

                  <div className="vt-exp-body">
                    <div className="vt-exp-top">
                      <div className="vt-exp-title-row">
                        <span className="vt-exp-title" title={clip.title}>{clip.title}</span>
                        {isDownloaded && <span className="vt-exp-tag emerald">Скачан</span>}
                        {isAudioActive && <span className="vt-exp-tag accent">Аудио играет</span>}
                      </div>

                      <div className="vt-exp-subtitle">
                        {[clip.uploader || clip.provider, viewsStr].filter(Boolean).join(' · ')}
                      </div>

                      <div className="vt-exp-meta-bar" onClick={(e) => e.stopPropagation()}>
                        <div className="vt-exp-actions">
                          <button type="button" className="lite-btn lite-btn-play lite-btn-sm" onClick={() => onPlayClip(clip, task)}>
                            <Play size={14} />
                            <span>Смотреть</span>
                          </button>
                          <button
                            type="button"
                            className={`lite-btn lite-btn-dl lite-btn-sm${isAudioActive ? ' active-lyrics' : ''}`}
                            onClick={() => onPlayClipAsAudio(clip, sorted)}
                            title="Слушать только звук в фоне"
                          >
                            {isAudioActive ? <Pause size={14} /> : <Headphones size={14} />}
                            <span>{isAudioActive ? 'Пауза' : 'Как аудио'}</span>
                          </button>
                          <button type="button" className="lite-btn lite-btn-tv lite-btn-sm" onClick={() => onCastClip(clip, task)}>
                            <Tv size={14} />
                            <span>На ТВ</span>
                          </button>
                          <button type="button" className="lite-btn lite-btn-dl lite-btn-sm" onClick={() => onDownloadClip(clip)}>
                            <Download size={14} />
                            <span>{isDownloaded ? 'Ещё раз' : 'Скачать'}</span>
                          </button>
                          <button
                            type="button"
                            className={`lite-fav-btn${isFav ? ' active' : ''}`}
                            onClick={() => onToggleFavorite(clip)}
                            title={isFav ? 'Убрать из избранного' : 'Добавить в избранное'}
                            aria-label={isFav ? 'Убрать из избранного' : 'Добавить в избранное'}
                          >
                            <Star size={16} fill={isFav ? 'currentColor' : 'none'} />
                          </button>
                        </div>

                        <div className="vt-exp-chips">
                          {clip.duration_str && clip.duration_str !== '—' && (
                            <span className="vt-exp-muted tnum">{clip.duration_str}</span>
                          )}
                          <span className="vt-exp-pill engine">{clip.provider}</span>
                        </div>
                      </div>
                    </div>

                    {rowDisplay.expandedShowDesc && clampLines > 0 && (
                      <div className="vt-exp-desc-wrap">
                        <div className="vt-exp-desc" style={{ WebkitLineClamp: clampLines }}>
                          {descLine || clip.url}
                        </div>
                        {posterPx >= 130 && (
                          <div className="vt-exp-footer">{clip.url}</div>
                        )}
                      </div>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        ) : (
          <table className="lite-table is-fixed">
            <LiteTableHeaderRow
              allColumns={columns}
              visibleColumns={visibleCols}
              lockColumns={lockColumns}
              sortKey={sortKey}
              sortDir={sortDir}
              onToggleSort={toggleSort}
              onReorderColumn={onReorderColumn}
              onResizeColumn={onResizeColumn}
              onToggleColumn={onToggleColumn}
              onToggleLockColumns={onToggleLockColumns}
              onResetColumns={onResetColumns}
            />
            <tbody>
              {sorted.map((clip) => {
                const task = taskByUrl.get(clip.url);
                const isDownloaded = Boolean(task && task.status === 'done' && task.file_path);
                const isAudioCurrent = playingAudioUrl === clip.url;
                const isAudioActive = isAudioCurrent && isAudioPlaying;
                const isFav = favUrls.has(clip.url);
                return (
                  <tr key={`${clip.provider}-${clip.id}`} className={isAudioActive ? 'is-playing' : undefined} onClick={() => onPlayClip(clip, task)}>
                    {visibleCols.map((col) => {
                      switch (col.id) {
                        case 'title':
                          return (
                            <td key={col.id} className={col.className}>
                              <div className="lite-cell-media">
                                <LitePoster
                                  posterUrl={clip.thumbnail}
                                  title={clip.title}
                                  size="clip"
                                  posterAction={() => handlePlayFromPoster(clip, task)}
                                  posterActionLabel="Смотреть"
                                  posterActionTooltip="Смотреть видеоклип"
                                />
                                <div className="lite-cell-text">
                                  <div className="lite-row-title-line is-nowrap">
                                    <button
                                      type="button"
                                      className={`lite-fav-btn${isFav ? ' active' : ''}`}
                                      onClick={(e) => {
                                        e.stopPropagation();
                                        onToggleFavorite(clip);
                                      }}
                                      title={isFav ? 'Убрать из избранного' : 'Добавить в избранное'}
                                      aria-label={isFav ? 'Убрать из избранного' : 'Добавить в избранное'}
                                    >
                                      <Star size={16} fill={isFav ? 'currentColor' : 'none'} />
                                    </button>
                                    <span className="lite-row-title">{clip.title}</span>
                                  </div>
                                  {isDownloaded && <span className="lite-badge lite-badge-done">Скачан</span>}
                                </div>
                              </div>
                            </td>
                          );
                        case 'uploader':
                          return (
                            <td key={col.id} className={col.className}>
                              <span className="lite-val-bold">{clip.uploader || clip.provider || '—'}</span>
                            </td>
                          );
                        case 'duration':
                          return (
                            <td key={col.id} className={col.className}>
                              <span className="lite-badge lite-badge-size">{clip.duration_str || '—'}</span>
                            </td>
                          );
                        case 'actions':
                          return (
                            <td key={col.id} className={col.className} onClick={(e) => e.stopPropagation()}>
                              <div className="lite-actions-grid cols-clip-4">
                                <button type="button" className="lite-btn lite-btn-play" onClick={() => onPlayClip(clip, task)} title="Открыть как видео">
                                  <Play size={15} />
                                  <span>Смотреть</span>
                                </button>
                                <button
                                  type="button"
                                  className={`lite-btn lite-btn-dl${isAudioActive ? ' active-lyrics' : ''}`}
                                  onClick={() => onPlayClipAsAudio(clip, sorted)}
                                  title="Обычно клип открывается как видео; нажмите, чтобы слушать только звук в фоне"
                                >
                                  {isAudioActive ? <Pause size={15} /> : <Headphones size={15} />}
                                  <span>{isAudioActive ? 'Пауза' : 'Как аудио'}</span>
                                </button>
                                <button type="button" className="lite-btn lite-btn-tv" onClick={() => onCastClip(clip, task)}>
                                  <Tv size={15} />
                                  <span>На ТВ</span>
                                </button>
                                <button type="button" className="lite-btn lite-btn-dl" onClick={() => onDownloadClip(clip)}>
                                  <Download size={15} />
                                  <span>{isDownloaded ? 'Ещё раз' : 'Скачать'}</span>
                                </button>
                              </div>
                            </td>
                          );
                        default:
                          return <td key={col.id} className={col.className}>—</td>;
                      }
                    })}
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
};

