import React, { useMemo, useState } from 'react';
import {
  Play,
  Tv,
  Download,
  ArrowUpDown,
  ArrowUp,
  ArrowDown,
  RefreshCw,
} from 'lucide-react';
import type { LibreGetSearchResult, LibreGetTask } from '../../types/libreget';
import { LitePoster } from './LitePoster';

type ClipSortKey = 'title' | 'uploader' | 'duration';
type SortDir = 'asc' | 'desc';

interface LiteClipsViewProps {
  clips: LibreGetSearchResult[];
  tasks: LibreGetTask[];
  busy: boolean;
  error: string | null;
  searchQuery: string;
  onPlayClip: (clip: LibreGetSearchResult, localTask?: LibreGetTask) => void;
  onCastClip: (clip: LibreGetSearchResult, localTask?: LibreGetTask) => void;
  onDownloadClip: (clip: LibreGetSearchResult) => void;
  onRefresh: () => void;
}

export const LiteClipsView: React.FC<LiteClipsViewProps> = ({
  clips,
  tasks,
  busy,
  error,
  searchQuery,
  onPlayClip,
  onCastClip,
  onDownloadClip,
  onRefresh,
}) => {
  const [sortKey, setSortKey] = useState<ClipSortKey>('title');
  const [sortDir, setSortDir] = useState<SortDir>('asc');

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
      <table className="lite-table">
        <thead>
          <tr>
            <th className="col-title">
              <button type="button" className={`lite-th-btn${sortKey === 'title' ? ' active' : ''}`} onClick={() => toggleSort('title')}>
                <span>Клип</span>
                <SortIcon col="title" />
              </button>
            </th>
            <th className="col-artist">
              <button type="button" className={`lite-th-btn${sortKey === 'uploader' ? ' active' : ''}`} onClick={() => toggleSort('uploader')}>
                <span>Канал</span>
                <SortIcon col="uploader" />
              </button>
            </th>
            <th className="col-size">
              <button type="button" className={`lite-th-btn${sortKey === 'duration' ? ' active' : ''}`} onClick={() => toggleSort('duration')}>
                <span>Время</span>
                <SortIcon col="duration" />
              </button>
            </th>
            <th className="col-actions">Действия</th>
          </tr>
        </thead>
        <tbody>
          {sorted.map((clip) => {
            const task = taskByUrl.get(clip.url);
            const isDownloaded = Boolean(task && task.status === 'done' && task.file_path);
            return (
              <tr key={`${clip.provider}-${clip.id}`} onClick={() => onPlayClip(clip, task)}>
                <td className="col-title">
                  <div className="lite-cell-media">
                    <LitePoster posterUrl={clip.thumbnail} title={clip.title} size="clip" />
                    <div className="lite-cell-text">
                      <span className="lite-row-title">{clip.title}</span>
                      {isDownloaded && (
                        <span className="lite-badge lite-badge-done">Скачан</span>
                      )}
                    </div>
                  </div>
                </td>
                <td className="col-artist">
                  <span className="lite-val-bold">{clip.uploader || clip.provider || '—'}</span>
                </td>
                <td className="col-size">
                  <span className="lite-badge lite-badge-size">{clip.duration_str || '—'}</span>
                </td>
                <td className="col-actions" onClick={(e) => e.stopPropagation()}>
                  <div className="lite-row-actions">
                    <button
                      type="button"
                      className="lite-btn lite-btn-play"
                      onClick={() => onPlayClip(clip, task)}
                    >
                      <Play size={16} />
                      <span>Смотреть</span>
                    </button>
                    <button
                      type="button"
                      className="lite-btn lite-btn-tv"
                      onClick={() => onCastClip(clip, task)}
                    >
                      <Tv size={16} />
                      <span>На ТВ</span>
                    </button>
                    <button
                      type="button"
                      className="lite-btn lite-btn-dl"
                      onClick={() => onDownloadClip(clip)}
                    >
                      <Download size={16} />
                      <span>{isDownloaded ? 'Ещё раз' : 'Скачать'}</span>
                    </button>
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
