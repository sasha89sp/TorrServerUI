import React, { useMemo, useState } from 'react';
import {
  Play,
  Pause,
  Headphones,
  Tv,
  Download,
  ArrowUpDown,
  ArrowUp,
  ArrowDown,
  RefreshCw,
  GripVertical,
} from 'lucide-react';
import type { LibreGetSearchResult, LibreGetTask } from '../../types/libreget';
import type { LiteColumnDef } from './liteColumnConfig';
import { LitePoster } from './LitePoster';
import { useLiteColDrag } from './useLiteColDrag';

type ClipSortKey = 'title' | 'uploader' | 'duration';
type SortDir = 'asc' | 'desc';

interface LiteClipsViewProps {
  clips: LibreGetSearchResult[];
  tasks: LibreGetTask[];
  columns: LiteColumnDef[];
  busy: boolean;
  error: string | null;
  searchQuery: string;
  playingAudioUrl: string | null;
  isAudioPlaying: boolean;
  onReorderColumn: (fromId: string, toId: string) => void;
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
  busy,
  error,
  searchQuery,
  playingAudioUrl,
  isAudioPlaying,
  onReorderColumn,
  onPlayClip,
  onPlayClipAsAudio,
  onCastClip,
  onDownloadClip,
  onRefresh,
}) => {
  const [sortKey, setSortKey] = useState<ClipSortKey>('title');
  const [sortDir, setSortDir] = useState<SortDir>('asc');
  const { overColId, getHeaderDragProps } = useLiteColDrag(onReorderColumn);

  const visibleCols = useMemo(() => columns.filter((c) => c.visible || c.locked), [columns]);

  const toggleSort = (next: ClipSortKey) => {
    if (sortKey === next) setSortDir((d) => (d === 'asc' ? 'desc' : 'asc'));
    else {
      setSortKey(next);
      setSortDir(next === 'duration' ? 'desc' : 'asc');
    }
  };

  const taskByUrl = useMemo(() => {
    const m = new Map<string, LibreGetTask>();
    for (const t of tasks) {
      if (t.url) m.set(t.url, t);
    }
    return m;
  }, [tasks]);

  const sorted = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    const list = q
      ? clips.filter(
          (c) =>
            (c.title || '').toLowerCase().includes(q) ||
            (c.uploader || '').toLowerCase().includes(q)
        )
      : clips;
    const mult = sortDir === 'asc' ? 1 : -1;
    return [...list].sort((a, b) => {
      if (sortKey === 'title') return (a.title || '').localeCompare(b.title || '', 'ru') * mult;
      if (sortKey === 'uploader') return (a.uploader || '').localeCompare(b.uploader || '', 'ru') * mult;
      return ((a.duration_sec || 0) - (b.duration_sec || 0)) * mult;
    });
  }, [clips, searchQuery, sortKey, sortDir]);

  const SortIcon = ({ col }: { col: ClipSortKey }) =>
    sortKey !== col ? <ArrowUpDown size={14} opacity={0.5} /> : sortDir === 'asc' ? <ArrowUp size={14} /> : <ArrowDown size={14} />;

  if (busy && sorted.length === 0) {
    return <div className="lite-empty">Ищем видеоклипы…</div>;
  }

  if (sorted.length === 0) {
    return (
      <div className="lite-empty">
        <p>{error || 'Введите название клипа сверху или выберите подборку.'}</p>
        <button type="button" className="lite-btn lite-btn-play lite-btn-lg" onClick={onRefresh}>
          <RefreshCw size={17} />
          <span>Загрузить клипы</span>
        </button>
      </div>
    );
  }

  return (
    <div className="lite-table-wrap">
      <div className="lite-clips-hint">
        Обычно клип открывается как видео. Нажмите <strong>«Как аудио»</strong>, чтобы слушать только звук в фоне через мини-плеер слева.
      </div>
      <table className="lite-table">
        <thead>
          <tr>
            {visibleCols.map((col) => {
              const sortable = col.sortable && col.id !== 'actions';
              const sKey = col.id as ClipSortKey;
              return (
                <th
                  key={col.id}
                  className={`${col.className}${overColId === col.id ? ' is-drag-over' : ''}`}
                  {...getHeaderDragProps(col.id)}
                >
                  <div className="lite-th-inner" title="Перетащите заголовок, чтобы поменять порядок колонок">
                    <GripVertical size={13} className="lite-th-grip" aria-hidden="true" />
                    {sortable ? (
                      <button
                        type="button"
                        className={`lite-th-btn${sortKey === sKey ? ' active' : ''}`}
                        onClick={() => toggleSort(sKey)}
                      >
                        <span>{col.label}</span>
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
          {sorted.map((clip) => {
            const task = taskByUrl.get(clip.url);
            const isDownloaded = Boolean(task && task.status === 'done' && task.file_path);
            const isAudioCurrent = playingAudioUrl === clip.url;
            const isAudioActive = isAudioCurrent && isAudioPlaying;
            return (
              <tr key={`${clip.provider}-${clip.id}`} className={isAudioActive ? 'is-playing' : undefined} onClick={() => onPlayClip(clip, task)}>
                {visibleCols.map((col) => {
                  switch (col.id) {
                    case 'title':
                      return (
                        <td key={col.id} className={col.className}>
                          <div className="lite-cell-media">
                            <LitePoster posterUrl={clip.thumbnail} title={clip.title} size="clip" />
                            <div className="lite-cell-text">
                              <span className="lite-row-title">{clip.title}</span>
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
    </div>
  );
};
