import React, { useEffect, useMemo, useRef, useState } from 'react';
import { buildCanonicalMediaKey, parityBridge } from '../../api/parityBridge';
import { tauriBridge } from '../../api/tauriBridge';
import type { MediaRow } from '../../types/argus';
import {
  formatMediaClock,
  getEpisodeItems,
  isLikelySeriesRow,
  parseSavedEpisodeRawIdx,
} from '../../utils/mediaEpisodes';
import { ArgusIcon } from '../ArgusIcon';

interface EpisodePickerPopoverProps {
  row: MediaRow;
  anchor: { x: number; y: number };
  savedEpisodeIdx?: number | null;
  savedPositionSecs?: number | null;
  savedDurationSecs?: number | null;
  loading?: boolean;
  loadingStatus?: string;
  onClose: () => void;
  onPlayFile: (row: MediaRow, rawIdx: number, startSecsOverride?: number) => void;
  onLoadFiles?: (row: MediaRow) => Promise<void> | void;
}

function parseClockFromResumeText(resume?: string): number {
  const txt = (resume || '').trim();
  const hms = txt.match(/\b(\d{1,2}):(\d{2}):(\d{2})\b/);
  if (hms) return Number(hms[1]) * 3600 + Number(hms[2]) * 60 + Number(hms[3]);
  const ms = txt.match(/\b(\d{1,3}):(\d{2})\b/);
  if (ms) return Number(ms[1]) * 60 + Number(ms[2]);
  return 0;
}

export const EpisodePickerPopover: React.FC<EpisodePickerPopoverProps> = ({
  row,
  anchor,
  savedEpisodeIdx,
  savedPositionSecs,
  savedDurationSecs,
  loading = false,
  loadingStatus,
  onClose,
  onPlayFile,
  onLoadFiles,
}) => {
  const popRef = useRef<HTMLDivElement | null>(null);
  const episodes = useMemo(() => getEpisodeItems(row), [row]);
  const isSeries = useMemo(
    () => isLikelySeriesRow(row) || episodes.length > 1,
    [row, episodes.length]
  );
  const seasons = useMemo(
    () => Array.from(new Set(episodes.map((e) => e.season))).sort((a, b) => a - b),
    [episodes]
  );
  const multiSeason = seasons.length > 1;
  const [seasonFilter, setSeasonFilter] = useState<number | 'all'>('all');

  const initialPosSecs = useMemo(() => {
    if (typeof savedPositionSecs === 'number' && savedPositionSecs >= 5) return Math.floor(savedPositionSecs);
    const parsed = parseClockFromResumeText(row.resume);
    return parsed >= 5 ? parsed : 0;
  }, [row.resume, savedPositionSecs]);

  const [exactPosSecs, setExactPosSecs] = useState<number>(initialPosSecs);
  const [exactDurSecs, setExactDurSecs] = useState<number>(
    typeof savedDurationSecs === 'number' && savedDurationSecs > 0 ? Math.floor(savedDurationSecs) : 0
  );
  const [resolvedEpIdx, setResolvedEpIdx] = useState<number | null>(savedEpisodeIdx ?? null);

  useEffect(() => {
    setExactPosSecs(initialPosSecs);
    setExactDurSecs(
      typeof savedDurationSecs === 'number' && savedDurationSecs > 0 ? Math.floor(savedDurationSecs) : 0
    );
    setResolvedEpIdx(savedEpisodeIdx ?? null);
  }, [row.id, initialPosSecs, savedDurationSecs, savedEpisodeIdx]);

  const [pos, setPos] = useState<{ left: number; top: number }>({
    left: Math.max(8, Math.min(anchor.x, window.innerWidth - (isSeries ? 380 : 324))),
    top: Math.max(8, Math.min(anchor.y + 6, window.innerHeight - 360)),
  });

  const savedRawIdx = useMemo(
    () => parseSavedEpisodeRawIdx(row.resume, episodes, resolvedEpIdx),
    [row.resume, episodes, resolvedEpIdx]
  );
  const savedEp = savedRawIdx !== null ? episodes.find((e) => e.rawIdx === savedRawIdx) : null;
  const primaryEp = savedEp || episodes[0] || null;
  const savedPosInAll = savedEp ? episodes.findIndex((e) => e.rawIdx === savedEp.rawIdx) : -1;
  const nextEp =
    savedPosInAll >= 0 && savedPosInAll + 1 < episodes.length
      ? episodes[savedPosInAll + 1]
      : null;

  useEffect(() => {
    setSeasonFilter('all');
    if (isSeries && episodes.length === 0 && onLoadFiles) {
      void onLoadFiles(row);
    }
    // Only auto-load when opening for a new row
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [row.id, isSeries]);

  useEffect(() => {
    if (!tauriBridge.isTauri()) return;
    let alive = true;
    const hash = (row.infohash || '').trim().toLowerCase();
    const targetEpIdx = isSeries ? (primaryEp?.rawIdx ?? savedEpisodeIdx ?? 1) : 0;
    const targetFile = isSeries
      ? primaryEp?.fileName || row.files?.[targetEpIdx - 1] || row.files?.[0] || ''
      : row.files?.[0] || '';
    const canonKey = buildCanonicalMediaKey(row, !isSeries, targetEpIdx, targetFile);
    if (!hash && !canonKey) return;
    void parityBridge
      .getMediaEpisodePosition(hash, targetEpIdx, canonKey)
      .then((res) => {
        if (!alive || !res) return;
        if (res.position_secs >= 5) {
          setExactPosSecs(Math.floor(res.position_secs));
        }
        if (res.duration_secs > 0) {
          setExactDurSecs(Math.floor(res.duration_secs));
        }
        if (res.episode_idx && res.episode_idx >= 1) {
          setResolvedEpIdx(res.episode_idx);
        }
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [row, isSeries, primaryEp?.rawIdx, primaryEp?.fileName, savedEpisodeIdx]);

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
  }, [anchor.x, anchor.y, episodes.length, loading, isSeries, exactPosSecs]);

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

  const shown = seasonFilter === 'all' ? episodes : episodes.filter((e) => e.season === seasonFilter);
  const posClock = exactPosSecs >= 5 ? formatMediaClock(exactPosSecs) : '';
  const durClock = exactDurSecs > 0 ? formatMediaClock(exactDurSecs) : '';
  const progressPct =
    exactDurSecs > 0 && exactPosSecs > 0
      ? Math.max(2, Math.min(100, Math.round((exactPosSecs / exactDurSecs) * 100)))
      : 0;
  const isNearEpEnd = Boolean(nextEp && exactDurSecs > 60 && exactPosSecs / exactDurSecs >= 0.85);
  const movieRawIdx = primaryEp?.rawIdx ?? 1;

  return (
    <div
      ref={popRef}
      className={`vt-ep-popover${!isSeries ? ' is-movie' : ''}`}
      style={{ left: pos.left, top: pos.top }}
      role="dialog"
      aria-label={isSeries ? `Выбор серии: ${row.title}` : `Продолжить просмотр: ${row.title}`}
      onClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.stopPropagation()}
    >
      <div className="vt-ep-pop-head">
        <div style={{ minWidth: 0, flex: 1 }}>
          <div className="vt-ep-pop-title" title={row.title}>
            {row.title}
          </div>
          {(posClock || (row.resume && row.resume !== '—' && row.resume !== '00:00')) && (
            <div className="vt-ep-pop-sub">
              {isSeries
                ? `Остановились: ${savedEp ? savedEp.shortLabel : ''}${savedEp && posClock ? ' · ' : ''}${posClock || row.resume}${durClock ? ` / ${durClock}` : ''}`
                : `Остановились на ${posClock || row.resume}${durClock ? ` из ${durClock}` : ''}`}
            </div>
          )}
        </div>
        <button
          type="button"
          className="btn-icon"
          style={{ width: 22, height: 22 }}
          onClick={onClose}
          title="Закрыть (Esc)"
          aria-label="Закрыть окно просмотра"
        >
          <ArgusIcon name="x" size={13} />
        </button>
      </div>

      {progressPct > 0 && (
        <div className="vt-ep-movie-bar" title={`${progressPct}% просмотрено`}>
          <div className="vt-ep-movie-fill" style={{ width: `${progressPct}%` }} />
        </div>
      )}

      {!isSeries ? (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
          <button
            type="button"
            className="argus-btn xs primary"
            style={{ width: '100%', height: 30, justifyContent: 'center' }}
            onClick={() => {
              onPlayFile(row, movieRawIdx, exactPosSecs >= 5 ? exactPosSecs : undefined);
              onClose();
            }}
          >
            <ArgusIcon name="play" size={12} />
            <span>{posClock ? `Продолжить с ${posClock}` : 'Смотреть'}</span>
          </button>
          <button
            type="button"
            className="argus-btn xs"
            style={{ width: '100%', height: 27, justifyContent: 'center' }}
            onClick={() => {
              onPlayFile(row, movieRawIdx, 0);
              onClose();
            }}
          >
            <ArgusIcon name="refresh" size={11} />
            <span>Начать сначала (00:00)</span>
          </button>
        </div>
      ) : (
        <>
          {primaryEp && (
            <div className="vt-ep-pop-cta" style={{ flexWrap: 'wrap' }}>
              <button
                type="button"
                className="argus-btn xs primary"
                style={{ flex: '1 1 150px', justifyContent: 'center', height: 28 }}
                onClick={() => {
                  onPlayFile(row, primaryEp.rawIdx, exactPosSecs >= 5 ? exactPosSecs : undefined);
                  onClose();
                }}
                title={primaryEp.fileName}
              >
                <ArgusIcon name="play" size={11} />
                <span>
                  {savedEp
                    ? `Продолжить ${savedEp.shortLabel}${posClock ? ` (${posClock})` : ''}`
                    : `Смотреть ${primaryEp.shortLabel}`}
                </span>
              </button>
              {exactPosSecs >= 5 && (
                <button
                  type="button"
                  className="argus-btn xs"
                  style={{ height: 28 }}
                  onClick={() => {
                    onPlayFile(row, primaryEp.rawIdx, 0);
                    onClose();
                  }}
                  title={`Начать ${primaryEp.shortLabel} сначала (00:00)`}
                >
                  <ArgusIcon name="refresh" size={11} />
                  <span>Сначала</span>
                </button>
              )}
              {nextEp && (
                <button
                  type="button"
                  className={`argus-btn xs${isNearEpEnd ? ' accent' : ''}`}
                  style={{ height: 28 }}
                  onClick={() => {
                    onPlayFile(row, nextEp.rawIdx, 0);
                    onClose();
                  }}
                  title={`Следующая серия: ${nextEp.label}`}
                >
                  <ArgusIcon name="chevron-right" size={11} />
                  <span>{nextEp.shortLabel}</span>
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
                <div className="vt-ep-seasons" style={{ marginBottom: 4 }}>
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
                          onPlayFile(
                            row,
                            ep.rawIdx,
                            isLast && exactPosSecs >= 5 ? exactPosSecs : undefined
                          );
                          onClose();
                        }}
                      >
                        {isWatched && <span className="vt-ep-chip-check">✓</span>}
                        <span className="vt-ep-pop-badge mono">{ep.shortLabel}</span>
                        <span className="vt-ep-chip-label">{baseName}</span>
                        {isLast && posClock && (
                          <span className="mono tnum" style={{ fontSize: 9.8, color: 'var(--accent)', flexShrink: 0, marginLeft: 4 }}>
                            {posClock}
                          </span>
                        )}
                      </button>
                      <button
                        type="button"
                        className="vt-ep-chip-cast vt-ep-icon-play"
                        title={`Воспроизвести «${ep.label}»`}
                        aria-label={`Play: ${ep.label}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          onPlayFile(
                            row,
                            ep.rawIdx,
                            isLast && exactPosSecs >= 5 ? exactPosSecs : undefined
                          );
                          onClose();
                        }}
                      >
                        <ArgusIcon name="play" size={11} />
                      </button>
                    </div>
                  );
                })}
              </div>
            </>
          )}
        </>
      )}
    </div>
  );
};
