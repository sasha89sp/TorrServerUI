import React, { useEffect, useMemo, useRef, useState } from 'react';
import type { MediaRow } from '../../types/argus';
import { getEpisodeItems, parseSavedEpisodeRawIdx } from '../../utils/mediaEpisodes';
import { ArgusIcon } from '../ArgusIcon';

interface EpisodePickerPopoverProps {
  row: MediaRow;
  anchor: { x: number; y: number };
  savedEpisodeIdx?: number | null;
  loading?: boolean;
  loadingStatus?: string;
  onClose: () => void;
  onPlayFile: (row: MediaRow, rawIdx: number) => void;
  onCastFile?: (row: MediaRow, rawIdx: number, label?: string) => void;
  onLoadFiles?: (row: MediaRow) => Promise<void> | void;
}

export const EpisodePickerPopover: React.FC<EpisodePickerPopoverProps> = ({
  row,
  anchor,
  savedEpisodeIdx,
  loading = false,
  loadingStatus,
  onClose,
  onPlayFile,
  onCastFile,
  onLoadFiles,
}) => {
  const popRef = useRef<HTMLDivElement | null>(null);
  const episodes = useMemo(() => getEpisodeItems(row), [row]);
  const seasons = useMemo(
    () => Array.from(new Set(episodes.map((e) => e.season))).sort((a, b) => a - b),
    [episodes]
  );
  const multiSeason = seasons.length > 1;
  const [seasonFilter, setSeasonFilter] = useState<number | 'all'>('all');
  const [pos, setPos] = useState<{ left: number; top: number }>({
    left: Math.max(8, Math.min(anchor.x, window.innerWidth - 380)),
    top: Math.max(8, Math.min(anchor.y + 6, window.innerHeight - 360)),
  });

  useEffect(() => {
    setSeasonFilter('all');
    if (episodes.length === 0 && onLoadFiles) {
      void onLoadFiles(row);
    }
    // Only auto-load when opening for a new row
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [row.id]);

  useEffect(() => {
    const el = popRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const maxL = Math.max(8, window.innerWidth - rect.width - 10);
    const maxT = Math.max(8, window.innerHeight - rect.height - 10);
    let top = anchor.y + 6;
    if (top > maxT && anchor.y - rect.height - 6 >= 8) {
      top = anchor.y - rect.height - 6;
    }
    setPos({
      left: Math.max(8, Math.min(anchor.x, maxL)),
      top: Math.max(8, Math.min(top, maxT)),
    });
  }, [anchor.x, anchor.y, episodes.length, loading]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    const onDown = (e: MouseEvent) => {
      if (popRef.current && !popRef.current.contains(e.target as Node)) onClose();
    };
    window.addEventListener('keydown', onKey);
    window.addEventListener('mousedown', onDown);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('mousedown', onDown);
    };
  }, [onClose]);

  const savedRawIdx = parseSavedEpisodeRawIdx(row.resume, episodes, savedEpisodeIdx ?? null);
  const savedEp = savedRawIdx !== null ? episodes.find((e) => e.rawIdx === savedRawIdx) : null;
  const primaryEp = savedEp || episodes[0] || null;
  const savedPosInAll = savedEp ? episodes.findIndex((e) => e.rawIdx === savedEp.rawIdx) : -1;
  const shown = seasonFilter === 'all' ? episodes : episodes.filter((e) => e.season === seasonFilter);

  return (
    <div
      ref={popRef}
      className="vt-ep-popover"
      style={{ left: pos.left, top: pos.top }}
      role="dialog"
      aria-label={`Выбор серии: ${row.title}`}
      onClick={(e) => e.stopPropagation()}
    >
      <div className="vt-ep-pop-head">
        <div style={{ minWidth: 0, flex: 1 }}>
          <div className="vt-ep-pop-title" title={row.title}>
            {row.title}
          </div>
          {row.resume && row.resume !== '—' && (
            <div className="vt-ep-pop-sub">Остановились: {row.resume}</div>
          )}
        </div>
        <button
          type="button"
          className="btn-icon"
          style={{ width: 22, height: 22 }}
          onClick={onClose}
          title="Закрыть (Esc)"
          aria-label="Закрыть список серий"
        >
          <ArgusIcon name="x" size={13} />
        </button>
      </div>

      {primaryEp && (
        <div className="vt-ep-pop-cta">
          <button
            type="button"
            className="argus-btn xs primary"
            style={{ flex: 1, justifyContent: 'center' }}
            onClick={() => {
              onPlayFile(row, primaryEp.rawIdx);
              onClose();
            }}
            title={primaryEp.fileName}
          >
            <ArgusIcon name="play" size={11} />
            <span>{savedEp ? `Продолжить ${savedEp.shortLabel}` : `Смотреть ${primaryEp.shortLabel}`}</span>
          </button>
          {onCastFile && (
            <button
              type="button"
              className="argus-btn xs"
              onClick={() => {
                onCastFile(row, primaryEp.rawIdx, primaryEp.shortLabel);
                onClose();
              }}
              title={`Отправить ${primaryEp.label} на Smart TV`}
            >
              <ArgusIcon name="tv" size={11} />
              <span>На ТВ</span>
            </button>
          )}
        </div>
      )}

      {episodes.length === 0 ? (
        <div className="vt-ep-empty" style={{ padding: '12px 10px' }}>
          <div>
            {loading
              ? loadingStatus || 'Загружаю список серий…'
              : loadingStatus || 'Список файлов ещё не загружен.'}
          </div>
          {!loading && onLoadFiles && (
            <button
              type="button"
              className="argus-btn xs primary"
              style={{ marginTop: 8 }}
              onClick={() => void onLoadFiles(row)}
            >
              <ArgusIcon name="refresh" size={11} />
              <span>Загрузить список серий</span>
            </button>
          )}
        </div>
      ) : (
        <>
          {multiSeason && (
            <div className="vt-ep-seasons" style={{ marginBottom: 6 }}>
              <button
                type="button"
                className={`argus-btn xs${seasonFilter === 'all' ? ' accent' : ''}`}
                onClick={() => setSeasonFilter('all')}
              >
                Все ({episodes.length})
              </button>
              {seasons.map((s) => {
                const cnt = episodes.filter((e) => e.season === s).length;
                return (
                  <button
                    key={s}
                    type="button"
                    className={`argus-btn xs${seasonFilter === s ? ' accent' : ''}`}
                    onClick={() => setSeasonFilter(s)}
                  >
                    С{s} ({cnt})
                  </button>
                );
              })}
            </div>
          )}
          <div className="vt-ep-pop-list">
            {shown.map((ep) => {
              const isLast = savedRawIdx === ep.rawIdx;
              const epPos = episodes.findIndex((e) => e.rawIdx === ep.rawIdx);
              const isWatched = savedPosInAll >= 0 && epPos >= 0 && epPos < savedPosInAll;
              const baseName = ep.fileName.split(/[\\/]/).pop() || ep.fileName;
              return (
                <div
                  key={`${ep.rawIdx}-${ep.fileName}`}
                  className={['vt-ep-pop-item', isLast ? 'is-last' : '', isWatched ? 'is-watched' : '']
                    .filter(Boolean)
                    .join(' ')}
                  title={ep.fileName}
                >
                  <button
                    type="button"
                    className="vt-ep-chip-play"
                    onClick={() => {
                      onPlayFile(row, ep.rawIdx);
                      onClose();
                    }}
                  >
                    {isWatched && <span className="vt-ep-chip-check">✓</span>}
                    <span className="vt-ep-pop-badge mono">{ep.shortLabel}</span>
                    <span className="vt-ep-chip-label">{baseName}</span>
                  </button>
                  <button
                    type="button"
                    className="vt-ep-chip-cast vt-ep-icon-play"
                    title={`Воспроизвести «${ep.label}» в системном плеере`}
                    aria-label={`Play: ${ep.label}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      onPlayFile(row, ep.rawIdx);
                      onClose();
                    }}
                  >
                    <ArgusIcon name="play" size={11} />
                  </button>
                  {onCastFile && (
                    <button
                      type="button"
                      className="vt-ep-chip-cast"
                      title={`Отправить «${ep.label}» на ТВ (DLNA)`}
                      aria-label={`На ТВ: ${ep.label}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        onCastFile(row, ep.rawIdx, ep.shortLabel);
                        onClose();
                      }}
                    >
                      <ArgusIcon name="tv" size={11} />
                    </button>
                  )}
                </div>
              );
            })}
          </div>
        </>
      )}
    </div>
  );
};
